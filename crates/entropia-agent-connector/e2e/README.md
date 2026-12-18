# End-to-end proof of connection persistence (S10/S11)

Real processes only: the debug EntropIA app under a **dev profile**, the real
`entropia-agent-connector` binary, and real MCP clients. Nothing here seeds the
archive or the keyring: the one pairing is done through the app's own screen.

## Isolation rules (do not relax)

- The app always runs with `ENTROPIA_DEV_PROFILE=e2econn` (debug build only).
  `lib.mjs` refuses to continue unless the startup line says `profile=dev:e2econn`.
  Data: `%APPDATA%\com.entropia.shared\dev-profiles\e2econn`. Sync is off.
- The connector is the binary built from this checkout, called by absolute
  path with `--profile e2econn --client <the new id>`. The keyring entry is
  `<id>@dev-profile:e2econn`, separate from every real paired client.
- Agent configs are temporary: the real `~/.claude.json`,
  `~/.config/opencode/*` and `~/.codex/config.toml` are never written, and
  the real client ids are never used.
- One-shot CLI prompts spend model credits: `run-clis.mjs` makes 5 calls per CLI.

## Build

```powershell
# app v1 (Lite debug, embedded frontend, no installer)
cd apps\desktop
$env:VITE_LOCAL_ML = '0'
pnpm exec tauri build --debug --no-bundle --config src-tauri/tauri.lite.conf.json
# -> apps\desktop\src-tauri\target\debug\entropia-pro-desktop.exe ; copy it to <scratch>\v1\

# connector
cd crates\entropia-agent-connector
cargo build --bin entropia-agent-connector
```

(`tauri build` lets cargo wait for the artifact lock when another cargo run uses the same
`target`; on a quiet machine the second build recompiles only the main crate.)

A second app with **another version** (the server reports `CARGO_PKG_VERSION`,
`automation/server.rs`): copy the repository to a scratch directory (without
`node_modules`, `.git`, `target`), change `version` in
`apps/desktop/src-tauri/Cargo.toml` there only, copy `apps/desktop/dist`, and
from `apps/desktop/src-tauri` there run
`CARGO_TARGET_DIR=<first build's target> TAURI_CONFIG=<contents of tauri.lite.conf.json, one line> cargo build --bins --features tauri/custom-protocol`
(that is the command `tauri build --debug` runs; `TAURI_CONFIG` carries the Lite overlay) so only the
main crate recompiles, and copy the resulting exe aside before anything overwrites it. Never bump the version in
the real checkout for this.

## Pair once (the only manual step)

1. Start the v1 app: `$env:ENTROPIA_DEV_PROFILE='e2econn'; .\v1\entropia-pro-desktop.exe`
   and check the startup line `profile=dev:e2econn`.
2. Ajustes → Asistentes: switch the access on, type a name ("e2e"), press **Conectar**.
   Do not use "one-click setup": it writes into the real agent configs.
3. Copy the client id `cl_…` shown there. Close the app.

Without a person at the screen, `pair-via-cdp.mjs` does the same clicks through the DOM:
launch the app once with `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-port=9333`
(plus the profile variable), run `E2E_CDP_PORT=9333 node pair-via-cdp.mjs`, read `CLIENT_ID=…`,
close the app and never set the debugging variable again. `cdp.mjs` only attaches to a page whose
title contains `(dev)`; check the owning PID is your own app before running it.

To rehearse the very first run (no snapshot yet), move
`<profile dir>\agent-connector-snapshot-<id>.json` aside before `run-scripted.mjs`: scenario 2 then
also shows `tools/list_changed` (0 → 25 tools).

## Run

```powershell
$env:E2E_CONNECTOR = '<abs path>\entropia-agent-connector.exe'
$env:E2E_CLIENT    = 'cl_…'
$env:E2E_APP_V1    = '<scratch>\v1\entropia-pro-desktop.exe'
$env:E2E_APP_V2    = '<scratch>\v2\entropia-pro-desktop.exe'
node crates/entropia-agent-connector/e2e/run-scripted.mjs   # scenarios 1-6, one long-lived session
node crates/entropia-agent-connector/e2e/run-clis.mjs       # per-session scenarios with the real CLIs
```

The app must be closed when a script starts. Both scripts stop every process
they started, print a results table and exit non-zero on a failure.

Caveats seen in practice: always run `opencode` with `--standalone` (without it the CLI talks to the
owner's background service, which then launches connectors from your config); Codex is run with
`--ignore-user-config` plus `-c mcp_servers.entropia.*` (its auth still comes from `CODEX_HOME`,
so no credential is copied); a freshly killed app can leave WebView2 holding its folder for a few
seconds, `lib.mjs` retries the start (HRESULT 0x800700AA).

## What each script proves

`run-scripted.mjs` (a scripted stdio client that spawns the connector exactly
as an agent does, one session kept open): 1 agent starts with the app closed;
2 app opens under the running agent (`tools/list_changed`, tool calls work);
3 app closed and reopened, and killed (stale discovery file) and reopened;
4 version change mid-session and between sessions; 5 agent restart; 6 every
process killed and a fresh start.

`run-clis.mjs` (Claude Code `-p`, `opencode run --standalone`, `codex exec`,
each with an isolated config naming only the e2e connector): the per-session
scenarios 1, 2 (as a new session), 4 (between sessions), 5 and 6.

`run-claude-session.mjs` (Claude Code `--input-format stream-json`, one process
for several turns): scenarios 1→2 and 3 on a real, long-lived Claude Code
session.
