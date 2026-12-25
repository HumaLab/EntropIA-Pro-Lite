<script lang="ts">
  import { Dialog, scrollOptionIntoView, SearchBar } from '@entropia/ui'
  import { locale, t } from '$lib/i18n'
  import {
    buildPaletteActions,
    OPEN_PALETTE_EVENT,
    type PaletteAction,
    type PaletteAvailability,
    type PaletteContext,
  } from '$lib/command-palette/registry'
  import { rankPaletteItems } from '$lib/command-palette/ranking'
  import { loadPaletteRecents, recordPaletteRecent } from '$lib/command-palette/recents'
  import { searchCatalogDocuments, type CatalogDocumentHit } from '$lib/top-bar-search'

  // The documents leg mirrors TopBar's search discipline — same command, same
  // stale-request discard — with the shorter debounce the plan proposes for
  // a costlier search (actions themselves stay instant, un-debounced).
  const DOCUMENTS_DEBOUNCE_MS = 150
  const DOCUMENTS_LIMIT = 8

  type ActionRow = { kind: 'action'; action: PaletteAction; availability: PaletteAvailability }
  type DocumentRow = { kind: 'document'; hit: CatalogDocumentHit }
  type Row = ActionRow | DocumentRow

  interface Section {
    key: string
    title: string
    rows: Row[]
  }

  const currentLocale = locale
  const translate = (key: string, params?: Record<string, string | number>) =>
    t(key as never, params)

  let query = $state('')
  let docResults = $state<CatalogDocumentHit[]>([])
  let docError = $state('')
  let searchingDocs = $state(false)
  let searchRequestId = 0
  let debounceTimer: ReturnType<typeof setTimeout> | null = null
  let activeIndex = $state(0)
  // Frozen while open: the recents at open time and the catalogue in registry
  // order. Ranking and visibility derive from these, never from live state.
  let openRecents = $state<string[]>([])
  let catalogue = $state<PaletteAction[]>([])

  const listboxId = 'command-palette-listbox'

  function resetState() {
    query = ''
    docResults = []
    docError = ''
    searchingDocs = false
    searchRequestId += 1
    activeIndex = 0
    if (debounceTimer) {
      clearTimeout(debounceTimer)
      debounceTimer = null
    }
  }

  // Open state is local: both open paths (the Ctrl/Cmd+K shortcut and the
  // TopBar button) dispatch OPEN_PALETTE_EVENT with the captured context in
  // `detail`, and this listener freezes it. Nothing here re-reads "current"
  // state afterward, so actions always run on the pane the palette opened from.
  let isOpen = $state(false)
  let ctx = $state<PaletteContext | null>(null)

  $effect(() => {
    const handleOpenRequest = (event: Event) => {
      const detail = (event as CustomEvent<PaletteContext>).detail
      if (!detail || !detail.navigation) return
      catalogue = buildPaletteActions()
      openRecents = loadPaletteRecents()
      resetState()
      ctx = detail
      isOpen = true
    }
    window.addEventListener(OPEN_PALETTE_EVENT, handleOpenRequest)
    return () => window.removeEventListener(OPEN_PALETTE_EVENT, handleOpenRequest)
  })

  // Closing wipes the query so the next open starts clean. `catalogue` is
  // read once per open (in the listener above) rather than derived live, so
  // a locale switch mid-open cannot reshuffle the list under the keyboard.

  function visibleAction(
    context: PaletteContext | null,
    action: PaletteAction
  ): { action: PaletteAction; availability: PaletteAvailability } | null {
    if (!context) return null
    const availability = action.availability(context)
    if (!availability.allowed && availability.visibleWhenDenied === false) return null
    return { action, availability }
  }

  function localize(action: PaletteAction): { title: string; texts: string[] } {
    const title = $currentLocale ? translate(action.titleKey) : action.titleKey
    return { title, texts: [title, ...action.aliases] }
  }

  const rankedActions = $derived.by(() => {
    const entries = catalogue
      .map((action) => visibleAction(ctx, action))
      .filter((entry) => entry !== null)
    const trimmed = query.trim()
    if (!trimmed) return entries
    const rankable = entries.map((entry) => {
      const { title } = localize(entry.action)
      return { entry, id: entry.action.id, title, aliases: entry.action.aliases }
    })
    const ordered = rankPaletteItems(rankable, trimmed)
    return ordered.map((item) => item.entry)
  })

  const recentRows = $derived.by((): ActionRow[] => {
    if (query.trim() || !ctx) return []
    const byId = new Map(catalogue.map((action) => [action.id, action]))
    const rows: ActionRow[] = []
    for (const id of openRecents) {
      const action = byId.get(id)
      if (!action) continue
      const visible = visibleAction(ctx, action)
      if (visible && visible.availability.allowed) rows.push({ kind: 'action', ...visible })
    }
    return rows
  })

  const sections = $derived.by((): Section[] => {
    const out: Section[] = []
    const trimmed = query.trim()
    const byCategory = (category: PaletteAction['category']) =>
      rankedActions
        .filter((entry) => entry.action.category === category)
        .map((entry): ActionRow => ({ kind: 'action', ...entry }))
    if (recentRows.length > 0) {
      out.push({
        key: 'recents',
        title: $currentLocale ? translate('palette.group.recents') : 'Recientes',
        rows: recentRows,
      })
    }
    const actions = byCategory('action')
    if (actions.length > 0) {
      out.push({
        key: 'actions',
        title: $currentLocale ? translate('palette.group.actions') : 'Acciones',
        rows: actions,
      })
    }
    const navigation = byCategory('navigation')
    if (navigation.length > 0) {
      out.push({
        key: 'navigation',
        title: $currentLocale ? translate('palette.group.navigation') : 'Navegación',
        rows: navigation,
      })
    }
    const settings = byCategory('settings')
    if (settings.length > 0) {
      out.push({
        key: 'settings',
        title: $currentLocale ? translate('palette.group.settings') : 'Configuración',
        rows: settings,
      })
    }
    if (trimmed && (docResults.length > 0 || searchingDocs || docError)) {
      out.push({
        key: 'documents',
        title: $currentLocale ? translate('palette.group.documents') : 'Documentos',
        rows: docResults.map((hit): DocumentRow => ({ kind: 'document', hit })),
      })
    }
    return out
  })

  const rows = $derived<Row[]>(sections.flatMap((section) => section.rows))
  const hasRows = $derived(rows.length > 0)
  const activeOptionId = $derived(
    isOpen && hasRows && activeIndex >= 0 ? `${listboxId}-option-${activeIndex}` : undefined
  )

  // The keyboard follows the list: any new result set restarts on its first row.
  $effect(() => {
    void query
    void docResults
    void docError
    activeIndex = 0
  })

  function handleQueryChange(next: string) {
    query = next
    docError = ''
    if (debounceTimer) clearTimeout(debounceTimer)
    const requestId = ++searchRequestId
    const trimmed = next.trim()
    if (!trimmed) {
      docResults = []
      searchingDocs = false
      return
    }
    debounceTimer = setTimeout(() => {
      void runDocumentSearch(trimmed, requestId)
    }, DOCUMENTS_DEBOUNCE_MS)
  }

  async function runDocumentSearch(searched: string, requestId: number) {
    const isCurrentRequest = () => requestId === searchRequestId
    if (!isCurrentRequest()) return
    searchingDocs = true
    try {
      const hits = await searchCatalogDocuments(searched, DOCUMENTS_LIMIT, isCurrentRequest)
      if (!isCurrentRequest()) return
      docResults = hits ?? []
    } catch (e) {
      if (!isCurrentRequest()) return
      console.error('[CommandPalette] documents search error:', e)
      docResults = []
      docError = $currentLocale
        ? translate('palette.searchError')
        : 'No se pudo completar la búsqueda'
    } finally {
      if (isCurrentRequest()) searchingDocs = false
    }
  }

  function handleClear() {
    searchRequestId += 1
    query = ''
    docResults = []
    docError = ''
    searchingDocs = false
    activeIndex = 0
    if (debounceTimer) clearTimeout(debounceTimer)
  }

  function handleClose() {
    handleClear()
    isOpen = false
    ctx = null
  }

  async function activateRow(index: number) {
    // A denied action shows its reason and never runs.
    const row = rows[index]
    if (!row || !ctx) return
    if (row.kind === 'action') {
      if (!row.availability.allowed) return
      const action = row.action
      // Frozen before closing: `handleClose` clears the state below.
      const runCtx = ctx
      handleClose()
      try {
        await action.run(runCtx)
        recordPaletteRecent(action.id)
      } catch (e) {
        console.error('[CommandPalette] action failed:', action.id, e)
      }
      return
    }
    // Documents open on the pane captured at open, like every action above.
    const { item, collection } = row.hit
    const runNavigation = ctx.navigation
    handleClose()
    runNavigation.navigate({
      name: 'collection',
      id: collection.id,
      collectionName: collection.name,
    })
    runNavigation.navigate({
      name: 'item',
      collectionId: collection.id,
      collectionName: collection.name,
      itemId: item.id,
      itemTitle: item.title,
    })
  }

  function rowLabel(row: Row): string {
    if (row.kind === 'document') return row.hit.item.title
    return $currentLocale ? translate(row.action.titleKey) : row.action.titleKey
  }

  function rowSub(row: Row): string | null {
    if (row.kind === 'document') return row.hit.collection.name
    if (!row.availability.allowed && row.availability.reasonKey) {
      return $currentLocale ? translate(row.availability.reasonKey) : row.availability.reasonKey
    }
    return null
  }

  function handleKeydown(e: KeyboardEvent) {
    // keyCode 229 covers WebViews where isComposing is not reported during IME.
    if (e.isComposing || e.keyCode === 229) return

    if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
      if (rows.length === 0) return
      e.preventDefault()
      const lastIndex = rows.length - 1
      activeIndex =
        e.key === 'ArrowDown'
          ? activeIndex >= lastIndex
            ? 0
            : activeIndex + 1
          : activeIndex <= 0
            ? lastIndex
            : activeIndex - 1
      scrollOptionIntoView(document.getElementById(`${listboxId}-option-${activeIndex}`))
      return
    }

    if (e.key === 'Enter' && !e.isComposing && e.keyCode !== 229) {
      if (activeIndex < 0 || activeIndex >= rows.length) return
      e.preventDefault()
      void activateRow(activeIndex)
    }
  }
</script>

{#if isOpen}
  <Dialog
    open
    size="md"
    title={$currentLocale ? translate('palette.title') : 'Paleta de comandos'}
    onclose={handleClose}
  >
    <div class="palette">
      <SearchBar
        value={query}
        role="combobox"
        aria-expanded={hasRows}
        aria-controls={listboxId}
        aria-autocomplete="list"
        aria-activedescendant={activeOptionId}
        placeholder={$currentLocale ? translate('palette.placeholder') : ''}
        ariaLabel={$currentLocale ? translate('palette.title') : 'Paleta de comandos'}
        clearAriaLabel={$currentLocale ? translate('topbar.searchClear') : 'Limpiar búsqueda'}
        emitSearch={false}
        onvaluechange={handleQueryChange}
        onclear={handleClear}
        onkeydown={handleKeydown}
      />

      <div
        class="palette__list"
        id={listboxId}
        role="listbox"
        aria-label={$currentLocale ? translate('palette.title') : 'Paleta de comandos'}
      >
        {#if searchingDocs && rows.length === 0}
          <div class="palette__status" role="status">
            {$currentLocale ? translate('palette.searching') : 'Buscando...'}
          </div>
        {:else if docError && rows.length === 0}
          <div class="palette__status palette__status--error" role="alert">{docError}</div>
        {:else if query.trim() && rows.length === 0}
          <div class="palette__status" role="status">
            {$currentLocale
              ? translate('palette.noResults', { query: query.trim() })
              : `Sin resultados para "${query.trim()}"`}
          </div>
        {:else}
          {#each sections as section (section.key)}
            {const offset = $derived(rows.indexOf(section.rows[0]!))}
            <div class="palette__group" role="group" aria-label={section.title}>
              <p class="palette__group-label">{section.title}</p>
              {#each section.rows as row, rowIndex (section.key + ':' + rowIndex)}
                {const index = $derived(offset + rowIndex)}
                <button
                  class={[
                    'palette__row',
                    {
                      'palette__row--active': index === activeIndex,
                      'palette__row--denied': row.kind === 'action' && !row.availability.allowed,
                    },
                  ]}
                  type="button"
                  role="option"
                  id={`${listboxId}-option-${index}`}
                  aria-selected={index === activeIndex}
                  aria-disabled={row.kind === 'action' && !row.availability.allowed}
                  disabled={row.kind === 'action' && !row.availability.allowed}
                  onmousedown={(event) => event.preventDefault()}
                  onclick={() => activateRow(index)}
                >
                  <span class="palette__row-title">{rowLabel(row)}</span>
                  {#if rowSub(row)}
                    <span class="palette__row-sub">{rowSub(row)}</span>
                  {/if}
                </button>
              {/each}
            </div>
          {/each}
        {/if}
      </div>
    </div>
  </Dialog>
{/if}

<style>
  .palette {
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
  }

  .palette__list {
    max-height: 320px;
    overflow-y: auto;
    border-top: 1px solid var(--border-subtle);
  }

  .palette__status {
    padding: var(--space-3);
    text-align: center;
    color: var(--color-text-secondary);
    font-size: var(--font-size-xs);
  }

  .palette__status--error {
    color: var(--color-danger);
  }

  .palette__group-label {
    margin: 0;
    padding: var(--space-2) var(--space-3) 0;
    color: var(--color-text-secondary);
    font-size: var(--font-size-2xs);
    font-weight: var(--font-weight-semibold);
    letter-spacing: var(--letter-spacing-caps);
    text-transform: uppercase;
  }

  .palette__row {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
    width: 100%;
    padding: var(--space-2) var(--space-3);
    border: none;
    background: none;
    cursor: pointer;
    text-align: left;
    font-family: var(--font-ui);
  }

  .palette__row:hover {
    background-color: var(--surface-toolbar);
  }

  .palette__row--active {
    background-color: var(--surface-toolbar);
  }

  .palette__row:focus-visible {
    outline: none;
    box-shadow: var(--focus-ring);
  }

  .palette__row--denied {
    cursor: not-allowed;
  }

  .palette__row-title {
    font-size: var(--font-size-sm);
    font-weight: var(--font-weight-medium);
    color: var(--color-text-primary);
  }

  .palette__row--denied .palette__row-title {
    color: var(--color-text-secondary);
  }

  .palette__row-sub {
    font-size: var(--font-size-xs);
    color: var(--color-text-secondary);
  }
</style>
