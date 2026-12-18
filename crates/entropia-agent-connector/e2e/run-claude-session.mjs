// S11 mid-session scenarios on a REAL, long-lived Claude Code session:
// `claude -p --input-format stream-json` keeps ONE process (and so ONE
// connector process) alive across several turns while the app is closed,
// opened, and replaced by another version. Three model calls in total.
//
//   turn 1  app closed        → server connected; the tool call answers «abrí la aplicación»  (S1)
//   turn 2  app opened        → same session, same connector: the tool call works             (S2)
//   turn 3  app v1 closed, v2 opened → same session: the tool call works, reports v2          (S3 + S4)
//
// Run it after run-scripted.mjs: the connector's snapshot (written by a live
// session) is what lists the tools while the app is closed.
//
//   E2E_CONNECTOR, E2E_CLIENT, E2E_APP_V1, E2E_APP_V2 as in run-scripted.mjs
//   E2E_CLAUDE_MODEL  default haiku

import { spawn, spawnSync } from 'node:child_process'
import fs from 'node:fs'
import os from 'node:os'
import path from 'node:path'
import { App, PROFILE, Report, isAppClosedMessage, killTree, requireEnv, sleep } from './lib.mjs'

const connector = requireEnv('E2E_CONNECTOR')
const client = requireEnv('E2E_CLIENT')
const appV1 = requireEnv('E2E_APP_V1')
const appV2 = requireEnv('E2E_APP_V2')
const model = process.env.E2E_CLAUDE_MODEL || 'haiku'
const report = new Report()

const work = fs.mkdtempSync(path.join(os.tmpdir(), 'entropia-e2e-claude-'))
const mcpConfig = path.join(work, 'claude.json')
fs.writeFileSync(
  mcpConfig,
  JSON.stringify({ mcpServers: { entropia: { command: connector, args: ['--client', client, '--profile', PROFILE] } } }),
)
const claude = spawnSync('where', ['claude'], { encoding: 'utf8' }).stdout.split(/\r?\n/).find((file) => file.toLowerCase().endsWith('.exe')) ?? 'claude'

const child = spawn(
  claude,
  [
    '-p', '--input-format', 'stream-json', '--output-format', 'stream-json', '--verbose',
    '--model', model,
    '--mcp-config', mcpConfig, '--strict-mcp-config',
    '--setting-sources', 'project',
    '--allowedTools', 'mcp__entropia__entropia_status',
    '--no-session-persistence',
  ],
  { cwd: work, stdio: ['pipe', 'pipe', 'pipe'], windowsHide: true },
)

const events = []
let buffer = ''
child.stdout.on('data', (chunk) => {
  buffer += chunk.toString()
  let index
  while ((index = buffer.indexOf('\n')) >= 0) {
    const line = buffer.slice(0, index).trim()
    buffer = buffer.slice(index + 1)
    if (line.startsWith('{')) {
      try {
        events.push(JSON.parse(line))
      } catch {
        /* partial line */
      }
    }
  }
})
let stderr = ''
child.stderr.on('data', (chunk) => (stderr += chunk))

const PROMPT =
  'Call the MCP tool entropia_status of the entropia server exactly once, then reply with its raw result verbatim (or its error verbatim). Do nothing else.'

async function turn() {
  const from = events.length
  child.stdin.write(`${JSON.stringify({ type: 'user', message: { role: 'user', content: [{ type: 'text', text: PROMPT }] } })}\n`)
  const deadline = Date.now() + 240_000
  while (Date.now() < deadline) {
    const mine = events.slice(from)
    if (mine.some((event) => event.type === 'result')) return mine
    if (child.exitCode !== null) throw new Error(`claude exited (${child.exitCode}): ${stderr.slice(-300)}`)
    await sleep(300)
  }
  throw new Error('claude turn timed out')
}

/** The text the entropia tool returned in this turn. */
function toolText(mine) {
  const parts = []
  for (const event of mine) {
    if (event.type !== 'user') continue
    for (const part of event.message?.content ?? []) {
      if (part.type !== 'tool_result') continue
      const body = Array.isArray(part.content) ? part.content.map((c) => c.text ?? '').join(' ') : String(part.content)
      parts.push(`${part.is_error ? '[is_error] ' : ''}${body}`)
    }
  }
  return parts.join(' | ')
}

const apps = []
const startApp = async (exe, label) => {
  const app = new App(exe, { label })
  apps.push(app)
  const discovery = await app.start()
  return { app, discovery }
}

try {
  // Turn 1: app closed.
  let mine = await turn()
  const init = events.find((event) => event.type === 'system' && event.subtype === 'init')
  const server = init?.mcp_servers?.find((entry) => entry.name === 'entropia')
  const text1 = toolText(mine)
  report.record(
    '1. real Claude Code session starts with the app closed (connected; tool call says open the app)',
    'claude (long-lived)',
    server?.status === 'connected' && isAppClosedMessage(text1),
    `init mcp_servers=${JSON.stringify(init?.mcp_servers)}; tool_result: ${text1.slice(0, 220)}`,
  )

  // Turn 2: the app opens under the running session.
  const v1 = await startApp(appV1, 'v1')
  await sleep(7_000) // the connector's watcher polls every 5 s: let list_changed pass
  mine = await turn()
  const text2 = toolText(mine)
  report.record(
    '2. app opens while the Claude Code session runs (same session, no reconnect)',
    'claude (long-lived)',
    text2.includes(`"appVersion":"${v1.discovery.appVersion}"`) || text2.includes(v1.discovery.appVersion),
    `tool_result: ${text2.slice(0, 260)}`,
  )

  // Turn 3: close v1, open v2 mid-session.
  await v1.app.close()
  const v2 = await startApp(appV2, 'v2')
  mine = await turn()
  const text3 = toolText(mine)
  report.record(
    '3+4. app closed and reopened as another version mid-session (same session, no reconnect)',
    'claude (long-lived)',
    text3.includes(v2.discovery.appVersion) && v2.discovery.appVersion !== v1.discovery.appVersion,
    `${v1.discovery.appVersion} → ${v2.discovery.appVersion}; tool_result: ${text3.slice(0, 260)}`,
  )

  // Turn 4: the connector process itself dies mid-session. This is what a
  // Microsoft Store/MSIX update does to a running packaged connector (the
  // platform shuts the package's processes down). Not something the connector
  // can prevent; what the client does next is the observation.
  const victims = spawnSync(
    'powershell',
    ['-NoProfile', '-Command', `Get-CimInstance Win32_Process -Filter "Name='entropia-agent-connector.exe'" | Where-Object { $_.CommandLine -match '${client}' } | ForEach-Object { $_.ProcessId }`],
    { encoding: 'utf8' },
  ).stdout.split(/\s+/).filter(Boolean).map(Number)
  for (const pid of victims) killTree(pid)
  await sleep(1_000)
  mine = await turn()
  const text4 = toolText(mine)
  report.record(
    '7. connector process killed mid-session (what a Store/MSIX update does to a packaged connector), claude -p',
    'claude (long-lived)',
    text4.includes(v2.discovery.appVersion),
    `killed connector pid(s) ${victims.join(',') || 'none found'}; tool_result: ${text4.slice(0, 260)}`,
  )
} finally {
  killTree(child.pid)
  for (const app of apps) app.stop()
  fs.writeFileSync(path.join(work, 'events.json'), JSON.stringify(events))
  console.log(`events: ${work}`)
}
process.exit(report.print() ? 0 : 1)
