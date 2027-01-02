<script lang="ts">
  import { getStore } from '$lib/db'
  import { isInflight, trackInflight, whenInflightSettles } from '$lib/inflight.svelte'
  import { CollectionSearchPlanner } from '$lib/collection-search-plan'
  import { getNavigation, getPaneId } from '$lib/pane-context'
  import { workspace } from '$lib/workspace'
  import { resolveDropPaneId } from '$lib/pane-drop-target'
  import { currentPaneRects } from '$lib/pane-rects'
  import { formatNumber, locale, t, type I18nKey } from '$lib/i18n'
  import { pickFiles, pickFolder } from '$lib/file-import'
  import {
    importSocialThreads,
    parseSocialFiles,
    socialImportProgress,
    UnknownSocialFormatError,
  } from '$lib/social-import'
  import { open as openDialog } from '$lib/file-dialog'
  import { readFile } from '@tauri-apps/plugin-fs'
  import { getAssetUrl, generateImageThumbnail, generatePdfThumbnail } from '$lib/file-import'
  import {
    importClassifiedPathsIntoCollection,
    formatImportStageError,
    buildImportSummary,
    itemToOpen,
    type ImportProgress,
    type ImportStage,
  } from '$lib/collection-import'
  import {
    exportCollectionById,
    estimateCollectionEmbeddedAssets,
    loadExportAiConfig,
    type EmbeddedAssetEstimate,
    type ExportAiConfig,
  } from '$lib/export'
  import { openExternalUrl } from '$lib/external-links'
  import {
    listWebSites,
    publishToEntropiaWeb,
    sendingLabel,
    sendingPercent,
    webSending,
    whileSending,
    type PublishedCollection,
  } from '$lib/entropia-web'
  import {
    CollectionOcrExportEmptyError,
    exportCollectionOcrText,
    type CollectionOcrExportFormat,
  } from '$lib/collection-ocr-export'
  import { getAssetPathLabel } from '$lib/item-metadata'
  import {
    DOCUMENT_EXPLORER_COLLECTIONS_CHANGED_EVENT,
    DOCUMENT_EXPLORER_COLLECTION_CHANGED_EVENT,
    notifyDocumentExplorerCollectionChanged,
    type DocumentExplorerCollectionChangedDetail,
  } from '$lib/document-explorer'
  import {
    ActionIcon,
    ConfirmDialog,
    IconButton,
    ItemCard,
    ProgressBar,
    SearchBar,
    Button,
    StatusBadge,
    ToolbarMenu,
    VirtualGrid,
    Checkbox,
  } from '@entropia/ui'
  import type { ActionIconName, ToolbarMenuItem } from '@entropia/ui'
  import CollectionAnalysisPanel from './CollectionAnalysisPanel.svelte'
  import AppPackageImportDialog from './AppPackageImportDialog.svelte'
  import InternetArchiveDialog from './InternetArchiveDialog.svelte'
  import { SvelteMap } from 'svelte/reactivity'
  import { ThumbnailQueue, updateThumbnailMeta, type ThumbnailRequest } from '$lib/thumbnail-queue'
  import { buildDocumentCountLabel } from '$lib/document-count-label'
  import {
    COLLECTION_PAGE_SIZE,
    PREFETCH_ROWS,
    appendPage,
    createPaginationState,
    loadNextPage,
    resetOnOrderKeyChange,
    shouldLoadNextPage,
    visibleRowFromScroll,
    type CollectionPaginationState,
    type ItemCursor,
    type ItemPage,
  } from '$lib/collection-pagination'
  import { onMount, onDestroy, tick } from 'svelte'
  import { getCurrentWebview, type DragDropEvent } from '@tauri-apps/api/webview'
  import { listen } from '@tauri-apps/api/event'
  import { AssetRepo } from '@entropia/store'
  import type { Item, Asset, CollectionItemCardSummary, CollectionStats } from '@entropia/store'
  import type { CollectionAnalysisRestore } from '$lib/relation-graph-view-state'

  const navigation = getNavigation()
  const paneId = getPaneId()

  let { collectionId }: { collectionId: string } = $props()

  let items = $state<Item[]>([])
  let searchQuery = $state('')
  let loading = $state(true)
  let error = $state<string | null>(null)
  // An import or export keeps running after the user leaves the collection.
  const importKey = $derived(`collection:import:${collectionId}`)
  const exportKey = $derived(`collection:export:${collectionId}`)
  let ownImporting = $state(false)
  let ownExporting = $state(false)
  const importing = $derived(ownImporting || isInflight(importKey))
  const exporting = $derived(ownExporting || isInflight(exportKey))
  /** Where the last collection text export was written; cleared on dismiss or a new export. */
  let textExportSavedPath = $state<string | null>(null)
  const ENTROPIA_WEB_IMPORT_URL = 'https://hlab.com.ar/investigacion/importar-entropia'
  let showExportDialog = $state(false)
  let exportIncludeAssets = $state(false)
  let exportIncludeAiKey = $state(false)
  let exportEstimate = $state<EmbeddedAssetEstimate | null>(null)
  let exportAiConfig = $state<ExportAiConfig | null>(null)
  let estimatingExport = $state(false)
  let exportPrepareFailed = $state(false)
  let exportPreparation = 0
  /** Files of the last export to EntropIA Web; cleared on dismiss or a new export. */
  let webExportPaths = $state<string[]>([])
  /** The dialog sends the collection to EntropIA Web instead of saving a file. */
  let exportPublishing = $state(false)
  /** This collection on its way to EntropIA Web, also after leaving and coming back. */
  const ownSending = $derived(
    $webSending?.kind === 'collection' && $webSending.id === collectionId ? $webSending : null
  )
  const ownSendingLabel = $derived.by(() => {
    $currentLocale
    return ownSending ? sendingLabel(ownSending) : ''
  })
  let publishResult = $state<PublishedCollection | null>(null)
  /** The account the collection goes to; null until known or when not connected. */
  let publishAccount = $state<string | null>(null)
  const exportBatchCount = $derived(exportEstimate?.batches.length ?? 1)
  /** Reading the files, before the import itself reports its progress. */
  let socialReading = $state(false)
  /** The import's progress, also when it was started before leaving and coming back. */
  const socialStatus = $derived.by(() => {
    $currentLocale
    const progress = $socialImportProgress
    if (progress && progress.collectionId === collectionId) {
      return t('collection.social.progress', { done: progress.done, total: progress.total })
    }
    return socialReading ? t('collection.social.reading') : null
  })
  /** The outcome of the last import of posts and comments. */
  let socialSummary = $state<string | null>(null)
  let showIaDialog = $state(false)
  let showAppDialog = $state(false)
  const currentLocale = locale
  const importLabel = $derived($currentLocale && t('home.actions.import'))
  const exportLabel = $derived($currentLocale && t('collection.publish.confirm'))
  const importItems = $derived<ToolbarMenuItem[]>([
    {
      id: 'documents',
      label: $currentLocale && t('collection.importDocuments'),
      icon: 'file-plus',
      disabled: importing,
      onselect: () => void handleImport(),
    },
    {
      id: 'folder',
      label: $currentLocale && t('collection.importFolder'),
      icon: 'folder',
      disabled: importing,
      onselect: () => void handleImport('folder'),
    },
    {
      id: 'archive',
      label: $currentLocale && t('collection.importFromInternetArchive'),
      icon: 'download',
      disabled: importing,
      onselect: () => (showIaDialog = true),
    },
    {
      id: 'social',
      label: $currentLocale && t('collection.social.import'),
      icon: 'message-circle-plus',
      disabled: importing,
      onselect: () => void handleImportSocial(),
    },
    { kind: 'separator', id: 'batch' },
    {
      kind: 'heading',
      id: 'destination',
      label: $currentLocale && t('collection.importAppDestination'),
    },
    {
      id: 'app',
      label: $currentLocale && t('collection.importApp'),
      icon: 'import',
      disabled: importing,
      onselect: () => (showAppDialog = true),
    },
  ])

  const TEXT_EXPORT_FORMATS: Array<{
    format: CollectionOcrExportFormat
    label: I18nKey
    icon: ActionIconName
  }> = [
    { format: 'txt', label: 'collection.ocrExport.txt', icon: 'file-text' },
    { format: 'markdown', label: 'collection.ocrExport.markdown', icon: 'file-markdown' },
    { format: 'pdf', label: 'collection.ocrExport.pdf', icon: 'file' },
    { format: 'docx', label: 'collection.ocrExport.docx', icon: 'file-docx' },
    { format: 'csv', label: 'collection.ocrExport.csv', icon: 'file-spreadsheet' },
  ]
  const exportItems = $derived<ToolbarMenuItem[]>([
    { kind: 'heading', id: 'text', label: $currentLocale && t('collection.ocrExport.trigger') },
    ...TEXT_EXPORT_FORMATS.map((option) => ({
      id: option.format,
      label: $currentLocale && t(option.label),
      icon: option.icon,
      disabled: exporting,
      onselect: () => void handleExportText(option.format),
    })),
    { kind: 'separator', id: 'web' },
    {
      id: 'direct',
      label: $currentLocale && t('collection.publishWeb'),
      icon: 'send',
      disabled: exporting,
      onselect: () => void handleExportJson(true),
    },
    {
      id: 'manual',
      label: $currentLocale && t('collection.export'),
      icon: 'download',
      disabled: exporting,
      onselect: () => void handleExportJson(),
    },
  ])
  type ImportSummary = {
    imported: number
    skipped: number
    errors: string[]
    rejected: string[]
    alreadyImported: string[]
    openedTitle: string | null
  }
  let importSummary = $state<ImportSummary | null>(null)
  let importProgress = $state<ImportProgress | null>(null)
  let dragActive = $state(false)
  let unlistenDragDrop: (() => void) | null = null
  let unlistenAssetUpdate: (() => void) | null = null
  // Rust worker completion events that can change the pipeline counters.
  const PIPELINE_REFRESH_EVENTS = ['ocr:complete', 'nlp:complete', 'llm:complete']
  const unlistenPipelineEvents: Array<() => void> = []
  // Every Tauri subscription below resolves asynchronously (drag-drop takes
  // several IPC round-trips) and goes live on the Rust side before its
  // promise settles. A view destroyed in that window must release what
  // settles late and ignore what it still delivers, or the dead view keeps
  // handling events — a leaked drop handler imports every later drop once
  // more (drop-dup fix).
  let destroyed = false
  let itemsLoadRequestId = 0
  let itemAssetsLoadRequestId = 0
  // Where the viewport currently sits, in card rows. Thumbnail priority is
  // measured from here, so what the user is looking at is generated first.
  let lastCenterRow = 0
  let activeCollectionId: string | null = null

  // ── Analysis panel (right side) ──
  const MIN_PANEL_PCT = 20
  const MAX_PANEL_PCT = 50
  const DEFAULT_PANEL_PCT = 33

  // Back from a passage opened in Relaciones 3D brings the panel back as it
  // was left. Read once at mount from this collection's own history entry.
  const analysisRestore: CollectionAnalysisRestore | null = (() => {
    const current = navigation.current
    return current.name === 'collection' && current.id === collectionId
      ? (current.analysis ?? null)
      : null
  })()
  let analysisPanelOpen = $state(analysisRestore !== null)
  let analysisRefreshToken = $state(0)
  let analysisPanelWidth = $state(
    (() => {
      try {
        const stored = localStorage.getItem('entropia-collection-analysis-width')
        if (stored !== null) {
          const parsed = Number(stored)
          if (!isNaN(parsed)) {
            return Math.max(MIN_PANEL_PCT, Math.min(MAX_PANEL_PCT, parsed))
          }
        }
      } catch {}
      return DEFAULT_PANEL_PCT
    })()
  )

  let collectionShellEl: HTMLElement | undefined = $state()
  let panelDragCleanup: (() => void) | null = null

  function onResizeHandlePointerDown(e: PointerEvent) {
    e.preventDefault()

    const startX = e.clientX
    const startWidthPct = analysisPanelWidth
    const containerEl = collectionShellEl ?? document.body
    const containerWidth = containerEl.clientWidth

    let rafId: number | null = null
    let lastClientX = startX

    function onPointerMove(e: PointerEvent) {
      lastClientX = e.clientX
      if (rafId !== null) return
      rafId = requestAnimationFrame(() => {
        const deltaX = lastClientX - startX
        const deltaPct = (deltaX / containerWidth) * 100
        analysisPanelWidth = Math.max(
          MIN_PANEL_PCT,
          Math.min(MAX_PANEL_PCT, startWidthPct - deltaPct)
        )
        rafId = null
      })
    }

    function onPointerUp() {
      try {
        localStorage.setItem(
          'entropia-collection-analysis-width',
          String(Math.round(analysisPanelWidth))
        )
      } catch {}
      window.removeEventListener('pointermove', onPointerMove)
      window.removeEventListener('pointerup', onPointerUp)
      document.body.classList.remove('no-select')
      panelDragCleanup = null
    }

    document.body.classList.add('no-select')
    window.addEventListener('pointermove', onPointerMove)
    window.addEventListener('pointerup', onPointerUp)
    panelDragCleanup = onPointerUp
  }

  type ItemAssetMeta = {
    assetCount: number
    /** The same leaf assets as assetCount, split by media for the card chip. */
    pdfPageCount: number
    imageCount: number
    audioCount: number
    thumbnailUrl: string | null
    primaryAssetId: string | null
    primaryAssetPath: string | null
    primaryAssetType: string | null
    /** Variants this card was found as, when only a variant brought it in. */
    foundAs?: string[] | null
  }

  // `$navigation`, the subscription, not `navigation.current`: opening another
  // collection from the explorer reuses this view with a new id, and a plain
  // read would keep the first collection's name in the heading.
  let collectionTitle = $derived.by(() => {
    $currentLocale
    const current = $navigation.current
    return current.name === 'collection'
      ? current.collectionName
      : t('collection.documentsFallback')
  })

  // Collection-wide stats line (items | assets | OCR | embeddings | NER |
  // triples). These describe the whole collection, not the search-filtered
  // item list.
  let collectionStats = $state<CollectionStats | null>(null)
  let collectionStatsLoadRequestId = 0

  async function loadCollectionStats() {
    const requestId = ++collectionStatsLoadRequestId
    const store = getStore()
    // Feature-detect: tests and older stores may not expose the method.
    if (!store.items.getCollectionStats) return
    const started = performance.now()
    try {
      const stats = await store.items.getCollectionStats(collectionId)
      if (requestId !== collectionStatsLoadRequestId) return
      collectionStats = stats
    } catch (e) {
      if (requestId !== collectionStatsLoadRequestId) return
      console.warn('[CollectionView] Failed to load collection stats:', e)
      collectionStats = null
    } finally {
      lastStatsLoadMs = performance.now() - started
    }
  }

  // Pipeline events arrive once per processed page during a batch, and each
  // stats load scans the whole collection while holding the UI database
  // connection. Coalesce them: one pending refresh at a time, spaced by five
  // times what the last load took and never under 2 s, so a large collection
  // refreshes less often instead of stalling every other query.
  let lastStatsLoadMs = 0
  let statsRefreshTimer: ReturnType<typeof setTimeout> | null = null
  function scheduleCollectionStatsRefresh() {
    if (statsRefreshTimer !== null) return
    statsRefreshTimer = setTimeout(
      () => {
        statsRefreshTimer = null
        if (!destroyed) void loadCollectionStats()
      },
      Math.max(2000, lastStatsLoadMs * 5)
    )
  }

  // Media chips (pages/images/audios) show only when the collection actually
  // holds that media — a collection of audio recordings has no pages to
  // report. The processing chips (OCR, STT, Embed, NER, Triplets) always
  // show, zero included, because they describe pipeline coverage, not a
  // media inventory.
  let collectionStatsLabels = $derived.by(() => {
    $currentLocale
    if (!collectionStats) return []

    const itemsLabel =
      collectionStats.items === 1
        ? t('collection.pipelineCount.items.one', { count: collectionStats.items })
        : t('collection.pipelineCount.items.other', { count: collectionStats.items })

    const mediaLabels: string[] = []
    if (collectionStats.pdfPages > 0) {
      mediaLabels.push(
        collectionStats.pdfPages === 1
          ? t('collection.pipelineCount.assets.one', { count: collectionStats.pdfPages })
          : t('collection.pipelineCount.assets.other', { count: collectionStats.pdfPages })
      )
    }
    if (collectionStats.images > 0) {
      mediaLabels.push(
        collectionStats.images === 1
          ? t('collection.pipelineCount.images.one', { count: collectionStats.images })
          : t('collection.pipelineCount.images.other', { count: collectionStats.images })
      )
    }
    if (collectionStats.audios > 0) {
      mediaLabels.push(
        collectionStats.audios === 1
          ? t('collection.pipelineCount.audios.one', { count: collectionStats.audios })
          : t('collection.pipelineCount.audios.other', { count: collectionStats.audios })
      )
    }
    if (collectionStats.texts > 0) {
      mediaLabels.push(
        collectionStats.texts === 1
          ? t('collection.pipelineCount.texts.one', { count: collectionStats.texts })
          : t('collection.pipelineCount.texts.other', { count: collectionStats.texts })
      )
    }

    return [
      itemsLabel,
      ...mediaLabels,
      t('collection.pipelineCount.ocr', { count: collectionStats.ocr }),
      t('collection.pipelineCount.stt', { count: collectionStats.stt }),
      t('collection.pipelineCount.embed', { count: collectionStats.embeddings }),
      t('collection.pipelineCount.ner', { count: collectionStats.ner }),
      t('collection.pipelineCount.triples', { count: collectionStats.triples }),
    ]
  })

  // Cache itemId → { assetCount, thumbnailUrl, primaryAssetId, primaryAssetPath, primaryAssetType }
  //
  // A SvelteMap mutated in place, never reassigned. The previous
  // `itemAssetMeta = new Map(itemAssetMeta)` per batch copied the whole map on
  // every round of four, which measured 12.5M writes for a 10,000 document
  // collection — quadratic in the number of cards.
  const itemAssetMeta = new SvelteMap<string, ItemAssetMeta>()

  /** A queued thumbnail carries the item id so the finished URL can find its card. */
  type CardThumbnailRequest = ThumbnailRequest & { itemId: string }

  const thumbnailQueue = new ThumbnailQueue<CardThumbnailRequest>({
    // The file decides the renderer, not the asset type: a split PDF page is
    // typed 'pdf' but stored as a PNG, which the image path handles cheaply.
    generate: (path, assetId) =>
      /\.pdf$/i.test(path)
        ? generatePdfThumbnail(path, assetId)
        : generateImageThumbnail(path, assetId),
    onThumbnail: (request, thumbnailUrl) => {
      const current = itemAssetMeta.get(request.itemId)
      // The card may have been replaced by a different asset while the IPC call
      // was in flight — showing the old image would be worse than showing none.
      if (!current || current.primaryAssetPath !== request.path) return
      updateThumbnailMeta(itemAssetMeta, request.itemId, { thumbnailUrl })
    },
  })

  // ── Keyset pagination ──
  // The grid holds one page at a time and asks for the next as the viewport
  // approaches the end of what is loaded. `items` stays the render source so
  // the non-paginated fallback below keeps working unchanged.
  let pagination = $state<CollectionPaginationState>(createPaginationState())
  let scrollEl: HTMLElement | undefined = $state()
  let virtualGrid: { focusCard: (key: string | null) => void } | undefined = $state()
  let searchInputEl: HTMLInputElement | undefined = $state()

  // Grid geometry. These mirror the card's own CSS, and only seed the window
  // math: VirtualGrid measures a real card as soon as one is painted.
  const CARD_ROW_HEIGHT = 232
  const CARD_MIN_WIDTH = 260
  const CARD_GAP = 12
  // Our own import/delete notifications must not be mistaken for someone else
  // reordering the collection under us.
  let announcingOwnChange = false

  // Delete confirmation state
  let showDeleteConfirm = $state(false)
  let pendingDeleteItemId = $state<string | null>(null)
  let pendingDeleteItemLabel = $state<string | null>(null)
  let deleting = $state(false)
  let deleteError = $state<string | null>(null)

  function getItemAssetMeta(itemId: string): ItemAssetMeta {
    return (
      itemAssetMeta.get(itemId) ?? {
        assetCount: 0,
        pdfPageCount: 0,
        imageCount: 0,
        audioCount: 0,
        thumbnailUrl: null,
        primaryAssetId: null,
        primaryAssetPath: null,
        primaryAssetType: null,
      }
    )
  }

  function buildMetaFromSummary(summary: CollectionItemCardSummary): ItemAssetMeta {
    return {
      assetCount: summary.assetCount,
      pdfPageCount: summary.pdfPageCount ?? 0,
      imageCount: summary.imageCount ?? 0,
      audioCount: summary.audioCount ?? 0,
      thumbnailUrl: null,
      primaryAssetId: summary.primaryAssetId,
      primaryAssetPath: summary.primaryAssetPath,
      primaryAssetType: summary.primaryAssetType,
      foundAs: summary.foundAs ?? null,
    }
  }

  function applySummaries(summaries: CollectionItemCardSummary[]) {
    items = summaries.map(
      ({ assetCount, primaryAssetId, primaryAssetPath, primaryAssetType, foundAs, ...item }) => item
    )

    itemAssetMeta.clear()
    for (const summary of summaries) {
      itemAssetMeta.set(summary.id, buildMetaFromSummary(summary))
    }
  }

  async function refreshItemAssetMeta(itemIds: string[]) {
    const requestId = ++itemAssetsLoadRequestId
    if (itemIds.length === 0) return
    const store = getStore()
    for (const itemId of itemIds) {
      try {
        const assets: Asset[] = await store.assets.findByItem(itemId)
        if (requestId !== itemAssetsLoadRequestId) return
        // The asset count reflects viewable assets (pages/leaves). A parent that
        // owns page children is a container, not a counted asset — its children
        // are. Standalone assets (no children) count themselves.
        const parentIds = new Set(
          assets.filter((a) => a.parentAssetId).map((a) => a.parentAssetId as string)
        )
        const leafAssets = assets.filter((asset) => !parentIds.has(asset.id))
        const leafAssetCount = leafAssets.length
        // A split PDF page always carries type 'pdf' (splitPdfIntoPageAssets),
        // so the leaf's own type already tells its media apart — no separate
        // "is this a page" marker is needed once containers are excluded.
        const pdfPageCount = leafAssets.filter((a) => a.type === 'pdf').length
        const imageCount = leafAssets.filter((a) => a.type === 'image').length
        const audioCount = leafAssets.filter((a) => a.type === 'audio').length
        // Same rule as the card summary query and the viewer's opening asset.
        // It is always a root asset: generated PDF page images are not
        // independent collection assets.
        const primaryAsset = AssetRepo.primaryOf(assets)
        const imageAsset = primaryAsset?.type === 'image' ? primaryAsset : undefined
        // A PDF card shows its first page; ItemCard keeps the PDF icon until the
        // thumbnail arrives, or for good when Pdfium cannot render it.
        const pdfAsset = primaryAsset?.type === 'pdf' ? primaryAsset : undefined

        let thumbnailUrl: string | null = null
        let primaryAssetType: string | null = null

        if (imageAsset) {
          thumbnailUrl = await thumbnailQueue.load({
            assetId: imageAsset.id,
            path: imageAsset.path,
          })
          primaryAssetType = imageAsset.type
        } else if (pdfAsset) {
          thumbnailUrl = await thumbnailQueue.load({
            assetId: pdfAsset.id,
            path: pdfAsset.path,
          })
          primaryAssetType = pdfAsset.type
        } else {
          const thumbAsset = primaryAsset
          // Audio and text pages have no picture to show.
          const pictureless = thumbAsset?.type === 'audio' || thumbAsset?.type === 'text'
          thumbnailUrl = !pictureless && thumbAsset ? getAssetUrl(thumbAsset.path) : null
          primaryAssetType = thumbAsset?.type ?? null
        }

        itemAssetMeta.set(itemId, {
          assetCount: leafAssetCount,
          pdfPageCount,
          imageCount,
          audioCount,
          thumbnailUrl,
          primaryAssetId: primaryAsset?.id ?? null,
          primaryAssetPath: primaryAsset?.path ?? null,
          primaryAssetType,
        })
      } catch (e) {
        console.error('[CollectionView] Failed to load assets for item', itemId, e)
        // Non-fatal: item card shows placeholder
      }
    }
    if (requestId !== itemAssetsLoadRequestId) return
  }

  // Search filtering is delegated to the repo call in loadItems(); there is
  // no client-side filtering of the loaded items.
  function stripSummaryFields(summary: CollectionItemCardSummary): Item {
    const { assetCount, primaryAssetId, primaryAssetPath, primaryAssetType, foundAs, ...item } =
      summary
    return item
  }

  // One plan per query, reused across pages, so approximate search cannot
  // change the result set mid-scroll (collection-search-plan.ts).
  const searchPlanner = new CollectionSearchPlanner((query, options) =>
    getStore().fts.compileCardSearch(query, options)
  )

  async function fetchCollectionPage(cursor: ItemCursor | null): Promise<ItemPage> {
    return getStore().items.findCardSummariesPage!(collectionId, {
      cursor,
      limit: COLLECTION_PAGE_SIZE,
      search: await searchPlanner.planFor(searchQuery),
    })
  }

  /**
   * Project a new pagination state onto the grid. Only the rows appended since
   * `previousCount` get metadata and thumbnail work — re-running it over the
   * whole list would make every page cost more than the one before it.
   */
  function applyPageState(next: CollectionPaginationState, previousCount: number) {
    const fresh = next.items.slice(previousCount)
    if (fresh.length === 0) return

    items = next.items.map(stripSummaryFields)
    for (const summary of fresh) itemAssetMeta.set(summary.id, buildMetaFromSummary(summary))

    // Thumbnails are not queued here: handleWindowChange does it for whatever
    // the grid actually renders, which is the whole point of the queue.
  }

  async function requestNextPage() {
    const requestId = itemsLoadRequestId
    const previousCount = pagination.items.length

    await loadNextPage(
      pagination,
      ({ cursor }) => fetchCollectionPage(cursor),
      (next) => {
        if (requestId !== itemsLoadRequestId) return
        pagination = next
        applyPageState(next, previousCount)
      }
    )
  }

  /**
   * The rendered window moved. Thumbnail work follows the viewport from here:
   * anything queued for cards that are no longer on screen is dropped before it
   * costs an IPC call, and what is on screen is queued nearest-first.
   */
  function handleWindowChange(window: { startIndex: number; endIndex: number; centerRow: number }) {
    lastCenterRow = window.centerRow

    const requests: CardThumbnailRequest[] = []
    for (let index = window.startIndex; index < window.endIndex; index += 1) {
      const entry = items[index]
      if (!entry) continue

      const meta = itemAssetMeta.get(entry.id)
      // Images and PDFs get a rendered thumbnail; audio has no image.
      if (!meta || (meta.primaryAssetType !== 'image' && meta.primaryAssetType !== 'pdf')) continue
      if (!meta.primaryAssetId || !meta.primaryAssetPath) continue

      requests.push({
        itemId: entry.id,
        assetId: meta.primaryAssetId,
        path: meta.primaryAssetPath,
        row: index,
      })
    }

    thumbnailQueue.retainOnly(requests.map((request) => request.assetId))
    if (requests.length > 0) {
      thumbnailQueue.enqueueMany(requests, { centerRow: window.centerRow })
    }
  }

  function handleGridScroll() {
    if (!scrollEl) return

    const loadedRows = pagination.items.length
    const lastVisibleRow = visibleRowFromScroll({
      scrollTop: scrollEl.scrollTop,
      viewportHeight: scrollEl.clientHeight,
      scrollHeight: scrollEl.scrollHeight,
      loadedRows,
    })
    const firstVisibleRow = visibleRowFromScroll({
      scrollTop: scrollEl.scrollTop - scrollEl.clientHeight,
      viewportHeight: scrollEl.clientHeight,
      scrollHeight: scrollEl.scrollHeight,
      loadedRows,
    })

    // Re-rank whatever is still queued against where the user is now looking.
    // Anything already dispatched is left alone: that IPC call is already spent.
    lastCenterRow = Math.round((firstVisibleRow + lastVisibleRow) / 2)
    thumbnailQueue.reprioritize(lastCenterRow)

    if (
      !shouldLoadNextPage({
        lastVisibleRow,
        loadedRows,
        hasMore: pagination.hasMore,
        loadingPage: pagination.loadingPage,
        prefetchRows: PREFETCH_ROWS,
      })
    ) {
      return
    }

    void requestNextPage()
  }

  /**
   * Something changed the collection's ordering out from under us — a rename,
   * an import, a delete from another view. Every cursor derived from the old
   * ordering is now meaningless, so the only correct move is back to page 1.
   */
  function handleCollectionOrderChanged(event: Event) {
    if (announcingOwnChange) return

    const detail = (event as CustomEvent<DocumentExplorerCollectionChangedDetail>).detail
    if (!detail || detail.collectionId !== collectionId) return

    pagination = resetOnOrderKeyChange(pagination)
    if (scrollEl) scrollEl.scrollTop = 0
    void loadItems()
  }

  async function loadItems() {
    // An import from an earlier visit can settle after this view is gone.
    if (destroyed) return
    const requestId = ++itemsLoadRequestId
    try {
      loading = true
      error = null
      const store = getStore()

      if (typeof store.items.findCardSummariesPage === 'function') {
        // Page 1 again means every card the user could have been on is gone.
        // Focus has to land somewhere deliberate rather than on <body>.
        if (scrollEl?.contains(document.activeElement)) searchInputEl?.focus()

        pagination = createPaginationState()
        items = []
        itemAssetMeta.clear()
        // Same collection, new page 1: the queued work is stale but the
        // thumbnails already generated are still correct.
        thumbnailQueue.cancelAll()
        lastCenterRow = 0

        const firstPage = await fetchCollectionPage(null)
        if (requestId !== itemsLoadRequestId) return

        pagination = appendPage(pagination, firstPage)
        applyPageState(pagination, 0)
        void loadCollectionStats()
        return
      }

      const loadedSummaries = store.items.findCardSummariesByCollection
        ? await store.items.findCardSummariesByCollection(collectionId, searchQuery)
        : null
      const loadedItems = loadedSummaries
        ? []
        : searchQuery
          ? await store.items.searchByText(collectionId, searchQuery)
          : await store.items.findByCollection(collectionId)
      if (requestId !== itemsLoadRequestId) return
      if (loadedSummaries) {
        applySummaries(loadedSummaries)
      } else {
        items = loadedItems
        await refreshItemAssetMeta(items.map((i) => i.id))
      }
      void loadCollectionStats()
    } catch (e) {
      if (requestId !== itemsLoadRequestId) return
      error = e instanceof Error ? e.message : t('collection.error.load')
    } finally {
      if (requestId === itemsLoadRequestId) {
        loading = false
      }
    }
  }

  async function handleSearch(query: string) {
    searchQuery = query
    await loadItems()
  }

  async function handleClearSearch() {
    searchQuery = ''
    await loadItems()
  }

  function resetCollectionState() {
    itemsLoadRequestId++
    itemAssetsLoadRequestId++
    collectionStatsLoadRequestId++
    items = []
    itemAssetMeta.clear()
    thumbnailQueue.clear()
    lastCenterRow = 0
    pagination = createPaginationState()
    collectionStats = null
    searchQuery = ''
    closeExportDialog()
    webExportPaths = []
    publishResult = null
    socialSummary = null
    error = null
    importSummary = null
    importProgress = null
    dragActive = false
    showDeleteConfirm = false
    pendingDeleteItemId = null
    pendingDeleteItemLabel = null
    deleting = false
    deleteError = null
  }

  function notifyExplorerCollectionChanged(itemId?: string) {
    // dispatchEvent runs listeners synchronously, so this flag is enough to
    // keep our own announcement from triggering our own pagination reset.
    announcingOwnChange = true
    notifyDocumentExplorerCollectionChanged(collectionId, itemId)
    announcingOwnChange = false
  }

  function getImportStageLabel(stage: ImportStage) {
    switch (stage) {
      case 'creatingDocument':
        return t('collection.importSummary.stage.creatingDocument')
      case 'copyingFile':
        return t('collection.importSummary.stage.copyingFile')
      case 'savingDocument':
        return t('collection.importSummary.stage.savingDocument')
      case 'inspectingPdf':
        return t('collection.importSummary.stage.inspectingPdf')
      case 'renderingPdf':
        return t('collection.importSummary.stage.renderingPdf')
      case 'completed':
        return t('collection.importSummary.stage.completed')
    }
  }

  function isImportProgressMilestone(progress: ImportProgress) {
    const interval = Math.max(1, Math.ceil(progress.total / 10))
    return (
      progress.completed === 0 ||
      progress.completed === progress.total ||
      progress.completed % interval === 0
    )
  }

  function dismissImportSummary() {
    importSummary = null
    importProgress = null
  }

  /**
   * Runs the shared import engine (`$lib/collection-import`) against this
   * collection, then applies the view-only reaction: reload the item list,
   * announce the change, build the import summary banner and, on a single
   * clean import, auto-open the created item. Behavior matches the former
   * inline implementation exactly — only its location moved (T4, home-view),
   * so the same "Importar fuentes" dialog on Inicio can call the engine too.
   */
  /**
   * `expandFolders`: a picked folder or dropped paths may contain a
   * folder; its files are imported with their path inside it.
   */
  async function importClassifiedPaths(
    paths: string[],
    baseErrorMessage: string,
    expandFolders = false
  ) {
    const result = await importClassifiedPathsIntoCollection(paths, collectionId, {
      baseErrorMessage,
      expandFolders,
      onProgress: (progress) => {
        importProgress = progress
      },
    })

    if (result.classifiedCount === 0) {
      if (result.rejected.length > 0) {
        error = t('collection.error.unsupportedFormat', { files: result.rejected.join(', ') })
        importSummary = buildImportSummary(result)
      } else if (result.importErrors.length > 0) {
        // A dropped folder refused whole (too many files, unreadable).
        error = result.importErrors[0]!
      }
      return
    }

    await loadItems()
    notifyExplorerCollectionChanged()
    analysisRefreshToken++

    if (result.missingCollection && result.createdItems.length === 0) {
      // The backend refused with `not_found: no collection <id>`: it was deleted
      // on this device, or a delete from another one was applied by sync, while
      // this view still held its id. Say it plainly and tell the sidebar to
      // drop the row, instead of leaving a dead collection on screen. The
      // batch failed for this one reason, already said, so its per-file list
      // would only repeat the raw sentence.
      error = t('collection.error.collectionGone')
      importSummary = null
      importProgress = null
      window.dispatchEvent(new CustomEvent(DOCUMENT_EXPLORER_COLLECTIONS_CHANGED_EVENT))
      return
    }

    const opened = itemToOpen(result)

    importSummary = buildImportSummary(result)

    if (result.importErrors.length > 0 && result.createdItems.length === 0) {
      error = result.importErrors[0]!
    }

    if (opened) {
      navigation.navigate({
        name: 'item',
        collectionId,
        collectionName:
          navigation.current.name === 'collection'
            ? (navigation.current as { collectionName: string }).collectionName
            : '',
        itemId: opened.id,
        itemTitle: opened.title,
      })
    }
  }

  let pickingFiles = false

  async function handleImport(source: 'files' | 'folder' = 'files') {
    if (pickingFiles) return
    error = null

    // Open file picker — get raw paths BEFORE creating any items.
    // Choosing them is not importing yet: the notice waits for the answer.
    let selectedPaths: string[]
    pickingFiles = true
    try {
      if (source === 'folder') {
        const folder = await pickFolder()
        if (!folder) return
        selectedPaths = [folder]
      } else {
        selectedPaths = await pickFiles()
      }
    } catch (e) {
      error = formatImportStageError('Failed to import files', 'selecting files', e)
      return
    } finally {
      pickingFiles = false
    }

    if (selectedPaths.length === 0) return

    ownImporting = true
    importSummary = null
    importProgress = null
    const key = importKey
    await trackInflight(key, () =>
      importClassifiedPaths(selectedPaths, 'Failed to import files', source === 'folder')
    )
    ownImporting = false
  }

  /** Posts and news notes with their comments, from files already on disk. */
  async function handleImportSocial() {
    const picked = await openDialog({
      multiple: true,
      filters: [{ name: t('collection.social.filter'), extensions: ['json', 'js', 'csv'] }],
    })
    const paths = picked === null ? [] : Array.isArray(picked) ? picked : [picked]
    if (paths.length === 0) return
    const targetId = collectionId
    ownImporting = true
    error = null
    socialSummary = null
    socialReading = true
    try {
      const files = await Promise.all(
        paths.map(async (path) => ({
          name: path.split(/[\\/]/).pop() ?? path,
          text: new TextDecoder().decode(await readFile(path)),
        }))
      )
      const threads = parseSocialFiles(files)
      socialReading = false
      if (threads.length === 0) {
        error = t('collection.social.empty')
        return
      }
      const result = await trackInflight(importKey, () =>
        importSocialThreads(targetId, collectionTitle, threads)
      )
      if (targetId !== collectionId) return
      socialSummary = t('collection.social.done', {
        count: result.imported.length,
        comments: result.imported.reduce((sum, thread) => sum + thread.comments, 0),
        duplicates: result.duplicates,
      })
      if (result.failed.length > 0) {
        error = t('collection.social.failed', {
          count: result.failed.length,
          detail: result.failed.slice(0, 3).join(' · '),
        })
      }
      await loadItems()
      notifyExplorerCollectionChanged()
      analysisRefreshToken++
    } catch (e) {
      error =
        e instanceof UnknownSocialFormatError
          ? t('collection.social.unknown', { name: e.fileName })
          : t('collection.social.error', { message: e instanceof Error ? e.message : String(e) })
    } finally {
      ownImporting = false
      socialReading = false
    }
  }

  async function handleImportFromDroppedPaths(paths: string[]) {
    ownImporting = true
    error = null
    importSummary = null
    importProgress = null

    const key = importKey
    await trackInflight(key, () =>
      importClassifiedPaths(paths, 'Failed to import dropped files', true)
    )
    ownImporting = false
    dragActive = false
  }

  /**
   * The Internet Archive dialog finished into this collection (26b): reload
   * the item list and announce it exactly like a local import does.
   */
  async function handleIaImported() {
    showIaDialog = false
    await loadItems()
    notifyExplorerCollectionChanged()
    analysisRefreshToken++
  }

  async function handleAppImported(id: string) {
    showAppDialog = false
    // App packages belong to their batch collection, as in ImportSourcesFlow.
    let collectionName = t('collection.documentsFallback')
    try {
      const found = await getStore().collections.findById(id)
      if (found) collectionName = found.name
    } catch {
      // The name is best effort; the imported collection can still be opened.
    }
    navigation.navigate({ name: 'collection', id, collectionName })
  }

  function formatBytes(bytes: number): string {
    if (bytes < 1024) return `${bytes} B`
    const units = ['KB', 'MB', 'GB']
    let value = bytes / 1024
    let unit = 0
    while (value >= 1024 && unit < units.length - 1) {
      value /= 1024
      unit += 1
    }
    return `${formatNumber(value, { maximumFractionDigits: value >= 10 ? 0 : 1 })} ${units[unit]}`
  }

  /** Opens the dialog and weighs the files, so the size is seen before deciding. */
  async function handleExportJson(publishing = false) {
    const preparation = ++exportPreparation
    exportPublishing = publishing
    showExportDialog = true
    publishAccount = null
    if (publishing) {
      // Only asks, never opens the browser: not connected yet, the line just stays out.
      // ponytail: the sites list carries the account; a whoami route if the web adds one.
      void listWebSites(collectionId)
        .then((sites) => {
          if (preparation === exportPreparation) publishAccount = sites.cuenta
        })
        .catch(() => {})
    }
    exportIncludeAssets = false
    exportIncludeAiKey = false
    exportEstimate = null
    exportAiConfig = null
    exportPrepareFailed = false
    estimatingExport = true
    // The key is read fresh each time, and only here: nothing automatic carries it.
    const [estimate, aiConfig] = await Promise.allSettled([
      estimateCollectionEmbeddedAssets(getStore(), collectionId),
      loadExportAiConfig(t('collection.exportDialog.aiKeyName')),
    ])
    // Closed or reopened meanwhile: a stale answer must not fill it in.
    if (preparation !== exportPreparation) return
    if (estimate.status === 'fulfilled') exportEstimate = estimate.value
    else exportPrepareFailed = true
    // Published, the pictures are what people come to see: they go unless unticked.
    if (publishing && (exportEstimate?.assetCount ?? 0) > 0) exportIncludeAssets = true
    if (aiConfig.status === 'fulfilled') exportAiConfig = aiConfig.value
    estimatingExport = false
  }

  function closeExportDialog() {
    exportPreparation++
    showExportDialog = false
    exportIncludeAiKey = false
    exportAiConfig = null
  }

  async function handleExportConfirm() {
    const options = {
      includeAssetData: exportIncludeAssets,
      aiConfig: exportIncludeAiKey ? exportAiConfig : null,
      aiConfigFilenameMarker: t('collection.exportDialog.aiKeyFilenameMarker'),
    }
    const exportedId = collectionId
    closeExportDialog()
    webExportPaths = []
    try {
      ownExporting = true
      error = null
      const store = getStore()
      const result = await trackInflight(exportKey, () =>
        exportCollectionById(store, exportedId, options)
      )
      // Cancelled save dialog: nothing was written, nothing to report.
      if (!result?.paths.length || exportedId !== collectionId) return
      webExportPaths = result.paths
      const warnings: string[] = []
      if (result.skippedAssetIds.length > 0) {
        warnings.push(
          t('collection.exportDialog.skippedAssets', { count: result.skippedAssetIds.length })
        )
      }
      if (result.oversizedItemIds.length > 0) {
        warnings.push(
          t('collection.exportDialog.oversizedItems', { count: result.oversizedItemIds.length })
        )
      }
      if (warnings.length > 0) error = warnings.join(' ')
    } catch (e) {
      error = e instanceof Error ? e.message : 'Failed to export collection'
    } finally {
      ownExporting = false
    }
  }

  async function handlePublishConfirm() {
    const includeAssetData = exportIncludeAssets
    const publishedId = collectionId
    closeExportDialog()
    webExportPaths = []
    publishResult = null
    let last: PublishedCollection | null = null
    let documents = 0
    try {
      ownExporting = true
      error = null
      const result = await whileSending(
        { kind: 'collection', id: publishedId, name: collectionTitle },
        (update) =>
          trackInflight(exportKey, () =>
            exportCollectionById(getStore(), publishedId, {
              includeAssetData,
              publish: async (json, part) => {
                update({ part: part ?? undefined, sent: 0, total: 0 })
                const sent = await publishToEntropiaWeb(json, () => update({ connecting: true }))
                documents += sent.documentos
                last = sent
                // Building the next part shows as preparing, not as the site saving.
                update({ sent: 0, total: 0 })
              },
            })
          )
      )
      const published = last as PublishedCollection | null
      if (!published || publishedId !== collectionId) return
      publishResult = { ...published, documentos: documents }
      const warnings: string[] = []
      if (result && result.skippedAssetIds.length > 0) {
        warnings.push(
          t('collection.publish.skippedAssets', { count: result.skippedAssetIds.length })
        )
      }
      if (result && result.oversizedItemIds.length > 0) {
        warnings.push(
          t('collection.exportDialog.oversizedItems', { count: result.oversizedItemIds.length })
        )
      }
      if (warnings.length > 0) error = warnings.join(' ')
    } catch (e) {
      const message = e instanceof Error ? e.message : String(e)
      error =
        message === 'entropia_web_connect_timeout'
          ? t('collection.publish.timeout')
          : t('collection.publish.error', { message })
    } finally {
      ownExporting = false
    }
  }

  async function handleExportText(format: CollectionOcrExportFormat) {
    textExportSavedPath = null
    try {
      ownExporting = true
      error = null
      // A cancelled save dialog resolves to null and is not reported.
      textExportSavedPath = await trackInflight(exportKey, () =>
        exportCollectionOcrText(getStore(), collectionId, format)
      )
    } catch (e) {
      error =
        e instanceof CollectionOcrExportEmptyError
          ? t('collection.ocrExport.empty')
          : t('collection.ocrExport.error')
    } finally {
      ownExporting = false
    }
  }

  // ---------------------------------------------------------------------------
  // Asset deletion flow
  // ---------------------------------------------------------------------------

  /**
   * Extract just the filename from a full native path.
   */
  function extractFilename(nativePath: string): string {
    return getAssetPathLabel(nativePath) || t('collection.unknownFile')
  }

  /** Open the delete confirmation dialog for an item and all its assets. */
  function handleDeleteClick(itemId: string) {
    const meta = getItemAssetMeta(itemId)
    pendingDeleteItemId = itemId
    pendingDeleteItemLabel =
      items.find((item) => item.id === itemId)?.title ??
      (meta.primaryAssetPath ? extractFilename(meta.primaryAssetPath) : itemId)
    showDeleteConfirm = true
    deleteError = null
  }

  /** Cancel the delete confirmation dialog. */
  function handleDeleteCancel() {
    showDeleteConfirm = false
    pendingDeleteItemId = null
    pendingDeleteItemLabel = null
    deleteError = null
  }

  /** Delete the item represented by the card, including every associated asset. */
  async function handleDeleteConfirm() {
    if (!pendingDeleteItemId) return

    deleting = true
    deleteError = null

    const store = getStore()
    const itemId = pendingDeleteItemId

    // The Rust service deletes the rows in one transaction and the files after
    // the commit, so the renderer no longer touches them.
    let dbCleanupFailed = false
    try {
      await store.items.deleteWithCascade(itemId)
    } catch (e) {
      // Log DB error but do NOT block UI update
      const message = e instanceof Error ? e.message : String(e)
      console.error('[CollectionView] DB cleanup failed:', message)
      deleteError = t('collection.error.fileRemovedDbFailed', { message })
      dbCleanupFailed = true
    }

    analysisRefreshToken++

    if (dbCleanupFailed) {
      await loadItems()
      notifyExplorerCollectionChanged(itemId)
      deleting = false
      return
    }

    // Only once the DB cascade actually landed: the early return above for
    // a failed cleanup skips this, leaving any history entry for the item
    // (and its pages) in place.
    workspace.forgetItem(itemId)

    // Step 3: Update UI after confirmed DB cleanup.
    // Work out where focus should land before the row disappears: once the row
    // is gone the grid has no way to know which card the user was on, because
    // confirming in the dialog already moved focus out of the grid.
    const removedIndex = items.findIndex((i) => i.id === itemId)
    const focusAfterDelete = items[removedIndex + 1]?.id ?? items[removedIndex - 1]?.id ?? null

    items = items.filter((i) => i.id !== itemId)
    itemAssetMeta.delete(itemId)
    pagination = {
      ...pagination,
      items: pagination.items.filter((row) => row.id !== itemId),
    }

    notifyExplorerCollectionChanged(itemId)
    void tick().then(() => virtualGrid?.focusCard(focusAfterDelete))

    // Step 4: Close only on full success.
    handleDeleteCancel()
    deleting = false
  }

  $effect(() => {
    if (collectionId === activeCollectionId) return

    activeCollectionId = collectionId
    resetCollectionState()
    void loadItems()
  })

  onMount(() => {
    // An import started on an earlier visit: list its items once it ends.
    void whenInflightSettles(importKey)?.then(() => loadItems())
    // Consume the restore: a later Back into this entry (after leaving some
    // other way) must not bring back a stale camera.
    const current = navigation.current
    if (analysisRestore && current.name === 'collection' && current.analysis) {
      navigation.replace({ ...current, analysis: null })
    }
    window.addEventListener(
      DOCUMENT_EXPLORER_COLLECTION_CHANGED_EVENT,
      handleCollectionOrderChanged
    )

    getCurrentWebview()
      .onDragDropEvent((event: { payload: DragDropEvent }) => {
        if (destroyed) return
        // Tauri's drag-drop event is webview-wide: every mounted pane's
        // CollectionView receives every drop. Attribute it to the pane
        // whose rect actually contains the drop position, falling back to
        // the active pane (spec, Hazards) — otherwise both panes would
        // import the same file and both would show a drag highlight.
        const position = 'position' in event.payload ? event.payload.position : null
        if (
          position &&
          resolveDropPaneId(
            position,
            currentPaneRects(),
            workspace.activeTabId,
            window.devicePixelRatio || 1
          ) !== paneId
        ) {
          return
        }

        if (event.payload.type === 'enter') {
          dragActive = true
          return
        }

        if (event.payload.type === 'over') {
          dragActive = true
          return
        }

        if (event.payload.type === 'leave') {
          dragActive = false
          return
        }

        if (event.payload.type !== 'drop') {
          return
        }

        dragActive = false
        void handleImportFromDroppedPaths(event.payload.paths)
      })
      .then((unlisten: () => void) => {
        if (destroyed) unlisten()
        else unlistenDragDrop = unlisten
      })

    // Listen for asset image updates from ItemView (crop, rotate, erase, undo).
    // When an image is edited, the asset path changes to a new versioned file.
    // We must invalidate the cached thumbnail URL so the card shows the latest
    // version instead of a stale browser-cached image.
    listen<{ itemId: string; assetId: string; path: string }>('asset:image-updated', (event) => {
      if (destroyed) return
      const { itemId: updatedItemId } = event.payload
      // Invalidate the cached metadata for this item so the thumbnail
      // is regenerated with the new path (which includes a cache-busting
      // version number since edits create new files).
      void refreshItemAssetMeta([updatedItemId])
    })
      .then((unlisten) => {
        if (destroyed) unlisten()
        else unlistenAssetUpdate = unlisten
      })
      .catch((e: unknown) => {
        console.warn('[CollectionView] Failed to subscribe to asset:image-updated:', e)
      })

    // Keep the header stats line fresh while the Rust workers process
    // OCR, embeddings, NER, or triples in the background.
    for (const eventName of PIPELINE_REFRESH_EVENTS) {
      listen(eventName, () => {
        if (destroyed) return
        scheduleCollectionStatsRefresh()
      })
        .then((unlisten) => {
          if (destroyed) unlisten()
          else unlistenPipelineEvents.push(unlisten)
        })
        .catch((e: unknown) => {
          console.warn(`[CollectionView] Failed to subscribe to ${eventName}:`, e)
        })
    }
  })

  onDestroy(() => {
    destroyed = true
    // A late first page must not start a stats scan on the shared UI connection.
    itemsLoadRequestId++
    if (statsRefreshTimer !== null) clearTimeout(statsRefreshTimer)
    window.removeEventListener(
      DOCUMENT_EXPLORER_COLLECTION_CHANGED_EVENT,
      handleCollectionOrderChanged
    )
    unlistenDragDrop?.()
    unlistenAssetUpdate?.()
    for (const unlisten of unlistenPipelineEvents) unlisten()
    panelDragCleanup?.()
  })
</script>

<div
  class="collection-shell"
  bind:this={collectionShellEl}
  style="grid-template-columns: 1fr auto {analysisPanelOpen
    ? `var(--space-2) ${analysisPanelWidth}%`
    : ''}"
>
  <div
    class={['collection-view page-shell', { 'drag-active': dragActive }]}
    bind:this={scrollEl}
    data-testid="collection-scroll"
    onscroll={handleGridScroll}
  >
    <section class="page-header collection-view__header">
      <div class="page-header__content">
        <span class="page-header__eyebrow">{$currentLocale && t('collection.active')}</span>
        <h1>{collectionTitle}</h1>
        <p>{$currentLocale && t('collection.subtitle')}</p>
        {#if collectionStatsLabels.length > 0}
          <div class="collection-view__pipeline">
            {#each collectionStatsLabels as label (label)}
              <StatusBadge variant="neutral" size="sm">{label}</StatusBadge>
            {/each}
          </div>
        {/if}
      </div>

      <div class="page-toolbar collection-toolbar">
        <div class="collection-toolbar__search">
          <SearchBar
            placeholder={$currentLocale && t('collection.searchPlaceholder')}
            clearAriaLabel={$currentLocale && t('collection.searchClear')}
            inputRef={(el) => (searchInputEl = el)}
            onsearch={handleSearch}
            onclear={handleClearSearch}
          />
        </div>
        <ToolbarMenu label={importLabel} items={importItems} align="end">
          {#snippet trigger(props)}
            <Button
              {...props}
              variant="primary"
              iconOnly
              aria-label={importLabel}
              title={importLabel}
              disabled={importing}
            >
              <ActionIcon name="import" size={20} />
            </Button>
          {/snippet}
        </ToolbarMenu>
        <ToolbarMenu label={exportLabel} items={exportItems} align="end">
          {#snippet trigger(props)}
            <Button
              {...props}
              variant="secondary"
              iconOnly
              aria-label={exportLabel}
              title={exportLabel}
              disabled={exporting}
            >
              <ActionIcon name="export" size={20} />
            </Button>
          {/snippet}
        </ToolbarMenu>
      </div>
    </section>

    {#if error}
      <p class="surface-message surface-message--error">{error}</p>
    {/if}

    {#if ownSending}
      {const percent = $derived(sendingPercent(ownSending))}
      <div class="collection-publish-progress" role="status">
        <p class="surface-message">{ownSendingLabel}</p>
        <ProgressBar
          size="sm"
          value={percent ?? 0}
          indeterminate={percent === null || percent === 100}
          label={ownSendingLabel}
        />
      </div>
    {/if}

    {#if publishResult}
      <div class="collection-text-export-notice">
        <p class="surface-message surface-message--success" role="status">
          {t('collection.publish.done', {
            project: publishResult.proyecto,
            count: publishResult.documentos,
          })}
        </p>
        <Button
          variant="secondary"
          size="sm"
          onclick={() => void openExternalUrl(publishResult?.url ?? '')}
        >
          {t('collection.publish.open')}
        </Button>
        <IconButton
          size="sm"
          variant="ghost"
          label={t('collection.ocrExport.dismiss')}
          title={t('collection.ocrExport.dismiss')}
          onclick={() => (publishResult = null)}
        >
          <ActionIcon name="close" size={14} />
        </IconButton>
      </div>
    {/if}

    {#if webExportPaths.length > 0}
      <div class="collection-text-export-notice">
        <p class="surface-message surface-message--success" role="status">
          {webExportPaths.length === 1
            ? t('collection.exportDialog.saved', { path: webExportPaths[0] ?? '' })
            : t('collection.exportDialog.savedParts', {
                count: webExportPaths.length,
                path: (webExportPaths[0] ?? '').replace(/[\\/][^\\/]*$/, ''),
              })}
        </p>
        <Button
          variant="secondary"
          size="sm"
          onclick={() => void openExternalUrl(ENTROPIA_WEB_IMPORT_URL)}
        >
          {t('collection.exportDialog.openWeb')}
        </Button>
        <IconButton
          size="sm"
          variant="ghost"
          label={t('collection.ocrExport.dismiss')}
          title={t('collection.ocrExport.dismiss')}
          onclick={() => (webExportPaths = [])}
        >
          <ActionIcon name="close" size={14} />
        </IconButton>
      </div>
    {/if}

    {#if socialStatus}
      <p class="surface-message" role="status">{socialStatus}</p>
    {/if}

    {#if socialSummary}
      <div class="collection-text-export-notice">
        <p class="surface-message surface-message--success" role="status">{socialSummary}</p>
        <IconButton
          size="sm"
          variant="ghost"
          label={t('collection.ocrExport.dismiss')}
          title={t('collection.ocrExport.dismiss')}
          onclick={() => (socialSummary = null)}
        >
          <ActionIcon name="close" size={14} />
        </IconButton>
      </div>
    {/if}

    {#if textExportSavedPath}
      <div class="collection-text-export-notice">
        <p class="surface-message surface-message--success" role="status">
          {t('collection.ocrExport.saved', { path: textExportSavedPath })}
        </p>
        <IconButton
          size="sm"
          variant="ghost"
          label={t('collection.ocrExport.dismiss')}
          title={t('collection.ocrExport.dismiss')}
          onclick={() => (textExportSavedPath = null)}
        >
          <ActionIcon name="close" size={14} />
        </IconButton>
      </div>
    {/if}

    {#if importing || importSummary}
      <section class="import-summary" aria-label={t('collection.importSummary.title')}>
        <div class="import-summary__header">
          <div class="import-summary__heading">
            <strong>
              {importing
                ? t('collection.importSummary.importingTitle')
                : t('collection.importSummary.title')}
            </strong>
            {#if !importing && importSummary}
              <Button variant="secondary" size="sm" onclick={dismissImportSummary}>
                {t('collection.importSummary.dismiss')}
              </Button>
            {/if}
          </div>
          <span>
            {#if importing}
              {t('collection.importSummary.importingDescription')}
            {:else if importSummary && (importSummary.errors.length > 0 || importSummary.rejected.length > 0)}
              {t('collection.importSummary.partialFailure')}
            {:else if importSummary && importSummary.alreadyImported.length > 0}
              {t('collection.importSummary.alreadyInCollection')}
            {:else if importSummary?.openedTitle}
              {t('collection.importSummary.opened', { title: importSummary.openedTitle })}
            {:else}
              {t('collection.importSummary.reviewCollection')}
            {/if}
          </span>
        </div>

        {#if importing && importProgress}
          <div class="import-progress">
            <ProgressBar
              value={importProgress.completed}
              max={importProgress.total}
              label={t('collection.importSummary.progressBar')}
              aria-describedby="collection-import-progress-description-{paneId}"
            />
            <p id="collection-import-progress-description-{paneId}" class="import-summary__detail">
              {t('collection.importSummary.progressDescription', {
                completed: importProgress.completed,
                total: importProgress.total,
              })}
            </p>
            <p class="import-summary__detail">
              {t('collection.importSummary.currentFile', {
                name: importProgress.currentFileName ?? t('collection.unknownFile'),
              })}
            </p>
            <p class="import-summary__detail">
              {t('collection.importSummary.currentStage', {
                stage: getImportStageLabel(importProgress.stage),
              })}
            </p>
            {#if importing}
              <dl class="import-summary__counts">
                <div>
                  <dt>{t('collection.importSummary.imported')}</dt>
                  <dd>{importProgress.imported}</dd>
                </div>
                <div>
                  <dt>{t('collection.importSummary.failed')}</dt>
                  <dd>{importProgress.failed}</dd>
                </div>
                <div>
                  <dt>{t('collection.importSummary.skipped')}</dt>
                  <dd>{importProgress.skipped}</dd>
                </div>
              </dl>
            {/if}
            {#if isImportProgressMilestone(importProgress)}
              <p class="visually-hidden" aria-live="polite" aria-atomic="true">
                {t('collection.importSummary.progressMilestone', {
                  completed: importProgress.completed,
                  total: importProgress.total,
                })}
              </p>
            {/if}
          </div>
        {/if}

        {#if !importing && importSummary}
          <dl class="import-summary__counts">
            <div>
              <dt>{t('collection.importSummary.imported')}</dt>
              <dd>{importSummary.imported}</dd>
            </div>
            <div>
              <dt>{t('collection.importSummary.skipped')}</dt>
              <dd>{importSummary.skipped}</dd>
            </div>
            <div>
              <dt>{t('collection.importSummary.errors')}</dt>
              <dd>{importSummary.errors.length}</dd>
            </div>
          </dl>

          {#if importSummary.rejected.length > 0}
            <p class="import-summary__detail">
              {t('collection.importSummary.skippedFiles', {
                files: importSummary.rejected.join(', '),
              })}
            </p>
          {/if}
          {#if importSummary.alreadyImported.length > 0}
            <p class="import-summary__detail">
              {t('collection.importSummary.alreadyImported', {
                files: importSummary.alreadyImported.join(', '),
              })}
            </p>
          {/if}
          {#if importSummary.errors.length > 0}
            <ul class="import-summary__errors">
              {#each importSummary.errors as importErrorLine, index (index)}
                <li class="import-summary__detail import-summary__detail--error">
                  {importErrorLine}
                </li>
              {/each}
            </ul>
          {/if}
        {/if}
      </section>
    {/if}

    {#if dragActive}
      <div class="drop-hint">{t('collection.dropHint')}</div>
    {/if}

    {#if loading}
      <p class="surface-message surface-message--center">{t('collection.loading')}</p>
    {:else if items.length === 0}
      <div class="surface-message surface-message--center empty">
        <p>
          {searchQuery ? t('collection.emptySearch') : t('collection.empty')}
        </p>
        {#if !searchQuery}
          <!-- The header's import is an unlabeled icon; an empty collection
               names the action where its message asks for it. -->
          <Button variant="primary" onclick={() => void handleImport()} disabled={importing}>
            <ActionIcon name="import" size={16} />
            {t('collection.import')}
          </Button>
        {/if}
      </div>
    {:else}
      <VirtualGrid
        bind:this={virtualGrid}
        {items}
        getKey={(item) => item.id}
        scrollElement={scrollEl}
        rowHeight={CARD_ROW_HEIGHT}
        minColumnWidth={CARD_MIN_WIDTH}
        gap={CARD_GAP}
        ariaLabel={$currentLocale && t('collection.gridAria')}
        onwindowchange={handleWindowChange}
      >
        {#snippet item(entry)}
          {const meta = $derived(getItemAssetMeta(entry.id))}
          <ItemCard
            id={entry.id}
            title={entry.title}
            assetCount={meta.assetCount}
            countLabel={meta.primaryAssetType === 'text'
              ? t('collection.social.card', { count: Math.max(meta.assetCount - 1, 0) })
              : buildDocumentCountLabel(
                  {
                    pdfPageCount: meta.pdfPageCount,
                    imageCount: meta.imageCount,
                    audioCount: meta.audioCount,
                  },
                  t
                )}
            thumbnailPath={meta.thumbnailUrl ?? undefined}
            primaryAssetType={(meta.primaryAssetType as
              'image' | 'pdf' | 'audio' | 'text' | undefined) ?? undefined}
            note={meta.foundAs?.length
              ? t('collection.foundAs', { words: meta.foundAs.join(', ') })
              : undefined}
            onclick={() =>
              navigation.navigate({
                name: 'item',
                collectionId,
                collectionName:
                  navigation.current.name === 'collection'
                    ? (navigation.current as { collectionName: string }).collectionName
                    : '',
                itemId: entry.id,
                itemTitle: entry.title,
              })}
            onDelete={() => handleDeleteClick(entry.id)}
          />
        {/snippet}
      </VirtualGrid>
    {/if}

    {#if pagination.pageError}
      <div class="page-continuation page-continuation--error" role="alert">
        <p class="page-continuation__message">{pagination.pageError}</p>
        <Button
          variant="secondary"
          size="sm"
          data-testid="collection-page-retry"
          onclick={() => void requestNextPage()}
        >
          {$currentLocale && t('collection.retryPage')}
        </Button>
      </div>
    {:else if pagination.loadingPage}
      <p class="page-continuation" data-testid="collection-page-loading">
        {$currentLocale && t('collection.loadingMore')}
      </p>
    {/if}

    {#if showAppDialog}
      <AppPackageImportDialog
        onClose={() => (showAppDialog = false)}
        onImported={handleAppImported}
      />
    {/if}

    {#if showIaDialog}
      <InternetArchiveDialog
        initialCollectionId={collectionId}
        onClose={() => (showIaDialog = false)}
        onImported={handleIaImported}
      />
    {/if}

    <!-- Export options modal -->
    {#if showExportDialog}
      <ConfirmDialog
        title={t(exportPublishing ? 'collection.publishWeb' : 'collection.exportDialog.title')}
        titleId="export-modal-title"
        message={t(
          exportPublishing ? 'collection.publish.message' : 'collection.exportDialog.message'
        )}
        cancelLabel={t('collections.cancel')}
        confirmLabel={t(
          exportPublishing ? 'collection.publish.confirm' : 'collection.exportDialog.confirm'
        )}
        confirmDisabled={exporting || (exportPublishing && estimatingExport)}
        oncancel={closeExportDialog}
        onconfirm={exportPublishing ? handlePublishConfirm : handleExportConfirm}
      >
        {#if exportPublishing && publishAccount}
          <p class="export-option__hint">
            {t('collection.publish.account', { email: publishAccount })}
          </p>
        {/if}
        <Checkbox
          bind:checked={exportIncludeAssets}
          disabled={(exportEstimate?.assetCount ?? 0) === 0}
        >
          {t(
            exportPublishing
              ? 'collection.publish.includeAssets'
              : 'collection.exportDialog.includeAssets'
          )}
        </Checkbox>
        <p class="export-option__hint">
          {#if estimatingExport}
            {t('collection.exportDialog.estimating')}
          {:else if exportPrepareFailed}
            {t('collection.exportDialog.prepareError')}
          {:else if !exportEstimate || exportEstimate.assetCount === 0}
            {t('collection.exportDialog.noAssets')}
          {:else}
            {t(
              exportPublishing ? 'collection.publish.estimate' : 'collection.exportDialog.estimate',
              {
                count: exportEstimate.assetCount,
                size: formatBytes(exportEstimate.encodedBytes),
              }
            )}
          {/if}
        </p>
        {#if exportIncludeAssets && exportBatchCount > 1}
          <p class="export-option__warning">
            {t(
              exportPublishing
                ? 'collection.publish.splitNotice'
                : 'collection.exportDialog.splitNotice',
              { count: exportBatchCount }
            )}
          </p>
        {/if}
        {#if exportIncludeAssets && (exportEstimate?.oversizedItemIds.length ?? 0) > 0}
          <p class="export-option__warning">
            {t('collection.exportDialog.oversizedItems', {
              count: exportEstimate?.oversizedItemIds.length ?? 0,
            })}
          </p>
        {/if}
        {#if !exportPublishing}
          <div class="export-option--spaced">
            <Checkbox bind:checked={exportIncludeAiKey} disabled={!exportAiConfig}>
              {t('collection.exportDialog.includeAiKey')}
            </Checkbox>
          </div>
          {#if !estimatingExport && !exportAiConfig}
            <p class="export-option__hint">{t('collection.exportDialog.noAiKey')}</p>
          {:else if exportIncludeAiKey}
            <p class="export-option__warning">{t('collection.exportDialog.aiKeyWarning')}</p>
          {/if}
        {/if}
      </ConfirmDialog>
    {/if}

    <!-- Delete confirmation modal -->
    {#if showDeleteConfirm}
      <ConfirmDialog
        title={t('collection.deleteItemTitle')}
        titleId="delete-modal-title"
        message={t('collection.deleteItemMessage', { name: pendingDeleteItemLabel ?? '' })}
        error={deleteError}
        cancelLabel={t('collections.cancel')}
        confirmLabel={t('collections.deleteConfirm')}
        confirmAriaLabel={t('collection.deleteItemAria')}
        variant="destructive"
        confirming={deleting}
        cancelDisabled={deleting}
        oncancel={handleDeleteCancel}
        onconfirm={handleDeleteConfirm}
      />
    {/if}
  </div>

  <!-- Analysis panel toggle -->
  <IconButton
    variant="edge"
    label={analysisPanelOpen
      ? $currentLocale && t('collectionAnalysis.toggleClose')
      : $currentLocale && t('collectionAnalysis.toggleOpen')}
    title={analysisPanelOpen
      ? $currentLocale && t('collectionAnalysis.toggleClose')
      : $currentLocale && t('collectionAnalysis.toggleOpen')}
    onclick={() => {
      analysisPanelOpen = !analysisPanelOpen
    }}
  >
    <ActionIcon name={analysisPanelOpen ? 'chevron-right' : 'chevron-left'} size={14} />
  </IconButton>

  {#if analysisPanelOpen}
    <div
      class="resize-handle"
      role="separator"
      aria-orientation="vertical"
      aria-label={$currentLocale && t('collectionAnalysis.resizeAria')}
      onpointerdown={onResizeHandlePointerDown}
    ></div>

    <div class="collection-analysis-panel-slot">
      <CollectionAnalysisPanel
        {collectionId}
        refreshToken={analysisRefreshToken}
        restore={analysisRestore}
      />
    </div>
  {/if}
</div>

<style>
  .export-option--spaced {
    margin-top: var(--space-3);
  }

  .export-option__hint,
  .export-option__warning {
    margin: var(--space-1) 0 0;
    font-size: var(--font-size-xs);
    color: var(--color-text-muted);
  }

  .export-option__warning {
    color: var(--color-warning);
  }

  .collection-publish-progress {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
  }

  .collection-text-export-notice {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    min-width: 0;
  }

  .collection-text-export-notice .surface-message {
    flex: 1 1 auto;
    min-width: 0;
    overflow-wrap: anywhere;
  }

  .collection-shell {
    display: grid;
    /* grid-template-columns set via inline style */
    gap: var(--space-3);
    height: 100%;
    min-height: 0;
  }

  .collection-view {
    min-height: 0;
    overflow-y: auto;
  }

  .resize-handle {
    width: var(--space-2);
    position: relative;
    cursor: col-resize;
    margin-block-start: var(--space-4);
    margin-block-end: var(--space-4);
  }

  .resize-handle::before {
    content: '';
    position: absolute;
    top: 0;
    bottom: 0;
    left: 50%;
    transform: translateX(-50%);
    width: 1px;
    background-color: var(--color-border);
    transition:
      background-color var(--duration-base) ease,
      width var(--duration-base) ease;
  }

  .resize-handle:hover::before {
    background-color: var(--color-text-muted);
    width: var(--space-0-5);
  }

  @media (prefers-reduced-motion: reduce) {
    .resize-handle::before {
      transition: none;
    }
  }

  :global(body.no-select),
  :global(body.no-select *) {
    cursor: col-resize !important;
    user-select: none !important;
    -webkit-user-select: none !important;
  }

  .collection-toolbar {
    flex-wrap: nowrap;
    min-width: 0;
    flex: 1 1 380px;
  }

  .collection-view__pipeline {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-2);
  }

  .collection-toolbar__search {
    min-width: 0;
    flex: 1;
  }

  /* One stretched cell: the analysis panel fills the slot on both axes and
     can still shrink below its content, so it scrolls inside. */
  .collection-analysis-panel-slot {
    display: grid;
    grid-template: minmax(0, 1fr) / minmax(0, 1fr);
    min-height: 0;
    margin-block-start: var(--space-2);
    margin-block-end: var(--space-4);
  }

  .empty {
    min-height: 220px;
    align-content: center;
    gap: var(--space-4);
  }

  /* The continuation row sits under the grid and never displaces it: a failed
     page must not push the rows the user already has out from under them. */
  .page-continuation {
    display: flex;
    align-items: center;
    justify-content: center;
    gap: var(--space-3);
    padding: var(--space-4);
    color: var(--color-text-muted);
  }

  .page-continuation--error {
    color: var(--color-danger);
  }

  .page-continuation__message {
    margin: 0;
    color: inherit;
  }

  .drop-hint {
    padding: var(--space-4);
    border: 1px dashed color-mix(in srgb, var(--color-accent) 44%, transparent);
    border-radius: var(--radius-surface);
    color: var(--color-text-secondary);
    text-align: center;
    background: var(--color-surface-sunken);
  }

  .collection-view.drag-active {
    outline: 1px dashed var(--color-primary);
    outline-offset: var(--space-2);
    border-radius: var(--radius-surface);
  }

  /* Keyed to this pane's own width (the `pane` container WorkPane.svelte
     establishes), not the window: a split pane is rarely the window's width,
     so a viewport query never stretched this toolbar inside a narrow pane.
     Same 720px breakpoint, so a single pane behaves exactly as before. */
  @container pane (max-width: 720px) {
    .collection-toolbar {
      width: 100%;
      flex-basis: auto;
      gap: var(--space-2);
    }
  }

  .import-summary {
    display: grid;
    gap: var(--space-3);
    padding: var(--space-3);
    border: 1px solid color-mix(in srgb, var(--color-accent) 24%, transparent);
    border-radius: var(--radius-surface);
    background: color-mix(in srgb, var(--color-surface) 92%, var(--color-accent));
  }

  .import-summary__header {
    display: grid;
    gap: var(--space-1);
    color: var(--color-text-secondary);
  }

  .import-summary__heading {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-2);
  }

  .import-summary__header strong {
    color: var(--color-text-primary);
  }

  .import-summary__errors {
    display: grid;
    gap: var(--space-1);
    margin: 0;
    padding-left: var(--space-4);
  }

  .import-progress {
    display: grid;
    gap: var(--space-2);
  }

  .visually-hidden {
    position: absolute;
    width: 1px;
    height: 1px;
    padding: 0;
    margin: -1px;
    overflow: hidden;
    clip: rect(0, 0, 0, 0);
    white-space: nowrap;
    border: 0;
  }

  .import-summary__counts {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-2);
    margin: 0;
  }

  .import-summary__counts div {
    min-width: 96px;
    padding: var(--space-2);
    border-radius: var(--radius-control);
    background: var(--color-surface-sunken);
  }

  .import-summary__counts dt {
    color: var(--color-text-secondary);
    font-size: var(--font-size-xs);
  }

  .import-summary__counts dd {
    margin: 0;
    color: var(--color-text-primary);
    font-weight: var(--font-weight-semibold);
  }

  .import-summary__detail {
    margin: 0;
    color: var(--color-text-secondary);
  }

  .import-summary__detail--error {
    color: var(--color-danger);
  }
</style>
