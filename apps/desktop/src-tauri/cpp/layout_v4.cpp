// License: MIT OR Apache-2.0
// Minimal multi-input / multi-output bridge for MNN::Interpreter, adapted from
// odd/research/ocrl-v4/f0-bench/cpp/mnn_multi.cpp. Reuses ocr-rs's source-built MNN.

#include <MNN/Interpreter.hpp>
#include <MNN/Tensor.hpp>
#include <cstdint>
#include <cstring>
#include <limits>
#include <memory>

namespace {
constexpr int kSide = 800;
constexpr int kQueries = 300;
constexpr int kBoxValues = 10;

struct Session {
    std::unique_ptr<MNN::Interpreter> interpreter;
    MNN::Session* session = nullptr;

    ~Session() {
        if (session) interpreter->releaseSession(session);
    }

    MNN::Tensor* input(const char* name) const {
        return interpreter->getSessionInput(session, name);
    }

    MNN::Tensor* output(const char* name) const {
        return interpreter->getSessionOutput(session, name);
    }
};

bool copy_input(MNN::Tensor* tensor, const float* data, int count) {
    if (!tensor || !(tensor->getType() == halide_type_of<float>())) return false;
    MNN::Tensor host(tensor, MNN::Tensor::CAFFE);
    if (host.elementSize() != count || !host.host<float>()) return false;
    std::memcpy(host.host<float>(), data, count * sizeof(float));
    return tensor->copyFromHostTensor(&host);
}

template<typename T>
bool copy_output(const MNN::Tensor* tensor, T* data, int count) {
    if (!tensor || !(tensor->getType() == halide_type_of<T>())) return false;
    if (count == 0) return tensor->elementSize() == 0;
    MNN::Tensor host(tensor, MNN::Tensor::CAFFE);
    if (host.elementSize() != count || !host.host<T>() || !tensor->copyToHostTensor(&host)) {
        return false;
    }
    std::memcpy(data, host.host<T>(), count * sizeof(T));
    return true;
}
}  // namespace

extern "C" Session* entropia_layout_v4_create(
    const uint8_t* model, size_t size, int threads
) noexcept {
    // MNN 3.4.1 narrows the buffer size to int internally.
    if (size == 0 || size > static_cast<size_t>((std::numeric_limits<int>::max)())) return nullptr;
    try {
        auto handle = std::make_unique<Session>();
        handle->interpreter.reset(MNN::Interpreter::createFromBuffer(model, size));
        if (!handle->interpreter) return nullptr;
        MNN::ScheduleConfig config;
        config.type = MNN_FORWARD_CPU;
        config.numThread = threads;
        MNN::BackendConfig backend;
        // FP32 compute gives reference parity with the official FP16 model.
        backend.precision = MNN::BackendConfig::Precision_High;
        config.backendConfig = &backend;
        handle->session = handle->interpreter->createSession(config);
        if (!handle->session) return nullptr;

        auto* shape = handle->input("im_shape");
        auto* image = handle->input("image");
        auto* scale = handle->input("scale_factor");
        if (!shape || !image || !scale) return nullptr;
        handle->interpreter->resizeTensor(shape, {1, 2});
        handle->interpreter->resizeTensor(image, {1, 3, kSide, kSide});
        handle->interpreter->resizeTensor(scale, {1, 2});
        handle->interpreter->resizeSession(handle->session);
        return handle.release();
    } catch (...) {
        return nullptr;
    }
}

extern "C" void entropia_layout_v4_destroy(Session* handle) noexcept {
    delete handle;
}

// On success return the number of rows in fetch_name_0; negative values identify
// the failed stage. All buffer sizes are the fixed official V4 model dimensions.
extern "C" int entropia_layout_v4_run(
    Session* handle, const float* pixels, const float* scale, float* boxes,
    int32_t* queries, float* relative, float* successor
) noexcept {
    try {
        const float shape[] = {kSide, kSide};
        // Always copy ALL inputs immediately before runSession, including the
        // constant shape, since MNN may reuse or alias input buffers internally.
        if (!copy_input(handle->input("im_shape"), shape, 2) ||
            !copy_input(handle->input("image"), pixels, 3 * kSide * kSide) ||
            !copy_input(handle->input("scale_factor"), scale, 2)) return -1;
        if (handle->interpreter->runSession(handle->session) != MNN::NO_ERROR) return -2;

        const auto* rows = handle->output("fetch_name_0");
        if (!rows || rows->dimensions() != 2 || rows->length(1) != kBoxValues) return -3;
        const int count = rows->length(0);
        if (count < 0 || count > kQueries || !copy_output(rows, boxes, count * kBoxValues) ||
            !copy_output(handle->output("fetch_name_2"), queries, kQueries) ||
            !copy_output(handle->output("fetch_name_3"), relative, kQueries * kQueries) ||
            !copy_output(handle->output("fetch_name_4"), successor, kQueries * kQueries)) return -3;
        // fetch_name_5 (warp parameters) is not needed for original-pixel boxes.
        return count;
    } catch (...) {
        return -4;
    }
}
