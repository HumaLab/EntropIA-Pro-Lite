#!/usr/bin/env python3
"""EntropIA layout-only subprocess: PP-DocLayoutV3 boxes in reading order.

Runs the same layout model the GLM-OCR engine uses, without any recognition.
The lightweight OCRH path (plain PaddleOCR) reads text segment by segment
from these boxes instead of the full page, so columns come out in order.

Usage:
    python layout_v3.py <image_path> [--device cpu] [--layout-threshold 0.4]

Output (stdout): sentinelled JSON, one entry per box:
    {"method": "layout_v3", "image_width": W, "image_height": H,
     "actual_device": "cpu",
     "boxes": [{"label": ..., "category": ..., "bbox": {"x","y","width","height"},
                "confidence": ..., "order": ...}]}
Exit codes: 0=success, 1=error (sentinelled {"error": ...} on stdout).
"""

import os

# The device (`configure_device`) is set up in `main`, before paddle is
# imported; these flags hold for both.
os.environ.setdefault("FLAGS_use_mkldnn", "1")
os.environ.setdefault("FLAGS_enable_pir_api", "0")
os.environ.setdefault("PADDLE_PDX_DISABLE_MODEL_SOURCE_CHECK", "True")

import argparse  # noqa: E402
import io  # noqa: E402
import json  # noqa: E402
import sys  # noqa: E402
import time  # noqa: E402
import traceback  # noqa: E402
import warnings  # noqa: E402

warnings.filterwarnings("ignore")
sys.stdout = io.TextIOWrapper(sys.stdout.buffer, encoding="utf-8", line_buffering=True)
sys.stderr = io.TextIOWrapper(sys.stderr.buffer, encoding="utf-8", line_buffering=True)

SENTINEL_BEGIN = "===VL_JSON_BEGIN==="
SENTINEL_END = "===VL_JSON_END==="

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import layout_settings  # noqa: E402


def map_label_to_category(label: str) -> str:
    """Map PP-DocLayoutV3 labels to Rust LayoutCategory-like names.

    Mirrors glm_ocr_local.py so both engines agree on what each box is.
    """
    return {
        "doc_title": "title",
        "paragraph_title": "title",
        "image": "figure",
        "chart": "figure",
        "table": "table",
        "figure_title": "caption",
        "header": "header",
        "header_image": "header",
        "footer": "footer",
        "footer_image": "footer",
        "number": "footer",
        "footnote": "footnote",
        "vision_footnote": "footnote",
        "reference": "reference",
        "reference_content": "reference",
        "algorithm": "code",
    }.get(label, "plain_text")


def detect_boxes(layout, image_path: str, device: str) -> dict:
    """Run a loaded `LayoutDetection` on one image; the payload `main` prints.

    The model reads the page with a margin around it (`layout_settings.padded_page`);
    the boxes come back in the image's own coordinates.
    """
    from PIL import Image

    image = Image.open(image_path).convert("RGB")
    width, height = image.size
    page, dx, dy = layout_settings.padded_page(image)

    boxes = []
    for res in layout.predict(page):
        boxes.extend(res["boxes"])

    out_boxes = []
    for index, box in enumerate(boxes):
        label = str(box.get("label") or "text")
        kept = layout_settings.unpadded_box(
            box.get("coordinate") or [0, 0, 0, 0], dx, dy, width, height
        )
        if kept is None:
            continue
        x1, y1, x2, y2 = kept
        raw_order = box.get("order")
        out_boxes.append({
            "label": label,
            "category": map_label_to_category(label),
            "bbox": {"x": x1, "y": y1, "width": x2 - x1, "height": y2 - y1},
            "confidence": round(float(box.get("score") or 0.0), 4),
            "order": int(raw_order) if raw_order is not None else index + 1,
        })
    out_boxes.sort(key=lambda b: b["order"])

    return {
        "method": "layout_v3",
        "image_width": width,
        "image_height": height,
        "actual_device": device,
        "boxes": out_boxes,
    }


def configure_device(device: str) -> str:
    """Environment for running the layout on `device` ("cpu" or "gpu"; anything
    else is "cpu"). Must run before paddle is imported.

    The CPU run hides the GPU from Paddle. The GPU run, which the app asks for
    only with an NVIDIA card and the CUDA runtime, turns oneDNN off (CPU-only;
    mixed into a CUDA run, Paddle 3.2 fails inference) and lets Paddle take
    VRAM as it needs it, so llama-server keeps the rest.
    """
    if device != "gpu":
        os.environ["CUDA_VISIBLE_DEVICES"] = ""
        return "cpu"
    os.environ["FLAGS_use_mkldnn"] = "0"
    os.environ.setdefault("FLAGS_allocator_strategy", "auto_growth")
    return "gpu"


def _smoke_test(layout) -> None:
    """Read a blank page: a GPU model can load while its inference is broken."""
    import tempfile

    from PIL import Image

    with tempfile.TemporaryDirectory() as tmp:
        probe = os.path.join(tmp, "probe.png")
        Image.new("RGB", (64, 64), "white").save(probe)
        list(layout.predict(probe))


def _cpu_flags_on() -> None:
    """oneDNN back on for a CPU model loaded after a GPU run turned it off."""
    try:
        import paddle

        paddle.set_flags({"FLAGS_use_mkldnn": True})
    except Exception:  # noqa: BLE001 - only a speed-up
        pass


def load_layout(threshold: float, device: str):
    """PP-DocLayoutV3 with the options every EntropIA layout path shares, and
    the device it runs on: a GPU that cannot load it or fails a blank page
    falls back to the CPU."""
    from paddleocr import LayoutDetection

    kwargs = layout_settings.detection_kwargs(threshold)
    if device == "gpu":
        try:
            layout = LayoutDetection(**kwargs, device="gpu")
            _smoke_test(layout)
            return layout, "gpu"
        except Exception as exc:  # noqa: BLE001 - the CPU still reads the page
            sys.stderr.write(
                f"[layout_v3] GPU unusable ({type(exc).__name__}: {exc}); layout runs on the CPU\n"
            )
            _cpu_flags_on()
    return LayoutDetection(**kwargs, device="cpu"), "cpu"


def main() -> None:
    parser = argparse.ArgumentParser(description="EntropIA layout-only subprocess")
    parser.add_argument("image_path")
    parser.add_argument("--device", default="cpu")
    layout_settings.add_threshold_argument(parser)
    args = parser.parse_args()

    try:
        started = time.time()
        layout, device = load_layout(args.layout_threshold, configure_device(args.device))
        result = detect_boxes(layout, args.image_path, device)
        sys.stderr.write(
            f"[layout_v3] Layout: {len(result['boxes'])} boxes ({time.time() - started:.1f}s)\n"
        )
        sys.stdout.write(f"{SENTINEL_BEGIN}\n{json.dumps(result, ensure_ascii=False)}\n{SENTINEL_END}\n")
        sys.stdout.flush()
        sys.stderr.write(f"[layout_v3] Done: {len(result['boxes'])} boxes, total {time.time() - started:.1f}s\n")
    except Exception as exc:  # noqa: BLE001 - reported to Rust as structured JSON
        tb = traceback.format_exc()
        message = f"{type(exc).__name__}: {exc}"
        sys.stderr.write(f"Error: {message}\nTraceback:\n{tb}\n")
        error = {"error": message, "exception_type": type(exc).__name__,
                 "traceback_tail": "\n".join(tb.splitlines()[-12:])}
        sys.stdout.write(f"{SENTINEL_BEGIN}\n{json.dumps(error, ensure_ascii=False)}\n{SENTINEL_END}\n")
        sys.stdout.flush()
        sys.exit(1)


if __name__ == "__main__":
    main()
