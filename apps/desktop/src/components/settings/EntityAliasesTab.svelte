<script lang="ts">
  /**
   * Aliases tab of Laboratorio (entity aliases, T3, S8): every alias
   * (alias → canonical, sorted by canonical then alias), with edit (change
   * the canonical name) and delete behind a confirmation. Edits and deletes
   * refresh the shared resolver, like the dialog does, so the entity list
   * and Relaciones 3D show the change without restarting. Follows the
   * AgentParametersTab layout (Card, section copy, inline editing).
   *
   * Next to it, or below when there is no room, the scored suggestions (T5 of
   * `odd/tasks/entity-disambiguation.md`): they follow from the archive, the
   * reference names, the discarded matches and the criteria, so any change to
   * one of those recomputes them. Each group is
   * a closed row (name, variants, counts); its details are rendered only while
   * it is open, because a real archive has thousands of names.
   *
   * The reference names, the import and the criteria come first, closed, and the
   * discarded matches last. The lists show ten entries at a time, but every
   * check here runs over all of them. They stay mounted while they reload, so
   * no change sends the owner back to the first page.
   */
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
    StatusBadge,
    ToolbarMenu,
    type ToolbarMenuItem,
  } from '@entropia/ui'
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
  import { createEntityMatcher } from '$lib/entity-match-candidates'
  import { loadMatchContext, type MatchContextProfile } from '$lib/entity-match-context'
  import { matchLabel } from '$lib/entity-match-labels'
  import {
    DEFAULT_MATCH_SETTINGS,
    type MatchScore,
    type MatchSettings,
  } from '$lib/entity-match-score'
  import { loadMatchSettings } from '$lib/entity-match-settings'
  import type { TypedKind } from '$lib/entity-typed-match'
  import { checkTypedMerge } from '$lib/entity-typed-store'
  import { t } from '$lib/i18n'
  import EntityAliasKindFilter from './EntityAliasKindFilter.svelte'
  import EntityAuthorityExclusions from './EntityAuthorityExclusions.svelte'
  import EntityAuthorityPanel from './EntityAuthorityPanel.svelte'
  import EntityMatchExplanation from './EntityMatchExplanation.svelte'
  import EntityPagedList from './EntityPagedList.svelte'
  import EntityTypedSelector from './EntityTypedSelector.svelte'
  import EntityTypedTab from './EntityTypedTab.svelte'

  /** Which kind of entity is shown; the rest of this file is about people. */
  let kind = $state<'person' | TypedKind>('person')

  let aliases = $state<EntityAlias[]>([])
  let loading = $state(true)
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
  let suggestionsLoading = $state(false)
  /** The archive's names were read: until then the groups are incomplete. */
  let valuesRead = $state(false)
  let suggestionsError = $state<string | null>(null)
  let acceptingKey = $state<string | null>(null)
  /** A discarded or restored match is being saved. */
  let savingMatch = $state(false)
  const busy = $derived(acceptingKey !== null || savingMatch)
  /** The canonical the owner picked per suggestion, keyed by the suggested one. */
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
  function manualOf(detected: string[]): ManualVariants | null {
    const found = detected.flatMap((name) => manualVariants[normalizeEntityAliasKey(name)] ?? [])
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
    const names = [...detected]
    for (const name of manualOf(detected)?.names ?? []) {
      // It may be detected by itself now: show it once.
      if (!hasName(names, name)) names.push(name)
    }
    const chosen = detected.flatMap((name) => chosenCanonical[normalizeEntityAliasKey(name)] ?? [])
    const canonical = names.find((name) => chosen.includes(name)) ?? source.canonical
    const members = names
      .filter((name) => name !== canonical && !matcher!.isExcluded(name, canonical))
      .map((name) => toMember(name, canonical))
    settleMembers(members, canonical, detected)
    const aliases = members.filter((member) => !member.leftOut).map((member) => member.name)
    const homonyms = matcher!.homonyms(canonical).length
    return {
      key: normalizeEntityAliasKey(source.canonical),
      detected,
      names,
      canonical,
      homonyms,
      members,
      aliases,
      toReview: members.length - aliases.length + (homonyms > 0 ? 1 : 0),
      mentions: [canonical, ...aliases].reduce((sum, name) => sum + matcher!.mentionsOf(name), 0),
    }
  }

  function toMember(name: string, canonical: string): Member {
    const result = matcher!.rate(name, canonical)
    const homonyms = matcher!.homonyms(name).length
    let leftOut: string | null = null
    if (result.veto) leftOut = matchLabel('veto')
    else if (homonyms > 0) leftOut = matchLabel('homonymVariant', { count: homonyms })
    return { name, result, leftOut, confirmable: false }
  }

  /**
   * Leaves out the names that fit somebody else as well, and those that cannot
   * be the same person as another name merged into the same canonical, now or
   * before. The owner's own choices settle what is only doubtful.
   */
  function settleMembers(members: Member[], canonical: string, detected: string[]): void {
    const open = members.filter((member) => !member.leftOut)
    const chosen = open
      .map((member) => member.name)
      .filter((name) => !hasName(detected, name) || confirmedPairs.has(pairKey(name, canonical)))
    const accepted = aliases.filter((row) => hasName([row.canonical], canonical))
    const settled = [...chosen, ...accepted.map((row) => row.alias)]
    const all = [...open.map((member) => member.name), ...accepted.map((row) => row.alias)]

    for (const member of open) {
      const { name } = member
      const others = all.filter((other) => !hasName([other], name))
      const blockers = others.filter(
        (other) => settled.includes(other) && matcher!.conflict(name, other) === 'blocked'
      )
      if (blockers.length > 0) {
        member.leftOut = matchLabel('conflict', { names: blockers.join(', ') })
        continue
      }
      if (chosen.includes(name)) continue
      const rivals = matcher!.rivals(name, canonical)
      // A typed name can disagree on purpose: it does not question the others.
      const conflicts = others.filter(
        (other) =>
          matcher!.conflict(name, other) && (hasName(detected, other) || !chosen.includes(other))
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

  /** Alias rows whose canonical is one of the reference names. */
  const authorityKeys = $derived(
    new Set((authorities?.authorities ?? []).map(({ name }) => normalizeEntityAliasKey(name)))
  )

  function isCatalogued({ canonical }: EntityAlias): boolean {
    return authorityKeys.has(normalizeEntityAliasKey(canonical))
  }

  function isOpen({ detected }: VisibleSuggestion): boolean {
    return detected.some((name) => openGroups.has(normalizeEntityAliasKey(name)))
  }

  function setOpen({ key, detected }: VisibleSuggestion, open: boolean): void {
    for (const name of detected) openGroups.delete(normalizeEntityAliasKey(name))
    if (open) openGroups.add(key)
  }

  /** The names a closed group shows, those that would be merged first. */
  function previewOf({ members, aliases: merged }: VisibleSuggestion): string {
    const doubts = members.filter((member) => member.leftOut).map((member) => member.name)
    return [...merged, ...doubts].slice(0, PREVIEW_NAMES).join(' · ')
  }

  function countLabel(noun: 'mentions' | 'variants', count: number): string {
    return t(`entityAliases.suggestions.${noun}.${count === 1 ? 'one' : 'other'}`, { count })
  }

  function updateManual(suggestion: VisibleSuggestion, change: Partial<ManualVariants>): void {
    const { key, detected } = suggestion
    const current = manualOf(detected) ?? {
      canonical: detected[0]!,
      names: [],
      text: '',
      error: null,
    }
    forgetDrafts(suggestion)
    manualVariants[key] = { ...current, canonical: detected[0]!, ...change }
  }

  function forgetDrafts({ detected }: VisibleSuggestion): void {
    for (const name of detected) delete manualVariants[normalizeEntityAliasKey(name)]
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
    const name = (manualOf(detected)?.text ?? '').trim().replace(/\s+/g, ' ')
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
    const names = manualOf(detected)?.names ?? []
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

  function messageOf(failure: unknown): string {
    return failure instanceof Error ? failure.message : String(failure ?? '')
  }

  function canonicalItems(suggestion: VisibleSuggestion): ToolbarMenuItem[] {
    return suggestion.names.map((name) => ({
      kind: 'radio' as const,
      id: name,
      label: name,
      checked: name === suggestion.canonical,
      onselect: () => {
        // Older choices, made when the group had another key, no longer count.
        for (const old of suggestion.detected) delete chosenCanonical[normalizeEntityAliasKey(old)]
        chosenCanonical[suggestion.key] = name
      },
    }))
  }

  const sorted = $derived(
    aliases
      .slice()
      .sort((a, b) => a.canonical.localeCompare(b.canonical) || a.alias.localeCompare(b.alias))
  )

  async function load(): Promise<void> {
    loading = true
    loadError = null
    try {
      aliases = await getStore().entityAliases.list()
    } catch (loadFailure) {
      const detail = loadFailure instanceof Error ? loadFailure.message : String(loadFailure ?? '')
      loadError = t('entityAliases.loadError', { error: detail })
    } finally {
      loading = false
    }
    await loadSuggestions()
  }

  /**
   * Reads what the suggestions follow from. A failure never touches the alias
   * list above. The reference names and criteria are read once: from then on
   * this tab holds what was last saved, which a late read must not replace.
   */
  async function loadSuggestions(): Promise<void> {
    suggestionsLoading = true
    suggestionsError = null
    try {
      const [nextValues, nextContext] = await Promise.all([
        getStore().entities.listDistinctValues({ types: ['person'] }),
        loadMatchContext().catch(() => null),
        authorities ? undefined : loadAuthorities(),
        settings && !settingsError ? undefined : loadSettings(),
      ])
      values = nextValues
      context = nextContext
      contextFailed = nextContext === null
      valuesRead = true
    } catch (suggestionsFailure) {
      suggestionsError = t('entityAliases.suggestions.loadError', {
        error: messageOf(suggestionsFailure),
      })
      values = []
      valuesRead = false
    } finally {
      suggestionsLoading = false
    }
  }

  async function loadAuthorities(): Promise<void> {
    authoritiesError = null
    try {
      const stored = await loadAuthorityState()
      authorities ??= stored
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
   * suggestion stays, so the owner can fix the canonical and retry. A name that
   * is also an entity of another type is refused, because aliases are global.
   */
  async function acceptSuggestion(suggestion: VisibleSuggestion): Promise<void> {
    const { canonical, aliases: variants, homonyms } = suggestion
    if (busy || homonyms > 0 || variants.length === 0) return
    if (manualOf(suggestion.detected)?.text.trim()) {
      updateManual(suggestion, { error: t('entityAliases.suggestions.manualPending') })
      return
    }
    acceptingKey = suggestion.key
    suggestionsError = null
    let failedVariant = variants[0]!
    try {
      aliases = await getStore().entityAliases.list()
      for (const name of variants) suggestionsError ??= manualConflict(name, canonical, aliases)
      if (suggestionsError) return
      if (!(await checkTypedMerge('person', [canonical, ...variants]))) {
        suggestionsError = matchLabel('crossType')
        return
      }
      for (const variant of variants) {
        failedVariant = variant
        await getStore().entityAliases.upsert({ alias: variant, canonical })
      }
      await refreshEntityAliases()
      forgetDrafts(suggestion)
      setOpen(suggestion, false)
      await load()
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
    const manual = manualOf(detected)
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

  /** Another kind may have changed the aliases, which all of them share. */
  function showKind(next: 'person' | TypedKind): void {
    if (next === kind) return
    kind = next
    if (next === 'person') void load()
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
    if (saving) return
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
    if (!row || deleting) return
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
    void load()
  })
</script>

{#snippet memberList(suggestion: VisibleSuggestion, members: Member[], title: string, id: string)}
  <div class="suggestion__group">
    <h3 {id}>{title}</h3>
    <ul class="suggestion__members" aria-labelledby={id}>
      {#each members as member (member.name)}
        {@render memberRow(suggestion, member)}
      {/each}
    </ul>
  </div>
{/snippet}

{#snippet memberRow(suggestion: VisibleSuggestion, { name, result, leftOut, confirmable }: Member)}
  {const canonical = $derived(suggestion.canonical)}
  {const pair = $derived(pairKey(name, canonical))}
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

{#snippet details(suggestion: VisibleSuggestion, index: number)}
  {const id = $derived(`${uid}-suggestion-${index}`)}
  {const merged = $derived(suggestion.members.filter((member) => !member.leftOut))}
  {const doubts = $derived(suggestion.members.filter((member) => member.leftOut))}
  {const blocked = $derived(suggestion.homonyms > 0 || merged.length === 0)}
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
          error={manualOf(suggestion.detected)?.error ?? undefined}
          disabled={busy}
          bind:value={
            () => manualOf(suggestion.detected)?.text ?? '',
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
          })}
          aria-describedby={blocked ? `${id}-blocked` : undefined}
          data-testid={`entity-alias-suggestion-accept-${index}`}
          disabled={busy || blocked}
          onclick={() => void acceptSuggestion(suggestion)}
        >
          {t('entityAliases.suggestions.accept')}
        </Button>
        <Button
          variant="secondary"
          size="sm"
          aria-label={t('entityAliases.suggestions.discardAria', {
            canonical: suggestion.canonical,
          })}
          data-testid={`entity-alias-suggestion-discard-${index}`}
          disabled={busy}
          onclick={() => void dismissSuggestion(suggestion)}
        >
          {t('entityAliases.suggestions.discard')}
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

<div class="entity-kind">
  <EntityTypedSelector {kind} onchange={showKind} disabled={busy || saving || deleting} />
  {#if kind !== 'person'}
    {#key kind}
      <EntityTypedTab {kind} />
    {/key}
  {/if}
</div>

<!-- Hidden, not removed: what was typed or opened for people stays there. -->
<div class="entity-disambiguation" hidden={kind !== 'person'}>
  {#if authorities && settings}
    <EntityAuthorityPanel
      state={authorities}
      {settings}
      onstate={(next) => (authorities = next)}
      onsettings={adoptSettings}
    />
  {/if}

  <div class="entity-disambiguation__lists">
    <Card>
      <section class="entity-aliases" aria-labelledby="entity-aliases-title">
        <div class="entity-aliases__copy">
          <h2 id="entity-aliases-title">{t('entityAliases.title')}</h2>
          <p>{t('entityAliases.description')}</p>
        </div>

        {#if error}
          <p class="surface-message surface-message--error" role="alert">{error}</p>
        {/if}

        {#if loadError}
          <p class="surface-message surface-message--error" role="alert">{loadError}</p>
        {:else if loading && sorted.length === 0}
          <p class="entity-aliases__note">{t('entityAliases.loading')}</p>
        {:else if sorted.length === 0}
          <p class="entity-aliases__note">{t('entityAliases.empty')}</p>
        {:else}
          <EntityAliasKindFilter rows={sorted}>
            {#snippet children(rows, type)}
              <EntityPagedList
                kind="aliases"
                items={rows}
                resetKey={type}
                text={({ alias, canonical }) => `${alias} ${canonical}`}
                flagged={isCatalogued}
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
                                disabled={saving}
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

    <Card>
      <section class="entity-aliases" aria-labelledby="entity-alias-suggestions-title">
        <div class="entity-aliases__copy">
          <h2 id="entity-alias-suggestions-title">{t('entityAliases.suggestions.title')}</h2>
          <p>{t('entityAliases.suggestions.description')}</p>
        </div>

        {#if suggestionsError}
          <p class="surface-message surface-message--error" role="alert">{suggestionsError}</p>
        {/if}

        {#if authoritiesError}
          <p class="surface-message surface-message--error" role="alert">{authoritiesError}</p>
          <div>
            <Button
              variant="secondary"
              size="sm"
              disabled={suggestionsLoading}
              onclick={() => void loadSuggestions()}
            >
              {matchLabel('retry')}
            </Button>
          </div>
        {/if}
        {#if settingsError}
          <p class="surface-message surface-message--error" role="alert">{settingsError}</p>
        {/if}
        {#if contextFailed}
          <p class="entity-aliases__note" role="status">{matchLabel('contextError')}</p>
        {/if}

        {#if suggestionsLoading && !valuesRead}
          <p class="entity-aliases__note">{t('entityAliases.suggestions.loading')}</p>
        {:else if !matcher}
          <!-- The message above says why there are none. -->
        {:else if visibleSuggestions.length === 0}
          <p class="entity-aliases__note">{t('entityAliases.suggestions.empty')}</p>
        {:else}
          <EntityPagedList
            kind="suggestions"
            items={visibleSuggestions}
            text={({ names }) => names.join(' ')}
            flagged={({ toReview }) => toReview > 0}
          >
            {#snippet children(page)}
              <ul class="entity-aliases__list entity-aliases__list--suggestions">
                {#each page as suggestion, index (suggestion.key)}
                  <li data-testid={`entity-alias-suggestion-${index}`}>
                    <Disclosure
                      variant="card"
                      bind:open={() => isOpen(suggestion), (open) => setOpen(suggestion, open)}
                    >
                      {#snippet summary()}
                        <span class="suggestion__summary">
                          <span class="suggestion__names">
                            <span class="suggestion__name">{suggestion.canonical}</span>
                            <span class="suggestion__preview">{previewOf(suggestion)}</span>
                          </span>
                          <span class="suggestion__counts">
                            {#if suggestion.toReview > 0}
                              <StatusBadge variant="warning">
                                {t('entityAliases.suggestions.toReview', {
                                  count: suggestion.toReview,
                                })}
                              </StatusBadge>
                            {/if}
                            <span>{countLabel('variants', suggestion.members.length)}</span>
                            <span>{countLabel('mentions', suggestion.mentions)}</span>
                          </span>
                        </span>
                      {/snippet}
                      {#if isOpen(suggestion)}
                        {@render details(suggestion, index)}
                      {/if}
                    </Disclosure>
                  </li>
                {/each}
              </ul>
            {/snippet}
          </EntityPagedList>
        {/if}
      </section>
    </Card>
  </div>

  {#if authorities}
    <EntityAuthorityExclusions exclusions={authorities.exclusions} apply={applyAuthorities} />
  {/if}
</div>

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
  .entity-kind {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: var(--space-4);
    margin-block-end: var(--space-4);
  }

  .entity-disambiguation,
  .entity-disambiguation__lists {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: var(--space-4);
  }

  .entity-disambiguation[hidden] {
    display: none;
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

  .entity-aliases__list--suggestions {
    gap: var(--space-2);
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
  .suggestion__summary,
  .suggestion__member-name {
    inline-size: 0;
    min-inline-size: 100%;
  }

  /* The counts sit beside the name, or under it when it is narrow. */
  .suggestion__summary {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-1) var(--space-3);
    padding-block: var(--space-2);
  }

  .suggestion__names {
    flex: 1 1 14rem;
    min-width: 0;
  }

  .suggestion__name,
  .suggestion__preview {
    display: block;
  }

  .suggestion__name {
    color: var(--color-text-primary);
    font-weight: var(--font-weight-semibold);
    overflow-wrap: anywhere;
  }

  .suggestion__preview {
    overflow: hidden;
    color: var(--color-text-secondary);
    font-size: var(--font-size-xs);
    font-weight: var(--font-weight-normal);
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .suggestion__counts {
    display: inline-flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-1) var(--space-3);
    color: var(--color-text-secondary);
    font-size: var(--font-size-xs);
    font-weight: var(--font-weight-normal);
    font-variant-numeric: tabular-nums;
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

  .suggestion__members {
    margin: 0;
    padding: 0;
    list-style: none;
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
