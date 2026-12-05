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

`layout_v3.py` (and `layout_server.py` through it) and `glm_ocr_local.py` run
the model on the page with a margin around it (`padded_page`), and move its
boxes back onto the image (`unpadded_box`). PaddleOCR-VL's pipeline takes an
image file, so `paddle_vl_server.py` hands it a temporary padded copy and moves
the boxes in its output back the same way. Trained on whole pages, the model
misses most of the body of an article cropped edge to edge: one crop of a 1942
newspaper page gave 9 boxes, covering 27% of the image, and the same crop with
a 10% margin gave 35 boxes, covering 73%. Pages that already have a margin
come out about the same. The margin never reaches the archive: the stored
image and the boxes' coordinates are those of the original image.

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


# Margin added to each side, as a fraction of the image's width or height.
# Measured on eight photos of newspaper pages: 5-20% all fix edge-to-edge
# crops; 25% starts losing boxes on crops that keep neighbouring columns.
LAYOUT_MARGIN = 0.10


def page_margins(width: int, height: int) -> tuple[int, int]:
    """The horizontal and vertical margin, in pixels, for an image this size."""
    return round(width * LAYOUT_MARGIN), round(height * LAYOUT_MARGIN)


def padded_page(image):
    """The page the layout model reads: `image` with a margin of its own paper
    colour on every side, as a BGR array, and the margins (dx, dy).

    The median colour is the paper's: text covers far less of a page than the
    background does.
    """
    import numpy as np
    from PIL import ImageOps, ImageStat

    rgb = image.convert("RGB")
    dx, dy = page_margins(*rgb.size)
    fill = tuple(int(value) for value in ImageStat.Stat(rgb).median)
    padded = ImageOps.expand(rgb, border=(dx, dy, dx, dy), fill=fill)
    # Paddle reads arrays in OpenCV's BGR order, as it reads image files.
    return np.ascontiguousarray(np.asarray(padded)[:, :, ::-1]), dx, dy


def unpadded_box(coordinate, dx: int, dy: int, width: int, height: int):
    """A box found on the padded page, as (x1, y1, x2, y2) on the original
    `width` x `height` image, clipped to it; None when nothing of it is left."""
    x1, y1, x2, y2 = [int(round(float(value))) for value in coordinate]
    x1, y1 = max(0, x1 - dx), max(0, y1 - dy)
    x2, y2 = min(width, x2 - dx), min(height, y2 - dy)
    if x2 <= x1 or y2 <= y1:
        return None
    return x1, y1, x2, y2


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
