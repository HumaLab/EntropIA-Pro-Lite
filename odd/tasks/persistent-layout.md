# Persistent layout process

Objective: load PP-DocLayoutV3 once and keep it alive between pages, instead of spawning Python and reloading the model on every page.
Branch: feat/persistent-layout. Delivery: single PR. Runners: Python unittest, cargo test --features local-ml, vitest.

## Specs

- S1: OCRL gets its layout boxes from one long-lived Python process that keeps PP-DocLayoutV3 loaded; the second page no longer pays the Python import and the model load.
- S2: OCRH with local GLM-OCR uses the same served layout and skips its own layout model; the boxes are the same as before (45 on DSC04629_v12 at 0.4).
- S3: The threshold saved in Settings still applies to the next page without restarting anything.
- S4: If the served process fails (cannot start, crashes, times out), the page falls back to the per-page script, so layout never breaks OCRL or OCRH.
- S5: The process exits when it has been idle for a while and when the app closes (stdin EOF), so it never outlives the app.
- S6: "testea todo de punta a punta": verified end to end in the dev app on a real page.
- Out of scope: PaddleOCR-VL, whose pipeline runs its own layout model inside `paddle_vl.py`.

## Tasks

- [x] T1 S1,S3,S5 inline: `scripts/layout_server.py` + 3 server tests (22 Python tests OK).
- [x] T2 S1,S3,S4,S5 inline: Rust client `ocr/layout_server.rs` (9 tests), used by `detect_layout`; 391 `ocr::` tests OK, clippy Pro+Lite clean.
- [x] T3 S2,S4 inline: `glm_ocr_local.py --layout-json`, fed by the served layout (1 test).
- [x] T4 S6 inline: end-to-end run in the dev app (profile pro-audit), see L2-L4.

## Log

- L1 (2026-11-28): "si, empeza y testea todo d epunta a punta" — answer to "¿Empiezo por el proceso de layout persistente?"
- L2 (2026-11-28): first E2E run fell back on every page: "The layout process exited while loading the model". Cause: a Windows subprocess printed cp1252 text to the server's stdout, and `BufRead::lines()` stops at invalid UTF-8. Fix: lossy line reading, non-JSON stdout lines skipped (kept in the stderr tail), exit status in the message; regression test added.
- L3 (2026-11-28): E2E OCRL on DSC04629_v12: first page loads the process (ready 43.4 s in the debug build), second run layout 2.3 s, 45 boxes (was ~12 s per page in release, 55.6 s in debug). Standalone: 3.7 s then 2.4 s, boxes identical to `layout_v3.py`.
- L4 (2026-11-28): E2E OCRH with local GLM-OCR: served layout 2.4 s, 45 blocks, glm_ocr_local, 11103 characters. Total 267 s, dominated by recognition right after a fresh llama-server start (Vulkan); a warm rerun was not measured. The process was gone after the idle timeout, and closing the app also took down llama-server.
- L5 (2026-11-28): RED was not observed first: the tests were written alongside the code.
- L6 (2026-11-28): independent verifier (Risk item 4). Blocker: on Windows a piped stdin decodes with cp1252, so a non-ASCII image path (e.g. a user folder "Agustín" under %TEMP%) became a wrong path and every OCRL page lost its layout. RED observed with a real-pipe test, fixed by reading stdin as UTF-8 in `layout_server.py`; 23 Python tests OK. Advisories kept as is: layouts of two concurrent OCR jobs now run one after another (one mutex); no request ids (a timeout kills the process instead); a reply glued to unterminated native output would wait the full timeout.
