#!/usr/bin/env python3
"""GLM-OCR local: a block whose recognition falls into a repetition loop keeps
one copy of the repeated unit instead of the loop.

Greedy decoding on a dense or damaged crop can repeat a short phrase until
`max_tokens` ("la justificación en la justificación en ..."). Measured on a
1994 newspaper page: 16 of 110 blocks looped, 91k of 103k characters.

Runs without Paddle or Pillow, through the fakes of test_layout_settings.
"""

from __future__ import annotations

import importlib.util
import sys
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent


def load(name: str):
    spec = importlib.util.spec_from_file_location(name, HERE / f"{name}.py")
    assert spec is not None and spec.loader is not None
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


harness = load("test_layout_settings")

LOOP = "la justificación en " * 200
PERIOD_LOOP = "por este modo, " * 150


class GlmRepetitionTests(unittest.TestCase):
    def run_glm(self, model_output: str) -> dict:
        with harness.fake_runtime() as out:
            script = load("glm_ocr_local")
            sys.argv = ["glm_ocr_local", "page.png", "--server-url", "http://127.0.0.1:1"]
            script.recognize = lambda *_args: model_output
            script.main()
            sys.stdout.flush()
            return harness.sentinel_json(out)

    def content(self, model_output: str) -> str:
        return self.run_glm(model_output)["blocks"][0]["content"]

    def test_a_looping_block_keeps_the_text_before_the_loop_and_one_copy(self) -> None:
        self.assertEqual(
            self.content("Ante los trascendidos sobre cambios, " + LOOP.strip()),
            "Ante los trascendidos sobre cambios, la justificación en",
        )

    def test_a_loop_cut_mid_word_by_max_tokens_is_still_trimmed(self) -> None:
        self.assertEqual(
            self.content("El vehículo " + PERIOD_LOOP + "por es"),
            "El vehículo por este modo,",
        )

    def test_the_page_text_carries_the_trimmed_block(self) -> None:
        result = self.run_glm("Texto real. " + LOOP)

        self.assertEqual(result["text"], "Texto real. la justificación en")

    def test_line_breaks_before_the_loop_are_kept(self) -> None:
        self.assertEqual(
            self.content("TRABAJOS AGRICOLAS\nEN EL MES\n\n" + LOOP),
            "TRABAJOS AGRICOLAS\nEN EL MES\n\nla justificación en",
        )

    def test_text_without_a_loop_is_unchanged(self) -> None:
        text = ("Durante este mes se puede continuar dando la primera reja al rastrojo\n"
                "para las siembras tardías de trigo y para los linos.")
        self.assertEqual(self.content(text), text)

    def test_a_phrase_printed_twice_is_not_a_loop(self) -> None:
        text = ("contados desde la primera publicación del presente "
                "contados desde la primera publicación del presente")
        self.assertEqual(self.content(text), text)

    def test_a_short_run_of_repeated_cells_is_kept(self) -> None:
        text = "Total 0 0 0 0 0 0 0 0"
        self.assertEqual(self.content(text), text)


if __name__ == "__main__":
    unittest.main()
