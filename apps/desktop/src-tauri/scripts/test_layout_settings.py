#!/usr/bin/env python3
"""Every layout path builds PP-DocLayoutV3 with the same options.

Runs without Paddle or Pillow: fake `paddleocr` and `PIL` modules record what
the scripts ask for.
"""

from __future__ import annotations

import argparse
import contextlib
import importlib.util
import io
import json
import sys
import types
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent


def load(name: str):
    spec = importlib.util.spec_from_file_location(name, HERE / f"{name}.py")
    assert spec is not None and spec.loader is not None
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


settings = load("layout_settings")

# PaddleOCR-VL 1.6's LayoutDetection submodule (PaddleOCR-VL-1.6.yaml).
VL_MERGE_MODES = {
    0: "union", 1: "union", 2: "union", 3: "large", 4: "union", 5: "large", 6: "large",
    7: "union", 8: "union", 9: "union", 10: "union", 11: "union", 12: "union", 13: "union",
    14: "union", 15: "large", 16: "union", 17: "large", 18: "union", 19: "union",
    20: "union", 21: "union", 22: "union", 23: "union", 24: "union",
}


class SettingsTests(unittest.TestCase):
    def parse(self, *argv: str) -> argparse.Namespace:
        parser = argparse.ArgumentParser()
        settings.add_threshold_argument(parser)
        return parser.parse_args(list(argv))

    def test_the_default_threshold_is_0_4(self) -> None:
        self.assertEqual(self.parse().layout_threshold, 0.4)

    def test_a_threshold_inside_the_range_is_taken(self) -> None:
        self.assertEqual(self.parse("--layout-threshold", "0.3").layout_threshold, 0.3)

    def test_a_threshold_outside_the_range_or_not_a_number_is_refused(self) -> None:
        for bad in ("0.05", "0.95", "abc"):
            with self.subTest(bad=bad), contextlib.redirect_stderr(io.StringIO()):
                with self.assertRaises(SystemExit):
                    self.parse("--layout-threshold", bad)

    def test_detection_uses_paddleocr_vl_post_processing_with_the_threshold(self) -> None:
        self.assertEqual(settings.detection_kwargs(0.45), {
            "model_name": "PP-DocLayoutV3",
            "threshold": 0.45,
            "layout_nms": True,
            "layout_unclip_ratio": [1.0, 1.0],
            "layout_merge_bboxes_mode": VL_MERGE_MODES,
        })

    def test_the_vl_pipeline_gets_the_same_options(self) -> None:
        self.assertEqual(settings.pipeline_kwargs(0.45), {
            "layout_threshold": 0.45,
            "layout_nms": True,
            "layout_unclip_ratio": [1.0, 1.0],
            "layout_merge_bboxes_mode": VL_MERGE_MODES,
        })


class FakeLayoutDetection:
    created: list[dict] = []

    def __init__(self, **kwargs):
        FakeLayoutDetection.created.append(kwargs)

    def predict(self, _path):
        return [{"boxes": [
            {"label": "text", "coordinate": [10, 20, 110, 220], "score": 0.9, "order": 1},
        ]}]


class FakeImage:
    size = (400, 600)

    def convert(self, _mode):
        return self

    def crop(self, _box):
        return self

    def save(self, buffer, format=None):
        buffer.write(b"png")


@contextlib.contextmanager
def fake_runtime():
    """Fake paddleocr/PIL and a byte-backed stdout the script can rewrap."""
    FakeLayoutDetection.created = []
    paddleocr = types.ModuleType("paddleocr")
    paddleocr.LayoutDetection = FakeLayoutDetection
    pil = types.ModuleType("PIL")
    pil_image = types.ModuleType("PIL.Image")
    pil_image.open = lambda _path: FakeImage()
    pil.Image = pil_image
    saved_modules = {k: sys.modules.get(k) for k in ("paddleocr", "PIL", "PIL.Image")}
    saved_streams = (sys.stdout, sys.stderr, list(sys.argv))
    out = io.BytesIO()
    sys.modules.update({"paddleocr": paddleocr, "PIL": pil, "PIL.Image": pil_image})
    # The script rewraps these streams' buffers; holding the wrappers keeps a
    # garbage-collected wrapper from closing the buffer under the new one.
    fake_streams = (io.TextIOWrapper(out, encoding="utf-8"),
                    io.TextIOWrapper(io.BytesIO(), encoding="utf-8"))
    sys.stdout, sys.stderr = fake_streams
    try:
        yield out
    finally:
        sys.stdout, sys.stderr, sys.argv = saved_streams
        for key, module in saved_modules.items():
            if module is None:
                sys.modules.pop(key, None)
            else:
                sys.modules[key] = module


def sentinel_json(out: io.BytesIO) -> dict:
    lines = out.getvalue().decode("utf-8").splitlines()
    begin = lines.index("===VL_JSON_BEGIN===")
    return json.loads(lines[begin + 1])


class ScriptTests(unittest.TestCase):
    def run_script(self, name: str, *argv: str) -> tuple[list[dict], dict]:
        with fake_runtime() as out:
            script = load(name)
            sys.argv = [name, "page.png", *argv]
            script.recognize = lambda *_args: "texto"
            script.main()
            sys.stdout.flush()
            return FakeLayoutDetection.created, sentinel_json(out)

    def test_layout_v3_detects_with_the_shared_options_and_given_threshold(self) -> None:
        created, result = self.run_script("layout_v3", "--layout-threshold", "0.35")

        self.assertEqual(created, [{**settings.detection_kwargs(0.35), "device": "cpu"}])
        self.assertEqual(len(result["boxes"]), 1)

    def test_layout_v3_uses_the_default_threshold_without_the_option(self) -> None:
        created, _ = self.run_script("layout_v3")

        self.assertEqual(created[0]["threshold"], settings.DEFAULT_THRESHOLD)

    def test_glm_ocr_local_detects_with_the_shared_options_and_given_threshold(self) -> None:
        created, result = self.run_script(
            "glm_ocr_local", "--server-url", "http://127.0.0.1:1", "--layout-threshold", "0.35"
        )

        self.assertEqual(created, [{**settings.detection_kwargs(0.35), "device": "cpu"}])
        self.assertEqual([b["content"] for b in result["blocks"]], ["texto"])


if __name__ == "__main__":
    unittest.main()
