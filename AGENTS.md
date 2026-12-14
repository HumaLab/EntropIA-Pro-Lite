# AGENTS.md

## Repo shape

- pnpm/Turbo monorepo: `apps/*` and `packages/*`; use pnpm 9.x with Node 22+.
- Main app is `apps/desktop`: Svelte 5 + Vite frontend, Tauri 2/Rust backend in `apps/desktop/src-tauri`.
- Shared packages: `packages/ui` exports Svelte UI/tokens, `packages/store` owns Drizzle/SQLite store logic, `packages/config-ts` exports shared TS configs.

## Commands that are easy to get wrong

- Install exactly from the lockfile: `pnpm install --frozen-lockfile`.
- Workspace checks from repo root: `pnpm lint`, `pnpm typecheck`, `pnpm test`.
- Focus a package: `pnpm --filter @entropia-pro/desktop test`, `pnpm --filter @entropia/ui typecheck`, `pnpm --filter @entropia/store test`.
- Focus one Vitest file by passing args through the package script, e.g. `pnpm --filter @entropia-pro/desktop test -- src/lib/ocr.test.ts`.
- Frontend Lite typecheck needs the variant env: `VITE_LOCAL_ML=0 pnpm --filter @entropia-pro/desktop typecheck`.
- Bump the app version only with `pnpm version:bump x.y.z`: `apps/desktop/package.json` is the single source of truth and the script rewrites every derived declaration; `pnpm version:check` verifies all of them.
- Adding or replacing a committed binary requires updating `apps/desktop/src-tauri/binary-provenance.json`; run `pnpm binaries:check`. Upstream binaries must stay byte-identical to their pinned release (`pnpm binaries:verify-upstream`).
- Rust quality helper exists at root: `pnpm rust:quality:report` (on Linux/macOS it needs PowerShell 7, `pwsh`).

## Dev profile (never run `tauri dev` on the real archive with a new migration)

- `tauri dev` opens the same archive as the installed app (`%APPDATA%\com.entropia.shared`) and finds its sync session in the OS keyring. A new migration applied there is irreversible, and one sync raises the account's `schema_tag` for every device.
- Debug builds only: set `ENTROPIA_DEV_PROFILE=<name>` (`A-Z a-z 0-9 - _`, max 32) before `pnpm exec tauri dev`. Data goes to `<data>/com.entropia.shared/dev-profiles/<name>`, cache likewise under `%LOCALAPPDATA%`; sync is off (no engine, no keyring, sync commands answer `sync_disabled_in_dev_profile`). Release builds never read the variable. See `src-tauri/src/dev_profile.rs`.
- Check the startup line first: `[setup] profile=dev:<name> data_dir=... sync=disabled`. If it says `profile=shared`, close the app.
- A new profile starts with no API keys: settings hold only a `secret_ref:` to the OS keyring, and the profile's archive has none. The keyring entries themselves are shared, though, so saving a key in a profile's Settings replaces the real app's key. To reuse an existing key without touching it, insert just the reference (`app_settings`: `zotero_api_key` = `secret_ref:zotero_api_key`) into the profile's archive, then use "Verificar clave" with the field empty.
- The profile turns off EntropIA device sync only. Once it has a Zotero key, the Zotero Web API writers (Navegador's copy to Zotero, the Biblioteca annotations) write to the real Zotero account.
- `tauri.conf.json` watches no sibling checkout: to hot-reload over a local `EntropIA-Agent` checkout, rerun dev with `pnpm exec tauri dev --config '{"build":{"additionalWatchFolders":["../../../../EntropIA-Agent/src"]}}'` (paths are relative to `apps/desktop/src-tauri`).

## Pro vs Lite variant rules

- Pro = Rust feature `local-ml` plus `VITE_LOCAL_ML=1`; Lite = no Cargo features plus `VITE_LOCAL_ML=0` and `src-tauri/tauri.lite.conf.json`.
- Default frontend/Rust configs are Pro-ish for local dev (`VITE_LOCAL_ML` defaults to `1`; Cargo default is lean/Lite), so set both sides explicitly when variant correctness matters.
- Run Tauri commands from `apps/desktop` or use the workspace filter; root `pnpm exec tauri` will not find the desktop-local CLI.
- Use `pnpm exec tauri ...`, not `pnpm tauri ... -- ...`; pnpm can eat the first `--` and break Cargo arg forwarding.
- PowerShell keeps `$env:VITE_LOCAL_ML` for the whole session; reset it when switching variants.
- Pro dev/build uses `--features local-ml` and may compile MNN from source on first Windows build (~30 min). Do not trigger full Tauri builds casually.
- Pro Linux `.deb`: run `bash scripts/fetch-pdfium.sh linux-x64` first, then build with `--config src-tauri/tauri.pro.linux.conf.json --features local-ml --bundles deb`. Pdfium is listed only in that explicit overlay (and the Lite Linux one): `tauri.linux.conf.json` is merged into every Linux build, `cargo test` included, so it must not reference the downloaded file.
- Lite Windows build command shape: `pnpm exec tauri build --config src-tauri/tauri.lite.conf.json --config src-tauri/tauri.lite.windows.conf.json --bundles nsis,msi`; do not add `--features local-ml`. The second overlay replaces the shared Windows resource list so Pro-only payload (uv, models, runtime pack, scripts) stays out.
- An installer that ships without the assistant connector cannot pair any assistant: the panel's line names `entropia-agent-connector`, and the assistant fails with `ENOENT`. The base config does not bundle it. For every installer build, first run `node apps/desktop/scripts/build-agent-connector.mjs --target <triple>` (for example `x86_64-unknown-linux-gnu`) from the repo root, then add `--config src-tauri/tauri.connector.conf.json` (Lite) or `--config src-tauri/tauri.connector.pro.conf.json` (Pro). The release and preview workflows already do both. Check the bundle: a Linux `.deb` must list `usr/bin/entropia-agent-connector` (Lite) or `usr/bin/entropia-pro-agent-connector` (Pro) in `dpkg-deb -c`.

## Tauri/Rust gotchas

- `apps/desktop/src-tauri/src/lib.rs` swaps the whole `deps` module by feature: `deps/mod.rs` for `local-ml`, `deps/mod_lite.rs` otherwise. Keep the command/struct surface aligned across variants.
- Pro (`local-ml`) release builds for Windows/Linux fail closed in `build.rs` if a fixture runtime-pack is bundled and any of `ENTROPIA_RUNTIME_BOOTSTRAP_MANIFEST_URL`, `_PUBLIC_KEY_ID`, `_PUBLIC_KEY_BASE64` is missing; Lite builds need none.
- Windows release builds stage VC runtime DLLs from `ENTROPIA_VC_RUNTIME_DIR` or `%WINDIR%\System32`; missing required DLLs panic in `build.rs`.

## Frontend/test quirks

- Root Vitest is a multi-project config for `packages/store`, `packages/ui`, and `apps/desktop`; package configs define environments (`node` for store, `happy-dom` for UI/desktop).
- Desktop tests mirror `VITE_LOCAL_ML`; default tests exercise Pro UI. Set `VITE_LOCAL_ML=0` to cover Lite-specific UI paths.
- The Navegador (in-app web browser) ships in every build: Pro and Lite, every platform. There is no flag for it on either side; the child webview needs Tauri's `unstable` feature, which `src-tauri/Cargo.toml` enables on the `tauri` dependency unconditionally. Do not put it back behind a Cargo feature or a `VITE_*` variable; `TopBar.test.ts` fails if its header button disappears.
- Vite dev server is fixed to port `1420` for Tauri and ignores `src-tauri/**` watches.
- Desktop Vite pins dependency prebundling and `noDiscovery` to avoid stale optimized chunks in Tauri WebView; be careful when adding new bare runtime imports from linked workspace packages.

## Dependencies

- `@tiptap/*` and `leaflet` versions live in the `catalog:` of `pnpm-workspace.yaml`; both `packages/ui` and `apps/desktop` reference them as `catalog:`. Change a version there, once.
- `apps/desktop` redeclares the editor packages `packages/ui` uses on purpose: Vite prebundles them from the app's own resolution root, and a package it optimizes without the app depending on it resolves through the linked workspace, loading a second `prosemirror-state` that ProseMirror rejects. Add a new Tiptap/ProseMirror runtime dependency to both packages and to `optimizeDeps.include` in `apps/desktop/vite.config.ts`.
- Editor content is stored and synced, so a Tiptap upgrade must not change it: `packages/ui/src/components/WritingEditor/serialization-golden.test.ts` and `NoteEditor/__tests__/note-serialization-golden.test.ts` pin the manuscript JSON and the note HTML. When a new version adds or requires an attribute, revert it in `createWritingExtensions` (as `WritingLink`, `WritingTableCell` and `WritingFootnote` do) instead of updating the snapshots: an older build's `validateCanonical` refuses an attribute it does not know.
- Two Markdown renderers coexist on purpose: `apps/desktop/src/lib/markdown.ts` renders untrusted LLM output (RAG chat, research, investigation reports) and escapes all HTML first, so its output is safe for `{@html}`; `markdown-it` renders OCR text only (`lib/ocr-rich-text.ts`), which needs raw HTML and full tables and is sanitized afterwards by `sanitizeOcrHtml`. Do not route LLM output through `markdown-it`.

## Style constraints already encoded in config

- Zero warnings: `lint` runs `eslint src --max-warnings 0` and the desktop/ui `typecheck` runs svelte-check with `--fail-on-warnings`, so any warning fails the check. The config allows `_`-prefixed unused args/vars and rest-sibling stripping; do not “fix” those patterns blindly. `no-explicit-any` is a warning, so type the value (or justify an `eslint-disable-next-line` on that line). A deliberate init-time prop capture takes `// svelte-ignore state_referenced_locally` plus a one-line reason.
- Svelte runes dependency expressions intentionally disable `@typescript-eslint/no-unused-expressions` in `.svelte` files.
- Empty catches are allowed only for best-effort localStorage-style access in `.svelte` files.
- Icons go through `ActionIcon`, never around it. `no-restricted-imports` fails the build on a direct `@tabler/icons-svelte-runes` import anywhere under `apps/**` or `packages/**`; to add an icon, add its name to `ACTION_ICON_NAMES` and map it in `ActionIcon.svelte`. Genuinely non-icon SVG — charts, viewer overlays, third-party brand marks — is allowlisted in `eslint.config.js` rather than exempted by hand.

## Parallel feature work

- One branch per feature, cut from an up-to-date `main`. Work on several at once in separate `git worktree`s under `.worktrees/<name>` (gitignored), never by switching branches in one folder. Each worktree needs its own `pnpm install --frozen-lockfile` and builds its own Cargo `target/` (the first Rust build with MNN takes ~45 min; several GB of disk per worktree).
- Check free disk space before creating a worktree or starting a cold build (`df -h` in Git Bash, `Get-PSDrive` in PowerShell). Budget about 20 GB per worktree that builds Rust: a test target is ~12 GB and a release target ~4–5 GB, plus `node_modules`. If the drive would drop below that budget or under 15% free, do not start: tell the human the free space, the expected need and which merged worktrees or `target-*` folders could be removed, and wait for their decision.
- Clean up as soon as a branch is merged to `main` with green CI and checked, so finished worktrees do not fill the disk: `git worktree remove .worktrees/<name>` (its `target/` goes with it), `git branch -d <branch>`, and delete the remote branch (`git push origin --delete <branch>`) if GitHub did not. Never remove a worktree with uncommitted changes or a branch that is not in `main`; `git branch -d` refusing is the signal to stop.
- Before starting features in parallel, list the files each one will touch. If they meet in a central file (`processing/repository.rs`, `ocr/commands.rs`, `SettingsView.svelte`), do them one after another or agree which merges first.
- Keep branches short (hours to a few days). One PR per branch; merge one at a time, each with green CI, and rebase the next branch on the new `main` before merging it.
- A feature that needs weeks lands in small slices on `main`, hidden until complete, instead of living on a long branch. A new flag is a product decision with a removal plan, not a shortcut.
- Every `tauri dev` run gets its own `ENTROPIA_DEV_PROFILE` (see Dev profile); two branches never share the real archive.
- Parallel Cargo builds load the machine: timing-based tests (`ocr::layout_server` idle stop) and git-heavy steps can time out. Rerun the failing test alone before treating it as a regression.

## Auditing history

- A shallow clone (`--depth N`) grafts its oldest visible commit, which then shows the whole tree as one huge change under an unrelated message. Do not read that as a real commit; fetch full history (`git fetch --unshallow`) before blaming or dating anything.

## Task board (hlab.com.ar)

- EntropIA tasks live at https://hlab.com.ar/admin/tablero-entropia (admins only). Each card has a code: `T-1`, `T-2`… (tasks) and `P-1`… (publications).
- When you **start** a task that has a card, move it to `En curso`. When it is **done** (committed, tests green), move it to `Hecho`. Find the code with the list call; never guess it. Create a card only when the user asks.
- The key is in the user environment variable `HLAB_TABLERO_CLAVE`; never print it or write it into the repo. Every call sends `-H "X-Tablero-Clave: $HLAB_TABLERO_CLAVE" -H "Accept: application/json"`.

```bash
B=https://hlab.com.ar/api/tablero/tarjetas
H=(-H "X-Tablero-Clave: $HLAB_TABLERO_CLAVE" -H "Accept: application/json" -H "Content-Type: application/json")
curl -s "${H[@]}" "$B?tablero=tareas&columna=En%20curso"           # list (filters: tablero, columna, responsable)
curl -s "${H[@]}" -X PATCH "$B/T-9" -d '{"columna": "Hecho"}'      # move or edit: send only the fields to change
curl -s "${H[@]}" -X POST "$B" -d '{"titulo": "…", "area": "…", "origen": "…"}'   # create one
curl -s "${H[@]}" -X POST "$B" -d '{"tarjetas": [{"titulo": "…"}, {"titulo": "…"}]}'  # create several: all or none
```

- Fields: `tablero` (`tareas` default, or `publicaciones`), `titulo`, `detalle`, `area`, `origen`, `responsable` (`Sin asignar`, `Rodrigo`, `Agustín`, `Ambos`), `columna`; publications also `tipo` (`Post`, `Artículo`, `Video`, `Reseña`, `Traducción`) and `estado` (`Idea`, `Borrador`, `Publicado`).
- Columns: tasks `Por hacer` (default), `En curso`, `Hecho`; publications `Ideas sin fecha` (default) or a month written like `Noviembre 2026`. Cards cannot be deleted through the API, only in the panel.
- Responses: 200/201 return the card(s) with their code; 401 = missing or wrong key (tell the user); 404 = unknown code; 422 = invalid field (the response lists the valid values).
