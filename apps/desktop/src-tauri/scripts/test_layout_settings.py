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
import os
import subprocess
import sys
import tempfile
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

    def test_the_margin_is_a_tenth_of_each_side(self) -> None:
        self.assertEqual(settings.page_margins(2000, 1500), (200, 150))

    def test_a_box_found_on_the_padded_page_moves_back_onto_the_image(self) -> None:
        self.assertEqual(
            settings.unpadded_box([250.4, 170, 650, 470], 200, 150, 2000, 1500),
            (50, 20, 450, 320),
        )

    def test_a_box_reaching_into_the_margin_is_clipped_to_the_image(self) -> None:
        self.assertEqual(
            settings.unpadded_box([100, 100, 400, 1700], 200, 150, 2000, 1500),
            (0, 0, 200, 1500),
        )

    def test_a_box_entirely_inside_the_margin_is_dropped(self) -> None:
        self.assertIsNone(settings.unpadded_box([10, 10, 190, 140], 200, 150, 2000, 1500))

    def test_the_vl_pipeline_gets_the_same_options(self) -> None:
        self.assertEqual(settings.pipeline_kwargs(0.45), {
            "layout_threshold": 0.45,
            "layout_nms": True,
            "layout_unclip_ratio": [1.0, 1.0],
            "layout_merge_bboxes_mode": VL_MERGE_MODES,
        })


class FakeLayoutDetection:
    created: list[dict] = []
    # CUDA_VISIBLE_DEVICES as each model saw it when it was created.
    cuda_seen: list = []
    # Devices whose model cannot be created, and whose model fails every page.
    broken_load: set = set()
    broken_pages: set = set()
    # Pages no device can read.
    bad_pages: set = set()
    # What each page prediction received.
    inputs: list = []

    def __init__(self, **kwargs):
        FakeLayoutDetection.created.append(kwargs)
        FakeLayoutDetection.cuda_seen.append(os.environ.get("CUDA_VISIBLE_DEVICES"))
        self.device = kwargs.get("device")
        if self.device in FakeLayoutDetection.broken_load:
            raise RuntimeError(f"no {self.device}")

    def predict(self, page):
        path = getattr(page, "source", page)
        if os.path.basename(str(path)) in FakeLayoutDetection.bad_pages:
            raise ValueError(f"cannot read {path}")
        # The load-time smoke test reads a blank `probe.png`; a broken device
        # passes it and fails the real pages, as Paddle 3.2 does on some GPUs.
        if str(path).endswith("probe.png"):
            return []
        FakeLayoutDetection.inputs.append(page)
        if self.device in FakeLayoutDetection.broken_pages:
            raise RuntimeError("event_waiter_[1][0] shall not be nullptr")
        # On the 480x720 padded page: (10, 20, 110, 220) on the 400x600 image.
        return [{"boxes": [
            {"label": "text", "coordinate": [50, 80, 150, 280], "score": 0.9, "order": 1},
        ]}]


class FakePaddedPage:
    """`ImageOps.expand` result, also standing in for its numpy array."""

    def __init__(self, source, border, fill):
        self.source, self.border, self.fill = source, border, fill

    def __getitem__(self, _index):
        return self


class FakeImage:
    size = (400, 600)

    def __init__(self, source="page.png"):
        self.source = source

    def convert(self, _mode):
        return self

    def crop(self, _box):
        return self

    def save(self, buffer, format=None):
        buffer.write(b"png")


class FakeBlankImage:
    def save(self, path, format=None):
        Path(path).write_bytes(b"png")


@contextlib.contextmanager
def fake_runtime():
    """Fake paddleocr/paddle/PIL and a byte-backed stdout the script can rewrap."""
    FakeLayoutDetection.created = []
    FakeLayoutDetection.cuda_seen = []
    FakeLayoutDetection.broken_load = set()
    FakeLayoutDetection.broken_pages = set()
    FakeLayoutDetection.bad_pages = set()
    FakeLayoutDetection.inputs = []
    paddleocr = types.ModuleType("paddleocr")
    paddleocr.LayoutDetection = FakeLayoutDetection
    paddle = types.ModuleType("paddle")
    paddle.set_flags = lambda _flags: None
    pil = types.ModuleType("PIL")
    pil_image = types.ModuleType("PIL.Image")
    pil_image.open = lambda path: FakeImage(path)
    pil_image.new = lambda *_args: FakeBlankImage()
    pil.Image = pil_image
    pil_ops = types.ModuleType("PIL.ImageOps")
    pil_ops.expand = lambda image, border, fill: FakePaddedPage(image.source, border, fill)
    pil.ImageOps = pil_ops
    pil_stat = types.ModuleType("PIL.ImageStat")
    pil_stat.Stat = lambda _image: types.SimpleNamespace(median=[201, 190, 170])
    pil.ImageStat = pil_stat
    numpy = types.ModuleType("numpy")
    numpy.asarray = lambda value: value
    numpy.ascontiguousarray = lambda value: value
    fakes = {"paddleocr": paddleocr, "paddle": paddle, "PIL": pil, "PIL.Image": pil_image,
             "PIL.ImageOps": pil_ops, "PIL.ImageStat": pil_stat, "numpy": numpy}
    saved_env = dict(os.environ)
    saved_modules = {k: sys.modules.get(k) for k in fakes}
    saved_streams = (sys.stdout, sys.stderr, list(sys.argv))
    out = io.BytesIO()
    sys.modules.update(fakes)
    # The script rewraps these streams' buffers; holding the wrappers keeps a
    # garbage-collected wrapper from closing the buffer under the new one.
    fake_streams = (io.TextIOWrapper(out, encoding="utf-8"),
                    io.TextIOWrapper(io.BytesIO(), encoding="utf-8"))
    sys.stdout, sys.stderr = fake_streams
    try:
        yield out
    finally:
        sys.stdout, sys.stderr, sys.argv = saved_streams
        os.environ.clear()
        os.environ.update(saved_env)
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
    def run_script(self, name: str, *argv: str, broken_load=()) -> tuple[list[dict], dict]:
        with fake_runtime() as out:
            FakeLayoutDetection.broken_load = set(broken_load)
            script = load(name)
            sys.argv = [name, "page.png", *argv]
            script.recognize = lambda *_args: "texto"
            script.main()
            sys.stdout.flush()
            return FakeLayoutDetection.created, sentinel_json(out)

    def test_layout_v3_runs_on_the_gpu_when_asked(self) -> None:
        created, result = self.run_script("layout_v3", "--device", "gpu")

        self.assertEqual(created, [{**settings.detection_kwargs(0.4), "device": "gpu"}])
        self.assertNotEqual(FakeLayoutDetection.cuda_seen[0], "", "the GPU stays visible")
        self.assertEqual(result["actual_device"], "gpu")
        self.assertEqual(len(result["boxes"]), 1)

    def test_layout_v3_falls_back_to_the_cpu_when_the_gpu_cannot_load(self) -> None:
        created, result = self.run_script("layout_v3", "--device", "gpu", broken_load={"gpu"})

        self.assertEqual([c["device"] for c in created], ["gpu", "cpu"])
        self.assertEqual(result["actual_device"], "cpu")
        self.assertEqual(len(result["boxes"]), 1)

    def test_layout_v3_on_the_cpu_hides_the_gpu(self) -> None:
        created, result = self.run_script("layout_v3")

        self.assertEqual([c["device"] for c in created], ["cpu"])
        self.assertEqual(FakeLayoutDetection.cuda_seen, [""])
        self.assertEqual(result["actual_device"], "cpu")

    def test_layout_v3_detects_with_the_shared_options_and_given_threshold(self) -> None:
        created, result = self.run_script("layout_v3", "--layout-threshold", "0.35")

        self.assertEqual(created, [{**settings.detection_kwargs(0.35), "device": "cpu"}])
        self.assertEqual(len(result["boxes"]), 1)

    def test_layout_v3_detects_on_the_page_with_a_paper_coloured_margin(self) -> None:
        self.run_script("layout_v3")

        page = FakeLayoutDetection.inputs[-1]
        self.assertEqual(page.border, (40, 60, 40, 60))
        self.assertEqual(page.fill, (201, 190, 170))

    def test_layout_v3_returns_boxes_in_the_image_coordinates(self) -> None:
        _, result = self.run_script("layout_v3")

        self.assertEqual(result["boxes"][0]["bbox"], {"x": 10, "y": 20, "width": 100, "height": 200})
        self.assertEqual((result["image_width"], result["image_height"]), (400, 600))

    def test_glm_ocr_local_detects_on_the_padded_page_and_reads_image_coordinates(self) -> None:
        _, result = self.run_script("glm_ocr_local", "--server-url", "http://127.0.0.1:1")

        self.assertEqual(FakeLayoutDetection.inputs[-1].border, (40, 60, 40, 60))
        self.assertEqual(result["blocks"][0]["bbox"], {"x": 10, "y": 20, "width": 100, "height": 200})

    def test_layout_v3_uses_the_default_threshold_without_the_option(self) -> None:
        created, _ = self.run_script("layout_v3")

        self.assertEqual(created[0]["threshold"], settings.DEFAULT_THRESHOLD)

    def test_glm_ocr_local_detects_with_the_shared_options_and_given_threshold(self) -> None:
        created, result = self.run_script(
            "glm_ocr_local", "--server-url", "http://127.0.0.1:1", "--layout-threshold", "0.35"
        )

        self.assertEqual(created, [{**settings.detection_kwargs(0.35), "device": "cpu"}])
        self.assertEqual([b["content"] for b in result["blocks"]], ["texto"])

    def test_glm_ocr_local_reads_the_given_boxes_without_loading_the_layout_model(self) -> None:
        boxes = {"boxes": [
            {"label": "doc_title", "category": "title",
             "bbox": {"x": 5, "y": 6, "width": 100, "height": 40}, "confidence": 0.8, "order": 2},
            {"label": "text", "category": "plain_text",
             "bbox": {"x": 300, "y": 500, "width": 200, "height": 200}, "confidence": 0.7, "order": 1},
        ]}
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "boxes.json"
            path.write_text(json.dumps(boxes), encoding="utf-8")
            created, result = self.run_script(
                "glm_ocr_local", "--server-url", "http://127.0.0.1:1", "--layout-json", str(path)
            )

        self.assertEqual(created, [])
        self.assertEqual([b["label"] for b in result["blocks"]], ["text", "doc_title"])
        # Clipped to the 400x600 image, in pixels.
        self.assertEqual(result["blocks"][0]["bbox"], {"x": 300, "y": 500, "width": 100, "height": 100})
        self.assertEqual(result["regions"][1]["confidence"], 0.8)
        self.assertEqual(result["text"], "texto\n\n## texto")



class ServerTests(unittest.TestCase):
    """layout_server.py: one loaded model, one JSON line per request."""

    def serve(self, *requests, device="cpu", broken_pages=(), bad_pages=()):
        with fake_runtime() as out:
            FakeLayoutDetection.broken_pages = set(broken_pages)
            FakeLayoutDetection.bad_pages = set(bad_pages)
            sys.modules.pop("layout_v3", None)
            server = load("layout_server")
            stdin = io.StringIO("".join(
                (r if isinstance(r, str) else json.dumps(r)) + "\n" for r in requests
            ))
            server.serve(stdin, device, 0.4)
            sys.stdout.flush()
            lines = [json.loads(line) for line in out.getvalue().decode("utf-8").splitlines()]
            return FakeLayoutDetection.created, lines

    def test_it_loads_the_model_once_and_answers_every_page(self) -> None:
        created, lines = self.serve(
            {"image_path": "a.png", "threshold": 0.4},
            {"image_path": "b.png", "threshold": 0.4},
        )

        self.assertEqual(created, [{**settings.detection_kwargs(0.4), "device": "cpu"}])
        self.assertEqual(lines[0], {"ready": True})
        self.assertEqual(len(lines), 3)
        for line in lines[1:]:
            self.assertEqual(line["result"]["method"], "layout_v3")
            self.assertEqual(len(line["result"]["boxes"]), 1)

    def test_a_gpu_server_answers_every_page_on_the_gpu(self) -> None:
        created, lines = self.serve(
            {"image_path": "a.png", "threshold": 0.4},
            {"image_path": "b.png", "threshold": 0.4},
            device="gpu",
        )

        self.assertEqual([c["device"] for c in created], ["gpu"])
        self.assertEqual([line["result"]["actual_device"] for line in lines[1:]], ["gpu", "gpu"])

    def test_a_gpu_that_fails_a_page_the_cpu_reads_moves_the_server_to_the_cpu(self) -> None:
        created, lines = self.serve(
            {"image_path": "a.png", "threshold": 0.4},
            {"image_path": "b.png", "threshold": 0.4},
            device="gpu",
            broken_pages={"gpu"},
        )

        # The GPU model loads and passes its smoke test, fails the first page,
        # and the CPU model reads both.
        self.assertEqual([c["device"] for c in created], ["gpu", "cpu"])
        self.assertEqual([line["result"]["actual_device"] for line in lines[1:]], ["cpu", "cpu"])

    def test_a_page_no_device_can_read_keeps_the_server_on_the_gpu(self) -> None:
        _, lines = self.serve(
            {"image_path": "bad.png", "threshold": 0.4},
            {"image_path": "b.png", "threshold": 0.4},
            device="gpu",
            bad_pages={"bad.png"},
        )

        self.assertIn("error", lines[1])
        self.assertEqual(lines[2]["result"]["actual_device"], "gpu")

    def test_a_new_threshold_reloads_the_model_with_it(self) -> None:
        created, lines = self.serve(
            {"image_path": "a.png", "threshold": 0.35},
            {"image_path": "b.png", "threshold": 0.35},
        )

        self.assertEqual([c["threshold"] for c in created], [0.4, 0.35])
        self.assertTrue(all("result" in line for line in lines[1:]))

    def test_a_bad_request_is_answered_with_an_error_and_the_server_goes_on(self) -> None:
        _, lines = self.serve(
            "not json",
            {"threshold": 0.4},
            {"image_path": "a.png", "threshold": 2},
            {"image_path": "b.png"},
        )

        self.assertEqual([("error" in line) for line in lines[1:]], [True, True, True, False])
        self.assertEqual(lines[-1]["result"]["image_width"], 400)

    def test_a_non_ascii_image_path_arrives_intact_through_the_pipe(self) -> None:
        # Rust writes the request as UTF-8; a piped stdin on Windows defaults to
        # the ANSI code page, which would turn "Agustín" into a wrong path.
        fakes = {
            "paddleocr/__init__.py": (
                "import os\n"
                "class LayoutDetection:\n"
                "    def __init__(self, **kwargs): pass\n"
                # The page arrives as an array; `PIL.Image.open` below checks the path.
                "    def predict(self, page):\n"
                "        return [{'boxes': [{'label': 'text', 'coordinate': [1, 1, 50, 50],"
                " 'score': 0.9, 'order': 1}]}]\n"
            ),
            "PIL/__init__.py": "",
            "PIL/Image.py": (
                "import os\n"
                "class _Image:\n"
                "    size = (100, 100)\n"
                "    def convert(self, _mode): return self\n"
                "def open(path):\n"
                "    if not os.path.exists(path): raise FileNotFoundError(path)\n"
                "    return _Image()\n"
            ),
            "PIL/ImageOps.py": "def expand(image, border, fill): return image\n",
            "PIL/ImageStat.py": (
                "class Stat:\n"
                "    def __init__(self, _image): self.median = [255, 255, 255]\n"
            ),
            "numpy/__init__.py": (
                "class _Array:\n"
                "    def __getitem__(self, _index): return self\n"
                "def asarray(_value): return _Array()\n"
                "def ascontiguousarray(value): return value\n"
            ),
        }
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            for name, source in fakes.items():
                (root / "fakes" / name).parent.mkdir(parents=True, exist_ok=True)
                (root / "fakes" / name).write_text(source, encoding="utf-8")
            image = root / "Agustín Ñandú" / "página.png"
            image.parent.mkdir()
            image.write_bytes(b"png")
            env = {k: v for k, v in os.environ.items()
                   if k not in ("PYTHONUTF8", "PYTHONIOENCODING")}
            env["PYTHONPATH"] = str(root / "fakes")
            request = json.dumps({"image_path": str(image), "threshold": 0.4},
                                 ensure_ascii=False) + "\n"
            done = subprocess.run(
                [sys.executable, str(HERE / "layout_server.py")],
                input=request.encode("utf-8"), capture_output=True, env=env, timeout=60,
            )

        lines = [json.loads(line) for line in done.stdout.decode("utf-8").splitlines()]
        self.assertEqual(lines[0], {"ready": True})
        self.assertIn("result", lines[1], lines[1])
        self.assertEqual(len(lines[1]["result"]["boxes"]), 1)


if __name__ == "__main__":
    unittest.main()
