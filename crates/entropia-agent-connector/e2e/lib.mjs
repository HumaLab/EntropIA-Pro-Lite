// Shared helpers for the connection-persistence end-to-end harness (S11).
//
// Everything here drives REAL processes: the debug EntropIA app under a dev
// profile, the real connector binary, and (in run-clis.mjs) the real agent
// CLIs. Nothing seeds the archive or the keyring by hand.

import { spawn, spawnSync } from 'node:child_process'
import fs from 'node:fs'
import os from 'node:os'
import path from 'node:path'

export const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms))

/** The dev profile every run uses. The app refuses to run without it here. */
export const PROFILE = process.env.E2E_PROFILE || 'e2econn'

/** `<APPDATA>/com.entropia.shared/dev-profiles/<profile>`: where the app keeps its data. */
export function profileDir(profile = PROFILE) {
  const base =
    process.env.APPDATA ||
    path.join(os.homedir(), process.platform === 'darwin' ? 'Library/Application Support' : '.local/share')
  return path.join(base, 'com.entropia.shared', 'dev-profiles', profile)
}

export const discoveryPath = (profile = PROFILE) => path.join(profileDir(profile), 'agent-endpoint.json')

export function readDiscovery(profile = PROFILE) {
  try {
    return JSON.parse(fs.readFileSync(discoveryPath(profile), 'utf8'))
  } catch {
    return null
  }
}

export function pidAlive(pid) {
  try {
    process.kill(pid, 0)
    return true
  } catch {
    return false
  }
}

/** Kill a process and its children (Windows: taskkill; elsewhere: SIGKILL). */
export function killTree(pid) {
  if (!pid) return
  if (process.platform === 'win32') {
    spawnSync('taskkill', ['/PID', String(pid), '/T', '/F'], { stdio: 'ignore' })
  } else {
    try {
      process.kill(pid, 'SIGKILL')
    } catch {
      /* already gone */
    }
  }
}

/**
 * One run of the app under the dev profile. `exe` is a debug build; the
 * profile variable is always set, and the startup line is checked before
 * anything else happens.
 */
export class App {
  constructor(exe, { profile = PROFILE, label = path.basename(exe) } = {}) {
    this.exe = exe
    this.profile = profile
    this.label = label
    this.child = null
    this.log = ''
  }

  /**
   * Start the app. A previous instance that was killed leaves its WebView2
   * processes holding the user-data folder for a moment, and the new one then
   * dies with HRESULT 0x800700AA («recurso en uso»): wait and start again, as a
   * person relaunching a few seconds later would.
   */
  async start(options = {}) {
    for (let attempt = 1; ; attempt++) {
      try {
        return await this.#startOnce(options)
      } catch (error) {
        if (attempt >= 6 || !/0x800700AA/.test(String(error))) throw error
        console.log(`   (${this.label}: WebView2 folder still busy, retrying in 4 s)`)
        await sleep(4_000)
      }
    }
  }

  async #startOnce({ timeoutMs = 90_000, settleMs = 8_000 } = {}) {
    this.log = ''
    const before = readDiscovery(this.profile)
    this.child = spawn(this.exe, [], {
      env: { ...process.env, ENTROPIA_DEV_PROFILE: this.profile },
      stdio: ['ignore', 'pipe', 'pipe'],
      windowsHide: false,
    })
    const collect = (chunk) => {
      this.log += chunk.toString()
    }
    this.child.stdout.on('data', collect)
    this.child.stderr.on('data', collect)
    const deadline = Date.now() + timeoutMs
    for (;;) {
      if (this.child.exitCode !== null) throw new Error(`${this.label} exited early (${this.child.exitCode}):\n${this.log}`)
      const discovery = readDiscovery(this.profile)
      if (discovery && discovery.pid === this.child.pid && (!before || before.pid !== discovery.pid)) {
        if (!/profile=dev:/.test(this.log) && Date.now() > deadline - timeoutMs + 5_000) {
          // The startup line is the isolation proof: refuse to go on without it.
          this.stop()
          throw new Error(`${this.label}: no 'profile=dev:${this.profile}' startup line:\n${this.log}`)
        }
        if (/profile=dev:/.test(this.log)) {
          if (!this.log.includes(`profile=dev:${this.profile}`)) {
            this.stop()
            throw new Error(`${this.label}: wrong profile in startup line:\n${this.log}`)
          }
          // The window shows a few seconds after the endpoint is up, and a normal
          // close (WM_CLOSE) only reaches a visible window: let it settle.
          await sleep(settleMs)
          return discovery
        }
      }
      if (Date.now() > deadline) {
        this.stop()
        throw new Error(`${this.label}: no discovery file for pid ${this.child.pid} in ${timeoutMs} ms:\n${this.log}`)
      }
      await sleep(250)
    }
  }

  get pid() {
    return this.child?.pid
  }

  get alive() {
    return !!this.child && this.child.exitCode === null && pidAlive(this.child.pid)
  }

  /** A hard stop (what a crash or a logoff does). */
  stop() {
    if (this.child) killTree(this.child.pid)
  }

  /** A normal close (WM_CLOSE on Windows): the app removes its discovery file; falls back to a hard stop. */
  async close(timeoutMs = 15_000) {
    if (!this.child) return true
    if (process.platform === 'win32') spawnSync('taskkill', ['/PID', String(this.child.pid)], { stdio: 'ignore' })
    else this.child.kill('SIGTERM')
    if (await this.waitExit(timeoutMs)) return true
    this.stop()
    return false
  }

  async waitExit(timeoutMs = 15_000) {
    const deadline = Date.now() + timeoutMs
    while (this.alive && Date.now() < deadline) await sleep(200)
    return !this.alive
  }
}

/**
 * A scripted MCP client over stdio. It spawns the connector exactly as an
 * agent does (command, arguments, newline-delimited JSON-RPC on stdin/stdout)
 * and keeps the session open for as long as the scenario needs.
 */
export class McpSession {
  constructor(command, args, { env = {}, label = 'mcp' } = {}) {
    this.label = label
    this.nextId = 1
    this.pending = new Map()
    this.notifications = []
    this.stderr = ''
    this.buffer = ''
    this.exited = null
    this.child = spawn(command, args, {
      env: { ...process.env, ...env },
      stdio: ['pipe', 'pipe', 'pipe'],
      windowsHide: true,
    })
    this.child.stdout.on('data', (chunk) => this.#onData(chunk))
    this.child.stderr.on('data', (chunk) => {
      this.stderr += chunk.toString()
    })
    this.child.on('exit', (code, signal) => {
      this.exited = { code, signal }
      for (const [, waiter] of this.pending) waiter.reject(new Error(`${label}: connector exited (${code ?? signal})`))
      this.pending.clear()
    })
  }

  #onData(chunk) {
    this.buffer += chunk.toString()
    let index
    while ((index = this.buffer.indexOf('\n')) >= 0) {
      const line = this.buffer.slice(0, index).trim()
      this.buffer = this.buffer.slice(index + 1)
      if (!line) continue
      let message
      try {
        message = JSON.parse(line)
      } catch {
        this.notifications.push({ unparsable: line })
        continue
      }
      if (message.id !== undefined && this.pending.has(message.id)) {
        this.pending.get(message.id).resolve(message)
        this.pending.delete(message.id)
      } else {
        this.notifications.push(message)
      }
    }
  }

  request(method, params = {}, { timeoutMs = 60_000 } = {}) {
    if (this.exited) return Promise.reject(new Error(`${this.label}: connector already exited (${JSON.stringify(this.exited)})`))
    const id = this.nextId++
    const message = { jsonrpc: '2.0', id, method, params }
    return new Promise((resolve, reject) => {
      const timer = setTimeout(() => {
        this.pending.delete(id)
        reject(new Error(`${this.label}: ${method} timed out after ${timeoutMs} ms`))
      }, timeoutMs)
      this.pending.set(id, {
        resolve: (value) => {
          clearTimeout(timer)
          resolve(value)
        },
        reject: (error) => {
          clearTimeout(timer)
          reject(error)
        },
      })
      this.child.stdin.write(`${JSON.stringify(message)}\n`)
    })
  }

  notify(method, params = {}) {
    this.child.stdin.write(`${JSON.stringify({ jsonrpc: '2.0', method, params })}\n`)
  }

  async initialize() {
    const reply = await this.request('initialize', {
      protocolVersion: '2025-06-18',
      capabilities: {},
      clientInfo: { name: 'entropia-e2e-scripted-client', version: '1' },
    })
    if (!reply.error) this.notify('notifications/initialized')
    return reply
  }

  async tools() {
    const reply = await this.request('tools/list')
    return reply.result?.tools ?? []
  }

  callTool(name, args = {}, options) {
    return this.request('tools/call', { name, arguments: args }, options)
  }

  /** Wait until a notification matching `predicate` arrives (or time out). */
  async waitNotification(predicate, timeoutMs = 30_000) {
    const deadline = Date.now() + timeoutMs
    for (;;) {
      const found = this.notifications.find(predicate)
      if (found) return found
      if (Date.now() > deadline) return null
      await sleep(200)
    }
  }

  close() {
    if (this.child && !this.exited) killTree(this.child.pid)
  }
}

/** Text of a tools/call reply, whether it succeeded, failed as JSON-RPC or as a tool error. */
export function describeCall(reply) {
  if (reply.error) return `error ${reply.error.code}: ${reply.error.message}${reply.error.data ? ` [${JSON.stringify(reply.error.data).slice(0, 200)}]` : ''}`
  const text = (reply.result?.content ?? []).map((part) => part.text ?? '').join(' ').trim()
  return `${reply.result?.isError ? 'tool-error' : 'ok'}: ${text.slice(0, 240)}`
}

export const isAppClosedMessage = (text) => /abr[ií] la aplicaci[oó]n/i.test(text)

/** Results table: `record` returns a row, `print` shows them all. */
export class Report {
  constructor() {
    this.rows = []
  }

  record(scenario, client, pass, evidence) {
    this.rows.push({ scenario, client, pass, evidence })
    console.log(`${pass ? 'PASS' : 'FAIL'}  [${client}] ${scenario}\n      ${evidence}`)
  }

  print() {
    console.log('\n| Scenario | Client | Result | Evidence |\n|---|---|---|---|')
    for (const row of this.rows) {
      console.log(`| ${row.scenario} | ${row.client} | ${row.pass ? 'PASS' : 'FAIL'} | ${row.evidence.replace(/\|/g, '\\|')} |`)
    }
    return this.rows.every((row) => row.pass)
  }
}

export function requireEnv(name) {
  const value = process.env[name]
  if (!value) throw new Error(`set ${name} (see README.md)`)
  return value
}
