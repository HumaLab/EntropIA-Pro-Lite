<script lang="ts">
  /**
   * Aliases tab of Laboratorio (entity aliases, T3, S8): every alias
   * (alias → canonical, sorted by canonical then alias), with edit (change
   * the canonical name) and delete behind a confirmation. Edits and deletes
   * refresh the shared resolver, like the dialog does, so the entity list
   * and Relaciones 3D show the change without restarting. Follows the
   * AgentParametersTab layout (Card, section copy, inline editing).
   *
   * Next to it, or below when there is no room, the suggestions of every type in
   * one list with a type filter of its own (T7 of
   * `odd/tasks/laboratory-navigation.md`, S5). Both lists are always there: the
   * type chosen at the top only decides which reference names, examples and
   * discarded matches are shown around them.
   *
   * The scored suggestions of people live here (T5 of
   * `odd/tasks/entity-disambiguation.md`): they follow from the archive, the
   * reference names, the discarded matches and the criteria, so any change to
   * one of those recomputes them. Those of the other types come from
   * `entity-typed-suggestions.svelte.ts`. The details of a group are rendered
   * only while it is open, because a real archive has thousands of names.
   *
   * The lists show ten entries at a time, but every check here runs over all of
   * them. They stay mounted while they reload, so no change sends the owner back
   * to the first page. Only one change is saved at a time, whatever its type.
   */
  import { listen } from '@tauri-apps/api/event'
  import { onMount } from 'svelte'
  import { SvelteSet } from 'svelte/reactivity'
  import type { EntityAlias } from '@entropia/store'
  import { normalizeEntityAliasKey } from '@entropia/store'
  import {
    ActionIcon,
    Button,
    Card,
    ConfirmDialog,
    Disclosure,
    IconButton,
    Input,
    SelectTrigger,
    ToolbarMenu,
    type ToolbarMenuItem,
  } from '@entropia/ui'
  import { loadAliasRevisions, type AliasRevisions } from '$lib/alias-revisions'
  import { getStore } from '$lib/db'
  import { describeEntityAliasError, refreshEntityAliases } from '$lib/entity-aliases'
  import type { AliasSuggestionValue, EntityAliasSuggestion } from '$lib/entity-alias-suggestions'
  import {
    excludeGroup,
    excludePair,
    loadAuthorityState,
    restorePair,
    updateAuthorityState,
    type AuthorityState,
  } from '$lib/entity-authorities'
  import {
    readDistinctValues,
    shareDistinctReads,
    shareRead,
    type DistinctReader,
  } from '$lib/entity-distinct'
  import { isMergeKind, type MergeKind } from '$lib/entity-group-merge'
  import { createEntityMatcher } from '$lib/entity-match-candidates'
  import {
    loadAliasMentions,
    loadDistinctTriples,
    loadMatchContext,
    type MatchContextProfile,
    type MatchContextReads,
  } from '$lib/entity-match-context'
  import { matchLabel } from '$lib/entity-match-labels'
  import {
    DEFAULT_MATCH_SETTINGS,
    type MatchScore,
    type MatchSettings,
  } from '$lib/entity-match-score'
  import { loadMatchSettings } from '$lib/entity-match-settings'
  import type { SuggestionRow, SuggestionSource } from '$lib/entity-suggestion-list'
  import type { TypedKind } from '$lib/entity-typed-match'
  import { checkTypedMerge } from '$lib/entity-typed-store'
  import {
    createTypedSuggestions,
    describeInterruptedMerge,
    TYPED_KINDS,
    type TypedSuggestionRow,
  } from '$lib/entity-typed-suggestions.svelte'
  import { ENTITY_VIEW_KINDS, messageOf, type EntityViewKind } from '$lib/entity-typed-ui'
  import { t } from '$lib/i18n'
  import EntityAliasKindFilter from './EntityAliasKindFilter.svelte'
  import EntityAliasRevisions from './EntityAliasRevisions.svelte'
  import EntityAuthorityExclusions from './EntityAuthorityExclusions.svelte'
  import EntityAuthorityPanel from './EntityAuthorityPanel.svelte'
  import type { AcronymRow } from '$lib/organization-acronym-rows'
  import { organizationSuggestions, rejectExpansion } from '$lib/organization-suggestions.svelte'
  import EntityAcronym from './EntityAcronym.svelte'
  import EntityGroupMerge from './EntityGroupMerge.svelte'
  import EntityMatchExplanation from './EntityMatchExplanation.svelte'
  import EntityPagedList from './EntityPagedList.svelte'
  import EntitySuggestions from './EntitySuggestions.svelte'
  import EntityTypedGroup from './EntityTypedGroup.svelte'
  import EntityGroupMembers, { actionScope } from './EntityGroupMembers.svelte'
  import EntityTypedSelector from './EntityTypedSelector.svelte'
  import EntityTypedTab from './EntityTypedTab.svelte'

  /** Whose reference names, examples and discarded matches are shown. */
  let kind = $state<EntityViewKind>('person')
  /** Which suggestions are shown, apart from the kind above. */
  let suggestionKind = $state<'all' | EntityViewKind>('all')

  let aliases = $state.raw<EntityAlias[]>([])
  /** False until the aliases are read, and again when that fails. */
  let aliasesRead = $state(false)
  let loadError = $state<string | null>(null)
  let editingId = $state<string | null>(null)
  let editingCanonical = $state('')
  let saving = $state(false)
  let error = $state<string | null>(null)
  let pendingDelete = $state<EntityAlias | null>(null)
  let deleting = $state(false)
  let values = $state.raw<AliasSuggestionValue[]>([])
  let context = $state.raw<ReadonlyMap<string, MatchContextProfile> | null>(null)
  let contextFailed = $state(false)
  /** Null until read: without the discarded matches nothing can be suggested. */
  let authorities = $state.raw<AuthorityState | null>(null)
  let authoritiesError = $state<string | null>(null)
  let settings = $state.raw<MatchSettings | null>(null)
  let settingsError = $state<string | null>(null)
  /** The archive's names were read: until then the groups are incomplete. */
  let valuesRead = $state(false)
  let valuesError = $state<string | null>(null)
  /** Reads of everything under way. */
  let loads = $state(0)
  let revision = 0
  let snapshot = $state.raw<AliasRevisions | 'loading' | 'failed'>('loading')
  let refreshing = $state(false)
  let disposed = false
  /** Last read of the aliases and of people, so an older answer never replaces it. */
  let lastRevisionRead = 0
  let pendingReads: Required<MatchContextReads> | undefined
  let lastAliasRead = 0
  let lastPeopleRead = 0
  /** The reads of the load that brought `aliases`, until their types are read. */
  let aliasReads: DistinctReader | undefined
  /** Why the last change to a suggestion was refused. */
  let suggestionsError = $state<string | null>(null)
  let acceptingKey = $state<string | null>(null)
  /** A discarded or restored match is being saved. */
  let savingMatch = $state(false)
  /** The group whose merge with others is being prepared. */
  let merging = $state.raw<{ kind: MergeKind; name: string; related?: readonly string[] } | null>(
    null
  )
  /** The last change was a merge of several groups. */
  let groupsMerged = $state(false)
  const typed = createTypedSuggestions({
    aliases: () => (aliasesRead ? aliases : null),
    busy: () => busy,
    revision: () => revision,
    reloadAliases: () => loadAliases(),
    report: (problem) => {
      suggestionsError = problem
      groupsMerged = false
    },
  })
  const busy = $derived(
    refreshing || acceptingKey !== null || savingMatch || saving || deleting || typed.busy
  )
  /** The canonical the owner picked per suggestion, keyed by the suggested one. */
  const typedChoices = $state<Record<string, string>>({})
  let chosenCanonical = $state<Record<string, string>>({})
  /** Ambiguous associations the owner confirmed one by one, for this session. */
  const confirmedPairs = new SvelteSet<string>()

  const uid = $props.id()
  /** How many variants a closed group shows by name; its count says the rest. */
  const PREVIEW_NAMES = 3
  /**
   * Open groups, by the normalized name each was known by when opened. A group
   * can be suggested later under another of its names, so any of them counts.
   */
  const openGroups = new SvelteSet<string>()
  /** Scores whose explanation is open, by pair. */
  const openScores = new SvelteSet<string>()

  const matcher = $derived(
    authorities && settings
      ? createEntityMatcher({ values, aliases, context, authorities, settings })
      : null
  )
  const suggestions = $derived(matcher?.groups ?? [])

  /** What the owner typed into one suggestion; nothing here is saved yet. */
  interface ManualVariants {
    /** The group's suggested canonical, to show it if it is no longer detected. */
    canonical: string
    /** Names added by hand, waiting for the group to be accepted. */
    names: string[]
    /** Text still in the field, and why it was refused. */
    text: string
    error: string | null
  }

  /**
   * Manual variants per suggestion key. They live outside `suggestions`, so
   * recomputing those never loses them.
   */
  let manualVariants = $state<Record<string, ManualVariants>>({})

  /** One name next to the canonical, with its score against it. */
  interface Member {
    name: string
    pair: string
    result: MatchScore
    /** Why it is left out of the merge, or null when accepting includes it. */
    leftOut: string | null
    /** The owner can settle it here: nothing proves they are different. */
    confirmable: boolean
  }

  interface VisibleSuggestion {
    /** Identity of the group: its suggested canonical, even once switched. */
    key: string
    /** Names the archive or the catalogue brought, not typed by hand. */
    detected: string[]
    detectedKeys: string[]
    manual: ManualVariants | null
    /** Every name that can be chosen as canonical. */
    names: string[]
    canonical: string
    /** Different catalogued people called like the canonical, if several. */
    homonyms: number
    members: Member[]
    /** The names accepting turns into aliases. */
    aliases: string[]
    /** Matters to settle: names left out, and a canonical several people share. */
    toReview: number
    mentions: number
    /** Mentions of the group as detected: what the owner settles never moves it. */
    detectedMentions: number
  }

  const visibleSuggestions = $derived(
    [...suggestions, ...undetectedGroups()]
      .map(toVisible)
      .filter((suggestion) => suggestion.names.length > 1)
  )

  /** Groups no longer detected but that still hold manual variants. */
  function undetectedGroups(): EntityAliasSuggestion[] {
    const drafts = Object.entries(manualVariants).filter(([, manual]) => manual.names.length > 0)
    if (!matcher || drafts.length === 0) return []
    const detected = new Set(
      suggestions.flatMap((item) => namesOf(item).map(normalizeEntityAliasKey))
    )
    return drafts
      .filter(([key]) => !detected.has(key))
      .map(([, { canonical }]) => {
        const mentions = matcher.mentionsOf(canonical)
        return { canonical, mentions, variants: [], totalMentions: mentions }
      })
  }

  function namesOf({ canonical, variants }: EntityAliasSuggestion): string[] {
    return [canonical, ...variants]
  }

  /**
   * What was typed for a group. A change in the catalogue or the criteria can
   * suggest it under another of its names, so drafts are found by any of them.
   */
  function manualOf(detectedKeys: string[]): ManualVariants | null {
    const found = detectedKeys.flatMap((key) => manualVariants[key] ?? [])
    if (found.length < 2) return found[0] ?? null
    return {
      canonical: found[0]!.canonical,
      names: found.flatMap((manual) => manual.names),
      text: found.find((manual) => manual.text)?.text ?? '',
      error: found.find((manual) => manual.error)?.error ?? null,
    }
  }

  function toVisible(source: EntityAliasSuggestion): VisibleSuggestion {
    const detected = namesOf(source)
    const detectedKeys = detected.map(normalizeEntityAliasKey)
    const names = [...detected]
    const manual = manualOf(detectedKeys)
    for (const name of manual?.names ?? []) {
      // It may be detected by itself now: show it once.
      if (!hasName(names, name)) names.push(name)
    }
    const chosen = detectedKeys.flatMap((key) => chosenCanonical[key] ?? [])
    const canonical = names.find((name) => chosen.includes(name)) ?? source.canonical
    const members = names
      .filter((name) => name !== canonical && !matcher!.isExcluded(name, canonical))
      .map((name) => toMember(name, canonical))
    settleMembers(members, canonical, new Set(detectedKeys))
    const aliases = members.filter((member) => !member.leftOut).map((member) => member.name)
    const homonyms = matcher!.homonyms(canonical).length
    return {
      key: detectedKeys[0]!,
      detected,
      detectedKeys,
      manual,
      names,
      canonical,
      homonyms,
      members,
      aliases,
      toReview: members.length - aliases.length + (homonyms > 0 ? 1 : 0),
      mentions: [canonical, ...aliases].reduce((sum, name) => sum + matcher!.mentionsOf(name), 0),
      detectedMentions: source.totalMentions,
    }
  }

  function toMember(name: string, canonical: string): Member {
    const result = matcher!.rate(name, canonical)
    const homonyms = matcher!.homonyms(name).length
    let leftOut: string | null = null
    if (result.veto) leftOut = matchLabel('veto')
    else if (homonyms > 0) leftOut = matchLabel('homonymVariant', { count: homonyms })
    return { name, pair: pairKey(name, canonical), result, leftOut, confirmable: false }
  }

  // One lookup per group, preserving the order of all previously accepted variants.
  const aliasesByCanonical = $derived.by(() => {
    const index = new Map<string, string[]>()
    for (const { alias, canonical } of aliases) {
      const key = normalizeEntityAliasKey(canonical)
      const known = index.get(key)
      if (known) known.push(alias)
      else index.set(key, [alias])
    }
    return index
  })

  /**
   * Leaves out the names that fit somebody else as well, and those that cannot
   * be the same person as another name merged into the same canonical, now or
   * before. The owner's own choices settle what is only doubtful.
   */
  function settleMembers(members: Member[], canonical: string, detected: Set<string>): void {
    const open = members.filter((member) => !member.leftOut)
    const chosen = new Set(
      open
        .filter(
          ({ name, pair }) =>
            !detected.has(normalizeEntityAliasKey(name)) || confirmedPairs.has(pair)
        )
        .map(({ name }) => name)
    )
    const accepted = aliasesByCanonical.get(normalizeEntityAliasKey(canonical)) ?? []
    const settled = new Set([...chosen, ...accepted])
    const all = [...open.map((member) => member.name), ...accepted]
    const keys = new Map(all.map((name) => [name, normalizeEntityAliasKey(name)]))

    for (const member of open) {
      const { name } = member
      const key = keys.get(name)
      const others = all.filter((other) => keys.get(other) !== key)
      const blockers = others.filter(
        (other) => settled.has(other) && matcher!.conflict(name, other) === 'blocked'
      )
      if (blockers.length > 0) {
        member.leftOut = matchLabel('conflict', { names: blockers.join(', ') })
        continue
      }
      if (chosen.has(name)) continue
      const rivals = matcher!.rivals(name, canonical)
      // A typed name can disagree on purpose: it does not question the others.
      const conflicts = others.filter(
        (other) =>
          matcher!.conflict(name, other) && (!chosen.has(other) || detected.has(keys.get(other)!))
      )
      member.confirmable = rivals.length > 0 || conflicts.length > 0
      if (conflicts.length > 0) {
        member.leftOut = matchLabel('conflict', { names: conflicts.join(', ') })
      } else if (rivals.length > 0) {
        member.leftOut = matchLabel('rivals', { names: rivals.join(', ') })
      }
    }
  }

  function pairKey(name: string, canonical: string): string {
    return `${normalizeEntityAliasKey(name)}\n${normalizeEntityAliasKey(canonical)}`
  }

  function hasName(names: string[], name: string): boolean {
    const nameKey = normalizeEntityAliasKey(name)
    return names.some((other) => normalizeEntityAliasKey(other) === nameKey)
  }

  /** The saved list has its own type filter, independent of the reference editor. */
  const referenceKeys = $derived(
    ENTITY_VIEW_KINDS.map((type) => {
      const state = type === 'person' ? authorities : typed.stateOf(type)
      const geo = type === 'place' ? typed.geo : null
      const keys = new Set(
        [...(state?.authorities ?? []), ...(geo ?? [])].map(({ name }) =>
          normalizeEntityAliasKey(name)
        )
      )
      return { type, keys }
    })
  )

  function hasReference({ canonical }: EntityAlias, type: string): boolean {
    const key = normalizeEntityAliasKey(canonical)
    return referenceKeys.some(
      (entry) => (type === 'all' || entry.type === type) && entry.keys.has(key)
    )
  }

  interface PersonRow extends SuggestionRow {
    kind: 'person'
    suggestion: VisibleSuggestion
  }

  const personRows = $derived(
    visibleSuggestions.map((suggestion): PersonRow => ({
      key: `person\n${suggestion.key}`,
      kind: 'person',
      canonical: suggestion.canonical,
      names: suggestion.names,
      preview: previewOf(suggestion),
      variants: suggestion.members.length,
      mentions: suggestion.mentions,
      toReview: suggestion.toReview,
      weight: suggestion.detectedMentions,
      suggestion,
    }))
  )

  const personSource = $derived<SuggestionSource<PersonRow>>({
    kind: 'person',
    rows: personRows,
    pending: (!valuesRead && !valuesError) || (!aliasesRead && !loadError),
    failures: [valuesError, authoritiesError].filter((failure) => failure !== null),
    notices: [
      ...(settingsError ? [{ message: settingsError, alert: true }] : []),
      ...(contextFailed ? [{ message: matchLabel('contextError'), alert: false }] : []),
    ],
  })

  const initials = organizationSuggestions(
    () => (aliasesRead ? aliases : null),
    () => typed.stateOf('organization'),
    () => (refreshing ? undefined : typed.organizations)
  )
  const sources = $derived<SuggestionSource<PersonRow | TypedSuggestionRow | AcronymRow>[]>([
    personSource,
    initials.source,
    ...TYPED_KINDS.map((typedKind) => ({
      kind: typedKind,
      rows: typed.rows(typedKind),
      pending: typed.isPending(typedKind) || (!aliasesRead && !loadError),
      // Without the aliases there is no telling what is already merged.
      failures: [...(loadError ? [loadError] : []), ...typed.failures(typedKind)],
      notices:
        typedKind === 'place' && typed.geoError ? [{ message: typed.geoError, alert: false }] : [],
    })),
  ])

  /** Why the blocks above are incomplete, unless the suggestions already say so. */
  const referenceErrors = $derived.by(() => {
    if (suggestionKind === 'all' || suggestionKind === kind) return []
    const errors =
      kind === 'person' ? [authoritiesError, settingsError] : [typed.stateErrorOf(kind)]
    return errors.filter((failure) => failure !== null)
  })

  function isOpen({ detectedKeys }: VisibleSuggestion): boolean {
    return detectedKeys.some((key) => openGroups.has(key))
  }

  function setOpen({ key, detectedKeys }: VisibleSuggestion, open: boolean): void {
    for (const old of detectedKeys) openGroups.delete(old)
    if (open) openGroups.add(key)
  }

  /** The names a closed group shows, those that would be merged first. */
  function previewOf({ members, aliases: merged }: VisibleSuggestion): string {
    const doubts = members.filter((member) => member.leftOut).map((member) => member.name)
    return [...merged, ...doubts].slice(0, PREVIEW_NAMES).join(' · ')
  }

  function updateManual(suggestion: VisibleSuggestion, change: Partial<ManualVariants>): void {
    const { key, detected } = suggestion
    const current = manualOf(suggestion.detectedKeys) ?? {
      canonical: detected[0]!,
      names: [],
      text: '',
      error: null,
    }
    forgetDrafts(suggestion)
    manualVariants[key] = { ...current, canonical: detected[0]!, ...change }
  }

  function forgetDrafts({ detectedKeys }: VisibleSuggestion): void {
    for (const key of detectedKeys) delete manualVariants[key]
  }

  /**
   * Why a manual name cannot become an alias of `canonical`, or null. The
   * store would silently point an existing alias at the new canonical, so
   * that case is refused here; a row that already says the same is fine.
   */
  function manualConflict(name: string, canonical: string, rows: EntityAlias[]): string | null {
    const nameKey = normalizeEntityAliasKey(name)
    const existing = rows.find((item) => item.aliasKey === nameKey)
    if (existing && existing.canonical !== canonical) {
      return t('entityAliases.suggestions.manualExists', { name, canonical: existing.canonical })
    }
    if (rows.some((item) => normalizeEntityAliasKey(item.canonical) === nameKey)) {
      return t('entityAliases.error.chainAlias', { alias: name })
    }
    return null
  }

  /**
   * Adds the typed name to the suggestion as a draft, which is not saved. Typing
   * a name discarded from this suggestion lifts that discard.
   */
  async function addManualVariant(suggestion: VisibleSuggestion): Promise<void> {
    if (busy || !matcher) return
    const { canonical, detected } = suggestion
    const name = (manualOf(suggestion.detectedKeys)?.text ?? '').trim().replace(/\s+/g, ' ')
    const holder = visibleSuggestions.find((item) =>
      hasName([item.canonical, ...item.members.map((member) => member.name)], name)
    )
    const veto = name ? matcher.rate(name, canonical).veto : null
    const refusal = !name
      ? t('entityAliases.error.emptyAlias')
      : holder
        ? t('entityAliases.suggestions.manualDuplicate', { name, canonical: holder.canonical })
        : veto
          ? matchLabel('manualVeto', { name, canonical, years: veto.gapYears })
          : manualConflict(name, canonical, aliases)
    if (refusal) {
      updateManual(suggestion, { error: refusal })
      return
    }
    if (matcher.isExcluded(name, canonical)) {
      const others = [canonical, ...detected].filter((other) => !hasName([other], name))
      const restore = (state: AuthorityState) =>
        others.reduce((next, other) => restorePair(next, name, other), state)
      if (!(await saveMatches(restore))) return
    }
    const isDetected = suggestions.some((item) => hasName(namesOf(item), name))
    const names = manualOf(suggestion.detectedKeys)?.names ?? []
    updateManual(suggestion, {
      names: isDetected ? names : [...names, name],
      text: '',
      error: null,
    })
  }

  /** Saves a change over the stored state and adopts it; a failure reaches the caller. */
  async function applyAuthorities(
    change: (state: AuthorityState) => AuthorityState
  ): Promise<void> {
    authorities = await updateAuthorityState(change)
  }

  /** Saves a change to the discarded matches; on failure nothing changes. */
  async function saveMatches(change: (state: AuthorityState) => AuthorityState): Promise<boolean> {
    savingMatch = true
    suggestionsError = null
    try {
      await applyAuthorities(change)
      return true
    } catch (saveFailure) {
      suggestionsError = matchLabel('saveError', { error: messageOf(saveFailure) })
      return false
    } finally {
      savingMatch = false
    }
  }

  function canonicalItems(suggestion: VisibleSuggestion): ToolbarMenuItem[] {
    return suggestion.names.map((name) => ({
      kind: 'radio' as const,
      id: name,
      label: name,
      checked: name === suggestion.canonical,
      onselect: () => {
        // Older choices, made when the group had another key, no longer count.
        for (const old of suggestion.detectedKeys) delete chosenCanonical[old]
        chosenCanonical[suggestion.key] = name
      },
    }))
  }

  const sorted = $derived(
    aliases
      .slice()
      .sort((a, b) => a.canonical.localeCompare(b.canonical) || a.alias.localeCompare(b.alias))
  )

  /**
   * What one snapshot reads once for everyone who needs it. It is handed from
   * one function to the next and never kept for a later load, a retry or a check
   * before a write: those read the archive as it is then.
   */
  function shareEvidenceReads(): Required<MatchContextReads> {
    return {
      distinct: shareDistinctReads(),
      mentions: shareRead(() => loadAliasMentions()),
      triples: shareRead(() => loadDistinctTriples()),
    }
  }

  /** The types of the aliases take the shared reads once; a retry gets none. */
  function takeAliasReads(): DistinctReader | undefined {
    const reads = aliasReads
    aliasReads = undefined
    return reads
  }

  /** Reads everything again, keeping what is on screen meanwhile. */
  async function load(
    reads: MatchContextReads = { mentions: shareRead(() => loadAliasMentions()) }
  ): Promise<void> {
    void reloadRevisions(reads.mentions)
    initials.start(reads.triples)
    loads += 1
    suggestionsError = null
    await Promise.all([
      loadAliases(reads),
      loadPeople(reads),
      typed.load(undefined, reads.distinct),
    ])
    loads -= 1
    if (refreshing && !loads && !disposed) await refreshEvidence()
  }

  // A burst during a read needs just one trailing snapshot. Never expose groups
  // or let the type filter consume shared reads from an intermediate snapshot.
  async function refreshEvidence(): Promise<void> {
    loads += 1
    while (!disposed && pendingReads) {
      const current = revision
      const reads = pendingReads
      pendingReads = undefined
      initials.start(reads.triples)
      await Promise.all([loadPeople(reads), typed.load(undefined, reads.distinct)])
      if (current !== revision) continue
      aliasReads = reads.distinct
      refreshing = false
      break
    }
    loads -= 1
  }

  async function reloadRevisions(mentions?: MatchContextReads['mentions']): Promise<void> {
    const current = revision
    const read = ++lastRevisionRead
    // Unmount the history and revoke any open preview before reading again.
    snapshot = 'loading'
    try {
      const next = await loadAliasRevisions(mentions)
      if (current === revision && read === lastRevisionRead) snapshot = next
    } catch {
      if (current === revision && read === lastRevisionRead) snapshot = 'failed'
    }
  }

  function evidenceChanged(): void {
    if (disposed) return
    revision += 1
    pendingReads = shareEvidenceReads()
    void reloadRevisions(pendingReads.mentions)
    refreshing = true
    merging = null
    if (!loads) void refreshEvidence()
  }

  async function loadAliases(reads?: MatchContextReads): Promise<void> {
    const read = ++lastAliasRead
    try {
      const next = await getStore().entityAliases.list()
      if (read !== lastAliasRead) return
      adoptAliases(next, reads)
    } catch (failure) {
      if (read !== lastAliasRead) return
      aliasesRead = false
      loadError = t('entityAliases.loadError', { error: messageOf(failure) })
    }
  }

  /** Takes the list just read; any read still under way is older. */
  function adoptAliases(next: EntityAlias[], reads?: MatchContextReads): void {
    lastAliasRead += 1
    // An alias-only reload after the first save needs more than match evidence.
    if (!reads && !aliases.length && next.length) void reloadRevisions()
    aliasReads = reads?.distinct
    aliases = next
    aliasesRead = true
    loadError = null
  }

  /**
   * Reads what the suggestions of people follow from. A failure never touches
   * the alias list or the other types. The reference names and criteria are read
   * once: from then on this tab holds what was last saved, which a late read must
   * not replace.
   */
  async function loadPeople(reads: MatchContextReads = {}): Promise<void> {
    const { distinct = readDistinctValues } = reads
    const read = ++lastPeopleRead
    try {
      const [nextValues, nextContext] = await Promise.all([
        distinct(['person']),
        loadMatchContext(reads).catch(() => null),
        authorities ? undefined : loadAuthorities(),
        settings && !settingsError ? undefined : loadSettings(),
      ])
      if (read !== lastPeopleRead) return
      values = nextValues
      context = nextContext
      contextFailed = nextContext === null
      valuesRead = true
      valuesError = null
    } catch (failure) {
      if (read !== lastPeopleRead) return
      valuesError = messageOf(failure)
      values = []
      valuesRead = false
    }
  }

  async function loadAuthorities(): Promise<void> {
    try {
      const stored = await loadAuthorityState()
      authorities ??= stored
      authoritiesError = null
    } catch (failure) {
      authoritiesError = matchLabel('stateError', { error: messageOf(failure) })
    }
  }

  async function loadSettings(): Promise<void> {
    try {
      const stored = await loadMatchSettings()
      if (!settings || settingsError) adoptSettings(stored)
    } catch (failure) {
      // The panel shows the initial criteria, and saving them repairs the data.
      settings ??= DEFAULT_MATCH_SETTINGS
      settingsError = matchLabel('settingsError', { error: messageOf(failure) })
    }
  }

  function adoptSettings(next: MatchSettings): void {
    settings = next
    settingsError = null
  }

  /**
   * Accepts one suggestion (S5): one alias row per included name, all pointing
   * at the canonical the owner left chosen. Every name is checked against the
   * stored list first, before any write, so an alias created meanwhile is never
   * pointed elsewhere. On any refusal the readable message is shown and the
   * suggestion stays, so the owner can fix the canonical and retry. A variant
   * that is also an entity of another type is refused, because aliases are
   * global, and so is a canonical that is only an entity of another type.
   */
  async function acceptSuggestion(suggestion: VisibleSuggestion): Promise<void> {
    const { canonical, aliases: variants, homonyms } = suggestion
    if (busy || homonyms > 0 || variants.length === 0) return
    if (manualOf(suggestion.detectedKeys)?.text.trim()) {
      updateManual(suggestion, { error: t('entityAliases.suggestions.manualPending') })
      return
    }
    acceptingKey = suggestion.key
    suggestionsError = null
    let failedVariant = variants[0]!
    try {
      const current = revision
      const next = await getStore().entityAliases.list()
      if (current !== revision) return
      adoptAliases(next)
      for (const name of variants) suggestionsError ??= manualConflict(name, canonical, aliases)
      if (suggestionsError) return
      if (!(await checkTypedMerge('person', canonical, variants))) {
        suggestionsError = matchLabel('crossType')
        return
      }
      for (const [index, variant] of variants.entries()) {
        if (current !== revision) {
          if (index > 0) {
            suggestionsError = describeInterruptedMerge(canonical, variants.slice(0, index))
          }
          await refreshEntityAliases()
          await loadAliases()
          return
        }
        failedVariant = variant
        await getStore().entityAliases.upsert({ alias: variant, canonical })
      }
      await refreshEntityAliases()
      forgetDrafts(suggestion)
      setOpen(suggestion, false)
      const reads = { mentions: shareRead(() => loadAliasMentions()) }
      void reloadRevisions(reads.mentions)
      await Promise.all([loadAliases(reads), loadPeople(reads)])
    } catch (acceptFailure) {
      suggestionsError = describeEntityAliasError(acceptFailure, failedVariant, canonical, t)
    } finally {
      acceptingKey = null
    }
  }

  /**
   * Discards the whole group for good (S1), until the owner restores it. Names
   * typed by hand are dropped with it and leave no trace.
   */
  async function dismissSuggestion(suggestion: VisibleSuggestion): Promise<void> {
    const { detected } = suggestion
    if (busy) return
    if (detected.length > 1) {
      if (!(await saveMatches((state) => excludeGroup(state, detected).state))) return
    }
    forgetDrafts(suggestion)
    setOpen(suggestion, false)
  }

  /**
   * Takes one name out of its suggestion. A name typed by hand is just dropped.
   * A detected one is discarded for good against each other name of the group,
   * so it cannot come back under another canonical; the name itself stays free
   * to match anybody else.
   */
  async function removeName(suggestion: VisibleSuggestion, name: string): Promise<void> {
    const { key, detected, canonical } = suggestion
    if (busy) return
    const others = detected.filter((other) => !hasName([other], name))
    // The group may lose the name it was opened by: it stays open by another.
    if (others[0]) openGroups.add(normalizeEntityAliasKey(others[0]))
    if (others.length < detected.length && others.length > 0) {
      const exclude = (state: AuthorityState) =>
        others.reduce((next, other) => excludePair(next, name, other), state)
      if (!(await saveMatches(exclude))) return
      openGroups.delete(normalizeEntityAliasKey(name))
    }
    const manual = manualOf(suggestion.detectedKeys)
    if (manual) {
      updateManual(suggestion, { names: manual.names.filter((other) => !hasName([other], name)) })
    }
    if (normalizeEntityAliasKey(name) !== key) return
    // The group was known by this name: what the owner chose and typed stays.
    const nextName = others[0] ?? canonical
    const nextKey = normalizeEntityAliasKey(nextName)
    chosenCanonical[nextKey] = canonical
    const drafts = manualVariants[key]
    if (drafts) {
      delete manualVariants[key]
      manualVariants[nextKey] = { ...drafts, canonical: nextName }
    }
  }

  function startEditing(row: EntityAlias): void {
    error = null
    editingId = row.id
    editingCanonical = row.canonical
  }

  function cancelEditing(): void {
    editingId = null
    editingCanonical = ''
    if (!pendingDelete) error = null
  }

  async function saveEditing(row: EntityAlias): Promise<void> {
    if (busy) return
    saving = true
    error = null
    try {
      await getStore().entityAliases.upsert({
        alias: row.alias,
        canonical: editingCanonical.trim(),
      })
      await refreshEntityAliases()
      editingId = null
      editingCanonical = ''
      await load()
    } catch (saveFailure) {
      error = describeEntityAliasError(saveFailure, row.alias, editingCanonical.trim(), t)
    } finally {
      saving = false
    }
  }

  function requestDelete(row: EntityAlias): void {
    error = null
    pendingDelete = row
  }

  async function confirmDelete(): Promise<void> {
    const row = pendingDelete
    if (!row || busy) return
    deleting = true
    try {
      await getStore().entityAliases.delete(row.id)
      await refreshEntityAliases()
      pendingDelete = null
      await load()
    } catch (deleteFailure) {
      pendingDelete = null
      error = describeEntityAliasError(deleteFailure, row.alias, row.canonical, t)
    } finally {
      deleting = false
    }
  }

  onMount(() => {
    // Subscribe before the initial snapshot so a commit during setup cannot be lost.
    let started = false
    const registration = listen<null>('alias-revisions-changed', () => {
      if (started) evidenceChanged()
    }).catch(() => null)
    void registration.then(() => {
      if (disposed) return
      started = true
      void load(shareEvidenceReads())
    })
    return () => {
      disposed = true
      revision += 1
      void registration.then((unlisten) => unlisten?.())
    }
  })
</script>

{#snippet memberList(suggestion: VisibleSuggestion, members: Member[], title: string, id: string)}
  <div class="suggestion__group">
    <h3 {id}>{title}</h3>
    <EntityGroupMembers {members} labelledBy={id} label={title}>
      {#snippet children(member)}
        {@render memberRow(suggestion, member)}
      {/snippet}
    </EntityGroupMembers>
  </div>
{/snippet}

{#snippet memberRow(
  suggestion: VisibleSuggestion,
  { name, pair, result, leftOut, confirmable }: Member
)}
  {const canonical = $derived(suggestion.canonical)}
  {const score = $derived(Math.round(result.score))}
  <li class="suggestion__member">
    <div class="suggestion__member-main">
      <Disclosure
        size="sm"
        bind:open={
          () => openScores.has(pair),
          (open) => (open ? openScores.add(pair) : openScores.delete(pair))
        }
      >
        {#snippet summary()}
          <span
            class="suggestion__member-name"
            aria-hidden="true"
            data-testid={leftOut
              ? 'entity-alias-suggestion-left-out'
              : 'entity-alias-suggestion-variant'}
          >
            {name}
          </span>
          <!-- The whole sentence is the name of the button, not its pieces. -->
          <span class="sr-only">{matchLabel('scoreAria', { score, name, canonical })}</span>
        {/snippet}
        {#snippet meta()}
          <span class="suggestion__score" aria-hidden="true">{matchLabel('score', { score })}</span>
        {/snippet}
        {#if openScores.has(pair)}
          <div class="suggestion__explanation"><EntityMatchExplanation {result} /></div>
        {/if}
      </Disclosure>
      <Button
        variant="ghost"
        size="sm"
        aria-label={t('entityAliases.suggestions.removeNameAria', { name, canonical })}
        disabled={busy}
        onclick={() => void removeName(suggestion, name)}
      >
        {t('entityAliases.suggestions.removeName')}
      </Button>
    </div>
    {#if leftOut}
      <div class="suggestion__reason">
        <p>{leftOut}</p>
        {#if confirmable}
          <Button
            variant="secondary"
            size="sm"
            wrap
            aria-label={matchLabel('confirmAria', { name, canonical })}
            disabled={busy}
            onclick={() => confirmedPairs.add(pair)}
          >
            {matchLabel('confirm', { canonical })}
          </Button>
        {/if}
      </div>
    {/if}
  </li>
{/snippet}

{#snippet retry()}
  <div>
    <Button variant="secondary" size="sm" disabled={busy || loads > 0} onclick={() => void load()}>
      {matchLabel('retry')}
    </Button>
  </div>
{/snippet}

{#snippet typedExclusions(typedKind: TypedKind)}
  {const references = $derived(typed.stateOf(typedKind))}
  {#if references}
    <EntityAuthorityExclusions
      exclusions={references.exclusions}
      apply={(change) => typed.apply(typedKind, change)}
    />
  {/if}
{/snippet}

{#snippet personDetails(suggestion: VisibleSuggestion, index: number)}
  {const id = $derived(`${uid}-suggestion-${index}`)}
  {const merged = $derived(suggestion.members.filter((member) => !member.leftOut))}
  {const doubts = $derived(suggestion.members.filter((member) => member.leftOut))}
  {const blocked = $derived(suggestion.homonyms > 0 || merged.length === 0)}
  {const acceptScope = $derived(actionScope(suggestion.members.length, merged.length))}
  {const discardScope = $derived(actionScope(suggestion.members.length))}
  <div class="suggestion__details">
    <div class="suggestion__canonical">
      <span class="suggestion__label">{t('entityAliases.suggestions.canonicalLabel')}</span>
      <ToolbarMenu
        label={t('entityAliases.suggestions.canonicalLabel')}
        items={canonicalItems(suggestion)}
      >
        {#snippet trigger(props, { open })}
          <SelectTrigger
            {...props}
            {open}
            label={suggestion.canonical}
            aria-label={t('entityAliases.suggestions.canonicalAria', {
              canonical: suggestion.canonical,
            })}
            disabled={busy}
          />
        {/snippet}
      </ToolbarMenu>
    </div>

    {#if merged.length > 0}
      {@render memberList(
        suggestion,
        merged,
        t('entityAliases.suggestions.included'),
        `${id}-merged`
      )}
    {/if}
    {#if doubts.length > 0}
      {@render memberList(
        suggestion,
        doubts,
        t('entityAliases.suggestions.doubts'),
        `${id}-doubts`
      )}
    {/if}

    <form
      class="suggestion__manual"
      onsubmit={(event) => {
        event.preventDefault()
        void addManualVariant(suggestion)
      }}
    >
      <div class="suggestion__manual-field">
        <Input
          size="sm"
          autocomplete="off"
          placeholder={t('entityAliases.suggestions.manualPlaceholder')}
          aria-label={t('entityAliases.suggestions.manualAria', {
            canonical: suggestion.canonical,
          })}
          error={suggestion.manual?.error ?? undefined}
          disabled={busy}
          bind:value={
            () => suggestion.manual?.text ?? '',
            (text) => updateManual(suggestion, { text, error: null })
          }
        />
      </div>
      <Button
        type="submit"
        variant="secondary"
        size="sm"
        aria-label={t('entityAliases.suggestions.manualAddAria', {
          canonical: suggestion.canonical,
        })}
        disabled={busy}
      >
        {t('entityAliases.suggestions.manualAdd')}
      </Button>
    </form>

    <div class="suggestion__footer">
      {#if suggestion.homonyms > 0}
        <p
          id={`${id}-blocked`}
          class="entity-aliases__note"
          data-testid="entity-alias-suggestion-homonyms"
        >
          {matchLabel('homonymCanonical', {
            count: suggestion.homonyms,
            name: suggestion.canonical,
          })}
        </p>
      {:else if blocked}
        <p id={`${id}-blocked`} class="entity-aliases__note">
          {t('entityAliases.suggestions.nothingToAccept')}
        </p>
      {/if}
      <div class="suggestion__actions">
        <Button
          variant="primary"
          size="sm"
          aria-label={t('entityAliases.suggestions.acceptAria', {
            canonical: suggestion.canonical,
          }) + acceptScope}
          aria-describedby={blocked ? `${id}-blocked` : undefined}
          data-testid={`entity-alias-suggestion-accept-${index}`}
          disabled={busy || blocked}
          onclick={() => void acceptSuggestion(suggestion)}
        >
          {t('entityAliases.suggestions.accept')}{acceptScope}
        </Button>
        <Button
          variant="secondary"
          size="sm"
          aria-label={t('entityAliases.suggestions.discardAria', {
            canonical: suggestion.canonical,
          }) + discardScope}
          data-testid={`entity-alias-suggestion-discard-${index}`}
          disabled={busy}
          onclick={() => void dismissSuggestion(suggestion)}
        >
          {t('entityAliases.suggestions.discard')}{discardScope}
        </Button>
        {#if acceptingKey === suggestion.key}
          <span class="entity-aliases__note" role="status">
            {t('entityAliases.suggestions.accepting')}
          </span>
        {/if}
      </div>
    </div>
  </div>
{/snippet}

<div class="entity-disambiguation">
  <EntityTypedSelector {kind} onchange={(next) => (kind = next)} disabled={busy} />

  {#if referenceErrors.length > 0}
    <div class="entity-disambiguation__errors">
      {#each referenceErrors as message (message)}
        <p class="surface-message surface-message--error" role="alert">{message}</p>
      {/each}
      {@render retry()}
    </div>
  {/if}

  {#if kind !== 'person'}
    {#key kind}
      <EntityTypedTab {kind} {typed} />
    {/key}
  {/if}
  <!-- Hidden, not removed: what was typed or opened for people stays there. -->
  {#if authorities && settings}
    <div data-testid="entity-person-references" hidden={kind !== 'person'}>
      <EntityAuthorityPanel
        state={authorities}
        {settings}
        onstate={(next) => (authorities = next)}
        onsettings={adoptSettings}
      />
    </div>
  {/if}

  {#if groupsMerged}
    <p class="surface-message surface-message--success" role="status">
      {t('entityGroupMerge.success')}
    </p>
  {/if}

  <div class="entity-disambiguation__lists">
    <Card>
      <section class="entity-aliases" aria-labelledby="entity-aliases-title">
        <div class="entity-aliases__copy">
          <h2 id="entity-aliases-title">{t('entityAliases.title')}</h2>
          <p>{t('entityAliases.description')}</p>
        </div>

        {#if snapshot === 'loading'}
          <p class="entity-aliases__note" role="status">{t('aliasRevisions.loading')}</p>
        {:else if snapshot === 'failed'}
          <p class="surface-message surface-message--error" role="alert">
            {t('aliasRevisions.failed')}
          </p>
        {:else}
          <EntityAliasRevisions {snapshot} />
        {/if}

        {#if error}
          <p class="surface-message surface-message--error" role="alert">{error}</p>
        {/if}

        {#if loadError}
          <p class="surface-message surface-message--error" role="alert">{loadError}</p>
          {@render retry()}
        {:else if !aliasesRead}
          <p class="entity-aliases__note">{t('entityAliases.loading')}</p>
        {:else if sorted.length === 0}
          <p class="entity-aliases__note">{t('entityAliases.empty')}</p>
        {:else}
          <EntityAliasKindFilter rows={sorted} takeReads={takeAliasReads} {refreshing}>
            {#snippet children(rows, type)}
              <EntityPagedList
                kind="aliases"
                items={rows}
                resetKey={type}
                text={({ alias, canonical }) => `${alias} ${canonical}`}
                flagged={(row) => hasReference(row, type)}
              >
                {#snippet children(page)}
                  <ul class="entity-aliases__list">
                    {#each page as row (row.id)}
                      <li class="entity-aliases__row" data-testid={`entity-alias-row-${row.id}`}>
                        {#if editingId === row.id}
                          <div class="entity-aliases__edit">
                            <span class="entity-aliases__alias">{row.alias}</span>
                            <span class="entity-aliases__arrow" aria-hidden="true">→</span>
                            <div class="entity-aliases__edit-field">
                              <Input
                                label={t('entityAliases.dialog.canonicalLabel')}
                                bind:value={editingCanonical}
                              />
                            </div>
                            <div class="entity-aliases__edit-actions">
                              <Button
                                variant="primary"
                                size="sm"
                                disabled={busy}
                                onclick={() => void saveEditing(row)}
                              >
                                {t('entityAliases.save')}
                              </Button>
                              <Button
                                variant="secondary"
                                size="sm"
                                disabled={saving}
                                onclick={cancelEditing}
                              >
                                {t('entityAliases.cancel')}
                              </Button>
                            </div>
                          </div>
                        {:else}
                          <span class="entity-aliases__pair">
                            <span class="entity-aliases__alias">{row.alias}</span>
                            <span class="entity-aliases__arrow" aria-hidden="true">→</span>
                            <span class="entity-aliases__canonical">{row.canonical}</span>
                            {#if typeof snapshot === 'object'}
                              <span class="entity-aliases__status">
                                {t(`aliasRevisions.${snapshot.classify(row)}`)}
                              </span>
                            {/if}
                          </span>
                          <span class="entity-aliases__row-actions">
                            <IconButton
                              size="sm"
                              label={t('entityAliases.editAria', { alias: row.alias })}
                              title={t('entityAliases.editAria', { alias: row.alias })}
                              data-testid={`entity-alias-edit-${row.id}`}
                              onclick={() => startEditing(row)}
                            >
                              <ActionIcon name="edit" size={14} />
                            </IconButton>
                            <IconButton
                              size="sm"
                              label={t('entityAliases.deleteAria', { alias: row.alias })}
                              title={t('entityAliases.deleteAria', { alias: row.alias })}
                              data-testid={`entity-alias-delete-${row.id}`}
                              disabled={busy}
                              onclick={() => requestDelete(row)}
                            >
                              <ActionIcon name="delete" size={14} />
                            </IconButton>
                          </span>
                        {/if}
                      </li>
                    {/each}
                  </ul>
                {/snippet}
              </EntityPagedList>
            {/snippet}
          </EntityAliasKindFilter>
        {/if}
      </section>
    </Card>

    <EntitySuggestions
      sources={refreshing ? sources.map((source) => ({ ...source, pending: true })) : sources}
      bind:chosen={suggestionKind}
      error={suggestionsError}
      retryDisabled={busy || loads > 0}
      onretry={() => void load()}
      isOpen={(row) => (row.kind === 'person' ? isOpen(row.suggestion) : typed.isOpen(row))}
      setOpen={(row, open) =>
        row.kind === 'person' ? setOpen(row.suggestion, open) : typed.setOpen(row, open)}
    >
      {#snippet details(row, index)}
        {#if row.kind === 'person'}
          {@render personDetails(row.suggestion, index)}
        {:else if 'acronym' in row}
          <EntityAcronym
            candidate={row.acronym}
            {busy}
            onreview={() => {
              groupsMerged = false
              merging = {
                kind: 'organization',
                name: row.acronym.canonical,
                related: row.acronym.variants,
              }
            }}
            ondiscard={() =>
              void typed.discard('organization', (state) => rejectExpansion(state, row.acronym))}
          />
        {:else}
          {const mergeKind = $derived(isMergeKind(row.kind) ? row.kind : null)}
          <EntityTypedGroup
            kind={row.kind}
            group={row.group}
            bind:chosen={typedChoices[row.key]}
            guard={typed.guard}
            {busy}
            accepting={typed.accepting === row.key}
            onaccept={(canonical, variants) => void typed.accept(row, canonical, variants)}
            ondiscard={() => void typed.discardGroup(row)}
            ondiscardname={(name) => void typed.discardName(row, name)}
            onmerge={mergeKind
              ? () => {
                  groupsMerged = false
                  merging = { kind: mergeKind, name: row.group.canonical }
                }
              : undefined}
          />
        {/if}
      {/snippet}
    </EntitySuggestions>
  </div>

  {#if authorities}
    <div hidden={kind !== 'person'}>
      <EntityAuthorityExclusions exclusions={authorities.exclusions} apply={applyAuthorities} />
    </div>
  {/if}
  {#if kind !== 'person'}
    {#key kind}
      {@render typedExclusions(kind)}
    {/key}
  {/if}
</div>

{#if merging}
  <EntityGroupMerge
    kind={merging.kind}
    start={merging.name}
    related={merging.related}
    {typed}
    {busy}
    onclose={(saved, problem) => {
      merging = null
      groupsMerged = saved
      if (problem) suggestionsError = problem
    }}
  />
{/if}

{#if pendingDelete}
  <ConfirmDialog
    title={t('entityAliases.deleteTitle')}
    titleId="entity-alias-delete-title"
    message={t('entityAliases.deleteMessage', {
      alias: pendingDelete.alias,
      canonical: pendingDelete.canonical,
    })}
    cancelLabel={t('entityAliases.cancel')}
    confirmLabel={t('entityAliases.deleteConfirm')}
    variant="destructive"
    confirming={deleting}
    oncancel={() => (pendingDelete = null)}
    onconfirm={() => void confirmDelete()}
  />
{/if}

<style>
  .entity-disambiguation,
  .entity-disambiguation__lists {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: var(--space-4);
  }

  .entity-disambiguation__errors {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
  }

  .entity-disambiguation > p,
  .entity-disambiguation__errors p {
    margin: 0;
  }

  /* Side by side when each block keeps a readable width, stacked otherwise. */
  .entity-disambiguation__lists {
    grid-template-columns: repeat(auto-fit, minmax(min(100%, 26rem), 1fr));
    align-items: start;
  }

  .entity-aliases {
    display: flex;
    flex-direction: column;
    gap: var(--space-4);
    padding: var(--space-5);
  }

  .entity-aliases__copy {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
  }

  .entity-aliases__copy h2 {
    margin: 0;
    font-family: var(--font-ui);
    font-size: var(--font-size-lg);
    color: var(--color-text-primary);
  }

  .entity-aliases__copy p {
    margin: 0;
    font-family: var(--font-ui);
    font-size: var(--font-size-sm);
    color: var(--color-text-secondary);
  }

  .entity-aliases__note {
    margin: 0;
    font-family: var(--font-ui);
    font-size: var(--font-size-sm);
    color: var(--color-text-secondary);
  }

  .entity-aliases__list {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .entity-aliases__row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-2);
    padding: var(--space-1) var(--space-2);
    border: 1px solid var(--color-hairline);
    border-radius: var(--radius-control);
    background: var(--color-surface-raised);
  }

  .entity-aliases__pair {
    display: flex;
    align-items: baseline;
    gap: var(--space-2);
    min-width: 0;
    font-size: var(--font-size-sm);
    overflow-wrap: anywhere;
  }

  .entity-aliases__status {
    padding: var(--space-1) var(--space-2);
    border: 1px solid var(--color-hairline);
    border-radius: var(--radius-control);
    font-size: var(--font-size-xs);
    color: var(--color-text-secondary);
  }

  .entity-aliases__alias {
    color: var(--color-text-muted);
  }

  .entity-aliases__arrow {
    color: var(--color-text-muted);
  }

  .entity-aliases__canonical {
    font-weight: var(--font-weight-medium);
    color: var(--color-text-primary);
  }

  .entity-aliases__row-actions {
    display: inline-flex;
    align-items: center;
    gap: var(--space-1);
    flex: none;
  }

  /* The field and its buttons drop below the alias when the block is narrow. */
  .entity-aliases__edit {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-2);
    width: 100%;
  }

  .entity-aliases__edit > .entity-aliases__alias {
    min-width: 0;
    overflow-wrap: anywhere;
  }

  .entity-aliases__edit-field {
    flex: 1 1 12rem;
    min-width: 0;
  }

  .entity-aliases__edit-actions {
    display: inline-flex;
    gap: var(--space-1);
    flex: none;
  }

  /* Takes the width the header leaves without asking for more, so a long name
     wraps in place instead of dropping under the chevron. */
  .suggestion__member-name {
    inline-size: 0;
    min-inline-size: 100%;
  }

  .suggestion__details {
    display: flex;
    flex-direction: column;
    gap: var(--space-4);
    padding-block-start: var(--space-3);
    border-block-start: 1px solid var(--border-subtle);
    font-family: var(--font-ui);
    font-size: var(--font-size-sm);
  }

  .suggestion__canonical {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: var(--space-1);
    min-width: 0;
  }

  .suggestion__label,
  .suggestion__group h3 {
    margin: 0;
    color: var(--color-text-secondary);
    font-family: var(--font-ui);
    font-size: var(--font-size-xs);
    font-weight: var(--font-weight-medium);
    letter-spacing: normal;
  }

  .suggestion__group {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
    min-width: 0;
  }

  .suggestion__member {
    padding-block: var(--space-1);
    border-block-start: 1px solid var(--border-subtle);
  }

  .suggestion__member-main {
    /* Holds the .sr-only text, so it never stretches the page's scroll. */
    position: relative;
    display: flex;
    flex-wrap: wrap;
    align-items: start;
    justify-content: flex-end;
    gap: var(--space-1) var(--space-2);
  }

  /* The remove button drops below the name when it is narrow. */
  .suggestion__member-main > :global(.disclosure) {
    flex: 1 1 13rem;
  }

  .suggestion__member-name {
    display: block;
    color: var(--color-text-primary);
    font-size: var(--font-size-sm);
    overflow-wrap: anywhere;
  }

  /* Disclosure styles its descendants, so a score inside an open group would
     take the group's size, padding and turned chevron. These give it its own. */
  .suggestion__member-main :global(.disclosure--sm > .disclosure__header) {
    min-height: var(--control-height-sm);
    padding: 0 var(--space-2);
    font-size: var(--font-size-xs);
  }

  .suggestion__member-main :global(.disclosure--sm > .disclosure__region) {
    padding: var(--space-2) 0 0;
  }

  .suggestion__member-main
    :global(.disclosure:not(.disclosure--open) > .disclosure__header .disclosure__chevron) {
    transform: none;
  }

  .suggestion__score {
    color: var(--color-text-secondary);
    font-variant-numeric: tabular-nums;
  }

  /* Lined up with the name, past the chevron. */
  .suggestion__explanation,
  .suggestion__reason {
    padding-inline-start: var(--space-7);
  }

  .suggestion__explanation {
    padding-block-end: var(--space-2);
  }

  .suggestion__reason {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-2) var(--space-3);
    padding-block-end: var(--space-1);
  }

  .suggestion__reason p {
    margin: 0;
    color: var(--color-text-secondary);
    font-size: var(--font-size-xs);
    overflow-wrap: anywhere;
  }

  /* The button drops below the field when it is narrow. */
  .suggestion__manual {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-start;
    gap: var(--space-2);
    min-width: 0;
  }

  .suggestion__manual-field {
    flex: 0 1 20rem;
    min-width: 0;
  }

  .suggestion__footer {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
    padding-block-start: var(--space-3);
    border-block-start: 1px solid var(--border-subtle);
  }

  .suggestion__actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-2);
  }

  .sr-only {
    position: absolute;
    width: 1px;
    height: 1px;
    padding: 0;
    margin: -1px;
    overflow: hidden;
    clip-path: inset(50%);
    white-space: nowrap;
    border: 0;
  }
</style>
