<script module lang="ts">
  /** The search and the library of the last visit, for this run of the app only. */
  let remembered: {
    query: string
    selected: { libraryType: 'user' | 'group'; libraryId: string } | null
  } = { query: '', selected: null }

  export function resetRememberedBibliotecaSearch(): void {
    remembered = { query: '', selected: null }
  }
</script>

<script lang="ts">
  import { onMount, untrack } from 'svelte'
  import { locale, t } from '$lib/i18n'
  import { getNavigation } from '$lib/pane-context'
  import { workspace } from '$lib/workspace'
  import { bibliographySearchWorks } from '$lib/bibliography-search'
  import {
    bibliographyListLibraries,
    bibliographyListWorks,
    readBibliotecaSort,
    writeBibliotecaSort,
    type BibliotecaSort,
    type BibliographyLibrary,
    type BibliographyWorkRow,
  } from '$lib/bibliography-library'
  import {
    BIBLIOTECA_PAGE_SIZE,
    BIBLIOTECA_SENTINEL_ROOT_MARGIN,
    appendBibliotecaWorks,
    hasMoreBibliotecaWorks,
  } from '$lib/biblioteca-pagination'
  import { workLine } from '$lib/rag-scope'
  import {
    ActionIcon,
    Button,
    SearchBar,
    SelectTrigger,
    ToolbarMenu,
    type ToolbarMenuItem,
  } from '@entropia/ui'
  import BibliographyReprocessDialog from '../components/BibliographyReprocessDialog.svelte'

  /**
   * Biblioteca (P2): the works of the synced Zotero libraries, as a paged
   * list of rows in the Colecciones manner — one row per work, a search over
   * title/author/meaning at the top, and a library picker when more than one
   * library is synced. Opening a row pushes the work view. Read-only: this
   * view only ever lists, never imports or edits.
   */

  const navigation = getNavigation()
  const currentLocale = locale

  /**
   * Progressive loading (ENT-003): the list grows block by block as the
   * sentinel below it scrolls into view, the way the image collections
   * fetch their next page before the viewport arrives. Every block comes
   * from the catalog — search and order run server-side over the whole
   * library, never as a filter over the loaded rows — and appending never
   * moves the scroll position. A Zotero sync only changes what the next
   * block (or a scope change) reads: rows are deduplicated by their stable
   * id and the total is recounted on every block.
   */

  type LibraryRef = { libraryType: 'user' | 'group'; libraryId: string }

  /** One rendered row, whichever leg produced it (browse or search). */
  type DisplayRow = {
    itemId: string
    itemKey: string
    libraryRowId: string
    title: string
    authors: string
    year: number | null
    libraryName: string
  }

  let libraries = $state<BibliographyLibrary[]>([])
  let selected = $state<LibraryRef | null>(remembered.selected)
  let noLibraries = $state(false)
  let works = $state<BibliographyWorkRow[]>([])
  let total = $state(0)
  let loading = $state(true)
  let loadingMore = $state(false)
  let loadError = $state(false)
  /** A block that failed while earlier blocks stay on screen; the retry
      resumes from the same offset instead of skipping it. */
  let pageError = $state(false)
  /** Every fresh scope (library, order, search) moves this forward so a
      block that arrives late cannot append rows nobody asked for. */
  let requestSeq = 0
  let sentinelEl: HTMLDivElement | undefined = $state()
  let ioAvailable = $state(typeof IntersectionObserver !== 'undefined')
  let query = $state(remembered.query)
  let searchHits = $state<DisplayRow[] | null>(null)
  let searchFailed = $state(false)
  let libraryMenuOpen = $state(false)
  /** The remembered listing order, like other view preferences. */
  let sort = $state<BibliotecaSort>(readBibliotecaSort())
  let sortMenuOpen = $state(false)
  /** The owner's text reprocess dialog (plan-texto-nativo-parte-b 2.5). */
  let reprocessOpen = $state(false)

  const rows = $derived(searchHits ?? works)
  const countsLabel = $derived.by(() => {
    $currentLocale
    const count = searchHits === null ? total : rows.length
    return count === 1
      ? t('biblioteca.worksCount.one', { count })
      : t('biblioteca.worksCount.other', { count })
  })
  const heading = $derived.by(() => {
    $currentLocale
    const picked = selected
    if (!picked) return t('biblioteca.libraryAll')
    return (
      libraries.find(
        (library) =>
          library.libraryType === picked.libraryType && library.libraryId === picked.libraryId
      )?.name ?? t('biblioteca.libraryAll')
    )
  })
  const showSentinel = $derived(
    ioAvailable &&
      searchHits === null &&
      !loading &&
      !loadError &&
      hasMoreBibliotecaWorks(works.length, total)
  )
  const showFallbackMore = $derived(
    !ioAvailable &&
      searchHits === null &&
      !loading &&
      !loadError &&
      hasMoreBibliotecaWorks(works.length, total)
  )
  const libraryItems = $derived<ToolbarMenuItem[]>([
    {
      kind: 'radio',
      id: 'all',
      label: $currentLocale && t('biblioteca.libraryAll'),
      checked: selected === null,
      onselect: () => chooseLibrary(null),
    },
    ...libraries.map((library) => {
      const ref: LibraryRef = {
        libraryType: library.libraryType,
        libraryId: library.libraryId,
      }
      return {
        kind: 'radio' as const,
        id: `${library.libraryType}/${library.libraryId}`,
        label: library.name,
        checked: selected?.libraryType === ref.libraryType && selected?.libraryId === ref.libraryId,
        onselect: () => chooseLibrary(ref),
      }
    }),
  ])

  const sortLabel = $derived.by(() => {
    $currentLocale
    return sort === 'recent' ? t('biblioteca.sortRecent') : t('biblioteca.sortTitle')
  })
  const sortItems = $derived<ToolbarMenuItem[]>([
    {
      kind: 'radio',
      id: 'title',
      label: $currentLocale && t('biblioteca.sortTitle'),
      checked: sort === 'title',
      onselect: () => chooseSort('title'),
    },
    {
      kind: 'radio',
      id: 'recent',
      label: $currentLocale && t('biblioteca.sortRecent'),
      checked: sort === 'recent',
      onselect: () => chooseSort('recent'),
    },
  ])

  async function loadPage(reset: boolean): Promise<void> {
    if (reset) {
      requestSeq += 1
      loading = true
      loadingMore = false
      loadError = false
      pageError = false
    } else {
      // One block at a time: the sentinel stays visible while its block is
      // in flight, and a fast scroll would otherwise request the same rows
      // twice. The retry clears `pageError` before calling back here.
      if (loading || loadingMore || loadError || pageError || searchHits !== null) return
      if (!hasMoreBibliotecaWorks(works.length, total)) return
      loadingMore = true
      pageError = false
    }
    const seq = requestSeq
    const offset = reset ? 0 : works.length
    try {
      const page = await bibliographyListWorks({
        library: selected,
        sort,
        offset,
        limit: BIBLIOTECA_PAGE_SIZE,
      })
      if (seq !== requestSeq) return
      works = reset ? page.works : appendBibliotecaWorks(works, page.works)
      total = page.total
    } catch {
      if (seq !== requestSeq) return
      if (reset) {
        works = []
        total = 0
        loadError = true
      } else {
        // The loaded rows survive: the retry resumes from this same offset.
        pageError = true
      }
    } finally {
      if (seq === requestSeq) {
        loading = false
        loadingMore = false
      }
    }
  }

  /** The continuation retry: same block, not the next one. */
  function retryContinuation(): void {
    pageError = false
    void loadPage(false)
  }

  async function bootstrap(): Promise<void> {
    try {
      libraries = await bibliographyListLibraries()
      if (libraries.length === 0) {
        noLibraries = true
        loading = false
        return
      }
    } catch {
      loadError = true
      loading = false
      return
    }
    // A library removed meanwhile cannot stay chosen.
    if (
      selected &&
      !libraries.some(
        (library) =>
          library.libraryType === selected?.libraryType && library.libraryId === selected?.libraryId
      )
    ) {
      selected = null
    }
    await loadPage(true)
    if (query.trim()) await runSearch(query)
  }

  onMount(() => {
    void bootstrap()
  })

  // Opening a work unmounts this view; coming back finds the same search.
  $effect(() => {
    remembered = { query, selected }
  })

  function chooseLibrary(ref: LibraryRef | null): void {
    libraryMenuOpen = false
    if (selected?.libraryType === ref?.libraryType && selected?.libraryId === ref?.libraryId) {
      return
    }
    selected = ref
    // A scope change starts the list over: a search of the old scope would
    // answer a question nobody asked any more.
    query = ''
    searchHits = null
    searchFailed = false
    void loadPage(true)
  }

  /**
   * Choosing an order is a new listing, not a reshuffle of the rows on
   * screen: the list reloads from the start and the search box is remounted
   * (the {#key} below) so it cannot show words the listing no longer
   * answers. The choice is remembered like other view preferences.
   */
  function chooseSort(next: BibliotecaSort): void {
    sortMenuOpen = false
    if (sort === next) return
    sort = next
    writeBibliotecaSort(next)
    query = ''
    searchHits = null
    searchFailed = false
    void loadPage(true)
  }

  async function runSearch(text: string): Promise<void> {
    const trimmed = text.trim()
    // A new search (or clearing it) cancels whatever the list was doing:
    // a late browse block must not append under the hits, nor a late
    // search under the cleared list.
    requestSeq += 1
    const seq = requestSeq
    loadingMore = false
    pageError = false
    if (!trimmed) {
      searchHits = null
      searchFailed = false
      return
    }
    searchFailed = false
    try {
      const answer = await bibliographySearchWorks(trimmed, {
        topK: 50,
        ...(selected ? { zoteroLibrary: selected } : {}),
      })
      if (seq !== requestSeq) return
      searchHits = answer.hits.map((hit) => ({
        itemId: hit.itemId,
        itemKey: hit.itemKey,
        libraryRowId: hit.libraryId,
        title: hit.title,
        authors: hit.authors,
        year: hit.year,
        libraryName: hit.libraryName,
      }))
    } catch {
      if (seq !== requestSeq) return
      searchHits = null
      searchFailed = true
    }
  }

  function clearSearch(): void {
    query = ''
    searchHits = null
    searchFailed = false
  }

  // The sentinel below the rows asks for the next block shortly before it
  // becomes visible (rootMargin), so a steady scroll never waits on the
  // network. Re-observe whenever the sentinel element itself changes: a
  // finished list unmounts it, and the next scope mounts a new one.
  $effect(() => {
    const target = sentinelEl
    if (!target || typeof IntersectionObserver === 'undefined') {
      ioAvailable = typeof IntersectionObserver !== 'undefined'
      return
    }
    ioAvailable = true
    const observer = new IntersectionObserver(
      (entries) => {
        for (const entry of entries) {
          if (entry.isIntersecting) void loadPage(false)
        }
      },
      { rootMargin: BIBLIOTECA_SENTINEL_ROOT_MARGIN, threshold: 0 }
    )
    observer.observe(target)
    return () => observer.disconnect()
  })

  function openWork(row: DisplayRow): void {
    navigation.navigate({
      name: 'bibliography-work',
      libraryRowId: row.libraryRowId,
      itemId: row.itemId,
      itemKey: row.itemKey,
      title: row.title,
    })
  }
</script>

<div class="biblioteca page-shell">
  <section class="page-header">
    <div class="page-header__content">
      <span class="page-header__eyebrow">{$currentLocale && t('biblioteca.eyebrow')}</span>
      <h1>{heading}</h1>
      <p>{$currentLocale && t('biblioteca.subtitle')}</p>
    </div>
    {#if !noLibraries}
      <div class="page-toolbar biblioteca__toolbar">
        <!-- Uncontrolled on purpose: echoing `value` back into SearchBar
             resets its debounce timer and the search would never fire. The
             scope key remounts it when the library or the order changes, so
             the box and the listing can never disagree. -->
        {#key `${selected ? `${selected.libraryType}/${selected.libraryId}` : 'all'}:${sort}`}
          <SearchBar
            value={untrack(() => query)}
            placeholder={$currentLocale && t('biblioteca.searchPlaceholder')}
            ariaLabel={$currentLocale && t('biblioteca.searchLabel')}
            clearAriaLabel={$currentLocale && t('biblioteca.searchClear')}
            onvaluechange={(next) => {
              query = next
            }}
            onsearch={(next) => void runSearch(next)}
            onclear={clearSearch}
          />
        {/key}
        {#if libraries.length > 1}
          <div class="biblioteca__menu">
            <ToolbarMenu
              label={$currentLocale && t('biblioteca.libraryMenu')}
              items={libraryItems}
              bind:open={libraryMenuOpen}
            >
              {#snippet trigger(props, { open })}
                <SelectTrigger
                  {...props}
                  {open}
                  size="md"
                  label={heading}
                  aria-label={$currentLocale && t('biblioteca.libraryMenu')}
                />
              {/snippet}
            </ToolbarMenu>
          </div>
        {/if}
        <!-- The order menu wears the library menu's own trigger: the two
             menus of one toolbar stay visually one control family. -->
        <div class="biblioteca__menu">
          <ToolbarMenu
            label={$currentLocale && t('biblioteca.sortMenu')}
            items={sortItems}
            bind:open={sortMenuOpen}
          >
            {#snippet trigger(props, { open })}
              <SelectTrigger
                {...props}
                {open}
                size="md"
                label={sortLabel}
                aria-label={$currentLocale && t('biblioteca.sortMenu')}
              />
            {/snippet}
          </ToolbarMenu>
        </div>
        <Button variant="secondary" onclick={() => (reprocessOpen = true)}>
          <ActionIcon name="refresh" size={16} />
          {$currentLocale && t('bibliography.reprocess.action')}
        </Button>
      </div>
    {/if}
  </section>

  {#if loadError}
    <p class="surface-message surface-message--error">{$currentLocale && t('biblioteca.error')}</p>
    <div class="biblioteca__retry">
      <Button variant="secondary" size="sm" onclick={() => void bootstrap()}>
        {$currentLocale && t('biblioteca.retry')}
      </Button>
    </div>
  {:else if searchFailed}
    <p class="surface-message surface-message--error">{$currentLocale && t('biblioteca.error')}</p>
  {:else if noLibraries}
    <div class="surface-message surface-message--center empty">
      <p>{$currentLocale && t('biblioteca.empty')}</p>
      <p class="biblioteca__hint">{$currentLocale && t('biblioteca.emptyHint')}</p>
      <Button
        variant="secondary"
        size="sm"
        onclick={() => workspace.navigateActive({ name: 'writing' })}
      >
        {$currentLocale && t('biblioteca.emptyAction')}
      </Button>
    </div>
  {:else if loading}
    <p class="surface-message surface-message--center">
      {$currentLocale && t('biblioteca.loading')}
    </p>
  {:else if rows.length === 0}
    <div class="surface-message surface-message--center empty">
      <p>
        {$currentLocale &&
          (searchHits !== null ? t('biblioteca.emptySearch', { query }) : t('biblioteca.empty'))}
      </p>
    </div>
  {:else}
    <ul class="biblioteca__rows" aria-label={$currentLocale && t('biblioteca.gridAria')}>
      {#each rows as row (row.itemId)}
        <li class="biblioteca__row-item">
          <button type="button" class="biblioteca__row" onclick={() => openWork(row)}>
            <span class="biblioteca__row-title">{row.title}</span>
            <span class="biblioteca__row-meta">{workLine(row)}</span>
            <span class="biblioteca__row-chip">{row.libraryName}</span>
          </button>
        </li>
      {/each}
    </ul>
    <p class="biblioteca__counts">{$currentLocale && countsLabel}</p>
    {#if showSentinel}
      <div
        bind:this={sentinelEl}
        class="biblioteca__sentinel"
        data-testid="biblioteca-sentinel"
        aria-hidden="true"
      ></div>
    {/if}
    {#if showFallbackMore}
      <!-- Only where IntersectionObserver is missing entirely: the sentinel
           above can never fire there, so the manual block stays available. -->
      <div class="page-continuation">
        <Button
          variant="secondary"
          size="sm"
          loading={loadingMore}
          onclick={() => void loadPage(false)}
        >
          {$currentLocale && t('biblioteca.loadMore')}
        </Button>
      </div>
    {/if}
    {#if pageError}
      <div class="page-continuation page-continuation--error" role="alert">
        <p class="biblioteca__page-error">{$currentLocale && t('biblioteca.error')}</p>
        <Button
          variant="secondary"
          size="sm"
          data-testid="biblioteca-page-retry"
          onclick={retryContinuation}
        >
          {$currentLocale && t('biblioteca.retry')}
        </Button>
      </div>
    {/if}
    {#if loadingMore}
      <p class="page-continuation">{$currentLocale && t('biblioteca.loadingMore')}</p>
    {/if}
  {/if}

  {#if reprocessOpen}
    <BibliographyReprocessDialog mode="library" onclose={() => (reprocessOpen = false)} />
  {/if}
</div>

<style>
  .biblioteca {
    display: flex;
    flex-direction: column;
    gap: var(--space-4);
  }

  .biblioteca__toolbar {
    display: flex;
    align-items: center;
    gap: var(--space-2);
  }

  /* Caps a long library name; the trigger ellipsizes inside it. */
  .biblioteca__menu {
    flex: none;
    max-width: 260px;
  }

  /* Rows carry the item-card surface (Colecciones' card language) as a
     horizontal list: one title, one reading line, one library chip. */
  .biblioteca__rows {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .biblioteca__row {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto;
    grid-template-areas:
      'title chip'
      'meta chip';
    align-items: center;
    gap: var(--space-1) var(--space-3);
    width: 100%;
    padding: var(--space-3) var(--space-4);
    border: 1px solid var(--color-hairline);
    border-radius: var(--radius-surface);
    background: var(--color-surface);
    color: var(--color-text-primary);
    font-family: var(--font-ui);
    text-align: left;
    cursor: pointer;
    transition:
      border-color var(--transition-smooth),
      box-shadow var(--transition-smooth);
  }

  .biblioteca__row:hover {
    border-color: color-mix(in srgb, var(--color-accent) 26%, var(--color-border-strong));
    box-shadow: var(--shadow-surface);
  }

  .biblioteca__row:focus-visible {
    border-color: color-mix(in srgb, var(--color-accent) 26%, var(--color-border-strong));
  }

  .biblioteca__row:focus-visible {
    outline: none;
    box-shadow: var(--shadow-surface), var(--focus-ring);
  }

  .biblioteca__row-title {
    grid-area: title;
    overflow: hidden;
    font-size: var(--font-size-md);
    font-weight: var(--font-weight-medium);
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .biblioteca__row-meta {
    grid-area: meta;
    overflow: hidden;
    color: var(--color-text-secondary);
    font-size: var(--font-size-xs);
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .biblioteca__row-chip {
    grid-area: chip;
    padding: var(--space-1) var(--space-2);
    border: 1px solid var(--color-hairline);
    border-radius: var(--radius-control);
    background: color-mix(in srgb, var(--color-surface-glass) 88%, transparent);
    color: var(--color-text-secondary);
    font-size: var(--font-size-2xs);
    white-space: nowrap;
  }

  .biblioteca__counts {
    margin: 0;
    color: var(--color-text-secondary);
    font-size: var(--font-size-xs);
    text-align: center;
  }

  /* The progressive-loading trigger: a zero-height marker is never
     guaranteed an intersection, so it keeps a token height. */
  .biblioteca__sentinel {
    min-height: 1px;
  }

  .biblioteca__page-error {
    margin: 0;
    color: inherit;
  }

  .biblioteca__hint {
    color: var(--color-text-secondary);
    font-size: var(--font-size-sm);
  }

  .biblioteca__retry {
    display: flex;
    justify-content: center;
    padding-bottom: var(--space-4);
  }
</style>
