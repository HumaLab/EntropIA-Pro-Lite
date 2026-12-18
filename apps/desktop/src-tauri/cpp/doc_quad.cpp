// License: MIT OR Apache-2.0
// Fixed-shape MNN bridge for DocQuadNet-256 v4.

#include <MNN/Interpreter.hpp>
#include <MNN/Tensor.hpp>
#include <cstdint>
#include <cstring>
#include <limits>
#include <memory>

namespace {
constexpr int kSide = 256;
constexpr int kGrid = 64;
constexpr int kInputValues = 3 * kSide * kSide;
constexpr int kCornerValues = 4 * kGrid * kGrid;
constexpr int kMaskValues = kGrid * kGrid;

struct Session {
    std::unique_ptr<MNN::Interpreter> interpreter;
    MNN::Session* session = nullptr;

    ~Session() {
        if (session) interpreter->releaseSession(session);
    }

    MNN::Tensor* input() const {
        return interpreter->getSessionInput(session, "input");
    }

    MNN::Tensor* output(const char* name) const {
        return interpreter->getSessionOutput(session, name);
    }
};

bool has_shape(const MNN::Tensor* tensor, int n, int c, int h, int w) {
    return tensor && tensor->getType() == halide_type_of<float>() &&
           tensor->dimensions() == 4 && tensor->length(0) == n &&
           tensor->length(1) == c && tensor->length(2) == h &&
           tensor->length(3) == w;
}

bool copy_input(MNN::Tensor* tensor, const float* data, int count) {
    if (!tensor || !data || tensor->getType() != halide_type_of<float>()) return false;
    MNN::Tensor host(tensor, MNN::Tensor::CAFFE);
    if (host.elementSize() != count || !host.host<float>()) return false;
    std::memcpy(host.host<float>(), data, static_cast<size_t>(count) * sizeof(float));
    return tensor->copyFromHostTensor(&host);
}

bool copy_output(const MNN::Tensor* tensor, float* data, int count) {
    if (!tensor || !data || tensor->getType() != halide_type_of<float>()) return false;
    MNN::Tensor host(tensor, MNN::Tensor::CAFFE);
    if (host.elementSize() != count || !host.host<float>() ||
        !tensor->copyToHostTensor(&host)) {
        return false;
    }
    std::memcpy(data, host.host<float>(), static_cast<size_t>(count) * sizeof(float));
    return true;
}
}  // namespace

extern "C" Session* doc_quad_create(const uint8_t* model, size_t size, int threads) noexcept {
    // MNN 3.4.1 narrows the buffer size to int internally.
    if (!model || size == 0 ||
        size > static_cast<size_t>((std::numeric_limits<int>::max)())) {
        return nullptr;
    }
    try {
        auto handle = std::make_unique<Session>();
        handle->interpreter.reset(MNN::Interpreter::createFromBuffer(model, size));
        if (!handle->interpreter) return nullptr;

        MNN::ScheduleConfig config;
        config.type = MNN_FORWARD_CPU;
        config.numThread = threads;
        MNN::BackendConfig backend;
        backend.precision = MNN::BackendConfig::Precision_High;
        config.backendConfig = &backend;
        handle->session = handle->interpreter->createSession(config);
        if (!handle->session) return nullptr;

        auto* input = handle->input();
        if (!input || input->getType() != halide_type_of<float>()) return nullptr;
        handle->interpreter->resizeTensor(input, {1, 3, kSide, kSide});
        handle->interpreter->resizeSession(handle->session);
        if (!has_shape(handle->input(), 1, 3, kSide, kSide) ||
            !has_shape(handle->output("corner_heatmaps"), 1, 4, kGrid, kGrid) ||
            !has_shape(handle->output("mask_logits"), 1, 1, kGrid, kGrid)) {
            return nullptr;
        }
        return handle.release();
    } catch (...) {
        return nullptr;
    }
}

extern "C" void doc_quad_destroy(Session* handle) noexcept {
    delete handle;
}

// Returns zero on success and a negative value for the failed stage.
extern "C" int doc_quad_run(Session* handle, const float* pixels,
                            float* corner_heatmaps, float* mask_logits) noexcept {
    if (!handle || !pixels || !corner_heatmaps || !mask_logits) return -1;
    try {
        // The converted graph can mutate/alias its input storage. Restore all
        // input values immediately before every runSession call.
        if (!copy_input(handle->input(), pixels, kInputValues)) return -1;
        if (handle->interpreter->runSession(handle->session) != MNN::NO_ERROR) return -2;

        const auto* corners = handle->output("corner_heatmaps");
        const auto* mask = handle->output("mask_logits");
        if (!has_shape(corners, 1, 4, kGrid, kGrid) ||
            !has_shape(mask, 1, 1, kGrid, kGrid) ||
            !copy_output(corners, corner_heatmaps, kCornerValues) ||
            !copy_output(mask, mask_logits, kMaskValues)) {
            return -3;
        }
        return 0;
    } catch (...) {
        return -4;
    }
}
