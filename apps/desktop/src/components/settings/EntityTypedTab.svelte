<script lang="ts">
  /**
   * Disambiguation of one type of entity that is not a person (T4 of
   * `odd/tasks/typed-entity-suggestions.md`, S1-S4). Unlike people there is no
   * score: a name fits a group or it does not. The reference names and the
   * discarded matches belong to this type; the aliases are the archive's only
   * list, shared by every type and by people.
   *
   * The parent mounts one of these per type (`{#key kind}`).
   */
  import { onMount } from 'svelte'
  import { SvelteSet } from 'svelte/reactivity'
  import { normalizeEntityAliasKey, type EntityAlias } from '@entropia/store'
  import {
    ActionIcon,
    Button,
    Card,
    ConfirmDialog,
    Disclosure,
    IconButton,
    StatusBadge,
  } from '@entropia/ui'
  import { getStore } from '$lib/db'
  import { describeEntityAliasError, refreshEntityAliases } from '$lib/entity-aliases'
  import type { AliasSuggestionValue, EntityAliasSuggestion } from '$lib/entity-alias-suggestions'
  import { excludeGroup, excludePair, type AuthorityState } from '$lib/entity-authorities'
  import type { GeoEntry } from '$lib/entity-geo'
  import { matchLabel } from '$lib/entity-match-labels'
  import { typedSuggestions, type TypedKind } from '$lib/entity-typed-match'
  import {
    checkTypedMerge,
    loadTypedState,
    loadTypedValues,
    updateTypedState,
  } from '$lib/entity-typed-store'
  import { createAliasGuard, isTemporalKind, messageOf } from '$lib/entity-typed-ui'
  import { t } from '$lib/i18n'
  import EntityAliasKindFilter from './EntityAliasKindFilter.svelte'
  import EntityAuthorityExclusions from './EntityAuthorityExclusions.svelte'
  import EntityPagedList from './EntityPagedList.svelte'
  import EntityTypedCatalogue from './EntityTypedCatalogue.svelte'
  import EntityTypedExamples from './EntityTypedExamples.svelte'
  import EntityTypedGroup from './EntityTypedGroup.svelte'
  import EntityTypedReferences from './EntityTypedReferences.svelte'

  let { kind }: { kind: TypedKind } = $props()

  const uid = $props.id()

  // Null until read. Suggestions need all of them, except a catalogue that failed.
  let aliases = $state.raw<EntityAlias[] | null>(null)
  let values = $state.raw<AliasSuggestionValue[] | null>(null)
  let catalogue = $state.raw<AuthorityState | null>(null)
  /** The array of the module itself: the matcher indexes it by identity. */
  let geo = $state.raw<readonly GeoEntry[] | null>(null)

  let aliasesError = $state<string | null>(null)
  let valuesError = $state<string | null>(null)
  let catalogueError = $state<string | null>(null)
  let geoError = $state<string | null>(null)

  let loading = $state(true)
  /** Why the last merge, discard or deletion was refused. */
  let suggestionsError = $state<string | null>(null)
  let deleteError = $state<string | null>(null)
  /** Canonical name of the group being merged. */
  let accepting = $state<string | null>(null)
  let discarding = $state(false)
  let pendingDelete = $state.raw<EntityAlias | null>(null)
  let deleting = $state(false)
  let catalogueOpen = $state(false)
  const openGroups = new SvelteSet<string>()

  const busy = $derived(accepting !== null || discarding || deleting)
  const guard = $derived(createAliasGuard(aliases ?? []))
  const groups = $derived(
    aliases && values && catalogue && (kind !== 'place' || geo || geoError)
      ? typedSuggestions({ kind, values, aliases, state: catalogue, geo: geo ?? undefined })
      : null
  )
  const sortedAliases = $derived(
    (aliases ?? [])
      .slice()
      .sort((a, b) => a.canonical.localeCompare(b.canonical) || a.alias.localeCompare(b.alias))
  )
  /** Names of this type an alias can lead to: the owner's and the catalogue's. */
  const referenceKeys = $derived(
    new Set(
      [...(catalogue?.authorities ?? []), ...(geo ?? [])].map(({ name }) =>
        normalizeEntityAliasKey(name)
      )
    )
  )

  /** Reads everything again, keeping what is on screen meanwhile. */
  async function load(): Promise<void> {
    loading = true
    await Promise.all([loadAliases(), loadValues(), loadCatalogue(), loadGeo()])
    loading = false
  }

  async function loadAliases(): Promise<void> {
    try {
      aliases = await getStore().entityAliases.list()
      aliasesError = null
    } catch (failure) {
      aliases = null
      aliasesError = t('entityAliases.loadError', { error: messageOf(failure) })
    }
  }

  async function loadValues(): Promise<void> {
    try {
      values = await loadTypedValues(kind)
      valuesError = null
    } catch (failure) {
      values = null
      valuesError = t('entityAliases.suggestions.loadError', { error: messageOf(failure) })
    }
  }

  /** Read once: from then on this holds what was last saved. */
  async function loadCatalogue(): Promise<void> {
    if (catalogue) return
    try {
      const stored = await loadTypedState(kind)
      catalogue ??= stored
      catalogueError = null
    } catch (failure) {
      catalogueError = matchLabel('stateError', { error: messageOf(failure) })
    }
  }

  async function loadGeo(): Promise<void> {
    if (kind !== 'place' || geo) return
    try {
      geo = (await import('$lib/entity-geo')).geoEntries()
      geoError = null
    } catch (failure) {
      geoError = t('entityTyped.catalogue.unavailable', { error: messageOf(failure) })
    }
  }

  async function apply(change: (state: AuthorityState) => AuthorityState): Promise<void> {
    catalogue = await updateTypedState(kind, change)
  }

  /**
   * Merges the given variants, checked again over what the archive holds now:
   * a name another type uses, or an alias created meanwhile, stops all of it.
   */
  async function accept(
    group: EntityAliasSuggestion,
    canonical: string,
    variants: string[]
  ): Promise<void> {
    if (busy) return
    accepting = group.canonical
    suggestionsError = null
    let current = variants[0] ?? canonical
    try {
      if (!(await checkTypedMerge(kind, [canonical, ...variants]))) {
        suggestionsError = matchLabel('crossType')
        return
      }
      const fresh = createAliasGuard(await getStore().entityAliases.list())
      suggestionsError = fresh.canonicalProblem(canonical)
      for (const name of variants) suggestionsError ??= fresh.variantProblem(name, canonical)
      if (suggestionsError) return
      for (const name of variants) {
        current = name
        if (fresh.isMerged(name, canonical)) continue
        await getStore().entityAliases.upsert({ alias: name, canonical })
      }
    } catch (failure) {
      suggestionsError = describeEntityAliasError(failure, current, canonical, t)
    } finally {
      // Also after a failure: some variants may have been saved, or have changed.
      await refreshEntityAliases()
      await load()
      accepting = null
    }
  }

  async function discard(change: (state: AuthorityState) => AuthorityState): Promise<void> {
    if (busy) return
    discarding = true
    suggestionsError = null
    try {
      await apply(change)
    } catch (failure) {
      suggestionsError = matchLabel('saveError', { error: messageOf(failure) })
    } finally {
      discarding = false
    }
  }

  function discardGroup({ canonical, variants }: EntityAliasSuggestion): Promise<void> {
    return discard((state) => excludeGroup(state, [canonical, ...variants]).state)
  }

  /** Against each other name of the group, so it cannot come back under another. */
  function discardName({ canonical, variants }: EntityAliasSuggestion, name: string) {
    const others = [canonical, ...variants].filter((other) => other !== name)
    return discard((state) => others.reduce((next, other) => excludePair(next, name, other), state))
  }

  async function confirmDelete(): Promise<void> {
    const row = pendingDelete
    if (!row || busy) return
    deleting = true
    deleteError = null
    try {
      await getStore().entityAliases.delete(row.id)
      await refreshEntityAliases()
      await load()
    } catch (failure) {
      deleteError = describeEntityAliasError(failure, row.alias, row.canonical, t)
    } finally {
      deleting = false
      pendingDelete = null
    }
  }

  function setOpen({ canonical }: EntityAliasSuggestion, open: boolean): void {
    if (open) openGroups.add(canonical)
    else openGroups.delete(canonical)
  }

  /** What the alias rows alone already rule out; other types are checked on opening. */
  function problemsOf({ canonical, variants }: EntityAliasSuggestion): number {
    const refused = variants.filter((name) => guard.variantProblem(name, canonical)).length
    return refused + (guard.canonicalProblem(canonical) ? 1 : 0)
  }

  function countLabel(noun: 'mentions' | 'variants', count: number): string {
    return t(`entityAliases.suggestions.${noun}.${count === 1 ? 'one' : 'other'}`, { count })
  }

  onMount(() => void load())
</script>

{#snippet failure(message: string | null)}
  {#if message}
    <p class="surface-message surface-message--error" role="alert">{message}</p>
  {/if}
{/snippet}

{#snippet retry()}
  <div>
    <Button variant="secondary" size="sm" disabled={busy || loading} onclick={() => void load()}>
      {matchLabel('retry')}
    </Button>
  </div>
{/snippet}

<div class="typed-tab">
  <div class="typed-tab__blocks">
    {#if isTemporalKind(kind)}
      <Disclosure variant="card" summary={t('entityTyped.examples.title')}>
        <EntityTypedExamples {kind} />
      </Disclosure>
    {:else if catalogue}
      <Disclosure variant="card" summary={t('entityAuthorities.title')}>
        <EntityTypedReferences authorities={catalogue.authorities} {apply} />
      </Disclosure>
    {/if}
    {#if kind === 'place'}
      <Disclosure
        variant="card"
        summary={t('entityTyped.catalogue.title')}
        bind:open={catalogueOpen}
      >
        {#if geo && catalogueOpen}
          <EntityTypedCatalogue entries={geo} />
        {:else if catalogueOpen}
          <p class="typed-tab__note">{geoError ?? t('entityTyped.catalogue.loading')}</p>
        {/if}
      </Disclosure>
    {/if}
  </div>

  <div class="typed-tab__lists">
    <Card>
      <section aria-labelledby={`${uid}-aliases`}>
        <h2 id={`${uid}-aliases`}>{t('entityAliases.title')}</h2>
        <p class="typed-tab__note">{t('entityTyped.aliases.global')}</p>

        {@render failure(deleteError)}
        {@render failure(aliasesError)}
        {#if aliasesError}
          {@render retry()}
        {/if}
        {#if !aliases}
          {#if loading}
            <p class="typed-tab__note">{t('entityAliases.loading')}</p>
          {/if}
        {:else if sortedAliases.length === 0}
          <p class="typed-tab__note">{t('entityAliases.empty')}</p>
        {:else}
          <EntityAliasKindFilter rows={sortedAliases}>
            {#snippet children(rows, type)}
              <EntityPagedList
                kind="aliases"
                items={rows}
                resetKey={type}
                text={({ alias, canonical }) => `${alias} ${canonical}`}
                flagged={({ canonical }) => referenceKeys.has(normalizeEntityAliasKey(canonical))}
              >
                {#snippet children(page)}
                  <ul>
                    {#each page as row (row.id)}
                      <li class="typed-tab__alias">
                        <span class="typed-tab__pair">
                          <span>{row.alias}</span>
                          <span aria-hidden="true">→</span>
                          <span class="typed-tab__canonical">{row.canonical}</span>
                        </span>
                        <IconButton
                          size="sm"
                          label={t('entityAliases.deleteAria', { alias: row.alias })}
                          title={t('entityAliases.deleteAria', { alias: row.alias })}
                          disabled={busy}
                          onclick={() => (pendingDelete = row)}
                        >
                          <ActionIcon name="delete" size={14} />
                        </IconButton>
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
      <section aria-labelledby={`${uid}-suggestions`}>
        <h2 id={`${uid}-suggestions`}>{t('entityAliases.suggestions.title')}</h2>
        <p class="typed-tab__note">
          {t(`entityTyped.suggestions.${isTemporalKind(kind) ? 'temporal' : kind}`)}
        </p>

        {@render failure(suggestionsError)}
        {@render failure(valuesError)}
        {@render failure(catalogueError)}
        {#if geoError}
          <p class="typed-tab__note" role="status">{geoError}</p>
        {/if}
        {#if valuesError || catalogueError || geoError}
          {@render retry()}
        {/if}

        {#if !groups}
          {#if loading}
            <p class="typed-tab__note">{t('entityAliases.suggestions.loading')}</p>
          {/if}
        {:else if groups.length === 0}
          <p class="typed-tab__note">{t('entityTyped.suggestions.empty')}</p>
        {:else}
          <EntityPagedList
            kind="suggestions"
            items={groups}
            text={({ canonical, variants }) => [canonical, ...variants].join(' ')}
            flagged={(group) => problemsOf(group) > 0}
          >
            {#snippet children(page)}
              <ul class="typed-tab__groups">
                {#each page as group (group.canonical)}
                  {const open = $derived(openGroups.has(group.canonical))}
                  {const problems = $derived(problemsOf(group))}
                  <li>
                    <Disclosure
                      variant="card"
                      bind:open={() => open, (next) => setOpen(group, next)}
                    >
                      {#snippet summary()}
                        <span class="typed-tab__summary">
                          <span class="typed-tab__names">
                            <span class="typed-tab__name">{group.canonical}</span>
                            <span class="typed-tab__preview">{group.variants.join(' · ')}</span>
                          </span>
                          <span class="typed-tab__counts">
                            {#if problems > 0}
                              <StatusBadge variant="warning">
                                {t('entityAliases.suggestions.toReview', { count: problems })}
                              </StatusBadge>
                            {/if}
                            <span>{countLabel('variants', group.variants.length)}</span>
                            <span>{countLabel('mentions', group.totalMentions)}</span>
                          </span>
                        </span>
                      {/snippet}
                      {#if open}
                        <EntityTypedGroup
                          {kind}
                          {group}
                          {guard}
                          {busy}
                          accepting={accepting === group.canonical}
                          onaccept={(canonical, variants) =>
                            void accept(group, canonical, variants)}
                          ondiscard={() => void discardGroup(group)}
                          ondiscardname={(name) => void discardName(group, name)}
                        />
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

  {#if catalogue}
    <EntityAuthorityExclusions exclusions={catalogue.exclusions} {apply} />
  {/if}
</div>

{#if pendingDelete}
  <ConfirmDialog
    title={t('entityAliases.deleteTitle')}
    titleId={`${uid}-delete-title`}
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
  .typed-tab,
  .typed-tab__lists {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: var(--space-4);
    font-family: var(--font-ui);
  }

  .typed-tab__blocks {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
    min-width: 0;
  }

  /* Side by side when each block keeps a readable width, stacked otherwise. */
  .typed-tab__lists {
    grid-template-columns: repeat(auto-fit, minmax(min(100%, 26rem), 1fr));
    align-items: start;
  }

  section {
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
    padding: var(--space-5);
  }

  h2 {
    margin: 0;
    font-size: var(--font-size-lg);
    color: var(--color-text-primary);
  }

  .typed-tab__note {
    margin: 0;
    font-size: var(--font-size-sm);
    color: var(--color-text-secondary);
    overflow-wrap: anywhere;
  }

  ul {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .typed-tab__groups {
    gap: var(--space-2);
  }

  .typed-tab__alias {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-2);
    padding: var(--space-1) var(--space-2);
    border: 1px solid var(--color-hairline);
    border-radius: var(--radius-control);
    background: var(--color-surface-raised);
  }

  .typed-tab__pair {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 0 var(--space-2);
    min-width: 0;
    font-size: var(--font-size-sm);
    color: var(--color-text-secondary);
    overflow-wrap: anywhere;
  }

  .typed-tab__canonical {
    font-weight: var(--font-weight-medium);
    color: var(--color-text-primary);
  }

  /* Takes the width the header leaves without asking for more, so a long name
     wraps in place instead of dropping under the chevron. */
  .typed-tab__summary {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-1) var(--space-3);
    inline-size: 0;
    min-inline-size: 100%;
    padding-block: var(--space-2);
  }

  .typed-tab__names {
    flex: 1 1 14rem;
    min-width: 0;
  }

  .typed-tab__name,
  .typed-tab__preview {
    display: block;
  }

  .typed-tab__name {
    color: var(--color-text-primary);
    font-weight: var(--font-weight-semibold);
    overflow-wrap: anywhere;
  }

  .typed-tab__preview {
    overflow: hidden;
    color: var(--color-text-secondary);
    font-size: var(--font-size-xs);
    font-weight: var(--font-weight-normal);
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .typed-tab__counts {
    display: inline-flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-1) var(--space-3);
    color: var(--color-text-secondary);
    font-size: var(--font-size-xs);
    font-weight: var(--font-weight-normal);
    font-variant-numeric: tabular-nums;
  }
</style>
