# EntropIA — Pro &amp; Lite (unified monorepo)

**Español:** [README.md](./README.md) · **Português:** [README.pt.md](./README.pt.md) · **Français:** [README.fr.md](./README.fr.md)

A single source tree that produces **two variants** of the desktop app for research with document corpora: **EntropIA Pro** (local + remote AI) and **EntropIA Lite** (remote, via APIs, except the light OCR, which runs on the machine). Both are built from the same tree; the variant is chosen at compile time. Built for researchers and teams who organize, process, analyze, and write from collections of images, PDFs, and audio.

EntropIA organizes collections, processes images/PDFs/audio, and enriches results with OCR, transcription, search, embeddings, entities, and semantic triples.

## The two variants

|                     | **EntropIA Pro**                                         | **EntropIA Lite**                                                                                 |
| ------------------- | -------------------------------------------------------- | ------------------------------------------------------------------------------------------------- |
| OCR                 | local OCRL with the bundled PP-DocLayoutV3 + PP-OCRv5 Latin or, by choice, the engine of Lite (PP-DocLayoutV4 + PP-OCRv6 Tiny, a 67 MiB package downloaded once) (Light) + PaddleOCR-VL, local GLM-OCR (NVIDIA, AMD, Intel or Apple GPU) or remote GLM-OCR (High); local Qwen3-VL corrector | local OCRL with PP-DocLayoutV4 + PP-OCRv6 Tiny, a 67 MiB package downloaded once (Light) + remote GLM-OCR (High) |
| Transcription       | local Parakeet TDT or faster-whisper (optional Sortformer diarization) + AssemblyAI | AssemblyAI                                                                                        |
| LLM / NER / RAG     | local Gemma 4 + OpenRouter; local spaCy for NER; local BGE reranker | OpenRouter (Gemma 4 by default) or a self-hosted OpenAI-compatible server; optional Vercel AI Gateway fallback |
| Embeddings          | local BGE-M3 (ONNX) + OpenRouter (`baai/bge-m3`)         | OpenRouter (`baai/bge-m3`)                                                                        |
| Native ML runtime   | yes (downloads itself at startup)                        | no                                                                                                |
| Installer           | Windows: NSIS + MSI · MSIX (Store, local script) · Linux: DEB (GitHub) | Windows: NSIS + MSI (GitHub) · MSIX (Store) · macOS: universal DMG (GitHub) · Linux: DEB (GitHub) |
| Tauri identifier    | `com.entropia.pro.desktop`                               | `com.entropia.lite`                                                                               |
| Store MSIX identity | `CONICET.EntropIAPro`                                  | `CONICET.EntropIALite`                                                                            |
| Built with          | `--features local-ml` + `VITE_LOCAL_ML=1`                | lean default features + `VITE_LOCAL_ML=0`                                                         |

**Pro** runs AI on the machine by default (offline-first) and lets users select remote providers in settings; `auto` modes apply fallback where implemented. **Lite** uses remote providers (OpenRouter / AssemblyAI / GLM-OCR, with Vercel AI Gateway as an optional OpenRouter fallback), except for OCRL, which reads on the machine with a package downloaded once and with consent (67 MiB): no models in the installer and no Python runtime, small installer, Microsoft Store distribution.

## Quick start

- **User manual**: [User manual](https://humalab.github.io/EntropIA-Pro-Lite/manual-usuario/manual-usuario.en.html) — full usage guide for Lite and Pro, in English and [Spanish](https://humalab.github.io/EntropIA-Pro-Lite/manual-usuario/manual-usuario.html). Inside the app, the help bubble answers from that same manual.
- **EntropIA Pro** — Windows x64: `.exe` (NSIS) + `.msi`; Linux x64 (Ubuntu 22.04 or later): `.deb`. On both, the local-ML runtime downloads itself at startup —a banner shows the progress and lets you pause or retry— and the AI dependencies then install themselves. Available from [repo Releases](https://github.com/HumaLab/EntropIA-Pro-Lite/releases).
- **EntropIA Lite** — Windows x64: Microsoft Store (<https://apps.microsoft.com/detail/9N328K9L95JD>) or `.exe`/`.msi`; macOS (Apple Silicon and Intel): universal `.dmg`; Linux x64 (Ubuntu 22.04 or later): `.deb`. All from [repo Releases](https://github.com/HumaLab/EntropIA-Pro-Lite/releases).
  - **macOS**: requires **macOS 13.3 Ventura or later**. The app runs on the system's web engine, and PDFs need the one shipped with Safari 16.4 or later. The `.dmg` is not notarized by Apple. On first launch macOS blocks it: open **System Settings → Privacy & Security** and click **Open Anyway**.
  - **Linux**: API keys are stored in the system keyring (gnome-keyring or KWallet). Desktop Ubuntu ships one; on minimal installs, install `gnome-keyring` and create a default keyring.
- **Windows installers from GitHub (`.exe`/`.msi`, Pro and Lite)**: they are not signed. SmartScreen shows "Windows protected your PC": click **More info → Run anyway**. Some antivirus products may delay or block the first run. For Lite, the Microsoft Store version is signed and shows none of these warnings. Details in [CODE_SIGNING.en.md](./CODE_SIGNING.en.md).

## Development

### Requirements

- Node.js 22+, pnpm 9
- Rust 1.94.0 (pinned in `rust-toolchain.toml`) / MSVC toolchain on Windows

### Install

```bash
git clone git@github.com:HumaLab/EntropIA-Pro-Lite.git
cd EntropIA-Pro-Lite
pnpm install --frozen-lockfile
```

### User manual

The manual's sources (Markdown + generator) live under `manual/`; they publish to GitHub Pages automatically via `.github/workflows/manual-pages.yml`. To rebuild it locally: `python manual/manual-usuario/build_html.py --out _site` (needs `pip install -r manual/manual-usuario/requirements.txt`).

### Run &amp; build each variant

Everything runs from **`apps/desktop/`**. If you are at the repo root, run `cd apps/desktop` first; otherwise `pnpm exec tauri` cannot find the Tauri CLI because it is installed in the desktop workspace. The variant is selected by three things: the Cargo feature (`local-ml` explicit for Pro; lean default for Lite), the `VITE_LOCAL_ML` frontend flag, and (for Lite) the `tauri.lite.conf.json` Tauri config.

**EntropIA Pro** (compiles MNN from source the first time → ~30 min):

```powershell
cd apps/desktop
$env:VITE_LOCAL_ML='1'
pnpm exec tauri dev   --features local-ml      # dev with hot-reload
pnpm exec tauri build --features local-ml --bundles nsis,msi  # NSIS + MSI installers
```

**EntropIA Lite** (lean; it also compiles MNN, which OCRL uses):

```powershell
cd apps/desktop
$env:VITE_LOCAL_ML='0'
pnpm exec tauri dev   --config src-tauri/tauri.lite.conf.json
pnpm exec tauri build --config src-tauri/tauri.lite.conf.json --config src-tauri/tauri.lite.windows.conf.json --bundles nsis,msi
```

> - `tauri.lite.windows.conf.json` keeps what only Pro uses (uv, models, runtime pack, Python scripts) out of the Windows installers. Without it the build still works, but weighs about 100 MB more.
> - Use **`pnpm exec tauri`** (not `pnpm tauri … -- …`): pnpm eats the first `--` and breaks arg passing to Cargo.
> - No sibling checkout is watched by default: to hot-reload over a local `EntropIA-Agent` checkout, run `pnpm exec tauri dev --config '{"build":{"additionalWatchFolders":["../../../../EntropIA-Agent/src"]}}'` (paths are relative to `apps/desktop/src-tauri`).
> - To run it from the **repo root** without `cd`, use `pnpm --filter @entropia-pro/desktop exec tauri ...`.
> - Lite is Cargo's lean default. Do not pass `--features local-ml` when using `tauri.lite.conf.json`.
> - In PowerShell `$env:VITE_LOCAL_ML` **persists for the session** → set it on every variant switch (or open a new terminal). In bash it goes inline: `VITE_LOCAL_ML=0 pnpm exec tauri …`.
> - Lite uses `identifier com.entropia.lite` and Pro `com.entropia.pro.desktop` (separate installs, shortcuts and uninstall entries), but **both open the same archive** in `com.entropia.shared` (see `src-tauri/src/path_utils.rs`): do not open them at the same time.
> - Lite's `tauri build` produces the **`.exe` (NSIS) + `.msi`**; the final Store **MSIX** comes from the repack (see _Release &amp; installers_).
> - With the committed fixture `runtime-pack`, a Windows/Linux **Pro** (`--features local-ml`) release `tauri build` requires all three variables `ENTROPIA_RUNTIME_BOOTSTRAP_MANIFEST_URL`, `ENTROPIA_RUNTIME_BOOTSTRAP_PUBLIC_KEY_ID`, and `ENTROPIA_RUNTIME_BOOTSTRAP_PUBLIC_KEY_BASE64` to be set to the values in [`.github/workflows/release.yml`](./.github/workflows/release.yml). **Lite needs none**: without `local-ml` the runtime is compiled out and the `build.rs` guard does not run. `tauri dev` does not need them either.

### Validate

```bash
pnpm lint                                                       # entire workspace
pnpm typecheck                                                  # workspace; Pro desktop frontend
VITE_LOCAL_ML=0 pnpm --filter @entropia-pro/desktop typecheck   # Lite desktop frontend
pnpm test                                                       # workspace; Pro desktop tests
VITE_LOCAL_ML=0 pnpm --filter @entropia-pro/desktop test        # Lite desktop tests
cargo build --manifest-path apps/desktop/src-tauri/Cargo.toml --features local-ml  # Pro (Rust)
cargo build --manifest-path apps/desktop/src-tauri/Cargo.toml                      # Lite (Rust)
```

## Capabilities

Both variants cover the same core research workflows; the engine changes (local vs remote, see the table above). Their runtime and UI feature sets are not literally identical: Pro adds local engines and dependency/model management.

- Home: startup view with what to resume, corpus status (OCR, embeddings, pending work), and quick access to Collections, Chat, Research, and Writing. A new archive comes with three sample collections, analysis included, kept off sync.
- Corpus organization into collections, items, and local assets (SQLite).
- Image, PDF, and audio ingestion, with a PDF's native text stored at import; import of PDFs and images from Internet Archive (search, collection or link; file-kind filter, whole records and whole-search queues imported in batches, with verification, deduplication and resume); exporting a collection to JSON (documents, text, notes, entities, layout) and all its text to TXT, Markdown, PDF, Word or CSV.
- OCR Light + OCR High with layout persistence (blocks, regions, pages, bounding boxes), local OCRL in both variants (PP-OCRv6 Tiny in Lite; Pro starts with PP-OCRv5 Latin and can choose the engine of Lite in Engines), a choice of OCRL or OCRH in batches and, in Lite, for the Library too (in Pro OCRL reads it), manual box correction re-recognised with OCRL, and a record of the file each layout and text came from, to warn when they belong to another image version.
- Audio transcription, with speaker renaming; hand-corrected transcriptions and texts are never replaced without confirmation.
- LLM-assisted correction, summary, and semantic extraction, with a per-collection project context read by the chat, research, correction and the writing agent.
- Entities (with global aliases and merge suggestions), triples with their source sentence, NER, FTS, and asset-level embeddings (RAG).
- Batch processing: OCR (optionally over native-text pages too), embeddings, entities, triples, OCR correction, per-page summaries and extraction with a user-defined schema (a table downloadable as CSV) over entire collections from Settings, in the background, with priority, saved flows, per-item retries and resume after closes or outages.
- Notes, annotations, and manual result editing: entities and triples are created, edited and deleted by hand, not only read.
- Per-process status on each document (indexing, embeddings, NER, triples), so what already ran is visible without running it again, and an auditable process history (tool, model, versions and SHA-256 fingerprints), exportable to JSON.
- Versions of each edited image, choosing which one is shown, and a maintenance review that repairs those that do not match their layout.
- A configurable 3D graph of a collection's relations (thresholds, appearance and layout algorithms) that opens each relation highlighted in the text and exports to GEXF for Gephi; frequent phrases, G² collocates and a word tree per collection.
- Research chat over the corpus, the Biblioteca or both, with each new conversation titled automatically and sources that open the cited fragment.
- Staged research (agent) with a selectable model, a scope of collections and/or the Biblioteca, a budget, and a report with verifiable sources.
- Biblioteca: sync of Zotero libraries (catalog, text of PDFs and web snapshots, hybrid text and meaning search), a view per work, and reprocessing of damaged text with an estimated cost.
- Writing: a manuscript editor with an outline, a research panel, and citations anchored to the corpus, to Biblioteca passages, or to a local Zotero library (CSL styling); an AI writing agent that never edits on its own; a version history with full or single-section restore; its own sync, manuscripts shared across accounts and sending to the hlab.com.ar blog; export to Markdown, HTML, or Word with footnotes and a bibliography.
- Browser-style tabs (up to 4) and a two-pane split view, each pane with its own navigation.
- Collection grid with keyset pagination and thumbnails generated for what is looked at, not for everything loaded.
- Sidebar collection tree, with each collection paged in batches.
- Appearance: themes (dark, warm, light, Lite, Papel, Bosque, and Vibrante), contrast levels, and typography presets.
- Browser-style UI zoom (75%-125%), from Settings → Appearance or `Ctrl +/-/0`.
- Cross-device sync (deterministic ids for duplicate-free convergence), including manuscripts and finished investigations.
- Backups of the whole archive (database and files) into a chosen folder, by hand or daily/weekly, keeping the last N.
- Archive maintenance: migrations applied in Rust at startup, a trigger/view audit, and compaction at close when worthwhile.
- Microsoft Store update notice (Windows, Store install): detects a newer published version and opens the Store listing; it does not download or install anything on its own.
- External assistants over MCP (Claude Code, Codex, OpenCode, Pi or any other): one-click connection or a setup instruction for any assistant, `--check` diagnostics, a connector bundled with every installer, local transport (loopback and, on Windows, a per-user named pipe) and in-app approval of anything that spends, imports, replaces text or deletes. See [integrations/agents](./integrations/agents/README.md).
- In-app help chat (next version): answers from the bundled manual, with local answers for frequent questions, optional scrubbed diagnostics, and the same MCP tools behind approvals.

## How the variant flag works

The unification is a **strangler** over the Pro code: local inference lives behind the `local-ml` Cargo feature (with a `paddle-ocr` sub-feature for PP-OCRv5 and PaddleOCR-VL), except OCRL, which both variants compile with MNN. The `VITE_LOCAL_ML` flag mirrors it in the frontend.

- **`cargo build --features local-ml`** = **Pro** (local + remote engines).
- **`cargo build` (default)** = lean → **Lite** (remote, except OCRL, which uses MNN/`ocr-rs`). Drops `ort`/onnxruntime, `llama-cpp-2`, `tokenizers`, and the signed runtime download.
- The **frontend** reads `VITE_LOCAL_ML`: in Lite it hides DependenciasTab, the deps banners, and the UI of the Pro-only local models, and the brand becomes "EntropIA Lite".
- The **Tauri command list is identical** in both variants; only the bodies branch (the Lite arm returns healthy/no-op, like EntropIA Lite did).

On every push/PR, CI runs workspace lint, typecheck, and tests with the Pro frontend, plus desktop typecheck and tests with `VITE_LOCAL_ML=0`; it also builds the Pro frontend and audits dependencies (`pnpm audit --prod --audit-level high` and `cargo audit`, blocking). Lint and svelte-check fail on any warning. When relevant Rust/Tauri files change, the Windows feature contract compiles and links Pro and Lite, the Linux Rust Lite job runs `rustfmt`, `clippy`, and `cargo test`, and the Linux Rust Pro job runs `clippy --features local-ml`, as blocking gates. The **Verify binary provenance** workflow checks every committed binary against `apps/desktop/src-tauri/binary-provenance.json`.

## Release &amp; installers

**Pro — lean installer + download at startup.** The AI runtime (~2.2GB) does not fit inside a Windows installer (NSIS and WiX fail above ~2GB). The installer ships the small `runtime-pack` fixture and the app downloads the real runtime at startup (once, outside dev and tests) from a signed remote source (ed25519), in resumable parts, verifying signature + sha256 before trusting it; the runtime banner shows progress and offers pause and retry. Once the runtime is ready, the AI dependencies install themselves from its offline wheelhouse. On Windows/Linux, `build.rs` fails closed if a Pro (`local-ml`) release build embeds the fixture without a baked bootstrap source; Lite downloads no runtime and skips that check. The **Release** workflow sets the variables for Pro only.

Pro release flow:

1. **Build Runtime Pack** (platform `windows-x86_64` or `linux-x86_64`) → builds a fresh runtime-pack (`runtime-archive` artifact).
2. **Publish Runtime Bootstrap** with that `runtime_pack_run_id` → splits the archive under GitHub's 2 GiB per-asset limit, uploads the parts to the `runtime-bootstrap` tag, and publishes a signed `manifest.json`.
3. Push a `v*` tag → the **Release** workflow builds NSIS + MSI on Windows and the Pro `.deb` on Linux, with the manifest URL + public key **baked** into the binary. Before building, the workflow **refuses to build Pro** when the signed manifest has no entry for the exact app version and platform (`apps/desktop/scripts/check-runtime-bootstrap.mjs`).

The version lives in one place: `apps/desktop/package.json`. Bump it with `pnpm version:bump x.y.z`, which rewrites every derived declaration (Cargo.toml/Cargo.lock, Tauri configs, runtime manifests, and the MSIX packaging), and verify with `pnpm version:check`.

**Lite — GitHub installers + MSIX for the Store.** The `build-lite` job in the **Release** workflow builds the lean variant with `--bundles nsis,msi`; the `attach-lite-installers` job attaches the `.exe` (NSIS) + `.msi` to the GitHub release (downloadable like Pro's). In parallel, the `.msi` feeds the **repack** of a captured base MSIX (`apps/desktop/src-tauri/msix/`), rewriting the identity to `CONICET.EntropIALite` + the version; the unsigned `.msix` (the Store signs it) remains an Actions artifact for Partner Center only, not a release asset.

**Pro — Store MSIX (local script, no CI).** `apps/desktop/src-tauri/scripts/build-pro-store-msix.ps1` builds an unsigned `.msix` from the release MSI (manifest generated from scratch, no captured base); the Partner Center identity is passed as parameters and Microsoft Store signs it on submission. Details in [`apps/desktop/src-tauri/msix/README.md`](./apps/desktop/src-tauri/msix/README.md).

**Lite — macOS and Linux.** The `lite-unix` job in the **Release** workflow calls **Lite preview** (`lite-preview.yml`), which builds the universal `.dmg` and the `.deb` and checks that the app starts on Ubuntu 22.04 and 24.04 and on macOS arm64 and Intel. The `attach-lite-unix` job attaches them to the release only if every one of those checks passed. The `.dmg` carries an ad-hoc signature and is not notarized. **Lite preview** can also be dispatched by hand to get the installers without publishing anything.

- To test **only** the Lite MSIX without the Pro build: manually dispatch the **Release** workflow with `lite_only=true` (or `gh workflow run release.yml -f lite_only=true`).
- The base MSIX is re-captured (Hyper-V VM, manual) **only** if the package shape changes (assets/capabilities); routine releases just swap the exe + bump the version.

## Useful documentation

- [SQLite](./SQLite.en.md) — schema and inspection guide for the local database.
- [Database Debugging](./DATABASE_DEBUGGING.en.md) — operational queries for diagnosing persistence.
- [Code Signing](./CODE_SIGNING.en.md) — release signing policy.
- [Privacy](./PRIVACY.en.md) — data, runtime, and external provider behavior.
- [Third Party Notices](./THIRD_PARTY_NOTICES.en.md) — dependencies, models, and runtime payloads.
- License: MIT — see [LICENSE](./LICENSE).

---

<p align="center">
  <a href="https://github.com/Gentleman-Programming/gentle-ai">
    <img
      src="https://raw.githubusercontent.com/Gentleman-Programming/gentle-ai/main/docs/assets/brand/built-with-gentle-ai.png"
      alt="Built with Gentle-AI"
      width="25%"
    >
  </a>
</p>

---

**Local AI in Pro. Remote APIs and local OCRL in Lite.**
