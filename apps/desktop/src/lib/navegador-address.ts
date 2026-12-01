/**
 * What the Navegador's address bar does with typed text: an address goes to
 * the page as typed (the backend's URL policy adds `https://` and checks it);
 * anything else becomes a search in the person's engine, as in Chrome.
 */

export type SearchEngineId = 'duckduckgo' | 'brave' | 'google' | 'startpage'

export interface SearchEngine {
  id: SearchEngineId
  label: string
  /** The results page; the query is appended, percent-encoded. */
  searchUrl: string
}

export const SEARCH_ENGINES: readonly SearchEngine[] = [
  { id: 'duckduckgo', label: 'DuckDuckGo', searchUrl: 'https://duckduckgo.com/?q=' }, // keep in sync with DUCKDUCKGO_SEARCH
  { id: 'brave', label: 'Brave', searchUrl: 'https://search.brave.com/search?q=' },
  { id: 'google', label: 'Google', searchUrl: 'https://www.google.com/search?q=' },
  {
    id: 'startpage',
    label: 'Startpage',
    searchUrl: 'https://www.startpage.com/sp/search?query=',
  },
]

const DUCKDUCKGO_SEARCH = 'https://duckduckgo.com/?q='

export const SEARCH_ENGINE_SETTING_KEY = 'navegador_search_engine'
export const DEFAULT_SEARCH_ENGINE: SearchEngineId = 'duckduckgo'

/** The engine a stored setting names, or the default for anything else. */
export function parseSearchEngine(value: string | null | undefined): SearchEngineId {
  return SEARCH_ENGINES.find((engine) => engine.id === value)?.id ?? DEFAULT_SEARCH_ENGINE
}

const SCHEME = /^[a-z][a-z0-9+.-]*:/i
const HOST_WITH_TLD = /^[^\s/?#]+\.[a-z]{2,}\.?(:\d+)?([/?#]\S*)?$/i
const IPV4 = /^\d{1,3}(\.\d{1,3}){3}(:\d+)?([/?#]\S*)?$/
const LOCALHOST = /^localhost(:\d+)?([/?#]\S*)?$/i

/** Whether `text` is meant as an address rather than words to search for. */
function looksLikeAddress(text: string): boolean {
  if (SCHEME.test(text) && !/\s/.test(text.split(':', 1)[0] ?? '')) {
    // `about:blank`, `https://…`; not "nota: algo", whose "scheme" is followed by a space.
    return !/^[^:]+:\s/.test(text)
  }
  if (/\s/.test(text)) return false
  return HOST_WITH_TLD.test(text) || IPV4.test(text) || LOCALHOST.test(text)
}

/** The text to load for what was typed: the address itself, or a search for it. */
export function resolveAddress(typed: string, engine: SearchEngineId): string {
  const text = typed.trim()
  if (!text || looksLikeAddress(text)) return text
  const searchUrl = SEARCH_ENGINES.find((candidate) => candidate.id === engine)?.searchUrl
  return `${searchUrl ?? DUCKDUCKGO_SEARCH}${encodeURIComponent(text)}`
}
