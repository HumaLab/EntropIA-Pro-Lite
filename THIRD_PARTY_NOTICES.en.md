# Third-Party Notices and Release Payload Policy

**Español:** [THIRD_PARTY_NOTICES.md](./THIRD_PARTY_NOTICES.md)

EntropIA (Pro and Lite) depends on Rust, Node, native libraries and, in Pro, on Python, AI models, and runtime payload artifacts. This file records the release-time review policy; it is not yet a complete generated SBOM.

## Release rule

A self-contained installer must not be published unless every bundled runtime artifact is traceable and redistributable.

Before signing or publishing a final installer, verify:

- [ ] Rust and Node dependency licenses are acceptable for redistribution.
- [ ] Python wheels in the release wheelhouse are license-reviewed.
- [ ] Native libraries are license-reviewed and version-pinned.
- [ ] Bundled or seeded model caches have license terms compatible with redistribution.
- [ ] `runtime-pack-smoke.py --release --install-probe` passes on the assembled runtime-pack.
- [ ] The release notes include installer hashes.

## Known bundled/runtime components

| Component | Purpose | Current source/path | Review status |
| --------- | ------- | ------------------- | ------------- |
| Pdfium | PDF rendering and text reading (Pro and Lite) | committed `resources/lib/pdfium.dll`; on Linux and macOS, downloaded at build time by `apps/desktop/scripts/fetch-pdfium.sh` | Pinned to `bblanchon/pdfium-binaries` `chromium/7543` (BSD-3-Clause/Apache-2.0); the Windows copy is recorded byte for byte in `binary-provenance.json`. |
| ONNX Runtime | Active ONNX consumers: PP-DocLayout-L layout detection, local BGE-M3 embeddings, RAG reranker | release payload `resources/lib/onnxruntime.dll` or `resources/lib/libonnxruntime.so` | Required in release payloads; the legacy ONNX NER is gone. |
| uv | Managed Python environment bootstrap (Pro) | `resources/tools/uv/*`, runtime payload `uv/` | `resources/tools/uv/*` pinned to uv 0.6.14 (MIT OR Apache-2.0) in `binary-provenance.json`; the runtime payload copy follows the runtime-pack manifest. |
| Python runtime | OCR/NLP/transcription subprocess runtime | release runtime payload `python/` | Must be redistributable and version-stamped. |
| Python wheelhouse | Offline install for AI dependencies | release runtime payload `wheelhouse/` | Must be generated from reviewed packages. |
 | Hugging Face caches | faster-whisper/model cache seeds | release runtime payload `caches/hf/` | Each model license must be reviewed. |
 | Parakeet TDT 0.6B v3 (ONNX fp32, 2.5 GB) | Local transcription via `parakeet-rs` (25 languages) | First-use download from `altunenes/parakeet-rs` rev `664cc74` into `caches/hf/parakeet-tdt-0.6b-v3/` (per-file sha256 in `transcription/parakeet.rs`) | **CC-BY-4.0** (NVIDIA) — attribution required; no official int8 (`Orukeet` int8 is a community finetune under CC-BY-SA-4.0, not used). |
 | Nemotron-3 Diarization Sortformer v3 (ONNX fp32, ~400 MB) | Optional local diarization via `parakeet-rs` (`sortformer`) | First-use download with diarization from `altunenes/parakeet-rs` rev `664cc74` into `caches/hf/nemotron-3-diarization/` (sha256 + LICENSE pinned in `transcription/parakeet.rs`) | **OpenMDW-1.1** (NVIDIA) — unrestricted use including commercial; retain the agreement and origin notices on distribution; no restrictions on outputs. |
| GLM-OCR GGUF (`GLM-OCR-Q8_0.gguf` + `mmproj`, ~1.4 GB) | Local OCRH engine (Pro) through `llama-server` | Downloaded from the app (**Download models** button) from `ggml-org/GLM-OCR-GGUF` (`ocr/glm_ocr_local.rs`) | Review the GLM-OCR model licence (Zhipu AI) before redistributing; not bundled. |
| Qwen3-VL-4B-Instruct GGUF (Q4_K_M + `mmproj`, ~2.9 GB) | Local OCR corrector (Pro) through `llama-server` | Downloaded from the app from `Qwen/Qwen3-VL-4B-Instruct-GGUF` (`ocr/qwen_local.rs`) | Apache-2.0 (Qwen); not bundled. |
| `llama-server` (llama.cpp) | Persistent local server for GLM-OCR and Qwen3-VL (Pro) | Linux: built from llama.cpp with `apps/desktop/scripts/fetch-llama-server.sh` into `resources/tools/llama-server/` (Pro Linux overlay). Windows: not bundled; the app downloads the official `b11429` release of `ggml-org/llama.cpp` (CUDA 12.4 build + `cudart-llama-bin`, sha256 pinned in `ocr/llama_server_download.rs`) into `<data>/tools/llama-server`, only with an NVIDIA GPU | MIT. The `cudart-llama-bin` zip carries NVIDIA's `cudart64_12.dll`, `cublas64_12.dll` and `cublasLt64_12.dll` (CUDA Toolkit EULA): the user downloads them from the llama.cpp release; EntropIA does not redistribute them. |
| PP-OCRv6 Tiny MNN (`PP-OCRv6_tiny_det.mnn`, `rec.mnn`, `ppocr_keys_v6_tiny.txt`) | Local OCRL recognition through `ocr-rs` (Lite; in Pro, if that engine is chosen) | On-demand download from `zibo-chen/rust-paddle-ocr` (revision and SHA-256 pinned in `ocr/ppocr_v6_local.rs`) | Apache-2.0 (`ocr-rs` / PaddleOCR); not bundled. |
| PP-DocLayoutV4 FP16 MNN (`PP-DocLayoutV4_official_fp16.mnn`, 67,061,996 B) | OCRL layout in Lite and, if that engine is chosen, in Pro: detects blocks and reading order before PP-OCRv6 Tiny reads each block | On-demand download, together with Tiny, from the `models-ocrl-v1` release of `HumaLab/EntropIA-Pro-Lite` (SHA-256 pinned in `ocr/ppocr_v6_local.rs`). Converted with `mnnconvert` 3.6.2 `--fp16` from `PaddlePaddle/PP-DocLayoutV4_onnx` (revision `70eac53301e3c064b848e7c9ec89b30a6f8d65ff`) | Apache-2.0 (PaddlePaddle); not bundled. |
| PaddleX caches | PaddleOCR-VL/layout model cache seeds | release runtime payload `caches/paddlex/` | Each model license must be reviewed. |
| Gemma GGUF | Local LLM downloaded by user/app | Hugging Face URL configured in LLM settings | Downloaded model terms must be visible to users before relying on redistribution. |

## Dependencies compiled into the app

These do not travel as separate runtime-payload files: they are compiled or bundled into the binary and the bundle. Licenses verified against the installed packages.

| Component | Purpose | License |
| --------- | ------- | ------- |
| `keyring` | Stores the sync session token in the operating system credential manager | MIT OR Apache-2.0 |
| `ed25519-dalek` | Verifies the managed-runtime bootstrap signature | BSD-3-Clause |
 | `symphonia` | Audio decoding for preview | **MPL-2.0** |
 | `parakeet-rs` (0.3.x) | Rust runtime for Parakeet TDT (local transcription) | MIT |
| `hound` | WAV read/write for the audio path | Apache-2.0 |
| `ocr-rs` (`2.4`, MNN built from source) | Local OCR engine (PaddleOCR on MNN) in Pro and Lite; the PP-DocLayoutV4 layout runs on the same MNN through `cpp/layout_v4.cpp` | Apache-2.0 |
| `leaflet` | Location map | BSD-2-Clause |
| `@tiptap/*` | Rich-text editor behind notes and Writing | MIT |
| `3d-force-graph` and `three` | 3D relation graph of a collection | MIT |
| `pdfjs-dist` | PDF viewer in the UI | Apache-2.0 |
| `markdown-it` | Rendering OCR text with tables | MIT |
| `@tabler/icons-svelte-runes` | UI icons | MIT |
| `pdfmake` | PDF export | MIT |
| `docx` | DOCX export | MIT |
| `drizzle-orm` | Local database access layer | Apache-2.0 |
| `@fontsource*/*` (Source Sans 3, Source Serif 4, JetBrains Mono, Inter, Literata, IBM Plex Sans, IBM Plex Mono, Lora, Atkinson Hyperlegible Next, Noto Serif, Source Code Pro) | Typography presets; latin/latin-ext subsets only | OFL-1.1 — notices bundled in `resources/fonts/LICENSE` |

## Bundled data

| Data | Purpose | Source | License |
| ---- | ------- | ------ | ------- |
| GeoNames (`apps/desktop/src/lib/entity-geo-data.json`, snapshot 2026-12-26) | Reference list of countries, capitals, cities and Argentine localities for place suggestions (Pro and Lite) | `cities15000.zip`, `AR.zip` and `countryInfo.txt` from [GeoNames](https://www.geonames.org) (SHA-256 recorded in the file). Modified by `apps/desktop/scripts/generate-entity-geo.py`: selected, relabelled in Spanish and reduced to names | **[CC BY 4.0](https://creativecommons.org/licenses/by/4.0/)** — attribution required; provided "as is", without warranty |
| Unicode CLDR 48.0 (same file) | Spanish country names, obtained through Node's `Intl.DisplayNames` | [Unicode CLDR](https://cldr.unicode.org) | Unicode-3.0 |

## Committed binaries

`apps/desktop/src-tauri/binary-provenance.json` records every committed binary (hash, size, origin and, for upstream ones, the archive and release they come from). `pnpm binaries:check` verifies it offline and `pnpm binaries:verify-upstream` re-derives the upstream ones; the **Verify binary provenance** workflow runs both checks. Pro's MNN OCR models are listed as *vendored*: the source model version and the conversion tool were not recorded.

## License risks already identified

- spaCy and the `es_core_news_md` model are already in the managed runtime wheelhouse (spec in `deps/registry.rs`; release smoke requires them). Verify the terms before redistributing: spaCy is MIT, `es_core_news_md` is share-alike (CC BY-SA).
- `symphonia` is **MPL-2.0**, weak per-file copyleft: it can be linked from a proprietary product, but any modification to its own files must be published. Do not fork it inside this repo without deciding that first.
- Some Hugging Face models may not expose clear license metadata; do not bundle them until the license is confirmed.
- Large PaddleOCR-VL cache artifacts can break Windows installer tooling; do not include oversized files unless the bundler has been validated.

## SBOM expectation

The target release process should produce or attach an SBOM covering:

- Cargo dependencies;
- pnpm dependencies;
- Python wheels;
- native DLL/shared libraries;
- AI model files and seeded caches;
- release runtime-pack manifest checksums.

Until that SBOM exists, this file is the human-readable checklist for release reviewers.
