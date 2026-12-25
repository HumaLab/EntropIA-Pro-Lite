import { buildAliasResolver, type AliasResolverRow } from '@entropia/store'
import { analysisSlot, textBytes } from './analysis-cache'
import type { GraphStructureSettings } from './analysis-settings'
import type { EntityAliasResolver } from './entity-aliases'
import {
  buildRelationGraph,
  key as nameKey,
  type NodeRelation,
  type RelationGraph,
  type RelationTriple,
} from './relation-graph'

/** Resolve mentions once per live read. The first type wins for each canonical name. */
export function indexGraphEntities(
  entities: readonly { value: string; entityType: string }[],
  resolveAlias: EntityAliasResolver
) {
  const types = new Map<string, string>()
  const keys = new Map<string, string>()
  for (const { value, entityType } of entities) {
    if (keys.has(value)) continue
    const k = nameKey(resolveAlias(value))
    keys.set(value, k)
    if (!types.has(k)) types.set(k, entityType)
  }
  return { types, keys }
}

const entityIndexes = analysisSlot<{
  graphId: number
  inputs: string[]
  index: ReturnType<typeof indexGraphEntities>
}>()

/** Called after the live read. Graph identity covers aliases, not mention order or types. */
export function collectionEntityIndex(
  collectionId: string,
  entities: Parameters<typeof indexGraphEntities>[0],
  graph: ReturnType<typeof collectionGraph>
) {
  const previous = entityIndexes.get(collectionId)
  if (
    previous?.graphId === graph.id &&
    previous.inputs.length === entities.length * 2 &&
    entities.every(
      ({ value, entityType }, i) =>
        value === previous.inputs[i * 2] && entityType === previous.inputs[i * 2 + 1]
    )
  )
    return previous.index

  const index = indexGraphEntities(entities, graph.resolveAlias)
  const inputs: string[] = []
  for (const { value, entityType } of entities) inputs.push(value, entityType)
  let bytes = textBytes(inputs) + 96 * (index.keys.size + index.types.size)
  for (const key of index.keys.values()) bytes += 2 * key.length
  entityIndexes.setIfFits(collectionId, { graphId: graph.id, inputs, index }, bytes)
  return index
}

// This slot holds topology only. Passage evidence is revalidated independently.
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

// One small display-only prefix per collection, charged to the same LRU as its graph.
const nodeLists = analysisSlot<
  | {
      graphId: number
      nodeId: string
      count: number
      rows: Pick<NodeRelation, 'subject' | 'predicate' | 'object' | 'count'>[]
    }
  | undefined
>()

export function rememberNodeList(
  collectionId: string,
  graphId: number | undefined,
  nodeId: string,
  shown: readonly NodeRelation[]
) {
  if (graphId === undefined || !shown.length || !previewGraph(collectionId, graphId)) return
  const rows = shown.slice(0, 8).map(({ subject, predicate, object, count }) => ({
    subject,
    predicate,
    object,
    count,
  }))
  const bytes =
    textBytes([
      nodeId,
      ...rows.flatMap(({ subject, predicate, object }) => [subject, predicate, object]),
    ]) +
    64 * (rows.length + 1)
  nodeLists.set(collectionId, { graphId, nodeId, count: shown.length, rows }, bytes)
}

/** The canvas must already have matched the snapshot; a list never supplies evidence. */
export function takeNodeList(collectionId: string, graphId: number | undefined, nodeId: string) {
  const list = nodeLists.get(collectionId)
  if (!list || list.graphId !== graphId || list.nodeId !== nodeId) return
  nodeLists.set(collectionId, undefined, 0)
  return list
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
    2 * (key.length + JSON.stringify(graph).length) +
    textBytes(relations) +
    192 * (graph.nodes.length + graph.links.length + aliases.length)
  graphs.set(collectionId, result, bytes)
  return result
}
