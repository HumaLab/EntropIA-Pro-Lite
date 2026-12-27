/**
 * Merging several suggested groups by hand (S3 of
 * `odd/tasks/alias-merge-direction.md`): an acronym and its full name read
 * differently, so only the owner can say they are one entity. This says which of
 * the chosen names can become an alias of the chosen canonical one, and why the
 * rest cannot. It writes nothing: see `mergeGroups` in
 * `entity-typed-suggestions.svelte.ts`.
 */
import { getStore } from './db'
import { createExclusionLookup } from './entity-authorities'
import { keyOf, typedMergeGroups, type MergeGroup, type TypedKind } from './entity-typed-match'
import {
  loadCollisionCheck,
  loadTypedState,
  loadTypedValues,
  type CollisionCheck,
} from './entity-typed-store'
import { createAliasGuard, type AliasGuard } from './entity-typed-ui'
import { t } from './i18n'
import { foldText, matchesQuery } from './text-fold'

/** People have their own scored matches, and dates that differ are never one. */
export type MergeKind = Extract<TypedKind, 'organization' | 'place'>

export function isMergeKind(kind: TypedKind): kind is MergeKind {
  return kind === 'organization' || kind === 'place'
}

/** The archive as it was read for one preview, or for one write. */
export interface MergeSnapshot {
  groups: readonly MergeGroup[]
  guard: AliasGuard
  collides: CollisionCheck
  isExcluded: (a: string, b: string) => boolean
  /** The names already merged into this one. */
  aliasesOf: (canonical: string) => readonly string[]
}

export interface MergePlan {
  canonical: string
  /** Why nothing can be merged into the canonical name, or null. */
  canonicalProblem: string | null
  /** Exactly the names that become its aliases. */
  eligible: string[]
  /** The names that stay as they are, and why. */
  pending: { name: string; problem: string }[]
  /** Some eligible name comes from another group than the canonical one. */
  bridges: boolean
}

/** Reads all of it again. Any failed read rejects: what is unknown is never safe. */
export async function loadMergeSnapshot(kind: MergeKind): Promise<MergeSnapshot> {
  const [aliases, values, state, collides, geo] = await Promise.all([
    getStore().entityAliases.list(),
    loadTypedValues(kind),
    loadTypedState(kind),
    loadCollisionCheck(kind),
    kind === 'place' ? import('./entity-geo').then(({ geoEntries }) => geoEntries()) : undefined,
  ])
  // An organization may be known only through an alias. Never infer its type
  // from a shared source, or follow a chain through another inferred target.
  const observed = new Set(values.map(({ value }) => keyOf(value)))
  const targets = new Set<string>()
  const merged = new Map<string, string[]>()
  for (const { alias, canonical } of aliases) {
    const key = keyOf(canonical)
    merged.set(key, [...(merged.get(key) ?? []), alias])
    if (
      kind === 'organization' &&
      !observed.has(key) &&
      observed.has(keyOf(alias)) &&
      !collides(alias, 'variant')
    ) {
      targets.add(canonical)
    }
  }
  return {
    groups: typedMergeGroups({
      kind,
      values: [...values, ...Array.from(targets, (value) => ({ value, mentions: 0 }))],
      aliases,
      state,
      geo,
    }),
    guard: createAliasGuard(aliases),
    collides,
    isExcluded: createExclusionLookup(state),
    aliasesOf: (canonical) => merged.get(keyOf(canonical)) ?? [],
  }
}

/** Whether the group is chosen: `selected` has the {@link keyOf} of any of its names. */
export function isChosen({ names }: MergeGroup, selected: ReadonlySet<string>): boolean {
  return names.some((name) => selected.has(keyOf(name)))
}

/** What merging the chosen groups into `canonical` does, or null if none has it. */
export function planMerge(
  { groups, guard, collides, isExcluded, aliasesOf }: MergeSnapshot,
  selected: ReadonlySet<string>,
  canonical: string
): MergePlan | null {
  const chosen = groups.filter((group) => isChosen(group, selected))
  const home = chosen.find(({ names }) => names.includes(canonical))
  if (!home) return null
  const canonicalKey = keyOf(canonical)
  const together = [canonical, ...aliasesOf(canonical)]

  function canonicalProblem({ references, ambiguous }: MergeGroup): string | null {
    if (collides(canonical, 'canonical')) {
      return t('entityTyped.collisionCanonical', { name: canonical })
    }
    // Reference names that read the same are different entities.
    const own = references.filter((name) => keyOf(name) === canonicalKey).length
    const unsettled = own > 1 || (own === 0 && references.length > 1)
    if (unsettled) return t('entityGroupMerge.reference')
    return guard.canonicalProblem(canonical) ?? (ambiguous ? t('entityGroupMerge.conflict') : null)
  }

  const homePlaces = home.places
  function problemOf(name: string, { references, places, ambiguous }: MergeGroup): string | null {
    if (collides(name, 'variant')) return t('entityTyped.collision', { name })
    const refusal = guard.variantProblem(name, canonical)
    if (refusal) return refusal
    // Neither a reference name nor another spelling of it leads somewhere else.
    if (references.some((other) => keyOf(other) !== canonicalKey)) {
      return t('entityGroupMerge.reference')
    }
    const elsewhere = places.some((place) => homePlaces.some((other) => other !== place))
    if (ambiguous || elsewhere) return t('entityGroupMerge.conflict')
    return together.some((other) => isExcluded(name, other)) ? t('entityGroupMerge.excluded') : null
  }

  const members = chosen
    .flatMap((group) => group.names.map((name) => ({ name, group })))
    .filter(({ name }) => keyOf(name) !== canonicalKey)
    // An order of their own, so two plans of the same names are the same plan.
    .sort((a, b) => (keyOf(a.name) < keyOf(b.name) ? -1 : 1))
    .map(({ name, group }) => ({ name, group, problem: problemOf(name, group) }))

  // What cannot meet in the canonical name either: neither side is preferred.
  const open = members.filter(({ problem }) => !problem)
  const places = new Set(open.flatMap(({ group }) => group.places))
  for (const member of open) {
    if (open.some(({ name }) => isExcluded(name, member.name))) {
      member.problem = t('entityGroupMerge.excluded')
    } else if (places.size > 1 && member.group.places.length > 0) {
      member.problem = t('entityGroupMerge.conflict')
    }
  }

  const refusal = canonicalProblem(home)
  const eligible = refusal ? [] : members.filter(({ problem }) => !problem)
  return {
    canonical,
    canonicalProblem: refusal,
    eligible: eligible.map(({ name }) => name),
    pending: members.flatMap(({ name, problem }) => (problem ? [{ name, problem }] : [])),
    bridges: eligible.some(({ group }) => group !== home),
  }
}

export function samePlan(a: MergePlan, b: MergePlan): boolean {
  return JSON.stringify(a) === JSON.stringify(b)
}

/** Folded words, with the letters of an acronym together: «C. G. T.» reads «cgt». */
function compact(text: string): string {
  return foldText(text)
    .split(/[^\p{L}\p{N}]+/u)
    .filter(Boolean)
    .join(' ')
    .replace(/(?<![\p{L}\p{N}])\p{L}(?: \p{L}(?![\p{L}\p{N}]))+/gu, (run) => run.replace(/ /g, ''))
}

/** Whether any name of the group answers the search, however an acronym is written. */
export function matchesGroup({ names }: Pick<MergeGroup, 'names'>, query: string): boolean {
  const needle = compact(query)
  return names.some(
    (name) => matchesQuery(name, query, false) || (needle !== '' && compact(name).includes(needle))
  )
}
