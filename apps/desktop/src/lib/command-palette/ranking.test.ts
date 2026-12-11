import { describe, expect, it } from 'vitest'
import { rankPaletteItems, type RankableItem } from './ranking'

function item(id: string, title: string, aliases: string[] = []): RankableItem {
  return { id, title, aliases }
}

const CORPUS: RankableItem[] = [
  item('collections', 'Colecciones', ['colecciones', 'collections']),
  item('writing', 'Escritura', ['escribir', 'writing']),
  item('search', 'Búsqueda de documentos', ['buscar', 'search']),
  item('settings', 'Configuración', ['ajustes', 'settings']),
  item('theme', 'Cambiar tema', ['tema', 'theme']),
]

describe('rankPaletteItems', () => {
  it('returns everything in order when the query is empty', () => {
    expect(rankPaletteItems(CORPUS, '').map((entry) => entry.id)).toEqual([
      'collections',
      'writing',
      'search',
      'settings',
      'theme',
    ])
  })

  it('ranks an exact title match first', () => {
    const ranked = rankPaletteItems(CORPUS, 'escritura')
    expect(ranked[0]!.id).toBe('writing')
  })

  it('ranks prefix matches before substring matches', () => {
    const ranked = rankPaletteItems(CORPUS, 'colec')
    expect(ranked[0]!.id).toBe('collections')
  })

  it('matches case- and accent-insensitively', () => {
    const ranked = rankPaletteItems(CORPUS, 'BUSQUEDA')
    expect(ranked.map((entry) => entry.id)).toContain('search')
    const rankedAlias = rankPaletteItems(CORPUS, 'configuracion')
    expect(rankedAlias[0]!.id).toBe('settings')
  })

  it('matches aliases as well as titles', () => {
    const ranked = rankPaletteItems(CORPUS, 'ajustes')
    expect(ranked[0]!.id).toBe('settings')
  })

  it('matches every query token against title words', () => {
    const ranked = rankPaletteItems(CORPUS, 'cambiar tem')
    expect(ranked.map((entry) => entry.id)).toContain('theme')
  })

  it('falls back to a fuzzy subsequence match', () => {
    const ranked = rankPaletteItems(CORPUS, 'clcn')
    expect(ranked.map((entry) => entry.id)).toContain('collections')
  })

  it('excludes items that do not match at all', () => {
    const ranked = rankPaletteItems(CORPUS, 'zzz')
    expect(ranked).toEqual([])
  })

  it('is deterministic: ties keep their original order', () => {
    const tied = [item('b', 'Compartido x'), item('a', 'Compartido y')]
    const first = rankPaletteItems(tied, 'compartido').map((entry) => entry.id)
    const second = rankPaletteItems(tied, 'compartido').map((entry) => entry.id)
    expect(first).toEqual(['b', 'a'])
    expect(second).toEqual(first)
  })
})
