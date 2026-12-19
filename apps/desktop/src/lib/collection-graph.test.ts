import { expect, it } from 'vitest'
import { DEFAULT_GRAPH_SETTINGS } from './analysis-settings'
import { collectionGraph, previewGraph } from './collection-graph'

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

it('keeps a graph when two other collections are opened', () => {
  const get = (id: string) => collectionGraph(id, [], DEFAULT_GRAPH_SETTINGS.structure, [], [])
  const first = get('a')
  get('b')
  get('c')
  expect(get('a')).toBe(first)
})
