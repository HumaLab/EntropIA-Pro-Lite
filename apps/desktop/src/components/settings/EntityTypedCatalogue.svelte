<script lang="ts">
  /** The bundled GeoNames places, to look them up; nothing here can be changed. */
  import { ActionIcon, IconButton, PageJump, SearchBar, Select } from '@entropia/ui'
  import type { GeoEntry } from '$lib/entity-geo'
  import { t } from '$lib/i18n'
  import { foldText } from '$lib/text-fold'

  let { entries }: { entries: readonly GeoEntry[] } = $props()

  const PAGE_SIZE = 10

  let query = $state('')
  let filter = $state('all')
  let wantedPage = $state(1)

  const list = $derived(t('entityTyped.catalogue.title'))
  const options = $derived([
    { value: 'all', label: t('entityAliases.list.filterAll') },
    { value: 'country', label: t('entityTyped.catalogue.countries') },
    { value: 'capital', label: t('entityTyped.catalogue.capitals') },
    { value: 'city', label: t('entityTyped.catalogue.cities') },
  ])
  const filterLabel = $derived(t('entityAliases.list.filter', { list }))
  const chosen = $derived(options.find(({ value }) => value === filter)?.label ?? '')

  const countries = $derived(
    new Map(entries.filter(({ kind }) => kind === 'country').map((entry) => [entry.country, entry]))
  )
  const KIND_ORDER = ['country', 'capital', 'city']
  const collator = new Intl.Collator('es')
  /** Sorted and folded once: there are thousands and the search runs per key. */
  const searchable = $derived(
    entries
      .slice()
      .sort(
        (a, b) =>
          KIND_ORDER.indexOf(a.kind) - KIND_ORDER.indexOf(b.kind) ||
          collator.compare(a.name, b.name)
      )
      .map((entry) => ({ entry, text: foldText([entry.name, ...entry.variants].join('\n')) }))
  )
  const matching = $derived.by(() => {
    const needle = foldText(query).trim()
    return searchable.filter(
      ({ entry, text }) => (filter === 'all' || entry.kind === filter) && text.includes(needle)
    )
  })
  const pageCount = $derived(Math.max(1, Math.ceil(matching.length / PAGE_SIZE)))
  const page = $derived(Math.min(wantedPage, pageCount))
  const start = $derived((page - 1) * PAGE_SIZE)
  const shown = $derived(matching.slice(start, start + PAGE_SIZE))

  function searchFor(next: string): void {
    query = next
    wantedPage = 1
  }

  /** What tells one homonym from another: a country and its capital, two cities. */
  function describe({ kind, country }: GeoEntry): string {
    const label = t(`entityTyped.catalogue.${kind}`)
    return kind === 'country' ? label : `${label} · ${countries.get(country)?.name ?? country}`
  }
</script>

<div class="typed-catalogue">
  <p>{t('entityTyped.catalogue.description')}</p>

  <div class="typed-catalogue__controls">
    <div class="typed-catalogue__search">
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
    <ul>
      {#each shown as { entry } (entry.id)}
        <li>
          <span class="typed-catalogue__name">{entry.name}</span>
          <span class="typed-catalogue__kind">{describe(entry)}</span>
          {#if entry.variants.length > 0}
            <span class="typed-catalogue__variants">{entry.variants.join(' · ')}</span>
          {/if}
        </li>
      {/each}
    </ul>
  {/if}

  <div class="typed-catalogue__footer">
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
      <nav aria-label={t('entityAliases.list.pages', { list })}>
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
  <p class="typed-catalogue__attribution">{t('entityTyped.catalogue.attribution')}</p>
</div>

<style>
  .typed-catalogue {
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
    min-width: 0;
    font-family: var(--font-ui);
    font-size: var(--font-size-sm);
    color: var(--color-text-secondary);
  }

  p {
    margin: 0;
  }

  .typed-catalogue__controls,
  .typed-catalogue__footer {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-2);
  }

  .typed-catalogue__search {
    flex: 1 1 12rem;
    min-width: 0;
  }

  /* As many columns as the window has room for. */
  ul {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(min(100%, 18rem), 1fr));
    gap: var(--space-2);
    margin: 0;
    padding: 0;
    list-style: none;
  }

  li {
    display: flex;
    flex-direction: column;
    min-width: 0;
    padding: var(--space-2);
    border: 1px solid var(--color-hairline);
    border-radius: var(--radius-control);
    background: var(--color-surface-raised);
    overflow-wrap: anywhere;
  }

  .typed-catalogue__name {
    color: var(--color-text-primary);
    font-weight: var(--font-weight-medium);
  }

  .typed-catalogue__kind,
  .typed-catalogue__variants,
  .typed-catalogue__footer p,
  .typed-catalogue__attribution {
    font-size: var(--font-size-xs);
  }

  /* A place can have dozens of names: the search still finds the ones cut. */
  .typed-catalogue__variants {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .typed-catalogue__footer {
    justify-content: space-between;
    font-variant-numeric: tabular-nums;
  }

  nav {
    display: inline-flex;
    align-items: center;
    gap: var(--space-1);
  }
</style>
