/**
 * Suggestions of every kind that is not a person, and what can be done with
 * them (T7 of `odd/tasks/laboratory-navigation.md`, S5). One instance serves the
 * whole Alias tab: the list of suggestions, and the reference names and
 * discarded matches of the kind chosen above it. Unlike people there is no
 * score: a name fits a group or it does not. The aliases are the archive's only
 * list, so they stay with whoever creates this.
 */
import type { DistinctEntityValue, EntityAlias } from '@entropia/store'
import { SvelteMap, SvelteSet } from 'svelte/reactivity'
import { getStore } from './db'
import { describeEntityAliasError, refreshEntityAliases } from './entity-aliases'
import type { EntityAliasSuggestion } from './entity-alias-suggestions'
import { excludeGroup, excludePair, type AuthorityState } from './entity-authorities'
import type { DistinctReader } from './entity-distinct'
// Only the type: the reference data is loaded on demand.
import type { GeoEntry } from './entity-geo'
import {
  loadMergeSnapshot,
  planMerge,
  samePlan,
  type MergeKind,
  type MergePlan,
} from './entity-group-merge'
import { matchLabel } from './entity-match-labels'
import type { SuggestionRow } from './entity-suggestion-list'
import { typedSuggestions, type TypedKind } from './entity-typed-match'
import {
  checkTypedMerge,
  loadTypedState,
  loadTypedValues,
  updateTypedState,
} from './entity-typed-store'
import {
  createAliasGuard,
  ENTITY_VIEW_KINDS,
  isTemporalKind,
  messageOf,
  type AliasGuard,
} from './entity-typed-ui'
import { t } from './i18n'

export const TYPED_KINDS = ENTITY_VIEW_KINDS.filter((kind) => kind !== 'person')

export interface TypedSuggestionRow extends SuggestionRow {
  kind: TypedKind
  group: EntityAliasSuggestion
}

export interface TypedSuggestionsHost {
  /** The saved aliases, or null until read: nothing can be suggested without them. */
  aliases: () => readonly EntityAlias[] | null
  /** A change is being saved, by this or by anything else on the screen. */
  busy: () => boolean
  /** An edit can invalidate a group while its pre-write checks are pending. */
  revision?: () => number
  /** Reads the saved aliases again; a failure is the host's to show. */
  reloadAliases: () => Promise<void>
  /** Why the last change was refused, or null when another one starts. */
  report: (error: string | null) => void
}

export type TypedSuggestions = ReturnType<typeof createTypedSuggestions>

/** Kinds that share one read: years, months, days and hours are all stored as dates. */
function sourceOf(kind: TypedKind): TypedKind {
  return isTemporalKind(kind) ? 'date' : kind
}

export function describeInterruptedMerge(
  canonical: string,
  saved: readonly string[],
  problem = t('entityGroupMerge.changed')
): string {
  if (!saved.length) return problem
  const names = saved.map((name) => `${name} → ${canonical}`).join(' · ')
  return `${problem} ${t('entityGroupMerge.partial', { names })}`
}

export function createTypedSuggestions(host: TypedSuggestionsHost) {
  const values = new SvelteMap<TypedKind, readonly DistinctEntityValue[]>()
  const valueErrors = new SvelteMap<TypedKind, string>()
  const states = new SvelteMap<TypedKind, AuthorityState>()
  const stateErrors = new SvelteMap<TypedKind, string>()
  /** The array of the module itself: the matcher indexes it by identity. */
  let geo = $state.raw<readonly GeoEntry[] | null>(null)
  let geoError = $state<string | null>(null)
  /** Key of the group being merged, or of the merge of several. */
  let accepting = $state<string | null>(null)
  let discarding = $state(false)
  const open = new SvelteSet<string>()
  /** Last read of each source, so an older answer never replaces it. */
  const reads = new Map<TypedKind, number>()

  const guard = $derived(createAliasGuard(host.aliases() ?? []))

  /** One per kind, so a change in one of them leaves the groups of the rest alone. */
  const rowsByKind = new Map(TYPED_KINDS.map((kind) => [kind, rowsFor(kind)]))

  function rowsFor(kind: TypedKind): () => readonly TypedSuggestionRow[] {
    const rows = $derived.by(() => {
      const aliases = host.aliases()
      const names = values.get(sourceOf(kind))
      const state = states.get(kind)
      if (!aliases || !names || !state || (kind === 'place' && !geo && !geoError)) return []
      return typedSuggestions({ kind, values: names, aliases, state, geo: geo ?? undefined }).map(
        (group) => toRow(kind, group)
      )
    })
    return () => rows
  }

  function toRow(kind: TypedKind, group: EntityAliasSuggestion): TypedSuggestionRow {
    const { canonical, variants, totalMentions } = group
    // What the alias rows alone already rule out; other types are checked on opening.
    const refused = variants.filter((name) => guard.variantProblem(name, canonical)).length
    return {
      key: `${kind}\n${canonical}`,
      kind,
      canonical,
      names: [canonical, ...variants],
      preview: variants.join(' · '),
      variants: variants.length,
      mentions: totalMentions,
      toReview: refused + (guard.canonicalProblem(canonical) ? 1 : 0),
      weight: totalMentions,
      group,
    }
  }

  /**
   * Reads these kinds again, keeping what is on screen meanwhile. Never rejects.
   * `distinct` shares reads within one snapshot, never across revisions.
   */
  async function load(
    kinds: readonly TypedKind[] = TYPED_KINDS,
    distinct?: DistinctReader
  ): Promise<void> {
    await Promise.all([
      ...[...new Set(kinds.map(sourceOf))].map((source) => loadValues(source, distinct)),
      ...kinds.map(loadState),
      kinds.includes('place') ? loadGeo() : undefined,
    ])
  }

  async function loadValues(source: TypedKind, distinct?: DistinctReader): Promise<void> {
    const read = (reads.get(source) ?? 0) + 1
    reads.set(source, read)
    try {
      const next = await loadTypedValues(source, distinct)
      if (reads.get(source) !== read) return
      values.set(source, next)
      valueErrors.delete(source)
    } catch (failure) {
      if (reads.get(source) !== read) return
      values.delete(source)
      valueErrors.set(source, messageOf(failure))
    }
  }

  /** Read once: from then on this holds what was last saved. */
  async function loadState(kind: TypedKind): Promise<void> {
    if (states.has(kind)) return
    try {
      const stored = await loadTypedState(kind)
      if (!states.has(kind)) states.set(kind, stored)
      stateErrors.delete(kind)
    } catch (failure) {
      stateErrors.set(kind, matchLabel('stateError', { error: messageOf(failure) }))
    }
  }

  async function loadGeo(): Promise<void> {
    if (geo) return
    try {
      geo = (await import('./entity-geo')).geoEntries()
      geoError = null
    } catch (failure) {
      geoError = t('entityTyped.catalogue.unavailable', { error: messageOf(failure) })
    }
  }

  /** Saves a change to the reference names or discarded matches of one kind. */
  async function apply(
    kind: TypedKind,
    change: (state: AuthorityState) => AuthorityState
  ): Promise<void> {
    states.set(kind, await updateTypedState(kind, change))
  }

  /**
   * Merges the given variants, checked again over what the archive holds now:
   * a variant another type uses, a canonical name only another type has, or an
   * alias created meanwhile, stops all of it.
   */
  async function accept(
    { key, kind }: TypedSuggestionRow,
    canonical: string,
    variants: string[]
  ): Promise<void> {
    if (host.busy()) return
    const problem = await write(key, kind, canonical, variants, async () => {
      if (!(await checkTypedMerge(kind, canonical, variants))) return matchLabel('crossType')
      const fresh = createAliasGuard(await getStore().entityAliases.list())
      let refusal = fresh.canonicalProblem(canonical)
      for (const name of variants) refusal ??= fresh.variantProblem(name, canonical)
      return refusal ?? fresh
    })
    if (problem) host.report(problem)
  }

  /**
   * Merges several groups exactly as `plan` showed it. The archive is read and
   * the plan made again first: any difference, and nothing is written. Answers
   * why it was refused, or null once saved.
   */
  async function mergeGroups(
    kind: MergeKind,
    plan: MergePlan,
    selected: ReadonlySet<string>
  ): Promise<string | null> {
    if (host.busy()) return t('entityGroupMerge.changed')
    if (!plan.bridges) return t('entityGroupMerge.noBridge')
    return write(`merge\n${kind}`, kind, plan.canonical, plan.eligible, async () => {
      const snapshot = await loadMergeSnapshot(kind)
      const now = planMerge(snapshot, selected, plan.canonical)
      return now && samePlan(now, plan) ? snapshot.guard : t('entityGroupMerge.changed')
    })
  }

  /**
   * One alias per variant, once `check` allows them all over what it just read.
   * Answers why it stopped, or null.
   */
  async function write(
    key: string,
    kind: TypedKind,
    canonical: string,
    variants: readonly string[],
    check: () => Promise<AliasGuard | string>
  ): Promise<string | null> {
    const revision = host.revision?.()
    accepting = key
    host.report(null)
    const saved: string[] = []
    let current = variants[0] ?? canonical
    try {
      const fresh = await check()
      if (typeof fresh === 'string') return fresh
      for (const name of variants) {
        if (revision !== host.revision?.()) return describeInterruptedMerge(canonical, saved)
        current = name
        if (fresh.isMerged(name, canonical)) continue
        await getStore().entityAliases.upsert({ alias: name, canonical })
        saved.push(name)
      }
      return null
    } catch (failure) {
      const problem = describeEntityAliasError(failure, current, canonical, t)
      return describeInterruptedMerge(canonical, saved, problem)
    } finally {
      // Also after a failure: some variants may have been saved, or have changed.
      await refreshEntityAliases()
      await Promise.all([host.reloadAliases(), load([kind])])
      accepting = null
    }
  }

  async function discard(
    kind: TypedKind,
    change: (state: AuthorityState) => AuthorityState
  ): Promise<void> {
    if (host.busy()) return
    discarding = true
    host.report(null)
    try {
      await apply(kind, change)
    } catch (failure) {
      host.report(matchLabel('saveError', { error: messageOf(failure) }))
    } finally {
      discarding = false
    }
  }

  return {
    get busy() {
      return accepting !== null || discarding
    },
    get accepting() {
      return accepting
    },
    get guard() {
      return guard
    },
    get geo() {
      return geo
    },
    get geoError() {
      return geoError
    },
    rows: (kind: TypedKind) => rowsByKind.get(kind)!(),
    get organizations() {
      return values.get('organization')
    },
    /** The reference names and discarded matches, or null until read. */
    stateOf: (kind: TypedKind) => states.get(kind) ?? null,
    stateErrorOf: (kind: TypedKind) => stateErrors.get(kind) ?? null,
    /** It was neither read nor failed yet. */
    isPending(kind: TypedKind): boolean {
      const source = sourceOf(kind)
      return (
        (!values.has(source) && !valueErrors.has(source)) ||
        (!states.has(kind) && !stateErrors.has(kind)) ||
        (kind === 'place' && !geo && !geoError)
      )
    },
    failures: (kind: TypedKind): string[] =>
      [valueErrors.get(sourceOf(kind)), stateErrors.get(kind)].filter(
        (error) => error !== undefined
      ),
    isOpen: ({ key }: { key: string }) => open.has(key),
    setOpen({ key }: { key: string }, next: boolean): void {
      if (next) open.add(key)
      else open.delete(key)
    },
    load,
    apply,
    accept,
    mergeGroups,
    discard,
    discardGroup: ({ kind, names }: TypedSuggestionRow) =>
      discard(kind, (state) => excludeGroup(state, [...names]).state),
    /** Against each other name of the group, so it cannot come back under another. */
    discardName({ kind, names }: TypedSuggestionRow, name: string) {
      const others = names.filter((other) => other !== name)
      return discard(kind, (state) =>
        others.reduce((next, other) => excludePair(next, name, other), state)
      )
    },
  }
}
