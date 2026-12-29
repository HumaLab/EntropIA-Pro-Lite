import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import { writable } from 'svelte/store'
import { openExternalUrl } from './external-links'
import { t } from './i18n'
import { webPeek } from './web-peek'

/**
 * «Publicar en EntropIA Web»: each file of the collection export goes straight
 * to the person's account (src-tauri/src/entropia_web.rs). The first time, or
 * when the site forgot this computer, a floating window opens so they approve it.
 */

export interface PublishedCollection {
  proyecto: string
  url: string
  creado: boolean
  documentos: number
  imagenes: number
}

const RECONNECT = new Set(['entropia_web_not_connected', 'entropia_web_rejected'])

/** The site does not know this computer: connecting is the way forward. */
export function needsConnection(error: unknown): boolean {
  return RECONNECT.has(String(error))
}

function connectionCode(): string {
  const bytes = crypto.getRandomValues(new Uint8Array(24))
  return Array.from(bytes, (b) => b.toString(16).padStart(2, '0')).join('')
}

/** Carries `?puerto=`, where the approval comes back to this computer. */
let approvalPage = ''

/**
 * Shows the approval page: through sign-up for someone with no account yet,
 * through sign-in otherwise. Also reopens it, if the person closed the window.
 */
export function openApprovalPage(newAccount: boolean): Promise<void> {
  return openExternalUrl(newAccount ? `${approvalPage}&cuenta=nueva` : approvalPage)
}

/** Opens the approval page and waits for it. Resolves to the connected account. */
export async function connectEntropiaWeb(newAccount = false): Promise<string> {
  const code = connectionCode()
  approvalPage = await invoke<string>('entropia_web_connect_url', { code })
  await openApprovalPage(newAccount)
  const account = await invoke<string>('entropia_web_connect', { code })
  // Approved: out of the way, but alive. The browser forgets the sign-in with
  // its last page, and «Ver cómo queda» would ask for the account again.
  webPeek.update((peek) => peek && { ...peek, minimized: true })
  return account
}

/** Runs `action`, connecting through the browser first when the site asks for it. */
async function connected<T>(
  action: () => Promise<T>,
  onConnecting: () => void,
  newAccount = false
): Promise<T> {
  try {
    return await action()
  } catch (error) {
    if (!needsConnection(error)) throw error
    onConnecting()
    await connectEntropiaWeb(newAccount)
    return action()
  }
}

export function publishToEntropiaWeb(
  json: string,
  onConnecting: () => void
): Promise<PublishedCollection> {
  return connected(
    () => invoke<PublishedCollection>('entropia_web_publish', { json }),
    onConnecting
  )
}

/**
 * «Enviar a mi sitio»: a manuscript goes as a hidden chapter to one of the
 * person's own sites (or to the HLab blog, for its team). Sending it again updates the same chapter.
 */
export interface WebSite {
  id: number
  titulo: string
  publicado: boolean
  tiene_documento: boolean
}

export interface WebSites {
  cuenta: string
  sitios: WebSite[]
  /** The HLab blog, only for an account that may write there. */
  blog?: { tiene_documento: boolean } | null
}

export interface PublishedChapter {
  sitio: string
  capitulo: string
  url: string
  publicado: boolean
  creado: boolean
}

export type ChapterTarget = { siteId: number } | { newSite: string } | { blog: true }

/** Without `onConnecting` it only asks: it never opens the browser. */
export function listWebSites(
  documentId: string,
  onConnecting?: () => void,
  newAccount = false
): Promise<WebSites> {
  const ask = () => invoke<WebSites>('entropia_web_sites', { documentId })
  return onConnecting ? connected(ask, onConnecting, newAccount) : ask()
}

export function publishChapter(
  documentId: string,
  title: string,
  html: string,
  target: ChapterTarget,
  onConnecting: () => void
): Promise<PublishedChapter> {
  return connected(
    () =>
      invoke<PublishedChapter>('entropia_web_publish_writing', {
        documentId,
        title,
        html,
        siteId: 'siteId' in target ? target.siteId : null,
        newSite: 'newSite' in target ? target.newSite : null,
        blog: 'blog' in target,
      }),
    onConnecting
  )
}

/**
 * What is on its way to EntropIA Web, for the footer and the screen that sent
 * it: the send keeps going when the person leaves that screen.
 */
export interface WebSending {
  kind: 'collection' | 'writing'
  id: string
  name: string
  /** Waiting for the approval in the browser. */
  connecting?: boolean
  /** The collection goes in several files («tandas»). */
  part?: { index: number; total: number }
  /** Bytes that left this computer (src-tauri/src/entropia_web.rs). */
  sent: number
  total: number
}

export const webSending = writable<WebSending | null>(null)

/** Out of 100; null before the upload starts. */
export function sendingPercent(sending: WebSending): number | null {
  return sending.total > 0 ? Math.min(100, Math.round((sending.sent / sending.total) * 100)) : null
}

export function sendingLabel(sending: WebSending): string {
  const name = sending.name
  const percent = sendingPercent(sending)
  const text = sending.connecting
    ? t('entropiaWeb.sending.connecting')
    : percent === null
      ? t('entropiaWeb.sending.preparing', { name })
      : percent < 100
        ? t('entropiaWeb.sending.upload', { name, percent })
        : t('entropiaWeb.sending.saving', { name })
  return sending.part && sending.part.total > 1
    ? `${text} ${t('entropiaWeb.sending.part', sending.part)}`
    : text
}

/**
 * Runs one send to EntropIA Web, showing its progress in `webSending` until it
 * ends. `update` changes what the footer shows (a new part, connecting).
 */
// ponytail: one send at a time; the upload event carries no id. Add one if two sends can overlap.
export async function whileSending<T>(
  start: Omit<WebSending, 'sent' | 'total'>,
  run: (update: (patch: Partial<WebSending>) => void) => Promise<T>
): Promise<T> {
  const update = (patch: Partial<WebSending>) =>
    webSending.update((current) => current && { ...current, ...patch })
  webSending.set({ ...start, sent: 0, total: 0 })
  const unlisten = await listen<{ sent: number; total: number }>('entropia-web://upload', (event) =>
    update({ ...event.payload, connecting: false })
  ).catch(() => null)
  try {
    return await run(update)
  } finally {
    unlisten?.()
    webSending.set(null)
  }
}
