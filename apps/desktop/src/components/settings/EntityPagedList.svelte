<script lang="ts" generics="T">
  /**
   * Search, one filter and pages of ten over a list of the disambiguation tab.
   * The caller draws the records: `children` receives the ones to show.
   */
  import { ActionIcon, IconButton, PageJump, SearchBar, Select } from '@entropia/ui'
  import type { Snippet } from 'svelte'
  import { t } from '$lib/i18n'
  import { foldText } from '$lib/text-fold'

  type Props = {
    /** Names the controls and the filter, so the lists can share a screen. */
    kind: 'aliases' | 'suggestions' | 'exclusions'
    items: readonly T[]
    /** Everything the search looks into. */
    text: (item: T) => string
    /**
     * What the filter splits by: an alias whose canonical name is a reference
     * name, a suggestion with doubts, a group (against a pair) of exclusions.
     */
    flagged: (item: T) => boolean
    /** The list goes back to its first page when this changes; search and filter stay. */
    resetKey?: string
    children: Snippet<[T[]]>
  }

  let { kind, items, text, flagged, resetKey, children }: Props = $props()

  const PAGE_SIZE = 10
  const TITLES = {
    aliases: 'entityAliases.title',
    suggestions: 'entityAliases.suggestions.title',
    exclusions: 'entityAuthorities.exclusions.title',
  } as const

  let query = $state('')
  let filter = $state('all')
  /** Compared by value, so other props changing with the same key reset nothing. */
  const pageKey = $derived(resetKey)
  /** Set by hand; a new key puts it back to 1. */
  let wantedPage = $derived.by(() => {
    void pageKey
    return 1
  })

  const list = $derived(t(TITLES[kind]))
  const options = $derived([
    { value: 'all', label: t('entityAliases.list.filterAll') },
    { value: 'flagged', label: t(`entityAliases.list.${kind}.flagged`) },
    { value: 'unflagged', label: t(`entityAliases.list.${kind}.unflagged`) },
  ])
  const filterLabel = $derived(t('entityAliases.list.filter', { list }))
  const chosen = $derived(options.find(({ value }) => value === filter)?.label ?? '')

  // Keep the exact phrase search lazy: no row text until the first nonempty query.
  const filtered = $derived(
    filter === 'all' ? items : items.filter((item) => flagged(item) === (filter === 'flagged'))
  )
  const folded = $derived(filtered.map((item) => foldText(text(item))))
  const needle = $derived(foldText(query).trim())
  const matching = $derived(
    needle ? filtered.filter((_, index) => folded[index]!.includes(needle)) : filtered
  )
  const pageCount = $derived(Math.max(1, Math.ceil(matching.length / PAGE_SIZE)))
  // Records can go away under the page on screen: it is always one that exists.
  const page = $derived(Math.min(wantedPage, pageCount))
  const start = $derived((page - 1) * PAGE_SIZE)
  const shown = $derived(matching.slice(start, start + PAGE_SIZE))

  function searchFor(next: string): void {
    query = next
    wantedPage = 1
  }
</script>

<div class="paged-list">
  <div class="paged-list__controls">
    <div class="paged-list__search">
      <SearchBar
        size="sm"
        value={query}
        emitSearch={false}
        autocomplete="off"
        spellcheck={false}
        ariaLabel={t('entityAliases.list.search', { list })}
        placeholder={t('entityAliases.list.search', { list })}
        clearAriaLabel={t('entityAliases.list.clear', { list })}
        onvaluechange={searchFor}
        onclear={() => searchFor('')}
      />
    </div>
    <Select
      size="sm"
      label={filterLabel}
      aria-label={`${filterLabel}: ${chosen}`}
      {options}
      bind:value={filter}
      onchange={() => (wantedPage = 1)}
    />
  </div>

  {#if shown.length > 0}
    {@render children(shown)}
  {/if}

  <div class="paged-list__footer">
    <p role="status">
      {matching.length === 0
        ? t('entityAliases.list.noResults')
        : t('entityAliases.list.range', {
            from: start + 1,
            to: start + shown.length,
            total: matching.length,
          })}
    </p>
    {#if pageCount > 1}
      <nav class="paged-list__pager" aria-label={t('entityAliases.list.pages', { list })}>
        <IconButton
          size="sm"
          label={t('entityAliases.list.previous', { list })}
          title={t('entityAliases.list.previous', { list })}
          disabled={page === 1}
          onclick={() => (wantedPage = page - 1)}
        >
          <ActionIcon name="chevron-left" size={14} />
        </IconButton>
        <PageJump
          {page}
          total={pageCount}
          label={t('entityAliases.list.page', { list })}
          onNavigate={(next) => (wantedPage = next)}
        />
        <IconButton
          size="sm"
          label={t('entityAliases.list.next', { list })}
          title={t('entityAliases.list.next', { list })}
          disabled={page === pageCount}
          onclick={() => (wantedPage = page + 1)}
        >
          <ActionIcon name="chevron-right" size={14} />
        </IconButton>
      </nav>
    {/if}
  </div>
</div>

<style>
  .paged-list {
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
    min-width: 0;
    font-family: var(--font-ui);
  }

  .paged-list__controls,
  .paged-list__footer {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-2);
    min-width: 0;
  }

  .paged-list__footer {
    justify-content: space-between;
  }

  .paged-list__search {
    flex: 1 1 12rem;
    min-width: 0;
  }

  p {
    margin: 0;
    font-size: var(--font-size-xs);
    font-variant-numeric: tabular-nums;
    color: var(--color-text-secondary);
    overflow-wrap: anywhere;
  }

  .paged-list__pager {
    display: inline-flex;
    align-items: center;
    gap: var(--space-1);
  }
</style>
