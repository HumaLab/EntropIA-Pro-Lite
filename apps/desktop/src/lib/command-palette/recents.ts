/**
 * The palette's "Recientes" group (F03): only action ids, never document
 * titles or query text, most-recent-first, capped at eight.
 *
 * No archive id is readily available to scope this per archive (there is no
 * current-archive accessor in `$lib`), so the list is one global list per
 * profile, stored best-effort: when storage is unavailable the recents simply
 * do not persist for the session.
 */

const STORAGE_KEY = 'entropia:palette:recents'

export const PALETTE_RECENTS_CAP = 8

export function loadPaletteRecents(): string[] {
  try {
    const raw = localStorage.getItem(STORAGE_KEY)
    if (!raw) return []
    const parsed: unknown = JSON.parse(raw)
    if (!Array.isArray(parsed)) return []
    return parsed.filter((entry): entry is string => typeof entry === 'string' && entry !== '')
  } catch {
    return []
  }
}

export function recordPaletteRecent(actionId: string): void {
  const id = actionId.trim()
  if (!id) return
  try {
    const next = [id, ...loadPaletteRecents().filter((entry) => entry !== id)].slice(
      0,
      PALETTE_RECENTS_CAP
    )
    localStorage.setItem(STORAGE_KEY, JSON.stringify(next))
  } catch {
    // Storage unavailable: recents stay session-only (in-memory list is not
    // kept — the palette simply shows none on the next open).
  }
}

export function clearPaletteRecents(): void {
  try {
    localStorage.removeItem(STORAGE_KEY)
  } catch {
    // Best-effort, like the writes above.
  }
}
