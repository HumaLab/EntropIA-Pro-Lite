import { invoke } from '@tauri-apps/api/core'
import { openExternalUrl } from './external-links'

/**
 * «Publicar en EntropIA Web»: each file of the collection export goes straight
 * to the person's account (src-tauri/src/entropia_web.rs). The first time, or
 * when the site forgot this computer, the browser opens so they approve it.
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

/** Opens the approval page and waits for it. Resolves to the connected account. */
export async function connectEntropiaWeb(): Promise<string> {
  const code = connectionCode()
  await openExternalUrl(await invoke<string>('entropia_web_connect_url', { code }))
  return invoke<string>('entropia_web_connect', { code })
}

/** Runs `action`, connecting through the browser first when the site asks for it. */
async function connected<T>(action: () => Promise<T>, onConnecting: () => void): Promise<T> {
  try {
    return await action()
  } catch (error) {
    if (!needsConnection(error)) throw error
    onConnecting()
    await connectEntropiaWeb()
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
 * «Publicar en mi sitio»: a manuscript goes as a hidden chapter to one of the
 * person's own sites. Sending it again updates the same chapter.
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
}

export interface PublishedChapter {
  sitio: string
  capitulo: string
  url: string
  publicado: boolean
  creado: boolean
}

export type ChapterTarget = { siteId: number } | { newSite: string }

/** Without `onConnecting` it only asks: it never opens the browser. */
export function listWebSites(documentId: string, onConnecting?: () => void): Promise<WebSites> {
  const ask = () => invoke<WebSites>('entropia_web_sites', { documentId })
  return onConnecting ? connected(ask, onConnecting) : ask()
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
      }),
    onConnecting
  )
}
