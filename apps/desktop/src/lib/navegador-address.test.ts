import { describe, expect, it } from 'vitest'
import {
  DEFAULT_SEARCH_ENGINE,
  SEARCH_ENGINES,
  parseSearchEngine,
  resolveAddress,
} from './navegador-address'

describe('resolveAddress', () => {
  it('keeps what looks like an address', () => {
    for (const text of [
      'hlab.com.ar',
      'https://archive.org/',
      'http://example.com/a b',
      'www.europeana.eu/es/collections',
      'localhost:1420',
      '192.168.0.1',
      'example.com:8443/x?y=1',
      'about:blank',
    ]) {
      expect(resolveAddress(text, 'duckduckgo')).toBe(text)
    }
  })

  it('searches what is not an address, in the chosen engine', () => {
    expect(resolveAddress('huelga obreros del pescado 1965', 'duckduckgo')).toBe(
      'https://duckduckgo.com/?q=huelga%20obreros%20del%20pescado%201965'
    )
    expect(resolveAddress('archivo', 'brave')).toBe('https://search.brave.com/search?q=archivo')
    expect(resolveAddress('1.9.2', 'google')).toBe('https://www.google.com/search?q=1.9.2')
    expect(resolveAddress('¿qué es OCR?', 'startpage')).toBe(
      'https://www.startpage.com/sp/search?query=%C2%BFqu%C3%A9%20es%20OCR%3F'
    )
  })

  it('trims, and leaves empty text empty', () => {
    expect(resolveAddress('  hlab.com.ar  ', 'duckduckgo')).toBe('hlab.com.ar')
    expect(resolveAddress('   ', 'duckduckgo')).toBe('')
  })

  it('passes DuckDuckGo bangs through as a search', () => {
    expect(resolveAddress('!scholar huelga', 'duckduckgo')).toBe(
      'https://duckduckgo.com/?q=!scholar%20huelga'
    )
  })
})

describe('parseSearchEngine', () => {
  it('defaults to DuckDuckGo for anything unknown', () => {
    expect(DEFAULT_SEARCH_ENGINE).toBe('duckduckgo')
    expect(parseSearchEngine(null)).toBe('duckduckgo')
    expect(parseSearchEngine('bing')).toBe('duckduckgo')
    expect(parseSearchEngine('brave')).toBe('brave')
  })

  it('offers the four engines', () => {
    expect(SEARCH_ENGINES.map((engine) => engine.id)).toEqual([
      'duckduckgo',
      'brave',
      'google',
      'startpage',
    ])
  })
})
