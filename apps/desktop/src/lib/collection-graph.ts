import { buildAliasResolver, type AliasResolverRow } from '@entropia/store'
import type { GraphStructureSettings } from './analysis-settings'
import { buildRelationGraph, type RelationGraph, type RelationTriple } from './relation-graph'

// Only retain the last calculation. Passage evidence and WebGL state stay in the view.
let last: {
  key: string
  graph: RelationGraph
  resolveAlias: ReturnType<typeof buildAliasResolver>
} | undefined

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
  if (last?.key === key) return last
  const resolveAlias = buildAliasResolver(aliases)
  const graph = buildRelationGraph(rows, structure, expanded, resolveAlias)
  last = { key, graph, resolveAlias }
  return last
}
