import { invoke } from '@tauri-apps/api/core'
import { navegadorRequests } from './help-navegador'
import { MICROSOFT_STORE_PRODUCT_URI } from './store-updates'
import { webPeek } from './web-peek'
import { workspace } from './workspace'

export function normalizeExternalUrl(rawUrl: string): string {
  // Exact equality, not parsing: the backend accepts this one string as-is.
  if (rawUrl === MICROSOFT_STORE_PRODUCT_URI) return rawUrl
  const url = new URL(rawUrl)
  if (url.protocol !== 'https:' && url.protocol !== 'http:') {
    throw new Error('Only HTTP(S) URLs can be opened externally.')
  }
  return url.href
}

/** Addresses the Navegador refuses (`url_policy.rs`): this computer and bare IPs. */
function isLocalAddress(url: string): boolean {
  const host = new URL(url).hostname
  return /(^|\.)localhost$|^\d+(\.\d+){3}$|^\[/.test(host)
}

/**
 * Opens a web page inside the app: in a small floating window over the screen
 * the person is on (`WebPeek`), or in a new tab of the Navegador when that is
 * already on screen. The Store listing and local addresses, which the
 * Navegador does not load, go to the system.
 */
export async function openExternalUrl(rawUrl: string): Promise<void> {
  const url = normalizeExternalUrl(rawUrl)
  if (url === MICROSOFT_STORE_PRODUCT_URI || isLocalAddress(url)) {
    await invoke('open_external_url', { url })
    return
  }
  const navegador = workspace.navegadorOwnerId
  if (navegador && workspace.visiblePaneIds.includes(navegador)) {
    navegadorRequests.push({ url, newTab: true })
  } else {
    webPeek.set({ url })
  }
}

export async function openExternalUrlFromClick(event: MouseEvent, rawUrl: string): Promise<void> {
  event.preventDefault()
  await openExternalUrl(rawUrl)
}
