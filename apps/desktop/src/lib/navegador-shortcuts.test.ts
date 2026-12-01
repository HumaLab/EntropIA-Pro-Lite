import { describe, expect, it } from 'vitest'
import {
  DEFAULT_SHORTCUTS,
  MAX_SHORTCUTS,
  addShortcut,
  monogram,
  normalizeShortcutUrl,
  parseShortcuts,
  removeShortcut,
  serializeShortcuts,
  shortcutHost,
  updateShortcut,
} from './navegador-shortcuts'

describe('default shortcuts', () => {
  it('are the seven sites, in order', () => {
    expect(DEFAULT_SHORTCUTS.map((shortcut) => shortcut.url)).toEqual([
      'https://hlab.com.ar/',
      'https://archive.org/',
      'https://americalee.cedinci.org/s/americalee/page/bienvenides',
      'https://www.europeana.eu/es/collections',
      'https://ahira.com.ar/',
      'https://scholar.google.com/',
      'https://duckduckgo.com/',
    ])
    expect(new Set(DEFAULT_SHORTCUTS.map((shortcut) => shortcut.id)).size).toBe(7)
  })
})

describe('parseShortcuts', () => {
  it('uses the defaults when nothing was saved or the value is unreadable', () => {
    expect(parseShortcuts(null)).toEqual(DEFAULT_SHORTCUTS)
    expect(parseShortcuts('not json')).toEqual(DEFAULT_SHORTCUTS)
    expect(parseShortcuts('{"a":1}')).toEqual(DEFAULT_SHORTCUTS)
  })

  it('keeps a saved list, even an empty one, and drops broken entries', () => {
    expect(parseShortcuts('[]')).toEqual([])
    const saved = serializeShortcuts([{ id: 'a', title: 'Archivo', url: 'https://archive.org/' }])
    const raw = saved.replace(']', ',{"id":"b","title":"x","url":"javascript:alert(1)"},3]')
    expect(parseShortcuts(raw)).toEqual([
      { id: 'a', title: 'Archivo', url: 'https://archive.org/' },
    ])
  })
})

describe('normalizeShortcutUrl', () => {
  it('adds https to a bare host and refuses what is not a web address', () => {
    expect(normalizeShortcutUrl(' hlab.com.ar ')).toBe('https://hlab.com.ar/')
    expect(normalizeShortcutUrl('http://example.com/a')).toBe('http://example.com/a')
    expect(normalizeShortcutUrl('javascript:alert(1)')).toBeNull()
    expect(normalizeShortcutUrl('file:///C:/x')).toBeNull()
    expect(normalizeShortcutUrl('dos palabras')).toBeNull()
    expect(normalizeShortcutUrl('')).toBeNull()
  })
})

describe('editing the list', () => {
  const base = [{ id: 'a', title: 'A', url: 'https://a.org/' }]

  it('adds at the end, with the host as the title when none is given', () => {
    const next = addShortcut(base, { title: '  ', url: 'b.org' }, () => 'new')
    expect(next).toEqual([...base, { id: 'new', title: 'b.org', url: 'https://b.org/' }])
  })

  it('refuses an invalid address and a full list', () => {
    expect(addShortcut(base, { title: 'x', url: 'nope' }, () => 'n')).toBeNull()
    const full = Array.from({ length: MAX_SHORTCUTS }, (_, i) => ({
      id: String(i),
      title: String(i),
      url: `https://s${i}.org/`,
    }))
    expect(addShortcut(full, { title: 'x', url: 'x.org' }, () => 'n')).toBeNull()
  })

  it('edits one in place and removes one', () => {
    expect(updateShortcut(base, 'a', { title: 'Nuevo', url: 'c.org' })).toEqual([
      { id: 'a', title: 'Nuevo', url: 'https://c.org/' },
    ])
    expect(updateShortcut(base, 'a', { title: 'x', url: 'mal' })).toBeNull()
    expect(removeShortcut(base, 'a')).toEqual([])
  })
})

describe('tile text', () => {
  it('shows the host without www and a two-letter monogram', () => {
    expect(shortcutHost('https://www.europeana.eu/es/collections')).toBe('europeana.eu')
    expect(monogram('Internet Archive')).toBe('IA')
    expect(monogram('hlab')).toBe('HL')
    expect(monogram('  ')).toBe('?')
  })
})
