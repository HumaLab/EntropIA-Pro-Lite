<script lang="ts">
  import { fromAction } from 'svelte/attachments'
  import { onDestroy, onMount, tick } from 'svelte'
  import {
    tooltip,
    ActionIcon,
    Button,
    Dialog,
    IconButton,
    PageJump,
    SearchBar,
    SelectTrigger,
    ToolbarMenu,
    type ToolbarMenuItem,
  } from '@entropia/ui'
  import {
    describeDbBrowserTable,
    listDbBrowserTables,
    queryAllDbBrowserRowsInChunks,
    queryDbBrowserRows,
    type DbBrowserColumn,
    type DbBrowserSortDirection,
    type DbBrowserTable,
  } from '$lib/db-browser'
  import {
    getDbBrowserCellContent,
    isDbBrowserBlobColumn,
    pickInitialDbBrowserTable,
    type DbBrowserCellContent,
  } from '$lib/db-browser-view'
  import { createDbBrowserAutoReload } from '$lib/db-browser-auto-reload'
  import { shouldCopyExpandedCellFromShortcut } from '$lib/db-browser-shortcuts'
  import { batchStore } from '$lib/batch-processing'
  import { syncStore } from '$lib/sync-store'
  import {
    DOCUMENT_ASSET_DELETED_EVENT,
    DOCUMENT_EXPLORER_COLLECTION_CHANGED_EVENT,
  } from '$lib/document-explorer'
  import { exportCollectionToCsv, exportCollectionToJson } from '$lib/export'
  import { locale, t } from '$lib/i18n'

  const DEFAULT_PAGE_SIZE = 25
  const PAGE_SIZE_OPTIONS = [25, 50, 100] as const
  const COPY_FEEDBACK_TIMEOUT_MS = 2000
  const EMBEDDING_COLUMN_NAME = 'embedding'
  /** Same debounce window as TopBar's global search: long enough to skip a
   *  fast typist's intermediate keystrokes, short enough to feel immediate. */
  const FILTER_DEBOUNCE_MS = 300
  /** Trailing debounce for the automatic reload: long enough that a burst of
   *  `processing:changed` ticks from a running OCR batch collapses into one
   *  reload instead of one per task settling. */
  const AUTO_RELOAD_DEBOUNCE_MS = 600

  type FeedbackTone = 'success' | 'error'
  type TableExportFormat = 'json' | 'csv'

  type CopyFeedback = {
    tone: FeedbackTone
    text: string
  }

  type ExpandedCellEmbedding = {
    /** Null on legacy rows that predate the embedding-contract `dimensions` column. */
    dimensions: number | null
  }

  type ExpandedCell = {
    columnName: string
    text: string
    isJson: boolean
    embedding: ExpandedCellEmbedding | null
  }

  let tables = $state<DbBrowserTable[]>([])
  let columns = $state<DbBrowserColumn[]>([])
  let rows = $state<Record<string, unknown>[]>([])
  let selectedTable = $state('')
  let searchDraft = $state('')
  let searchTerm = $state('')
  let sortColumn = $state('')
  let sortDirection = $state<DbBrowserSortDirection>('asc')
  let page = $state(1)
  let pageSize = $state<number>(DEFAULT_PAGE_SIZE)
  let total = $state(0)
  let loadingTables = $state(true)
  let loadingRows = $state(false)
  // First rows read still swaps the grid for a loading line; every later
  // read keeps the grid (or its empty message) on screen and only flips
  // `aria-busy`, so a background refresh never unmounts the scroll wrapper
  // nor shifts the pager underneath it.
  let hasLoadedRows = $state(false)
  // A table switch keeps the old snapshot (rows with their original
  // columns) until the new table's describe + first page both resolve. While
  // true the pager and sorting act on an obsolete context, so they stay
  // disabled; background refreshes never set it and stay interactive.
  let switchingTable = $state(false)
  let error = $state<string | null>(null)
  let copyFeedback = $state<CopyFeedback | null>(null)
  let expandedCell = $state<ExpandedCell | null>(null)
  let exportingTable = $state(false)
  let tableMenuOpen = $state(false)
  let pageSizeMenuOpen = $state(false)

  let copyFeedbackTimeout: ReturnType<typeof setTimeout> | null = null
  let expandedCellTrigger: HTMLElement | null = null

  // Not $state: purely internal scheduling/guard bookkeeping, never read by
  // the template.
  let filterDebounceTimer: ReturnType<typeof setTimeout> | null = null
  let rowsRequestId = 0
  let unsubBatchStore: (() => void) | null = null
  let unsubSyncStore: (() => void) | null = null
  let sawFirstBatchSnapshot = false
  let sawFirstSyncSnapshot = false
  let lastSyncCompletedAt: number | null = null
  const autoReload = createDbBrowserAutoReload({
    onReload: () => refreshSchema(),
    delayMs: AUTO_RELOAD_DEBOUNCE_MS,
  })

  const currentLocale = locale
  const translate = (key: string, params?: Record<string, string | number>) =>
    t(key as never, params)
  const totalPages = $derived(Math.max(1, Math.ceil(total / pageSize) || 1))
  const fromRow = $derived(total === 0 ? 0 : (page - 1) * pageSize + 1)
  const toRow = $derived(total === 0 ? 0 : Math.min(total, page * pageSize))
  const activeSortIcon = $derived(sortDirection === 'asc' ? 'chevron-up' : 'chevron-down')
  /** The table picker: the canonical radio pattern BibliotecaView paints — a
   *  ToolbarMenu whose checked entry is the selection, never a native select.
   *  The menu scrolls, so the whole schema (some databases offer dozens of
   *  tables) stays reachable. */
  const tableMenuItems = $derived<ToolbarMenuItem[]>(
    tables.map((table) => ({
      kind: 'radio' as const,
      id: table.name,
      label: table.name,
      checked: table.name === selectedTable,
      onselect: () => handleTableChange(table.name),
    }))
  )
  const pageSizeMenuItems = $derived<ToolbarMenuItem[]>(
    PAGE_SIZE_OPTIONS.map((option) => ({
      kind: 'radio' as const,
      id: String(option),
      label: String(option),
      checked: option === pageSize,
      onselect: () => handlePageSizeChange(option),
    }))
  )
  /** A change signal from outside typing/sorting/paging: schedule a coalesced
   *  reload instead of reacting to it directly. */
  function handleExternalChange() {
    autoReload.notify()
  }

  onMount(() => {
    loadTables()

    // Idempotent: each store memoizes its own bootstrap + listener attach.
    void batchStore.initialize()
    void syncStore.initialize()

    // Both stores push their current snapshot synchronously to a fresh
    // subscriber; that first push is not a change and must not schedule a
    // reload on mount.
    unsubBatchStore = batchStore.subscribe(() => {
      if (!sawFirstBatchSnapshot) {
        sawFirstBatchSnapshot = true
        return
      }
      handleExternalChange()
    })

    unsubSyncStore = syncStore.subscribe((status) => {
      if (!sawFirstSyncSnapshot) {
        sawFirstSyncSnapshot = true
        lastSyncCompletedAt = status.last_sync_at
        return
      }
      // Only a completed sync pass reloads, not every intermediate status
      // tick (e.g. idle -> syncing).
      if (status.last_sync_at !== lastSyncCompletedAt) {
        lastSyncCompletedAt = status.last_sync_at
        handleExternalChange()
      }
    })

    window.addEventListener(DOCUMENT_EXPLORER_COLLECTION_CHANGED_EVENT, handleExternalChange)
    window.addEventListener(DOCUMENT_ASSET_DELETED_EVENT, handleExternalChange)
  })

  onDestroy(() => {
    if (copyFeedbackTimeout) {
      clearTimeout(copyFeedbackTimeout)
      copyFeedbackTimeout = null
    }
    if (filterDebounceTimer) {
      clearTimeout(filterDebounceTimer)
      filterDebounceTimer = null
    }
    unsubBatchStore?.()
    unsubBatchStore = null
    unsubSyncStore?.()
    unsubSyncStore = null
    window.removeEventListener(DOCUMENT_EXPLORER_COLLECTION_CHANGED_EVENT, handleExternalChange)
    window.removeEventListener(DOCUMENT_ASSET_DELETED_EVENT, handleExternalChange)
    autoReload.dispose()
  })

  /**
   * The table list and every column list come from SQLite on each call; there
   * is no cache to invalidate. It runs when the page mounts (entering Base de
   * datos, which is after startup migrations) and on refresh, which keeps the
   * current table when it still exists.
   */
  async function loadTables(preferredTable = '') {
    // Only the first load swaps the page for a loading message; a refresh
    // keeps the grid on screen while the schema is re-read.
    loadingTables = tables.length === 0
    error = null

    try {
      const availableTables = await listDbBrowserTables()
      tables = availableTables

      // A user table switch already in flight owns the snapshot: keep its
      // generation current and let it commit, instead of reloading the old
      // table underneath it.
      if (switchingTable) return

      if (availableTables.length === 0) {
        selectedTable = ''
        columns = []
        rows = []
        total = 0
        return
      }

      if (preferredTable && availableTables.some((table) => table.name === preferredTable)) {
        await reloadTableSchema(preferredTable)
        return
      }

      const initialTable = pickInitialDbBrowserTable(availableTables)
      if (!initialTable) {
        return
      }

      await initializeTable(initialTable)
    } catch (err) {
      error = err instanceof Error ? err.message : String(err)
    } finally {
      loadingTables = false
    }
  }

  async function initializeTable(table: string) {
    const requestId = ++rowsRequestId
    switchingTable = true
    loadingRows = true
    error = null

    try {
      const nextColumns = await describeDbBrowserTable(table)
      if (requestId !== rowsRequestId) return

      const defaultSort = pickDefaultSortColumn(nextColumns)
      const response = await queryDbBrowserRows({
        table,
        page: 1,
        pageSize,
        sortColumn: defaultSort,
        sortDirection: 'asc',
        search: undefined,
      })
      if (requestId !== rowsRequestId) return

      // Commit the new snapshot atomically: columns, selection, sort, page
      // and rows land together, so the old rows never render under the new
      // columns (or vice versa).
      columns = nextColumns
      selectedTable = table
      page = 1
      sortColumn = defaultSort
      sortDirection = 'asc'
      searchDraft = ''
      searchTerm = ''
      rows = response.rows
      total = response.total
    } catch (err) {
      if (requestId !== rowsRequestId) return
      error = err instanceof Error ? err.message : String(err)
      // A failed switch keeps the old snapshot on screen; only the very
      // first load (with nothing to keep) falls back to empty.
      if (!hasLoadedRows) {
        rows = []
        total = 0
      }
    } finally {
      if (requestId === rowsRequestId) {
        loadingRows = false
        hasLoadedRows = true
        switchingTable = false
      }
    }
  }

  /** Re-reads the columns of the open table, keeping page, sort and filter. */
  async function reloadTableSchema(table: string) {
    const requestId = ++rowsRequestId
    try {
      const nextColumns = await describeDbBrowserTable(table)
      if (requestId !== rowsRequestId || switchingTable) return
      columns = nextColumns
      selectedTable = table
      if (!nextColumns.some((column) => column.name === sortColumn)) {
        sortColumn = pickDefaultSortColumn(nextColumns)
        sortDirection = 'asc'
      }
    } catch (err) {
      if (requestId !== rowsRequestId || switchingTable) return
      error = err instanceof Error ? err.message : String(err)
      return
    }
    if (requestId !== rowsRequestId || switchingTable) return
    await loadRows()
  }

  async function refreshSchema() {
    // An explicit switch already fetches the newest snapshot; a background
    // refresh firing mid-switch must not steal its generation.
    if (switchingTable) return
    await loadTables(selectedTable)
  }

  /**
   * A newer call (a later keystroke's debounced filter, a sort click, a page
   * change...) can start and resolve before an older one does. `requestId`
   * guards every write against that: a response only lands if it is still
   * the most recent request in flight when it resolves.
   */
  async function loadRows() {
    // A table switch owns the snapshot while pending: paging, sorting or
    // filtering against the obsolete table must not steal its generation.
    if (switchingTable) return
    if (!selectedTable || columns.length === 0) return

    const requestId = ++rowsRequestId
    loadingRows = true
    error = null

    try {
      const response = await queryDbBrowserRows({
        table: selectedTable,
        page,
        pageSize,
        sortColumn,
        sortDirection,
        search: searchTerm || undefined,
      })
      if (requestId !== rowsRequestId) return

      rows = response.rows
      total = response.total
    } catch (err) {
      if (requestId !== rowsRequestId) return
      error = err instanceof Error ? err.message : String(err)
      rows = []
      total = 0
    } finally {
      if (requestId === rowsRequestId) {
        loadingRows = false
        hasLoadedRows = true
      }
    }
  }

  function pickDefaultSortColumn(nextColumns: DbBrowserColumn[]): string {
    return nextColumns.find((column) => column.isPrimaryKey)?.name ?? nextColumns[0]?.name ?? ''
  }

  async function handleTableChange(name: string) {
    // The new snapshot commits atomically in initializeTable: selection,
    // columns, sort, page and rows land together, so the old rows stay with
    // their original columns until the new table is ready.
    await initializeTable(name)
  }

  function clearFilterDebounce() {
    if (filterDebounceTimer) {
      clearTimeout(filterDebounceTimer)
      filterDebounceTimer = null
    }
  }

  /** Resets to page 1 and applies `term` as the active filter. */
  async function applyFilter(term: string) {
    if (switchingTable) return
    page = 1
    searchTerm = term
    await loadRows()
  }

  /** Filter-as-you-type: debounced so a fast typist does not fire one query
   *  per keystroke. Superseded input clears the pending timer, so only the
   *  last value in a burst is ever applied. */
  function handleFilterInput(value: string) {
    searchDraft = value
    clearFilterDebounce()

    const nextTerm = searchDraft.trim()
    filterDebounceTimer = setTimeout(() => {
      filterDebounceTimer = null
      void applyFilter(nextTerm)
    }, FILTER_DEBOUNCE_MS)
  }

  /** Enter (the field's implicit form submission) applies immediately,
   *  cancelling any pending debounced apply. */
  async function handleSearchSubmit(event: SubmitEvent) {
    event.preventDefault()
    clearFilterDebounce()
    await applyFilter(searchDraft.trim())
  }

  async function clearSearch() {
    if (!searchDraft && !searchTerm) return
    clearFilterDebounce()
    searchDraft = ''
    await applyFilter('')
  }

  async function handleSort(columnName: string) {
    if (switchingTable) return
    if (sortColumn === columnName) {
      sortDirection = sortDirection === 'asc' ? 'desc' : 'asc'
    } else {
      sortColumn = columnName
      sortDirection = 'asc'
    }

    page = 1
    await loadRows()
  }

  async function goToPage(nextPage: number) {
    if (switchingTable) return
    if (nextPage < 1 || nextPage > totalPages || nextPage === page) return
    page = nextPage
    await loadRows()
  }

  function setCopyFeedback(tone: FeedbackTone, text: string) {
    copyFeedback = { tone, text }
    if (copyFeedbackTimeout) clearTimeout(copyFeedbackTimeout)
    copyFeedbackTimeout = setTimeout(() => {
      copyFeedback = null
      copyFeedbackTimeout = null
    }, COPY_FEEDBACK_TIMEOUT_MS)
  }

  async function copyCellValue(value: string) {
    try {
      await navigator.clipboard.writeText(value)
      setCopyFeedback('success', translate('dbBrowser.copySuccess'))
    } catch {
      setCopyFeedback('error', translate('dbBrowser.copyError'))
    }
  }

  function restoreExpandedCellFocus() {
    const trigger = expandedCellTrigger
    expandedCellTrigger = null

    if (trigger?.isConnected) {
      trigger.focus()
    }
  }

  // Dialog owns Escape and Tab; the copy shortcut is the one key this dialog
  // adds. Focus never leaves the open dialog, so the window sees every key.
  function handleExpandedCellKeydown(event: KeyboardEvent) {
    if (expandedCell && shouldCopyExpandedCellFromShortcut(event)) {
      event.preventDefault()
      void copyCellValue(expandedCell.text)
    }
  }

  function openExpandedCell(
    columnName: string,
    text: string,
    isJson: boolean,
    embedding: ExpandedCellEmbedding | null,
    trigger?: HTMLElement | null
  ) {
    expandedCellTrigger =
      trigger ?? (document.activeElement instanceof HTMLElement ? document.activeElement : null)

    expandedCell = {
      columnName,
      text,
      isJson,
      embedding,
    }
  }

  function closeExpandedCell() {
    expandedCell = null
    void tick().then(() => {
      restoreExpandedCellFocus()
    })
  }

  async function handlePageSizeChange(nextPageSize: number) {
    if (switchingTable) return
    if (!Number.isFinite(nextPageSize) || nextPageSize <= 0 || nextPageSize === pageSize) {
      return
    }

    pageSize = nextPageSize
    page = 1
    await loadRows()
  }

  function resolveCellContent(value: unknown, column: DbBrowserColumn): DbBrowserCellContent {
    return getDbBrowserCellContent(
      value,
      translate('dbBrowser.noValue'),
      isDbBrowserBlobColumn(column.dataType)
        ? (bytes) => translate('dbBrowser.blobSummary', { bytes })
        : undefined
    )
  }

  function embeddingCellContext(row: Record<string, unknown>): ExpandedCellEmbedding {
    const dimensions = row['dimensions']
    return { dimensions: typeof dimensions === 'number' && dimensions > 0 ? dimensions : null }
  }

  async function handleExportCurrentTable(format: TableExportFormat) {
    if (!selectedTable || exportingTable) return

    const exportTable = selectedTable
    const exportColumns = columns.map((column) => ({ ...column }))
    const exportColumnNames = exportColumns.map((column) => column.name)
    const exportSortColumn = sortColumn
    const exportSortDirection = sortDirection
    const exportSearchTerm = searchTerm

    exportingTable = true
    error = null
    try {
      const exportResponse = await queryAllDbBrowserRowsInChunks({
        table: exportTable,
        sortColumn: exportSortColumn,
        sortDirection: exportSortDirection,
        search: exportSearchTerm || undefined,
      })
      const exportedPath =
        format === 'csv'
          ? await exportCollectionToCsv(
              exportResponse.rows,
              exportColumnNames,
              `${exportTable}.csv`
            )
          : await exportCollectionToJson(
              {
                version: 1,
                exportedAt: new Date().toISOString(),
                table: exportTable,
                columns: exportColumns,
                scope: 'full_table',
                total: exportResponse.total,
                sortColumn: exportSortColumn,
                sortDirection: exportSortDirection,
                search: exportSearchTerm || null,
                rows: exportResponse.rows,
              },
              `${exportTable}.json`
            )
      if (exportedPath) {
        setCopyFeedback('success', translate('dbBrowser.exportSuccess'))
      }
    } catch (err) {
      error = err instanceof Error ? err.message : String(err)
      setCopyFeedback('error', translate('dbBrowser.exportError'))
    } finally {
      exportingTable = false
    }
  }
</script>

<svelte:window onkeydown={handleExpandedCellKeydown} />

<div class="db-browser-view page-shell">
  <section class="page-header db-browser-view__header">
    <div class="page-header__content">
      <span class="page-header__eyebrow">{$currentLocale && translate('dbBrowser.eyebrow')}</span>
      <h1>{$currentLocale && translate('dbBrowser.title')}</h1>
      <p>{$currentLocale && translate('dbBrowser.subtitle')}</p>
      {#if selectedTable}
        <span class="page-header__meta">
          {selectedTable} · {$currentLocale &&
            translate('dbBrowser.columnsCount', { count: columns.length })}
        </span>
      {/if}
    </div>

    <div class="page-toolbar db-browser-toolbar">
      <div class="db-browser-toolbar__field db-browser-toolbar__field--table">
        <span class="db-browser-toolbar__label" id="db-browser-table-label">
          {$currentLocale && translate('dbBrowser.tableLabel')}
        </span>
        <!-- The app's themed choice menu (the same radio pattern
             WritingZoteroTab and BibliotecaView wear): the operating system
             must never draw this control. -->
        <ToolbarMenu
          label={$currentLocale && translate('dbBrowser.tableLabel')}
          items={tableMenuItems}
          bind:open={tableMenuOpen}
        >
          {#snippet trigger(props, { open })}
            <SelectTrigger
              block
              label={selectedTable}
              valueId="db-browser-table-value"
              aria-labelledby="db-browser-table-label db-browser-table-value"
              disabled={loadingTables || tables.length === 0}
              {...props}
              {open}
            />
          {/snippet}
        </ToolbarMenu>
      </div>

      <form class="db-browser-toolbar__search" onsubmit={handleSearchSubmit}>
        <div class="db-browser-toolbar__field">
          <label for="db-browser-search">
            {$currentLocale && translate('dbBrowser.searchLabel')}
          </label>
          <SearchBar
            id="db-browser-search"
            ariaLabel={$currentLocale && translate('dbBrowser.searchLabel')}
            value={searchDraft}
            placeholder={$currentLocale && translate('dbBrowser.searchPlaceholder')}
            clearAriaLabel={$currentLocale && translate('dbBrowser.searchClear')}
            clearDisabled={loadingTables || loadingRows}
            emitSearch={false}
            onvaluechange={handleFilterInput}
            onclear={clearSearch}
          />
        </div>
      </form>
    </div>
  </section>

  {#if error}
    <p class="surface-message surface-message--error">{error}</p>
  {/if}

  {#if copyFeedback}
    <p
      class={[
        'surface-message',
        {
          'surface-message--error': copyFeedback.tone === 'error',
          'surface-message--success': copyFeedback.tone === 'success',
        },
      ]}
      role={copyFeedback.tone === 'error' ? 'alert' : 'status'}
      aria-live={copyFeedback.tone === 'error' ? 'assertive' : 'polite'}
      aria-atomic="true"
    >
      {copyFeedback.text}
    </p>
  {/if}

  {#if loadingTables}
    <p class="surface-message surface-message--center">
      {$currentLocale && translate('dbBrowser.loadingTables')}
    </p>
  {:else if tables.length === 0}
    <div class="surface-message surface-message--center">
      <p>{$currentLocale && translate('dbBrowser.emptyTables')}</p>
    </div>
  {:else}
    <section class="db-browser-card">
      <div class="db-browser-card__meta">
        <span>{$currentLocale && translate('dbBrowser.totalRows', { count: total })}</span>
        {#if total > 0}
          <span>
            {$currentLocale &&
              translate('dbBrowser.pageSummary', { from: fromRow, to: toRow, total })}
          </span>
        {/if}
        {#if sortColumn}
          <span class="db-browser-sort-summary">
            <span>{sortColumn}</span>
            <ActionIcon name={activeSortIcon} size={14} />
          </span>
        {/if}
        <div class="db-browser-export-actions">
          <Button
            variant="secondary"
            size="sm"
            class="db-browser-export-button"
            type="button"
            onclick={() => handleExportCurrentTable('json')}
            disabled={!selectedTable || loadingRows || exportingTable}
            aria-label={$currentLocale && translate('dbBrowser.exportJson')}
            title={$currentLocale && translate('dbBrowser.exportJson')}
          >
            <ActionIcon name="download" size={16} />
            <span>JSON</span>
          </Button>
          <Button
            variant="secondary"
            size="sm"
            class="db-browser-export-button"
            type="button"
            onclick={() => handleExportCurrentTable('csv')}
            disabled={!selectedTable || loadingRows || exportingTable}
            aria-label={$currentLocale && translate('dbBrowser.exportCsv')}
            title={$currentLocale && translate('dbBrowser.exportCsv')}
          >
            <ActionIcon name="download" size={16} />
            <span>CSV</span>
          </Button>
        </div>
        <div class="db-browser-page-size">
          <span class="db-browser-page-size__label" id="db-browser-page-size-label">
            {$currentLocale && translate('dbBrowser.pageSizeLabel')}
          </span>
          <ToolbarMenu
            label={$currentLocale && translate('dbBrowser.pageSizeLabel')}
            items={pageSizeMenuItems}
            bind:open={pageSizeMenuOpen}
          >
            {#snippet trigger(props, { open })}
              <SelectTrigger
                label={String(pageSize)}
                valueId="db-browser-page-size-value"
                aria-labelledby="db-browser-page-size-label db-browser-page-size-value"
                disabled={loadingRows}
                {...props}
                {open}
              />
            {/snippet}
          </ToolbarMenu>
        </div>
      </div>

      {#if loadingRows && !hasLoadedRows}
        <p class="surface-message surface-message--center">
          {$currentLocale && translate('dbBrowser.loadingRows')}
        </p>
      {:else if rows.length === 0}
        <div class="surface-message surface-message--center">
          <p>
            {searchTerm ? translate('dbBrowser.emptyFiltered') : translate('dbBrowser.emptyRows')}
          </p>
        </div>
      {:else}
        <div class="db-browser-table-wrap" aria-busy={loadingRows ? 'true' : 'false'}>
          <table class="db-browser-table">
            <thead>
              <tr>
                {#each columns as column (column.name)}
                  <th>
                    <button
                      type="button"
                      class="db-browser-table__sort"
                      disabled={switchingTable}
                      onclick={() => handleSort(column.name)}
                    >
                      <span>{column.name}</span>
                      {#if sortColumn === column.name}
                        <span class="db-browser-table__sort-indicator">
                          <ActionIcon name={activeSortIcon} size={14} />
                        </span>
                      {/if}
                    </button>
                  </th>
                {/each}
              </tr>
            </thead>
            <tbody>
              {#each rows as row, rowIndex (rowIndex)}
                <tr>
                  {#each columns as column (column.name)}
                    {const cell = $derived(resolveCellContent(row[column.name], column))}
                    {const copyCellLabel = $derived(
                      translate('dbBrowser.copyCellAria', {
                        column: column.name,
                      })
                    )}
                    {const expandCellLabel = $derived(
                      translate('dbBrowser.expandCellAria', {
                        column: column.name,
                      })
                    )}
                    <td {@attach fromAction(tooltip, () => cell.rawText)}>
                      <div class="db-browser-table__cell-wrap">
                        <span class="db-browser-table__cell">{cell.rawText}</span>
                        <div class="db-browser-table__cell-actions">
                          {#if cell.hasValue}
                            <IconButton
                              size="sm"
                              variant="secondary"
                              class="db-browser-table__cell-action"
                              label={copyCellLabel}
                              title={copyCellLabel}
                              onclick={() => copyCellValue(cell.copyText)}
                            >
                              <ActionIcon name="copy" size={14} />
                            </IconButton>
                          {/if}
                          {#if cell.canExpand}
                            <IconButton
                              size="sm"
                              variant="secondary"
                              class="db-browser-table__cell-action"
                              label={expandCellLabel}
                              title={expandCellLabel}
                              onclick={(event) =>
                                openExpandedCell(
                                  column.name,
                                  cell.expandedText,
                                  cell.isJson,
                                  column.name === EMBEDDING_COLUMN_NAME
                                    ? embeddingCellContext(row)
                                    : null,
                                  event.currentTarget as HTMLElement
                                )}
                            >
                              <ActionIcon name="expand" size={14} />
                            </IconButton>
                          {/if}
                        </div>
                      </div>
                    </td>
                  {/each}
                </tr>
              {/each}
            </tbody>
          </table>
        </div>
      {/if}

      <div class="db-browser-pagination">
        {#if totalPages > 1}
          <PageJump
            {page}
            total={totalPages}
            label={$currentLocale && translate('paginator.pageInput')}
            disabled={switchingTable}
            onNavigate={(next) => void goToPage(next)}
          />
        {:else}
          <span>{$currentLocale && translate('dbBrowser.pageStatus', { page, totalPages })}</span>
        {/if}
        {#if totalPages > 1}
          {const atStart = $derived(switchingTable || page <= 1)}
          {const atEnd = $derived(switchingTable || page >= totalPages || total === 0)}
          <div
            class="db-browser-pagination__actions"
            role="group"
            aria-label={$currentLocale && translate('dbBrowser.paginationGroup')}
          >
            <IconButton
              size="md"
              label={$currentLocale && translate('dbBrowser.firstPage')}
              title={$currentLocale && translate('dbBrowser.firstPage')}
              disabled={atStart}
              onclick={() => goToPage(1)}
            >
              <ActionIcon name="chevrons-left" size={16} />
            </IconButton>
            <IconButton
              size="md"
              label={$currentLocale && translate('dbBrowser.previousPage')}
              title={$currentLocale && translate('dbBrowser.previousPage')}
              disabled={atStart}
              onclick={() => goToPage(page - 1)}
            >
              <ActionIcon name="chevron-left" size={16} />
            </IconButton>
            <span class="db-browser-pagination__divider" aria-hidden="true"></span>
            <IconButton
              size="md"
              label={$currentLocale && translate('dbBrowser.nextPage')}
              title={$currentLocale && translate('dbBrowser.nextPage')}
              disabled={atEnd}
              onclick={() => goToPage(page + 1)}
            >
              <ActionIcon name="chevron-right" size={16} />
            </IconButton>
            <IconButton
              size="md"
              label={$currentLocale && translate('dbBrowser.lastPage')}
              title={$currentLocale && translate('dbBrowser.lastPage')}
              disabled={atEnd}
              onclick={() => goToPage(totalPages)}
            >
              <ActionIcon name="chevrons-right" size={16} />
            </IconButton>
          </div>
        {/if}
      </div>
    </section>
  {/if}

  {#if expandedCell}
    {const activeExpandedCell = $derived(expandedCell)}
    {const copyExpandedLabel = $derived(
      translate('dbBrowser.copyExpandedAria', {
        column: activeExpandedCell.columnName,
      })
    )}
    {const closeExpandedLabel = $derived(translate('dbBrowser.expandDialogClose'))}
    {const expandedDescription = $derived(
      activeExpandedCell.embedding && activeExpandedCell.embedding.dimensions != null
        ? translate('dbBrowser.expandDialogEmbeddingDimensions', {
            dimensions: activeExpandedCell.embedding.dimensions,
          })
        : activeExpandedCell.embedding
          ? translate('dbBrowser.expandDialogEmbedding')
          : activeExpandedCell.isJson
            ? translate('dbBrowser.expandDialogJson')
            : translate('dbBrowser.expandDialogText')
    )}
    <Dialog
      size="lg"
      title={translate('dbBrowser.expandDialogTitle', { column: activeExpandedCell.columnName })}
      description={expandedDescription}
      onclose={closeExpandedCell}
    >
      {#snippet headerActions()}
        <IconButton
          size="sm"
          variant="secondary"
          class="db-browser-table__cell-action db-browser-modal__icon-action"
          label={copyExpandedLabel}
          title={copyExpandedLabel}
          onclick={() => copyCellValue(activeExpandedCell.text)}
        >
          <ActionIcon name="copy" size={14} />
        </IconButton>
        <IconButton
          size="sm"
          variant="secondary"
          class="db-browser-table__cell-action db-browser-modal__icon-action"
          label={closeExpandedLabel}
          title={closeExpandedLabel}
          onclick={closeExpandedCell}
        >
          <ActionIcon name="close" size={14} />
        </IconButton>
      {/snippet}

      <pre class="db-browser-modal__content"><code>{activeExpandedCell.text}</code></pre>
    </Dialog>
  {/if}
</div>

<style>
  /* Only the rows scroll. The view fills the content area exactly (instead of
     growing with the rows), the card takes what is left, and the table
     wrapper scrolls itself, so the page header, the table toolbar and the
     sticky column names stay in view. */
  .db-browser-view {
    height: 100%;
  }

  .db-browser-toolbar {
    display: flex;
    flex: 1;
    gap: var(--space-3);
    justify-content: flex-end;
  }

  .db-browser-toolbar__search {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-3);
    align-items: flex-end;
    justify-content: flex-end;
    flex: 1;
  }

  .db-browser-toolbar__field {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
    min-width: min(100%, 220px);
  }

  /* The table picker fills its field up to the width it had as a hand-built
     button; a long table name ellipsizes instead of widening the toolbar. */
  .db-browser-toolbar__field--table {
    max-width: 260px;
  }

  .db-browser-toolbar__field label,
  .db-browser-toolbar__label {
    font-size: var(--font-size-xs);
    font-weight: var(--font-weight-medium);
    letter-spacing: var(--letter-spacing-caps);
    text-transform: uppercase;
    color: var(--color-text-secondary);
  }

  .db-browser-card {
    display: flex;
    flex: 1;
    min-height: 0;
    flex-direction: column;
    gap: var(--space-4);
    padding: var(--space-4);
    border: 1px solid var(--color-border-subtle);
    border-radius: var(--radius-surface);
    background: var(--color-surface-glass);
    box-shadow: var(--shadow-surface);
  }

  .db-browser-card__meta {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-3);
    align-items: center;
    font-size: var(--font-size-xs);
    color: var(--color-text-secondary);
  }

  .db-browser-sort-summary {
    display: inline-flex;
    align-items: center;
    gap: var(--space-1);
  }

  .db-browser-page-size {
    display: inline-flex;
    align-items: center;
    gap: var(--space-2);
    margin-left: auto;
  }

  .db-browser-export-actions {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: var(--space-2);
  }

  /* Surface and states come from Button. The icon is the only thing this
     screen still has to say: it must not give up width to the label. */
  .db-browser-export-actions :global(.db-browser-export-button svg) {
    flex-shrink: 0;
  }

  .db-browser-page-size__label {
    font-size: var(--font-size-xs);
    font-weight: var(--font-weight-medium);
    letter-spacing: var(--letter-spacing-caps);
    text-transform: uppercase;
    color: var(--color-text-secondary);
  }

  .db-browser-table-wrap {
    flex: 1;
    /* On a very short window the rows keep a usable band; past that the
       page scrolls as it used to. */
    min-height: 12rem;
    overflow: auto;
    border: 1px solid var(--color-hairline);
    border-radius: var(--radius-surface);
    background: var(--color-surface-sunken);
  }

  .db-browser-table {
    width: 100%;
    border-collapse: collapse;
    min-width: 720px;
  }

  .db-browser-table th,
  .db-browser-table td {
    padding: var(--space-3);
    border-bottom: 1px solid var(--color-hairline);
    text-align: left;
    vertical-align: top;
    font-size: var(--font-size-sm);
  }

  .db-browser-table thead th {
    position: sticky;
    top: 0;
    z-index: var(--z-sticky);
    background: var(--color-surface);
  }

  .db-browser-table__sort {
    display: inline-flex;
    align-items: center;
    gap: var(--space-2);
    width: 100%;
    padding: 0;
    border: none;
    background: transparent;
    color: var(--color-text-primary);
    font: inherit;
    font-weight: var(--font-weight-semibold);
    cursor: pointer;
  }

  .db-browser-table__sort:focus-visible {
    outline: none;
    border-radius: var(--radius-control);
    box-shadow: var(--focus-ring);
  }

  .db-browser-table__sort-indicator {
    display: inline-flex;
    color: var(--color-accent);
  }

  .db-browser-table__cell {
    display: inline-block;
    max-width: 320px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--color-text-secondary);
  }

  .db-browser-table__cell-wrap {
    display: flex;
    align-items: flex-start;
    gap: var(--space-2);
    justify-content: space-between;
  }

  .db-browser-table__cell-actions {
    display: inline-flex;
    flex-shrink: 0;
    gap: var(--space-1);
  }

  .db-browser-modal__content {
    margin: 0;
    padding: var(--space-4);
    overflow: auto;
    border: 1px solid var(--color-hairline);
    border-radius: var(--radius-surface);
    background: var(--color-surface-sunken);
    color: var(--color-text-primary);
    font-size: var(--font-size-sm);
    line-height: var(--line-height-reading);
    white-space: pre-wrap;
    word-break: break-word;
  }

  .db-browser-pagination {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-3);
  }

  .db-browser-pagination__actions {
    display: flex;
    align-items: center;
    gap: var(--space-0-5);
  }

  .db-browser-pagination__divider {
    width: 1px;
    height: 18px;
    margin: 0 var(--space-1);
    background: var(--border-subtle);
  }

  @container pane (max-width: 900px) {
    .db-browser-toolbar,
    .db-browser-toolbar__search,
    .db-browser-toolbar__field {
      width: 100%;
    }

    .db-browser-page-size {
      width: 100%;
      margin-left: 0;
      justify-content: space-between;
    }

    .db-browser-table__cell-wrap {
      flex-direction: column;
    }
  }
</style>
