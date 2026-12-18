// Scenarios 1-6 of S11 with a scripted stdio MCP client that spawns the REAL
// connector exactly as an agent does and keeps ONE session open across app
// closes, restarts and version changes.
//
//   E2E_CONNECTOR  absolute path of entropia-agent-connector(.exe)
//   E2E_CLIENT     the client id paired once in the e2econn app (cl_…)
//   E2E_APP_V1     debug app exe, version A
//   E2E_APP_V2     debug app exe, version B (different CARGO_PKG_VERSION)
//
// The app must be CLOSED when this starts, and the client must already be
// paired (the one human step, see README.md). The script never pairs.

import fs from 'node:fs'
import path from 'node:path'
import {
  App,
  McpSession,
  PROFILE,
  Report,
  describeCall,
  isAppClosedMessage,
  profileDir,
  readDiscovery,
  requireEnv,
  sleep,
} from './lib.mjs'

const connector = requireEnv('E2E_CONNECTOR')
const client = requireEnv('E2E_CLIENT')
const appV1 = requireEnv('E2E_APP_V1')
const appV2 = requireEnv('E2E_APP_V2')
const CLIENT = 'scripted'
const report = new Report()

const spawnSession = (label) =>
  new McpSession(connector, ['--client', client, '--profile', PROFILE], { label })

function pairedClients() {
  try {
    const state = JSON.parse(fs.readFileSync(path.join(profileDir(), 'agent-access.json'), 'utf8'))
    return { enabled: state.enabled, ids: state.clients.map((entry) => entry.id) }
  } catch {
    return { enabled: null, ids: [] }
  }
}

async function statusOf(session) {
  const reply = await session.callTool('entropia_status')
  const text = (reply.result?.content ?? []).map((part) => part.text ?? '').join(' ')
  const version = /"appVersion"\s*:\s*"([^"]+)"/.exec(text)?.[1]
  return { reply, text, version }
}

/** The whole "agent connected" check: initialize, tool list, two tool calls. */
async function worksNow(session, expectVersion) {
  const tools = await session.tools()
  const status = await statusOf(session)
  const collections = await session.callTool('collections_list')
  const ok =
    tools.length > 0 &&
    !status.reply.error &&
    !status.reply.result?.isError &&
    !collections.error &&
    !collections.result?.isError &&
    (!expectVersion || status.version === expectVersion)
  return {
    ok,
    line: `tools=${tools.length}; entropia_status → appVersion=${status.version}; collections_list → ${describeCall(collections)}`,
  }
}

const before = pairedClients()
console.log(`paired before: ${JSON.stringify(before)}`)
if (!before.ids.includes(client)) throw new Error(`${client} is not paired in profile ${PROFILE}; pair it first (README.md)`)
if (readDiscovery()) console.log('note: a discovery file exists at start (stale or app running)')

const apps = []
const startApp = async (exe, label) => {
  const app = new App(exe, { label })
  apps.push(app)
  const discovery = await app.start()
  console.log(`   app ${label} up: pid=${app.pid} appVersion=${discovery.appVersion} | ${app.log.split('\n').find((l) => l.includes('profile=')) ?? ''}`)
  return { app, discovery }
}

try {
  // Scenario 1: the agent starts with EntropIA closed.
  const session = spawnSession('s1')
  const init = await session.initialize()
  const closedTools = await session.tools()
  const closedCall = await session.callTool('entropia_status')
  const closedText = describeCall(closedCall)
  report.record(
    '1. agent starts with the app closed (connected; tool call says open the app)',
    CLIENT,
    !init.error && !session.exited && isAppClosedMessage(closedText),
    `initialize → ${init.error ? JSON.stringify(init.error) : `ok (server ${init.result?.serverInfo?.name} ${init.result?.serverInfo?.version ?? ''}, listChanged=${init.result?.capabilities?.tools?.listChanged})`}; tools/list → ${closedTools.length} tools; tools/call → ${closedText.slice(0, 200)}`,
  )

  // Scenario 2: the app opens while the agent is still running.
  const first = await startApp(appV1, 'v1')
  await session.waitNotification((m) => m.method === 'notifications/tools/list_changed', 30_000)
  const notified = session.notifications.some((m) => m.method === 'notifications/tools/list_changed')
  const live = await worksNow(session, first.discovery.appVersion)
  report.record(
    '2. app opens with the agent running (tools appear, calls work, no reconnect)',
    CLIENT,
    live.ok && !session.exited,
    `list_changed notification=${notified}; ${live.line}; connector alive=${!session.exited}`,
  )

  // Scenario 3: app restart mid-session (graceful close, then a crash).
  const closedNicely = await first.app.close()
  const discoveryGone = !readDiscovery()
  await sleep(500)
  const downCall = describeCall(await session.callTool('entropia_status'))
  const second = await startApp(appV1, 'v1-restart')
  const afterRestart = await worksNow(session, second.discovery.appVersion)
  report.record(
    '3a. app closed then reopened mid-session',
    CLIENT,
    afterRestart.ok && isAppClosedMessage(downCall) && !session.exited,
    `graceful close=${closedNicely}, discovery file gone=${discoveryGone}; while closed → ${downCall.slice(0, 160)}; after reopen: ${afterRestart.line}`,
  )
  second.app.stop() // killed: the discovery file stays behind, stale
  await second.app.waitExit()
  const staleCall = describeCall(await session.callTool('entropia_status'))
  const third = await startApp(appV1, 'v1-after-crash')
  const afterCrash = await worksNow(session, third.discovery.appVersion)
  report.record(
    '3b. app killed (stale discovery file) then reopened mid-session',
    CLIENT,
    afterCrash.ok && isAppClosedMessage(staleCall) && !session.exited,
    `while dead → ${staleCall.slice(0, 160)}; after reopen: ${afterCrash.line}`,
  )

  // Scenario 4a: version change mid-session.
  third.app.stop()
  await third.app.waitExit()
  const upgraded = await startApp(appV2, 'v2')
  const versionChanged = upgraded.discovery.appVersion !== third.discovery.appVersion
  const afterUpgrade = await worksNow(session, upgraded.discovery.appVersion)
  report.record(
    '4a. app version change mid-session (same agent session)',
    CLIENT,
    versionChanged && afterUpgrade.ok && !session.exited,
    `${third.discovery.appVersion} → ${upgraded.discovery.appVersion}; ${afterUpgrade.line}`,
  )

  // Scenario 4b: version change between sessions (new session on the old app, app swapped, new session).
  session.close()
  upgraded.app.stop()
  await upgraded.app.waitExit()
  const back = await startApp(appV1, 'v1-again')
  const oldSession = spawnSession('s4b-old')
  await oldSession.initialize()
  const onOld = await worksNow(oldSession, back.discovery.appVersion)
  oldSession.close()
  back.app.stop()
  await back.app.waitExit()
  const newer = await startApp(appV2, 'v2-again')
  const newSession = spawnSession('s4b-new')
  const initNew = await newSession.initialize()
  const onNew = await worksNow(newSession, newer.discovery.appVersion)
  report.record(
    '4b. app version change between sessions (new agent session, no re-pairing)',
    CLIENT,
    !initNew.error && onOld.ok && onNew.ok,
    `${back.discovery.appVersion}: ${onOld.line} | ${newer.discovery.appVersion}: ${onNew.line}`,
  )

  // Scenario 5: the agent restarts (new connector process) while the app keeps running.
  newSession.close()
  await sleep(500)
  const restarted = spawnSession('s5')
  const initRestart = await restarted.initialize()
  const afterAgentRestart = await worksNow(restarted, newer.discovery.appVersion)
  report.record(
    '5. agent restart (new session, app untouched)',
    CLIENT,
    !initRestart.error && afterAgentRestart.ok,
    afterAgentRestart.line,
  )

  // Scenario 6: machine-restart equivalent. Every process dies; the keyring and the archive stay.
  restarted.close()
  newer.app.stop()
  await newer.app.waitExit()
  await sleep(1000)
  const clientsAfter = pairedClients()
  const fresh = await startApp(appV2, 'v2-fresh-boot')
  const bootSession = spawnSession('s6')
  const initBoot = await bootSession.initialize()
  const afterBoot = await worksNow(bootSession, fresh.discovery.appVersion)
  report.record(
    '6. machine-restart equivalent (all processes killed, fresh start, keyring kept)',
    CLIENT,
    !initBoot.error && afterBoot.ok && clientsAfter.ids.join() === before.ids.join(),
    `${afterBoot.line}; paired clients unchanged=${clientsAfter.ids.join() === before.ids.join()}`,
  )
  bootSession.close()
} finally {
  for (const app of apps) app.stop()
}

const after = pairedClients()
console.log(`paired after: ${JSON.stringify(after)} (unchanged: ${after.ids.join() === before.ids.join()})`)
process.exit(report.print() && after.ids.join() === before.ids.join() ? 0 : 1)
