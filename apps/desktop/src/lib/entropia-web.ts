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

export async function publishToEntropiaWeb(
  json: string,
  onConnecting: () => void
): Promise<PublishedCollection> {
  try {
    return await invoke<PublishedCollection>('entropia_web_publish', { json })
  } catch (error) {
    if (!RECONNECT.has(String(error))) throw error
    onConnecting()
    await connectEntropiaWeb()
    return invoke<PublishedCollection>('entropia_web_publish', { json })
  }
}
