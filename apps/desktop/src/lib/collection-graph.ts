import { buildAliasResolver, type AliasResolverRow } from '@entropia/store'
import { analysisSlot, textBytes } from './analysis-cache'
import type { GraphStructureSettings } from './analysis-settings'
import type { EntityAliasResolver } from './entity-aliases'
import {
  buildRelationGraph,
  key as nameKey,
  type RelationGraph,
  type RelationTriple,
} from './relation-graph'

/** Only the first mention of each raw name can supply a type. */
export function graphEntityTypes(
  entities: readonly { value: string; entityType: string }[],
  resolveAlias: EntityAliasResolver
) {
  const byName = new Map<string, string>()
  const seen = new Set<string>()
  for (const { value, entityType } of entities) {
    if (seen.has(value)) continue
    seen.add(value)
    const k = nameKey(resolveAlias(value))
    if (!byName.has(k)) byName.set(k, entityType)
  }
  return byName
}

// Passage evidence and WebGL state stay in the view.
let nextId = 0
const graphs = analysisSlot<{
  id: number
  key: string
  relations: readonly string[]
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
  // Revalidate freshly read rows against the saved text without serializing them again.
  const key = JSON.stringify([collectionId, structure, expanded, aliases])
  const previous = graphs.get(collectionId)
  if (
    previous?.key === key &&
    previous.relations.length === rows.length * 3 &&
    rows.findIndex(
      (row, i) =>
        !row ||
        row.subject !== previous.relations[i * 3] ||
        row.predicate !== previous.relations[i * 3 + 1] ||
        row.object !== previous.relations[i * 3 + 2]
    ) === -1
  ) {
    return previous
  }
  const relations: string[] = []
  for (const { subject, predicate, object } of rows) relations.push(subject, predicate, object)
  const resolveAlias = buildAliasResolver(aliases)
  const graph = buildRelationGraph(rows, structure, expanded, resolveAlias)
  const result = { id: ++nextId, key, relations, graph, resolveAlias }
  const bytes =
    2 * (key.length + JSON.stringify(graph).length) + textBytes(relations) +
    192 * (graph.nodes.length + graph.links.length + aliases.length)
  graphs.set(collectionId, result, bytes)
  return result
}
