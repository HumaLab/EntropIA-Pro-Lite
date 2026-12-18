// S11, per-session scenarios with the REAL agent CLIs (Claude Code, OpenCode,
// Codex). Each step is one one-shot prompt (it spends a model call), so the
// sequence is the shortest one that covers the per-session scenarios:
//
//   A  app closed                     → connected, tool call answers «abrí la aplicación»  (S1)
//   B  app opened, NEW agent session  → tool call works                                   (S2 as a new session)
//   D  app swapped for another version, NEW agent session → works                          (S4 between sessions)
//   E  new agent session, app untouched → works                                            (S5)
//   F  every process killed, fresh app start, keyring kept → works                         (S6)
//
// Isolation: every CLI gets a config that names ONLY the e2e connector (the
// real configs are never read or written):
//   Claude Code  --mcp-config <tmp>/claude.json --strict-mcp-config, cwd = temp dir
//   OpenCode     OPENCODE_CONFIG=<tmp>/opencode.json, XDG_CONFIG_HOME=<tmp>, --standalone
//   Codex        --ignore-user-config + -c mcp_servers.entropia.* (auth still from CODEX_HOME)
//
//   E2E_CONNECTOR, E2E_CLIENT, E2E_APP_V1, E2E_APP_V2 as in run-scripted.mjs
//   E2E_CLIS       comma list, default claude,opencode,codex
//   E2E_CLAUDE_MODEL  default haiku (the cheapest)
//   E2E_STEPS      which steps spend a model call, default A,B,D,E,F
//   E2E_PROMPT_ONLY=1 prints nothing but the per-CLI command lines (dry run)

import { spawn, spawnSync } from 'node:child_process'
import fs from 'node:fs'
import os from 'node:os'
import path from 'node:path'
import { App, PROFILE, Report, isAppClosedMessage, killTree, requireEnv, sleep } from './lib.mjs'

const connector = requireEnv('E2E_CONNECTOR')
const client = requireEnv('E2E_CLIENT')
const appV1 = requireEnv('E2E_APP_V1')
const appV2 = requireEnv('E2E_APP_V2')
const wanted = (process.env.E2E_CLIS || 'claude,opencode,codex').split(',').map((s) => s.trim())
const claudeModel = process.env.E2E_CLAUDE_MODEL || 'haiku'
const report = new Report()

const work = fs.mkdtempSync(path.join(os.tmpdir(), 'entropia-e2e-clis-'))
const connectorArgs = ['--client', client, '--profile', PROFILE]
const PROMPT =
  'Call the MCP tool entropia_status of the entropia server exactly once, then reply with its raw result verbatim (or its error verbatim). Do nothing else.'

fs.writeFileSync(
  path.join(work, 'claude.json'),
  JSON.stringify({ mcpServers: { entropia: { command: connector, args: connectorArgs } } }),
)
fs.writeFileSync(
  path.join(work, 'opencode.json'),
  JSON.stringify({
    $schema: 'https://opencode.ai/config.json',
    mcp: { entropia: { type: 'local', command: [connector, ...connectorArgs], enabled: true } },
  }),
)

const tomlString = (value) => JSON.stringify(value)
const CLI = {
  claude: {
    command: 'claude',
    args: [
      '-p', PROMPT,
      '--model', claudeModel,
      '--mcp-config', path.join(work, 'claude.json'),
      '--strict-mcp-config',
      '--setting-sources', 'project',
      '--allowedTools', 'mcp__entropia__entropia_status',
      '--output-format', 'stream-json', '--verbose',
      '--no-session-persistence',
    ],
    env: {},
  },
  opencode: {
    command: 'opencode',
    args: ['run', '--standalone', '--auto', '--format', 'json', PROMPT],
    env: { OPENCODE_CONFIG: path.join(work, 'opencode.json'), XDG_CONFIG_HOME: path.join(work, 'xdg') },
  },
  codex: {
    command: 'codex',
    args: [
      'exec', '--ignore-user-config', '--skip-git-repo-check', '--ephemeral', '--json',
      '-c', `mcp_servers.entropia.command=${tomlString(connector)}`,
      '-c', `mcp_servers.entropia.args=[${connectorArgs.map(tomlString).join(',')}]`,
      '-c', 'mcp_servers.entropia.default_tools_approval_mode="approve"',
      PROMPT,
    ],
    env: {},
  },
}

/**
 * Where a CLI really runs. `where <name>` finds an `.exe` (run directly) or an
 * npm `.cmd` shim; the shim is read, never executed, and its target (a `.js`
 * entry run by node, or an `.exe`) is spawned with an argument array, so no
 * shell re-parses the prompt or the quotes of a `-c` override.
 */
function resolve(name) {
  if (process.platform !== 'win32') return { file: name, prefix: [] }
  const found = spawnSync('where', [name], { encoding: 'utf8' })
    .stdout.split(/\r?\n/)
    .filter((file) => file && !file.includes('.gentle-ai'))
  const exe = found.find((file) => file.toLowerCase().endsWith('.exe'))
  if (exe) return { file: exe, prefix: [] }
  const shim = found.find((file) => file.toLowerCase().endsWith('.cmd'))
  if (!shim) throw new Error(`cannot find ${name}`)
  const target = /"%dp0%\\(node_modules\\[^"]+)"/i.exec(fs.readFileSync(shim, 'utf8'))?.[1]
  if (!target) throw new Error(`cannot read the target of ${shim}`)
  const entry = path.join(path.dirname(shim), target)
  return entry.toLowerCase().endsWith('.js') ? { file: process.execPath, prefix: [entry] } : { file: entry, prefix: [] }
}

function runCli(name, timeoutMs = 240_000) {
  const spec = CLI[name]
  const { file, prefix } = resolve(spec.command)
  return new Promise((resolvePromise) => {
    const child = spawn(file, [...prefix, ...spec.args], {
      cwd: work,
      env: { ...process.env, ...spec.env },
      stdio: ['ignore', 'pipe', 'pipe'],
      windowsHide: true,
    })
    let out = ''
    child.stdout.on('data', (chunk) => (out += chunk))
    child.stderr.on('data', (chunk) => (out += chunk))
    const timer = setTimeout(() => {
      out += '\n[e2e] timed out'
      killTree(child.pid)
    }, timeoutMs)
    child.on('exit', (code) => {
      clearTimeout(timer)
      resolvePromise({ code, out })
    })
  })
}

/** The line of CLI output that carries the tool outcome, trimmed for the table. */
function evidence(out, needle) {
  const flat = out.replace(/\\"/g, '"').replace(/\\n/g, ' ')
  const hit = flat.match(needle)
  if (!hit) return `no match; tail: ${flat.slice(-220).replace(/\s+/g, ' ')}`
  const start = Math.max(0, hit.index - 60)
  return flat.slice(start, hit.index + 200).replace(/\s+/g, ' ')
}

const stepsToRun = new Set((process.env.E2E_STEPS || 'A,B,D,E,F').split(',').map((s) => s.trim()))

async function step(label, expectClosed, expectVersion) {
  // The app still moves through every state; only the model calls are skipped.
  if (!stepsToRun.has(label.split('.')[0].trim())) return
  for (const name of wanted) {
    const { code, out } = await runCli(name)
    const needle = expectClosed ? /abr[ií] la aplicaci[oó]n/i : new RegExp(`appVersion\\W+${expectVersion.replace(/\./g, '\\.')}`)
    const pass = needle.test(out.replace(/\\"/g, '"'))
    report.record(label, name, pass, `exit ${code}; ${evidence(out, needle)}`)
    fs.writeFileSync(path.join(work, `${name}-${label.split('.')[0].trim()}.log`), out)
  }
}

if (process.env.E2E_PROMPT_ONLY) {
  for (const name of wanted) console.log(name, CLI[name].command, JSON.stringify(CLI[name].args))
  process.exit(0)
}

const apps = []
const start = async (exe, label) => {
  const app = new App(exe, { label })
  apps.push(app)
  const discovery = await app.start()
  console.log(`   app ${label} up: pid=${app.pid} appVersion=${discovery.appVersion}`)
  return { app, discovery }
}

try {
  await step('A. agent starts with the app closed (connected; tool call says open the app)', true)
  const v1 = await start(appV1, 'v1')
  await step('B. app opened, new agent session (tool call works)', false, v1.discovery.appVersion)
  v1.app.stop()
  await v1.app.waitExit()
  const v2 = await start(appV2, 'v2')
  await step('D. app version changed between sessions (works without re-pairing)', false, v2.discovery.appVersion)
  await step('E. agent restart, app untouched (works)', false, v2.discovery.appVersion)
  v2.app.stop()
  await v2.app.waitExit()
  await sleep(1000)
  const boot = await start(appV2, 'v2-fresh-boot')
  await step('F. machine-restart equivalent (all processes killed, fresh start, keyring kept)', false, boot.discovery.appVersion)
} finally {
  for (const app of apps) app.stop()
  console.log(`logs: ${work}`)
}
process.exit(report.print() ? 0 : 1)
