/**
 * Relation graph of a collection (T-46): every subject and object of the
 * extracted triples is a node, every triple a link between them labelled with
 * its predicate. The same name written with other case or spacing is one node.
 */

import { normalizeGraphSettings, type GraphStructureSettings } from './analysis-settings'
import type { EntityAliasResolver } from './entity-aliases'

/**
 * Read-time canonicalization of a triple endpoint (entity aliases, T2): the
 * canonical name when the value has an alias, the value itself otherwise.
 * The default keeps every name as written, so existing callers behave
 * exactly as before; the views pass the store-backed resolver from
 * `./entity-aliases`. Pure: never reads the store.
 */
const identityAlias: EntityAliasResolver = (value) => value

export interface RelationTriple {
  subject: string
  predicate: string
  object: string
  /** The document the triple was read from; the click details list it. */
  itemId?: string
}

export interface GraphNode {
  id: string
  label: string
  /** Links touching this node; the 3D view sizes nodes by it. */
  degree: number
  /**
   * Distinct relations (subject, predicate, object) of this node the graph
   * does not draw (caps or filters): the relation list says the same.
   */
  hiddenRelations: number
}

export interface GraphLink {
  source: string
  target: string
  /** Distinct predicates between the pair, in first-seen order. */
  predicates: string[]
  /** How many triples state each predicate, aligned with `predicates`. Shown, never drawn. */
  counts: number[]
}

export interface RelationGraph {
  nodes: GraphNode[]
  links: GraphLink[]
  /** Nodes left out by filters or caps, so the view can say so. */
  hiddenNodes: number
  /**
   * Why: `thresholds` never qualified (minimums and relation weight);
   * `caps` qualified but did not fit in the maximums.
   */
  hiddenBy: { thresholds: number; caps: number }
}

/** More nodes than this turn a 3D graph into a hairball and slow the WebView. */
export const MAX_GRAPH_NODES = 300

export const key = (name: string) => name.trim().replace(/\s+/g, ' ').toLocaleLowerCase()

/** One relation's identity, as the relation list groups them. */
const relationKeyOf = (source: string, predicate: string, target: string) =>
  `${source}\u0000${key(predicate)}\u0000${target}`

/** A name of the data while the graph is built; never leaves buildRelationGraph. */
interface Entity {
  index: number
  id: string
  label: string
  asSubject: number
  asObject: number
  degree: number
  hiddenRelations: number
  /** Its relations that survive the weight filter. */
  star: Pair[]
}

/** The link between two entities plus what only the build needs. */
interface Pair {
  link: GraphLink
  source: Entity
  target: Entity
  weight: number
  predicateKeys: string[]
  shown: boolean
}

/**
 * `expanded`: entities the user asked to see whole; their stars are drawn
 * first and past the caps.
 */
export function buildRelationGraph(
  triples: readonly RelationTriple[],
  options: number | Partial<GraphStructureSettings> = MAX_GRAPH_NODES,
  expanded: readonly string[] = [],
  resolveAlias: EntityAliasResolver = identityAlias
): RelationGraph {
  const settings = normalizeGraphSettings({
    structure: typeof options === 'number' ? { maxEntities: options } : options,
  }).structure
  const entities = new Map<string, Entity>()
  const pairs = new Map<number, Pair>()
  // Names repeat across triples: resolve and normalize each written form once.
  const written = new Map<string, Entity | null>()
  const entityOf = (name: string) => {
    let entity = written.get(name)
    if (entity === undefined) {
      // Endpoints resolve through the alias list before grouping (S3): alias
      // forms of one person share the canonical node; weights and mention
      // counts add up. The label is the canonical name, whatever form came
      // first; names without an alias keep the first-seen surface form.
      const resolved = resolveAlias(name)
      const id = key(resolved)
      entity = id ? (entities.get(id) ?? null) : null
      if (id && !entity) {
        entity = {
          index: entities.size,
          id,
          label: resolved.trim(),
          asSubject: 0,
          asObject: 0,
          degree: 0,
          hiddenRelations: 0,
          star: [],
        }
        entities.set(id, entity)
      }
      written.set(name, entity)
    }
    return entity
  }

  for (const triple of triples) {
    const source = entityOf(triple.subject)
    const target = entityOf(triple.object)
    // Count mentions per role and input occurrence, even for a self-reference.
    if (source) source.asSubject++
    if (target) target.asObject++
    // Empty and self pairs name an entity but never make a link.
    if (!source || !target || source === target) continue

    // Exact while there are fewer than 2^26 entities; both halves fit a double.
    const pairKey = source.index * 2 ** 26 + target.index
    let pair = pairs.get(pairKey)
    if (!pair) {
      pair = {
        link: { source: source.id, target: target.id, predicates: [], counts: [] },
        source,
        target,
        weight: 0,
        predicateKeys: [],
        shown: false,
      }
      pairs.set(pairKey, pair)
      source.degree++
      target.degree++
    }
    pair.weight++
    const { link, predicateKeys } = pair
    const predicate = triple.predicate.trim()
    const at = predicate ? link.predicates.indexOf(predicate) : -1
    if (at >= 0) {
      link.counts[at]!++
      continue
    }
    if (predicate) {
      link.predicates.push(predicate)
      link.counts.push(1)
    }
    // Distinct relations of the pair, keyed like the relation list (describeNode).
    const predicateKey = key(predicate)
    if (!predicateKeys.includes(predicateKey)) predicateKeys.push(predicateKey)
  }

  // Thresholds admit entities; an admitted entity brings every relation that
  // survives the weight filter and the entities on the other end, however
  // rare. A cap admits whole stars only, so no filter can leave a node without
  // the links that put it there. Order: aggregate; keep relations by weight;
  // admit seeds (degree, then role frequency) ranked by degree, mentions and
  // first appearance while their star fits both caps; add the relations among
  // admitted entities that still fit; then entities with no relation at all
  // in the data (only self-references), when asked. Links keep input order;
  // nodes keep original degree for sizing.
  const eligible = [...pairs.values()].filter((pair) => pair.weight >= settings.minRelationWeight)
  for (const pair of eligible) {
    pair.source.star.push(pair)
    pair.target.star.push(pair)
  }
  const order = [...entities.values()]
  const mentions = (entity: Entity) => entity.asSubject + entity.asObject
  const seeds = order
    .filter(
      (entity) =>
        entity.degree >= settings.minDegree &&
        (entity.asSubject >= settings.minSubjectFrequency ||
          entity.asObject >= settings.minObjectFrequency)
    )
    // Stable sort preserves first appearance on ties without rescanning order.
    .sort((a, b) => b.degree - a.degree || mentions(b) - mentions(a))
  const seedSet = new Set(seeds)
  const admitted = new Set<Entity>()
  let shown = 0
  const show = (pair: Pair) => {
    if (pair.shown) return
    pair.shown = true
    shown++
  }
  // Asked-for entities come whole, whatever the caps say.
  for (const id of expanded) {
    const entity = entities.get(id)
    if (!entity) continue
    admitted.add(entity)
    for (const pair of entity.star) {
      show(pair)
      admitted.add(pair.source)
      admitted.add(pair.target)
    }
  }
  for (const seed of seeds) {
    const fresh = seed.star.filter((pair) => !pair.shown)
    if (!fresh.length) continue
    const newcomers = new Set(
      [seed, ...fresh.flatMap((pair) => [pair.source, pair.target])].filter(
        (entity) => !admitted.has(entity)
      )
    )
    if (admitted.size + newcomers.size > settings.maxEntities) continue
    if (shown + fresh.length > settings.maxRelations) continue
    for (const entity of newcomers) admitted.add(entity)
    for (const pair of fresh) show(pair)
  }
  for (const pair of eligible) {
    if (shown >= settings.maxRelations) break
    if (admitted.has(pair.source) && admitted.has(pair.target)) show(pair)
  }
  // Truly isolated: named in the data but never in a link (self-references).
  const isolated = settings.includeIsolated
    ? seeds.filter((entity) => entity.degree === 0 && !admitted.has(entity))
    : []
  for (const entity of isolated) {
    if (admitted.size >= settings.maxEntities) break
    admitted.add(entity)
  }
  for (const pair of pairs.values()) {
    if (pair.shown) continue
    pair.source.hiddenRelations += pair.predicateKeys.length
    pair.target.hiddenRelations += pair.predicateKeys.length
  }
  const visible = order.filter((entity) => admitted.has(entity))
  const caps = order.filter(
    (entity) => !admitted.has(entity) && seedSet.has(entity) && entity.star.length > 0
  ).length
  const hiddenNodes = order.length - visible.length

  return {
    nodes: visible.map(({ id, label, degree, hiddenRelations }) => ({
      id,
      label,
      degree,
      hiddenRelations,
    })),
    links: eligible.filter((pair) => pair.shown).map((pair) => pair.link),
    hiddenNodes,
    hiddenBy: { thresholds: hiddenNodes - caps, caps },
  }
}

/** A relation as first written, with how many triples state it. */
export type NodeRelation = RelationTriple & { count: number }

export interface NodeDetails {
  /** The node's triples as written, deduplicated, in first-seen order. */
  relations: NodeRelation[]
  /** Documents those triples come from, in first-seen order. */
  itemIds: string[]
}

/** What the 3D view shows when a node is clicked: its relations and the
 *  documents they were read from. */
export function describeNode(
  id: string,
  triples: readonly RelationTriple[],
  resolveAlias: EntityAliasResolver = identityAlias
): NodeDetails {
  const itemIds = new Set<string>()
  const relations = collectNodeRelations(
    id,
    triples,
    (name) => key(resolveAlias(name)),
    (row, self) => {
      if (!self && row.itemId) itemIds.add(row.itemId)
    }
  )
  return { relations, itemIds: [...itemIds] }
}

/** Self-references supply passage targets, but never a relation or a document in describeNode. */
export function collectNodeRelations<T extends RelationTriple>(
  id: string,
  triples: readonly T[],
  endpointKey: (name: string) => string,
  onIncident: (row: T, self: boolean, index: number) => void
): NodeRelation[] {
  const relations: NodeRelation[] = []
  const seen = new Map<string, NodeRelation>()
  for (let index = 0; index < triples.length; index++) {
    const triple = triples[index]!
    const source = endpointKey(triple.subject)
    const target = endpointKey(triple.object)
    if (source !== id && target !== id) continue
    onIncident(triple, source === target, index)
    if (source === target) continue
    const relationKey = relationKeyOf(source, triple.predicate, target)
    const known = seen.get(relationKey)
    if (known) {
      known.count++
    } else {
      const relation = {
        subject: triple.subject.trim(),
        predicate: triple.predicate.trim(),
        object: triple.object.trim(),
        count: 1,
      }
      seen.set(relationKey, relation)
      relations.push(relation)
    }
  }
  return relations
}

/** A link's hover text: its predicates, each with ×N when stated more than once. */
export function linkLabelText(link: GraphLink): string {
  return link.predicates
    .map((predicate, index) => {
      const count = link.counts[index] ?? 1
      return count > 1 ? `${predicate} ×${count}` : predicate
    })
    .join(' · ')
}

/**
 * A node's relations split by whether the graph draws them, with the same
 * identity the graph counts `hiddenRelations` with, so both always agree.
 */
export function splitRelations(
  relations: readonly NodeRelation[],
  graph: Pick<RelationGraph, 'links'>,
  resolveAlias: EntityAliasResolver = identityAlias
): { shown: NodeRelation[]; hidden: NodeRelation[] } {
  const drawn = new Set(graph.links.map((link) => `${link.source}\u0000${link.target}`))
  const shown: NodeRelation[] = []
  const hidden: NodeRelation[] = []
  for (const relation of relations) {
    const pair = `${key(resolveAlias(relation.subject))}\u0000${key(resolveAlias(relation.object))}`
    ;(drawn.has(pair) ? shown : hidden).push(relation)
  }
  return { shown, hidden }
}
