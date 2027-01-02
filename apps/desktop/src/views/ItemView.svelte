<script lang="ts">
  import { fromAction } from 'svelte/attachments'
  import { getStore } from '$lib/db'
  import { HELP_BUBBLE_ANCHOR_GAP_PX, HELP_BUBBLE_SIZE_PX } from '$lib/help-bubble'
  import { openingAssetIndex, visibleAssets } from '$lib/asset-visibility'
  import { deleteAssetFile, duplicateAssetFile, getAssetUrl } from '$lib/file-import'
  import {
    DebouncedMetadataPersistor,
    buildTechnicalMetadata,
    assetBreadcrumbLabel,
    getAssetPathLabel,
    getAssetTypeLabel,
    normalizeMetadataKey,
    parseImportedFileMetadata,
    parseMetadataRecord,
    parseWebCaptureProvenance,
    type ImportedFileMetadata,
  } from '$lib/item-metadata'
  import {
    appendImageEditUndoEntry,
    createImageEditUndoEntry,
    createImageUpdatedPayload,
    discardLatestImageEditUndoEntry,
    getLatestImageEditUndoEntry,
    isImageUpdateFromAnotherView,
    updateAssetPathInList,
    type ImageEditUndoEntry,
    type ImageUpdatedPayload,
  } from '$lib/item-view-image-edit'
  import {
    DebouncedAnnotationPersistor,
    loadViewerAnnotationsForAsset,
    toAnnotationPersistenceInputs,
  } from '$lib/item-view-annotation-persistence'
  import {
    buildManualEntityCreatePayload,
    buildManualEntityUpdatePayload,
    normalizeManualEntityValue,
    type EditableEntityType,
  } from '$lib/item-view-entities'
  import {
    canCancelDelete,
    getNextExpandedNoteId,
    getNoteStateAfterDelete,
    loadNotesForAssetScope,
  } from '$lib/item-view-notes'
  import { FtsSearchController, getHighlightTerms } from '$lib/item-view-search'
  import { fetchSearchSnippets, type ItemFtsResult } from '$lib/search-snippets'
  import { DebouncedAssetTextPersistor } from '$lib/item-view-text-persistence'
  import { LatestRequestGuard } from '$lib/item-view-load-guards'
  import {
    getActiveLlmTarget,
    getErrorMessage,
    isLlmCorrectOcrJob,
    isLlmSummaryJob,
    isLlmTriplesJob,
    runScopedLlmAction,
    selectOcrCorrectionAssetId,
  } from '$lib/item-view-llm-orchestration'
  import {
    cropAnnotations,
    normalizeAnnotationsForAsset,
    normalizedToPixels,
    rotateAnnotations,
  } from '$lib/item-view-geometry'
  import ItemSearchPanel from './ItemSearchPanel.svelte'
  import SimilarAssetPreviewDialog from './SimilarAssetPreviewDialog.svelte'
  import ItemMetadataPanel from './ItemMetadataPanel.svelte'
  import ItemNotesPanel from './ItemNotesPanel.svelte'
  import ItemLayoutPanel from './ItemLayoutPanel.svelte'
  import AssetProcessHistory from './AssetProcessHistory.svelte'
  import ItemTextPanel from './ItemTextPanel.svelte'
  import ItemAnalysisPanel from './ItemAnalysisPanel.svelte'
  import ItemMapViewer from './ItemMapViewer.svelte'
  import ItemAssetPanel from './ItemAssetPanel.svelte'
  import SocialThreadView from './SocialThreadView.svelte'
  import { readSocialThread } from '$lib/social-import'
  import OccurrenceStepper from './OccurrenceStepper.svelte'
  import {
    locateOccurrences,
    type OccurrencePassage,
    type OccurrenceTarget,
  } from '$lib/relation-occurrences'
  import {
    buildLayoutBlockViews,
    countLayoutBlocksByFilter,
    createLayoutBoxDraft,
    filterBlocksByPage,
    filterRegionsByPage,
    filterLayoutBlocksByType,
    findLayoutBlockById,
    getLayoutInteractionStateFromBlockId,
    getLayoutInteractionStateFromRegionId,
    getBlockCountByPage,
    getLayoutByAsset,
    getPagesFromLayout,
    LAYOUT_BLOCK_FILTERS,
    LAYOUT_DRAFT_BLOCK_ID,
    LAYOUT_DRAFT_REGION_ID,
    layoutBlockIdForIndex,
    pruneLayoutInteractionSelectionState,
    reocrLayoutBlock,
    type LayoutBlockEditMode,
    type LayoutBlockFilterId,
    type LayoutBoxDraft,
  } from '$lib/layouts'
  import {
    checkLayoutVersion,
    layoutRerunMode,
    V4_LAYOUT_MODEL,
    type LayoutVersionCheck,
    type LayoutVersionVerdict,
  } from '$lib/layout-version'
  import { checkExtractionVersion } from '$lib/extraction-version'
  import LayoutVersionNotice from '../components/LayoutVersionNotice.svelte'
  import OtherVersionNotice from '../components/OtherVersionNotice.svelte'
  import ImageVersionsPanel from '../components/ImageVersionsPanel.svelte'
  import { assetHasImageVersions, type ImageVersion } from '$lib/image-versions'
  import { runPendingAssetJob } from '$lib/item-view-media-jobs'
  import {
    clearInflight,
    isInflight,
    llmJobKey,
    markInflight,
    nlpJobKey,
    transcriptionJobKey,
  } from '$lib/inflight.svelte'
  import { recordAssetProcess, type RendererProcess } from '$lib/asset-history'
  import {
    OcrStore,
    extractText,
    extractionIsEditedByHand,
    localOcrhInfo,
    nativeTextAvailable,
    restoreNativeText,
    type OcrMode,
  } from '$lib/ocr'
  import {
    TranscriptionStore,
    restoreTranscriptionVersion,
    transcribeAudio,
    transcribeDictation,
    type TranscriptVersion,
  } from '$lib/transcription'
  import {
    NlpStore,
    indexFts,
    embedAsset,
    extractEntities,
    extractEntitiesForAsset,
    similarAssets as fetchSimilarAssets,
    type SimilarAsset,
  } from '$lib/nlp'
  import {
    LlmStore,
    llmSummarize,
    llmExtractTriples,
    llmSummarizeAsset,
    llmCorrectOcrAsset,
    llmCanRestoreOriginalOcrAsset,
    llmRestoreOriginalOcrAsset,
    llmExtractTriplesAsset,
    llmIsAvailable,
    llmOcrCorrectionEngine,
    type OcrCorrectionEngine,
    llmGetResult,
    llmGetResults,
  } from '$lib/llm'
  import { GeoStore, geocodeEntity } from '$lib/geo'
  import {
    OCR_ACTIVE_TASKS_BATCH_SIZE,
    processingAssetActiveTask,
    processingAssetsActiveOcr,
    type AssetActiveTask,
  } from '$lib/batch-processing'
  import {
    clearOcrAllPagesRun,
    loadOcrAllPagesRun,
    planOcrAllPages,
    reconstructOcrAllPagesRun,
    restoreRememberedOcrAllPagesRun,
    saveOcrAllPagesRun,
    summarizeOcrAllPages,
    type OcrAllPagesRun,
  } from '$lib/ocr-all-pages'
  import { correctionErrorMessage, correctionNoticeMessage } from '$lib/ocr-correction-messages'
  import {
    ActionIcon,
    Button,
    ConfirmDialog,
    IconButton,
    PageJump,
    Panel,
    TabButton,
    TabList,
    isNoteHtmlEffectivelyEmpty,
    tooltip,
  } from '@entropia/ui'
  import type { MapMarker } from '@entropia/ui'
  import { onMount, onDestroy, untrack } from 'svelte'
  import { listen, emit } from '@tauri-apps/api/event'
  import { invoke } from '@tauri-apps/api/core'
  import { getNavigation } from '$lib/pane-context'
  import { rightPanelOnArrival } from '$lib/navigation'
  import { registerEscapeInterceptor } from '$lib/keyboard'
  import { LOCAL_ML } from '$lib/capabilities'
  import { chosenOcrlEngine } from '$lib/settings'
  import { dictationHelp } from '$lib/dictation-help'
  import {
    DOCUMENT_ASSET_DELETED_EVENT,
    DOCUMENT_EXPLORER_COLLECTION_CHANGED_EVENT,
    DOCUMENT_EXPLORER_ASSET_SELECTED_EVENT,
    type DocumentAssetDeletedDetail,
    type DocumentExplorerAssetDetail,
    type DocumentExplorerCollectionChangedDetail,
  } from '$lib/document-explorer'
  import { formatNumber, locale, t, type I18nKey, type I18nParams } from '$lib/i18n'
  import {
    docOrientationModelStatus,
    downloadDocOrientationModel,
    listenDocOrientationDownloadProgress,
    needsOrientationDownload,
    type PreprocessResult,
    preprocessImage,
    summarizePreprocess,
    downloadUvdocModel,
    listenUvdocDownloadProgress,
    unwarpImage,
    uvdocModelStatus,
  } from '$lib/image-preprocess'
  import type { Item, Asset, Collection, Note } from '@entropia/store'
  import type {
    Entity,
    ViewerAnnotation,
    ViewerLayoutRegion,
    EditTool,
    ImageEditResult,
  } from '@entropia/ui'
  import { AssetRepo, TranscriptionRepo } from '@entropia/store'

  const navigation = getNavigation()

  const isDev = import.meta.env.DEV

  type PdfCropResult = {
    path: string
    size: number
  }

  // ── Sidebar resize ──
  const MIN_SIDEBAR_PCT = 20
  const MAX_SIDEBAR_PCT = 50
  const DEFAULT_SIDEBAR_PCT = 33

  let sidebarWidth = $state(
    (() => {
      try {
        const stored = localStorage.getItem('entropia-sidebar-width')
        if (stored !== null) {
          const parsed = Number(stored)
          if (!isNaN(parsed)) {
            return Math.max(MIN_SIDEBAR_PCT, Math.min(MAX_SIDEBAR_PCT, parsed))
          }
        }
      } catch {}
      return DEFAULT_SIDEBAR_PCT
    })()
  )

  let itemViewEl: HTMLElement | undefined = $state()
  let dragCleanup: (() => void) | null = null

  function selectAssetById(assetId: string | null | undefined) {
    if (!assetId) return false
    const nextIndex = assets.findIndex((asset) => asset.id === assetId)
    if (nextIndex < 0) return false
    if (selectedAssetIndex !== nextIndex) {
      selectedAssetIndex = nextIndex
    }
    return true
  }

  /** The asset pager jumps straight to the target, like its arrows: the same
      `selectedAssetIndex` the Documento, Texto extraído and side panels read. */
  function goToAssetPage(target: number) {
    selectedAssetIndex = Math.min(Math.max(target, 1), assets.length) - 1
  }

  function getSelectedAssetBreadcrumbLabel(asset: Asset) {
    return assetBreadcrumbLabel(asset, item?.title ?? '', (page) =>
      t('item.pageBreadcrumb', { page })
    )
  }

  function onResizeHandlePointerDown(e: PointerEvent) {
    e.preventDefault()

    const startX = e.clientX
    const startWidthPct = sidebarWidth
    const containerEl = itemViewEl ?? document.querySelector('.item-view') ?? document.body
    const containerWidth = (containerEl as HTMLElement).clientWidth

    let rafId: number | null = null
    let lastClientX = startX

    function onPointerMove(e: PointerEvent) {
      lastClientX = e.clientX
      if (rafId !== null) return
      rafId = requestAnimationFrame(() => {
        const deltaX = lastClientX - startX
        const deltaPct = (deltaX / containerWidth) * 100
        sidebarWidth = Math.max(
          MIN_SIDEBAR_PCT,
          Math.min(MAX_SIDEBAR_PCT, startWidthPct - deltaPct)
        )
        rafId = null
      })
    }

    function onPointerUp() {
      try {
        localStorage.setItem('entropia-sidebar-width', String(Math.round(sidebarWidth)))
      } catch {}
      window.removeEventListener('pointermove', onPointerMove)
      window.removeEventListener('pointerup', onPointerUp)
      document.body.classList.remove('no-select')
      dragCleanup = null
    }

    document.body.classList.add('no-select')
    window.addEventListener('pointermove', onPointerMove)
    window.addEventListener('pointerup', onPointerUp)
    dragCleanup = onPointerUp
  }

  let { itemId, collectionId }: { itemId: string; collectionId: string } = $props()

  let item = $state<Item | null>(null)
  let assets = $state<Asset[]>([])
  let collection = $state<Collection | null>(null)
  let notes = $state<Note[]>([])
  let loading = $state(true)
  let error = $state<string | null>(null)
  /** Review notice for a correction committed with much more text than the
   *  OCR, kept with its page so another page never shows it. */
  let correctionNotice = $state<{ assetId: string; message: string } | null>(null)
  const currentLocale = locale
  const translate = $derived.by(() => {
    $currentLocale
    return (key: I18nKey, params?: I18nParams) => t(key, params)
  })
  let selectedAssetIndex = $state(0)
  let lastHandledNavigationAssetId: string | null = null
  let savingMetadata = $state(false)
  let annotations = $state<ViewerAnnotation[]>([])
  let selectedAnnotationId = $state<string | null>(null)
  let annotationTool = $state<'select' | 'rectangle' | 'underline'>('select')
  let annotationColor = $state('var(--color-accent)')
  let annotationSaveError = $state<string | null>(null)
  let editError = $state<string | null>(null)

  // Only a layout that belongs to the file on screen is ever held here: the
  // boxes, the block list and the box editor all read it. A stored layout that
  // was computed on another version of the image stays in the database and is
  // described by `staleLayout` instead.
  let assetLayout = $state<Awaited<ReturnType<typeof getLayoutByAsset>>>(null)
  let staleLayout = $state<{
    assetId: string
    /** `layouts.model`: the engine to run again. */
    model: string
    verdict: Extract<LayoutVersionVerdict, { status: 'other_version' }>
  } | null>(null)
  // The OCR text is kept whatever file it was read from. This only says that
  // the text on screen was read from another version of the image.
  let staleText = $state<{
    assetId: string
    /** `extractions.method`: the engine to run again. */
    method: string
  } | null>(null)
  // A user-requested OCR waiting for the person to accept that it replaces
  // corrections made by hand.
  let pendingOcrRerun = $state<{ assetId: string; mode: OcrMode } | null>(null)
  // A user-requested OCRH that would run on the CPU (~15 min per page),
  // waiting for the person to accept the wait (R17).
  let pendingCpuOcrh = $state<{ assetId: string; editedByHand: boolean } | null>(null)
  // "Every page" with OCRH on the CPU, waiting for the same acceptance — asked
  // once for the whole document, not once per page. Keeps the forced-OCR opt-in
  // the click carried.
  let pendingCpuOcrhAllPages = $state<{ forced: boolean } | null>(null)
  // The last "every page" request, followed live until it ends and is closed.
  let ocrAllPagesRun = $state<OcrAllPagesRun | null>(null)
  const provisionalNotices = new WeakSet<OcrAllPagesRun>()
  // A run being planned and admitted right now, before its pages are known:
  // the notice and the locked buttons appear at the click, not after every
  // page is admitted. Cleared when the run takes over or planning ends.
  let ocrAllPagesStarting = $state<OcrMode | null>(null)
  // The engine each page was last sent with, so only that button shows the
  // work running: the OCR state itself does not say which engine reads.
  let ocrRequestedModes = $state<Record<string, OcrMode>>({})
  // Pages last sent by an "all pages" run rather than on their own: that run's
  // indicators show their work, so the page's own beam and bar stay still.
  let ocrSentByAllPages = $state<Record<string, boolean>>({})
  // A version chosen in the versions panel, waiting for the person to accept
  // that the annotations of the image may not match it.
  let pendingVersionSwitch = $state<{ assetId: string; version: ImageVersion } | null>(null)
  // Whether the OCR text of an asset was last written by hand. Read from the
  // process history when the asset is selected (a promise until it answers)
  // and kept current by this view's own writers, so that a click on an OCR
  // button is answered at once.
  const ocrTextEditedByHand = new Map<string, boolean | Promise<boolean>>()
  function loadOcrTextEditedByHand(assetId: string) {
    const answer = extractionIsEditedByHand(assetId).then(
      (edited) => edited === true,
      (e: unknown) => {
        // Not knowing is no reason to replace corrections without asking.
        console.warn('[ItemView] Could not tell whether the text was edited by hand:', e)
        return true
      }
    )
    ocrTextEditedByHand.set(assetId, answer)
    void answer.then((edited) => {
      // A writer of this view may have settled it while the history was read.
      if (ocrTextEditedByHand.get(assetId) === answer) ocrTextEditedByHand.set(assetId, edited)
    })
  }
  let layoutLoading = $state(false)
  let layoutError = $state<string | null>(null)
  let showLayout = $state(false)
  let layoutTypeFilter = $state<LayoutBlockFilterId>('all')
  let layoutHoveredBlockId = $state<string | null>(null)
  let layoutSelectedBlockId = $state<string | null>(null)
  let layoutHoveredRegionId = $state<string | null>(null)
  let layoutSelectedRegionId = $state<string | null>(null)
  // Manual layout correction: the box being adjusted (or drawn beside a block)
  // before GLM-OCR recognizes it. Nothing is persisted until "Reconocer".
  let layoutBoxDraft = $state<LayoutBoxDraft | null>(null)
  let layoutBoxBusy = $state(false)
  let layoutLabelBusy = $state(false)
  let failedLabelBlock = $state.raw<typeof selectedLayoutBlock>(null)
  let layoutBoxMessage = $state<{ tone: 'success' | 'warning' | 'error'; text: string } | null>(
    null
  )
  const itemLoadGuard = new LatestRequestGuard()
  const layoutLoadGuard = new LatestRequestGuard()
  const textVersionLoadGuard = new LatestRequestGuard()
  const externalEditLoadGuard = new LatestRequestGuard()
  // Names this view in the `asset:image-updated` events it emits, so that it
  // can tell them from the ones another pane on the same asset emits.
  const viewInstanceId = crypto.randomUUID()
  // Bumped when another pane edited the asset on screen: the viewer state of
  // this one is reloaded from the archive.
  let externalEditEpoch = $state(0)
  const notesLoadGuard = new LatestRequestGuard()
  const selectedAssetStateLoadGuard = new LatestRequestGuard()
  const entitiesLoadGuard = new LatestRequestGuard()
  const geoMarkersLoadGuard = new LatestRequestGuard()
  const triplesLoadGuard = new LatestRequestGuard()
  const similarAssetsLoadGuard = new LatestRequestGuard()
  const assetEmbeddedLoadGuard = new LatestRequestGuard()
  const ftsIndexedLoadGuard = new LatestRequestGuard()
  const ftsSearchLoadGuard = new LatestRequestGuard()
  const llmSummaryLoadGuard = new LatestRequestGuard()
  const ocrRestoreStateLoadGuards = new Map<string, LatestRequestGuard>()
  function ocrRestoreStateLoadGuardFor(assetId: string): LatestRequestGuard {
    const existing = ocrRestoreStateLoadGuards.get(assetId)
    if (existing) return existing
    const guard = new LatestRequestGuard()
    ocrRestoreStateLoadGuards.set(assetId, guard)
    return guard
  }
  let viewerPage = $state(1)
  let viewerTotalPages = $state(1)

  // Image edit state
  let editTool = $state<EditTool>('none')
  let imageVersion = $state(0)

  let editHistories = $state<
    Record<string, { undo: ImageEditUndoEntry[]; redo: ImageEditUndoEntry[] }>
  >({})
  const viewerPageStates = new Map<string, ImageEditUndoEntry>()
  let annotationsLoading = $state(false)
  let undoStack = $derived.by(() => editHistories[selectedAssetId ?? '']?.undo ?? [])
  let redoStack = $derived.by(() => editHistories[selectedAssetId ?? '']?.redo ?? [])
  let editInProgress = $state(false)
  // "Preprocesar": the status check, the model download and the run, as one busy span.
  type PageProcessing = 'preprocess' | 'unwarp'
  let pendingPdfProcessing = $state<PageProcessing | null>(null)
  let preprocessBusy = $state(false)
  let preprocessConsent = $state<{ assetId: string; bytes: number } | null>(null)
  let preprocessDownloadPct = $state<number | null>(null)
  let preprocessMessage = $state<{ assetId: string; text: string } | null>(null)
  let unwarpBusy = $state(false)
  let unwarpConsent = $state<{ assetId: string; bytes: number } | null>(null)
  let unwarpDownloadPct = $state<number | null>(null)
  let unwarpMessage = $state<{ assetId: string; text: string } | null>(null)
  let undoInProgress = $state(false)
  let duplicateAssetInProgress = $state(false)
  let canUndo = $derived(
    undoStack.length > 0 &&
      !annotationsLoading &&
      !editInProgress &&
      !undoInProgress &&
      !duplicateAssetInProgress
  )
  let canRedo = $derived(
    redoStack.length > 0 &&
      !annotationsLoading &&
      !editInProgress &&
      !undoInProgress &&
      !duplicateAssetInProgress
  )
  let lastSelectedAssetId = $state<string | null>(null)
  let lastViewerHistoryPage = $state(1)

  // OCR state — plain TS class, updated via Tauri events
  const ocrStore = new OcrStore({
    onComplete: (assetId, _method, createdPageAssetCount) => {
      ocrTextEditedByHand.set(assetId, false)
      const nextEditedText = new Map(ocrEditedText)
      nextEditedText.delete(assetId)
      ocrEditedText = nextEditedText
      const nextCorrectedAssets = new Set(ocrCorrectedAssets)
      nextCorrectedAssets.delete(assetId)
      ocrCorrectedAssets = nextCorrectedAssets
      const nextRestorableAssets = new Set(ocrRestorableAssets)
      nextRestorableAssets.delete(assetId)
      ocrRestorableAssets = nextRestorableAssets
      ocrRestoreStateLoadGuardFor(assetId).next()
      ocrTick++

      if (selectedAsset && selectedAsset.id === assetId) {
        if (createdPageAssetCount) {
          // GLM PDF OCR created child pages; reload so they become selectable.
          void loadData()
        }
        void reloadSelectedAssetPersistedState({ layout: true })
        void reloadTextVersionForAsset(selectedAsset)
        void loadNativeRestoreAvailability(selectedAsset)
      }
    },
  })
  // Reactive tick counter: incremented on every OCR event to force Svelte re-evaluation
  let ocrTick = $state(0)
  // Queue snapshots may finish after live events for the same page.
  let ocrEventSequence = 0
  const lastOcrEvent = new Map<string, number>()
  let selectedOcrProbe: { id: string; result: Promise<AssetActiveTask | null> } | null = null
  // Edited text per asset — tracks user corrections to OCR output
  let ocrEditedText = $state(new Map<string, string>())

  // Transcription state — mirrors OcrStore pattern for audio assets
  const transcriptionStore = new TranscriptionStore()
  let transcriptionTick = $state(0)

  let transEditedText = $state(new Map<string, string>())

  const PERSIST_IDLE_MS = 500
  // Refresh FTS and embeddings only after the user has
  // been idle for a moment following a manual text correction.
  const REANALYSIS_IDLE_MS = 1500

  // Debounce timers per asset for downstream NLP reprocessing after user inactivity.
  const assetReanalysisTimers = new Map<string, ReturnType<typeof setTimeout>>()

  /**
   * After a manual OCR/transcription edit is persisted, re-run the local
   * search and embeddings for that asset. Debounced so rapid
   * keystrokes coalesce into a single reanalysis pass. This is Pro-local: Lite
   * delegates post-edit reprocessing to the backend, but Pro runs it on the
   * frontend because all inference happens locally.
   */
  function scheduleAssetReanalysis(assetId: string) {
    const existing = assetReanalysisTimers.get(assetId)
    if (existing) clearTimeout(existing)

    const timer = setTimeout(async () => {
      const jobs: Array<[string, () => Promise<unknown>]> = [
        ['fts', () => indexFts(itemId)],
        ['embed', () => embedAsset(itemId, assetId)],
      ]

      try {
        const results = await Promise.allSettled(jobs.map(([, run]) => run()))
        results.forEach((result, index) => {
          const jobName = jobs[index]?.[0] ?? 'unknown'
          if (result.status === 'rejected') {
            console.error(`[ItemView] Post-edit ${jobName} failed`, result.reason)
          }
        })
      } finally {
        assetReanalysisTimers.delete(assetId)
      }
    }, REANALYSIS_IDLE_MS)

    assetReanalysisTimers.set(assetId, timer)
  }

  function cancelAllAssetReanalysis() {
    for (const timer of assetReanalysisTimers.values()) {
      clearTimeout(timer)
    }
    assetReanalysisTimers.clear()
  }

  const ocrTextPersistor = new DebouncedAssetTextPersistor({
    delayMs: PERSIST_IDLE_MS,
    persist: (assetId, text) =>
      invoke('update_extraction_text_cmd', { assetId, textContent: text }),
    afterPersist: (assetId) => {
      // Keep search and similarity data current after the edit settles.
      scheduleAssetReanalysis(assetId)
    },
    onError: (error) => {
      console.error('[ItemView] Failed to persist OCR correction:', error)
    },
  })

  const isOcrProcessing = (assetId: string | null | undefined) => {
    if (!assetId) return false
    const state = getOcrState(assetId)
    return state.status === 'pending' || state.status === 'running'
  }

  const transcriptionTextPersistor = new DebouncedAssetTextPersistor({
    delayMs: PERSIST_IDLE_MS,
    persist: (assetId, text) =>
      invoke('update_transcription_text_cmd', { assetId, textContent: text }),
    afterPersist: (assetId) => {
      scheduleAssetReanalysis(assetId)
    },
    onError: (error) => {
      console.error('[ItemView] Failed to persist transcription correction:', error)
    },
  })

  const annotationPersistor = new DebouncedAnnotationPersistor({
    delayMs: PERSIST_IDLE_MS,
    persist: async (assetId, page, nextAnnotations) => {
      const saved = await persistAnnotations(assetId, page, nextAnnotations)
      if (!saved) throw new Error('Failed to persist annotations')
    },
    onError: (error) => {
      console.error('[ItemView] Failed to persist annotations:', error)
    },
  })

  /** Save manual OCR edits; search data refreshes after successful persistence. */
  function schedulePersist(assetId: string, text: string) {
    ocrTextPersistor.schedule(assetId, text)
  }

  /** Save manual transcription edits; search data refreshes after successful persistence. */
  function scheduleTranscriptionPersist(assetId: string, text: string) {
    transcriptionTextPersistor.schedule(assetId, text)
  }

  /**
   * Makes a previous transcript current again (finding 14). A pending edit is
   * saved first, so it becomes a version instead of overwriting the restored
   * text a moment later; search data refreshes as after an edit.
   */
  async function handleRestoreTranscriptVersion(assetId: string, version: TranscriptVersion) {
    await transcriptionTextPersistor.flushAndWait(assetId)
    await restoreTranscriptionVersion(version.id)
    const transcription = await getStore().transcriptions.findByAsset(assetId)
    if (transcription) {
      transEditedText.set(assetId, transcription.textContent)
      transcriptionStore._updateState(assetId, {
        status: 'done',
        progress: 100,
        text: transcription.textContent,
        language: transcription.language ?? undefined,
        durationMs: transcription.durationMs ?? undefined,
        segmentsCount: transcription.segments
          ? TranscriptionRepo.parseSegments(transcription.segments).length
          : 0,
        editedByHand: false,
        warning: undefined,
      })
      transcriptionTick++
    }
    scheduleAssetReanalysis(assetId)
  }

  // NLP state — mirrors OcrStore pattern
  const nlpStore = new NlpStore()
  let nlpTick = $state(0)
  let entities = $state<Entity[]>([])
  let newEntityValue = $state('')
  let newEntityType = $state<EditableEntityType>('organization')
  let editingEntityId = $state<string | null>(null)
  let editingEntityValue = $state('')
  let entityActionError = $state<string | null>(null)
  let similarAssets = $state<SimilarAsset[]>([])
  let previewedSimilarAsset = $state<SimilarAsset | null>(null)
  let ftsQuery = $state('')
  let ftsResults = $state<ItemFtsResult[]>([])
  let ftsSearching = $state(false)
  let ftsSearchError = $state<string | null>(null)
  let ftsIndexedRows = $state<number | null>(null)
  // Whether the persisted artefacts already exist, which is what tells an
  // untouched document from a processed one. Job status cannot: it resets to
  // idle on every reload.
  let ftsIndexed = $state(false)
  let assetEmbedded = $state(false)
  let ftsDebug = $state<{
    rawQuery: string
    sanitizedQuery: string
    strategy: 'empty' | 'strict' | 'relaxed'
    matchCount: number
    hydratedCount: number
    resultIds: string[]
  } | null>(null)
  let triples = $state<Array<{ id: string; subject: string; predicate: string; object: string }>>(
    []
  )
  let tripleActionError = $state<string | null>(null)
  let rightPanelTab = $state<
    'notes' | 'text' | 'analysis' | 'map' | 'search' | 'layout' | 'metadata'
  >('notes')
  let rightPanelOpen = $state(true)
  let itemTextPanel: ReturnType<typeof ItemTextPanel> | undefined = $state()
  const metadataEditorLabels = $derived.by(() => {
    $currentLocale
    return {
      keyPlaceholder: translate('item.metadataKeyPlaceholder'),
      valuePlaceholder: translate('item.metadataValuePlaceholder'),
      removeFieldAria: translate('item.metadataRemoveField'),
      addField: translate('item.metadataAddField'),
      fieldLabel: translate('item.metadataFieldLabel'),
      valueLabel: translate('item.metadataValueLabel'),
      emptyText: translate('item.metadataEmpty'),
    }
  })

  const documentViewerLabels = $derived.by(() => {
    $currentLocale
    return {
      imageAlt: translate('item.viewerImageAlt'),
      imageOverlayAriaLabel: translate('item.viewerImageOverlay'),
      audioSkipBack: translate('item.audioSkipBack'),
      audioPlay: translate('item.audioPlay'),
      audioPause: translate('item.audioPause'),
      audioSkipForward: translate('item.audioSkipForward'),
      audioSeek: translate('item.audioSeek'),
      audioVolume: translate('item.audioVolume'),
      pdfLoading: translate('item.viewerPdfLoading'),
      pdfLoadError: translate('item.viewerPdfLoadError'),
      pdfRenderError: translate('item.viewerPdfRenderError'),
      pdfPreviousPage: translate('item.previousPage'),
      pdfNextPage: translate('item.nextPage'),
      pdfZoomOut: translate('item.toolbar.zoomOut'),
      pdfZoomIn: translate('item.toolbar.zoomIn'),
      layoutOverlayAriaLabel: translate('item.viewerLayoutOverlay'),
      layoutRegionAriaLabel: (label: string) => translate('item.viewerLayoutRegion', { label }),
      annotationAriaLabel: (id: string) => translate('item.viewerAnnotation', { id }),
      cropRegionAriaLabel: translate('item.viewerCropRegion'),
      eraseRegionAriaLabel: translate('item.viewerEraseRegion'),
    }
  })

  const annotationToolbarLabels = $derived.by(() => {
    $currentLocale
    return {
      expandToolbar: translate('item.toolbar.expand'),
      expandToolbarTitle: translate('item.toolbar.expandTitle'),
      collapseToolbar: translate('item.toolbar.collapse'),
      collapseToolbarTitle: translate('item.toolbar.collapseTitle'),
      toolbarAriaLabel: translate('item.toolbar.imageTools'),
      toolbarHorizontal: translate('item.toolbar.toolbarHorizontal'),
      toolbarVertical: translate('item.toolbar.toolbarVertical'),
      undo: translate('item.toolbar.undo'),
      undoTitle: translate('item.toolbar.undoTitle'),
      redo: translate('item.toolbar.redo'),
      redoTitle: translate('item.toolbar.redoTitle'),
      duplicateAsset: translate('item.toolbar.duplicateAsset'),
      panTool: translate('item.toolbar.pan'),
      rectangleTool: translate('item.toolbar.rectangle'),
      underlineTool: translate('item.toolbar.underline'),
      cropTool: translate('item.toolbar.crop'),
      eraseTool: translate('item.toolbar.erase'),
      rotateLeft: translate('item.toolbar.rotateLeft'),
      rotateRight: translate('item.toolbar.rotateRight'),
      fineRotateLeft: translate('item.toolbar.fineRotateLeft'),
      fineRotateRight: translate('item.toolbar.fineRotateRight'),
      preprocess: translate('item.toolbar.preprocess'),
      unwarp: translate('item.toolbar.unwarp'),
      fineRotationAngle: (degrees: number) =>
        translate('item.toolbar.fineRotationAngle', {
          degrees: `${degrees > 0 ? '+' : ''}${degrees}°`,
        }),
      zoomOut: translate('item.toolbar.zoomOut'),
      zoomIn: translate('item.toolbar.zoomIn'),
      deleteSelected: translate('item.toolbar.deleteAnnotation'),
      colorAriaLabel: (label: string) => translate('item.toolbar.colorAria', { label }),
    }
  })

  async function handleDuplicateAsset() {
    const sourceAsset = selectedAsset
    if (
      !sourceAsset ||
      (sourceAsset.type !== 'image' && sourceAsset.type !== 'pdf') ||
      duplicateAssetInProgress ||
      editInProgress ||
      undoInProgress
    ) {
      return
    }

    const sourceCollectionId = collectionId

    duplicateAssetInProgress = true
    error = null
    let copiedPath: string | null = null

    try {
      const duplicate = await duplicateAssetFile(
        sourceAsset.path,
        assets.filter((asset) => asset.type === sourceAsset.type).map((asset) => asset.path)
      )
      copiedPath = duplicate.path

      const createdAsset = await getStore().assets.createAfter(sourceAsset.id, {
        itemId: sourceAsset.itemId,
        path: duplicate.path,
        type: sourceAsset.type,
        size: sourceAsset.size,
      })
      void recordAssetProcess({
        assetId: createdAsset.id,
        process: 'duplicate',
        params: { sourceAssetId: sourceAsset.id },
        previousPath: sourceAsset.path,
      })
      const currentSourceIndex =
        itemId === sourceAsset.itemId
          ? assets.findIndex((asset) => asset.id === sourceAsset.id)
          : -1

      if (currentSourceIndex >= 0) {
        const insertionIndex = currentSourceIndex + 1
        assets = [...assets.slice(0, insertionIndex), createdAsset, ...assets.slice(insertionIndex)]
        selectedAssetIndex = insertionIndex
        lastHandledNavigationAssetId = null
      }

      window.dispatchEvent(
        new CustomEvent<DocumentExplorerCollectionChangedDetail>(
          DOCUMENT_EXPLORER_COLLECTION_CHANGED_EVENT,
          { detail: { collectionId: sourceCollectionId, itemId: sourceAsset.itemId } }
        )
      )
    } catch (duplicateError) {
      if (copiedPath) {
        try {
          await deleteAssetFile(copiedPath)
        } catch (cleanupError) {
          console.warn('[ItemView] Failed to clean up duplicated asset file:', cleanupError)
        }
      }
      const message =
        duplicateError instanceof Error ? duplicateError.message : String(duplicateError)
      error = translate('item.error.duplicateAsset', { message })
    } finally {
      duplicateAssetInProgress = false
    }
  }

  const noteEditorLabels = $derived.by(() => {
    $currentLocale
    return {
      toolbarAriaLabel: translate('item.noteEditor.toolbar'),
      textStyleGroup: translate('item.noteEditor.group.textStyle'),
      structureGroup: translate('item.noteEditor.group.structure'),
      insertGroup: translate('item.noteEditor.group.insert'),
      dictationGroup: translate('item.noteEditor.group.dictation'),
      bold: translate('item.noteEditor.bold'),
      italic: translate('item.noteEditor.italic'),
      underline: translate('item.noteEditor.underline'),
      inlineCode: translate('item.noteEditor.inlineCode'),
      heading1: translate('item.noteEditor.heading1'),
      heading2: translate('item.noteEditor.heading2'),
      heading3: translate('item.noteEditor.heading3'),
      bulletList: translate('item.noteEditor.bulletList'),
      orderedList: translate('item.noteEditor.orderedList'),
      quote: translate('item.noteEditor.quote'),
      addLink: translate('item.noteEditor.addLink'),
      removeLink: translate('item.noteEditor.removeLink'),
      dictationStart: translate('item.noteEditor.dictationStart'),
      dictationStop: translate('item.noteEditor.dictationStop'),
      dictationProcessing: translate('item.noteEditor.dictationProcessing'),
      helperText: translate('item.noteEditor.helper'),
      dictationNoMicrophone: translate('item.noteEditor.noMicrophone'),
      dictationNoAudio: translate('item.noteEditor.noAudio'),
      dictationSilentMicrophone: translate('item.noteEditor.silentMicrophone'),
      dictationAutoStopProcessing: translate('item.noteEditor.autoStopProcessing', {
        duration: '{duration}',
      }),
      dictationTranscribing: translate('item.noteEditor.transcribing'),
      dictationAutoStopInserted: translate('item.noteEditor.autoStopInserted', {
        duration: '{duration}',
      }),
      dictationInserted: translate('item.noteEditor.inserted'),
      dictationNoText: translate('item.noteEditor.noText'),
      dictationTranscriptionFailed: translate('item.noteEditor.transcriptionFailed'),
      dictationOpenDependencies: translate('item.noteEditor.openDependencies'),
      linkInvalidUrl: translate('item.noteEditor.linkInvalidUrl'),
      linkInvalidHttp: translate('item.noteEditor.linkInvalidHttp'),
      linkInvalidExample: translate('item.noteEditor.linkInvalidExample'),
      linkModalTitle: translate('item.noteEditor.linkTitle'),
      linkModalDescription: translate('item.noteEditor.linkDescription'),
      linkUrlLabel: translate('item.noteEditor.linkUrlLabel'),
      linkPlaceholder: translate('item.noteEditor.linkPlaceholder'),
      linkCancel: translate('item.noteEditor.linkCancel'),
      linkSubmit: translate('item.noteEditor.linkSubmit'),
    }
  })

  const layoutFilterLabels = $derived.by(() => {
    $currentLocale
    return Object.fromEntries(
      LAYOUT_BLOCK_FILTERS.map((filter) => [filter.id, translate(`item.layoutFilter.${filter.id}`)])
    ) as Record<LayoutBlockFilterId, string>
  })

  // LLM state (Gemma 4)
  let ocrCorrectedAssets = $state(new Set<string>()) // asset IDs already OCR-corrected — hide OCRC (Pro-local idempotency)
  let ocrRestorableAssets = $state(new Set<string>())
  let restoringOriginalOcrAssetId = $state<string | null>(null)
  // The open page holds OCR text while its PDF keeps a quality text layer:
  // going back to it re-derives the text from the stored file, so no second
  // copy is ever kept and no migration was needed (ENT-002, L8). Never true
  // over a manual correction.
  let nativeRestoreAvailable = $state(false)
  // The page whose native text is being restored; edits on other pages go on.
  let restoringNativeTextAssetId = $state<string | null>(null)
  const nativeRestoreLoadGuard = new LatestRequestGuard()
  let correctingOcrAssetId = $state<string | null>(null)
  const llmStore = new LlmStore({
    onCorrectOcr: (id) => {
      // Fires on live completion AND on persisted-results reload, so the OCRC
      // button stays hidden across reopens once an asset has been corrected.
      ocrCorrectedAssets = new Set(ocrCorrectedAssets).add(id)
    },
    onComplete: (id, job, result, notice) => {
      llmTick++
      // Track summary results in the dedicated map
      if (isLlmSummaryJob(job)) {
        summaryTexts.set(id, result)
        summaryTick++
      }
      // When LLM triples complete, reload triples from DB (they're now in the triples table)
      if (isLlmTriplesJob(job)) {
        loadTriples()
        nlpStore._setJobStatus(itemId, 'triples', 'done')
        nlpTick++
      }
      if (isLlmCorrectOcrJob(job)) {
        if (correctingOcrAssetId === id) {
          correctingOcrAssetId = null
        }
        ocrTick++ // Force Svelte reactivity for the textarea
        const assetId = selectOcrCorrectionAssetId({
          completedTargetId: id,
          selectedAssetId: selectedAsset?.id ?? null,
          assets,
        })
        if (assetId) {
          ocrCorrectedAssets = new Set(ocrCorrectedAssets).add(assetId)
          ocrTextEditedByHand.set(assetId, false)
          ocrRestoreStateLoadGuardFor(assetId).next()
          ocrRestorableAssets = new Set(ocrRestorableAssets).add(assetId)
          ocrEditedText.set(assetId, result)
          ocrStore.setTextContent(assetId, result)
          const message = correctionNoticeMessage(notice)
          correctionNotice = message ? { assetId, message } : null
          // The backend already replaced the extraction atomically with its
          // original backup and finalized image references.
          scheduleAssetReanalysis(assetId)
        }
      }
    },
    onError: (id, job, jobError) => {
      // When LLM triples extraction fails, set NLP triples status to error
      if (isLlmTriplesJob(job)) {
        nlpStore._setJobStatus(itemId, 'triples', 'error', jobError)
        nlpTick++
      }
      if (isLlmCorrectOcrJob(job)) {
        if (correctingOcrAssetId === id) {
          correctingOcrAssetId = null
        }
        const assetId = selectOcrCorrectionAssetId({
          completedTargetId: id,
          selectedAssetId: selectedAsset?.id ?? null,
          assets,
        })
        const asset = assetId ? assets.find((candidate) => candidate.id === assetId) : null
        if (asset && /stale ocr correction|extraction changed/i.test(jobError)) {
          error = jobError
          void reloadOcrCorrectionState(asset).catch((reloadError) => {
            console.error('[LLM] Failed to reload stale OCR correction state:', reloadError)
          })
        } else if (asset) {
          // Any other failure (server down, unknown model) must reach the
          // page: without it the button just goes back to idle in silence.
          error = correctionErrorMessage(jobError)
        }
      }
    },
  })
  let llmTick = $state(0)

  let llmAvailable = $state(false)
  let ocrCorrectionEngine = $state<OcrCorrectionEngine | null>(null)
  let summaryTexts = $state(new Map<string, string>()) // assetId → summary text
  let summaryTick = $state(0) // reactivity trigger for summary display

  /**
   * Get the LLM state for the currently active context.
   * When a specific asset/page is selected (multipage), use the asset ID
   * so LLM state is scoped per-page. Otherwise fall back to item ID.
   */
  function getLlmState() {
    void llmTick
    const target = getActiveLlmTarget({ itemId, selectedAssetId: selectedAsset?.id ?? null })
    return llmStore.getState(target.targetId)
  }

  async function handleLlmSummarize() {
    error = null
    const key = llmJobKey(
      'summarize',
      getActiveLlmTarget({ itemId, selectedAssetId: selectedAsset?.id ?? null }).targetId
    )
    markInflight(key)
    try {
      await runScopedLlmAction({
        itemId,
        selectedAssetId: selectedAsset?.id ?? null,
        runAsset: llmSummarizeAsset,
        runItem: llmSummarize,
      })
    } catch (e) {
      console.error('[LLM] summarize failed:', e)
      clearInflight(key)
      error = translate('item.error.summarize')
    }
  }

  async function reloadOcrCorrectionState(asset: Asset) {
    const requestToken = selectedAssetStateLoadGuard.next()
    const restoreStateGuard = ocrRestoreStateLoadGuardFor(asset.id)
    const restoreRequestToken = restoreStateGuard.next()
    const [extraction, canRestore, persistedResults] = await Promise.all([
      getStore().extractions.findByAsset(asset.id),
      llmCanRestoreOriginalOcrAsset(asset.id).catch(() => false),
      llmGetResults(asset.id, 'asset').catch(() => []),
    ])
    if (
      !selectedAssetStateLoadGuard.isCurrent(requestToken) ||
      !restoreStateGuard.isCurrent(restoreRequestToken) ||
      !isCurrentSelectedAsset(asset)
    ) {
      return
    }

    const nextEditedText = new Map(ocrEditedText)
    if (extraction) {
      nextEditedText.set(asset.id, extraction.textContent)
      ocrStore._updateState(asset.id, {
        status: 'done',
        progress: 100,
        textLength: extraction.textContent.length,
        method: extraction.method,
        textContent: extraction.textContent,
      })
    } else {
      nextEditedText.delete(asset.id)
    }
    ocrEditedText = nextEditedText

    const nextRestorableAssets = new Set(ocrRestorableAssets)
    if (canRestore) nextRestorableAssets.add(asset.id)
    else nextRestorableAssets.delete(asset.id)
    ocrRestorableAssets = nextRestorableAssets

    const correctedResult = persistedResults.find((result) => result.job_type === 'correct_ocr')
    const nextCorrectedAssets = new Set(ocrCorrectedAssets)
    if (correctedResult) nextCorrectedAssets.add(asset.id)
    else nextCorrectedAssets.delete(asset.id)
    ocrCorrectedAssets = nextCorrectedAssets
    await llmStore.loadPersistedResults(asset.id, 'asset')
    llmTick++
    ocrTick++
  }

  async function handleLlmCorrectOcr() {
    error = null
    correctionNotice = null
    const asset = selectedAsset
    if (!asset) {
      error = translate('item.error.correctOcr')
      return
    }
    if (correctingOcrAssetId) return

    correctingOcrAssetId = asset.id
    let enqueued = false
    try {
      try {
        await ocrTextPersistor.flushAndWait(asset.id)
      } catch (persistenceError) {
        console.error('[ItemView] Failed to flush OCR edit before correction:', persistenceError)
        error = getErrorMessage(persistenceError)
        return
      }

      try {
        markInflight(llmJobKey('correct_ocr', asset.id))
        await llmCorrectOcrAsset(asset.id)
        enqueued = true
      } catch (correctionError) {
        const message = getErrorMessage(correctionError)
        console.error('[LLM] correct OCR failed:', correctionError)
        if (/stale ocr correction|extraction changed/i.test(message)) {
          await reloadOcrCorrectionState(asset)
          error = message
        } else {
          error = translate('item.error.correctOcr')
        }
      }
    } finally {
      if (!enqueued) clearInflight(llmJobKey('correct_ocr', asset.id))
      if (!enqueued && correctingOcrAssetId === asset.id) {
        correctingOcrAssetId = null
      }
    }
  }

  async function handleRestoreOriginalOcr() {
    const asset = selectedAsset
    if (!asset || !ocrRestorableAssets.has(asset.id) || restoringOriginalOcrAssetId) return
    if (isOcrProcessing(asset.id)) return

    error = null
    restoringOriginalOcrAssetId = asset.id
    try {
      await ocrTextPersistor.cancelAndWait(asset.id)
      const original = await llmRestoreOriginalOcrAsset(asset.id)
      const nextEditedText = new Map(ocrEditedText)
      nextEditedText.set(asset.id, original)
      ocrEditedText = nextEditedText
      ocrStore.setTextContent(asset.id, original)
      ocrTextEditedByHand.set(asset.id, false)

      const nextCorrectedAssets = new Set(ocrCorrectedAssets)
      nextCorrectedAssets.delete(asset.id)
      ocrCorrectedAssets = nextCorrectedAssets
      const nextRestorableAssets = new Set(ocrRestorableAssets)
      nextRestorableAssets.delete(asset.id)
      ocrRestorableAssets = nextRestorableAssets
      ocrRestoreStateLoadGuardFor(asset.id).next()
      scheduleAssetReanalysis(asset.id)
      ocrTick++
    } catch (restoreError) {
      console.error('[LLM] restore original OCR failed:', restoreError)
      error = translate('item.error.restoreOriginalOcr')
    } finally {
      if (restoringOriginalOcrAssetId === asset.id) {
        restoringOriginalOcrAssetId = null
      }
    }
  }

  async function loadNativeRestoreAvailability(asset: Asset) {
    const requestToken = nativeRestoreLoadGuard.next()
    const settled = (available: boolean) => {
      if (nativeRestoreLoadGuard.isCurrent(requestToken) && isCurrentSelectedAsset(asset)) {
        nativeRestoreAvailable = available
      }
    }
    try {
      const state = ocrStore.getState(asset.id)
      const method = state.method
      if (asset.type !== 'pdf' || state.status !== 'done' || !method || method === 'native') {
        settled(false)
        return
      }
      // Not knowing is no reason to offer replacing corrections without asking.
      const edited = await extractionIsEditedByHand(asset.id).catch(() => true)
      settled(!edited && (await nativeTextAvailable(asset.id)))
    } catch {
      settled(false)
    }
  }

  /**
   * Re-derives the open page's text from its stored PDF's text layer and
   * saves it as the current row with method `native`. The forced OCR that
   * replaced it stays in the process history; a manual correction is never
   * offered this and the backend refuses it too.
   */
  async function handleRestoreNativeText() {
    const asset = selectedAsset
    if (!asset || restoringNativeTextAssetId) return
    if (isOcrProcessing(asset.id)) return

    error = null
    restoringNativeTextAssetId = asset.id
    try {
      await ocrTextPersistor.cancelAndWait(asset.id)
      await restoreNativeText(asset.id)
      const extraction = await getStore().extractions.findByAsset(asset.id)
      if (extraction && isCurrentSelectedAsset(asset)) {
        const nextEditedText = new Map(ocrEditedText)
        nextEditedText.set(asset.id, extraction.textContent)
        ocrEditedText = nextEditedText
        ocrStore._updateState(asset.id, {
          status: 'done',
          progress: 100,
          textLength: extraction.textContent.length,
          method: extraction.method,
          textContent: extraction.textContent,
        })
        ocrTick++
      }
      ocrTextEditedByHand.set(asset.id, false)
      if (isCurrentSelectedAsset(asset)) nativeRestoreAvailable = false
      scheduleAssetReanalysis(asset.id)
    } catch (restoreError) {
      console.error('[ItemView] restore native text failed:', restoreError)
      error = translate('item.error.restoreNativeText')
    } finally {
      restoringNativeTextAssetId = null
    }
  }

  async function handleLlmExtractTriples() {
    nlpStore._setJobStatus(itemId, 'triples', 'pending')
    nlpTick++
    const key = llmJobKey(
      'extract_triples',
      getActiveLlmTarget({ itemId, selectedAssetId: selectedAsset?.id ?? null }).targetId
    )
    markInflight(key)
    try {
      await runScopedLlmAction({
        itemId,
        selectedAssetId: selectedAsset?.id ?? null,
        runAsset: llmExtractTriplesAsset,
        runItem: llmExtractTriples,
      })
    } catch (e) {
      console.error('[LLM] extract triples failed:', e)
      clearInflight(key)
      nlpStore._setJobStatus(itemId, 'triples', 'error', getErrorMessage(e))
      nlpTick++
    }
  }

  // Geo state (OpenStreetMap)
  const geoStore = new GeoStore({
    onEntityComplete: () => {
      reloadEntitiesAndGeoMarkers()
    },
    onItemComplete: () => {
      reloadEntitiesAndGeoMarkers()
    },
  })
  let geoMarkers = $state<MapMarker[]>([])

  async function loadGeoMarkers(currentEntities = entities, asset: Asset | null = selectedAsset) {
    const requestToken = geoMarkersLoadGuard.next()
    try {
      const placeEntitiesById = new Map(
        currentEntities
          .filter((entity) => entity.entityType === 'place')
          .map((entity) => [entity.id, entity])
      )

      if (placeEntitiesById.size === 0) {
        if (!geoMarkersLoadGuard.isCurrent(requestToken) || !isCurrentSelectedAsset(asset)) {
          return
        }
        geoMarkers = []
        return
      }

      const rows = await invoke<
        Array<{
          id: string
          value: string
          latitude: number
          longitude: number
          hasManualLocation: number
        }>
      >('db_select', {
        sql: `SELECT id, value,
                     CASE WHEN manual_lat IS NOT NULL AND manual_lon IS NOT NULL THEN manual_lat ELSE latitude END AS latitude,
                     CASE WHEN manual_lat IS NOT NULL AND manual_lon IS NOT NULL THEN manual_lon ELSE longitude END AS longitude,
                     CASE WHEN manual_lat IS NOT NULL AND manual_lon IS NOT NULL THEN 1 ELSE 0 END AS hasManualLocation
              FROM entities
              WHERE item_id = ? AND entity_type = 'place'
              AND ((manual_lat IS NOT NULL AND manual_lon IS NOT NULL)
                   OR (geo_status = 'resolved' AND latitude IS NOT NULL AND longitude IS NOT NULL))
              AND (source IS NULL OR source != 'manual_deleted')`,
        params: [itemId],
      })
      if (!geoMarkersLoadGuard.isCurrent(requestToken) || !isCurrentSelectedAsset(asset)) {
        return
      }
      geoMarkers = rows.flatMap((r) => {
        const entity = placeEntitiesById.get(r.id)
        if (!entity) return []

        return [
          {
            entityId: r.id,
            label: entity.value,
            latitude: r.latitude,
            longitude: r.longitude,
            hasManualLocation: r.hasManualLocation === 1,
          },
        ]
      })
    } catch (e) {
      console.error('[geo] Failed to load markers:', e)
    }
  }

  let metadataValue = $derived<Record<string, string>>(
    item?.metadata ? parseMetadataRecord(item.metadata) : {}
  )
  let originalFileMetadata = $derived<ImportedFileMetadata | null>(
    item?.metadata ? parseImportedFileMetadata(item.metadata) : null
  )
  let webCaptureProvenance = $derived(parseWebCaptureProvenance(item?.metadata))
  let customMetadataNormalizedKeys = $derived(
    new Set(Object.keys(metadataValue).map((key) => normalizeMetadataKey(key)))
  )

  // Topic state
  let itemTopics = $state<string[]>([])
  let topicSuggestions = $state<string[]>([])

  async function loadTopics() {
    try {
      const topics = await getStore().topics.findByItemId(itemId)
      itemTopics = topics.map((t) => t.name)
    } catch (e) {
      console.error('[topics] Failed to load topics:', e)
    }
  }

  async function loadTopicSuggestions() {
    try {
      topicSuggestions = await getStore().topics.allNames()
    } catch (e) {
      console.error('[topics] Failed to load suggestions:', e)
    }
  }

  async function handleTopicsChange(newTopics: string[]) {
    try {
      const store = getStore()
      // Find topics to add (in new but not in current)
      const currentSet = new Set(itemTopics)
      const newSet = new Set(newTopics)
      // Add new topics
      for (const name of newTopics) {
        if (!currentSet.has(name)) {
          await store.topics.addTopicToItem(itemId, name)
        }
      }
      // Remove topics no longer present
      for (const name of itemTopics) {
        if (!newSet.has(name)) {
          const topic = await store.topics.findByName(name)
          if (topic) {
            await store.topics.removeTopicFromItem(itemId, topic.id)
          }
        }
      }
      itemTopics = newTopics.map((t) => t.toUpperCase())
      // Refresh suggestions to include any newly created topics
      void loadTopicSuggestions()
    } catch (e) {
      console.error('[topics] Failed to save topics:', e)
    }
  }

  let selectedAsset = $derived(assets[selectedAssetIndex] ?? null)
  // Stable string key for asset-scoped effects. Image edits replace the asset
  // object (versioned path) while keeping the same ID; effects keyed on this
  // ID must NOT re-fire for those in-place replacements.
  let selectedAssetId = $derived(selectedAsset?.id ?? null)
  let fileMetadataEntries = $derived(
    buildTechnicalMetadata({
      item,
      selectedAsset,
      collection,
      originalFileMetadata,
      webCapture: webCaptureProvenance,
      customMetadataKeys: customMetadataNormalizedKeys,
    })
  )

  let viewerSrc = $derived(
    selectedAsset
      ? getAssetUrl(selectedAsset.path) + (imageVersion > 0 ? `?_t=${imageVersion}` : '')
      : ''
  )

  let viewerType = $derived<'image' | 'pdf' | 'audio'>(
    selectedAsset?.type === 'pdf' ? 'pdf' : selectedAsset?.type === 'audio' ? 'audio' : 'image'
  )
  let allAssetsAreImages = $derived(assets.every((asset) => asset.type === 'image'))

  // A post with its comments: pages that are text from the start, read in
  // SocialThreadView instead of the document viewer.
  let isTextItem = $derived(assets.length > 0 && assets.every((asset) => asset.type === 'text'))
  let socialThread = $derived(isTextItem ? readSocialThread(item?.metadata) : null)
  let pageTexts = $state<Map<string, string>>(new Map())
  $effect(() => {
    const itemId = item?.id
    void ocrTick
    if (!isTextItem || !itemId) return
    void getStore()
      .extractions.findTextByItem(itemId)
      .then((rows) => {
        if (item?.id === itemId) {
          pageTexts = new Map(rows.map((row) => [row.assetId, row.textContent]))
        }
      })
  })
  function pageText(index: number): string {
    // The text being edited in the right panel shows as it is typed.
    if (index === selectedAssetIndex && textPanelOcrEditedText) return textPanelOcrEditedText
    const asset = assets[index]
    return asset ? (pageTexts.get(asset.id) ?? '') : ''
  }

  let layoutBlocks = $derived(assetLayout ? buildLayoutBlockViews(assetLayout) : [])
  let layoutPages = $derived(getPagesFromLayout(assetLayout))
  let layoutPageOptions = $derived(
    viewerType === 'pdf' && assetLayout
      ? Array.from(
          { length: Math.max(viewerTotalPages, layoutPages[layoutPages.length - 1] ?? 0) },
          (_, index) => index + 1
        )
      : []
  )
  let layoutActivePage = $derived(viewerType === 'pdf' ? viewerPage : (layoutPages[0] ?? 1))
  let layoutBlockCountsByPage = $derived(getBlockCountByPage(layoutBlocks))
  let layoutPageRegions = $derived(
    assetLayout
      ? viewerType === 'pdf'
        ? filterRegionsByPage(assetLayout.regions, layoutActivePage)
        : assetLayout.regions
      : []
  )
  let layoutPageBlocks = $derived(
    viewerType === 'pdf' ? filterBlocksByPage(layoutBlocks, layoutActivePage) : layoutBlocks
  )
  let layoutFilterCounts = $derived(countLayoutBlocksByFilter(layoutPageBlocks))
  let visibleLayoutBlocks = $derived(filterLayoutBlocksByType(layoutPageBlocks, layoutTypeFilter))
  let selectedLayoutBlock = $derived(
    findLayoutBlockById(visibleLayoutBlocks, layoutSelectedBlockId)
  )
  let layoutRegions = $derived.by<ViewerLayoutRegion[]>(() => {
    const draft = layoutBoxDraft
    const regions: ViewerLayoutRegion[] = visibleLayoutBlocks.map((block) => {
      const box =
        draft && draft.mode === 'replace' && draft.blockId === block.id
          ? draft.bbox
          : block.overlayBbox
      return {
        id: block.regionId,
        blockId: block.id,
        label: block.label,
        x: box.x,
        y: box.y,
        width: box.width,
        height: box.height,
        matchSource: block.overlaySource,
      }
    })
    if (
      draft &&
      draft.mode !== 'replace' &&
      visibleLayoutBlocks.some((b) => b.id === draft.blockId)
    ) {
      regions.push({
        id: LAYOUT_DRAFT_REGION_ID,
        blockId: LAYOUT_DRAFT_BLOCK_ID,
        label: translate('item.layoutBoxEditNewLabel'),
        ...draft.bbox,
        matchSource: 'block',
      })
    }
    return regions
  })
  let editableLayoutRegionId = $derived(
    layoutBoxDraft && !layoutBoxBusy
      ? layoutBoxDraft.mode !== 'replace'
        ? LAYOUT_DRAFT_REGION_ID
        : `${layoutBoxDraft.blockId}::overlay`
      : null
  )
  let layoutReferenceWidth = $derived(
    layoutPageBlocks[0]?.imageWidth ??
      layoutPageRegions[0]?.imageWidth ??
      assetLayout?.imageWidth ??
      0
  )
  let layoutReferenceHeight = $derived(
    layoutPageBlocks[0]?.imageHeight ??
      layoutPageRegions[0]?.imageHeight ??
      assetLayout?.imageHeight ??
      0
  )
  let hasLayoutData = $derived(Boolean(assetLayout && layoutBlocks.length > 0))
  let layoutOtherVersion = $derived(
    staleLayout && staleLayout.assetId === selectedAssetId ? staleLayout : null
  )
  let textOtherVersion = $derived(
    staleText && staleText.assetId === selectedAssetId ? staleText : null
  )
  // A passage can display the stored text before the independent queue probe finishes.
  let sourceRead = $state.raw<{ assetId: string; text: string | null } | null>(null)
  let textPanelOcrState = $derived(
    selectedAsset && selectedAsset.type !== 'audio' ? getOcrState(selectedAsset.id) : null
  )
  let textPanelOcrEditedText = $derived.by(() => {
    if (!selectedAsset || selectedAsset.type === 'audio') return ''
    const ocr = getOcrState(selectedAsset.id)
    const preview =
      occurrenceSession && sourceRead?.assetId === selectedAsset.id ? sourceRead.text : null
    return ocrEditedText.get(selectedAsset.id) ?? ocr.textContent ?? preview ?? ''
  })
  let textPanelTranscriptionState = $derived(
    selectedAsset && selectedAsset.type === 'audio' ? getTranscriptionState(selectedAsset.id) : null
  )
  let textPanelTranscriptionEditedText = $derived.by(() => {
    if (!selectedAsset || selectedAsset.type !== 'audio') return ''
    const transcription = getTranscriptionState(selectedAsset.id)
    return transEditedText.get(selectedAsset.id) ?? transcription.text ?? ''
  })
  let textPanelLlmState = $derived(getLlmState())
  let textPanelCurrentSummary = $derived.by(() => {
    void summaryTick
    return selectedAsset ? (summaryTexts.get(selectedAsset.id) ?? null) : null
  })
  let textPanelIsSummarizing = $derived(
    textPanelLlmState.status === 'running' && textPanelLlmState.activeJob === 'summarize'
  )
  let selectedAssetHasText = $derived.by(() => {
    if (!selectedAsset) return false
    const text =
      selectedAsset.type === 'audio' ? textPanelTranscriptionEditedText : textPanelOcrEditedText
    return text.trim().length > 0
  })
  let ftsReadinessKey = $derived.by((): I18nKey | null => {
    if (!selectedAsset) return null
    if (!selectedAssetHasText) return 'item.searchReadiness.textNeeded'

    const nlpState = getNlpState()
    if (nlpState.fts !== 'done') return 'item.searchReadiness.ftsIndexNeeded'

    return null
  })
  let similarAssetsReadinessKey = $derived.by((): I18nKey | null => {
    if (!selectedAsset) return null
    if (!selectedAssetHasText) return 'item.searchReadiness.textNeeded'
    if (!llmAvailable) return 'item.searchReadiness.openRouterNeeded'

    const nlpState = getNlpState()
    if (nlpState.embed !== 'done') return 'item.searchReadiness.embeddingNeeded'

    return null
  })

  function syncLayoutHoverFromBlock(blockId: string | null) {
    const nextState = getLayoutInteractionStateFromBlockId(visibleLayoutBlocks, blockId)
    layoutHoveredBlockId = nextState.blockId
    layoutHoveredRegionId = nextState.regionId
  }

  function syncLayoutHoverFromRegion(regionId: string | null) {
    const nextState = getLayoutInteractionStateFromRegionId(visibleLayoutBlocks, regionId)
    layoutHoveredBlockId = nextState.blockId
    layoutHoveredRegionId = nextState.regionId
  }

  function setSelectedLayoutBlock(blockId: string | null) {
    const nextState = getLayoutInteractionStateFromBlockId(visibleLayoutBlocks, blockId)
    discardLayoutBoxDraftUnlessFor(nextState.blockId)
    layoutSelectedBlockId = nextState.blockId
    layoutSelectedRegionId = nextState.regionId
    if (nextState.hasMatch) {
      showLayout = true
    }
  }

  function setSelectedLayoutRegion(regionId: string | null) {
    // The box drawn for a new block is not a block yet: clicking it keeps the
    // block it was drawn after selected.
    if (regionId === LAYOUT_DRAFT_REGION_ID) return
    const nextState = getLayoutInteractionStateFromRegionId(visibleLayoutBlocks, regionId)
    discardLayoutBoxDraftUnlessFor(nextState.blockId)
    layoutSelectedBlockId = nextState.blockId
    layoutSelectedRegionId = nextState.regionId
    if (nextState.hasMatch) {
      showLayout = true
    }
  }

  function discardLayoutBoxDraftUnlessFor(blockId: string | null) {
    if (layoutBoxBusy) return
    if (layoutBoxDraft && layoutBoxDraft.blockId !== blockId) {
      layoutBoxDraft = null
    }
    if (blockId !== layoutSelectedBlockId) layoutBoxMessage = null
  }

  async function changeLayoutLabel(label: string) {
    const layout = assetLayout
    const block = selectedLayoutBlock
    if (!layout || selectedAsset?.id !== layout.assetId || !block || block.label === label) return
    if (layoutLoading || layoutBoxBusy || layoutBoxDraft || layoutLabelBusy) return

    layoutLabelBusy = true
    failedLabelBlock = null
    try {
      const updated = await getStore().layouts.changeBlockLabel(layout, block.sourceIndex, label)
      if (selectedAsset?.id === layout.assetId && assetLayout === layout) {
        assetLayout = updated
      }
    } catch {
      if (selectedLayoutBlock === block) failedLabelBlock = block
    } finally {
      layoutLabelBusy = false
    }
  }

  function startLayoutBoxEdit(blockId: string, mode: LayoutBlockEditMode) {
    if (layoutBoxBusy) return
    const block = findLayoutBlockById(layoutBlocks, blockId)
    if (!block) return
    layoutBoxMessage = null
    layoutBoxDraft = createLayoutBoxDraft(block, mode)
    showLayout = true
  }

  function cancelLayoutBoxEdit() {
    if (layoutBoxBusy) return
    layoutBoxDraft = null
  }

  function handleLayoutRegionGeometryChange(
    regionId: string,
    box: { x: number; y: number; width: number; height: number }
  ) {
    const draft = layoutBoxDraft
    if (!draft || layoutBoxBusy || regionId !== editableLayoutRegionId) return
    layoutBoxDraft = { ...draft, bbox: box }
  }

  /**
   * Recognizes the corrected box locally with OCRL. The backend splices the recognized
   * text into the text shown here (manual edits included) at the block's
   * place in the reading order, and stores layout and text together.
   */
  async function applyLayoutBoxEdit() {
    const asset = selectedAsset
    const draft = layoutBoxDraft
    if (!asset || asset.type === 'audio' || !draft || layoutBoxBusy) return
    const block = findLayoutBlockById(layoutBlocks, draft.blockId)
    if (!block) {
      layoutBoxDraft = null
      return
    }

    layoutBoxBusy = true
    layoutBoxMessage = null
    try {
      // Pro reads the box with PP-OCRv5 Latin while the package is missing.
      if (!LOCAL_ML) {
        const ready = await itemTextPanel?.checkTinyPackage(asset)
        if (selectedAsset?.id !== asset.id || layoutBoxDraft !== draft) return
        if (!ready) {
          // Consent, download progress and any install error live in the Text tab.
          rightPanelTab = 'text'
          return
        }
      }

      // The text sent already carries any pending manual edit; a debounced
      // write landing after the splice would undo it.
      await ocrTextPersistor.cancelAndWait(asset.id)
      if (selectedAsset?.id !== asset.id || layoutBoxDraft !== draft) return
      const currentText = ocrEditedText.get(asset.id) ?? getOcrState(asset.id).textContent ?? ''
      const result = await reocrLayoutBlock({
        assetId: asset.id,
        blockIndex: block.sourceIndex,
        expectedBbox: block.bbox,
        bbox: draft.bbox,
        mode: draft.mode,
        currentText,
      })
      // The crop is committed to the whole asset even if another PDF page is now visible.
      if (selectedAsset?.id !== asset.id) return

      const nextEditedText = new Map(ocrEditedText)
      nextEditedText.set(asset.id, result.textContent)
      ocrEditedText = nextEditedText
      ocrStore.setTextContent(asset.id, result.textContent)
      ocrTextEditedByHand.set(asset.id, false)
      ocrTick++
      scheduleAssetReanalysis(asset.id)

      await reloadLayoutForAsset(asset)
      if (selectedAsset?.id !== asset.id) return
      void reloadTextVersionForAsset(asset)
      if (layoutBoxDraft !== draft) return
      layoutBoxDraft = null
      const editedBlockId = layoutBlockIdForIndex(result.blockIndex)
      setSelectedLayoutBlock(editedBlockId)
      const editedBlock = findLayoutBlockById(layoutBlocks, editedBlockId)
      layoutBoxMessage = result.anchored
        ? {
            tone: 'success',
            text: translate('item.layoutBoxEditDone', {
              order: editedBlock?.order ?? block.order,
            }),
          }
        : { tone: 'warning', text: translate('item.layoutBoxEditAppended') }
    } catch (error) {
      if (selectedAsset?.id !== asset.id || layoutBoxDraft !== draft) return
      layoutBoxMessage = {
        tone: 'error',
        text: translate('item.layoutBoxEditError', {
          error: error instanceof Error ? error.message : String(error),
        }),
      }
    } finally {
      layoutBoxBusy = false
    }
  }

  async function persistAnnotations(
    assetId: string,
    page: number,
    nextAnnotations: ViewerAnnotation[]
  ) {
    try {
      const inputs = toAnnotationPersistenceInputs(nextAnnotations)
      await getStore().annotations.replaceForAssetPage(assetId, page, inputs)
      annotationSaveError = null
      return true
    } catch {
      annotationSaveError = 'Failed to save annotations. Changes remain local until retry.'
      return false
    }
  }

  async function flushPendingAnnotationSave() {
    await annotationPersistor.flushPending()
    return annotationPersistor.getPendingAssetId() === null
  }

  function scheduleAnnotationPersist(
    assetId: string,
    page: number,
    nextAnnotations: ViewerAnnotation[]
  ) {
    annotationPersistor.schedule(assetId, page, nextAnnotations)
  }

  function handleAnnotationsChange(nextAnnotations: ViewerAnnotation[]) {
    if (!selectedAsset || selectedAsset.type === 'audio') {
      return
    }
    if (annotationsLoading || editInProgress || undoInProgress || duplicateAssetInProgress) {
      return
    }

    const previous = currentViewerHistoryEntry()
    if (!previous) return
    annotations = normalizeAnnotationsForAsset({
      annotations: nextAnnotations,
      assetId: selectedAsset.id,
      page: viewerPage,
      now: Date.now(),
      createId: () => crypto.randomUUID(),
    })
    rememberViewerPage(selectedAsset.id, { ...previous, annotations })
    recordViewerEdit(selectedAsset.id, previous)
    annotationSaveError = null
    scheduleAnnotationPersist(selectedAsset.id, viewerPage, annotations)
  }

  function handleSelectedAnnotationIdChange(annotationId: string | null) {
    selectedAnnotationId = annotationId
  }

  function handleAnnotationToolChange(tool: 'select' | 'rectangle' | 'underline') {
    annotationTool = tool
  }

  function handleAnnotationColorChange(color: string) {
    annotationColor = color
  }

  // ── Image editing handlers ────────────────────────────────────────────

  /** `page` empty: the prefix every page key of the asset starts with. */
  function viewerPageKey(assetId: string, page: number | '') {
    return `${assetId}\u0000${page}`
  }

  function rememberViewerPage(assetId: string, entry: ImageEditUndoEntry) {
    viewerPageStates.set(viewerPageKey(assetId, entry.page), createImageEditUndoEntry(entry))
  }

  function currentViewerHistoryEntry(): ImageEditUndoEntry | null {
    if (!selectedAsset || selectedAsset.type === 'audio') return null
    return createImageEditUndoEntry({
      path: selectedAsset.path,
      page: viewerPage,
      width: imageNaturalW,
      height: imageNaturalH,
      annotations,
    })
  }

  function recordViewerEdit(assetId: string, previous: ImageEditUndoEntry) {
    const history = editHistories[assetId]
    editHistories[assetId] = {
      undo: appendImageEditUndoEntry(history?.undo ?? [], previous),
      redo: [],
    }
  }

  async function notifyViewerEdit(assetId: string, path: string) {
    try {
      await emit(
        'asset:image-updated',
        createImageUpdatedPayload({ itemId, assetId, path, sourceId: viewInstanceId })
      )
    } catch (e) {
      console.warn('[ItemView] Failed to emit asset:image-updated event:', e)
    }
  }

  /**
   * Another pane edited an asset this one shows. Its path here is now an old
   * version and its undo history leads to files that are no longer the previous
   * ones, so both are dropped and the asset list is read again. The pane that
   * made the edit never gets here: it already holds the new state.
   */
  async function handleImageUpdatedElsewhere(payload: ImageUpdatedPayload) {
    if (
      !isImageUpdateFromAnotherView(payload, {
        sourceId: viewInstanceId,
        assetIds: assets.map((asset) => asset.id),
      })
    ) {
      return
    }
    const { assetId } = payload
    const reloadedItemId = itemId
    const requestToken = externalEditLoadGuard.next()

    // Dropped before the read, so an undo cannot slip in while it is in flight.
    const { [assetId]: _staleHistory, ...otherHistories } = editHistories
    editHistories = otherHistories
    const pageKeyPrefix = viewerPageKey(assetId, '')
    for (const key of [...viewerPageStates.keys()]) {
      if (key.startsWith(pageKeyPrefix)) viewerPageStates.delete(key)
    }
    // A pending save would write annotations placed on the old version over
    // the ones the other pane just stored for the new one.
    if (annotationPersistor.getPendingAssetId() === assetId) annotationPersistor.cancelAll()

    try {
      const loadedAssets = visibleAssets(await getStore().assets.findByItem(reloadedItemId))
      // A newer event owns the reload; a navigation owns the whole view.
      if (!externalEditLoadGuard.isCurrent(requestToken) || itemId !== reloadedItemId) return

      const keptAssetId = selectedAssetId
      assets = loadedAssets
      const keptIndex = loadedAssets.findIndex((asset) => asset.id === keptAssetId)
      selectedAssetIndex =
        keptIndex >= 0 ? keptIndex : Math.min(selectedAssetIndex, Math.max(0, assets.length - 1))
      if (keptAssetId === assetId) {
        editTool = 'none'
        imageVersion++
        externalEditEpoch++
      }
    } catch (e) {
      console.warn('[ItemView] Failed to reload after an edit in another pane:', e)
    }
  }

  // Persist before publishing either the new state or the history transition.
  // A failed write must leave both history branches and the visible state intact.
  async function commitViewerState(
    asset: Asset,
    previous: ImageEditUndoEntry,
    next: ImageEditUndoEntry,
    sourcePage: number
  ) {
    const isCurrent = () => selectedAssetId === asset.id && viewerPage === sourcePage
    if (!isCurrent()) return false
    if (!(await persistAnnotations(asset.id, next.page, next.annotations))) {
      throw new Error('Failed to persist viewer annotations')
    }
    if (!isCurrent()) {
      await persistAnnotations(asset.id, previous.page, previous.annotations)
      return false
    }
    if (previous.path !== next.path) {
      try {
        await getStore().assets.updatePath(asset.id, next.path)
      } catch (e) {
        await persistAnnotations(asset.id, previous.page, previous.annotations)
        throw e
      }
    }

    rememberViewerPage(asset.id, next)
    assets = updateAssetPathInList(assets, asset.id, next.path)
    if (isCurrent()) {
      viewerPage = next.page
      annotations = createImageEditUndoEntry(next).annotations
      imageNaturalW = next.width
      imageNaturalH = next.height
      selectedAnnotationId = null
      annotationSaveError = null
      imageVersion++
      // The image on screen is another file from here on. Its layout is not
      // deleted: it is taken off the screen now, and the reload this path
      // change triggers puts it back if it belongs to the new file (an undo
      // back to the version it was computed on).
      if (asset.type === 'image' && previous.path !== next.path) assetLayout = null
    }
    return true
  }

  async function runEditOperation(
    // `null`: the operation found nothing to change, so nothing is committed.
    operation: (asset: Asset, previous: ImageEditUndoEntry) => Promise<ImageEditUndoEntry | null>,
    history: { process: RendererProcess; params: Record<string, unknown> },
    clearPdfExtraction = false
  ): Promise<boolean> {
    if (annotationsLoading || editInProgress || undoInProgress || duplicateAssetInProgress) {
      return false
    }
    const asset = selectedAsset
    const previous = currentViewerHistoryEntry()
    if (!asset || !previous) return false
    const stillCurrent = () =>
      selectedAssetId === asset.id &&
      selectedAsset?.path === previous.path &&
      viewerPage === previous.page
    editInProgress = true
    editError = null
    try {
      if (!(await flushPendingAnnotationSave())) return false
      if (!stillCurrent()) return false
      const next = await operation(asset, previous)
      if (!next || !stillCurrent()) return false
      if (!(await commitViewerState(asset, previous, next, previous.page))) return false
      recordViewerEdit(asset.id, previous)
      void recordAssetProcess({
        assetId: asset.id,
        process: history.process,
        params: { page: previous.page, ...history.params },
        previousPath: previous.path,
      })
      if (clearPdfExtraction) {
        const store = getStore()
        const results = await Promise.allSettled([
          store.extractions.deleteByAsset(asset.id),
          store.layouts.deleteByAssetId(asset.id),
        ])
        for (const result of results) {
          if (result.status === 'rejected') {
            console.warn('[ItemView] PDF crop cleanup failed:', result.reason)
          }
        }
      }
      await notifyViewerEdit(asset.id, next.path)
      return true
    } catch (e) {
      console.error('[ItemView] Document edit failed:', e)
      if (!stillCurrent()) return false
      editError = t('item.editFailed', { message: e instanceof Error ? e.message : String(e) })
      return false
    } finally {
      editInProgress = false
    }
  }

  // An edit error belongs to the document it happened on.
  $effect(() => {
    void selectedAssetId
    editError = null
    pendingOcrRerun = null
  })

  $effect(() => {
    void processingTarget
    pendingPdfProcessing = null
    preprocessConsent = null
    preprocessMessage = null
    unwarpConsent = null
    unwarpMessage = null
  })

  function rotateAnnotationsByQuarterTurns(
    sourceAnnotations: ViewerAnnotation[],
    quarterTurns: number
  ) {
    let rotated = sourceAnnotations
    const normalizedTurns = ((quarterTurns % 4) + 4) % 4
    for (let turn = 0; turn < normalizedTurns; turn++) {
      rotated = rotateAnnotations(rotated, 'right')
    }
    return rotated
  }

  async function performPdfEdit({
    operation,
    region = null,
    rotationDegrees,
  }: {
    operation: 'crop' | 'erase' | 'rotate' | PageProcessing
    region?: { x: number; y: number; width: number; height: number } | null
    rotationDegrees: number
  }) {
    const asset = selectedAsset
    if (asset?.type !== 'pdf') return
    const params: Record<string, unknown> = { region, rotationDegrees }
    const outcome: { summary?: string; unchanged?: boolean } = {}
    const committed = await runEditOperation(
      async (asset, previous) => {
        const existingCrop = previous.annotations.find((annotation) => annotation.kind === 'crop')
        const input = {
          path: previous.path,
          page: previous.page,
          operation,
          rotationDegrees,
          existingCrop: existingCrop
            ? {
                x: existingCrop.x,
                y: existingCrop.y,
                width: existingCrop.width,
                height: existingCrop.height,
              }
            : null,
          existingErasures: previous.annotations
            .filter((annotation) => annotation.kind === 'erase')
            .map(({ x, y, width, height }) => ({ x, y, width, height })),
        }
        let path: string
        let appliedRotation = rotationDegrees
        if (operation === 'preprocess' || operation === 'unwarp') {
          const result = await invoke<PreprocessResult & { size: number }>(
            'process_pdf_page',
            input
          )
          params.report = result
          if (operation === 'preprocess')
            outcome.summary = summarizePreprocess(result, { translate, formatNumber })
          if (result.path === null) {
            outcome.unchanged = true
            return null
          }
          path = result.path
          appliedRotation += result.rotationDegrees
        } else {
          path = (await invoke<PdfCropResult>('edit_pdf', { ...input, region })).path
        }
        let nextAnnotations = previous.annotations.filter(
          (annotation) => annotation.kind === 'rectangle' || annotation.kind === 'underline'
        )
        if (existingCrop) nextAnnotations = cropAnnotations(nextAnnotations, existingCrop)
        nextAnnotations = rotateAnnotationsByQuarterTurns(
          nextAnnotations,
          Math.round(appliedRotation / 90)
        )
        if (operation === 'crop' && region)
          nextAnnotations = cropAnnotations(nextAnnotations, region)
        return createImageEditUndoEntry({
          ...previous,
          path,
          annotations: normalizeAnnotationsForAsset({
            annotations: nextAnnotations,
            assetId: asset.id,
            page: previous.page,
            now: Date.now(),
            createId: () => crypto.randomUUID(),
          }),
        })
      },
      { process: `pdf_${operation}`, params },
      operation === 'crop'
    )
    if (selectedAssetId !== asset.id || !processingTarget) return
    if (outcome.summary && (committed || outcome.unchanged)) {
      preprocessMessage = { assetId: asset.id, text: outcome.summary }
    } else if (committed && operation === 'unwarp') {
      unwarpMessage = { assetId: asset.id, text: translate('item.unwarp.complete') }
    }
  }

  function pdfRotation() {
    const rotation = annotations.find((annotation) => annotation.kind === 'rotation')
    return Math.round(rotation?.x ?? 0) * 90 + (rotation?.y ?? 0)
  }

  async function handleEditSelect(region: { x: number; y: number; width: number; height: number }) {
    if (!selectedAsset || selectedAsset.type === 'audio') return
    const tool = editTool
    if (tool !== 'crop' && tool !== 'erase') return
    if (selectedAsset.type === 'pdf') {
      await performPdfEdit({ operation: tool, region, rotationDegrees: pdfRotation() })
    } else {
      if (imageNaturalW === 0 || imageNaturalH === 0) return
      await runEditOperation(
        async (_asset, previous) => {
          const pixels = normalizedToPixels(region, previous.width, previous.height)
          const result = await invoke<ImageEditResult>(
            tool === 'crop' ? 'crop_image' : 'erase_region',
            {
              path: previous.path,
              ...pixels,
              ...(tool === 'erase' ? { fill: 'white' } : {}),
            }
          )
          return createImageEditUndoEntry({
            ...previous,
            path: result.path,
            width: result.width,
            height: result.height,
            annotations:
              tool === 'crop'
                ? cropAnnotations(previous.annotations, region)
                : previous.annotations,
          })
        },
        {
          process: tool === 'crop' ? 'image_crop' : 'image_erase',
          params: {
            region: normalizedToPixels(region, imageNaturalW, imageNaturalH),
            ...(tool === 'erase' ? { fill: 'white' } : {}),
          },
        }
      )
    }
    editTool = 'none'
  }

  async function rotateViewer(direction: 'left' | 'right') {
    if (!selectedAsset || selectedAsset.type === 'audio') return
    if (selectedAsset.type === 'pdf') {
      const rotation = annotations.find((annotation) => annotation.kind === 'rotation')
      await performPdfEdit({
        operation: 'rotate',
        rotationDegrees:
          Math.round(rotation?.x ?? 0) * 90 +
          (rotation?.y ?? 0) +
          (direction === 'left' ? -90 : 90),
      })
      return
    }
    await runEditOperation(
      async (_asset, previous) => {
        const result = await invoke<ImageEditResult>('rotate_image', {
          path: previous.path,
          direction,
        })
        return createImageEditUndoEntry({
          ...previous,
          path: result.path,
          width: result.width,
          height: result.height,
          annotations: rotateAnnotations(previous.annotations, direction),
        })
      },
      { process: 'image_rotate', params: { direction } }
    )
  }

  async function handleRotateLeft() {
    await rotateViewer('left')
  }

  async function handleRotateRight() {
    await rotateViewer('right')
  }

  async function handleFineRotateCommit(degrees: number) {
    if (!selectedAsset || selectedAsset.type === 'audio' || !Number.isFinite(degrees)) return
    if (selectedAsset.type === 'pdf') {
      const rotation = annotations.find((annotation) => annotation.kind === 'rotation')
      const rotationDegrees = Math.round(rotation?.x ?? 0) * 90 + degrees
      if (rotationDegrees === 0 && !rotation) return
      await performPdfEdit({ operation: 'rotate', rotationDegrees })
      return
    }
    if (degrees === 0) return
    await runEditOperation(
      async (_asset, previous) => {
        const result = await invoke<ImageEditResult>('rotate_image_degrees', {
          path: previous.path,
          degrees,
        })
        // Free-angle rotation keeps the existing normalized rectangular annotation model.
        return createImageEditUndoEntry({
          ...previous,
          path: result.path,
          width: result.width,
          height: result.height,
        })
      },
      { process: 'image_rotate_fine', params: { degrees } }
    )
  }

  // Bind confirmations and model downloads to this version, not the next selection.
  const processingTarget = $derived(
    selectedAsset?.type === 'image' ||
      (selectedAsset?.type === 'pdf' && viewerPage === 1 && viewerTotalPages === 1)
      ? { assetId: selectedAsset.id, path: selectedAsset.path, page: viewerPage }
      : null
  )

  function requestProcessing(operation: PageProcessing) {
    if (selectedAsset?.type === 'pdf') {
      pendingPdfProcessing = operation
      return
    }
    startProcessing(operation)
  }

  function startProcessing(operation: PageProcessing | null) {
    pendingPdfProcessing = null
    if (operation === 'preprocess') void handlePreprocess()
    if (operation === 'unwarp') void handleUnwarp()
  }

  /**
   * "Preprocesar": automatic orientation plus deskew, saved as a new version
   * like any other image edit. `consent`: the person answered the dialog for
   * the orientation model (download it, or go on with the deskew alone).
   */
  async function handlePreprocess(consent: 'download' | 'decline' | null = null) {
    const asset = selectedAsset
    const target = processingTarget
    if (!asset || !target || preprocessBusy || unwarpBusy) return
    if (annotationsLoading || editInProgress || undoInProgress || duplicateAssetInProgress) return
    preprocessBusy = true
    preprocessMessage = null
    editError = null
    try {
      if (consent === null) {
        const status = await docOrientationModelStatus()
        if (target !== processingTarget) return
        if (needsOrientationDownload(status)) {
          preprocessConsent = { assetId: asset.id, bytes: status.bytes }
          return
        }
      } else if (consent === 'download') {
        preprocessDownloadPct = 0
        let unlisten: (() => void) | undefined
        try {
          unlisten = await listenDocOrientationDownloadProgress((progress) => {
            preprocessDownloadPct = Math.round(progress.pct)
          })
          if (target !== processingTarget) return
          await downloadDocOrientationModel()
        } finally {
          unlisten?.()
          preprocessDownloadPct = null
        }
      }

      if (target !== processingTarget) return
      if (asset.type === 'pdf') {
        await performPdfEdit({ operation: 'preprocess', rotationDegrees: pdfRotation() })
        return
      }

      // What the command reports is also what the history keeps as parameters.
      const reported: Record<string, unknown> = {}
      const outcome: { summary: string | null } = { summary: null }
      const committed = await runEditOperation(
        async (_asset, previous) => {
          const result = await preprocessImage(previous.path)
          Object.assign(reported, result)
          outcome.summary = summarizePreprocess(result, { translate, formatNumber })
          if (result.path === null) return null
          const quarterTurns = Math.round(result.rotationDegrees / 90)
          const swapped = quarterTurns % 2 === 1
          return createImageEditUndoEntry({
            ...previous,
            path: result.path,
            // The viewer reports the real size when the new file loads.
            width: swapped ? previous.height : previous.width,
            height: swapped ? previous.width : previous.height,
            annotations: rotateAnnotationsByQuarterTurns(previous.annotations, quarterTurns),
          })
        },
        { process: 'image_preprocess', params: reported }
      )
      if (
        outcome.summary &&
        (committed || reported.path === null) &&
        selectedAssetId === asset.id
      ) {
        preprocessMessage = { assetId: asset.id, text: outcome.summary }
      }
    } catch (e) {
      console.error('[ItemView] Preprocess failed:', e)
      if (target !== processingTarget) return
      editError = t('item.editFailed', { message: e instanceof Error ? e.message : String(e) })
    } finally {
      preprocessBusy = false
    }
  }

  function declinePreprocessModel() {
    preprocessConsent = null
    void handlePreprocess('decline')
  }

  function acceptPreprocessModel() {
    preprocessConsent = null
    void handlePreprocess('download')
  }

  /** How long a result stays over the viewer before it hides itself. */
  const PREPROCESS_NOTICE_MS = 4000

  $effect(() => {
    if (!preprocessMessage) return
    const timer = setTimeout(() => {
      preprocessMessage = null
    }, PREPROCESS_NOTICE_MS)
    return () => clearTimeout(timer)
  })

  $effect(() => {
    if (!unwarpMessage) return
    const timer = setTimeout(() => {
      unwarpMessage = null
    }, PREPROCESS_NOTICE_MS)
    return () => clearTimeout(timer)
  })

  const preprocessNotice = $derived(
    preprocessDownloadPct !== null
      ? translate('item.preprocess.downloading', { percent: preprocessDownloadPct })
      : preprocessBusy
        ? translate('item.preprocess.working')
        : unwarpDownloadPct !== null
          ? translate('item.unwarp.downloading', { percent: unwarpDownloadPct })
          : unwarpBusy
            ? translate('item.unwarp.working')
            : preprocessMessage && preprocessMessage.assetId === selectedAssetId
              ? preprocessMessage.text
              : unwarpMessage && unwarpMessage.assetId === selectedAssetId
                ? unwarpMessage.text
                : null
  )

  async function handleUnwarp(consentedAssetId?: string) {
    const asset = selectedAsset
    const target = processingTarget
    if (
      !asset ||
      !target ||
      unwarpBusy ||
      preprocessBusy ||
      annotationsLoading ||
      editInProgress ||
      undoInProgress ||
      duplicateAssetInProgress ||
      (consentedAssetId !== undefined && asset.id !== consentedAssetId)
    ) {
      return
    }

    unwarpBusy = true
    unwarpMessage = null
    preprocessMessage = null
    editError = null
    try {
      if (consentedAssetId === undefined) {
        const status = await uvdocModelStatus()
        if (target !== processingTarget) return
        if (!status.installed) {
          unwarpConsent = { assetId: asset.id, bytes: status.bytes }
          return
        }
      } else {
        if (selectedAssetId !== asset.id) return
        unwarpDownloadPct = 0
        let unlisten: (() => void) | undefined
        try {
          unlisten = await listenUvdocDownloadProgress((progress) => {
            if (selectedAssetId === asset.id) {
              unwarpDownloadPct = Math.round(progress.pct)
            }
          })
          if (target !== processingTarget) return
          await downloadUvdocModel()
        } finally {
          try {
            unlisten?.()
          } finally {
            unwarpDownloadPct = null
          }
        }
      }

      if (target !== processingTarget) return
      if (asset.type === 'pdf') {
        await performPdfEdit({ operation: 'unwarp', rotationDegrees: pdfRotation() })
        return
      }
      const reported: Record<string, unknown> = {}
      const committed = await runEditOperation(
        async (_asset, previous) => {
          const result = await unwarpImage(previous.path)
          Object.assign(reported, result)
          return createImageEditUndoEntry({ ...previous, path: result.path })
        },
        { process: 'image_unwarp', params: reported }
      )
      if (committed && selectedAssetId === asset.id) {
        unwarpMessage = { assetId: asset.id, text: translate('item.unwarp.complete') }
      }
    } catch (e) {
      console.error('[ItemView] Unwarp failed:', e)
      if (target !== processingTarget) return
      editError = t('item.editFailed', { message: e instanceof Error ? e.message : String(e) })
    } finally {
      unwarpBusy = false
    }
  }

  function declineUnwarpModel() {
    unwarpConsent = null
  }

  function acceptUnwarpModel() {
    const consent = unwarpConsent
    unwarpConsent = null
    if (consent) void handleUnwarp(consent.assetId)
  }

  async function restoreViewerHistory(direction: 'undo' | 'redo') {
    if (annotationsLoading || editInProgress || undoInProgress || duplicateAssetInProgress) return
    const asset = selectedAsset
    if (!asset || asset.type === 'audio') return
    const history = editHistories[asset.id]
    const entry = getLatestImageEditUndoEntry(history?.[direction] ?? [])
    if (!history || !entry) return
    const sourcePage = viewerPage
    undoInProgress = true
    try {
      if (!(await flushPendingAnnotationSave())) return
      if (selectedAssetId !== asset.id || viewerPage !== sourcePage) return
      const current =
        sourcePage === entry.page
          ? currentViewerHistoryEntry()
          : viewerPageStates.get(viewerPageKey(asset.id, entry.page))
      if (!current) return
      const previous = createImageEditUndoEntry({ ...current, path: asset.path })
      if (!(await commitViewerState(asset, previous, entry, sourcePage))) return
      if (previous.path !== entry.path) {
        void recordAssetProcess({
          assetId: asset.id,
          process: direction === 'undo' ? 'image_undo' : 'image_redo',
          params: { page: entry.page },
          previousPath: previous.path,
        })
      }
      const destination = direction === 'undo' ? 'redo' : 'undo'
      editHistories[asset.id] = {
        ...history,
        [direction]: discardLatestImageEditUndoEntry(history[direction]),
        [destination]: appendImageEditUndoEntry(history[destination], previous),
      }
      await notifyViewerEdit(asset.id, entry.path)
    } catch (e) {
      console.error(`[ItemView] ${direction} failed:`, e)
    } finally {
      undoInProgress = false
    }
  }

  async function handleUndo() {
    await restoreViewerHistory('undo')
  }

  /**
   * Shows another file of the image's version family. It is an edit like any
   * other, except that its result already exists: the same path change, the
   * same history step (undo goes back to the file shown before) and the same
   * notice to the other panes. No file is written, and the annotations are
   * the ones on screen, unchanged; the version guard then decides by itself
   * whether the layout and the text belong to the file now shown.
   */
  async function useImageVersion(version: ImageVersion, listedForAssetId: string) {
    const asset = selectedAsset
    // A version is a file of ONE image's family: it is only ever written into
    // the path of the image it was listed for.
    if (!asset || asset.id !== listedForAssetId) return
    if (!assetHasImageVersions(asset) || version.path === asset.path) return
    await runEditOperation(
      async (_asset, previous) =>
        createImageEditUndoEntry({
          ...previous,
          path: version.path,
          width: version.width ?? previous.width,
          height: version.height ?? previous.height,
        }),
      { process: 'image_use_version', params: { version: version.version } }
    )
  }

  /**
   * Annotations do not record which version they were drawn on, so they are
   * kept as they are and the person is told first that they may not match.
   */
  function requestUseImageVersion(
    version: ImageVersion,
    listedForAssetId: string
  ): void | Promise<void> {
    const asset = selectedAsset
    // The panel may still hold the list of the image shown before.
    if (!asset || asset.id !== listedForAssetId) return
    if (!assetHasImageVersions(asset)) return
    if (annotations.length > 0) {
      pendingVersionSwitch = { assetId: listedForAssetId, version }
      return
    }
    return useImageVersion(version, listedForAssetId)
  }

  async function confirmUseImageVersion() {
    const pending = pendingVersionSwitch
    pendingVersionSwitch = null
    if (!pending || pending.assetId !== selectedAssetId) return
    await useImageVersion(pending.version, pending.assetId)
  }

  async function handleRedo() {
    await restoreViewerHistory('redo')
  }

  // Track natural image dimensions for pixel coordinate conversion
  let imageNaturalW = $state(0)
  let imageNaturalH = $state(0)

  const metadataPersistor = new DebouncedMetadataPersistor({
    getItem: () => item,
    updateItem: (id, patch) => getStore().items.update(id, patch),
    onSavingChange: (saving) => {
      savingMetadata = saving
    },
    onError: (message) => {
      error = message
    },
  })

  async function handleExtractText(asset: Asset, mode: OcrMode = 'light', fromAllPages = false) {
    ocrTextPersistor.cancel(asset.id)
    ocrRequestedModes[asset.id] = mode
    ocrSentByAllPages[asset.id] = fromAllPages

    await runPendingAssetJob({
      assetId: asset.id,
      updateState: (assetId, state) => ocrStore._updateState(assetId, state),
      bumpTick: () => {
        ocrTick++
      },
      execute: () => extractText(asset.id, asset.path, asset.type, mode),
      fallbackError: 'Extraction failed',
    })
  }

  /**
   * Every OCR the person asks for in this view goes through here. It replaces
   * the text, so when the text carries corrections made by hand the person is
   * asked first; nothing starts until they accept.
   */
  function requestExtractText(asset: Asset, mode: OcrMode = 'light'): void | Promise<void> {
    const editedByHand = ocrTextEditedByHand.get(asset.id) ?? false
    if (typeof editedByHand === 'boolean') return startOrConfirmOcr(asset, mode, editedByHand)
    // Clicked before the history answered: wait for it rather than guess.
    return editedByHand.then((edited) => {
      if (selectedAssetId === asset.id) return startOrConfirmOcr(asset, mode, edited)
    })
  }

  async function startOrConfirmOcr(asset: Asset, mode: OcrMode, editedByHand: boolean) {
    if (mode === 'high' && (await localOcrhInfo()).high_on_cpu) {
      pendingCpuOcrh = { assetId: asset.id, editedByHand }
      return
    }
    return confirmHandEditsOrRun(asset, mode, editedByHand)
  }

  function confirmHandEditsOrRun(asset: Asset, mode: OcrMode, editedByHand: boolean) {
    if (editedByHand) {
      pendingOcrRerun = { assetId: asset.id, mode }
      return
    }
    return handleExtractText(asset, mode)
  }

  /**
   * OCR for every page of the document (ocr-all-pages.ts). Each page is
   * admitted to the queue as its own button would admit it, so the queue runs
   * them in turn and each page shows its own progress. `forced` is read once,
   * from the click that starts the run.
   */
  async function requestExtractAllPages(mode: OcrMode, forced = false) {
    if (mode === 'high' && (await localOcrhInfo()).high_on_cpu) {
      pendingCpuOcrhAllPages = { forced }
      return
    }
    await extractAllPages(mode, forced)
  }

  async function extractAllPages(mode: OcrMode, forced = false) {
    // One run at a time: the buttons lock from the click, so a second click
    // while planning or admitting cannot queue the pages twice.
    if (ocrAllPagesStarting !== null || ocrAllPagesRun !== null) return
    // The notice appears at the click, not after every page is admitted: while
    // the plan runs and the queue fills, the panel already shows the run
    // starting, with the buttons locked.
    ocrAllPagesStarting = mode
    ocrAllPagesRun = null
    // The document may change while planning: a run belongs to its document,
    // so only the document that asked for it ever shows it. The queue keeps
    // the admissions either way, and reopening the document rebuilds the
    // notice from it.
    const startedForItem = itemId
    try {
      const store = getStore()
      const plan = await planOcrAllPages(
        assets,
        {
          hasText: async (assetId) =>
            Boolean((await store.extractions.findByAsset(assetId))?.textContent.trim()),
          editedByHand: (assetId) => extractionIsEditedByHand(assetId),
          inQueue: async (assetId) => (await processingAssetActiveTask(assetId, 'ocr')) !== null,
          methodOf: async (assetId) =>
            (await store.extractions.findByAsset(assetId))?.method ?? null,
        },
        { forceNative: forced, mode }
      )
      if (itemId !== startedForItem) return
      // Mark every page the run sends before the run appears, so the notice
      // never reads an idle page as taken off the queue.
      for (const page of plan.queue) {
        ocrStore._updateState(page.id, { status: 'pending', progress: 0 })
      }
      ocrTick++
      ocrAllPagesRun = {
        mode,
        assetIds: plan.queue.map((page) => page.id),
        skipped: plan.skipped,
        skippedByReason: plan.skippedByReason,
      }
      // Durable per document: leaving it, switching tabs or restarting the
      // app restores the full total and the engine until the run ends.
      saveOcrAllPagesRun(startedForItem, ocrAllPagesRun)
      for (const page of plan.queue) await handleExtractText(page, mode, true)
    } finally {
      if (itemId === startedForItem) ocrAllPagesStarting = null
    }
  }

  /**
   * Rebuilds the "every page" notice for a document opened while its pages
   * are still being read: leaving and coming back, switching tabs, or
   * another pane remounting this view, wipes the component state but not the
   * queue. A run remembered when it started restores its full total and
   * engine; pages that ended while the view was closed count through their
   * stored text (read) or their missing one (failed), never as waiting. With
   * no usable memory of the run — started before this build, ended while
   * closed, or gone from the document — the notice falls back to the live
   * queue alone, with its neutral engine. Retries a failed group once, never
   * polls: the live OCR events keep every page current from there on. A run
   * started here owns the notice, so this only fills the gap when nothing
   * tracks the queue yet.
   */
  async function restoreOcrAllPagesRun(
    pages: Asset[],
    startedForItem: string,
    requestToken: number
  ) {
    let provisional: OcrAllPagesRun | null = null
    const canRestore = () =>
      itemLoadGuard.isCurrent(requestToken) &&
      itemId === startedForItem &&
      ocrAllPagesStarting === null &&
      ocrAllPagesRun === provisional
    if (pages.length < 2 || !canRestore()) return
    const pageIds = pages.map((page) => page.id)
    const startedAtEvent = ocrEventSequence
    const hasNewerEvent = (id: string) => (lastOcrEvent.get(id) ?? 0) > startedAtEvent
    const unknown = new Set<string>()
    const probed = new Map<string, AssetActiveTask>()
    // Only one group is outstanding per restore, not one IPC per page. The
    // selected-page reader can run independently while restoration is pending.
    for (let offset = 0; offset < pageIds.length; offset += OCR_ACTIVE_TASKS_BATCH_SIZE) {
      const ids = pageIds.slice(offset, offset + OCR_ACTIVE_TASKS_BATCH_SIZE)
      let active = await processingAssetsActiveOcr(ids).catch(() => null)
      if (!canRestore()) return
      if (!active) {
        active = await processingAssetsActiveOcr(ids).catch(() => null)
        if (!canRestore()) return
      }
      if (active) {
        for (const [id, task] of Object.entries(active)) probed.set(id, task)
      } else {
        // An unreadable group is not proof that its pages left the queue.
        for (const id of ids) unknown.add(id)
      }
    }
    function showConfirmed(activeIds: string[]) {
      const rebuilt = reconstructOcrAllPagesRun(pageIds, activeIds)
      if (!rebuilt) return
      // The notice reads each page's own state: reflect the queue now, with the
      // same mapping the open page gets above, so the segments and the page
      // badges agree until the events take over.
      pages.forEach((page) => {
        const activeOcr = probed.get(page.id)
        if (!activeOcr || hasNewerEvent(page.id)) return
        const running = activeOcr.state === 'running'
        ocrStore._updateState(page.id, {
          status: running ? 'running' : 'pending',
          progress:
            running && activeOcr.progressTotal
              ? Math.round((activeOcr.progressDone / activeOcr.progressTotal) * 100)
              : 0,
          stage: running ? 'running' : 'queued',
          startedAt: running ? (activeOcr.startedAt ?? undefined) : undefined,
        })
      })
      ocrTick++
      ocrAllPagesRun = rebuilt
    }
    const probe = selectedOcrProbe
    if (probe && unknown.has(probe.id)) {
      // Never hold confirmed work behind a slow fallback. Only replace this
      // notice if it still belongs to us when the selected page answers.
      if (probed.size) {
        showConfirmed([...probed.keys()])
        provisional = ocrAllPagesRun
        if (provisional) provisionalNotices.add(provisional)
      }
      const task = await probe.result
      if (!canRestore()) return
      if (task && selectedOcrProbe === probe) {
        probed.set(probe.id, task)
        unknown.delete(probe.id)
      }
    }
    const activeIds = pageIds.filter((id) => {
      if (probed.has(id)) return true
      if (!unknown.has(id) && !hasNewerEvent(id)) return false
      const { status } = ocrStore.getState(id)
      return status === 'running' || status === 'pending'
    })
    const saved = loadOcrAllPagesRun(startedForItem)
    const remembered = restoreRememberedOcrAllPagesRun(saved, pageIds, activeIds)
    if (remembered) {
      const active = new Set(activeIds)
      const storedTextById = new Map(
        await Promise.all(
          remembered.assetIds
            .filter((id) => !active.has(id) && !unknown.has(id) && !hasNewerEvent(id))
            .map(async (assetId) => {
              const extraction = await getStore()
                .extractions.findByAsset(assetId)
                .catch(() => null)
              return [assetId, extraction] as const
            })
        )
      )
      if (!canRestore()) return
      // The notice reads each page's own state: reflect the queue now for the
      // pages still in it, and the stored text for the ones that ended while
      // the view was closed, with the same mapping the open page gets above,
      // so the segments and the page badges agree until the events take over.
      pages.forEach((page) => {
        if (
          !remembered.assetIds.includes(page.id) ||
          unknown.has(page.id) ||
          hasNewerEvent(page.id)
        )
          return
        const activeOcr = probed.get(page.id)
        if (activeOcr) {
          const running = activeOcr.state === 'running'
          ocrStore._updateState(page.id, {
            status: running ? 'running' : 'pending',
            progress:
              running && activeOcr.progressTotal
                ? Math.round((activeOcr.progressDone / activeOcr.progressTotal) * 100)
                : 0,
            stage: running ? 'running' : 'queued',
            startedAt: running ? (activeOcr.startedAt ?? undefined) : undefined,
          })
          return
        }
        const extraction = storedTextById.get(page.id)
        if (extraction?.textContent.trim()) {
          ocrStore._updateState(page.id, {
            status: 'done',
            progress: 100,
            textLength: extraction.textContent.length,
            method: extraction.method,
            textContent: extraction.textContent,
          })
        } else {
          // Left the queue with no text: it failed, it is not waiting.
          ocrStore._updateState(page.id, { status: 'error', stage: 'error', progress: 0 })
        }
      })
      ocrTick++
      ocrAllPagesRun = remembered
      return
    }
    // No usable memory of the run: forget the stale entry, if any, and fall
    // back to the live queue alone.
    if (!saved?.assetIds.some((id) => unknown.has(id))) clearOcrAllPagesRun(startedForItem)
    showConfirmed(activeIds)
  }

  const ocrAllPagesProgress = $derived(
    ocrAllPagesRun
      ? summarizeOcrAllPages(ocrAllPagesRun, (assetId) => getOcrState(assetId).status)
      : null
  )

  // A run that ended well closes itself; one with errors stays until closed,
  // so an error is never cleared before someone has seen it.
  const OCR_ALL_PAGES_CLOSE_MS = 6000
  $effect(() => {
    const phase = ocrAllPagesProgress?.phase
    // A finished subset cannot end the run while the fallback is outstanding.
    if (ocrAllPagesRun && provisionalNotices.has(ocrAllPagesRun)) return
    if (phase !== 'done' && phase !== 'nothing') return
    // The run ended: forget it now, so reopening the document finds nothing
    // to restore. The notice itself lingers a moment longer, then closes.
    clearOcrAllPagesRun(itemId)
    const run = ocrAllPagesRun
    const timer = setTimeout(() => {
      if (ocrAllPagesRun === run) ocrAllPagesRun = null
    }, OCR_ALL_PAGES_CLOSE_MS)
    return () => clearTimeout(timer)
  })

  /** Closes a run notice that stays until closed, and forgets its run. */
  function dismissOcrAllPagesNotice() {
    clearOcrAllPagesRun(itemId)
    ocrAllPagesRun = null
  }

  async function confirmCpuOcrhAllPages() {
    const pending = pendingCpuOcrhAllPages
    pendingCpuOcrhAllPages = null
    if (!pending) return
    await extractAllPages('high', pending.forced)
  }

  async function confirmCpuOcrh() {
    const pending = pendingCpuOcrh
    pendingCpuOcrh = null
    const asset = selectedAsset
    if (!pending || !asset || asset.id !== pending.assetId) return
    await confirmHandEditsOrRun(asset, 'high', pending.editedByHand)
  }

  /** The OCRL button of the Text tab, from the warning OCRH showed. */
  async function useOcrlInstead() {
    const pending = pendingCpuOcrh
    pendingCpuOcrh = null
    const asset = selectedAsset
    if (!pending || !asset || asset.id !== pending.assetId) return
    rightPanelTab = 'text'
    await itemTextPanel?.requestOcrl(asset)
  }

  async function useOcrlInsteadAllPages() {
    const pending = pendingCpuOcrhAllPages
    pendingCpuOcrhAllPages = null
    if (!pending || !selectedAsset) return
    rightPanelTab = 'text'
    await itemTextPanel?.requestOcrl(selectedAsset, pending.forced)
  }

  async function confirmOcrRerun() {
    const pending = pendingOcrRerun
    pendingOcrRerun = null
    // The asset as it is now: its path may have changed while the dialog was open.
    const asset = selectedAsset
    if (!pending || !asset || asset.id !== pending.assetId) return
    await handleExtractText(asset, pending.mode)
  }

  /**
   * Computes the layout of the image on screen again, with the same OCR
   * action the Text tab offers. The new layout replaces the stale one.
   */
  function rerunStaleLayout() {
    const asset = selectedAsset
    const stale = layoutOtherVersion
    if (!asset || !stale) return
    void rerunWithEngineOf(asset, stale.model)
  }

  /**
   * Reads the text of the image on screen again, with the engine that read the
   * stale one. Both OCRL engines store the same method, and every OCR replaces
   * the layout: a V4 one says the shared engine read this text.
   */
  function rerunStaleText() {
    const asset = selectedAsset
    const stale = textOtherVersion
    if (!asset || !stale) return
    // While this page's layout loads, `assetLayout` is still the previous one's.
    const current = assetLayout?.assetId === asset.id ? assetLayout : null
    const layoutModel = (layoutOtherVersion ?? current)?.model
    void rerunWithEngineOf(asset, layoutModel === V4_LAYOUT_MODEL ? V4_LAYOUT_MODEL : stale.method)
  }

  async function rerunWithEngineOf(asset: Asset, model: string) {
    const mode = layoutRerunMode(model, await chosenOcrlEngine())
    if (selectedAsset?.id !== asset.id) return
    if (mode !== 'v6_tiny') return requestExtractText(selectedAsset, mode)
    // The consent dialog and the install status live in the Text tab.
    rightPanelTab = 'text'
    await itemTextPanel?.requestTinyOcr(selectedAsset)
  }

  async function handleTranscribeAudio(asset: Asset) {
    await runPendingAssetJob({
      assetId: asset.id,
      updateState: (assetId, state) => transcriptionStore._updateState(assetId, state),
      bumpTick: () => {
        transcriptionTick++
      },
      execute: async () => {
        // Finish debounced edits before the automatic writer can replace them.
        await transcriptionTextPersistor.flushAndWait(asset.id)
        markInflight(transcriptionJobKey(asset.id))
        try {
          await transcribeAudio(asset.id, asset.path)
        } catch (transcriptionError) {
          clearInflight(transcriptionJobKey(asset.id))
          throw transcriptionError
        }
        const nextEditedText = new Map(transEditedText)
        nextEditedText.delete(asset.id)
        transEditedText = nextEditedText
      },
      fallbackError: 'Transcription failed',
    })
  }

  function getOcrState(assetId: string) {
    // Depend on ocrTick to trigger Svelte reactivity when events arrive
    void ocrTick
    return ocrStore.getState(assetId)
  }

  function getTranscriptionState(assetId: string) {
    void transcriptionTick
    return transcriptionStore.getState(assetId)
  }

  function getNlpState(assetId: string | null = selectedAsset?.id ?? null) {
    void nlpTick
    return nlpStore.getState(itemId, assetId)
  }

  /**
   * Shows again the jobs that kept running while the user was on another
   * screen: the stores below are created with the view, so they start idle.
   * `assetId` null restores the item-level runs only.
   */
  function restoreInflightJobs(assetId: string | null) {
    const busy = (status: string) => status === 'pending' || status === 'running'
    const nlpState = nlpStore.getState(itemId, assetId)
    for (const job of ['embed', 'ner', 'fts'] as const) {
      const scopedAssetId = job === 'fts' ? null : assetId
      if (busy(nlpState[job]) || !isInflight(nlpJobKey(job, itemId, scopedAssetId))) continue
      nlpStore._setJobStatus(itemId, job, 'pending', undefined, scopedAssetId)
    }
    const targetId = assetId ?? itemId
    if (
      !busy(nlpStore.getState(itemId).triples) &&
      isInflight(llmJobKey('extract_triples', targetId))
    ) {
      nlpStore._setJobStatus(itemId, 'triples', 'pending')
    }
    if (isInflight(llmJobKey('summarize', targetId))) {
      llmStore.restoreActiveJob(targetId, 'summarize')
    }
    if (assetId && isInflight(llmJobKey('correct_ocr', assetId)) && !correctingOcrAssetId) {
      correctingOcrAssetId = assetId
    }
    if (
      assetId &&
      isInflight(transcriptionJobKey(assetId)) &&
      !busy(transcriptionStore.getState(assetId).status)
    ) {
      transcriptionStore._updateState(assetId, { status: 'pending', progress: 0 })
    }
    nlpTick++
    llmTick++
    transcriptionTick++
  }

  async function handleIndexFts() {
    nlpStore._setJobStatus(itemId, 'fts', 'pending')
    nlpTick++
    markInflight(nlpJobKey('fts', itemId))
    try {
      await indexFts(itemId)
    } catch (e) {
      clearInflight(nlpJobKey('fts', itemId))
      nlpStore._setJobStatus(itemId, 'fts', 'error', e instanceof Error ? e.message : 'Failed')
      nlpTick++
    }
  }

  let activeAssetSummary = $derived(
    selectedAsset
      ? `${getAssetTypeLabel(selectedAsset.type)} · ${getAssetPathLabel(selectedAsset.path)}`
      : translate('item.assetNoSelection')
  )

  function isCurrentSelectedAsset(asset: Asset | null) {
    return (selectedAsset?.id ?? null) === (asset?.id ?? null)
  }

  async function handleEmbedAsset() {
    if (!selectedAsset) {
      nlpStore._setJobStatus(
        itemId,
        'embed',
        'error',
        'Select an asset before generating embeddings.'
      )
      nlpTick++
      return
    }

    const assetId = selectedAsset.id
    nlpStore._setJobStatus(itemId, 'embed', 'pending', undefined, assetId)
    nlpTick++
    markInflight(nlpJobKey('embed', itemId, assetId))
    try {
      await embedAsset(itemId, assetId)
    } catch (e) {
      clearInflight(nlpJobKey('embed', itemId, assetId))
      nlpStore._setJobStatus(
        itemId,
        'embed',
        'error',
        e instanceof Error ? e.message : 'Failed',
        assetId
      )
      nlpTick++
    }
  }

  async function handleExtractEntities() {
    const assetId = selectedAsset?.id ?? null
    nlpStore._setJobStatus(itemId, 'ner', 'pending', undefined, assetId)
    nlpTick++
    markInflight(nlpJobKey('ner', itemId, assetId))
    try {
      if (assetId) {
        await extractEntitiesForAsset(itemId, assetId)
      } else {
        await extractEntities(itemId)
      }
    } catch (e) {
      clearInflight(nlpJobKey('ner', itemId, assetId))
      nlpStore._setJobStatus(
        itemId,
        'ner',
        'error',
        e instanceof Error ? e.message : 'Failed',
        assetId
      )
      nlpTick++
    }
  }

  async function loadEntities(asset: Asset | null = selectedAsset) {
    const requestToken = entitiesLoadGuard.next()
    try {
      const store = getStore()
      let allEntities: Entity[]
      if (asset) {
        allEntities = (await store.entities.findByAssetId(itemId, asset.id)) as Entity[]
      } else {
        allEntities = (await store.entities.findByItemId(itemId)) as Entity[]
      }
      // Display filter: hide low-confidence automatic entities. The floor is 0.85
      // (inclusive) so the local spaCy NER (which assigns a flat 0.85 trust score)
      // is shown, while genuinely lower-confidence LLM entities stay hidden.
      const nextEntities = allEntities.filter(
        (entity) => entity.confidence == null || entity.confidence >= 0.85
      )
      if (allEntities.length > 0 && nextEntities.length === 0) {
        console.warn('[ItemView] Confidence display filter (>= 0.85) hid all stored entities', {
          storedCount: allEntities.length,
          visibleCount: nextEntities.length,
        })
      }
      if (!entitiesLoadGuard.isCurrent(requestToken) || !isCurrentSelectedAsset(asset)) {
        return null
      }
      entities = nextEntities
      return nextEntities
    } catch {
      if (!entitiesLoadGuard.isCurrent(requestToken) || !isCurrentSelectedAsset(asset)) {
        return null
      }
      // Non-fatal: entities panel shows empty state
      entities = []
      return []
    }
  }

  async function reloadEntitiesAndGeoMarkers(asset: Asset | null = selectedAsset) {
    const nextEntities = await loadEntities(asset)
    if (!nextEntities) return
    await loadGeoMarkers(nextEntities, asset)
  }

  async function handleCreateEntity(): Promise<boolean> {
    const value = normalizeManualEntityValue(newEntityValue)
    if (!value) return false
    try {
      const createdEntity = await getStore().entities.create(
        buildManualEntityCreatePayload({
          itemId,
          assetId: selectedAsset?.id ?? null,
          entityType: newEntityType,
          value,
        })
      )
      if (newEntityType === 'place') {
        await geocodeEntity(createdEntity.id)
      }
      newEntityValue = ''
      newEntityType = 'organization'
      entityActionError = null
      await reloadEntitiesAndGeoMarkers()
      return true
    } catch (e) {
      entityActionError = e instanceof Error ? e.message : 'Failed to add entity'
      return false
    }
  }

  function startEditingEntity(entity: Entity) {
    editingEntityId = entity.id
    editingEntityValue = entity.value
    entityActionError = null
  }

  function cancelEditingEntity() {
    editingEntityId = null
    editingEntityValue = ''
  }

  function handleEditingEntityValueChange(value: string) {
    editingEntityValue = value
  }

  async function handleSaveEntity(
    entityId: string,
    nextValue = editingEntityValue,
    nextType?: Parameters<typeof buildManualEntityUpdatePayload>[2]
  ) {
    const value = normalizeManualEntityValue(nextValue)
    if (!value) return
    const entity = entities.find((candidate) => candidate.id === entityId)
    if (!entity) return
    try {
      const payload = buildManualEntityUpdatePayload(entity, value, nextType)
      await getStore().entities.update(entityId, payload)
      if (payload.entityType === 'place') {
        await geocodeEntity(entityId)
      }
      cancelEditingEntity()
      entityActionError = null
      await reloadEntitiesAndGeoMarkers()
    } catch (e) {
      entityActionError = e instanceof Error ? e.message : 'Failed to save entity'
    }
  }

  async function handleDeleteEntity(entityId: string) {
    try {
      await getStore().entities.delete(entityId)
      if (editingEntityId === entityId) {
        cancelEditingEntity()
      }
      entityActionError = null
      await reloadEntitiesAndGeoMarkers()
    } catch (e) {
      entityActionError = e instanceof Error ? e.message : 'Failed to delete entity'
    }
  }

  /**
   * Persiste una tripleta cargada a mano, con el mismo alcance por página que
   * las extraídas: queda atada al asset seleccionado, o al item cuando no hay
   * ninguno. Devuelve `true` solo si la escritura llegó a la base.
   */
  async function handleCreateTriple(draft: {
    subject: string
    predicate: string
    object: string
  }): Promise<boolean> {
    try {
      await getStore().triples.create({
        itemId,
        assetId: selectedAsset?.id ?? null,
        ...draft,
      })
      tripleActionError = null
      await loadTriples()
      return true
    } catch (e) {
      tripleActionError = e instanceof Error ? e.message : 'Failed to add triple'
      return false
    }
  }

  /**
   * Persiste la edición de UNA tripleta. Devuelve `true` solo si la escritura
   * llegó a la base: el panel usa ese booleano para decidir si cierra la fila
   * o la deja abierta con lo que el usuario había tipeado.
   */
  async function handleSaveTriple(
    tripleId: string,
    draft: { subject: string; predicate: string; object: string }
  ): Promise<boolean> {
    try {
      await getStore().triples.update(tripleId, draft)
      tripleActionError = null
      await loadTriples()
      return true
    } catch (e) {
      tripleActionError = e instanceof Error ? e.message : 'Failed to save triple'
      return false
    }
  }

  async function handleDeleteTriple(tripleId: string) {
    try {
      await getStore().triples.delete(tripleId)
      tripleActionError = null
      await loadTriples()
    } catch (e) {
      tripleActionError = e instanceof Error ? e.message : 'Failed to delete triple'
    }
  }

  async function handleSaveMapLocation(entityId: string, latitude: number, longitude: number) {
    await getStore().entities.setManualLocation(entityId, latitude, longitude)
    await loadGeoMarkers()
  }

  async function handleResetMapLocation(entityId: string) {
    await getStore().entities.resetManualLocation(entityId)
    await loadGeoMarkers()
  }

  async function loadFtsIndexed() {
    const requestToken = ftsIndexedLoadGuard.next()
    try {
      const indexed = await getStore().fts.isItemIndexed(itemId)
      if (!ftsIndexedLoadGuard.isCurrent(requestToken)) return
      // Escribir solo ante un cambio real: una asignación incondicional dentro
      // de una carga disparada por un efecto lo vuelve a disparar.
      if (ftsIndexed !== indexed) ftsIndexed = indexed
    } catch {
      if (!ftsIndexedLoadGuard.isCurrent(requestToken)) return
      if (ftsIndexed) ftsIndexed = false
    }
  }

  async function loadAssetEmbedded(asset: Asset | null = selectedAsset) {
    const requestToken = assetEmbeddedLoadGuard.next()
    if (!asset) {
      if (assetEmbedded) assetEmbedded = false
      return
    }

    try {
      const embedded = await getStore().assets.hasEmbedding(asset.id)
      if (!assetEmbeddedLoadGuard.isCurrent(requestToken) || !isCurrentSelectedAsset(asset)) {
        return
      }
      if (assetEmbedded !== embedded) assetEmbedded = embedded
    } catch {
      if (!assetEmbeddedLoadGuard.isCurrent(requestToken) || !isCurrentSelectedAsset(asset)) {
        return
      }
      if (assetEmbedded) assetEmbedded = false
    }
  }

  async function loadSimilarAssets(asset: Asset | null = selectedAsset) {
    const requestToken = similarAssetsLoadGuard.next()
    if (!asset) {
      similarAssets = []
      return
    }

    try {
      const nextSimilarAssets = await fetchSimilarAssets(asset.id, 5)
      if (!similarAssetsLoadGuard.isCurrent(requestToken) || !isCurrentSelectedAsset(asset)) {
        return
      }
      similarAssets = nextSimilarAssets
    } catch {
      if (!similarAssetsLoadGuard.isCurrent(requestToken) || !isCurrentSelectedAsset(asset)) {
        return
      }
      similarAssets = []
    }
  }

  function navigateToFtsItem(item: { itemId: string; title: string; collectionId: string }) {
    // A full-text search result is a different document: push it so Back
    // returns to the item the search was run from.
    navigation.navigate({
      name: 'item',
      itemId: item.itemId,
      collectionId: item.collectionId,
      collectionName: '',
      itemTitle: item.title || item.itemId,
    })
  }

  function openSimilarAssetPreview(asset: SimilarAsset) {
    previewedSimilarAsset = asset
  }

  async function loadSimilarAssetFullText(assetId: string): Promise<string | null> {
    const store = getStore()
    const [extraction, transcription] = await Promise.all([
      store.extractions.findByAsset(assetId),
      store.transcriptions.findByAsset(assetId),
    ])
    const parts = [extraction?.textContent, transcription?.textContent]
      .map((text) => text?.trim() ?? '')
      .filter(Boolean)

    return parts.length > 0 ? parts.join('\n\n') : null
  }

  function closeSimilarAssetPreview() {
    previewedSimilarAsset = null
  }

  function resetFtsSearchState() {
    ftsResults = []
    ftsSearchError = null
    ftsSearching = false
    ftsDebug = null
  }

  async function runFtsSearch(rawQuery: string) {
    const requestToken = ftsSearchLoadGuard.next()
    const query = rawQuery.trim()
    if (!query) {
      if (ftsSearchLoadGuard.isCurrent(requestToken)) {
        resetFtsSearchState()
      }
      return
    }

    ftsSearching = true
    ftsSearchError = null

    try {
      const store = getStore()
      if (isDev) {
        const stats = await store.fts.stats()
        if (!ftsSearchLoadGuard.isCurrent(requestToken)) return
        ftsIndexedRows = stats.totalRows
      }

      const response = await store.fts.searchWithDebug(query, 10)
      if (!ftsSearchLoadGuard.isCurrent(requestToken)) return
      const rows = response.results

      const collectionNames = new Map<string, Promise<string | null>>()
      const collectionName = (id: string) => {
        let name = collectionNames.get(id)
        if (!name) {
          name = store.collections.findById(id).then((found) => found?.name ?? null)
          collectionNames.set(id, name)
        }
        return name
      }
      const hydrated = await Promise.all(
        rows.map(async (row): Promise<ItemFtsResult | null> => {
          const found = await store.items.findById(row.itemId)
          if (!found) return null

          return {
            itemId: found.id,
            title: found.title,
            collectionId: found.collectionId,
            collectionName: await collectionName(found.collectionId),
            snippet: null,
            foundAs: row.approximate ? (row.variants ?? []) : null,
          }
        })
      )
      const found = hydrated.filter((row): row is ItemFtsResult => !!row)
      // Variants count as terms: an approximate result holds the variant, not
      // the word typed.
      const terms = [
        ...new Set([...getHighlightTerms(query), ...found.flatMap((row) => row.foundAs ?? [])]),
      ]
      const snippets = await fetchSearchSnippets(
        found.map((row) => row.itemId),
        terms
      )

      if (!ftsSearchLoadGuard.isCurrent(requestToken)) return
      ftsResults = found.map((row) => ({ ...row, snippet: snippets.get(row.itemId) ?? null }))

      if (isDev) {
        if (!ftsSearchLoadGuard.isCurrent(requestToken)) return
        ftsDebug = {
          ...response.debug,
          hydratedCount: ftsResults.length,
        }
      }
    } catch {
      if (!ftsSearchLoadGuard.isCurrent(requestToken)) return
      ftsResults = []
      ftsSearchError = 'No se pudo ejecutar la búsqueda full-text.'
      if (isDev) {
        ftsDebug = null
      }
    } finally {
      if (ftsSearchLoadGuard.isCurrent(requestToken)) {
        ftsSearching = false
      }
    }
  }

  async function loadFtsStats() {
    if (!isDev) return

    try {
      const store = getStore()
      const stats = await store.fts.stats()
      ftsIndexedRows = stats.totalRows
    } catch {
      ftsIndexedRows = null
    }
  }

  /**
   * The complete raw range to mark when this view was opened by following a
   * citation. `$navigation` keeps it reactive because this view is reused while
   * moving between documents.
   */
  const occurrenceSession = $derived(
    $navigation.current.name === 'item' ? ($navigation.current.occurrenceSession ?? null) : null
  )
  const occurrenceTargets = $derived(occurrenceSession?.targets)
  const deferSimilarAssets = $derived(
    occurrenceSession !== null && (!rightPanelOpen || rightPanelTab !== 'search')
  )
  type OccurrenceStep = {
    targetIndex: number
    matchIndex: number
    assetId: string | null
    rawText: string
    passage: OccurrencePassage | null
  }
  let occurrenceSteps = $state.raw<OccurrenceStep[]>([])
  let occurrencesLoading = $state(false)
  const sourceError = $derived(
    occurrenceSession !== null &&
      sourceRead?.assetId === selectedAssetId &&
      sourceRead?.text === null
  )

  // Both opening effects need the same asset list. Share only within this
  // flush: a later navigation or reload must read the archive again.
  let openingAssets: { itemId: string; rows: Promise<Asset[]> } | null = null

  // Resolve item-level rows across visible pages, not an arbitrary first image.
  // This is read-only; a session owns a snapshot and never writes extracted text.
  $effect(() => {
    const targets = occurrenceTargets
    occurrenceSteps = []
    const first = targets?.[0]
    if (!targets || !first) {
      occurrencesLoading = false
      return
    }
    occurrencesLoading = true
    let cancelled = false
    const isCancelled = () => cancelled
    const store = getStore()
    const texts = new Map<string, string>()
    const steps: OccurrenceStep[] = []
    const candidatesFor = (target: OccurrenceTarget, available: Asset[]) =>
      target.assetId ? available.filter((asset) => asset.id === target.assetId) : available

    async function appendSteps(target: OccurrenceTarget, targetIndex: number, candidates: Asset[]) {
      let matchIndex = 0
      for (const asset of candidates) {
        let rawText = texts.get(asset.id)
        if (rawText === undefined) {
          rawText = await (
            asset.type === 'audio'
              ? store.transcriptions.findByAsset(asset.id)
              : store.extractions.findByAsset(asset.id)
          ).then(
            (row) => row?.textContent ?? '',
            () => ''
          )
          if (cancelled) return
          texts.set(asset.id, rawText)
        }
        for (const passage of locateOccurrences(rawText, target)) {
          steps.push({ targetIndex, matchIndex: matchIndex++, assetId: asset.id, rawText, passage })
        }
      }
      if (!matchIndex) {
        steps.push({
          targetIndex,
          matchIndex: 0,
          assetId: target.assetId ?? candidates[0]?.id ?? null,
          rawText: '',
          passage: null,
        })
      }
    }

    void (async () => {
      const rows = store.assets.findByItem(first.itemId)
      openingAssets = { itemId: first.itemId, rows }
      queueMicrotask(() => {
        if (openingAssets?.rows === rows) openingAssets = null
      })
      const firstAssets = await rows.then(visibleAssets, () => [])
      if (cancelled) return
      await appendSteps(first, 0, candidatesFor(first, firstAssets))
      if (cancelled) return
      const remaining = targets.slice(1)
      if (remaining.length) {
        // Mark the first source without waiting for the remaining documents.
        if (occurrenceSession?.index === 0) occurrenceSteps = [...steps]
        const otherItems = [...new Set(remaining.map((target) => target.itemId))].filter(
          (id) => id !== first.itemId
        )
        const available = await store.assets.findByItems(otherItems, isCancelled)
        if (cancelled) return
        for (const [id, rows] of available) available.set(id, visibleAssets(rows))
        available.set(first.itemId, firstAssets)
        const remainingCandidates = remaining.map((target) =>
          candidatesFor(target, available.get(target.itemId) ?? [])
        )
        const pageIds = new Set<string>()
        for (const candidates of remainingCandidates) {
          for (const asset of candidates) {
            if (asset.type !== 'audio' && !texts.has(asset.id)) pageIds.add(asset.id)
          }
        }
        const extracted = await store.assets.findExtractionTexts([...pageIds], isCancelled)
        if (cancelled) return
        for (const id of pageIds) texts.set(id, extracted.get(id) ?? '')
        for (const [index, target] of remaining.entries()) {
          await appendSteps(target, index + 1, remainingCandidates[index]!)
          if (cancelled) return
        }
      }
      occurrenceSteps = steps
    })()
      .catch(() => {
        // Missing/deleted/unreadable text is evidence unavailable, never an exact match.
        if (!cancelled) {
          occurrenceSteps = targets.map((target, targetIndex) => ({
            targetIndex,
            matchIndex: 0,
            assetId: target.assetId,
            rawText: '',
            passage: null,
          }))
        }
      })
      .finally(() => {
        if (!cancelled) occurrencesLoading = false
      })
    return () => {
      cancelled = true
    }
  })

  const occurrenceStepIndex = $derived(
    Math.max(
      0,
      occurrenceSteps.findIndex(
        (step) =>
          step.targetIndex === occurrenceSession?.index &&
          step.matchIndex === (occurrenceSession?.matchIndex ?? 0)
      )
    )
  )
  const occurrenceStep = $derived(occurrenceSteps[occurrenceStepIndex] ?? null)
  // A document-level target can still be moving from an empty cover to its passage.
  const sourcePending = $derived.by(() => {
    if (!occurrenceSession || !selectedAssetId) return false
    if (sourceRead?.assetId !== selectedAssetId) return true
    if (occurrenceSession.targets[occurrenceSession.index]?.assetId) return false
    if (!occurrenceStep) return occurrencesLoading
    return !!occurrenceStep.passage && occurrenceStep.assetId !== selectedAssetId
  })
  const occurrenceText = $derived(
    selectedAsset?.type === 'audio' ? textPanelTranscriptionEditedText : textPanelOcrEditedText
  )
  const occurrencePassage = $derived(
    occurrenceStep?.assetId === selectedAssetId && occurrenceStep.rawText === occurrenceText
      ? occurrenceStep.passage
      : null
  )
  const occurrenceCitationRange = $derived(
    occurrencePassage
      ? {
          start: occurrencePassage.start,
          end: occurrencePassage.end,
          text: occurrenceText.slice(occurrencePassage.start, occurrencePassage.end),
        }
      : null
  )

  function navigateOccurrence(index: number) {
    const session = occurrenceSession
    const step = occurrenceSteps[index]
    const target = step && session?.targets[step.targetIndex]
    if (!step || !target || !session) return
    if (target.itemId === itemId) selectAssetById(step.assetId)
    navigation.replace({
      name: 'item',
      collectionId: target.collectionId,
      collectionName: target.collectionName,
      itemId: target.itemId,
      itemTitle: target.itemTitle,
      assetId: step.assetId,
      occurrenceSession: { ...session, index: step.targetIndex, matchIndex: step.matchIndex },
    })
  }

  $effect(() => {
    const step = occurrenceStep
    if (!step || loading || !occurrenceSession || step.targetIndex !== occurrenceSession.index)
      return
    const current = $navigation.current
    if (current.name === 'item' && current.itemId === itemId && current.assetId !== step.assetId) {
      untrack(() => navigateOccurrence(occurrenceStepIndex))
    }
  })

  const citationRange = $derived(
    occurrenceSession
      ? occurrenceCitationRange
      : $navigation.current.name === 'item' &&
          (!$navigation.current.assetId || $navigation.current.assetId === selectedAsset?.id)
        ? ($navigation.current.citationRange ?? null)
        : null
  )

  /** The second to seek an audio asset to, from a chat citation of a transcript. */
  const citationSeconds = $derived(
    $navigation.current.name === 'item' &&
      (!$navigation.current.assetId || $navigation.current.assetId === selectedAsset?.id)
      ? ($navigation.current.citationSeconds ?? null)
      : null
  )

  const ftsSearchController = new FtsSearchController({
    getQuery: () => ftsQuery,
    setQuery: (value) => {
      ftsQuery = value
    },
    reset: resetFtsSearchState,
    search: runFtsSearch,
  })

  function handleFtsInput(event: Event) {
    const value = (event.currentTarget as HTMLInputElement).value
    ftsSearchLoadGuard.invalidate()
    ftsSearchController.handleInput(value)
  }

  function handleFtsKeydown(event: KeyboardEvent) {
    if (event.key === 'Enter' || event.key === 'Escape') {
      ftsSearchLoadGuard.invalidate()
    }
    ftsSearchController.handleKeydown(event)
  }

  function handleFtsClear() {
    ftsSearchLoadGuard.invalidate()
    ftsSearchController.handleInput('')
  }

  async function loadTriples(asset: Asset | null = selectedAsset) {
    const requestToken = triplesLoadGuard.next()
    try {
      const store = getStore()
      const nextTriples = asset
        ? await store.triples.findByAssetId(itemId, asset.id)
        : await store.triples.findByItemId(itemId)
      if (!triplesLoadGuard.isCurrent(requestToken) || !isCurrentSelectedAsset(asset)) {
        return
      }
      triples = nextTriples
    } catch {
      if (!triplesLoadGuard.isCurrent(requestToken) || !isCurrentSelectedAsset(asset)) {
        return
      }
      triples = []
    }
  }

  async function refreshNotesForAsset(asset: Asset | null = selectedAsset) {
    const requestToken = notesLoadGuard.next()
    const loadedNotes = await loadNotesForAsset(asset)
    if (!notesLoadGuard.isCurrent(requestToken) || !isCurrentSelectedAsset(asset)) {
      return false
    }
    notes = loadedNotes
    return true
  }

  async function reloadSelectedAssetPersistedState(options: {
    layout?: boolean
    entities?: boolean
    triples?: boolean
    similarAssets?: boolean
    embedded?: boolean
  }) {
    const asset = selectedAsset
    if (!asset) return

    const reloads: Promise<unknown>[] = []

    if (options.layout && asset.type !== 'audio') {
      reloads.push(reloadLayoutForAsset(asset))
    }
    if (options.entities) {
      reloads.push(reloadEntitiesAndGeoMarkers(asset))
    }
    if (options.triples) {
      reloads.push(loadTriples(asset))
    }
    if (options.similarAssets && !deferSimilarAssets) {
      reloads.push(loadSimilarAssets(asset))
    }
    if (options.embedded) {
      reloads.push(loadAssetEmbedded(asset))
    }

    await Promise.allSettled(reloads)
  }

  function handleMetadataChange(metadata: Record<string, string>) {
    metadataPersistor.schedule(metadata)
  }

  async function handleSaveNote(content: string) {
    const asset = selectedAsset
    try {
      error = null
      const store = getStore()
      await store.notes.create({ itemId, assetId: asset?.id ?? null, content })
      await refreshNotesForAsset(asset)
    } catch (e) {
      error = e instanceof Error ? e.message : 'Failed to save note'
    }
  }

  let pendingDeleteNoteId = $state<string | null>(null)
  let deletingNote = $state(false)

  async function handleDeleteNote(noteId: string) {
    const asset = selectedAsset
    try {
      error = null
      deletingNote = true
      const store = getStore()
      await store.notes.delete(noteId)
      await refreshNotesForAsset(asset)
      const nextNoteState = getNoteStateAfterDelete(
        { expandedNoteId, editingNoteId, pendingDeleteNoteId },
        noteId
      )
      expandedNoteId = nextNoteState.expandedNoteId
      editingNoteId = nextNoteState.editingNoteId
      pendingDeleteNoteId = nextNoteState.pendingDeleteNoteId
    } catch (e) {
      error = e instanceof Error ? e.message : 'Failed to delete note'
    } finally {
      deletingNote = false
    }
  }

  // Note editing state
  let editingNoteId = $state<string | null>(null)
  let expandedNoteId = $state<string | null>(null)

  /**
   * Opens the note a link led here to (§13).
   *
   * The navigation carries it only when the view was reached by following a
   * note link, so on every other route this does nothing and the panel behaves
   * exactly as it always has. It runs once per arrival rather than on every
   * change, so collapsing the note by hand is not undone a moment later.
   */
  let openedNoteFromLink: string | null = null
  $effect(() => {
    const target = navigation.current.name === 'item' ? (navigation.current.noteId ?? null) : null
    if (!target || target === openedNoteFromLink) return
    openedNoteFromLink = target
    rightPanelTab = 'notes'
    expandedNoteId = target
  })

  function openDeleteNoteConfirm(noteId: string) {
    pendingDeleteNoteId = noteId
  }

  function handleDeleteNoteCancel() {
    if (!canCancelDelete(deletingNote)) return
    pendingDeleteNoteId = null
  }

  async function handleDeleteNoteConfirm() {
    if (!pendingDeleteNoteId || deletingNote) return
    await handleDeleteNote(pendingDeleteNoteId)
  }

  function handleEditNote(note: Note) {
    editingNoteId = note.id
  }

  function toggleNoteExpanded(noteId: string) {
    expandedNoteId = getNextExpandedNoteId(expandedNoteId, noteId)
  }

  async function handleSaveEdit(noteId: string, content: string) {
    if (isNoteHtmlEffectivelyEmpty(content)) return
    const asset = selectedAsset
    try {
      error = null
      const store = getStore()
      await store.notes.update(noteId, content)
      await refreshNotesForAsset(asset)
      editingNoteId = null
    } catch (e) {
      error = e instanceof Error ? e.message : 'Failed to update note'
    }
  }

  function handleCancelEdit() {
    editingNoteId = null
  }

  /** Load notes scoped to the current asset (plus item-level notes). */
  async function loadNotesForAsset(asset: Asset | null = selectedAsset): Promise<Note[]> {
    const store = getStore()
    return loadNotesForAssetScope({
      itemId,
      asset,
      findByItem: (itemId) => store.notes.findByItem(itemId),
      findByAsset: (itemId, assetId) => store.notes.findByAsset(itemId, assetId),
    })
  }

  async function loadData() {
    const requestToken = itemLoadGuard.next()
    try {
      loading = true
      error = null
      lastHandledNavigationAssetId = null
      const store = getStore()
      const [loadedItem, loadedAssets, loadedCollection] = await Promise.all([
        store.items.findById(itemId),
        openingAssets?.itemId === itemId ? openingAssets.rows : store.assets.findByItem(itemId),
        store.collections.findById(collectionId),
      ])
      // Discard stale responses: a newer navigation may have started another
      // loadData while this one was awaiting.
      if (!itemLoadGuard.isCurrent(requestToken)) return
      item = loadedItem
      // The rule moved to `asset-visibility.ts` so that anything else needing
      // "an asset of this item" applies the same one. It was written here, and
      // filing a note against `findByItem(...)[0]` elsewhere put it on the
      // container this line hides — saved, and shown on none of the pages.
      assets = visibleAssets(loadedAssets)
      // Commit the child selection with the new parent's asset list. Resetting
      // before the await lets pending asset effects from the previous item
      // restore its index while this request is in flight.
      // Open on the asset the collection card shows. The strip is sorted by
      // path when no page order was set, and the card is not, so "the first
      // one" would open a different picture than the thumbnail promised.
      selectedAssetIndex = openingAssetIndex(assets, AssetRepo.primaryOf(loadedAssets))
      if (correctingOcrAssetId && !assets.some((asset) => asset.id === correctingOcrAssetId)) {
        correctingOcrAssetId = null
      }
      collection = loadedCollection
      if (navigation.current.name === 'item' && navigation.current.itemId === itemId) {
        selectAssetById(navigation.current.assetId)
      }
      // Asset-scoped data (notes, entities, triples, similar assets) will be loaded by the selectedAsset effect
      // The notice is component state: reopening the document rebuilds it from
      // the live queue. Skipped while a run started here owns the notice.
      void restoreOcrAllPagesRun(
        assets.filter((asset) => asset.type !== 'audio'),
        itemId,
        requestToken
      )
      void loadTopics()
      void loadTopicSuggestions()
      void loadFtsIndexed()
    } catch (e) {
      if (!itemLoadGuard.isCurrent(requestToken)) return
      error = e instanceof Error ? e.message : 'Failed to load item'
    } finally {
      // The newer invocation owns `loading`; it set it to true synchronously.
      if (itemLoadGuard.isCurrent(requestToken)) {
        loading = false
      }
    }
  }

  async function reloadLayoutForAsset(asset: Asset | null) {
    const requestToken = layoutLoadGuard.next()

    if (!asset || asset.type === 'audio') {
      assetLayout = null
      staleLayout = null
      layoutLoading = false
      layoutError = null
      return
    }

    layoutLoading = true
    layoutError = null

    try {
      const layout = await getLayoutByAsset(asset.id)
      if (!layoutLoadGuard.isCurrent(requestToken) || selectedAsset?.id !== asset.id) {
        return
      }

      // The backend answers for the file `assets.path` names right now, so the
      // check is always about the image on screen. It never throws.
      const check: LayoutVersionCheck = layout
        ? await checkLayoutVersion(asset, layout)
        : { status: 'matches' }
      if (!layoutLoadGuard.isCurrent(requestToken) || selectedAsset?.id !== asset.id) {
        return
      }

      if (!layoutBoxBusy) layoutBoxDraft = null
      if (layout && check.status === 'other_version') {
        // `showLayout` is left alone: the overlay comes back by itself when
        // the image returns to the version of this layout.
        assetLayout = null
        staleLayout = { assetId: asset.id, model: layout.model, verdict: check }
        return
      }
      staleLayout = null
      if (check.status === 'unknown') {
        // The file could not be read: boxes nobody can vouch for are not drawn.
        assetLayout = null
        layoutError = translate('item.layoutVersionUnknown')
        showLayout = false
        return
      }

      assetLayout = layout
      if (!layout || layout.blocks.length === 0) {
        showLayout = false
      }
    } catch (e) {
      if (!layoutLoadGuard.isCurrent(requestToken) || selectedAsset?.id !== asset.id) {
        return
      }

      assetLayout = null
      staleLayout = null
      layoutError = e instanceof Error ? e.message : 'Failed to load layout'
      showLayout = false
    } finally {
      if (layoutLoadGuard.isCurrent(requestToken) && selectedAsset?.id === asset.id) {
        layoutLoading = false
      }
    }
  }

  /**
   * Whether the stored text of this asset was read from the file it shows now.
   * Only images are checked; a text with no stamp, or a file that cannot be
   * read, says nothing.
   */
  async function reloadTextVersionForAsset(asset: Asset | null) {
    const requestToken = textVersionLoadGuard.next()
    if (!asset || asset.type !== 'image') {
      staleText = null
      return
    }
    try {
      const extraction = await getStore().extractions.findByAsset(asset.id)
      if (!textVersionLoadGuard.isCurrent(requestToken)) return
      // Never throws, and reads the file only for a stamped text.
      const check = extraction ? await checkExtractionVersion(asset, extraction) : 'matches'
      if (!textVersionLoadGuard.isCurrent(requestToken)) return
      staleText =
        extraction && check === 'other_version'
          ? { assetId: asset.id, method: extraction.method }
          : null
    } catch {
      if (textVersionLoadGuard.isCurrent(requestToken)) staleText = null
    }
  }

  $effect(() => {
    // Another pane's edit replaced what this page shows: read it again.
    void externalEditEpoch
    const currentAssetId = selectedAssetId
    const asset = untrack(() => selectedAsset)
    const switchedAsset = currentAssetId !== lastSelectedAssetId
    const switchedPage = !switchedAsset && viewerPage !== lastViewerHistoryPage

    lastSelectedAssetId = currentAssetId
    const page = switchedAsset ? 1 : viewerPage
    lastViewerHistoryPage = page

    if (switchedAsset || switchedPage) {
      annotations = []
      selectedAnnotationId = null
      annotationTool = 'select'
      editTool = 'none'
      if (switchedAsset) {
        viewerPage = 1
        viewerTotalPages = 1
      }
      showLayout = false
      layoutTypeFilter = 'all'
      layoutHoveredBlockId = null
      layoutSelectedBlockId = null
      layoutHoveredRegionId = null
      layoutSelectedRegionId = null
      layoutBoxDraft = null
      layoutBoxMessage = null
    }

    const pendingAnnotationAssetId = annotationPersistor.getPendingAssetId()

    if (pendingAnnotationAssetId !== null && pendingAnnotationAssetId !== currentAssetId) {
      void flushPendingAnnotationSave()
    }

    if (!asset || asset.type === 'audio') {
      annotationsLoading = false
      annotations = []
      annotationSaveError = null
      return
    }

    const cached = viewerPageStates.get(viewerPageKey(asset.id, page))
    if (cached) {
      annotations = createImageEditUndoEntry(cached).annotations
      annotationsLoading = false
      return
    }
    annotationsLoading = true

    let cancelled = false

    void (async () => {
      try {
        annotationSaveError = null
        const loadedAnnotations = await loadViewerAnnotationsForAsset(
          asset.id,
          page,
          getStore().annotations.findByAsset.bind(getStore().annotations)
        )
        if (!cancelled && selectedAsset?.id === asset.id) {
          // A local edit/restoration owns this page once it has published a snapshot.
          if (!viewerPageStates.has(viewerPageKey(asset.id, page))) {
            annotations = loadedAnnotations
            rememberViewerPage(asset.id, {
              path: asset.path,
              page,
              width: 0,
              height: 0,
              annotations: loadedAnnotations,
            })
          }
        }
      } catch {
        if (!cancelled) {
          annotations = []
          annotationSaveError = 'Failed to load annotations for this asset.'
        }
      } finally {
        if (!cancelled) annotationsLoading = false
      }
    })()

    return () => {
      cancelled = true
    }
  })

  $effect(() => {
    const current = $navigation.current
    assets

    if (current.name !== 'item' || current.itemId !== itemId) return
    const navigationAssetId = current.assetId ?? null
    if (!navigationAssetId || navigationAssetId === lastHandledNavigationAssetId) return
    if (selectAssetById(navigationAssetId)) {
      lastHandledNavigationAssetId = navigationAssetId
    }
  })

  $effect(() => {
    if (loading) return

    const asset = selectedAsset
    const nextAssetId = asset?.id ?? null
    const assetLabel = asset ? getSelectedAssetBreadcrumbLabel(asset) : null

    // Keep an unavailable occurrence address intact: otherwise a stale/deleted
    // page would silently turn into the first sibling and lose its notice.
    if (
      occurrenceSession &&
      navigation.current.name === 'item' &&
      navigation.current.assetId &&
      navigation.current.assetId !== nextAssetId
    ) {
      return
    }

    if (
      navigation.current.name === 'item' &&
      navigation.current.itemId === itemId &&
      (navigation.current.assetId !== nextAssetId || navigation.current.assetLabel !== assetLabel)
    ) {
      const nextNavigation = { ...navigation.current }
      if (navigation.current.assetId && navigation.current.assetId !== nextAssetId) {
        delete nextNavigation.citationRange
        delete nextNavigation.citationSeconds
        delete nextNavigation.panel
      }
      // Same document, only the selected page (asset) changes: replace so
      // paging through pages doesn't add a Back stop per page.
      const pageNumber = asset?.pageNumber ?? (asset ? selectedAssetIndex + 1 : null)
      navigation.replace({
        ...nextNavigation,
        assetId: nextAssetId,
        assetLabel,
        pageNumber,
      })
    }

    window.dispatchEvent(
      new CustomEvent<DocumentExplorerAssetDetail>(DOCUMENT_EXPLORER_ASSET_SELECTED_EVENT, {
        detail: {
          itemId,
          assetId: asset?.id ?? null,
          assetLabel,
        },
      })
    )
  })

  $effect(() => {
    void reloadLayoutForAsset(selectedAsset)
  })

  // Keyed on the asset object: an edit swaps it for one with the new path, and
  // the text then belongs, or stops belonging, to the file on screen.
  $effect(() => {
    void reloadTextVersionForAsset(selectedAsset)
  })

  $effect(() => {
    const nextState = pruneLayoutInteractionSelectionState(visibleLayoutBlocks, {
      selectedBlockId: layoutSelectedBlockId,
      selectedRegionId: layoutSelectedRegionId,
      hoveredBlockId: layoutHoveredBlockId,
      hoveredRegionId: layoutHoveredRegionId,
    })

    if (layoutSelectedBlockId !== nextState.selectedBlockId) {
      layoutSelectedBlockId = nextState.selectedBlockId
    }
    if (layoutSelectedRegionId !== nextState.selectedRegionId) {
      layoutSelectedRegionId = nextState.selectedRegionId
    }
    if (layoutHoveredBlockId !== nextState.hoveredBlockId) {
      layoutHoveredBlockId = nextState.hoveredBlockId
    }
    if (layoutHoveredRegionId !== nextState.hoveredRegionId) {
      layoutHoveredRegionId = nextState.hoveredRegionId
    }
  })

  // Reload asset-scoped data when the selected asset changes.
  // Keyed on the asset ID (not the object): editing the same asset swaps the
  // object for one with a new versioned path, which must NOT reset the right
  // panel tab nor reload asset-scoped state. Switching to a DIFFERENT asset
  // (new ID) refreshes everything below; the tab survives only a move to
  // another page of the same document, so reading Texto page after page does
  // not fall back to Notas each time.
  let panelItemId: string | null = null
  $effect(() => {
    if (!selectedAssetId) return
    const asset = untrack(() => selectedAsset)
    if (!asset) return
    const requestToken = selectedAssetStateLoadGuard.next()
    sourceRead = null
    const publishRead = (text: string | null) => {
      if (selectedAssetStateLoadGuard.isCurrent(requestToken) && isCurrentSelectedAsset(asset)) {
        sourceRead = { assetId: asset.id, text }
      }
    }
    untrack(() => restoreInflightJobs(asset.id))

    const samePanelItem = panelItemId === asset.itemId
    panelItemId = asset.itemId
    rightPanelTab = untrack(() =>
      rightPanelOnArrival(navigation.current, asset.id, samePanelItem ? rightPanelTab : null)
    )

    // Reload notes for this asset (plus item-level notes)
    void refreshNotesForAsset(asset)

    if (asset.type !== 'audio') loadOcrTextEditedByHand(asset.id)
    // The restore button belongs to the previous page until the probe answers.
    nativeRestoreAvailable = false

    // Load existing extraction text for this asset, and any OCR the queue is
    // still running for it: the OCR state lives in memory, so after leaving
    // and coming back a running OCRH would otherwise show the old text as
    // DONE (R16). The previous text stays visible while the new one runs.
    const store = getStore()
    const readAtEvent = lastOcrEvent.get(asset.id)
    const extractionRead = store.extractions.findByAsset(asset.id)
    if (asset.type !== 'audio') {
      void extractionRead.then(
        (row) => publishRead(row?.textContent ?? ''),
        () => publishRead(null)
      )
    }
    selectedOcrProbe =
      asset.type === 'audio'
        ? null
        : {
            id: asset.id,
            result: processingAssetActiveTask(asset.id, 'ocr').catch(() => null),
          }
    void Promise.all([extractionRead, selectedOcrProbe?.result ?? null]).then(
      ([extraction, activeOcr]) => {
        if (
          !selectedAssetStateLoadGuard.isCurrent(requestToken) ||
          !isCurrentSelectedAsset(asset)
        ) {
          return
        }
        if (!extraction && !activeOcr) return
        if (lastOcrEvent.get(asset.id) !== readAtEvent) {
          // Progress/error events carry no text. Keep the stored text without
          // replacing a newer completion or rolling back the live queue state.
          if (extraction && ocrStore.getTextContent(asset.id) === undefined) {
            ocrStore.setTextContent(asset.id, extraction.textContent)
            ocrTick++
          }
          publishRead('')
          return
        }
        const previous = extraction
          ? {
              textLength: extraction.textContent.length,
              method: extraction.method,
              textContent: extraction.textContent,
            }
          : {}
        if (activeOcr) {
          const running = activeOcr.state === 'running'
          ocrStore._updateState(asset.id, {
            ...previous,
            status: running ? 'running' : 'pending',
            progress:
              running && activeOcr.progressTotal
                ? Math.round((activeOcr.progressDone / activeOcr.progressTotal) * 100)
                : 0,
            stage: running ? 'running' : 'queued',
            startedAt: running ? (activeOcr.startedAt ?? undefined) : undefined,
          })
        } else {
          ocrStore._updateState(asset.id, { ...previous, status: 'done', progress: 100 })
        }
        ocrTick++
        // The store now owns the text. A later deletion must not revive the preview.
        if (asset.type !== 'audio') publishRead('')
        // The native-text restore is offered only while the file keeps a
        // quality layer behind OCR text nobody corrected by hand.
        void loadNativeRestoreAvailability(asset)
      },
      () => {
        // The read failure is reported by the source panel, not as empty text.
      }
    )

    // Load existing transcription for audio assets
    if (asset.type === 'audio') {
      void store.transcriptions.findByAsset(asset.id).then(
        (transcription) => {
          publishRead(transcription?.textContent ?? '')
          if (
            selectedAssetStateLoadGuard.isCurrent(requestToken) &&
            isCurrentSelectedAsset(asset) &&
            transcription
          ) {
            transcriptionStore._updateState(asset.id, {
              status: 'done',
              progress: 100,
              text: transcription.textContent,
              language: transcription.language ?? undefined,
              durationMs: transcription.durationMs ?? undefined,
              segmentsCount: transcription.segments
                ? TranscriptionRepo.parseSegments(transcription.segments).length
                : 0,
            })
            transcriptionTick++
          }
        },
        () => publishRead(null)
      )
    }
  })

  // Keep the vector scan off the occurrence reader's connection until Search
  // is visible. A retained Search tab also needs fresh results on page changes.
  $effect(() => {
    similarAssets = []
    if (!selectedAssetId || deferSimilarAssets) {
      similarAssetsLoadGuard.invalidate()
      return
    }
    void loadSimilarAssets(untrack(() => selectedAsset))
  })

  // Reload analysis data when the selected asset changes (keyed on the asset
  // ID for the same reason as the asset-scoped effect above).
  $effect(() => {
    if (!selectedAssetId) return
    const asset = untrack(() => selectedAsset)
    if (!asset) return
    void reloadEntitiesAndGeoMarkers(asset)
    void loadTriples(asset)
    void loadAssetEmbedded(asset)
    // Load persisted LLM results for this asset so previous
    // asset-level results (summarize, correct_ocr, etc.) are visible.
    // A persisted result marks its job done; one still running wins.
    void llmStore.loadPersistedResults(asset.id, 'asset').then(() => {
      if (isCurrentSelectedAsset(asset)) restoreInflightJobs(asset.id)
    })
    const restoreStateGuard = ocrRestoreStateLoadGuardFor(asset.id)
    const restoreRequestToken = restoreStateGuard.next()
    void llmCanRestoreOriginalOcrAsset(asset.id)
      .then((canRestore) => {
        if (!restoreStateGuard.isCurrent(restoreRequestToken) || !isCurrentSelectedAsset(asset)) {
          return
        }
        const nextRestorableAssets = new Set(ocrRestorableAssets)
        if (canRestore) nextRestorableAssets.add(asset.id)
        else nextRestorableAssets.delete(asset.id)
        ocrRestorableAssets = nextRestorableAssets
      })
      .catch(() => {
        // Legacy corrections without a durable backup are intentionally not restorable.
      })
    const requestToken = llmSummaryLoadGuard.next()
    llmGetResult(asset.id, 'summarize', 'asset')
      .then((result) => {
        if (
          llmSummaryLoadGuard.isCurrent(requestToken) &&
          isCurrentSelectedAsset(asset) &&
          result
        ) {
          summaryTexts.set(asset.id, result.result)
          summaryTick++
        }
      })
      .catch(() => {
        // Silently degrade — persisted summaries are optional
      })
  })

  $effect(() => {
    // Reload all data when navigating to a different item.
    // Reading itemId here ensures the effect re-runs when the prop changes.
    const _id = itemId
    // A run belongs to its document: a new document starts clean, then
    // rebuilds its own notice from its queue. Without this the previous
    // document's run would linger under the new one and block its rebuild.
    ocrAllPagesRun = null
    ocrAllPagesStarting = null
    void loadData()
  })

  onMount(() => {
    // Escape first cancels an active editing mode (crop/erase region
    // selection or annotation drawing) instead of navigating back; with no
    // active mode it falls through to the global back-navigation.
    return registerEscapeInterceptor(() => {
      if (editTool !== 'none') {
        editTool = 'none'
        return true
      }
      if (annotationTool !== 'select') {
        annotationTool = 'select'
        return true
      }
      return false
    })
  })

  onMount(() => {
    ocrStore
      .startListening((eventName, callback) =>
        listen<{ asset_id: string }>(eventName, (event) => {
          lastOcrEvent.set(event.payload.asset_id, ++ocrEventSequence)
          callback(event)
        })
      )
      .then(() => {
        // Patch each event to also bump ocrTick for Svelte reactivity
        const origUpdate = ocrStore._updateState.bind(ocrStore)
        ocrStore._updateState = (assetId, partial) => {
          origUpdate(assetId, partial)
          ocrTick++
        }
      })
      .catch((e) => console.error('[ItemView] OCR listener setup failed:', e))

    nlpStore
      .startListening((eventName, callback) =>
        listen(eventName, callback).then((unlisten) => () => unlisten())
      )
      .then(() => {
        const origSet = nlpStore._setJobStatus.bind(nlpStore)
        nlpStore._setJobStatus = (id, job, status, err, assetId) => {
          origSet(id, job, status, err, assetId)
          nlpTick++
          // After NER completes, reload entities for the current context
          if (job === 'ner' && status === 'done' && id === itemId) {
            void reloadEntitiesAndGeoMarkers()
          }
          if (job === 'embed' && status === 'done' && id === itemId) {
            void reloadSelectedAssetPersistedState({ similarAssets: true, embedded: true })
          }
          if (job === 'fts' && status === 'done' && id === itemId) {
            void loadFtsIndexed()
          }
          if (job === 'triples' && status === 'done' && id === itemId) {
            void reloadSelectedAssetPersistedState({ triples: true })
          }
        }
      })
      .catch((e) => console.error('[ItemView] NLP listener setup failed:', e))

    transcriptionStore
      .startListening((eventName, callback) =>
        listen(eventName, callback).then((unlisten) => () => unlisten())
      )
      .then(() => {
        const origUpdate = transcriptionStore._updateState.bind(transcriptionStore)
        transcriptionStore._updateState = (assetId, partial) => {
          origUpdate(assetId, partial)
          transcriptionTick++
        }
      })
      .catch((e) => console.error('[ItemView] Transcription listener setup failed:', e))

    llmStore
      .startListening()
      .then(() => {
        llmStore.onChange(() => {
          llmTick++
          const target = getActiveLlmTarget({ itemId, selectedAssetId: selectedAsset?.id ?? null })
          const llmState = llmStore.getState(target.targetId)
          if (isLlmTriplesJob(llmState.activeJob ?? '') && llmState.status === 'running') {
            nlpStore._setJobStatus(itemId, 'triples', 'running')
            nlpTick++
          }
        })
        // Load persisted LLM results for the item (legacy item-level results).
        // Asset-level results are loaded in the selectedAsset effect below.
        void llmStore
          .loadPersistedResults(itemId, 'item')
          .then(() => restoreInflightJobs(selectedAsset?.id ?? null))
      })
      .catch((e) => console.error('[ItemView] LLM listener setup failed:', e))

    llmIsAvailable()
      .then((available) => {
        llmAvailable = available
      })
      .catch(() => {
        llmAvailable = false
      })

    llmOcrCorrectionEngine()
      .then((engine) => {
        ocrCorrectionEngine = engine
      })
      .catch(() => {
        ocrCorrectionEngine = null
      })

    geoStore
      .startListening()
      .catch((e) => console.error('[ItemView] Geo listener setup failed:', e))
    return () => metadataPersistor.cancel()
  })

  onMount(() => {
    const handleAssetDeleted = (event: Event) => {
      const detail = (event as CustomEvent<DocumentAssetDeletedDetail>).detail
      if (detail.itemId !== itemId) return

      const deletedIndex = assets.findIndex((asset) => asset.id === detail.assetId)
      if (deletedIndex < 0) return

      ocrTextPersistor.cancel(detail.assetId)
      transcriptionTextPersistor.cancel(detail.assetId)
      if (annotationPersistor.getPendingAssetId() === detail.assetId) {
        annotationPersistor.cancelAll()
      }

      assets = assets.filter((asset) => asset.id !== detail.assetId)
      if (correctingOcrAssetId === detail.assetId) {
        correctingOcrAssetId = null
      }
      selectedAssetIndex = Math.min(deletedIndex, Math.max(0, assets.length - 1))
      lastHandledNavigationAssetId = null
    }

    window.addEventListener(DOCUMENT_ASSET_DELETED_EVENT, handleAssetDeleted)
    return () => window.removeEventListener(DOCUMENT_ASSET_DELETED_EVENT, handleAssetDeleted)
  })

  onMount(() => {
    // The same document can be open in two panes of the split view. Only the
    // collection view used to hear about an edit; the other pane kept editing
    // from the path it had loaded.
    let disposed = false
    let unlisten: (() => void) | null = null
    listen<ImageUpdatedPayload>('asset:image-updated', (event) => {
      if (disposed) return
      void handleImageUpdatedElsewhere(event.payload)
    })
      .then((stop) => {
        if (disposed) stop()
        else unlisten = stop
      })
      .catch((e: unknown) => {
        console.warn('[ItemView] Failed to subscribe to asset:image-updated:', e)
      })
    return () => {
      disposed = true
      unlisten?.()
    }
  })

  onDestroy(() => {
    itemLoadGuard.invalidate()
    layoutLoadGuard.invalidate()
    textVersionLoadGuard.invalidate()
    externalEditLoadGuard.invalidate()
    notesLoadGuard.invalidate()
    selectedAssetStateLoadGuard.invalidate()
    entitiesLoadGuard.invalidate()
    geoMarkersLoadGuard.invalidate()
    triplesLoadGuard.invalidate()
    similarAssetsLoadGuard.invalidate()
    llmSummaryLoadGuard.invalidate()
    ftsSearchLoadGuard.invalidate()
    ocrStore.stopListening()
    nlpStore.stopListening()
    transcriptionStore.stopListening()
    llmStore.stopListening()
    geoStore.stopListening()
    // Clear any pending debounce timers to avoid stale persist after unmount
    ocrTextPersistor.cancelAll()
    transcriptionTextPersistor.cancelAll()
    annotationPersistor.cancelAll()
    cancelAllAssetReanalysis()
    ftsSearchController.cancel()
    metadataPersistor.cancel()
    if (dragCleanup) dragCleanup()
  })
</script>

{#if loading}
  <p class="status">{translate('item.loading')}</p>
{:else if error && !item}
  <p class="error">{error}</p>
{:else if item}
  <div
    class="item-view"
    bind:this={itemViewEl}
    style="grid-template-columns: 1fr auto {rightPanelOpen
      ? `var(--space-2) minmax(190px, ${sidebarWidth}%)`
      : ''}"
  >
    <Panel variant="glass" padding="none" class="left-panel">
      {#if occurrenceSession}
        <OccurrenceStepper
          index={occurrenceStepIndex}
          total={occurrenceSteps.length}
          kind={occurrenceSession.kind}
          status={occurrencesLoading || sourcePending
            ? 'loading'
            : !occurrencePassage
              ? 'none'
              : occurrencePassage.approximate
                ? 'approximate'
                : 'exact'}
          evidence={occurrencePassage?.evidence ?? null}
          {translate}
          onchange={navigateOccurrence}
        />
      {/if}
      {#if isTextItem}
        <SocialThreadView
          thread={socialThread}
          pageCount={assets.length}
          textOf={pageText}
          selectedIndex={selectedAssetIndex}
          onSelect={(index: number) => (selectedAssetIndex = index)}
          {translate}
        />
      {:else}
        <ItemAssetPanel
          {selectedAsset}
          {viewerSrc}
          {viewerType}
          {annotations}
          {layoutRegions}
          showLayoutOverlay={showLayout && layoutRegions.length > 0}
          hoveredLayoutRegionId={layoutHoveredRegionId}
          selectedLayoutRegionId={layoutSelectedRegionId}
          {editableLayoutRegionId}
          {layoutReferenceWidth}
          {layoutReferenceHeight}
          {selectedAnnotationId}
          {annotationTool}
          {annotationColor}
          {editTool}
          {canUndo}
          {canRedo}
          {viewerPage}
          {annotationSaveError}
          {editError}
          ocrState={textPanelOcrState}
          ocrEditedText={textPanelOcrEditedText}
          {citationRange}
          {citationSeconds}
          occurrenceActive={occurrenceSession !== null}
          {sourcePending}
          {sourceError}
          occurrenceRanges={occurrencePassage?.ranges ?? []}
          transcriptionState={textPanelTranscriptionState}
          transcriptionEditedText={textPanelTranscriptionEditedText}
          canRestoreOriginalOcr={selectedAsset ? ocrRestorableAssets.has(selectedAsset.id) : false}
          ocrProcessing={isOcrProcessing(selectedAsset?.id)}
          restoringOriginalOcr={restoringOriginalOcrAssetId === selectedAsset?.id}
          onRestoreOriginalOcr={handleRestoreOriginalOcr}
          {documentViewerLabels}
          {annotationToolbarLabels}
          {translate}
          onAnnotationsChange={handleAnnotationsChange}
          onSelectedAnnotationIdChange={handleSelectedAnnotationIdChange}
          onAnnotationToolChange={handleAnnotationToolChange}
          onAnnotationColorChange={handleAnnotationColorChange}
          onLayoutRegionHoverChange={syncLayoutHoverFromRegion}
          onLayoutRegionSelect={setSelectedLayoutRegion}
          onLayoutRegionGeometryChange={handleLayoutRegionGeometryChange}
          onEditSelect={handleEditSelect}
          onEditToolChange={(tool: EditTool) => {
            editTool = tool
            if (tool !== 'none') annotationTool = 'select'
          }}
          onRotateLeft={handleRotateLeft}
          onRotateRight={handleRotateRight}
          onFineRotateCommit={handleFineRotateCommit}
          onPreprocess={processingTarget ? () => requestProcessing('preprocess') : undefined}
          preprocessDisabled={annotationsLoading ||
            preprocessBusy ||
            unwarpBusy ||
            editInProgress ||
            undoInProgress ||
            duplicateAssetInProgress}
          onUnwarp={processingTarget ? () => requestProcessing('unwarp') : undefined}
          unwarping={annotationsLoading ||
            unwarpBusy ||
            preprocessBusy ||
            editInProgress ||
            undoInProgress ||
            duplicateAssetInProgress}
          {preprocessNotice}
          onDismissPreprocessNotice={(preprocessMessage || unwarpMessage) &&
          preprocessDownloadPct === null &&
          unwarpDownloadPct === null &&
          !preprocessBusy &&
          !unwarpBusy
            ? () => {
                preprocessMessage = null
                unwarpMessage = null
              }
            : undefined}
          onUndo={handleUndo}
          onRedo={handleRedo}
          onDuplicateAsset={handleDuplicateAsset}
          duplicateAssetDisabled={duplicateAssetInProgress || editInProgress || undoInProgress}
          onPageChange={(page: number, totalPages: number) => {
            viewerPage = page
            viewerTotalPages = totalPages
          }}
          onDimensionsChange={(dims: { width: number; height: number }) => {
            imageNaturalW = dims.width
            imageNaturalH = dims.height
          }}
        >
          <!-- The left pane is where the text is read full-size: the notice goes
               inside its text tab, above the text. -->
          {#snippet textNotice()}
            {#if textOtherVersion}
              <OtherVersionNotice
                testId="text-version-notice-reading"
                message={translate('item.textOtherVersion')}
                actionLabel={translate('item.textRerun')}
                busy={textPanelOcrState?.status === 'pending' ||
                  textPanelOcrState?.status === 'running'}
                busyTitle={translate('item.ocrHighBusyTitle')}
                onRerun={rerunStaleText}
              />
            {/if}
          {/snippet}
        </ItemAssetPanel>

        {#if assets.length > 1 && !occurrenceSession}
          <div
            class="asset-pagination"
            style:--help-clearance={`${HELP_BUBBLE_SIZE_PX + HELP_BUBBLE_ANCHOR_GAP_PX}px`}
          >
            <IconButton
              size="sm"
              variant="secondary"
              disabled={selectedAssetIndex <= 0}
              onclick={() => (selectedAssetIndex = Math.max(0, selectedAssetIndex - 1))}
              label={translate('item.previousPage')}
            >
              <ActionIcon name="chevron-left" size={14} />
            </IconButton>
            <PageJump
              page={selectedAssetIndex + 1}
              total={assets.length}
              label={translate('paginator.pageInput')}
              onNavigate={goToAssetPage}
            />
            <IconButton
              size="sm"
              variant="secondary"
              disabled={selectedAssetIndex >= assets.length - 1}
              onclick={() =>
                (selectedAssetIndex = Math.min(assets.length - 1, selectedAssetIndex + 1))}
              label={translate('item.nextPage')}
            >
              <ActionIcon name="chevron-right" size={14} />
            </IconButton>
          </div>
        {/if}
      {/if}
    </Panel>

    <!-- Right panel toggle -->
    <IconButton
      variant="edge"
      label={rightPanelOpen ? 'Ocultar panel derecho' : 'Mostrar panel derecho'}
      onclick={() => {
        rightPanelOpen = !rightPanelOpen
      }}
      title={rightPanelOpen ? 'Ocultar panel' : 'Mostrar panel'}
    >
      <ActionIcon name={rightPanelOpen ? 'chevron-right' : 'chevron-left'} size={14} />
    </IconButton>

    {#if rightPanelOpen}
      <div
        class="resize-handle"
        role="separator"
        aria-orientation="vertical"
        onpointerdown={onResizeHandlePointerDown}
      ></div>

      <Panel variant="default" padding="none" class="right-panel">
        <header class="item-header">
          <span class="item-header__eyebrow">{translate('item.activeDocument')}</span>
          <h2 class="item-title" {@attach fromAction(tooltip, () => item?.title)}>{item.title}</h2>
          <p class="item-header__meta" {@attach fromAction(tooltip, () => activeAssetSummary)}>
            {activeAssetSummary}
          </p>
        </header>

        {#if error}
          <p class="error">{error}</p>
        {/if}
        {#if correctionNotice && correctionNotice.assetId === selectedAsset?.id}
          <p class="correction-notice" role="status" data-testid="ocr-correction-notice">
            {correctionNotice.message}
          </p>
        {/if}

        <TabList class="right-panel-tabs" aria-label={translate('item.rightPanel')}>
          <TabButton
            active={rightPanelTab === 'notes'}
            class="right-panel-tab"
            onclick={() => {
              rightPanelTab = 'notes'
            }}
          >
            {translate('item.notesTab')}
          </TabButton>
          <TabButton
            active={rightPanelTab === 'text'}
            class="right-panel-tab"
            onclick={() => {
              rightPanelTab = 'text'
            }}
          >
            {translate('item.textTab')}
          </TabButton>
          <TabButton
            active={rightPanelTab === 'analysis'}
            class="right-panel-tab"
            onclick={() => {
              rightPanelTab = 'analysis'
              reloadEntitiesAndGeoMarkers()
              loadTriples()
            }}
          >
            {translate('item.analysisTab')}
          </TabButton>
          <TabButton
            active={rightPanelTab === 'map'}
            class="right-panel-tab"
            onclick={() => {
              rightPanelTab = 'map'
              reloadEntitiesAndGeoMarkers()
            }}
          >
            {translate('item.mapTab')}
          </TabButton>
          <TabButton
            active={rightPanelTab === 'search'}
            class="right-panel-tab"
            onclick={() => {
              // A deferred search starts in the visibility effect above.
              if (!deferSimilarAssets) void loadSimilarAssets()
              rightPanelTab = 'search'
              loadFtsStats()
            }}
          >
            {translate('item.searchTab')}
          </TabButton>
          <TabButton
            active={rightPanelTab === 'layout'}
            class="right-panel-tab"
            onclick={() => {
              rightPanelTab = 'layout'
            }}
          >
            {translate('item.layoutTab')}
          </TabButton>
          <TabButton
            active={rightPanelTab === 'metadata'}
            class="right-panel-tab"
            onclick={() => {
              rightPanelTab = 'metadata'
            }}
          >
            {translate('item.metadataTab')}
          </TabButton>
        </TabList>

        <div class="right-panel-content">
          <div class={['right-panel-pane', { 'is-hidden': rightPanelTab !== 'notes' }]}>
            <ItemNotesPanel
              {itemTopics}
              {topicSuggestions}
              assetsCount={assets.length}
              {selectedAssetIndex}
              {notes}
              {editingNoteId}
              {expandedNoteId}
              {pendingDeleteNoteId}
              {deletingNote}
              {noteEditorLabels}
              {translate}
              onTopicsChange={handleTopicsChange}
              onSaveNote={handleSaveNote}
              onTranscribeDictation={transcribeDictation}
              onDictationHelp={dictationHelp}
              onSaveEdit={handleSaveEdit}
              onCancelEdit={handleCancelEdit}
              onEditNote={handleEditNote}
              onOpenDeleteNoteConfirm={openDeleteNoteConfirm}
              onDeleteNoteCancel={handleDeleteNoteCancel}
              onDeleteNoteConfirm={handleDeleteNoteConfirm}
              onToggleNoteExpanded={toggleNoteExpanded}
            />
          </div>

          <div class={['right-panel-pane', { 'is-hidden': rightPanelTab !== 'metadata' }]}>
            <ItemMetadataPanel
              {savingMetadata}
              {fileMetadataEntries}
              {metadataValue}
              {metadataEditorLabels}
              {translate}
              onMetadataChange={handleMetadataChange}
            />
            {#if selectedAsset && assetHasImageVersions(selectedAsset)}
              <ImageVersionsPanel
                asset={selectedAsset}
                visible={rightPanelTab === 'metadata'}
                refreshKey={`${ocrTick}:${imageVersion}:${assetLayout?.createdAt ?? 0}:${staleLayout !== null}:${staleText !== null}:${layoutBoxBusy}`}
                busy={annotationsLoading ||
                  editInProgress ||
                  undoInProgress ||
                  duplicateAssetInProgress}
                {translate}
                onUseVersion={requestUseImageVersion}
              />
            {/if}
            <AssetProcessHistory
              asset={selectedAsset}
              refreshKey={`${rightPanelTab === 'metadata'}:${ocrTick}:${imageVersion}:${transcriptionTick}:${nlpTick}:${llmTick}:${summaryTick}:${assetLayout?.createdAt ?? 0}:${layoutBoxBusy}`}
              {translate}
            />
          </div>

          <div class={['right-panel-pane', { 'is-hidden': rightPanelTab !== 'layout' }]}>
            {#if layoutOtherVersion}
              <LayoutVersionNotice
                verdict={layoutOtherVersion.verdict}
                busy={textPanelOcrState?.status === 'pending' ||
                  textPanelOcrState?.status === 'running'}
                {translate}
                onRerun={rerunStaleLayout}
              />
            {:else}
              <ItemLayoutPanel
                selectedAssetType={selectedAsset?.type ?? null}
                {viewerType}
                {assetLayout}
                {layoutLoading}
                {layoutError}
                {showLayout}
                {layoutActivePage}
                {layoutBlockCountsByPage}
                {layoutBlocks}
                layoutPageRegionCount={layoutPageRegions.length}
                layoutRegionCount={assetLayout?.regions.length ?? 0}
                {layoutPageOptions}
                {layoutTypeFilter}
                {layoutFilterLabels}
                {layoutFilterCounts}
                {layoutPageBlocks}
                {visibleLayoutBlocks}
                {layoutHoveredBlockId}
                {layoutSelectedBlockId}
                {selectedLayoutBlock}
                {hasLayoutData}
                {translate}
                onToggleLayout={(nextShowLayout) => {
                  showLayout = nextShowLayout
                }}
                onPageChange={(page) => {
                  viewerPage = page
                }}
                onFilterChange={(filter) => {
                  layoutTypeFilter = filter
                }}
                onHoverBlock={syncLayoutHoverFromBlock}
                onSelectBlock={setSelectedLayoutBlock}
                {layoutBoxDraft}
                layoutBoxBusy={layoutBoxBusy || layoutLabelBusy}
                onChangeLabel={changeLayoutLabel}
                labelSaveFailed={failedLabelBlock !== null &&
                  failedLabelBlock === selectedLayoutBlock}
                {layoutBoxMessage}
                onStartBoxEdit={startLayoutBoxEdit}
                onCancelBoxEdit={cancelLayoutBoxEdit}
                onApplyBoxEdit={applyLayoutBoxEdit}
              />
            {/if}
          </div>

          <div class={['right-panel-pane', { 'is-hidden': rightPanelTab !== 'text' }]}>
            {#if textOtherVersion}
              <OtherVersionNotice
                testId="text-version-notice"
                message={translate('item.textOtherVersion')}
                actionLabel={translate('item.textRerun')}
                busy={textPanelOcrState?.status === 'pending' ||
                  textPanelOcrState?.status === 'running'}
                busyTitle={translate('item.ocrHighBusyTitle')}
                onRerun={rerunStaleText}
              />
            {/if}
            <ItemTextPanel
              bind:this={itemTextPanel}
              {selectedAsset}
              assetsCount={assets.length}
              {allAssetsAreImages}
              {selectedAssetIndex}
              ocrState={textPanelOcrState}
              ocrEditedText={textPanelOcrEditedText}
              transcriptionState={textPanelTranscriptionState}
              transcriptionEditedText={textPanelTranscriptionEditedText}
              llmState={textPanelLlmState}
              {llmAvailable}
              {ocrCorrectionEngine}
              isOcrCorrected={selectedAsset ? ocrCorrectedAssets.has(selectedAsset.id) : false}
              ocrEditingDisabled={correctingOcrAssetId === selectedAsset?.id ||
                ((textPanelLlmState.status === 'pending' ||
                  textPanelLlmState.status === 'running') &&
                  textPanelLlmState.activeJob === 'correct_ocr')}
              currentSummary={textPanelCurrentSummary}
              isSummarizing={textPanelIsSummarizing}
              {translate}
              onExtractText={requestExtractText}
              onExtractAllPages={requestExtractAllPages}
              ocrAllPages={ocrAllPagesRun && ocrAllPagesProgress
                ? {
                    mode: ocrAllPagesRun.mode,
                    skipped: ocrAllPagesRun.skipped,
                    skippedByReason: ocrAllPagesRun.skippedByReason,
                    progress: ocrAllPagesProgress,
                  }
                : null}
              {ocrAllPagesStarting}
              onDismissOcrAllPagesNotice={dismissOcrAllPagesNotice}
              onShowOcrPage={(assetId) => selectAssetById(assetId)}
              ocrRequestedMode={selectedAsset
                ? (ocrRequestedModes[selectedAsset.id] ?? null)
                : null}
              ocrFromAllPages={selectedAsset
                ? (ocrSentByAllPages[selectedAsset.id] ?? false)
                : false}
              onCorrectOcr={handleLlmCorrectOcr}
              onRestoreNativeText={handleRestoreNativeText}
              canRestoreNativeText={nativeRestoreAvailable &&
                selectedAsset?.type === 'pdf' &&
                !isOcrProcessing(selectedAsset?.id)}
              restoringNativeText={restoringNativeTextAssetId !== null &&
                restoringNativeTextAssetId === selectedAsset?.id}
              onSummarize={handleLlmSummarize}
              onTranscribeAudio={handleTranscribeAudio}
              onOcrTextInput={(assetId, value) => {
                if (
                  restoringOriginalOcrAssetId === assetId ||
                  restoringNativeTextAssetId === assetId ||
                  correctingOcrAssetId === assetId
                )
                  return
                ocrEditedText.set(assetId, value)
                ocrStore.setTextContent(assetId, value)
                ocrTextEditedByHand.set(assetId, true)
                // A hand edit releases the native-text restore for this page.
                if (assetId === selectedAsset?.id) nativeRestoreAvailable = false
                schedulePersist(assetId, value)
                ocrTick++
              }}
              onRestoreTranscriptVersion={handleRestoreTranscriptVersion}
              onTranscriptionTextInput={(assetId, value) => {
                transEditedText.set(assetId, value)
                transcriptionStore.setTextContent(assetId, value)
                scheduleTranscriptionPersist(assetId, value)
                transcriptionTick++
              }}
            />
          </div>

          <div class={['right-panel-pane', { 'is-hidden': rightPanelTab !== 'analysis' }]}>
            <ItemAnalysisPanel
              assetsCount={assets.length}
              selectedAsset={Boolean(selectedAsset)}
              nlpState={getNlpState()}
              {llmAvailable}
              {geoMarkers}
              visible={rightPanelTab === 'analysis'}
              {entities}
              {ftsIndexed}
              {assetEmbedded}
              {editingEntityId}
              {editingEntityValue}
              {newEntityType}
              {newEntityValue}
              {entityActionError}
              {triples}
              {tripleActionError}
              {translate}
              onIndexFts={handleIndexFts}
              onEmbedAsset={handleEmbedAsset}
              onExtractEntities={handleExtractEntities}
              onExtractTriples={handleLlmExtractTriples}
              onEntityClick={startEditingEntity}
              onEditValueChange={handleEditingEntityValueChange}
              onSaveEntity={handleSaveEntity}
              onCancelEntityEdit={cancelEditingEntity}
              onDeleteEntity={handleDeleteEntity}
              onNewEntityTypeChange={(type) => {
                newEntityType = type
              }}
              onNewEntityValueChange={(value) => {
                newEntityValue = value
              }}
              onCreateEntity={handleCreateEntity}
              onCreateTriple={handleCreateTriple}
              onSaveTriple={handleSaveTriple}
              onDeleteTriple={handleDeleteTriple}
              onSaveMapLocation={handleSaveMapLocation}
              onResetMapLocation={handleResetMapLocation}
            />
          </div>

          <div
            class={[
              'right-panel-pane right-panel-pane--map',
              { 'is-hidden': rightPanelTab !== 'map' },
            ]}
          >
            {#if rightPanelTab === 'map'}
              <ItemMapViewer
                {entities}
                {geoMarkers}
                height="100%"
                visible={true}
                {translate}
                onSaveMapLocation={handleSaveMapLocation}
                onResetMapLocation={handleResetMapLocation}
              />
            {/if}
          </div>

          <div class={['right-panel-pane', { 'is-hidden': rightPanelTab !== 'search' }]}>
            <ItemSearchPanel
              assetsCount={assets.length}
              selectedAsset={Boolean(selectedAsset)}
              {selectedAssetIndex}
              {ftsQuery}
              {ftsResults}
              {ftsSearching}
              {ftsSearchError}
              {ftsIndexedRows}
              {ftsDebug}
              {ftsReadinessKey}
              {similarAssets}
              {similarAssetsReadinessKey}
              {isDev}
              {translate}
              onFtsInput={handleFtsInput}
              onFtsKeydown={handleFtsKeydown}
              onFtsClear={handleFtsClear}
              onNavigateToFtsItem={navigateToFtsItem}
              onPreviewSimilarAsset={openSimilarAssetPreview}
            />
          </div>
        </div>
      </Panel>
    {/if}
  </div>

  {#if previewedSimilarAsset}
    <SimilarAssetPreviewDialog
      asset={previewedSimilarAsset}
      {translate}
      {documentViewerLabels}
      loadFullText={loadSimilarAssetFullText}
      onclose={closeSimilarAssetPreview}
    />
  {/if}

  {#if pendingPdfProcessing}
    <ConfirmDialog
      title={translate(
        pendingPdfProcessing === 'preprocess' ? 'item.toolbar.preprocess' : 'item.toolbar.unwarp'
      )}
      message={translate('item.pdfProcessing.warning')}
      cancelLabel={translate('collections.cancel')}
      confirmLabel={translate('item.pdfProcessing.confirm')}
      oncancel={() => (pendingPdfProcessing = null)}
      onconfirm={() => startProcessing(pendingPdfProcessing)}
    />
  {/if}

  {#if preprocessConsent && preprocessConsent.assetId === selectedAssetId}
    {const size = $derived(
      `${formatNumber(preprocessConsent.bytes / 1_048_576, {
        maximumFractionDigits: 1,
      })} MiB`
    )}
    <ConfirmDialog
      title={translate('item.preprocess.consentTitle')}
      message={translate('item.preprocess.consentMessage', { size })}
      cancelLabel={translate('item.preprocess.consentSkip')}
      confirmLabel={`${translate('deps.models.install')} (${size})`}
      oncancel={declinePreprocessModel}
      onconfirm={acceptPreprocessModel}
    />
  {/if}

  {#if unwarpConsent && unwarpConsent.assetId === selectedAssetId}
    {const size = $derived(
      `${formatNumber(unwarpConsent.bytes / 1_048_576, {
        maximumFractionDigits: 1,
      })} MiB`
    )}
    <ConfirmDialog
      title={translate('item.unwarp.consentTitle')}
      message={translate('item.unwarp.consentMessage', { size })}
      cancelLabel={translate('item.unwarp.consentSkip')}
      confirmLabel={`${translate('deps.models.install')} (${size})`}
      oncancel={declineUnwarpModel}
      onconfirm={acceptUnwarpModel}
    />
  {/if}

  {#if pendingOcrRerun && pendingOcrRerun.assetId === selectedAssetId}
    <ConfirmDialog
      title={translate('item.textRerun')}
      message={translate('item.reocrWarning')}
      cancelLabel={translate('collections.cancel')}
      confirmLabel={translate('item.textRerun')}
      oncancel={() => (pendingOcrRerun = null)}
      onconfirm={confirmOcrRerun}
    />
  {/if}

  {#if pendingCpuOcrh && pendingCpuOcrh.assetId === selectedAssetId}
    <ConfirmDialog
      title={translate('item.ocrhCpuTitle')}
      message={translate('item.ocrhCpuWarning')}
      cancelLabel={translate('collections.cancel')}
      confirmLabel={translate('item.ocrhCpuContinue')}
      oncancel={() => (pendingCpuOcrh = null)}
      onconfirm={confirmCpuOcrh}
    >
      <Button variant="secondary" size="sm" onclick={useOcrlInstead}>
        {translate('item.ocrhCpuUseOcrl')}
      </Button>
    </ConfirmDialog>
  {/if}

  {#if pendingCpuOcrhAllPages}
    <ConfirmDialog
      title={translate('item.ocrhCpuTitle')}
      message={translate('item.ocrhCpuWarning')}
      cancelLabel={translate('collections.cancel')}
      confirmLabel={translate('item.ocrhCpuContinue')}
      oncancel={() => (pendingCpuOcrhAllPages = null)}
      onconfirm={confirmCpuOcrhAllPages}
    >
      <Button variant="secondary" size="sm" onclick={useOcrlInsteadAllPages}>
        {translate('item.ocrhCpuUseOcrl')}
      </Button>
    </ConfirmDialog>
  {/if}

  {#if pendingVersionSwitch && pendingVersionSwitch.assetId === selectedAssetId}
    <ConfirmDialog
      title={translate('item.imageVersions')}
      message={translate('item.imageVersionAnnotationsWarning')}
      cancelLabel={translate('collections.cancel')}
      confirmLabel={translate('item.imageVersionUse')}
      oncancel={() => (pendingVersionSwitch = null)}
      onconfirm={confirmUseImageVersion}
    />
  {/if}
{/if}

<style>
  .item-view {
    display: grid;
    /* grid-template-columns set via inline style */
    gap: var(--space-3);
    height: 100%;
    min-height: 0;
    padding: var(--space-2);
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-dialog);
    background: var(--surface-app);
  }
  :global(.left-panel) {
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
    overflow-y: auto;
    padding: var(--space-2);
    min-height: 0;
  }
  :global(.right-panel) {
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
    overflow: hidden;
    padding: 0;
    min-height: 0;
  }
  :global(.right-panel-tabs) {
    display: flex;
    flex-wrap: wrap;
    align-self: stretch;
    margin: 0 var(--space-3);
  }
  :global(.right-panel-tab) {
    flex: 1 1 auto;
    min-width: fit-content;
  }
  .right-panel-content {
    flex: 1;
    min-height: 0;
    overflow: hidden;
    margin: 0 var(--space-3) var(--space-3);
  }
  .right-panel-pane {
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
    height: 100%;
    min-height: 0;
    overflow-y: auto;
    padding: var(--space-2);
  }
  .right-panel-pane.is-hidden {
    display: none;
  }
  .right-panel-pane--map {
    box-sizing: border-box;
    overflow: hidden;
  }
  .item-header {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
    padding: var(--space-3) var(--space-4);
    border-bottom: 1px solid var(--color-border-subtle);
    min-width: 0;
  }
  .item-header__eyebrow {
    font-family: var(--font-mono);
    font-size: var(--font-size-2xs);
    font-weight: var(--font-weight-normal);
    letter-spacing: var(--letter-spacing-caps);
    text-transform: uppercase;
    color: var(--color-text-muted);
  }
  .resize-handle {
    width: var(--space-2);
    position: relative;
    cursor: col-resize;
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
  .item-title {
    font-family: var(--font-ui);
    font-size: var(--font-size-md);
    font-weight: var(--font-weight-semibold);
    color: var(--color-text-primary);
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .item-header__meta {
    font-size: var(--font-size-xs);
    color: var(--color-text-muted);
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .asset-pagination {
    display: flex;
    align-items: center;
    justify-content: center;
    gap: var(--space-2);
    padding: var(--space-2) 0;
  }
  /* Keep the controls above Help's default position, not off to one side. */
  :global(body:has(.help-bubble:not(.help-bubble--docked))) .asset-pagination {
    padding-bottom: var(--help-clearance, var(--space-2));
  }
  .status {
    color: var(--color-text-secondary);
    text-align: center;
  }
  /* Notices under the header share the tabs' inset instead of touching the
     panel edge. */
  .error,
  .correction-notice {
    margin: var(--space-3) var(--space-3) 0;
    padding: var(--space-2) var(--space-3);
    border-radius: var(--radius-input);
    font-size: var(--font-size-sm);
    line-height: var(--line-height-base);
  }

  .error {
    color: var(--color-danger);
    background: var(--color-danger-soft);
  }

  .correction-notice {
    color: var(--color-warning);
    background: var(--color-warning-soft);
  }
</style>
