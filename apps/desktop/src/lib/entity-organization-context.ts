/**
 * Archive evidence for the full names of acronyms (T1 of
 * `odd/tasks/organization-initials.md`, S1/S2): the documents and the related
 * entities an acronym and a full name share. Read-only.
 *
 * The number of queries is fixed. SQLite counts the shared documents; relations
 * are compared here, in one pass, because it cannot fold accents and is much
 * slower at it than reading them. A caller that has them already can share them.
 */
import { EntityRepo } from '@entropia/store'
import {
  acronymPairs,
  scoreAcronymPairs,
  type AcronymCandidate,
  type AcronymInput,
  type AcronymPair,
  type OrganizationEvidence,
} from './entity-acronym'
import { createTauriDbClient } from './tauri-db-client'
import { foldText } from './text-fold'

const ORGANIZATION_MENTION = `entity_type IN ('organization', 'institution')
     AND ${EntityRepo.aliasMention}`

const SPELLINGS_SQL = `SELECT value, COUNT(*) AS mentions
    FROM entities
   WHERE ${ORGANIZATION_MENTION}
   GROUP BY value`

/**
 * The names to look for, from rows of `[pair, side, name]`. Without the casts
 * SQLite would compare every name with every mention: it only looks up a column
 * of the same type.
 */
const NAMES = `name(pair, side, value) AS MATERIALIZED (
    SELECT CAST(json_extract(value, '$[0]') AS INTEGER), CAST(json_extract(value, '$[1]') AS INTEGER),
           CAST(json_extract(value, '$[2]') AS TEXT)
      FROM json_each(?)
  )`

// CROSS JOIN fixes the order: the archive is read once, looking names up.
const DOCUMENTS_SQL = `WITH ${NAMES}
  SELECT pair, COUNT(*) AS total
    FROM (
      SELECT name.pair
        FROM entities CROSS JOIN name ON name.value = entities.value
       WHERE ${ORGANIZATION_MENTION}
       GROUP BY name.pair, entities.item_id
      HAVING COUNT(DISTINCT name.side) = 2
    )
   GROUP BY pair`

const RELATIONS_SQL = `SELECT DISTINCT subject, object FROM triples WHERE ${EntityRepo.aliasRelation}`

interface CountRow {
  pair: number
  total: number
}

/** Every written form of the organizations, for {@link acronymPairs}. */
export function loadOrganizationSpellings(): Promise<{ value: string; mentions: number }[]> {
  return createTauriDbClient().select(SPELLINGS_SQL)
}

/** The two ends of a relation; anything else a shared read brings is ignored. */
export interface OrganizationRelation {
  subject: string
  object: string
}

export interface OrganizationContextOptions {
  /** The saved aliases: related entities are compared by their canonical name. */
  aliases: AcronymInput['aliases']
  /**
   * Relations of the whole archive that something else already reads. Called at
   * most once, and only when there are pairs; without it they are read here.
   */
  loadTriples?: () => Promise<readonly OrganizationRelation[]>
}

/** How many different entities are related to both sides of each pair. */
function countNeighbors(
  pairs: readonly AcronymPair[],
  relations: readonly OrganizationRelation[],
  aliases: AcronymInput['aliases']
): number[] {
  // Names repeat across relations, so each written form is folded once.
  const known = new Map<string, string>()
  function fold(name: string): string {
    let folded = known.get(name)
    if (folded === undefined) {
      folded = foldText(name).trim().replace(/\s+/g, ' ')
      known.set(name, folded)
    }
    return folded
  }
  const canonicals = new Map(aliases.map(({ alias, canonical }) => [fold(alias), fold(canonical)]))

  const sides = pairs.map(({ spellings }) =>
    [spellings.acronym, spellings.expansion].map((names) => [...new Set(names.map(fold))])
  )
  const neighbors = new Map(sides.flat(2).map((name) => [name, new Set<string>()]))
  function relate(name: string, other: string): void {
    // A year or a number in common says nothing.
    if (/\p{L}/u.test(other)) neighbors.get(name)?.add(canonicals.get(other) ?? other)
  }
  for (const { subject, object } of relations) {
    const [source, target] = [fold(subject), fold(object)]
    relate(source, target)
    relate(target, source)
  }

  const neighborsOf = (names: readonly string[]): Set<string> =>
    names.length === 1
      ? neighbors.get(names[0]!)!
      : new Set(names.flatMap((name) => [...neighbors.get(name)!]))
  return sides.map(([acronym, expansion]) => {
    const [few, many] = [neighborsOf(acronym!), neighborsOf(expansion!)].sort(
      (a, b) => a.size - b.size
    ) as [Set<string>, Set<string>]
    let total = 0
    for (const name of few) {
      if (many.has(name) && !acronym!.includes(name) && !expansion!.includes(name)) total++
    }
    return total
  })
}

/**
 * What each pair shares, by its key; a pair that shares nothing has no entry.
 * Rejects when the archive cannot be read, so a failure is not mistaken for
 * missing evidence.
 */
export async function loadOrganizationContext(
  pairs: readonly AcronymPair[],
  { aliases, loadTriples }: OrganizationContextOptions
): Promise<Map<string, OrganizationEvidence>> {
  if (pairs.length === 0) return new Map()

  const client = createTauriDbClient()
  const names = pairs.flatMap(({ spellings }, pair) =>
    [spellings.acronym, spellings.expansion].flatMap((written, side) =>
      written.map((name) => [pair, side, name])
    )
  )
  const [rows, relations] = await Promise.all([
    client.select<CountRow>(DOCUMENTS_SQL, [JSON.stringify(names)]),
    loadTriples ? loadTriples() : client.select<OrganizationRelation>(RELATIONS_SQL),
  ])
  const documents = new Map(rows.map(({ pair, total }) => [pair, total]))
  const neighbors = countNeighbors(pairs, relations, aliases)

  const context = new Map<string, OrganizationEvidence>()
  pairs.forEach(({ key }, pair) => {
    const evidence = { documents: documents.get(pair) ?? 0, neighbors: neighbors[pair]! }
    if (evidence.documents + evidence.neighbors > 0) context.set(key, evidence)
  })
  return context
}

/** The acronyms to propose over the archive as it is now, best first. */
export async function loadOrganizationAcronyms({
  state,
  ...options
}: Pick<AcronymInput, 'state'> & OrganizationContextOptions): Promise<AcronymCandidate[]> {
  const { aliases } = options
  const pairs = acronymPairs({ values: await loadOrganizationSpellings(), aliases, state })
  return scoreAcronymPairs(pairs, await loadOrganizationContext(pairs, options))
}
