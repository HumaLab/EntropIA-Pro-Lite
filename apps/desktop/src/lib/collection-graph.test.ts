import { expect, it, vi } from 'vitest'
import { DEFAULT_GRAPH_SETTINGS } from './analysis-settings'
import {
  collectionEntityIndex,
  collectionGraph,
  indexGraphEntities,
  previewGraph,
} from './collection-graph'

it('previews only the exact graph left on this history entry', () => {
  const rows = [{ subject: 'A', predicate: 'p', object: 'B' }]
  const first = collectionGraph('preview', rows, DEFAULT_GRAPH_SETTINGS.structure, [], [])
  expect(previewGraph('preview', first.id)).toBe(first.graph)
  expect(previewGraph('another', first.id)).toBeUndefined()
  collectionGraph('preview', [], DEFAULT_GRAPH_SETTINGS.structure, [], [])
  expect(previewGraph('preview', first.id)).toBeUndefined()
  expect(previewGraph('preview', undefined)).toBeUndefined()
})

it('reuses the last graph only for the same ordered relations, aliases and structure', () => {
  const rows = [
    { subject: 'A', predicate: 'p', object: 'B' },
    { subject: 'A', predicate: 'q', object: 'C' },
  ]
  const structure = DEFAULT_GRAPH_SETTINGS.structure
  const first = collectionGraph('one', rows, structure, [], [])
  expect(collectionGraph('one', structuredClone(rows), structure, [], [])).toBe(first)
  const reversed = collectionGraph('one', [...rows].reverse(), structure, [], [])
  expect(reversed.graph.nodes.map((node) => node.label)).toEqual(['A', 'C', 'B'])
  const aliases = [{ aliasKey: 'a', canonical: 'Alpha' }]
  const renamed = collectionGraph('one', rows, structure, [], aliases)
  expect(renamed.graph.nodes[0]?.label).toBe('Alpha')
  const changed = collectionGraph(
    'one',
    rows,
    structure,
    [],
    [{ aliasKey: 'a', canonical: 'Aleph' }]
  )
  expect(changed.resolveAlias('A')).toBe('Aleph')
  expect(previewGraph('one', renamed.id)).toBeUndefined()
  const strict = { ...structure, minDegree: 10 }
  expect(collectionGraph('one', rows, strict, [], aliases).graph.nodes).toEqual([])
  const expanded = collectionGraph('one', rows, strict, ['alpha'], aliases)
  expect(expanded.graph.nodes).toHaveLength(3)
  expect(collectionGraph('two', rows, strict, ['alpha'], aliases)).not.toBe(expanded)
  rows[0]!.predicate = 'edited'
  expect(
    collectionGraph('two', rows, strict, ['alpha'], aliases).graph.links[0]?.predicates
  ).toEqual(['edited'])
})

it('validates freshly read ordered triples without serializing their text again', () => {
  const rows = Array.from({ length: 4096 }, (_, index) => ({
    subject: 'Álvaro',
    predicate: 'visita',
    object: `Lugar ${index % 29}`,
  }))
  const id = 'warm-validation'
  const structure = DEFAULT_GRAPH_SETTINGS.structure
  const aliases = [{ aliasKey: 'álvaro', canonical: 'Álvaro Núñez' }]
  const first = collectionGraph(id, rows, structure, [], aliases)
  const freshRows = rows.map((row) => ({ ...row, evidenceText: 'new evidence' }))
  const stringify = vi.spyOn(JSON, 'stringify')
  let validated: typeof first
  let serialized: number
  try {
    validated = collectionGraph(id, freshRows, structure, [], aliases)
    serialized = stringify.mock.results.reduce(
      (sum, result) => sum + (typeof result.value === 'string' ? result.value.length : 0),
      0
    )
  } finally {
    stringify.mockRestore()
  }
  expect(validated).toBe(first)
  expect(serialized).toBe(JSON.stringify([id, structure, [], aliases]).length)
  freshRows.at(-1)!.object = 'Último lugar'
  expect(collectionGraph(id, freshRows, structure, [], aliases)).not.toBe(first)
})

it('uses the first type in mention order and resolves each distinct raw name once per read', () => {
  const mentions = Array.from(
    { length: 4096 },
    (_, index) =>
      [
        { value: 'Alias', entityType: 'person' },
        { value: 'Álvaro', entityType: 'organization' },
        { value: 'Lima', entityType: 'place' },
        { value: 'Alias', entityType: 'organization' },
      ][index % 4]!
  )
  const resolveAlias = vi.fn((value: string) => (value === 'Alias' ? 'Álvaro' : value))
  const initial = indexGraphEntities(mentions, resolveAlias)
  expect(initial.keys.get('Alias')).toBe('álvaro')
  expect(initial.types).toEqual(
    new Map([
      ['álvaro', 'person'],
      ['lima', 'place'],
    ])
  )
  expect(resolveAlias).toHaveBeenCalledTimes(3)
  const next = indexGraphEntities(mentions, (value) => (value === 'Alias' ? 'Otro' : value))
  expect(next.keys.get('Alias')).toBe('otro')
  expect(next.types).toEqual(
    new Map([
      ['otro', 'person'],
      ['álvaro', 'organization'],
      ['lima', 'place'],
    ])
  )
})

it('reuses only the same ordered names and types under the verified alias mapping', () => {
  const id = 'return-to-node'
  const rows = [{ subject: 'Alias', predicate: 'visita', object: 'Lima' }]
  const graph = (canonical: string) =>
    collectionGraph(
      id,
      rows,
      DEFAULT_GRAPH_SETTINGS.structure,
      [],
      [{ aliasKey: 'alias', canonical }]
    )
  const mentions = [
    { value: 'Alias', entityType: 'person' },
    { value: 'José', entityType: 'organization' },
  ]
  const initial = collectionEntityIndex(id, mentions, graph('José'))
  expect(initial.types.get('josé')).toBe('person')
  expect(collectionEntityIndex(id, structuredClone(mentions), graph('José'))).toBe(initial)
  const renamed = collectionEntityIndex(id, mentions, graph('Otro'))
  expect(renamed.keys.get('Alias')).toBe('otro')
  expect(renamed.types.get('josé')).toBe('organization')
  mentions[0]!.value = 'José'
  expect(collectionEntityIndex(id, mentions, graph('Otro')).keys.has('Alias')).toBe(false)
  mentions.reverse()
  expect(collectionEntityIndex(id, mentions, graph('Otro')).types.get('josé')).toBe('organization')
  mentions[0]!.entityType = 'place'
  expect(collectionEntityIndex(id, mentions, graph('Otro')).types.get('josé')).toBe('place')
})

it('keeps a graph when two other collections are opened', () => {
  const get = (id: string) => collectionGraph(id, [], DEFAULT_GRAPH_SETTINGS.structure, [], [])
  const first = get('a')
  get('b')
  get('c')
  expect(get('a')).toBe(first)
})
