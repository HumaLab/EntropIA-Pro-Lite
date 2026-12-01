/**
 * An assistant's hand on the Navegador (`navegador_open`): the in-app help
 * chat at once, an external assistant once the owner approves. The backend
 * checks the request and emits it; the Navegador view is the only place that can load
 * a page (the webview needs the page area it measures), so the shell shows the
 * Navegador and leaves the request here for the view to carry out once mounted.
 */

import { listen as tauriListen } from '@tauri-apps/api/event'
import { writable, type Readable } from 'svelte/store'
import { resolveAddress, type SearchEngineId } from './navegador-address'
import type { View } from './navigation'

/** Same name as `OPEN_REQUEST_EVENT` in `src-tauri/src/navegador/agent_open.rs`. */
export const NAVEGADOR_OPEN_REQUEST_EVENT = 'navegador://open-request'

/** One of `url` (already through the URL policy) or `query` (a search). */
export type HelpNavegadorRequest = { url?: string; query?: string; newTab: boolean }

/** What the address bar would load for the request, searches included. */
export function requestAddress(request: HelpNavegadorRequest, engine: SearchEngineId): string {
  if (request.url) return request.url
  if (request.query) return resolveAddress(request.query, engine)
  return ''
}

/** The request waiting for the Navegador view; a newer one replaces it. */
export function createNavegadorRequests() {
  const pending = writable<HelpNavegadorRequest | null>(null)
  let current: HelpNavegadorRequest | null = null
  return {
    subscribe: pending.subscribe as Readable<HelpNavegadorRequest | null>['subscribe'],
    push(request: HelpNavegadorRequest): void {
      current = request
      pending.set(request)
    },
    /** The waiting request, handed out once. */
    take(): HelpNavegadorRequest | null {
      const taken = current
      current = null
      if (taken) pending.set(null)
      return taken
    },
  }
}

export type NavegadorRequests = ReturnType<typeof createNavegadorRequests>

export const navegadorRequests = createNavegadorRequests()

type Listen = (
  event: string,
  handler: (request: HelpNavegadorRequest) => void
) => Promise<() => void>

const listenTauri: Listen = (event, handler) =>
  tauriListen<HelpNavegadorRequest>(event, (message) => handler(message.payload))

/**
 * What the shell installs: each agent request is queued and the Navegador is
 * shown (its own workspace tab when it has one). Returns the function that
 * stops listening.
 */
export function installHelpNavegador(
  workspace: { navigateActive(view: View): void },
  deps: { listen: Listen; requests: NavegadorRequests } = {
    listen: listenTauri,
    requests: navegadorRequests,
  }
): () => void {
  let stopped = false
  let unlisten: (() => void) | null = null
  void deps
    .listen(NAVEGADOR_OPEN_REQUEST_EVENT, (request) => {
      if (!request?.url && !request?.query) return
      deps.requests.push({ url: request.url, query: request.query, newTab: !!request.newTab })
      workspace.navigateActive({ name: 'navegador' })
    })
    .then((stop) => {
      if (stopped) stop()
      else unlisten = stop
    })
    .catch((reason) => console.warn('[help] could not follow Navegador requests:', reason))
  return () => {
    stopped = true
    unlisten?.()
  }
}
