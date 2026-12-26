<script lang="ts" generics="T extends SuggestionRow">
  /**
   * The suggestions of every type in one list (T7 of
   * `odd/tasks/laboratory-navigation.md`, S5). Its type filter is its own: it
   * changes neither the saved aliases nor the type chosen above for the
   * reference names. A type that fails is named here and hides no other.
   * `details` draws a group, only while it is open.
   */
  import { Button, Card, Disclosure, Select, StatusBadge } from '@entropia/ui'
  import type { Snippet } from 'svelte'
  import type { AcronymCandidate } from '$lib/entity-acronym'
  import { matchLabel } from '$lib/entity-match-labels'
  import {
    joinFailures,
    joinSuggestions,
    type SuggestionRow,
    type SuggestionSource,
  } from '$lib/entity-suggestion-list'
  import { ENTITY_VIEW_KINDS, isTemporalKind, type EntityViewKind } from '$lib/entity-typed-ui'
  import { t } from '$lib/i18n'
  import EntityPagedList from './EntityPagedList.svelte'

  type Props = {
    /** One per type, in the order of the filter. */
    sources: readonly SuggestionSource<T>[]
    /** The chosen type, or every one. */
    chosen: 'all' | EntityViewKind
    /** Why the last change was refused. */
    error: string | null
    retryDisabled: boolean
    onretry: () => void
    isOpen: (row: T) => boolean
    setOpen: (row: T, open: boolean) => void
    details: Snippet<[T, number]>
  }

  let {
    sources,
    chosen = $bindable(),
    error,
    retryDisabled,
    onretry,
    isOpen,
    setOpen,
    details,
  }: Props = $props()

  const uid = $props.id()

  const label = $derived(t('entitySuggestions.kinds.label'))
  const options = $derived([
    { value: 'all', label: t('entityAliases.kinds.all') },
    ...ENTITY_VIEW_KINDS.map((kind) => ({ value: kind, label: t(`entityTyped.kind.${kind}`) })),
  ])
  const chosenLabel = $derived(options.find(({ value }) => value === chosen)?.label ?? '')

  const visible = $derived(sources.filter(({ kind }) => chosen === 'all' || kind === chosen))
  // The groups come together the first time, so none moves under the pointer.
  const pending = $derived(visible.some((source) => source.pending))
  const rows = $derived(pending ? [] : joinSuggestions(visible))
  const failures = $derived(joinFailures(visible))
  const notices = $derived(visible.flatMap((source) => source.notices))
  const emptyText = $derived(
    chosen === 'all'
      ? t('entitySuggestions.kinds.empty')
      : chosen === 'person'
        ? t('entityAliases.suggestions.empty')
        : t('entityTyped.suggestions.empty')
  )

  /** Only the proposals of an acronym bring one. */
  function hasAcronym(row: SuggestionRow): row is SuggestionRow & { acronym: AcronymCandidate } {
    return 'acronym' in row
  }

  function countLabel(noun: 'mentions' | 'variants', count: number): string {
    return t(`entityAliases.suggestions.${noun}.${count === 1 ? 'one' : 'other'}`, { count })
  }
</script>

<Card>
  <section aria-labelledby={`${uid}-title`}>
    <div class="suggestions__copy">
      <h2 id={`${uid}-title`}>{t('entityAliases.suggestions.title')}</h2>
      <p>{t('entityAliases.suggestions.description')}</p>
      {#if chosen !== 'all' && chosen !== 'person'}
        <p>{t(`entityTyped.suggestions.${isTemporalKind(chosen) ? 'temporal' : chosen}`)}</p>
      {/if}
    </div>

    <div>
      <Select
        size="sm"
        {label}
        aria-label={t('entitySuggestions.kinds.current', { label, kind: chosenLabel })}
        {options}
        bind:value={() => chosen, (next) => (chosen = next as typeof chosen)}
      />
    </div>

    {#if error}
      <p class="surface-message surface-message--error" role="alert">{error}</p>
    {/if}
    {#each failures as failure (failure.error)}
      <p class="surface-message surface-message--error" role="alert">
        {t('entitySuggestions.kinds.error', {
          kind: failure.kinds.map((kind) => t(`entityTyped.kind.${kind}`)).join(', '),
          error: failure.error,
        })}
      </p>
    {/each}
    {#each notices as { message, alert } (message)}
      {#if alert}
        <p class="surface-message surface-message--error" role="alert">{message}</p>
      {:else}
        <p role="status">{message}</p>
      {/if}
    {/each}
    {#if failures.length > 0 || notices.length > 0}
      <div>
        <Button variant="secondary" size="sm" disabled={retryDisabled} onclick={onretry}>
          {matchLabel('retry')}
        </Button>
      </div>
    {/if}

    {#if pending}
      <p>{t('entityAliases.suggestions.loading')}</p>
    {:else if rows.length === 0 && failures.length === 0}
      <p>{emptyText}</p>
    {/if}

    <!-- Hidden, not removed: a type without groups does not clear the search. -->
    <div hidden={rows.length === 0}>
      <EntityPagedList
        kind="suggestions"
        items={rows}
        resetKey={chosen}
        text={({ names }) => names.join(' ')}
        flagged={({ toReview }) => toReview > 0}
      >
        {#snippet children(page)}
          <ul>
            {#each page as row, index (row.key)}
              {const open = $derived(isOpen(row))}
              <li data-testid={`entity-alias-suggestion-${index}`}>
                <Disclosure variant="card" bind:open={() => open, (next) => setOpen(row, next)}>
                  {#snippet summary()}
                    <span class="suggestions__summary">
                      <span class="suggestions__names">
                        <span class="suggestions__name" data-testid="entity-suggestion-name">
                          {row.canonical}
                        </span>
                        <span class="suggestions__preview">{row.preview}</span>
                      </span>
                      <span class="suggestions__counts">
                        <StatusBadge data-testid="entity-suggestion-kind">
                          {t(`entityTyped.kind.${row.kind}`)}
                        </StatusBadge>
                        {#if hasAcronym(row)}
                          <StatusBadge variant="info">{t('entityAcronym.badge')}</StatusBadge>
                          <span>{t('entityAcronym.score', { score: row.acronym.score })}</span>
                        {/if}
                        {#if row.toReview > 0}
                          <StatusBadge variant="warning">
                            {t('entityAliases.suggestions.toReview', { count: row.toReview })}
                          </StatusBadge>
                        {/if}
                        <span>{countLabel('variants', row.variants)}</span>
                        <span>{countLabel('mentions', row.mentions)}</span>
                      </span>
                    </span>
                  {/snippet}
                  {#if open}
                    {@render details(row, index)}
                  {/if}
                </Disclosure>
              </li>
            {/each}
          </ul>
        {/snippet}
      </EntityPagedList>
    </div>
  </section>
</Card>

<style>
  section {
    display: flex;
    flex-direction: column;
    gap: var(--space-4);
    padding: var(--space-5);
    font-family: var(--font-ui);
  }

  .suggestions__copy {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
  }

  h2 {
    margin: 0;
    font-size: var(--font-size-lg);
    color: var(--color-text-primary);
  }

  p {
    margin: 0;
    overflow-wrap: anywhere;
  }

  p:not(.surface-message) {
    font-size: var(--font-size-sm);
    color: var(--color-text-secondary);
  }

  ul {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
    margin: 0;
    padding: 0;
    list-style: none;
  }

  /* Takes the width the header leaves without asking for more, so a long name
     wraps in place instead of dropping under the chevron. The counts sit beside
     the name, or under it when it is narrow. */
  .suggestions__summary {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-1) var(--space-3);
    inline-size: 0;
    min-inline-size: 100%;
    padding-block: var(--space-2);
  }

  .suggestions__names {
    flex: 1 1 14rem;
    min-width: 0;
  }

  .suggestions__name,
  .suggestions__preview {
    display: block;
  }

  .suggestions__name {
    color: var(--color-text-primary);
    font-weight: var(--font-weight-semibold);
    overflow-wrap: anywhere;
  }

  .suggestions__preview {
    overflow: hidden;
    color: var(--color-text-secondary);
    font-size: var(--font-size-xs);
    font-weight: var(--font-weight-normal);
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .suggestions__counts {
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
