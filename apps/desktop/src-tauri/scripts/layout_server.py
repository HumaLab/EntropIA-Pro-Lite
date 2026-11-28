#!/usr/bin/env python3
"""EntropIA layout server: PP-DocLayoutV3 loaded once, one page per request.

`layout_v3.py` imports Python, Paddle and the layout model for every page.
This process does that once and then answers requests until its stdin closes,
which is also how it ends when the app exits.

Protocol: one JSON object per line.

    stdout, once the model is loaded:   {"ready": true}
    stdin, one per page:                {"image_path": "...", "threshold": 0.4}
    stdout, one per request:            {"result": <layout_v3 payload>}
                                        or {"error": "...", "exception_type": "..."}

A request with a different threshold reloads the model with it. Logs go to
stderr; stdout carries only protocol lines.

Usage:
    python layout_server.py [--device cpu] [--layout-threshold 0.4]
"""

import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
# Importing layout_v3 applies its environment setup (CPU-only layout, Paddle
# flags) before paddle is imported, and makes stdout/stderr line-buffered UTF-8.
import layout_v3  # noqa: E402
import layout_settings  # noqa: E402

import argparse  # noqa: E402
import io  # noqa: E402
import json  # noqa: E402
import time  # noqa: E402
import traceback  # noqa: E402


def _reply(payload: dict) -> None:
    sys.stdout.write(json.dumps(payload, ensure_ascii=False) + "\n")
    sys.stdout.flush()


def _error(exc: BaseException) -> dict:
    return {"error": f"{type(exc).__name__}: {exc}", "exception_type": type(exc).__name__}


def serve(stdin, device: str, threshold: float) -> None:
    """Answer requests from `stdin` until it closes."""
    layout = layout_v3.load_layout(threshold, device)
    _reply({"ready": True})
    for line in stdin:
        line = line.strip()
        if not line:
            continue
        try:
            request = json.loads(line)
            wanted = layout_settings.layout_threshold(str(request.get("threshold", threshold)))
            if wanted != threshold:
                layout = layout_v3.load_layout(wanted, device)
                threshold = wanted
                sys.stderr.write(f"[layout_server] Threshold {threshold}\n")
            started = time.time()
            result = layout_v3.detect_boxes(layout, request["image_path"], device)
            sys.stderr.write(
                f"[layout_server] {len(result['boxes'])} boxes ({time.time() - started:.1f}s)\n"
            )
            _reply({"result": result})
        except Exception as exc:  # noqa: BLE001 - reported to Rust, the server keeps running
            sys.stderr.write(f"[layout_server] Error: {exc}\n{traceback.format_exc()}\n")
            _reply(_error(exc))


def main() -> None:
    parser = argparse.ArgumentParser(description="EntropIA layout server")
    parser.add_argument("--device", default="cpu")
    layout_settings.add_threshold_argument(parser)
    args = parser.parse_args()
    device = args.device if args.device in ("cpu", "gpu") else "cpu"
    # Requests are UTF-8; a piped stdin on Windows otherwise decodes with the
    # ANSI code page and mangles non-ASCII image paths.
    stdin = io.TextIOWrapper(sys.stdin.buffer, encoding="utf-8")
    try:
        serve(stdin, device, args.layout_threshold)
    except Exception as exc:  # noqa: BLE001 - the model did not load
        sys.stderr.write(f"[layout_server] Could not start: {exc}\n{traceback.format_exc()}\n")
        _reply(_error(exc))
        sys.exit(1)


if __name__ == "__main__":
    main()
