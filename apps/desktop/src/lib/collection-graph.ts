import { buildAliasResolver, type AliasResolverRow } from '@entropia/store'
import { analysisSlot } from './analysis-cache'
import type { GraphStructureSettings } from './analysis-settings'
import { buildRelationGraph, type RelationGraph, type RelationTriple } from './relation-graph'

// Passage evidence and WebGL state stay in the view.
let nextId = 0
const graphs = analysisSlot<{
  id: number
  key: string
  graph: RelationGraph
  resolveAlias: ReturnType<typeof buildAliasResolver>
}>()

export function previewGraph(collectionId: string, id: number | undefined) {
  if (id === undefined) return
  const cached = graphs.get(collectionId)
  return cached?.id === id ? cached.graph : undefined
}

export function collectionGraph(
  collectionId: string,
  rows: readonly RelationTriple[],
  structure: GraphStructureSettings,
  expanded: readonly string[],
  aliases: AliasResolverRow[]
) {
  // Compare exact inputs, including first-seen order, even after remote edits.
  const key = JSON.stringify([
    collectionId,
    structure,
    expanded,
    aliases,
    rows.map(({ subject, predicate, object }) => [subject, predicate, object]),
  ])
  const previous = graphs.get(collectionId)
  if (previous?.key === key) return previous
  const resolveAlias = buildAliasResolver(aliases)
  const graph = buildRelationGraph(rows, structure, expanded, resolveAlias)
  const result = { id: ++nextId, key, graph, resolveAlias }
  const bytes =
    2 * (key.length + JSON.stringify(graph).length) +
    192 * (graph.nodes.length + graph.links.length + aliases.length)
  graphs.set(collectionId, result, bytes)
  return result
}
