<script lang="ts">
  /**
   * Aliases tab of Configuración (entity aliases, T3, S8): every alias
   * (alias → canonical, sorted by canonical then alias), with edit (change
   * the canonical name) and delete behind a confirmation. Edits and deletes
   * refresh the shared resolver, like the dialog does, so the entity list
   * and Relaciones 3D show the change without restarting. Follows the
   * AgentParametersTab layout (Card, section copy, inline editing).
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
  import { suggestEntityAliases, type EntityAliasSuggestion } from '$lib/entity-alias-suggestions'
  import { t } from '$lib/i18n'

  let aliases = $state<EntityAlias[]>([])
  let loading = $state(true)
  let loadError = $state<string | null>(null)
  let editingId = $state<string | null>(null)
  let editingCanonical = $state('')
  let saving = $state(false)
  let error = $state<string | null>(null)
  let pendingDelete = $state<EntityAlias | null>(null)
  let deleting = $state(false)
  let suggestions = $state<EntityAliasSuggestion[]>([])
  let suggestionsLoading = $state(false)
  let suggestionsError = $state<string | null>(null)
  let dismissedKeys = $state<Set<string>>(new Set())
  let acceptingKey = $state<string | null>(null)
  /** The canonical the owner picked per suggestion, keyed by the suggested one. */
  let chosenCanonical = $state<Record<string, string>>({})

  /**
   * Normalized names the owner removed one by one. Like `dismissedKeys`, they
   * live as long as this tab. They are filtered out after grouping, never
   * before: taking a name out of the input could regroup the remaining ones.
   */
  const removedKeys = new SvelteSet<string>()
  /** Mentions per normalized name, to leave removed names out of the total. */
  let mentionsByKey = $state.raw<ReadonlyMap<string, number>>(new Map())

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

  /** A suggestion as shown: detected names not removed, then manual ones. */
  interface VisibleSuggestion {
    /** Identity of the group: its suggested canonical, even once removed. */
    key: string
    source: EntityAliasSuggestion
    names: string[]
    canonical: string
    /** Every remaining name but the canonical: each becomes an alias. */
    aliases: string[]
    mentions: number
  }

  const visibleSuggestions = $derived(
    [...suggestions, ...undetectedGroups()]
      .map(toVisible)
      .filter((suggestion) => suggestion.aliases.length > 0)
  )

  /** Groups a reload no longer detects but that still hold manual variants. */
  function undetectedGroups(): EntityAliasSuggestion[] {
    const detected = new Set(suggestions.map((item) => normalizeEntityAliasKey(item.canonical)))
    return Object.entries(manualVariants)
      .filter(([key, manual]) => manual.names.length > 0 && !detected.has(key))
      .map(([key, { canonical }]) => {
        const mentions = mentionsByKey.get(key) ?? 0
        return { canonical, mentions, variants: [], totalMentions: mentions }
      })
  }

  function toVisible(source: EntityAliasSuggestion): VisibleSuggestion {
    const key = normalizeEntityAliasKey(source.canonical)
    const names: string[] = []
    let mentions = source.totalMentions
    for (const name of [source.canonical, ...source.variants]) {
      const nameKey = normalizeEntityAliasKey(name)
      if (removedKeys.has(nameKey)) mentions -= mentionsByKey.get(nameKey) ?? 0
      else names.push(name)
    }
    for (const name of manualVariants[key]?.names ?? []) {
      // A reload may have detected it by itself: show it once.
      if (hasName(names, name)) continue
      names.push(name)
      mentions += mentionsByKey.get(normalizeEntityAliasKey(name)) ?? 0
    }
    const chosen = chosenCanonical[key]
    // The chosen name may be gone after a reload: fall back to the first left.
    const canonical = names.find((name) => name === chosen) ?? names[0] ?? source.canonical
    const aliases = names.filter((name) => name !== canonical)
    return { key, source, names, canonical, aliases, mentions }
  }

  function hasName(names: string[], name: string): boolean {
    const nameKey = normalizeEntityAliasKey(name)
    return names.some((other) => normalizeEntityAliasKey(other) === nameKey)
  }

  function updateManual(suggestion: VisibleSuggestion, change: Partial<ManualVariants>): void {
    const { key, source } = suggestion
    const current = manualVariants[key] ?? {
      canonical: source.canonical,
      names: [],
      text: '',
      error: null,
    }
    manualVariants[key] = { ...current, ...change }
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

  /** Adds the typed name to the suggestion as a draft; saves nothing. */
  function addManualVariant(suggestion: VisibleSuggestion): void {
    if (acceptingKey) return
    const manual = manualVariants[suggestion.key]
    const name = (manual?.text ?? '').trim().replace(/\s+/g, ' ')
    const holder = visibleSuggestions.find((item) => hasName(item.names, name))
    const refusal = !name
      ? t('entityAliases.error.emptyAlias')
      : holder
        ? t('entityAliases.suggestions.manualDuplicate', { name, canonical: holder.canonical })
        : manualConflict(name, suggestion.canonical, aliases)
    if (refusal) {
      updateManual(suggestion, { error: refusal })
      return
    }
    const { source } = suggestion
    let names = manual?.names ?? []
    // Typing a detected name that was removed brings that one back.
    if (hasName([source.canonical, ...source.variants], name)) {
      removedKeys.delete(normalizeEntityAliasKey(name))
    } else {
      names = [...names, name]
    }
    updateManual(suggestion, { names, text: '', error: null })
  }

  function canonicalItems(suggestion: VisibleSuggestion): ToolbarMenuItem[] {
    return suggestion.names.map((name) => ({
      kind: 'radio' as const,
      id: name,
      label: name,
      checked: name === suggestion.canonical,
      onselect: () => {
        chosenCanonical = { ...chosenCanonical, [suggestion.key]: name }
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
   * Loads rule-based suggestions (T5, S5) from the archive's distinct
   * person-type values. A store failure only empties the section, never the
   * alias list above it.
   */
  async function loadSuggestions(): Promise<void> {
    suggestionsLoading = true
    suggestionsError = null
    try {
      const values = await getStore().entities.listDistinctValues({ types: ['person'] })
      // Several raw spellings can share a normalized name: add their counts up.
      const counts: Map<string, number> = new Map()
      for (const { value, mentions } of values) {
        const nameKey = normalizeEntityAliasKey(value)
        counts.set(nameKey, (counts.get(nameKey) ?? 0) + mentions)
      }
      mentionsByKey = counts
      suggestions = suggestEntityAliases({ values, aliases, dismissedKeys })
    } catch (suggestionsFailure) {
      const detail =
        suggestionsFailure instanceof Error
          ? suggestionsFailure.message
          : String(suggestionsFailure ?? '')
      suggestionsError = t('entityAliases.suggestions.loadError', { error: detail })
      suggestions = []
    } finally {
      suggestionsLoading = false
    }
  }

  /**
   * Accepts one suggestion (S5): one alias row per remaining name, all
   * pointing at the canonical the owner left chosen. Manual names are checked
   * against the stored list first, before any write. On any refusal
   * the readable message is shown and the suggestion stays, so the owner can
   * fix the canonical and retry from «Es la misma persona que…».
   */
  async function acceptSuggestion(suggestion: VisibleSuggestion): Promise<void> {
    if (acceptingKey) return
    const manual = manualVariants[suggestion.key]
    if (manual?.text.trim()) {
      updateManual(suggestion, { error: t('entityAliases.suggestions.manualPending') })
      return
    }
    acceptingKey = suggestion.key
    suggestionsError = null
    const { canonical, aliases: variants } = suggestion
    let failedVariant = variants[0] ?? canonical
    try {
      const manualNames = variants.filter((name) => hasName(manual?.names ?? [], name))
      if (manualNames.length > 0) {
        aliases = await getStore().entityAliases.list()
        for (const name of manualNames) {
          suggestionsError ??= manualConflict(name, canonical, aliases)
        }
        if (suggestionsError) return
      }
      for (const variant of variants) {
        failedVariant = variant
        await getStore().entityAliases.upsert({ alias: variant, canonical })
      }
      await refreshEntityAliases()
      delete manualVariants[suggestion.key]
      suggestions = suggestions.filter((item) => item !== suggestion.source)
      await load()
    } catch (acceptFailure) {
      suggestionsError = describeEntityAliasError(acceptFailure, failedVariant, canonical, t)
    } finally {
      acceptingKey = null
    }
  }

  /** Hides a suggestion for this session only (S6: rejected, never merged). */
  function dismissSuggestion(suggestion: VisibleSuggestion): void {
    dismissedKeys.add(suggestion.key)
    delete manualVariants[suggestion.key]
    suggestions = suggestions.filter((item) => item !== suggestion.source)
  }

  /**
   * Takes one name out of its suggestion for this session; saves nothing. A
   * manual name is just dropped: only detected ones are remembered as removed.
   */
  function removeName(suggestion: VisibleSuggestion, name: string): void {
    const { key, source } = suggestion
    const manual = manualVariants[key]
    if (manual && hasName(manual.names, name)) {
      const names = manual.names.filter((other) => !hasName([other], name))
      updateManual(suggestion, { names })
    }
    if (hasName([source.canonical, ...source.variants], name)) {
      removedKeys.add(normalizeEntityAliasKey(name))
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

    {#if suggestionsLoading}
      <p class="entity-aliases__note">{t('entityAliases.suggestions.loading')}</p>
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
                    disabled={acceptingKey !== null}
                  />
                {/snippet}
              </ToolbarMenu>
              <span class="entity-aliases__arrow" aria-hidden="true">←</span>
              {#each suggestion.aliases as name (name)}
                {const removeLabel = $derived(
                  t('entityAliases.suggestions.removeNameAria', {
                    name,
                    canonical: suggestion.canonical,
                  })
                )}
                <span class="entity-aliases__variant">
                  <span class="entity-aliases__alias" data-testid="entity-alias-suggestion-variant">
                    {name}
                  </span>
                  <IconButton
                    size="xs"
                    label={removeLabel}
                    title={removeLabel}
                    disabled={acceptingKey !== null}
                    onclick={() => removeName(suggestion, name)}
                  >
                    <ActionIcon name="close" size={12} />
                  </IconButton>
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
                disabled={acceptingKey !== null}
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
                disabled={acceptingKey !== null}
                onclick={() => dismissSuggestion(suggestion)}
              >
                <ActionIcon name="close" size={14} />
              </IconButton>
            </span>
            {#if acceptingKey === suggestion.key}
              <span class="entity-aliases__note" role="status">
                {t('entityAliases.suggestions.accepting')}
              </span>
            {/if}
            <form
              class="entity-aliases__manual"
              onsubmit={(event) => {
                event.preventDefault()
                addManualVariant(suggestion)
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
                  error={manualVariants[suggestion.key]?.error ?? undefined}
                  disabled={acceptingKey !== null}
                  bind:value={
                    () => manualVariants[suggestion.key]?.text ?? '',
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
                disabled={acceptingKey !== null}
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
