# Agents

An external assistant — Claude Code, Codex, OpenCode, Pi, Antigravity, Gemini
CLI / Gemini Code Assist, GitHub Copilot, Cursor — can read this
installed EntropIA archive through a loopback MCP endpoint, once you pair it in
**Configuración › Asistentes**. If you allow it there, it can also prepare and
control processing jobs (OCR, embeddings, entities, triples, OCR correction,
page summaries, schemas) and ask to
start paid work, which you approve in the app. The endpoint is **local-only and
off by default**, a new assistant can only read, and it is the same code in Pro
and Lite.

Status: the endpoint and the connector exist and were exercised end to end
against a real Lite debug build (isolated dev profile, one seeded client):
OpenCode, Claude Code and Pi connected and listed five tools at the time; the
current registry publishes 35, including `manual_search` and `research_*`. A non-interactive
Codex session (`codex exec`) called `entropia_status` through the connector. The connector now ships **with every installer** — Pro and
Lite, Windows NSIS/MSI and MSIX, Linux `.deb`, macOS `.app`/`.dmg` — and Settings ›
Asistentes names its absolute path. See the **Verified** column under “Pair a
client” for what exactly was and was not proven, and “Where the connector is
installed” for the per-platform location.

## Pieces

| Piece | What it does | State |
|---|---|---|
| App endpoint (`apps/desktop/src-tauri/src/automation/`) | Serves MCP Streamable HTTP on `127.0.0.1` at `/mcp` (and, on Windows, over an owner-only named pipe), authenticates each client by bearer token, offers the read tools and writes the local audit trail | Implemented |
| Connector (`crates/entropia-agent-connector`) | Small stdio↔loopback relay (named pipe on Windows); `--check` diagnoses a connection in one line. Reads the app's discovery file, reads the client token from the OS keyring (or the owner-only file when the machine has no keyring), forwards JSON-RPC. Stdout carries protocol messages only | Implemented, bundled with the installers |
| Skill (`integrations/agents/skill/`) | Teaches an agent how to investigate with the tools | Planned (stage 6) |

The app owns the archive and is the only writer. Several clients can connect to
the same running app; the app never starts a second instance for an agent, and it
may be minimized while they work. If the endpoint is off, nothing listens.

## Where the connector is installed

Every installer bundles the connector beside the app executable, so the panel can
name an absolute path instead of hoping the binary is on `PATH`. Settings ›
Asistentes shows that path (or says it is missing) above the lines it copies, and
every recipe uses it, quoted for the platform.

| Build | Installed location | What the lines name |
|---|---|---|
| Windows NSIS/MSI (Pro, Lite) | `entropia-agent-connector.exe` (Lite) or `entropia-pro-agent-connector.exe` (Pro) in the install directory, beside the app exe | that absolute path, in PowerShell single quotes (a literal string; a `'` inside is doubled), with the call operator `&` in front on the standalone command line |
| Microsoft Store MSIX (Lite) | packaged beside the app exe, reached through the execution alias `entropia-agent-connector.exe` | the alias name |
| Linux `.deb` (Pro, Lite) | `/usr/bin/entropia-agent-connector` (Lite) or `/usr/bin/entropia-pro-agent-connector` (Pro) | the absolute path, single-quoted when it contains spaces |
| macOS `.app`/`.dmg` (Pro, Lite) | `EntropIA ….app/Contents/MacOS/entropia-agent-connector` (Pro: `entropia-pro-agent-connector`) | the absolute path, single-quoted when it contains spaces |

Pro has its own file name because the Lite and Pro `.deb` packages both install
into `/usr/bin` and can be installed together: one shared name would make `dpkg`
refuse the second package. Both names are the same binary; either one talks to
whichever EntropIA is running.

The MSIX alias is not a convenience. The packaged copy lives under the versioned
`WindowsApps` directory, which Windows refuses to launch from an ordinary command
line, so the repacked manifest declares `uap3:AppExecutionAlias`
`entropia-agent-connector.exe`. Launching through the alias also starts the
connector in package context, which is what applies the Store package's
data-directory redirection.

A build that carried no connector (`pnpm exec tauri dev`, or an installer built
without the overlay below) reports “no está instalado en esta compilación” and
falls back to the bare `entropia-agent-connector`, which only works if it is on
`PATH`.

## Pair a client

The user manual covers this flow for end users, in Spanish and English:
[`manual-usuario.md` § 13.4](../../manual/manual-usuario/manual-usuario.md#asistentes-externos) /
[`manual-usuario.en.md` § 13.4](../../manual/manual-usuario/manual-usuario.en.md#asistentes-externos).

**One click.** Under **"Conectar un asistente"**, each assistant has a button
with its name (**Claude Code**, **Codex**, **OpenCode**, **Pi**, **Antigravity**,
**Gemini CLI / Code Assist**, **GitHub Copilot**, **Cursor**). The button pairs a
read-only client and registers the `entropia` server in that assistant
(`automation/setup.rs`): it runs `claude mcp add -s user …`
(after removing any old `entropia` entry) or `codex mcp add …`, or edits only the
`entropia` entry of the assistant's user-level JSON config (table below), keeping
the rest. No token is read or written. A JSON-config assistant is paired only
when its folder already exists; otherwise the panel says «no encontré … en esta
computadora» (`not_found`). The edit changes only the bytes of the `entropia`
entry (or inserts it); key order, formatting and other servers stay byte for
byte, line endings included. A config that is not strict JSON (comments,
JSONC), is not an object, or repeats a key at the top level, in the server list
or in the `entropia` entry is refused with `invalid_config` and left
byte-identical. The file
is written only if it did not change since it was read: if another program
changed it meanwhile, it stays as that program left it, the app does not retry,
and the panel says «… cambió su configuración mientras la editaba; no toqué
nada. Probá conectar de nuevo.» (`config_changed`). If registration fails
—assistant not found, installed through a wrapper script the app will not run,
no answer in 30 s, an invalid or symlinked config— the backend revokes the
client it just paired and reports why (`assistants.install.*` messages); if even
the rollback fails, the panel says so. A dev profile (`ENTROPIA_DEV_PROFILE`)
never pairs an assistant this way.

| Assistant | User-level file the button edits | `entropia` entry written |
|---|---|---|
| OpenCode | `~/.config/opencode/opencode.json` | under `mcp` (see the line below) |
| Pi | `$PI_CODING_AGENT_DIR/mcp.json`, else `~/.pi/agent/mcp.json` | `mcpServers.entropia` = `{command, args}` |
| Antigravity | `~/.gemini/config/mcp_config.json` | `mcpServers.entropia` = `{command, args}` |
| Gemini CLI / Gemini Code Assist (one shared file) | `$GEMINI_CLI_HOME/.gemini/settings.json` (`GEMINI_CLI_HOME` is the root that contains `.gemini`), else `~/.gemini/settings.json` | `mcpServers.entropia` = `{command, args}` |
| GitHub Copilot | `$COPILOT_HOME/mcp-config.json`, else `~/.copilot/mcp-config.json` | `mcpServers.entropia` = `{"type":"stdio", command, args, "tools":["*"]}` |
| Cursor | `~/.cursor/mcp.json` | `mcpServers.entropia` = `{"type":"stdio", command, args}` |

`args` is always `["--client", "cl_…"]`, plus `["--profile", "<name>"]` when a
profile applies.

**Any MCP agent.** Type a name and press **"Copiar instrucción para cualquier
asistente"**: the app pairs a read-only client and copies a self-contained,
secret-free setup request (`agentSetupInstruction` in
`apps/desktop/src/lib/agent-access.ts`, in the UI language) with the JSON
`mcpServers` and TOML `[mcp_servers.entropia]` forms, the Claude Code and Codex
commands, the rule to replace an existing `entropia` entry, and a closing
`--check` command to verify. Paste it into the agent's chat.

**By hand:**

1. Settings → **Asistentes** → turn on **"Permitir asistentes externos"**. The
   panel shows where the endpoint is listening.
2. Under **"Conectar un asistente"**, type a name and press **"Conectar"**.
3. Copy one of the lines the panel shows for that client. Each line names the
   client id, never a token — the credential stays in the OS keyring or, on a
   machine with no keyring, in a file only your user can read. The client list
   says which of the two it is (**Llavero del sistema** or **Archivo
   protegido**).

The lines the app generates (`apps/desktop/src/lib/agent-access.ts`) name the
connector installed for **that build**, never a name you must have on `PATH`:
the path from `agent_connector_location` (quoted for the platform), or the MSIX
alias. Below, `<connector>` stands for that program — `entropia-agent-connector`
in Lite, `entropia-pro-agent-connector` in Pro — and the client id is
abbreviated. A Pro-only machine has no `entropia-agent-connector` anywhere, so
copy the panel's line instead of typing the Lite name. The **Verified** column
describes the Lite debug run, where `<connector>` was
`entropia-agent-connector`.

| Client | Line | Verified |
|---|---|---|
| Claude Code | `claude mcp remove entropia -s user; claude mcp remove entropia -s local; claude mcp add -s user entropia -- <connector> --client cl_…` | Linux and Windows — `claude mcp list` reported **Connected**; Claude Code 2.1 speaks MCP `2026-07-28` (`server/discover`, then `tools/list`) |
| Codex | `codex mcp add entropia -- <connector> --client cl_…` | Linux — `codex exec` called `entropia_status`. Windows — handshake and `tools/list` completed (the model call itself failed on that machine's account). Codex starts MCP servers with a reduced environment; the connector copes on both |
| OpenCode | `{"mcp":{"entropia":{"type":"local","command":["<connector>","--client","cl_…"]}}}` | Linux and Windows — `opencode mcp list` reported **connected** |
| Pi | `{"mcpServers":{"entropia":{"command":"<connector>","args":["--client","cl_…"]}}}` | Linux and Windows — `pi mcp list` reported **connected** with 5 tools |
| Antigravity | `{"mcpServers":{"entropia":{"command":"<connector>","args":["--client","cl_…"]}}}` | Windows: `agy mcp list` reads the entry |
| Gemini CLI / Code Assist | `{"mcpServers":{"entropia":{"command":"<connector>","args":["--client","cl_…"]}}}` | Windows: `gemini mcp list` (0.74.1) reads the entry; Gemini enables it only in trusted folders |
| GitHub Copilot | `{"mcpServers":{"entropia":{"type":"stdio","command":"<connector>","args":["--client","cl_…"],"tools":["*"]}}}` | Windows: `copilot mcp list` (Copilot CLI 1.0.129) reads the entry |
| Cursor | `{"mcpServers":{"entropia":{"type":"stdio","command":"<connector>","args":["--client","cl_…"]}}}` | Not verified in Cursor itself; Windows: Grok Build (which reads `.cursor/mcp.json`) loads the entry |

"No token in the config" held for the four verified clients, and every line
above names only the client id.

The Claude Code line removes the `entropia` entry from both scopes before it adds
the new one at user scope, so re-pairing after a revoke replaces the old
registration instead of leaving it in place with a client id that no longer has a
credential. `claude mcp add` alone refuses a name it already knows in the local
scope, and a user-scope entry does not shadow a local one — that combination is
what made `claude mcp list` keep reporting the revoked client. Codex needs no
such step: `codex mcp add` overwrites an existing entry of the same name.

The same panel lists every paired client with its creation date and last use (or **sin usar** if it never connected), and
**"Revocar"** (behind a confirmation) makes that credential useless on the next
request, even for a copy someone saved earlier.

## Startup migration to the stable connector copy

On Windows, at every start the app stages the bundled connector under
`~/.entropia/connector` (`automation/connector_copy.rs`) and rewrites only the
`command` of the `entropia` entry so it names that copy
(`automation/config_migration.rs`). It looks at eight user-level configs: Claude
Code `~/.claude.json`, OpenCode `~/.config/opencode/opencode.json`, Codex
`~/.codex/config.toml`, and the Pi, Antigravity, Gemini, GitHub Copilot and
Cursor files from the table under “Pair a client”. Rules:

- Only the `entropia` entry is touched, and only when its `command` points at
  this variant's connector (the MSIX alias, the bundled path, a same-family MSIX
  path or a verified staged generation) and its `args` carry a paired
  `--client` id. Entries of another shape are left alone (Antigravity, Gemini,
  Pi, Cursor: `type` absent or `stdio`; Copilot: absent, `stdio` or `local`).
- The file is written only if it did not change since it was read: if another
  program modified it, that writer wins and the app does not retry.
- A transient failure to open, lock or read the file (for example, another
  program holding it open) is retried, up to 3 attempts. A failure once writing
  has started is not retried.
- A file that is not strict JSON (comments, JSONC) is left unchanged. If its
  text never mentions `entropia` it cannot launch a copy, so cleanup goes on.
  If it mentions `entropia`, or a config cannot be read at all (not a regular
  file, not UTF-8, unreadable), old connector copies are not cleaned up on that
  start and the log says which assistant and file stopped it
  (`connector copy cleanup skipped: …`, target `automation`, no file contents).
- Old copies are pruned only when every config was read and none references
  them.
- A dev profile (`ENTROPIA_DEV_PROFILE`) never pairs or migrates.

Not covered:

- Claude Desktop: the Store install virtualizes its folder on Windows and the
  app rewrites the file while it runs.
- Kiro: stable file, but not widely used; left out of the chosen set.
- Windsurf/Devin Desktop: moved its file this year, and some builds use an
  isolated configuration folder.
- Cline: its file lives in the extension's global storage, which depends on the
  VS Code flavour, and the docs do not give the path.
- Zed: the entry lives in the whole editor's `settings.json`, which allows
  comments; the Windows path is not documented.
- Amazon Q: its `mcp.json` is marked legacy and the format is in transition.
- VS Code profile `mcp.json`: deprecated by VS Code; GitHub Copilot is reached
  through its own `~/.copilot/mcp-config.json` instead.

Pair these by hand with a line from the panel.

## What an assistant can read

Besides listing collections and items and searching by item, a paired assistant
reads what the documents say: `documents_get_text` returns a document's text page
by page in windows (native text, OCR or the transcription of an audio), and
`search_passages` finds passages across the archive. Both give each passage its
page and character offsets plus a hash of the page text, so the assistant can cite
precisely and notice when a text changed. Passages exist only for documents
processed with embeddings; the answer says how many are. The endpoint publishes
**35 tools**. `processing_set_priority` reorders an existing non-terminal job without starting it. `documents_process` prepares one supported operation for one document, plans inline with a bound and either returns a pending owner approval or the still-preparing job. `search_passages` keeps its corpus results unchanged by default;
`includeLibrary: true` adds synced Zotero passages, optionally scoped by the
paired `zoteroLibraryType` and `zoteroLibraryId`. `library_status` reports synced
libraries and their work/passage counts, `library_works_list` pages and filters
work metadata, and `library_works_get` reads one catalog record without opening
files or returning local paths or annotations. These are all `read` tools.
`manual_search` (scope `read`, no approval) searches the bundled manual and screen
map. `research_start` (`remote_spend`, owner approval), `research_get` (`read`),
`research_cancel` (`local_write`), and `research_export` (`read`,
Markdown/HTML/DOCX) start, poll, cancel, and export Research jobs built on
`research::research_request`.

## Let an assistant process documents

A paired assistant can only read. Under each assistant in Settings › Asistentes,
three boxes add more; granting one asks for a confirmation, unticking it applies at
once and the next request is refused.

| Box | Scope | What the assistant can do |
|---|---|---|
| **Preparar procesamiento y editar el corpus** | `local_write` | Prepare a paused job over collections or items (`processing_prepare`), change priority (`processing_set_priority`), prepare one document/one operation (`documents_process`), pause or cancel jobs (`processing_control`); create and rename collections (`collections_create`, `collections_update`); edit item titles and metadata (`items_update`); propose a correction of a page's recognized text (`documents_text_update`, which you approve, and «Restaurar original» undoes); propose importing files from your «Carpetas de entrada» (`import_sources_list`, `documents_import`, which you approve seeing the list of files; optional subfolders, relative paths and paging beyond 500); propose deleting documents (`documents_delete`) or a whole collection (`collections_delete`), which you approve seeing how many pages, notes and annotations are lost. |
| **Pedir procesamiento pago** | `remote_spend` | Ask to start, resume or retry jobs (`processing_start`, `processing_control`, `research_start`); `documents_process` also needs this scope for operations that may spend. The owner approves each start. |
| **Navegar la web** | `web` | Ask to open a web page or a search in the Navegador (`navegador_open`, the only tool that declares `openWorldHint: true`). Without this box the request is refused before any dialog appears; with it, each page still waits for your approval and shows the address first. |

In **Carpetas de entrada**, each folder can optionally include subfolders.
`import_sources_list` returns nested files with relative paths and supports
`folder`, `subfolder`, `cursor` and `limit` paging arguments (default and maximum
page size: 500), so results can continue past 500 files. `documents_import` accepts
those relative paths; every import still waits for your approval.

When an assistant asks to start paid work, EntropIA comes to the front with a
dialog: who asks, which operations, over which collections and how many files.
Only **Aprobar** runs it; **Rechazar** is focused first, Escape rejects, and a
request nobody answers expires after ten minutes. If the job changed between the
request and your answer (another priority, a pause), nothing runs and the
assistant has to ask again. Approvals are not kept across a restart.

A page request (`navegador_open`) shows the address, or the search text, and opens
it in the Navegador only if you approve; local and private-network addresses and
non-`http(s)` schemes are refused outright.

A request to delete looks the same, with **Borrar** instead of **Aprobar**: it
names the collection and the documents, and says what is lost («Se pierden: 3
documentos, 14 páginas, 2 notas, 5 anotaciones y su texto reconocido») and that it
cannot be undone and deletes on every device. If a document changed, or a
collection gained or lost one, between the request and your answer, nothing is
deleted.

For a single document, `documents_process` prepares one operation and asks for
approval once planning reaches `ready`; if its bounded planning is still running,
poll `jobs_get` and call `processing_start` after it is ready. For larger scopes,
the flow is `processing_prepare` → poll `jobs_get` until `ready` →
`processing_start` with that `revision` → poll `approvals_status` until `approved`
→ follow progress with `jobs_get`. Nothing starts before approval. Jobs appear in
Procesamiento like your own. See
`PROTOCOL.md` for every argument and error code.

## Try it against an isolated dev profile

Never point a development run at the real archive. A debug build with
`ENTROPIA_DEV_PROFILE` uses its own data directory, turns sync off and gives the
connector its own keyring entries, so the installed app's token is neither read
nor replaced.

```bash
(cd apps/desktop && ENTROPIA_DEV_PROFILE=agents pnpm exec tauri dev)
# check the startup line: [setup] profile=dev:agents data_dir=… sync=disabled
```

Pair a client inside that window, then, from the repository root, run the
connector against the same profile:

```bash
cargo run --manifest-path crates/entropia-agent-connector/Cargo.toml -- \
  --client cl_… --profile agents
```

The connector reads `<data>/com.entropia.shared/dev-profiles/agents/agent-endpoint.json`
and speaks newline-delimited JSON-RPC on stdin/stdout, so you can drive it by hand:

```json
{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"hand","version":"0"}}}
{"jsonrpc":"2.0","id":2,"method":"tools/list"}
{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"entropia_status","arguments":{}}}
```

`ENTROPIA_DATA_DIR=<path>` replaces only the shared directory
(`<data>/com.entropia.shared`); it does not stand in for the profile. With
`--profile agents` the connector still reads
`<path>/dev-profiles/agents/agent-endpoint.json`, and without `--profile` it reads
`<path>/agent-endpoint.json` (useful in tests). Diagnostics go to stderr; stdout carries only protocol
lines.

### Build the bundled sidecar locally

The installers carry the connector through an explicit config overlay
(`apps/desktop/src-tauri/tauri.connector.conf.json` for Lite,
`tauri.connector.pro.conf.json` for Pro; `bundle.externalBin` only),
never through `tauri.conf.json`: `tauri-build` copies every `externalBin` during
any `cargo build`, `cargo test` or `cargo clippy` of the app crate and fails when
the file is missing, so a plain developer build must not depend on a compiled
connector. Build the file the overlay names, then pass the overlay to the
bundler:

```bash
pnpm connector:build                      # host triple from `rustc -vV`
pnpm connector:build -- --target aarch64-apple-darwin   # cross build
pnpm connector:build -- --target universal-apple-darwin # both Apple arches + lipo
pnpm connector:build -- --variant pro     # Pro sidecar name; pair with tauri.connector.pro.conf.json

cd apps/desktop
pnpm exec tauri build --config src-tauri/tauri.connector.conf.json \
  --config src-tauri/tauri.lite.conf.json   # plus the variant/platform overlays you need
```

`pnpm connector:build` writes
`apps/desktop/src-tauri/binaries/entropia-agent-connector-<triple>[.exe]`
(`entropia-pro-agent-connector-…` with `--variant pro`; gitignored);
the installer workflows run it before every Tauri build, `smoke-linux.sh` asserts
the `.deb` really installed it, and the MSIX repack asserts the packaged bytes and
the alias.

A failure you will recognize: `app_absent` (on a tool call; `initialize`,
`tools/list` and `ping` are answered without the app, see Known issues) means the
app is not running, the switch is off (a disabled endpoint is stopped and its discovery file removed), or
the process holding the advertised port could not prove the discovery file's
instance key; `unauthorized` means the client was revoked or was never paired;
`protocol_incompatible` means the discovery file names another protocol version or
has no instance key (update app and connector); `credential_missing` means there is
no token for that client id (not paired, or revoked); `credential_insecure` means
the fallback token file is readable by other users, so fix its permissions
(`chmod 600`) or pair the assistant again; `credential_store_unavailable` means the
connector could not reach the OS keyring from the process the agent started (log
in to the desktop session with the keyring unlocked, or pass the agent
`DBUS_SESSION_BUS_ADDRESS` on Linux; on Windows the Credential Manager is only
reachable from the desktop session, so a connector started over SSH or by a
service cannot read it).

Every refusal the connector builds is also written to stderr, one line per
refused request with the numeric code, `data.code` and `data.detail` (for example
`entropia-agent-connector: -32001 app_absent: no pude leer
…/agent-endpoint.json: …`), because the assistant shows only the `message` and
never the detail. Claude Code records that stderr per server: on Windows
`%LOCALAPPDATA%\claude-cli-nodejs\Cache\<project>\mcp-logs-entropia\*.jsonl`; on
Linux `~/.cache/claude-cli-nodejs/<project>/mcp-logs-entropia/` (the per-project
cache directory exists on this machine, with one `mcp-logs-<server>` per server).

### Known issues

- **EntropIA closed: the assistant still shows "connected".** That is intended,
  not a stale status: the connector answers `initialize`, `tools/list` and `ping`
  itself while the app is closed, so the assistant never marks the server as
  failed and never needs reconnecting. It serves the last answers the app gave,
  kept in `agent-connector-snapshot-<client_id>.json` in the data directory
  (written on every live `initialize` and complete `tools/list`, `--check` included; it
  holds no credential), or a minimal answer and an empty tool list when there is
  none yet. The connector advertises `tools.listChanged` and sends
  `notifications/tools/list_changed` once the app returns with a different list.
  A tool call (`tools/call`) and any other request with the app closed still
  answers `app_absent` (`-32001`, «abrí la aplicación…»); open EntropIA and the
  next call goes through, with no restart. `401`/`403`, credential errors and
  `protocol_incompatible` stay errors. If the list looks short, open EntropIA once
  with the assistant connected (or run `--check`) to refresh the snapshot.

### Known issues on Windows

- **Network shields and loopback HTTP.** Some antivirus web shields intercept
  `127.0.0.1` HTTP and broke MCP. Since 1.5.0 the endpoint also listens on a
  per-start, owner-only named pipe and the connector uses it when the discovery
  file names one (see `PROTOCOL.md` › Transport).

- **Antivirus sandboxing delays every start.** Avast's Autosandbox (and similar
  "unknown program" sandboxes) holds an unsigned program that keeps running until
  its emulation times out: on a test machine the connector took about **26 s** to
  start, on every launch, and back to ~0 s with the antivirus paused. The
  installers do not sign the connector yet (see `CODE_SIGNING.md`). Clients with a
  short MCP startup limit give up first: Codex defaults to 10 s, so set
  `startup_timeout_sec = 60` under `[mcp_servers.entropia]` in `config.toml`, or
  exclude the EntropIA install folder in the antivirus. The Store (MSIX) build is
  signed by the Store on publication; whether that avoids the sandbox was not
  measured.
- **SSH sessions have no keyring.** Windows denies the Credential Manager to a
  key-authenticated SSH logon (`ERROR_NO_SUCH_LOGON_SESSION`); run the agent in the
  desktop session, or the connector answers `credential_store_unavailable` unless
  the fallback token file exists.

## Read next

- [`PROTOCOL.md`](PROTOCOL.md) — protocol version and compatibility policy,
  transport and guard order, discovery file, credentials, scopes, the thirty-five
  tools and the approvals, every error code, and the audit format.
- [`INVENTORY.md`](INVENTORY.md) — what each product operation maps to today,
  which tool would expose it, and what is deliberately not exposed.
