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

/** One relation's identity, shared by the graph's counts and the relation list. */
const relationKeyOf = (source: string, predicate: string, target: string) =>
  `${source}\u0000${key(predicate)}\u0000${target}`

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
  const asSubject = new Map<string, number>()
  const asObject = new Map<string, number>()
  const weight = new Map<GraphLink, number>()
  const labels = new Map<string, string>()
  const pairs = new Map<string, GraphLink>()
  const degree = new Map<string, number>()
  const relationPair = new Map<string, GraphLink>()
  const nodeRelations = new Map<string, string[]>()

  for (const triple of triples) {
    // Endpoints resolve through the alias list before grouping (S3): alias
    // forms of one person share the canonical node; weights and mention
    // counts add up. The label is the canonical name, whatever form came
    // first; names without an alias keep the first-seen surface form.
    const source = key(resolveAlias(triple.subject))
    const target = key(resolveAlias(triple.object))
    // Count mentions per role and input occurrence, even for a self-reference.
    if (source) asSubject.set(source, (asSubject.get(source) ?? 0) + 1)
    if (target) asObject.set(target, (asObject.get(target) ?? 0) + 1)
    if (source && !labels.has(source)) labels.set(source, resolveAlias(triple.subject).trim())
    if (target && !labels.has(target)) labels.set(target, resolveAlias(triple.object).trim())
    // Empty and self pairs name an entity but never make a link.
    if (!source || !target || source === target) continue

    const pairKey = `${source}\u0000${target}`
    let link = pairs.get(pairKey)
    if (!link) {
      link = { source, target, predicates: [], counts: [] }
      pairs.set(pairKey, link)
      degree.set(source, (degree.get(source) ?? 0) + 1)
      degree.set(target, (degree.get(target) ?? 0) + 1)
    }
    weight.set(link, (weight.get(link) ?? 0) + 1)
    // Distinct relations per node, keyed like the relation list (describeNode).
    const relationKey = relationKeyOf(source, triple.predicate, target)
    if (!relationPair.has(relationKey)) {
      relationPair.set(relationKey, link)
      for (const id of [source, target]) {
        const known = nodeRelations.get(id)
        if (known) known.push(relationKey)
        else nodeRelations.set(id, [relationKey])
      }
    }
    const predicate = triple.predicate.trim()
    if (predicate) {
      const at = link.predicates.indexOf(predicate)
      if (at < 0) {
        link.predicates.push(predicate)
        link.counts.push(1)
      } else {
        link.counts[at]!++
      }
    }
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
  const eligible = [...pairs.values()].filter(
    (link) => weight.get(link)! >= settings.minRelationWeight
  )
  const star = new Map<string, GraphLink[]>()
  for (const link of eligible) {
    for (const id of [link.source, link.target]) {
      const links = star.get(id)
      if (links) links.push(link)
      else star.set(id, [link])
    }
  }
  const order = [...labels.keys()]
  const mentions = (id: string) => (asSubject.get(id) ?? 0) + (asObject.get(id) ?? 0)
  const seeds = order
    .filter(
      (id) =>
        (degree.get(id) ?? 0) >= settings.minDegree &&
        ((asSubject.get(id) ?? 0) >= settings.minSubjectFrequency ||
          (asObject.get(id) ?? 0) >= settings.minObjectFrequency)
    )
    // Stable sort preserves first appearance on ties without rescanning order.
    .sort((a, b) => (degree.get(b) ?? 0) - (degree.get(a) ?? 0) || mentions(b) - mentions(a))
  const seedSet = new Set(seeds)
  const admitted = new Set<string>()
  const shown = new Set<GraphLink>()
  // Asked-for entities come whole, whatever the caps say.
  for (const id of expanded) {
    if (!labels.has(id)) continue
    admitted.add(id)
    for (const link of star.get(id) ?? []) {
      shown.add(link)
      admitted.add(link.source)
      admitted.add(link.target)
    }
  }
  for (const seed of seeds) {
    const links = (star.get(seed) ?? []).filter((link) => !shown.has(link))
    if (!links.length) continue
    const newcomers = new Set(
      [seed, ...links.flatMap((link) => [link.source, link.target])].filter(
        (id) => !admitted.has(id)
      )
    )
    if (admitted.size + newcomers.size > settings.maxEntities) continue
    if (shown.size + links.length > settings.maxRelations) continue
    for (const id of newcomers) admitted.add(id)
    for (const link of links) shown.add(link)
  }
  for (const link of eligible) {
    if (shown.size >= settings.maxRelations) break
    if (admitted.has(link.source) && admitted.has(link.target)) shown.add(link)
  }
  // Truly isolated: named in the data but never in a link (self-references).
  const isolated = settings.includeIsolated
    ? seeds.filter((id) => (degree.get(id) ?? 0) === 0 && !admitted.has(id))
    : []
  for (const id of isolated) {
    if (admitted.size >= settings.maxEntities) break
    admitted.add(id)
  }
  const visible = order.filter((id) => admitted.has(id))

  return {
    nodes: visible.map((id) => ({
      id,
      label: labels.get(id)!,
      degree: degree.get(id) ?? 0,
      hiddenRelations: (nodeRelations.get(id) ?? []).filter(
        (relation) => !shown.has(relationPair.get(relation)!)
      ).length,
    })),
    links: eligible.filter((link) => shown.has(link)),
    hiddenNodes: labels.size - visible.length,
    hiddenBy: {
      thresholds: order.filter((id) => !admitted.has(id) && !(seedSet.has(id) && star.has(id)))
        .length,
      caps: order.filter((id) => !admitted.has(id) && seedSet.has(id) && star.has(id)).length,
    },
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
