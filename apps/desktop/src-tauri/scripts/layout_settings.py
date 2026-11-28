"""PP-DocLayoutV3 settings shared by every EntropIA layout path.

OCRL (`layout_v3.py`), OCRH with GLM-OCR (`glm_ocr_local.py`) and OCRH with
PaddleOCR-VL (`paddle_vl_server.py`) must find the same boxes on the same
page. They used to differ: the first two ran the model with its own defaults
(score threshold 0.5, no NMS, no box merging), while PaddleOCR-VL applied its
pipeline's layout stage (threshold 0.3, NMS, per-class merging). Every path
now takes its layout options from here.

The post-processing options are those of PaddleOCR-VL 1.6
(`paddlex/configs/pipelines/PaddleOCR-VL-1.6.yaml`, SubModules.LayoutDetection).
The score threshold is the app's own: 0.4 by default, chosen on photographed
newspaper pages (0.3 adds margin strips and fragments, 0.5 drops real
headlines). The user can change it in Settings > Engines; Rust passes it to
each script as `--layout-threshold`.

No side effects on import: the scripts set up their environment first.
"""

import argparse

LAYOUT_MODEL = "PP-DocLayoutV3"

DEFAULT_THRESHOLD = 0.4
MIN_THRESHOLD = 0.1
MAX_THRESHOLD = 0.9

# PaddleOCR-VL 1.6's layout post-processing. Keys are PP-DocLayoutV3 class ids:
# "large" keeps the outer box of nested ones (3 chart, 5 display_formula,
# 6 doc_title, 15 inline_formula, 17 paragraph_title), "union" merges them.
LAYOUT_NMS = True
LAYOUT_UNCLIP_RATIO = [1.0, 1.0]
LARGE_CLASS_IDS = (3, 5, 6, 15, 17)
LAYOUT_MERGE_BBOXES_MODE = {
    class_id: ("large" if class_id in LARGE_CLASS_IDS else "union") for class_id in range(25)
}


def layout_threshold(value: str) -> float:
    """argparse type for `--layout-threshold`: a number in [0.1, 0.9]."""
    try:
        parsed = float(value)
    except ValueError:
        raise argparse.ArgumentTypeError(f"not a number: {value!r}") from None
    if not MIN_THRESHOLD <= parsed <= MAX_THRESHOLD:
        raise argparse.ArgumentTypeError(
            f"{parsed} is outside [{MIN_THRESHOLD}, {MAX_THRESHOLD}]"
        )
    return parsed


def add_threshold_argument(parser: argparse.ArgumentParser) -> None:
    parser.add_argument(
        "--layout-threshold",
        type=layout_threshold,
        default=DEFAULT_THRESHOLD,
        help=f"Minimum box score (default {DEFAULT_THRESHOLD}).",
    )


def detection_kwargs(threshold: float) -> dict:
    """Keyword arguments for `paddleocr.LayoutDetection`."""
    return {
        "model_name": LAYOUT_MODEL,
        "threshold": threshold,
        "layout_nms": LAYOUT_NMS,
        "layout_unclip_ratio": list(LAYOUT_UNCLIP_RATIO),
        "layout_merge_bboxes_mode": dict(LAYOUT_MERGE_BBOXES_MODE),
    }


def pipeline_kwargs(threshold: float) -> dict:
    """Keyword arguments for `paddleocr.PaddleOCRVL`'s layout stage."""
    return {
        "layout_threshold": threshold,
        "layout_nms": LAYOUT_NMS,
        "layout_unclip_ratio": list(LAYOUT_UNCLIP_RATIO),
        "layout_merge_bboxes_mode": dict(LAYOUT_MERGE_BBOXES_MODE),
    }
