/**
 * Archive evidence for entity disambiguation (T4 of
 * `odd/tasks/entity-disambiguation.md`, S4/S5/S7): what each person name shares
 * with others — documents, relations and places. Read-only.
 *
 * It carries no dates on purpose (S5): the archive stores when a row was
 * ingested and which dates a text mentions, and neither says when a person was
 * active. Activity periods come from the user.
 *
 * Every person name keeps its own evidence, even one that already has an
 * accepted alias; only the *other* side of a relation, and places, are compared
 * by their canonical name.
 */
import { EntityRepo, normalizeEntityAliasKey } from '@entropia/store'
import { loadEntityAliasResolver } from './entity-aliases'
import { readDistinctValues, type DistinctReader } from './entity-distinct'
import { createTauriDbClient } from './tauri-db-client'

export interface MatchContextProfile {
  /** The best written spelling of the name. */
  name: string
  /** Ids of the items that mention the name. */
  documents: string[]
  /** Opaque signatures (role, predicate, other entity): equal means shared. */
  relations: string[]
  /** Normalized names of related or co-mentioned places. */
  places: string[]
}

/**
 * A page naming more places than this is a list (a gazetteer, an index): being
 * on it says nothing about a person. It also bounds the person × place pairs.
 */
export const MAX_PLACES_PER_PAGE = 25

interface MentionRow {
  itemId: string
  assetId: string | null
  entityType: 'person' | 'place'
  value: string
}

/** A distinct relation, as it was written. */
export interface TripleRow {
  subject: string
  predicate: string
  object: string
}

const MENTIONS_SQL = `SELECT DISTINCT item_id AS itemId, asset_id AS assetId,
         entity_type AS entityType, value
    FROM entities
   WHERE entity_type IN ('person', 'place')
     AND ${EntityRepo.aliasMention}`

const TRIPLES_SQL = `SELECT DISTINCT subject, predicate, object FROM triples WHERE ${EntityRepo.aliasRelation}`

/** Every distinct relation of the archive; always a new read. */
export function loadDistinctTriples(): Promise<TripleRow[]> {
  return createTauriDbClient().select<TripleRow>(TRIPLES_SQL)
}

/** Reads the load that asks can share with others; each one missing is a new read. */
export interface MatchContextReads {
  distinct?: DistinctReader
  triples?: () => Promise<TripleRow[]>
}

/** Normalizes each written form once: names repeat across the archive. */
function memoize(compute: (value: string) => string): (value: string) => string {
  const known = new Map<string, string>()
  return (value) => {
    let result = known.get(value)
    if (result === undefined) {
      result = compute(value)
      known.set(value, result)
    }
    return result
  }
}

/**
 * The evidence of every person name in the archive, keyed by
 * `normalizeEntityAliasKey(name)`. The number of queries is fixed, and people
 * are never compared with each other here. Rejects when the archive cannot be
 * read, so a failure is not mistaken for missing evidence.
 */
export async function loadMatchContext({
  distinct = readDistinctValues,
  triples: readTriples = loadDistinctTriples,
}: MatchContextReads = {}): Promise<Map<string, MatchContextProfile>> {
  const [people, mentions, triples, resolveAlias] = await Promise.all([
    distinct(['person']),
    createTauriDbClient().select<MentionRow>(MENTIONS_SQL),
    readTriples(),
    loadEntityAliasResolver(),
  ])

  const nameKey = memoize(normalizeEntityAliasKey)
  const canonicalKey = memoize((value) => normalizeEntityAliasKey(resolveAlias(value)))

  const evidence = new Map(
    people.map(({ value }) => [
      nameKey(value),
      {
        name: value,
        documents: new Set<string>(),
        relations: new Set<string>(),
        places: new Set<string>(),
      },
    ])
  )

  // Item-level mentions (no asset) form a page of their own.
  const pages = new Map<string, { people: Set<string>; places: Set<string> }>()
  const knownPlaces = new Set<string>()
  for (const { itemId, assetId, entityType, value } of mentions) {
    const pageKey = JSON.stringify([itemId, assetId])
    let page = pages.get(pageKey)
    if (!page) {
      page = { people: new Set(), places: new Set() }
      pages.set(pageKey, page)
    }
    if (entityType === 'place') {
      const place = canonicalKey(value)
      if (!place) continue
      knownPlaces.add(place)
      page.places.add(place)
    } else {
      const person = nameKey(value)
      evidence.get(person)?.documents.add(itemId)
      page.people.add(person)
    }
  }
  for (const page of pages.values()) {
    if (page.places.size > MAX_PLACES_PER_PAGE) continue
    for (const person of page.people) {
      const places = evidence.get(person)?.places
      if (places) for (const place of page.places) places.add(place)
    }
  }

  for (const { subject, predicate, object } of triples) {
    const relation = nameKey(predicate)
    const source = canonicalKey(subject)
    const target = canonicalKey(object)
    if (!relation || !source || !target || source === target) continue
    for (const [role, person, other] of [
      ['subject', nameKey(subject), target],
      ['object', nameKey(object), source],
    ] as const) {
      const profile = evidence.get(person)
      if (!profile) continue
      profile.relations.add(JSON.stringify([role, relation, other]))
      if (knownPlaces.has(other)) profile.places.add(other)
    }
  }

  return new Map(
    [...evidence].map(([key, { name, documents, relations, places }]) => [
      key,
      {
        name,
        documents: [...documents].sort(),
        relations: [...relations].sort(),
        places: [...places].sort(),
      },
    ])
  )
}
