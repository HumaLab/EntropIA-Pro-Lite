/**
 * The Navegador's start page: the sites a blank tab offers as tiles. The list
 * is the person's (they add, edit and remove tiles) and lives in the app
 * settings as JSON; until they change it, it is the seven sites below.
 */

export interface Shortcut {
  id: string
  title: string
  url: string
}

export interface ShortcutDraft {
  title: string
  url: string
}

export const SHORTCUTS_SETTING_KEY = 'navegador_shortcuts'
export const MAX_SHORTCUTS = 24

export const DEFAULT_SHORTCUTS: readonly Shortcut[] = [
  { id: 'hlab', title: 'HLab', url: 'https://hlab.com.ar/' },
  { id: 'archive', title: 'Internet Archive', url: 'https://archive.org/' },
  {
    id: 'americalee',
    title: 'AméricaLee',
    url: 'https://americalee.cedinci.org/s/americalee/page/bienvenides',
  },
  { id: 'europeana', title: 'Europeana', url: 'https://www.europeana.eu/es/collections' },
  { id: 'ahira', title: 'AHIRA', url: 'https://ahira.com.ar/' },
  { id: 'scholar', title: 'Google Scholar', url: 'https://scholar.google.com/' },
  { id: 'duckduckgo', title: 'DuckDuckGo', url: 'https://duckduckgo.com/' },
]

/** A web address for a tile, or null: only http(s), `https://` added to a bare host. */
export function normalizeShortcutUrl(input: string): string | null {
  const text = input.trim()
  if (!text || /\s/.test(text)) return null
  const withScheme = /^[a-z][a-z0-9+.-]*:/i.test(text) ? text : `https://${text}`
  try {
    const url = new URL(withScheme)
    if (url.protocol !== 'https:' && url.protocol !== 'http:') return null
    if (!url.hostname.includes('.') && url.hostname !== 'localhost') return null
    return url.href
  } catch {
    return null
  }
}

/** The host a tile shows under its title, without `www.`. */
export function shortcutHost(url: string): string {
  try {
    return new URL(url).hostname.replace(/^www\./, '')
  } catch {
    return url
  }
}

/** Up to two letters for the tile's badge: initials, or the first two letters. */
export function monogram(title: string): string {
  const [first, second] = title.trim().split(/\s+/).filter(Boolean)
  if (!first) return '?'
  const letters = second ? first.charAt(0) + second.charAt(0) : first.slice(0, 2)
  return letters.toUpperCase()
}

function isShortcut(value: unknown): value is Shortcut {
  if (typeof value !== 'object' || value === null) return false
  const { id, title, url } = value as Record<string, unknown>
  return (
    typeof id === 'string' &&
    typeof title === 'string' &&
    typeof url === 'string' &&
    normalizeShortcutUrl(url) === url
  )
}

/** The saved list; the defaults when nothing usable was saved. An empty list stays empty. */
export function parseShortcuts(raw: string | null | undefined): Shortcut[] {
  if (!raw) return [...DEFAULT_SHORTCUTS]
  try {
    const value: unknown = JSON.parse(raw)
    if (!Array.isArray(value)) return [...DEFAULT_SHORTCUTS]
    return value.filter(isShortcut).slice(0, MAX_SHORTCUTS)
  } catch {
    return [...DEFAULT_SHORTCUTS]
  }
}

export function serializeShortcuts(list: readonly Shortcut[]): string {
  return JSON.stringify(list.map(({ id, title, url }) => ({ id, title, url })))
}

function fromDraft(draft: ShortcutDraft): ShortcutDraft | null {
  const url = normalizeShortcutUrl(draft.url)
  if (!url) return null
  return { title: draft.title.trim() || shortcutHost(url), url }
}

/** The list with a new tile at the end, or null when the address is invalid or the list full. */
export function addShortcut(
  list: readonly Shortcut[],
  draft: ShortcutDraft,
  newId: () => string = () => crypto.randomUUID()
): Shortcut[] | null {
  if (list.length >= MAX_SHORTCUTS) return null
  const clean = fromDraft(draft)
  return clean ? [...list, { id: newId(), ...clean }] : null
}

/** The list with one tile changed, or null when the new address is invalid. */
export function updateShortcut(
  list: readonly Shortcut[],
  id: string,
  draft: ShortcutDraft
): Shortcut[] | null {
  const clean = fromDraft(draft)
  if (!clean) return null
  return list.map((shortcut) => (shortcut.id === id ? { id, ...clean } : shortcut))
}

export function removeShortcut(list: readonly Shortcut[], id: string): Shortcut[] {
  return list.filter((shortcut) => shortcut.id !== id)
}
