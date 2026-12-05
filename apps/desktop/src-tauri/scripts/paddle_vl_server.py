#!/usr/bin/env python3
"""
EntropIA PaddleOCR-VL with the app's layout settings, on Paddle or llama-server.

Runs `paddle_vl.py` unchanged, with two additions to the `PaddleOCRVL`
pipeline it builds:

- the layout options every EntropIA layout path shares (`layout_settings.py`,
  threshold from `--layout-threshold`), so OCRH with PaddleOCR-VL finds the
  same boxes as OCRL and GLM-OCR;
- with `--vl-server-url`, recognition is sent to a llama-server that serves
  the PaddleOCR-VL GGUF model (PaddleOCR's `llama-cpp-server` backend).
  Without it, recognition stays in Paddle on --device.

Layout detection stays in Paddle on --device. Like every EntropIA layout path,
the pipeline reads the page with the shared margin around it
(`layout_settings.page_margins`): a temporary padded copy of the image. The
boxes in its output are moved back onto the original image, which is the size
reported. Same output contract as `paddle_vl.py`:

    python paddle_vl_server.py <image_path> [--device cpu|gpu]
        [--layout-threshold 0.4]
        [--vl-server-url http://127.0.0.1:PORT [--vl-max-concurrency N]]

This wrapper ships with the installer only: `paddle_vl.py` also lives in the
runtime pack, whose manifest pins its hash, so it is left as it is.
"""

from __future__ import annotations

import argparse
import functools
import importlib.util
import inspect
import io
import json
import os
import sys
import tempfile
from pathlib import Path
from types import SimpleNamespace

PADDLE_VL_SCRIPT = Path(__file__).resolve().parent / "paddle_vl.py"

sys.path.insert(0, str(PADDLE_VL_SCRIPT.parent))
import layout_settings  # noqa: E402


def _streamed_create(original):
    """Wrap an async `chat.completions.create` so every request streams.

    llama-server's chat parser can fail the final parse of a finished answer
    with HTTP 500 "Failed to parse input at pos 0" (llama.cpp #20814). A
    streamed request returns the same tokens as deltas; they are joined back
    into the single message PaddleX reads (`choices[0].message.content`).
    """

    async def create(self, *args, **kwargs):
        if kwargs.get("stream"):
            return await original(self, *args, **kwargs)
        kwargs["stream"] = True
        stream = await original(self, *args, **kwargs)
        parts = []
        finish_reason = None
        async for chunk in stream:
            if not chunk.choices:
                continue
            choice = chunk.choices[0]
            if choice.delta is not None and choice.delta.content:
                parts.append(choice.delta.content)
            if choice.finish_reason:
                finish_reason = choice.finish_reason
        message = SimpleNamespace(role="assistant", content="".join(parts))
        return SimpleNamespace(
            choices=[SimpleNamespace(index=0, message=message, finish_reason=finish_reason)]
        )

    return create


def _install_streaming_requests():
    """Make every OpenAI-client chat request in this process stream."""
    from openai.resources.chat.completions import AsyncCompletions

    AsyncCompletions.create = _streamed_create(AsyncCompletions.create)


def _llama_backend_kwargs(server_url: str, max_concurrency: int) -> dict:
    """PaddleOCRVL kwargs that send recognition to a llama-server."""
    return {
        "vl_rec_backend": "llama-cpp-server",
        "vl_rec_server_url": server_url.rstrip("/") + "/v1",
        "vl_rec_max_concurrency": max_concurrency,
    }


def _with_options(pipeline_class, extra_kwargs: dict):
    """Return a stand-in for `PaddleOCRVL` that always adds `extra_kwargs`.

    `paddle_vl.py` filters its options by `inspect.signature(PaddleOCRVL)`;
    `functools.wraps` keeps that signature. A PaddleOCR without the
    `vl_rec_backend` option cannot use a server, so asking for one fails
    loudly here instead of silently running recognition in Paddle.
    """
    supported = inspect.signature(pipeline_class).parameters
    if "vl_rec_backend" in extra_kwargs and "vl_rec_backend" not in supported:
        raise RuntimeError(
            "The installed PaddleOCR has no vl_rec_backend option; "
            "PaddleOCR-VL cannot run on llama-server."
        )

    @functools.wraps(pipeline_class)
    def create(*args, **kwargs):
        kwargs.update(extra_kwargs)
        return pipeline_class(*args, **kwargs)

    return create


def _split_args(argv: list[str]) -> tuple[argparse.Namespace, list[str]]:
    """Take this wrapper's options out of `argv`; the rest go to paddle_vl.py."""
    parser = argparse.ArgumentParser(add_help=False)
    parser.add_argument("image_path")
    parser.add_argument("--vl-server-url")
    parser.add_argument("--vl-max-concurrency", type=int, default=1)
    layout_settings.add_threshold_argument(parser)
    return parser.parse_known_args(argv)


def _pipeline_options(options: argparse.Namespace) -> dict:
    """What this wrapper adds to every `PaddleOCRVL(...)` call."""
    extra = layout_settings.pipeline_kwargs(options.layout_threshold)
    if options.vl_server_url:
        extra.update(_llama_backend_kwargs(options.vl_server_url, options.vl_max_concurrency))
    return extra


SENTINEL_BEGIN = "===VL_JSON_BEGIN==="


def _padded_copy(image_path: str, directory: str) -> tuple[str, int, int, int, int]:
    """Write the page with the shared layout margin, in its median paper
    colour, into `directory`: (path, dx, dy, width, height of the original)."""
    from PIL import Image, ImageOps, ImageStat

    with Image.open(image_path) as source:
        image = source.convert("RGB")
    width, height = image.size
    dx, dy = layout_settings.page_margins(width, height)
    fill = tuple(int(value) for value in ImageStat.Stat(image).median)
    padded = os.path.join(directory, "padded_page.png")
    ImageOps.expand(image, border=(dx, dy, dx, dy), fill=fill).save(padded)
    return padded, dx, dy, width, height


def _unpadded_bbox(bbox: dict, dx: int, dy: int, width: int, height: int):
    x, y = int(bbox.get("x") or 0), int(bbox.get("y") or 0)
    corners = (x, y, x + int(bbox.get("width") or 0), y + int(bbox.get("height") or 0))
    kept = layout_settings.unpadded_box(corners, dx, dy, width, height)
    if kept is None:
        return None
    x1, y1, x2, y2 = kept
    return {"x": x1, "y": y1, "width": x2 - x1, "height": y2 - y1}


def _unpadded_payload(payload: dict, dx: int, dy: int, width: int, height: int) -> dict:
    """`paddle_vl.py` output for the padded page, in the original image's
    coordinates. A region entirely in the margin is dropped; a block keeps its
    text, its box clipped to the image (an empty box at the nearest edge if
    nothing of it is left)."""
    if "error" in payload:
        return payload
    result = dict(payload)
    blocks = []
    for block in payload.get("blocks") or []:
        bbox = block.get("bbox") or {}
        kept = _unpadded_bbox(bbox, dx, dy, width, height)
        if kept is None:
            x = min(max(0, int(bbox.get("x") or 0) - dx), width)
            y = min(max(0, int(bbox.get("y") or 0) - dy), height)
            kept = {"x": x, "y": y, "width": 0, "height": 0}
        blocks.append({**block, "bbox": kept})
    regions = []
    for region in payload.get("regions") or []:
        kept = _unpadded_bbox(region.get("bbox") or {}, dx, dy, width, height)
        if kept is not None:
            regions.append({**region, "bbox": kept})
    result.update(blocks=blocks, regions=regions, image_width=width, image_height=height)
    return result


def _unpadded_output(text: str, dx: int, dy: int, width: int, height: int) -> str:
    """The script's stdout with its sentinelled JSON moved back onto the image."""
    # paddle_vl.py's stdout translates newlines: "\r\n" on Windows.
    lines = text.splitlines(keepends=True)
    for index, line in enumerate(lines[:-1]):
        if line.rstrip("\r\n") == SENTINEL_BEGIN:
            body = lines[index + 1]
            content = body.rstrip("\r\n")
            try:
                payload = json.loads(content)
            except ValueError:
                break
            moved = _unpadded_payload(payload, dx, dy, width, height)
            lines[index + 1] = json.dumps(moved, ensure_ascii=False) + body[len(content):]
            break
    return "".join(lines)


def _load_paddle_vl():
    # Importing it applies its environment setup (threads, oneDNN, caches),
    # which must happen before paddleocr is imported.
    spec = importlib.util.spec_from_file_location("paddle_vl", PADDLE_VL_SCRIPT)
    assert spec is not None and spec.loader is not None
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def main() -> None:
    options, rest = _split_args(sys.argv[1:])
    real_stdout = sys.stdout
    # paddle_vl.py rewraps sys.stdout.buffer when imported: everything it
    # prints lands here, and is passed on once its boxes are moved back.
    # `capture` must stay referenced: once paddle_vl.py replaces it, a
    # collected TextIOWrapper closes `captured` under the new one.
    captured = io.BytesIO()
    capture = io.TextIOWrapper(captured, encoding="utf-8", newline="\n")
    sys.stdout = capture
    exit_code = None
    with tempfile.TemporaryDirectory(prefix="entropia-vl-") as directory:
        try:
            page, dx, dy, width, height = _padded_copy(options.image_path, directory)
        except Exception as error:  # noqa: BLE001 - paddle_vl.py reports a bad image itself
            sys.stderr.write(f"[paddle_vl] No layout margin: {error}\n")
            page, dx, dy, width, height = options.image_path, 0, 0, 0, 0
        try:
            sys.argv = [str(PADDLE_VL_SCRIPT), page, *rest]
            paddle_vl = _load_paddle_vl()

            import paddleocr

            paddleocr.PaddleOCRVL = _with_options(
                paddleocr.PaddleOCRVL, _pipeline_options(options)
            )
            sys.stderr.write(f"[paddle_vl] Layout threshold {options.layout_threshold}\n")
            if options.vl_server_url:
                _install_streaming_requests()
                sys.stderr.write(
                    f"[paddle_vl] Recognition on llama-server {options.vl_server_url}\n"
                )
            paddle_vl.main()
        except SystemExit as exit_:
            exit_code = exit_.code
        finally:
            # Also on an unexpected error: what was printed still goes out.
            sys.stdout.flush()
            capture.flush()
            # Read before letting go of the wrappers: a collected wrapper
            # closes the buffer under it.
            text = captured.getvalue().decode("utf-8", errors="replace")
            sys.stdout = real_stdout
            if dx or dy:
                text = _unpadded_output(text, dx, dy, width, height)
            # Bytes, not text: the console encoding of a Windows pipe is not UTF-8.
            real_stdout.flush()
            real_stdout.buffer.write(text.encode("utf-8"))
            real_stdout.buffer.flush()
    if exit_code not in (None, 0):
        raise SystemExit(exit_code)


if __name__ == "__main__":
    main()
