# Z.ai PDF page windows

Objective: queued GLM-OCR (Z.ai) pages of one imported PDF are read through the container PDF in page-range windows, one request per window, and each page's text and layout land in that page's own asset.
Branch: `feat/zai-pdf-windows`. Delivery: `ask-on-risk`. Test runner: `cargo test` in `apps/desktop/src-tauri` (Lite default; `--features local-ml` for Pro).

## Specs

- **S1** When OCR tasks served by remote GLM-OCR are queued for two or more page assets of the same PDF, the pages are read through the container PDF in page-range windows (one GLM request per window) instead of one request per page. Original item: "«Todas las páginas» con el motor Z.ai: mandar el PDF contenedor en tramos (30 páginas según la referencia de la API, 100 según la guía: probar cuál rige) y guardar el texto de cada página en su asset."
- **S2** "recordá que por mas que se procese las paginas juntas, el asset imagen texto es uno a uno, la solapa imagen y la solapa texto tiene el mismo contenido": every page's text and layout are published to its own page asset through `publish_ocr_output`, with the same method (`pdf_glm_ocr` → merged `pdf_ocr`), provider (`glm`), history entry and post-commit events as a page read on its own.
- **S3** A window holds only consecutive pages whose OCR is queued with the same contract. A page that is not queued (it has text, was corrected by hand, or was not requested) is never sent, so no page is paid for that nobody asked for.
- **S4** A page edited after import (crop, rotate, erase: its file carries a `_vN` suffix) no longer matches the container page and is read on its own.
- **S5** A failed window is not retried by each of its pages: its pages fall back to one request each, exactly as today. A page the window returns without text blocks also falls back on its own.
- **S6** Window size: the API reference says 30 pages, the guide 100. Settled by a paid probe (2026-11-30): 100.
- **S7** Only pages that would go to remote GLM: always in Lite; in Pro only OCRH with the `glm_ocr` mode, or `auto` with a GLM key. Pages with a usable text layer keep being served natively; local engines are unchanged.
- **S8** Progress, cancellation and the «Todas las páginas» UI are unchanged: one task per page, as today.

## Tasks

| ID | Specs | Route | Status | Commit |
|---|---|---|---|---|
| T1 | S2, S5 | inline | done (2 tests + 28 glm_ green) | |
| T2 | S1, S3, S4, S5, S6, S7, S8 | inline | done (11 tests green, Lite) | |
| T3 | S6 | inline (paid probe, user OK 2026-11-30) | done: 100 | |

- T1: `ocr/mod.rs`: production per-page split of a window response (promote `glm_response_to_pdf_page_outputs`; a page without text blocks is `None`, not a failed window) and `glm_recognize_pdf_window`.
- T2: `processing/ocr.rs`: window cache in `OcrExecutor`, sibling query, eligibility (original split page, remote GLM), hook before `compute` for a single-page child, fallback; tests with an injected window reader.
- T3: settle 30 vs 100 with one real request.

Route evidence: no writer trigger (one behavior, one surface); mapping done by one explorer (2026-11-29).

## Log

- L1 (2026-11-29, user): "Sí, hacelo (recordá que por mas que se procese las paginas juntas, el asset imagen texto es uno a uno, la solapa imagen y la solapa texto tiene el mismo contenido)"
- L2 (2026-11-29): Mapping. «Todas las páginas» is frontend-driven: one `extract_text` per visible child page, one `ocr` task each (`ocr:light|high`). Children are single-page PDFs (`parent_asset_id`, 1-based `page_number`, file `*_page_N.pdf`; edits write `*_vN`). `publish_ocr_output` is the single writer; `ocr:complete`, FTS and embeddings fire per committed task. `glm_response_to_pdf_page_outputs` (test-only) already splits a multi-page GLM response into per-page outputs with layout; `plan_pdf_windows` (bibliography) plans windows and stops runs at "cached" pages. Design: keep one task per page; the first page that needs GLM fetches its window and caches the sibling outputs in memory; each sibling task consumes its own entry.
- L3: Text of a windowed page is built from its layout blocks (the per-page path uses `md_results` when present). Same as the existing Biblioteca window path; it drops image references, which are markup anyway.
- L4 (2026-11-29): T2. `OcrExecutor` keeps a `PdfWindows` cache keyed by (asset, contract): `ready` results and `alone` pages (failed window, no text blocks, or no window to share), dropped after 1 h. The window lock is held while a window is read, so a sibling running at the same time waits and consumes its result. A page counts as original only when its file is `*_page_N.pdf` and N equals its `page_number`. Tests were written right after the code, not before: no RED was observed.
- L5: The Biblioteca window path already sends 100 pages per request in Lite (`MAX_GLM_PDF_PAGE_COUNT`). This path keeps 30 (S6) until T3.
- L6 (2026-11-30, user): "Sí, probalo". Price checked first: GLM-OCR is USD 0.03 per million tokens, billed per token.
- L7 (2026-11-30): Probe with the real key, against synthetic one-line pages. A 45-page file with range 1-40 returned 40 pages; a 100-page file returned 100 pages. Every page with text held exactly its own text, so nothing was shifted. Some pages came back without text blocks: 35 of 40 had text (15, 16, 18, 28 and 38 were missing), and 88 of 100. Those pages fall back to their own request (S5). `PAGES_PER_WINDOW` is now `MAX_GLM_PDF_PAGE_COUNT` (100), the same as the Biblioteca.
