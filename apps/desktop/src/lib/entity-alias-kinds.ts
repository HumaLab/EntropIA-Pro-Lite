/**
 * Which kinds of entity each saved alias is about (T5 of
 * `odd/tasks/laboratory-navigation.md`, S4). An alias has no type of its own:
 * it is read from the archive's entities that carry either of its names.
 */
import { normalizeEntityAliasKey } from '@entropia/store'
import { readDistinctValues, type DistinctReader } from './entity-distinct'
import { parseTemporal } from './entity-temporal'
import type { EntityViewKind } from './entity-typed-ui'

/** `other`: no entity of a listed kind has the name (misc, custom, or none at all). */
export type AliasKind = EntityViewKind | 'other'

/** Stored types with a kind of their own; any other type can only mean `other`. */
const SOURCES: readonly { types: string[]; kindOf: (value: string) => AliasKind }[] = [
  { types: ['person'], kindOf: () => 'person' },
  { types: ['place'], kindOf: () => 'place' },
  { types: ['organization', 'institution'], kindOf: () => 'organization' },
  // Years, months, days and hours are all stored as dates.
  { types: ['date'], kindOf: (value) => parseTemporal(value)?.kind ?? 'date' },
]

/** One key per name, the one aliases use; composed and decomposed accents are the same. */
function keyOf(name: string): string {
  return normalizeEntityAliasKey(name.normalize('NFC'))
}

/**
 * The kinds of every alias, by row id; never an empty set. The number of
 * queries is fixed, and a failed read rejects: it is never `other`. `read` lets
 * the load that brought the rows share its reads; without it all are new.
 */
export async function loadAliasKinds(
  rows: readonly { id: string; alias: string; canonical: string }[],
  read: DistinctReader = readDistinctValues
): Promise<Map<string, Set<AliasKind>>> {
  if (rows.length === 0) return new Map()

  const kindsByName = new Map<string, Set<AliasKind>>()
  for (const { alias, canonical } of rows) {
    kindsByName.set(keyOf(alias), new Set())
    kindsByName.set(keyOf(canonical), new Set())
  }
  await Promise.all(
    SOURCES.map(async ({ types, kindOf }) => {
      for (const { value } of await read(types)) {
        kindsByName.get(keyOf(value))?.add(kindOf(value))
      }
    })
  )

  return new Map(
    rows.map(({ id, alias, canonical }) => {
      const kinds = new Set([
        ...kindsByName.get(keyOf(alias))!,
        ...kindsByName.get(keyOf(canonical))!,
      ])
      return [id, kinds.size > 0 ? kinds : new Set<AliasKind>(['other'])]
    })
  )
}
