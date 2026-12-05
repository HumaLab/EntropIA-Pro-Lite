#!/usr/bin/env python3
"""Tests for paddle_vl_server.py (no Paddle or OpenAI client needed)."""

from __future__ import annotations

import asyncio
import contextlib
import importlib.util
import inspect
import io
import json
import os
import sys
import tempfile
import types
import unittest
from pathlib import Path
from types import SimpleNamespace

SCRIPT = Path(__file__).resolve().parent / "paddle_vl_server.py"
_spec = importlib.util.spec_from_file_location("paddle_vl_server", SCRIPT)
assert _spec is not None and _spec.loader is not None
server = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(server)


def chunk(content=None, finish=None):
    delta = SimpleNamespace(content=content)
    return SimpleNamespace(choices=[SimpleNamespace(delta=delta, finish_reason=finish)])


class AsyncChunks:
    def __init__(self, chunks):
        self._chunks = list(chunks)

    def __aiter__(self):
        return self

    async def __anext__(self):
        if not self._chunks:
            raise StopAsyncIteration
        return self._chunks.pop(0)


class StreamedCreateTests(unittest.TestCase):
    def test_a_plain_request_is_streamed_and_returned_whole(self) -> None:
        calls = []

        async def original(_self, *args, **kwargs):
            calls.append(kwargs)
            return AsyncChunks([
                chunk("Hola "),
                SimpleNamespace(choices=[]),
                chunk("mundo"),
                chunk(None, "stop"),
            ])

        create = server._streamed_create(original)
        result = asyncio.run(create(None, model="m", messages=[]))

        self.assertEqual(calls, [{"model": "m", "messages": [], "stream": True}])
        self.assertEqual(result.choices[0].message.content, "Hola mundo")
        self.assertEqual(result.choices[0].finish_reason, "stop")

    def test_a_request_that_already_streams_is_left_alone(self) -> None:
        sentinel = object()

        async def original(_self, *args, **kwargs):
            return sentinel

        create = server._streamed_create(original)
        result = asyncio.run(create(None, stream=True))

        self.assertIs(result, sentinel)


class FakePipeline:
    def __init__(self, device="cpu", vl_rec_backend=None, vl_rec_server_url=None,
                 vl_rec_max_concurrency=1, use_queues=True, layout_threshold=None,
                 layout_nms=None, layout_unclip_ratio=None, layout_merge_bboxes_mode=None):
        self.kwargs = {
            "device": device,
            "vl_rec_backend": vl_rec_backend,
            "vl_rec_server_url": vl_rec_server_url,
            "vl_rec_max_concurrency": vl_rec_max_concurrency,
            "use_queues": use_queues,
            "layout_threshold": layout_threshold,
            "layout_nms": layout_nms,
            "layout_unclip_ratio": layout_unclip_ratio,
            "layout_merge_bboxes_mode": layout_merge_bboxes_mode,
        }


class OldPipeline:
    def __init__(self, device="cpu", layout_threshold=None):
        self.device = device
        self.layout_threshold = layout_threshold


class BackendTests(unittest.TestCase):
    def test_the_server_backend_points_at_the_v1_api(self) -> None:
        kwargs = server._llama_backend_kwargs("http://127.0.0.1:5000/", 4)

        self.assertEqual(kwargs["vl_rec_backend"], "llama-cpp-server")
        self.assertEqual(kwargs["vl_rec_server_url"], "http://127.0.0.1:5000/v1")
        self.assertEqual(kwargs["vl_rec_max_concurrency"], 4)

    def test_the_pipeline_gets_the_server_over_paddle_vl_defaults(self) -> None:
        create = server._with_options(
            FakePipeline, server._llama_backend_kwargs("http://127.0.0.1:5000", 4)
        )
        # paddle_vl.py filters its options by this signature.
        self.assertIn("use_queues", inspect.signature(create).parameters)

        pipeline = create(device="cpu", use_queues=False, vl_rec_max_concurrency=1)

        self.assertEqual(pipeline.kwargs["vl_rec_backend"], "llama-cpp-server")
        self.assertEqual(pipeline.kwargs["vl_rec_server_url"], "http://127.0.0.1:5000/v1")
        self.assertEqual(pipeline.kwargs["vl_rec_max_concurrency"], 4)
        self.assertFalse(pipeline.kwargs["use_queues"])

    def test_a_paddleocr_without_server_support_is_refused(self) -> None:
        with self.assertRaises(RuntimeError):
            server._with_options(OldPipeline, server._llama_backend_kwargs("http://x", 1))


class ArgumentTests(unittest.TestCase):
    def test_the_wrapper_options_are_taken_out_of_paddle_vl_arguments(self) -> None:
        options, rest = server._split_args([
            "page.png", "--device", "cpu",
            "--vl-server-url", "http://127.0.0.1:5000", "--vl-max-concurrency", "4",
        ])

        self.assertEqual(options.image_path, "page.png")
        self.assertEqual(options.vl_server_url, "http://127.0.0.1:5000")
        self.assertEqual(options.vl_max_concurrency, 4)
        self.assertEqual(rest, ["--device", "cpu"])

    def test_the_layout_threshold_is_a_wrapper_option_with_the_shared_default(self) -> None:
        options, rest = server._split_args(["page.png", "--layout-threshold", "0.35"])
        self.assertEqual(options.layout_threshold, 0.35)
        self.assertIsNone(options.vl_server_url)
        self.assertEqual(rest, [])

        default, _ = server._split_args(["page.png"])
        self.assertEqual(default.layout_threshold, server.layout_settings.DEFAULT_THRESHOLD)


class LayoutOptionTests(unittest.TestCase):
    def test_the_pipeline_gets_the_shared_layout_options_with_the_server(self) -> None:
        options = server._pipeline_options(
            server._split_args(["p.png", "--vl-server-url", "http://x", "--layout-threshold", "0.35"])[0]
        )
        pipeline = server._with_options(FakePipeline, options)(device="cpu")

        for key, value in server.layout_settings.pipeline_kwargs(0.35).items():
            self.assertEqual(pipeline.kwargs[key], value, key)
        self.assertEqual(pipeline.kwargs["vl_rec_backend"], "llama-cpp-server")

    def test_without_a_server_recognition_stays_in_paddle_and_layout_is_shared(self) -> None:
        options = server._pipeline_options(server._split_args(["p.png", "--device", "gpu"])[0])
        pipeline = server._with_options(FakePipeline, options)(device="gpu")

        self.assertIsNone(pipeline.kwargs["vl_rec_backend"])
        self.assertEqual(pipeline.kwargs["layout_threshold"], 0.4)
        self.assertEqual(pipeline.kwargs["layout_nms"], True)

    def test_a_paddleocr_without_server_support_still_runs_without_a_server(self) -> None:
        create = server._with_options(OldPipeline, {"layout_threshold": 0.4})
        self.assertEqual(create(device="cpu").layout_threshold, 0.4)


def sentinel(payload: dict) -> str:
    return f"===VL_JSON_BEGIN===\n{json.dumps(payload, ensure_ascii=False)}\n===VL_JSON_END===\n"


def payload_on_padded_page() -> dict:
    """paddle_vl.py output for a 400x600 image read with a (40, 60) margin."""
    return {
        "text": "Título\n\ntexto",
        "method": "paddle_vl",
        "blocks": [
            {"label": "doc_title", "content": "Título",
             "bbox": {"x": 50, "y": 80, "width": 100, "height": 40}, "order": 1, "group_id": 0},
            # Reaches past the right and bottom edges of the image.
            {"label": "text", "content": "texto",
             "bbox": {"x": 400, "y": 600, "width": 70, "height": 100}, "order": 2, "group_id": 0},
        ],
        "regions": [
            {"category": "title", "bbox": {"x": 50, "y": 80, "width": 100, "height": 40}, "confidence": 0.9},
            # Entirely in the margin.
            {"category": "plain_text", "bbox": {"x": 5, "y": 5, "width": 20, "height": 20}, "confidence": 0.5},
        ],
        "image_width": 480,
        "image_height": 720,
        "actual_device": "cpu",
    }


class MarginTests(unittest.TestCase):
    """PaddleOCR-VL reads the page with the shared layout margin; its boxes
    come back in the original image's coordinates."""

    def unpad(self, payload: dict) -> dict:
        return server._unpadded_payload(payload, 40, 60, 400, 600)

    def test_boxes_move_back_onto_the_original_image(self) -> None:
        result = self.unpad(payload_on_padded_page())

        self.assertEqual(result["blocks"][0]["bbox"], {"x": 10, "y": 20, "width": 100, "height": 40})
        self.assertEqual(result["regions"][0]["bbox"], {"x": 10, "y": 20, "width": 100, "height": 40})

    def test_a_block_reaching_into_the_margin_is_clipped_and_keeps_its_text(self) -> None:
        block = self.unpad(payload_on_padded_page())["blocks"][1]

        self.assertEqual(block["bbox"], {"x": 360, "y": 540, "width": 40, "height": 60})
        self.assertEqual(block["content"], "texto")

    def test_a_region_entirely_in_the_margin_is_dropped(self) -> None:
        self.assertEqual(len(self.unpad(payload_on_padded_page())["regions"]), 1)

    def test_the_payload_reports_the_original_image_size_and_the_same_text(self) -> None:
        result = self.unpad(payload_on_padded_page())

        self.assertEqual((result["image_width"], result["image_height"]), (400, 600))
        self.assertEqual(result["text"], "Título\n\ntexto")

    def test_an_error_payload_is_left_as_it_is(self) -> None:
        self.assertEqual(self.unpad({"error": "boom"}), {"error": "boom"})

    def test_main_reads_the_padded_page_and_prints_original_coordinates(self) -> None:
        seen = {}
        script = types.ModuleType("paddle_vl")

        def fake_main():
            seen["argv"] = list(sys.argv)
            sys.stdout.write("noise from a library\n" + sentinel(payload_on_padded_page()))
            sys.stdout.flush()

        script.main = fake_main
        paddleocr = types.ModuleType("paddleocr")
        paddleocr.PaddleOCRVL = FakePipeline
        out = io.BytesIO()
        saved = (sys.argv, sys.stdout, sys.modules.get("paddleocr"))
        saved_load, saved_pad = server._load_paddle_vl, server._padded_copy
        def load():
            # Like paddle_vl.py at import: the wrapper it replaces is dropped.
            sys.stdout = io.TextIOWrapper(sys.stdout.buffer, encoding="utf-8")
            import gc

            gc.collect()
            return script

        server._load_paddle_vl = load
        server._padded_copy = lambda path, tmp: (os.path.join(tmp, "padded.png"), 40, 60, 400, 600)
        sys.modules["paddleocr"] = paddleocr
        stdout = io.TextIOWrapper(out, encoding="utf-8")
        sys.argv, sys.stdout = ["paddle_vl_server.py", "página.png", "--device", "cpu"], stdout
        try:
            with contextlib.redirect_stderr(io.StringIO()):
                server.main()
        finally:
            sys.argv, sys.stdout = saved[0], saved[1]
            server._load_paddle_vl, server._padded_copy = saved_load, saved_pad
            if saved[2] is None:
                sys.modules.pop("paddleocr", None)
            else:
                sys.modules["paddleocr"] = saved[2]

        self.assertTrue(seen["argv"][1].endswith("padded.png"), seen["argv"])
        self.assertEqual(seen["argv"][2:], ["--device", "cpu"])
        printed = out.getvalue().decode("utf-8")
        self.assertIn("noise from a library", printed)
        lines = printed.splitlines()
        result = json.loads(lines[lines.index("===VL_JSON_BEGIN===") + 1])
        self.assertEqual(result["blocks"][0]["bbox"], {"x": 10, "y": 20, "width": 100, "height": 40})
        self.assertEqual(result["blocks"][0]["content"], "Título")

    @unittest.skipUnless(importlib.util.find_spec("PIL"), "needs Pillow")
    def test_the_padded_copy_adds_the_shared_margin_in_the_paper_colour(self) -> None:
        from PIL import Image

        with tempfile.TemporaryDirectory() as tmp:
            source = os.path.join(tmp, "page.png")
            Image.new("RGB", (400, 600), (200, 190, 170)).save(source)
            padded, dx, dy, width, height = server._padded_copy(source, tmp)
            with Image.open(padded) as image:
                self.assertEqual(image.size, (480, 720))
                self.assertEqual(image.getpixel((0, 0)), (200, 190, 170))
        self.assertEqual((dx, dy, width, height), (40, 60, 400, 600))


if __name__ == "__main__":
    unittest.main()
