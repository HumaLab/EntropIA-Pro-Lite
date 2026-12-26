/**
 * Archive access for the suggestions of every kind that is not a person (T4 of
 * `odd/tasks/typed-entity-suggestions.md`, S1/S3/S4): each kind has its own
 * reference names and discarded matches, next to those of people.
 */
import type { DistinctEntityValue } from '@entropia/store'
import { getStore } from './db'
import { loadAuthorityState, updateAuthorityState, type AuthorityState } from './entity-authorities'
import { readDistinctValues, type DistinctReader } from './entity-distinct'
import { typedCollision, type MergeRole, type TypedKind } from './entity-typed-match'

/** Institutions are organizations here, whatever the archive called them. */
const ORGANIZATION_TYPES = ['organization', 'institution']

/** Every stored type, because an alias applies to all of them. */
const STORED_TYPES: Record<string, string[]> = {
  person: ['person'],
  place: ['place'],
  organization: ORGANIZATION_TYPES,
  date: ['date'],
  misc: ['misc'],
  custom: ['custom'],
}

function typesOf(kind: TypedKind): string[] {
  // Years, months, days and hours are all stored as dates.
  return kind === 'place' || kind === 'organization' ? STORED_TYPES[kind]! : ['date']
}

export function loadTypedState(kind: TypedKind): Promise<AuthorityState> {
  return loadAuthorityState(kind)
}

export function updateTypedState(
  kind: TypedKind,
  change: (state: AuthorityState) => AuthorityState
): Promise<AuthorityState> {
  return updateAuthorityState(change, kind)
}

/**
 * Distinct values of the kind; the temporal kinds share every stored date. A new
 * read unless the caller shares those of its own load.
 */
export function loadTypedValues(
  kind: TypedKind,
  read: DistinctReader = readDistinctValues
): Promise<DistinctEntityValue[]> {
  return read(typesOf(kind))
}

/** Whether another type of entity stands in the way of a name, see {@link typedCollision}. */
export type CollisionCheck = (name: string, role: MergeRole) => boolean

/**
 * Reads the names of the archive as they are now, with one query per type, to
 * check any number of them. A failed read rejects, it is never "safe".
 */
export async function loadCollisionCheck(kind: TypedKind | 'person'): Promise<CollisionCheck> {
  const perType = await Promise.all(
    Object.entries(STORED_TYPES).map(async ([type, types]) => {
      const values = await getStore().entities.listDistinctValues({ types })
      return values.map(({ value }) => ({ value, type }))
    })
  )
  // A new array per call: typedCollision caches by array identity.
  const all = perType.flat()
  return (name, role) => typedCollision(name, kind, role, all)
}

/** Whether these variants can become aliases of `canonical`, over a new read. */
export async function checkTypedMerge(
  kind: TypedKind | 'person',
  canonical: string,
  variants: string[]
): Promise<boolean> {
  const collides = await loadCollisionCheck(kind)
  return !collides(canonical, 'canonical') && !variants.some((name) => collides(name, 'variant'))
}
