/**
 * The start page's pictures: the Navegador captures the page of a site that
 * has a tile, a moment after it finishes loading, and the backend keeps one
 * small PNG per site in the cache (`navegador/thumbs.rs`). A tile with no
 * picture yet shows a plain placeholder.
 */
import { invoke } from '@tauri-apps/api/core'
import type { Shortcut } from './navegador-shortcuts'

/** How long a loaded page settles (late images, fonts) before its capture. */
export const THUMBNAIL_DELAY_MS = 1500

/** The key a tile's picture is kept under: the host, lowercase, without `www.`. */
export function tileSite(url: string): string | null {
  try {
    const { protocol, hostname } = new URL(url)
    if (protocol !== 'https:' && protocol !== 'http:') return null
    return hostname.toLowerCase().replace(/^www\./, '') || null
  } catch {
    return null
  }
}

/** The site of the tile a loaded page belongs to, or null when no tile does. */
export function thumbnailSite(
  url: string | null | undefined,
  shortcuts: readonly Shortcut[]
): string | null {
  if (!url) return null
  const site = tileSite(url)
  if (!site) return null
  return shortcuts.some((shortcut) => tileSite(shortcut.url) === site) ? site : null
}

/** The saved pictures of `sites`, as `data:` URLs by site. */
export async function navegadorThumbnails(sites: string[]): Promise<Record<string, string>> {
  return (await invoke<Record<string, string> | null>('navegador_thumbnails', { sites })) ?? {}
}

/** Capture the page on screen as the picture of `site`; the site kept, or null. */
export function navegadorCaptureThumbnail(site: string): Promise<string | null> {
  return invoke<string | null>('navegador_capture_thumbnail', { expected: site })
}
