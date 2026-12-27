<script lang="ts">
  /**
   * Aliases tab of Configuración (entity aliases, T3, S8): every alias
   * (alias → canonical, sorted by canonical then alias), with edit (change
   * the canonical name) and delete behind a confirmation. Edits and deletes
   * refresh the shared resolver, like the dialog does, so the entity list
   * and Relaciones 3D show the change without restarting. Follows the
   * AgentParametersTab layout (Card, section copy, inline editing).
   *
   * Below it, the scored suggestions (T5 of `odd/tasks/entity-disambiguation.md`):
   * they follow from the archive, the reference names, the discarded matches and
   * the criteria, so any change to one of those recomputes them.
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
    IconButton,
    Input,
    SelectTrigger,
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
  import { t } from '$lib/i18n'
  import EntityAuthorityPanel from './EntityAuthorityPanel.svelte'
  import EntityMatchExplanation from './EntityMatchExplanation.svelte'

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
  let suggestionsError = $state<string | null>(null)
  let acceptingKey = $state<string | null>(null)
  /** A discarded or restored match is being saved. */
  let savingMatch = $state(false)
  const busy = $derived(acceptingKey !== null || savingMatch)
  /** The canonical the owner picked per suggestion, keyed by the suggested one. */
  let chosenCanonical = $state<Record<string, string>>({})
  /** Ambiguous associations the owner confirmed one by one, for this session. */
  const confirmedPairs = new SvelteSet<string>()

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
    return {
      key: normalizeEntityAliasKey(source.canonical),
      detected,
      names,
      canonical,
      homonyms: matcher!.homonyms(canonical).length,
      members,
      aliases,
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

  /** Saves a change to the discarded matches; on failure nothing changes. */
  async function saveMatches(change: (state: AuthorityState) => AuthorityState): Promise<boolean> {
    savingMatch = true
    suggestionsError = null
    try {
      authorities = await updateAuthorityState(change)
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
    } catch (suggestionsFailure) {
      suggestionsError = t('entityAliases.suggestions.loadError', {
        error: messageOf(suggestionsFailure),
      })
      values = []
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
   * suggestion stays, so the owner can fix the canonical and retry.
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
      for (const variant of variants) {
        failedVariant = variant
        await getStore().entityAliases.upsert({ alias: variant, canonical })
      }
      await refreshEntityAliases()
      forgetDrafts(suggestion)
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
    if (others.length < detected.length && others.length > 0) {
      const exclude = (state: AuthorityState) =>
        others.reduce((next, other) => excludePair(next, name, other), state)
      if (!(await saveMatches(exclude))) return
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

<Card>
  <section class="entity-aliases">
    <div class="entity-aliases__copy">
      <h2>{t('entityAliases.title')}</h2>
      <p>{t('entityAliases.description')}</p>
    </div>

    {#if error}
      <p class="surface-message surface-message--error" role="alert">{error}</p>
    {/if}

    {#if loadError}
      <p class="surface-message surface-message--error" role="alert">{loadError}</p>
    {:else if loading}
      <p class="entity-aliases__note">{t('entityAliases.loading')}</p>
    {:else if sorted.length === 0}
      <p class="entity-aliases__note">{t('entityAliases.empty')}</p>
    {:else}
      <ul class="entity-aliases__list">
        {#each sorted as row (row.id)}
          <li class="entity-aliases__row" data-testid={`entity-alias-row-${row.id}`}>
            {#if editingId === row.id}
              <div class="entity-aliases__edit">
                <span class="entity-aliases__alias">{row.alias}</span>
                <span class="entity-aliases__arrow" aria-hidden="true">→</span>
                <Input
                  label={t('entityAliases.dialog.canonicalLabel')}
                  bind:value={editingCanonical}
                />
                <div class="entity-aliases__edit-actions">
                  <Button
                    variant="primary"
                    size="sm"
                    disabled={saving}
                    onclick={() => void saveEditing(row)}
                  >
                    {t('entityAliases.save')}
                  </Button>
                  <Button variant="secondary" size="sm" disabled={saving} onclick={cancelEditing}>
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

    {#if suggestionsLoading}
      <p class="entity-aliases__note">{t('entityAliases.suggestions.loading')}</p>
    {:else if !matcher}
      <!-- The message above says why there are none. -->
    {:else if visibleSuggestions.length === 0}
      <p class="entity-aliases__note">{t('entityAliases.suggestions.empty')}</p>
    {:else}
      <ul class="entity-aliases__list">
        {#each visibleSuggestions as suggestion, index (suggestion.key)}
          <li
            class="entity-aliases__row entity-aliases__row--suggestion"
            data-testid={`entity-alias-suggestion-${index}`}
          >
            <span class="entity-aliases__pair entity-aliases__pair--suggestion">
              <ToolbarMenu
                label={t('entityAliases.suggestions.canonicalLabel')}
                items={canonicalItems(suggestion)}
              >
                {#snippet trigger(props, { open })}
                  <SelectTrigger
                    {...props}
                    variant="quiet"
                    size="sm"
                    {open}
                    label={suggestion.canonical}
                    aria-label={t('entityAliases.suggestions.canonicalAria', {
                      canonical: suggestion.canonical,
                    })}
                    disabled={busy}
                  />
                {/snippet}
              </ToolbarMenu>
              <span class="entity-aliases__arrow" aria-hidden="true">←</span>
              {#each suggestion.members as { name, result, leftOut, confirmable } (name)}
                {const removeLabel = $derived(
                  t('entityAliases.suggestions.removeNameAria', {
                    name,
                    canonical: suggestion.canonical,
                  })
                )}
                {const score = $derived(Math.round(result.score))}
                <span class="entity-aliases__variant">
                  <span
                    class={[
                      'entity-aliases__alias',
                      { 'entity-aliases__alias--left-out': leftOut },
                    ]}
                    data-testid={leftOut
                      ? 'entity-alias-suggestion-left-out'
                      : 'entity-alias-suggestion-variant'}
                  >
                    {name}
                  </span>
                  <IconButton
                    size="xs"
                    label={removeLabel}
                    title={removeLabel}
                    disabled={busy}
                    onclick={() => void removeName(suggestion, name)}
                  >
                    <ActionIcon name="close" size={12} />
                  </IconButton>
                  <details class="entity-aliases__score">
                    <summary
                      aria-label={matchLabel('scoreAria', {
                        score,
                        name,
                        canonical: suggestion.canonical,
                      })}
                    >
                      {matchLabel('score', { score })}
                    </summary>
                    <EntityMatchExplanation {result} />
                  </details>
                  {#if leftOut}
                    <span class="entity-aliases__left-out">
                      {leftOut}
                      {#if confirmable}
                        <Button
                          variant="secondary"
                          size="sm"
                          aria-label={matchLabel('confirmAria', {
                            name,
                            canonical: suggestion.canonical,
                          })}
                          disabled={busy}
                          onclick={() => confirmedPairs.add(pairKey(name, suggestion.canonical))}
                        >
                          {matchLabel('confirm', { canonical: suggestion.canonical })}
                        </Button>
                      {/if}
                    </span>
                  {/if}
                </span>
              {/each}
            </span>
            <span class="entity-aliases__note entity-aliases__meta">
              {t('entityAliases.suggestions.mentions', { count: suggestion.mentions })}
            </span>
            <span class="entity-aliases__row-actions">
              <IconButton
                size="sm"
                label={t('entityAliases.suggestions.acceptAria', {
                  canonical: suggestion.canonical,
                })}
                title={t('entityAliases.suggestions.acceptAria', {
                  canonical: suggestion.canonical,
                })}
                data-testid={`entity-alias-suggestion-accept-${index}`}
                disabled={busy || suggestion.homonyms > 0 || suggestion.aliases.length === 0}
                onclick={() => void acceptSuggestion(suggestion)}
              >
                <ActionIcon name="check" size={14} />
              </IconButton>
              <IconButton
                size="sm"
                label={t('entityAliases.suggestions.discardAria', {
                  canonical: suggestion.canonical,
                })}
                title={t('entityAliases.suggestions.discardAria', {
                  canonical: suggestion.canonical,
                })}
                data-testid={`entity-alias-suggestion-discard-${index}`}
                disabled={busy}
                onclick={() => void dismissSuggestion(suggestion)}
              >
                <ActionIcon name="close" size={14} />
              </IconButton>
            </span>
            {#if suggestion.homonyms > 0}
              <p class="entity-aliases__left-out" data-testid="entity-alias-suggestion-homonyms">
                {matchLabel('homonymCanonical', {
                  count: suggestion.homonyms,
                  name: suggestion.canonical,
                })}
              </p>
            {/if}
            {#if acceptingKey === suggestion.key}
              <span class="entity-aliases__note" role="status">
                {t('entityAliases.suggestions.accepting')}
              </span>
            {/if}
            <form
              class="entity-aliases__manual"
              onsubmit={(event) => {
                event.preventDefault()
                void addManualVariant(suggestion)
              }}
            >
              <div class="entity-aliases__manual-field">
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
          </li>
        {/each}
      </ul>
    {/if}
  </section>
</Card>

{#if authorities && settings}
  <EntityAuthorityPanel
    state={authorities}
    {settings}
    onstate={(next) => (authorities = next)}
    onsettings={adoptSettings}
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

  .entity-aliases__row--suggestion {
    flex-wrap: wrap;
  }

  .entity-aliases__pair {
    display: flex;
    align-items: baseline;
    gap: var(--space-2);
    min-width: 0;
    font-size: var(--font-size-sm);
    overflow-wrap: anywhere;
  }

  .entity-aliases__pair--suggestion {
    flex: 1 1 16rem;
    flex-wrap: wrap;
    align-items: center;
  }

  /* Its own line under the names; the button drops below when it is narrow. */
  .entity-aliases__manual {
    display: flex;
    flex: 1 0 100%;
    flex-wrap: wrap;
    align-items: flex-start;
    gap: var(--space-2);
    min-width: 0;
  }

  .entity-aliases__manual-field {
    flex: 0 1 20rem;
    min-width: 0;
  }

  .entity-aliases__variant {
    display: inline-flex;
    align-items: center;
    gap: var(--space-1);
    min-width: 0;
  }

  /* Closed, the score sits next to the name; open, it takes the whole line. */
  .entity-aliases__variant:has(details[open]),
  .entity-aliases__variant:has(.entity-aliases__left-out) {
    flex: 1 0 100%;
    flex-wrap: wrap;
  }

  .entity-aliases__score {
    min-width: 0;
    font-size: var(--font-size-xs);
    color: var(--color-text-secondary);
  }

  .entity-aliases__score[open] {
    flex: 1 1 100%;
    order: 1;
    padding-bottom: var(--space-2);
  }

  .entity-aliases__score summary {
    cursor: pointer;
    font-variant-numeric: tabular-nums;
  }

  .entity-aliases__score[open] summary {
    margin-bottom: var(--space-2);
  }

  .entity-aliases__left-out {
    display: inline-flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-2);
    min-width: 0;
    margin: 0;
    font-size: var(--font-size-xs);
    color: var(--color-text-secondary);
    overflow-wrap: anywhere;
  }

  .entity-aliases__alias--left-out {
    text-decoration: line-through;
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

  .entity-aliases__meta {
    flex: none;
    margin-left: auto;
  }

  .entity-aliases__edit {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    width: 100%;
  }

  .entity-aliases__edit-actions {
    display: inline-flex;
    gap: var(--space-1);
    flex: none;
  }
</style>
