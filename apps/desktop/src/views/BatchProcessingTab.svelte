<script lang="ts">
  import { fromAction } from 'svelte/attachments'
  import BatchSchemaPanel from './BatchSchemaPanel.svelte'
  import BatchFlowPicker from './BatchFlowPicker.svelte'
  import BatchUsage from './BatchUsage.svelte'
  import type { BatchFlowSteps, BatchOcrChoice } from '$lib/batch-flows'
  import { schemaOperation } from '$lib/extraction-schemas'
  import { onDestroy, onMount } from 'svelte'
  import { formatDate, formatDateTime, formatNumber, locale, t } from '$lib/i18n'
  import { getStore } from '$lib/db'
  import { getNavigation } from '$lib/pane-context'
  import { getAssetPathLabel } from '$lib/item-metadata'
  import { LOCAL_ML } from '$lib/capabilities'
  import { correctionErrorMessage } from '$lib/ocr-correction-messages'
  import {
    apiKeyState,
    chosenOcrlEngine,
    DEFAULT_LLM_MODE,
    settingsGet,
    SETTINGS_KEYS,
    type ApiKeyState,
  } from '$lib/settings'
  import { localOcrhInfo, type LocalOcrhInfo } from '$lib/ocr'
  import { whenInflightSettles } from '$lib/inflight.svelte'
  import {
    OCRL_PACKAGE_DOWNLOAD,
    ocrlPackageSize,
    ppocrV6DownloadModels,
    ppocrV6LocalInfo,
  } from '$lib/ppocr-v6-local'
  import {
    docOrientationModelStatus,
    downloadDocOrientationModel,
    listenDocOrientationDownloadProgress,
    needsOrientationDownload,
  } from '$lib/image-preprocess'
  import { describeLlmError, llmErrorCode } from '$lib/llm-errors'
  import { providerKeyFor, type FlowProvider, type ModelFieldId } from '$lib/model-fields'
  import {
    batchProgress,
    batchStore,
    draftIsEmpty,
    draftPlanSummary,
    isTerminalBatchState,
    newBatchRequestId,
    processingControl,
    processingGetBatch,
    processingGetTask,
    processingListBatches,
    processingListActiveBatches,
    processingListTasks,
    processingPrepare,
    processingRetry,
    processingSetPriority,
    processingStart,
    taskHasDetail,
    type BatchCursor,
    type BatchSnapshot,
    type BatchSummary,
    type BatchTaskDetail,
    type BatchTaskSummary,
  } from '$lib/batch-processing'
  import { countForFilter, pageCountFor, TASKS_PER_PAGE } from '$lib/batch-pagination'
  import { formatUsageCost, formatUsageTokens, sumUsage, usageProviders } from '$lib/batch-usage'
  import {
    tooltip,
    ActionIcon,
    Button,
    Card,
    Checkbox,
    ConfirmDialog,
    PageJump,
    RadioCard,
    RadioGroup,
    SelectTrigger,
    ToolbarMenu,
    type ToolbarMenuItem,
  } from '@entropia/ui'

  interface CollectionOption {
    id: string
    name: string
    items: number
  }

  const TASK_STATE_FILTERS = [
    'pending',
    'running',
    'interrupted',
    'blocked',
    'failed',
    'succeeded',
    'cancelled',
    'skipped',
  ] as const

  const navigation = getNavigation()

  // Collections
  let collections = $state<CollectionOption[]>([])
  let collectionsLoading = $state(true)
  let selected = $state<Record<string, true>>({})
  // Opt-in: local orientation + deskew of images before OCR. Off by
  // default: it rewrites image files, and only images qualify.
  let runPreprocess = $state(false)
  let runOcr = $state(true)
  // Off by default: OCR over a page with native PDF text replaces that text.
  let ocrIncludeNative = $state(false)
  // Lite has no local OCRH. Pro reads it on mount; null until it answers.
  let ocrhInfo = $state<LocalOcrhInfo | null>(
    LOCAL_ML ? null : { local_mode: false, high_on_cpu: false }
  )
  let ocrhInfoRead: Promise<void> = Promise.resolve()
  // The choice made here or by a saved flow. Until there is one, a batch reads
  // as it always did: OCRL in Pro with the OCRH mode in local, else OCRH.
  let chosenOcr = $state<BatchOcrChoice | null>(null)
  const ocrChoice = $derived<BatchOcrChoice | undefined>(
    chosenOcr ?? (ocrhInfo ? (ocrhInfo.local_mode ? 'ocrl' : 'ocrh') : undefined)
  )
  // OCRH on the CPU takes ~15 min per page: warn, never block.
  const slowLocalOcrh = $derived(runOcr && ocrChoice === 'ocrh' && ocrhInfo?.high_on_cpu === true)
  let runEmbeddings = $state(true)
  // Off by default: under Lite every document is a paid OpenRouter call.
  let runNer = $state(false)
  let runTriples = $state(false)
  // Off by default: both are paid LLM calls, one per page.
  let runOcrCorrection = $state(false)
  let runSummary = $state(false)
  // A user-defined schema (T-51) the batch also runs; '' runs none.
  let schemaId = $state('')
  // Under Lite, embeddings, entities, triples, summaries and schemas are
  // OpenRouter calls when their flow resolves to it: without the key that
  // run could only fail later, out of sight. A flow pinned to the custom
  // server (Ollama, vLLM) needs no key; embeddings always stay on OpenRouter.
  // Correction is gated in both variants: in Pro it still goes remote when
  // Qwen is missing. Unknown until read (and when the read answers nothing)
  // means not blocked.
  let openrouterKey = $state<ApiKeyState>('usable')
  let llmMode = $state<string>(DEFAULT_LLM_MODE)
  // ENT-004b: every batch flow names its own provider (`<flow>_provider`).
  // Without a pin the legacy URL rule applies, mirroring the backend.
  let customUrl = $state('')
  let flowProviders = $state<Partial<Record<ModelFieldId, FlowProvider>>>({})
  type BatchFlowId = 'ocrCorrection' | 'summary' | 'ner' | 'triplets' | 'schema'
  /** Whether the flow bills OpenRouter: the explicit pin wins, otherwise
   * the legacy custom-URL rule. Correction has no local path in the batch,
   * so even a `local` legacy route stays remote (the pre-ENT-004b rule). */
  function batchNeedsOpenrouterKey(flow: BatchFlowId): boolean {
    const pin = flowProviders[flow]
    if (pin) return pin === 'openrouter'
    return !customUrl.trim()
  }
  /** The schema flow alone: whether its provider is OpenRouter. */
  const schemaOnOpenrouter = $derived(
    LOCAL_ML ? flowProviders.schema === 'openrouter' : batchNeedsOpenrouterKey('schema')
  )
  /** The engine a schema trial starts on. In Pro `llm_mode` decides before
   * the provider pin, as in the backend (`try_local_asset_llm`); `auto` goes
   * remote only when the local model cannot run. */
  const trialEngine = $derived(
    LOCAL_ML && llmMode !== 'openrouter' ? (llmMode === 'auto' ? 'auto' : 'local') : 'remote'
  )
  const trialNotice = $derived.by(() => {
    if (trialEngine === 'local') return t('batch.trialLocal')
    if (!schemaOnOpenrouter) return ''
    return t(trialEngine === 'auto' ? 'batch.trialAuto' : 'batch.trialPaid')
  })
  const missingOpenrouterKey = $derived(
    openrouterKey !== 'usable' &&
      ((batchNeedsOpenrouterKey('ocrCorrection') && runOcrCorrection) ||
        (LOCAL_ML
          ? // Pro runs these flows locally unless an explicit pin sends
            // one of them to OpenRouter. NER additionally needs
            // `llm_mode` to ask for remote: the backend (`nlp/mod.rs`
            // `ner_fallback_config`) routes `llm_mode=local` to the local
            // engine regardless of the pin, so an openrouter pin alone
            // must not block without a key.
            (flowProviders.ner === 'openrouter' && llmMode !== 'local' && runNer) ||
            (flowProviders.triplets === 'openrouter' && runTriples) ||
            (flowProviders.summary === 'openrouter' && runSummary) ||
            (schemaOnOpenrouter && Boolean(schemaId))
          : runEmbeddings ||
            (Boolean(schemaId) && schemaOnOpenrouter) ||
            (batchNeedsOpenrouterKey('ner') && runNer) ||
            (batchNeedsOpenrouterKey('triplets') && runTriples) ||
            (batchNeedsOpenrouterKey('summary') && runSummary)))
  )
  const openrouterKeyMessage = $derived(
    t(openrouterKey === 'disabled' ? 'batch.openrouterDisabled' : 'batch.needsOpenrouterKey')
  )
  /**
   * Whether an operation's calls are billed by OpenRouter: the explicit
   * pin wins, otherwise the exact pre-ENT-004b rule (never with a custom
   * URL; in Lite every flow; in Pro only correction and summaries, and
   * only in `openrouter` mode).
   */
  const BATCH_KIND_FLOWS: Record<string, BatchFlowId> = {
    ocr_correction: 'ocrCorrection',
    summary: 'summary',
    ner: 'ner',
    triples: 'triplets',
  }
  function paidOnOpenrouter(kind: string): boolean {
    const flow = BATCH_KIND_FLOWS[kind]
    if (!flow) return false
    const pin = flowProviders[flow]
    if (pin) {
      // Pro NER with `llm_mode=local` runs on the local engine
      // (`nlp/mod.rs` `ner_fallback_config`), so an openrouter pin bills
      // nothing. Other flows keep the pin-wins rule (verified root is NER
      // only; correction/triplets/summary/auto untouched).
      if (LOCAL_ML && flow === 'ner' && llmMode === 'local') return false
      return pin === 'openrouter'
    }
    if (customUrl.trim()) return false
    if (!LOCAL_ML) return true
    return (kind === 'ocr_correction' || kind === 'summary') && llmMode === 'openrouter'
  }
  // A saved flow (T-52) is these choices under a name.
  const flowSteps = $derived<BatchFlowSteps>({
    preprocess: runPreprocess,
    ocr: runOcr,
    ocrIncludeNative,
    ...(ocrChoice ? { ocrChoice } : {}),
    ocrLocalHigh: ocrChoice === 'ocrh',
    embeddings: runEmbeddings,
    ner: runNer,
    triples: runTriples,
    ocrCorrection: runOcrCorrection,
    summary: runSummary,
    schemaId,
  })
  function applyFlow(steps: BatchFlowSteps) {
    runPreprocess = steps.preprocess
    runOcr = steps.ocr
    ocrIncludeNative = steps.ocrIncludeNative
    chosenOcr = steps.ocrChoice ?? (steps.ocrLocalHigh ? 'ocrh' : null)
    runEmbeddings = steps.embeddings
    runNer = steps.ner
    runTriples = steps.triples
    runOcrCorrection = steps.ocrCorrection
    runSummary = steps.summary
    schemaId = steps.schemaId
  }
  // The task table names each operation as the operation picker does; a kind
  // without a label (bibliography sync, a schema) keeps its own name.
  const TASK_KIND_LABELS: Record<string, string> = {
    preprocess: 'batch.opPreprocess',
    ocr: 'batch.opOcr',
    embedding: 'batch.opEmbeddings',
    embeddings: 'batch.opEmbeddings',
    ner: 'batch.opNer',
    triples: 'batch.opTriples',
    ocr_correction: 'batch.opOcrCorrection',
    summary: 'batch.opSummary',
  }

  function taskKindLabel(kind: string): string {
    const key = TASK_KIND_LABELS[kind]
    return key ? t(key) : kind
  }

  /** The OCR a batch names in its operations. Plain `ocr` followed the OCRH
   *  mode of its day, which the batch does not keep: null. */
  function namedOcr(operations: string[]): BatchOcrChoice | null {
    if (operations.includes('ocr_local_light')) return 'ocrl'
    return operations.includes('ocr_local_high') ? 'ocrh' : null
  }

  /** What a unit's error says, in the app's words where it can word it. */
  function taskError(task: BatchTaskSummary): string | null {
    return task.errorCode === 'configuration_required_ocrl'
      ? t('batch.ocrlPackageMissing')
      : task.errorMessage
  }

  /** Planning stops while another job holds a page with another OCR engine. */
  function planningWaits(snapshot: BatchSnapshot): boolean {
    return !snapshot.planningDone && snapshot.lastError?.startsWith('ocr_contract_busy') === true
  }

  function ocrLabel(choice: BatchOcrChoice): string {
    return t(choice === 'ocrl' ? 'item.ocrFastAction' : 'item.ocrHighAction')
  }

  // Lines under the draft that say how many pages each operation covers;
  // `one` is the sentence for a single page or document.
  // Preprocess first: it runs before OCR (`preprocess → ocr → …`), so its
  // line reads first too.
  const extractionCounts = [
    { kind: 'preprocess', label: 'batch.preprocessCount', one: 'batch.preprocessCount.one' },
    { kind: 'ner', label: 'batch.nerCount', one: 'batch.nerCount.one' },
    { kind: 'triples', label: 'batch.triplesCount', one: 'batch.triplesCount.one' },
    {
      kind: 'ocr_correction',
      label: 'batch.ocrCorrectionCount',
      one: 'batch.ocrCorrectionCount.one',
    },
    { kind: 'summary', label: 'batch.summaryCount', one: 'batch.summaryCount.one' },
  ] as const

  // Draft
  let draftId = $state<string | null>(null)
  let draft = $state<BatchSnapshot | null>(null)
  /** The draft comes from this form, where plain `ocr` is OCRH. */
  const draftOcr = $derived(
    draft?.operations.includes('ocr') ? (namedOcr(draft.operations) ?? 'ocrh') : null
  )
  let analyzing = $state(false)
  let starting = $state(false)
  // Lite without the orientation model: starting or resuming a batch with
  // preprocess asks first — download it, or run with deskew alone (D3/D9).
  // The worker never downloads; `batch` is null while a draft start waits.
  let orientationConsent = $state<{
    bytes: number
    batch: BatchSummary | BatchSnapshot | null
  } | null>(null)
  let orientationDownloading = $state(false)
  let orientationDownloadPct = $state<number | null>(null)
  let orientationError = $state<string | null>(null)
  // OCRL without its package: preparing, starting or resuming asks first.
  // `proceed` is what waits; declining drops it.
  let ocrlConsent = $state<{ bytes: number; proceed: () => Promise<void> } | null>(null)
  let ocrlChecking = $state(false)
  let ocrlDownloading = $state(false)
  let ocrlError = $state<string | null>(null)
  // The package size when pages of the open batch wait for it; null when none.
  let ocrlWaitingBytes = $state<number | null>(null)
  let destroyed = false
  let prepareRequest: { key: string; id: string } | null = null

  // Lists
  const historyStates = ['completed', 'completed_with_errors', 'cancelled']
  let activeBatches = $state<BatchSummary[] | null>(null)
  let historyBatches = $state<BatchSummary[] | null>(null)
  let historyCursor = $state<BatchCursor | null>(null)
  let historyLoading = $state(false)
  let listsRevision = 0
  let activeListRevision = 0
  let historyListRevision = 0

  // Detail
  let detailId = $state<string | null>(null)
  let detail = $state<BatchSnapshot | null>(null)
  let tasks = $state<BatchTaskSummary[]>([])
  let tasksPage = $state(1)
  let tasksLoading = $state(false)
  let taskStateFilter = $state<string>('')
  let expandedTaskId = $state<string | null>(null)
  let expandedTask = $state<BatchTaskDetail | null>(null)

  // Actions
  let busyBatchId = $state<string | null>(null)
  let retryingTaskId = $state<string | null>(null)
  let retryingAll = $state(false)
  let cancelTarget = $state<BatchSummary | BatchSnapshot | null>(null)
  let feedback = $state<{ tone: 'success' | 'error'; text: string } | null>(null)
  let loadError = $state<string | null>(null)

  // Recovery banner
  let recovered = $state<{
    batches: number
    done: number
    todo: number
    stuck: number
  } | null>(null)
  let recoveryDismissed = $state(false)

  let selectedCount = $derived(Object.keys(selected).length)
  let allSelected = $derived(collections.length > 0 && selectedCount === collections.length)
  const currentLocale = locale

  /* The state filter used to be a native <select>. Its popup is drawn by the
     operating system — white surface, foreign type, a blue focus ring — and no
     CSS in this file reaches it. ToolbarMenu is the same choice painted with
     the app's own tokens, and `radio` is exactly what one-of-many means. */
  let taskFilterItems = $derived<ToolbarMenuItem[]>([
    {
      kind: 'radio',
      id: 'all',
      label: t('batch.filterAll'),
      checked: taskStateFilter === '',
      onselect: () => selectTaskFilter(''),
    },
    ...TASK_STATE_FILTERS.map((state) => ({
      kind: 'radio' as const,
      id: state,
      label: stateLabel(state),
      checked: taskStateFilter === state,
      onselect: () => selectTaskFilter(state),
    })),
  ])

  // Same reasoning as the state filter: a one-of-three choice drawn with the
  // app's own menu, never a native <select>.
  let priorityItems = $derived<ToolbarMenuItem[]>(
    detail
      ? [0, 1, 2].map((priority) => {
          const batch = detail!
          return {
            kind: 'radio' as const,
            id: `priority-${priority}`,
            label: priorityLabel(priority),
            checked: batch.priority === priority,
            disabled: busyBatchId === batch.id,
            onselect: () => handleSetPriority(batch, priority),
          }
        })
      : []
  )

  let taskFilterLabel = $derived(
    taskStateFilter ? stateLabel(taskStateFilter) : t('batch.filterAll')
  )

  let taskTotal = $derived(detail ? countForFilter(detail.tasksByState, taskStateFilter) : 0)

  let pageCount = $derived(pageCountFor(taskTotal))

  function selectTaskFilter(state: string): void {
    if (state === taskStateFilter) return
    taskStateFilter = state
    // A filter that matches fewer units would otherwise strand the panel on a
    // page that no longer exists.
    tasksPage = 1
    collapseTask()
    void loadTasks()
  }

  function goToPage(page: number): void {
    const next = Math.min(Math.max(1, page), pageCount)
    if (next === tasksPage) return
    tasksPage = next
    collapseTask()
    void loadTasks()
  }

  function collapseTask(): void {
    expandedTaskId = null
    expandedTask = null
  }

  function fail(error: unknown, fallback: string): void {
    const message = error instanceof Error ? error.message : String(error)
    // Routing failures (`provider_disabled`, `no_model_for_provider`, …)
    // speak their translated sentence; anything else keeps the wrapped raw
    // detail, exactly like before.
    const routed = llmErrorCode(error)
      ? describeLlmError(
          error,
          (key) => t(key),
          () => ''
        )
      : t('batch.error', { error: message || fallback })
    feedback = {
      tone: 'error',
      text: message.includes('schema_not_ready') ? t('batch.schemaNotReady') : routed,
    }
  }

  async function loadCollections(): Promise<void> {
    collectionsLoading = true
    try {
      const store = getStore()
      const rows = await store.collections.findAllWithItemCounts()
      collections = rows.map(({ id, name, itemCount }) => ({ id, name, items: itemCount }))
    } catch (error) {
      loadError = error instanceof Error ? error.message : String(error)
    } finally {
      collectionsLoading = false
    }
  }

  async function loadLists(): Promise<void> {
    const revision = ++listsRevision
    // Publish each result unless newer data for that panel has already arrived.
    // A live poll starting another request must not keep slow results from ever showing.
    await Promise.all([
      processingListActiveBatches()
        .then((active) => {
          if (revision <= activeListRevision) return
          activeListRevision = revision
          activeBatches = active
        })
        .catch((error) => {
          if (revision === listsRevision) fail(error, 'lists')
        }),
      processingListBatches({ states: historyStates, limit: 20 })
        .then((history) => {
          if (revision <= historyListRevision) return
          historyListRevision = revision
          historyBatches = history.batches
          historyCursor = history.nextCursor
        })
        .catch((error) => {
          if (revision === listsRevision) fail(error, 'lists')
        }),
    ])
  }

  async function loadMoreHistory(): Promise<void> {
    const cursor = historyCursor
    if (!cursor || historyLoading) return
    historyLoading = true
    try {
      const page = await processingListBatches({
        states: historyStates,
        cursorCreatedAt: cursor.createdAt,
        cursorId: cursor.id,
        limit: 20,
      })
      // A live refresh can replace the visible first page while this request
      // is in flight, even if it had already started when pagination began.
      if (historyCursor !== cursor || !historyBatches) return
      historyBatches = [...historyBatches, ...page.batches]
      historyCursor = page.nextCursor
    } catch (error) {
      if (historyCursor === cursor) fail(error, 'history')
    } finally {
      historyLoading = false
    }
  }

  async function openDetail(batchId: string): Promise<void> {
    detailId = batchId
    collapseTask()
    taskStateFilter = ''
    tasksPage = 1
    ocrlWaitingBytes = null
    await refreshDetail()
  }

  async function refreshDetail(): Promise<void> {
    if (!detailId) return
    try {
      const snapshot = await processingGetBatch(detailId)
      // Usage can change without a queue revision or a processing:changed event.
      detail = snapshot
      // The panel stays open while the batch runs, so the unit counts move
      // under it: a page that was the last one can stop existing.
      //
      // Counted off the snapshot in hand rather than read off `pageCount`:
      // that derived belongs to the component's effect, and by the time this
      // await resolves the panel may already be gone, which is exactly when a
      // derived hands back a stale value.
      const pages = pageCountFor(countForFilter(snapshot.tasksByState, taskStateFilter))
      if (tasksPage > pages) tasksPage = pages
      await loadTasks()
      const waiting =
        snapshot.needsSharedOcrEngine && (snapshot.configurationBlockedTasks ?? 0) > 0
          ? await missingOcrlPackage()
          : null
      if (detailId === snapshot.id) ocrlWaitingBytes = waiting
    } catch (error) {
      fail(error, 'detail')
    }
  }

  async function loadTasks(): Promise<void> {
    if (!detailId) return
    tasksLoading = true
    try {
      const page = await processingListTasks({
        batchId: detailId,
        state: taskStateFilter || undefined,
        offset: (tasksPage - 1) * TASKS_PER_PAGE,
        limit: TASKS_PER_PAGE,
      })
      tasks = page.tasks
    } catch (error) {
      fail(error, 'tasks')
    } finally {
      tasksLoading = false
    }
  }

  function canPause(state: string): boolean {
    return state === 'running'
  }

  function canResume(state: string): boolean {
    // `ready` belongs here too. The draft panel is component state, so a batch
    // prepared but never started is unreachable after a reload or a trip to
    // another tab — and resume is exactly what start does to it: ask for
    // desired_state = run. Without this its only exit was cancellation.
    return state === 'ready' || state === 'pausing' || state === 'paused' || state === 'interrupted'
  }

  function canCancel(state: string): boolean {
    return !isTerminalBatchState(state) && state !== 'cancelling'
  }

  function canRetry(snapshot: BatchSnapshot): boolean {
    return (
      snapshot.state !== 'cancelling' &&
      snapshot.state !== 'cancelled' &&
      ((snapshot.configurationBlockedTasks ?? 0) > 0 ||
        snapshot.tasksByState.some((count) => count.name === 'failed' && count.count > 0))
    )
  }

  function toggleCollection(id: string): void {
    if (selected[id]) {
      const next = { ...selected }
      delete next[id]
      selected = next
    } else {
      selected = { ...selected, [id]: true }
    }
  }

  function toggleSelectAll(): void {
    if (allSelected) {
      selected = {}
    } else {
      selected = Object.fromEntries(collections.map((collection) => [collection.id, true]))
    }
  }

  async function handleAnalyze(): Promise<void> {
    if (
      selectedCount === 0 ||
      (!runPreprocess &&
        !runOcr &&
        !runEmbeddings &&
        !runNer &&
        !runTriples &&
        !runOcrCorrection &&
        !runSummary &&
        !schemaId)
    )
      return
    analyzing = true
    feedback = null
    // The OCRH mode decides what OCRH sends: never guess it.
    await ocrhInfoRead
    const collectionIds = Object.keys(selected)
    const operations = [
      ...(runPreprocess ? ['preprocess'] : []),
      ...(runOcr ? ['ocr'] : []),
      ...(runOcr && ocrIncludeNative ? ['ocr_include_native'] : []),
      ...(runOcr && ocrChoice === 'ocrl' ? ['ocr_local_light'] : []),
      ...(runOcr && ocrChoice === 'ocrh' && ocrhInfo?.local_mode ? ['ocr_local_high'] : []),
      ...(runEmbeddings ? ['embeddings'] : []),
      ...(runNer ? ['ner'] : []),
      ...(runTriples ? ['triples'] : []),
      ...(runOcrCorrection ? ['ocr_correction'] : []),
      ...(runSummary ? ['summary'] : []),
      ...(schemaId ? [schemaOperation(schemaId)] : []),
    ]
    await withOcrlPackage(
      'analyze',
      async () => operations.includes('ocr_local_light') && (await chosenOcrlEngine()) === 'tiny',
      () => prepareDraft(collectionIds, operations)
    )
    analyzing = false
  }

  async function prepareDraft(collectionIds: string[], operations: string[]): Promise<void> {
    // The form closed during the download: nobody would see this draft.
    if (destroyed) return
    analyzing = true
    try {
      const key = JSON.stringify([[...collectionIds].sort(), operations])
      if (prepareRequest?.key !== key) prepareRequest = { key, id: newBatchRequestId() }
      // Left behind, the pages this draft queued would hold the new one back.
      // The draft of other collections stays in the list, to start it there.
      if (draftId) {
        await cancelUnstartedDraft(draftId, collectionIds)
        draftId = null
        draft = null
      }
      const response = await processingPrepare(prepareRequest.id, collectionIds, operations)
      draftId = response.batchId
      prepareRequest = null
      draft = await processingGetBatch(response.batchId)
      // processing_prepare returns the moment the batch row exists. Classifying
      // its members and flipping planning_done runs on the supervisor thread
      // afterwards, and the only `processing:changed` emitter is the per-task
      // commit observer — so nothing announces the end of planning.
      //
      // The store polls while it can see active work, and a fresh draft IS that
      // work, but it will never look on its own: polling arms from a refresh,
      // and creating the draft is what gives it something to find. Refresh here
      // and the subscription in onMount keeps this snapshot current until
      // planningDone flips and the start button unlocks.
      await loadLists()
      void batchStore.refresh()
    } catch (error) {
      fail(error, 'analyze')
    } finally {
      analyzing = false
    }
  }

  /** Cancels a draft of this form unless it stopped being one: the list of
   *  active batches can start it, cancel it or see it end meanwhile. With
   *  `sharing`, only when it covers one of those collections. */
  async function cancelUnstartedDraft(id: string, sharing?: string[], attempts = 5): Promise<void> {
    const current = await processingGetBatch(id)
    const unstarted =
      (current.state === 'preparing' || current.state === 'ready') &&
      current.desiredState === 'pause' &&
      current.startedAt === null
    if (!unstarted) return
    if (sharing && !current.collections.some((collection) => sharing.includes(collection.id)))
      return
    try {
      // The revision refuses the cancel if somebody starts it in between.
      await processingControl('cancel', id, current.revision)
    } catch (error) {
      // A page shared with another batch moves the revision too: look again.
      if (attempts > 1 && String(error).includes('revision_conflict'))
        return cancelUnstartedDraft(id, sharing, attempts - 1)
      throw error
    }
  }

  /** The size of the OCRL package when this computer lacks it, else null. */
  async function missingOcrlPackage(): Promise<number | null> {
    const info = await ppocrV6LocalInfo()
    return info.installed ? null : info.download_bytes
  }

  /** Runs `proceed`, asking first for the OCRL package when it is `needed` and
   *  missing. */
  async function withOcrlPackage(
    action: string,
    needed: () => Promise<boolean>,
    proceed: () => Promise<void>
  ): Promise<void> {
    if (ocrlChecking) return
    let bytes: number | null
    ocrlChecking = true
    try {
      bytes = (await needed()) ? await missingOcrlPackage() : null
    } catch (error) {
      // Say it and stop: never go on blind.
      fail(error, action)
      return
    } finally {
      ocrlChecking = false
    }
    if (bytes === null) {
      await proceed()
      return
    }
    askOcrlConsent(bytes, proceed)
  }

  function askOcrlConsent(bytes: number, proceed: () => Promise<void>): void {
    ocrlError = null
    ocrlConsent = { bytes, proceed }
  }

  function declineOcrlConsent(): void {
    if (ocrlDownloading) return
    ocrlConsent = null
    ocrlError = null
  }

  async function acceptOcrlConsent(): Promise<void> {
    const pending = ocrlConsent
    if (!pending || ocrlDownloading) return
    ocrlDownloading = true
    ocrlError = null
    try {
      // Another screen may be downloading it already; then this only checks.
      await whenInflightSettles(OCRL_PACKAGE_DOWNLOAD)
      await ppocrV6DownloadModels()
    } catch (error) {
      ocrlError = error instanceof Error ? error.message : String(error)
      return
    } finally {
      ocrlDownloading = false
    }
    ocrlConsent = null
    await pending.proceed()
  }

  /** The orientation model a preprocess or OCRL batch needs in Lite, or null
   *  when the batch can run as chosen: Pro bundles it, and a Lite archive that
   *  already downloaded it needs no asking. */
  async function orientationConsentBytes(
    operations: string[],
    readsWithOcrl = false
  ): Promise<number | null> {
    if (LOCAL_ML || !(readsWithOcrl || operations.includes('preprocess'))) return null
    const status = await docOrientationModelStatus()
    return needsOrientationDownload(status) ? status.bytes : null
  }

  async function handleStart(): Promise<void> {
    if (!draftId) return
    await withOcrlPackage('start', async () => draft?.needsSharedOcrEngine === true, startDraft)
  }

  async function startDraft(): Promise<void> {
    // A failed status read already reported itself: never start blind.
    let consent: number | null
    try {
      consent = await orientationConsentBytes(
        draft?.operations ?? [],
        draft?.needsSharedOcrEngine === true
      )
    } catch (error) {
      fail(error, 'start')
      return
    }
    if (consent !== null) {
      orientationError = null
      orientationConsent = { bytes: consent, batch: null }
      return
    }
    await doStart()
  }

  async function doStart(): Promise<void> {
    if (!draftId) return
    starting = true
    try {
      const snapshot = await processingStart(draftId)
      draftId = null
      draft = null
      await loadLists()
      await openDetail(snapshot.id)
      void batchStore.refresh()
    } catch (error) {
      fail(error, 'start')
    } finally {
      starting = false
    }
  }

  async function handleDiscardDraft(): Promise<void> {
    if (!draftId) return
    try {
      await cancelUnstartedDraft(draftId)
      draftId = null
      draft = null
      await batchStore.refresh()
    } catch (error) {
      fail(error, 'cancel')
    }
  }

  async function handleControl(
    batch: BatchSummary | BatchSnapshot,
    action: 'pause' | 'resume' | 'cancel'
  ): Promise<void> {
    if (action === 'cancel') {
      cancelTarget = batch
      return
    }
    if (action === 'resume') {
      await withOcrlPackage(
        action,
        async () =>
          batch.operations.includes('ocr') &&
          (await processingGetBatch(batch.id)).needsSharedOcrEngine === true,
        () => resumeBatch(batch)
      )
      return
    }
    await doControl(batch, action)
  }

  async function resumeBatch(batch: BatchSummary | BatchSnapshot): Promise<void> {
    // Resuming a paused or draft batch runs its preprocess units again: the
    // same Lite consent as starting applies, before anything is resumed.
    let consent: number | null
    try {
      consent = await orientationConsentBytes(batch.operations)
    } catch (error) {
      fail(error, 'resume')
      return
    }
    if (consent !== null) {
      orientationError = null
      orientationConsent = { bytes: consent, batch }
      return
    }
    await doControl(batch, 'resume')
  }

  async function doControl(
    batch: BatchSummary | BatchSnapshot,
    action: 'pause' | 'resume'
  ): Promise<void> {
    busyBatchId = batch.id
    try {
      await processingControl(action, batch.id, batch.revision)
      await loadLists()
      if (detailId === batch.id) await refreshDetail()
      void batchStore.refresh()
    } catch (error) {
      fail(error, action)
    } finally {
      busyBatchId = null
    }
  }

  /** The consent answer for a waiting start or resume: without the model
   *  the batch still runs, with deskew and perspective but no orientation. */
  async function declineOrientationConsent(): Promise<void> {
    if (orientationDownloading) return
    const pending = orientationConsent
    orientationConsent = null
    orientationError = null
    if (!pending) return
    if (pending.batch) await doControl(pending.batch, 'resume')
    else await doStart()
  }

  async function acceptOrientationConsent(): Promise<void> {
    if (!orientationConsent || orientationDownloading) return
    orientationDownloading = true
    orientationError = null
    orientationDownloadPct = 0
    try {
      const unlisten = await listenDocOrientationDownloadProgress((progress) => {
        orientationDownloadPct = Math.round(progress.pct)
      })
      try {
        await downloadDocOrientationModel()
      } finally {
        unlisten()
      }
    } catch (error) {
      orientationError = error instanceof Error ? error.message : String(error)
      return
    } finally {
      orientationDownloading = false
      orientationDownloadPct = null
    }
    const pending = orientationConsent
    orientationConsent = null
    if (pending.batch) await doControl(pending.batch, 'resume')
    else await doStart()
  }

  async function handleConfirmCancel(): Promise<void> {
    if (!cancelTarget) return
    const batch = cancelTarget
    cancelTarget = null
    busyBatchId = batch.id
    try {
      await processingControl('cancel', batch.id, batch.revision)
      await loadLists()
      if (detailId === batch.id) await refreshDetail()
      void batchStore.refresh()
    } catch (error) {
      fail(error, 'cancel')
    } finally {
      busyBatchId = null
    }
  }

  async function handleRetryTask(batchId: string, taskId: string): Promise<void> {
    retryingTaskId = taskId
    try {
      await processingRetry(newBatchRequestId(), batchId, taskId)
      await refreshDetail()
      await loadLists()
      void batchStore.refresh()
    } catch (error) {
      fail(error, 'retry')
    } finally {
      retryingTaskId = null
    }
  }

  async function handleRetryFailed(batchId: string): Promise<void> {
    retryingAll = true
    try {
      await processingRetry(newBatchRequestId(), batchId, undefined, true)
      await refreshDetail()
      await loadLists()
      void batchStore.refresh()
    } catch (error) {
      fail(error, 'retry')
    } finally {
      retryingAll = false
    }
  }

  async function toggleExpanded(batchId: string, taskId: string): Promise<void> {
    if (expandedTaskId === taskId) {
      expandedTaskId = null
      expandedTask = null
      return
    }
    expandedTaskId = taskId
    try {
      expandedTask = await processingGetTask(batchId, taskId)
    } catch (error) {
      fail(error, 'task')
    }
  }

  function progressOf(snapshot: BatchSnapshot): ReturnType<typeof batchProgress> {
    return batchProgress(snapshot)
  }

  function priorityLabel(priority: number): string {
    switch (priority) {
      case 2:
        return t('batch.priorityInteractive')
      case 1:
        return t('batch.priorityHigh')
      default:
        return t('batch.priorityBackground')
    }
  }

  function priorityText(priority: number): string {
    return `${t('batch.priority')}: ${priorityLabel(priority)}`
  }

  async function handleSetPriority(batch: BatchSnapshot, priority: number): Promise<void> {
    if (priority === batch.priority) return
    busyBatchId = batch.id
    try {
      detail = await processingSetPriority(batch.id, priority, batch.revision)
      await loadLists()
      void batchStore.refresh()
    } catch (error) {
      fail(error, 'priority')
    } finally {
      busyBatchId = null
    }
  }

  function primaryProgressLabel(progress: ReturnType<typeof batchProgress>): string {
    const unitTotal = progress.unitsTotal
    return progress.basis === 'units' && unitTotal !== null
      ? t('batch.unitsOf', { done: progress.unitsDone, total: unitTotal })
      : t('batch.resolvedOf', { done: progress.settled, total: progress.total })
  }

  function bibliographyProgressLabel(task: BatchTaskSummary): string {
    if (task.itemsSeen == null) {
      return task.remoteTotal == null
        ? t('batch.bibliographyTotalUnknown')
        : t('batch.bibliographyRemoteTotalOnly', { total: task.remoteTotal })
    }
    return task.remoteTotal == null
      ? t('batch.bibliographyProgressUnknown', { done: task.itemsSeen })
      : t('batch.bibliographyProgress', {
          done: task.itemsSeen,
          total: task.remoteTotal,
        })
  }

  function stateLabel(state: string): string {
    switch (state) {
      case 'pending':
        return t('batch.statePending')
      case 'running':
        return t('batch.stateRunning')
      case 'interrupted':
        return t('batch.stateInterrupted')
      case 'blocked':
        return t('batch.stateBlocked')
      case 'failed':
        return t('batch.stateFailed')
      case 'succeeded':
        return t('batch.stateSucceeded')
      case 'cancelled':
        return t('batch.stateCancelled')
      case 'skipped':
        return t('batch.stateSkipped')
      default:
        return state
    }
  }

  /* `stateLabel` names a BUCKET of tasks, so it reads in the plural
     ("Completados"). A batch row names ONE batch, and the backend hands us its
     state as a raw identifier — `completed`, `completed_with_errors`. Rendering
     that identifier is what put English snake_case in a Spanish table. */
  function batchStateLabel(state: string): string {
    switch (state) {
      case 'preparing':
        return t('batch.batchStatePreparing')
      case 'ready':
        return t('batch.batchStateReady')
      case 'running':
        return t('batch.batchStateRunning')
      case 'pausing':
        return t('batch.batchStatePausing')
      case 'paused':
        return t('batch.batchStatePaused')
      case 'interrupted':
        return t('batch.batchStateInterrupted')
      case 'cancelling':
        return t('batch.batchStateCancelling')
      case 'cancelled':
        return t('batch.batchStateCancelled')
      case 'completed':
        return t('batch.batchStateCompleted')
      case 'completed_with_errors':
        return t('batch.batchStateCompletedWithErrors')
      default:
        return state
    }
  }

  /* The summary counts units, never a `total` field, so the column has to add
     them up: settled work plus whatever is still in flight. */
  function unitTotal(batch: BatchSummary): number {
    return batch.succeededUnits + batch.failedUnits + batch.activeUnits
  }

  function correctionWarning(outcome: string): string {
    $currentLocale
    return correctionErrorMessage(outcome)
  }

  function formatWhen(value: number | null): string {
    if (value == null) return '—'
    $currentLocale
    return formatDateTime(value)
  }

  /* The backend's own word for how an attempt ended: `open` while it runs,
     then succeeded, failed, cancelled or interrupted. It was reaching the
     Spanish UI untranslated. */
  function attemptOutcomeLabel(outcome: string): string {
    switch (outcome) {
      case 'open':
        return t('batch.attemptRunning')
      case 'succeeded':
        return t('batch.attemptSucceeded')
      case 'failed':
        return t('batch.attemptFailed')
      case 'cancelled':
        return t('batch.attemptCancelled')
      case 'interrupted':
        return t('batch.attemptInterrupted')
      default:
        return outcome
    }
  }

  /* How long an attempt took — the one thing about it the row cannot show.
     The units are symbols, so they read the same in either language. */
  function formatDuration(startedAt: number, finishedAt: number | null): string | null {
    if (finishedAt == null) return null
    const elapsed = Math.max(0, finishedAt - startedAt)
    if (elapsed < 1000) return `${elapsed} ms`
    if (elapsed < 60_000)
      return `${formatNumber(elapsed / 1000, { minimumFractionDigits: 1, maximumFractionDigits: 1 })} s`
    return `${Math.floor(elapsed / 60_000)} min ${Math.round((elapsed % 60_000) / 1000)} s`
  }

  /* A history cell gets the day only: a full timestamp is the widest thing in
     the table and the least often read. The row's tooltip carries the rest. */
  function formatDay(value: number | null): string {
    if (value == null) return '—'
    $currentLocale
    return formatDate(value)
  }

  onMount(() => {
    void loadCollections()
    // Read in Pro too: correction needs the key in both variants, and an
    // unread key must never be mistaken for a missing one.
    apiKeyState(SETTINGS_KEYS.OPENROUTER_API_KEY)
      .then((state) => {
        if (state !== undefined) openrouterKey = state
      })
      .catch(() => {})
    settingsGet(SETTINGS_KEYS.LLM_MODE)
      .then((mode) => {
        if (mode) llmMode = mode
      })
      .catch(() => {})
    settingsGet(SETTINGS_KEYS.OPENAI_COMPATIBLE_BASE_URL)
      .then((url) => {
        customUrl = url?.trim() ?? ''
      })
      .catch(() => {})
    // ENT-004b: the batch gates on each flow's provider, not on URL
    // presence. A flow without a pin keeps the legacy URL rule.
    for (const flow of ['ocrCorrection', 'summary', 'ner', 'triplets', 'schema'] as const) {
      settingsGet(providerKeyFor(flow))
        .then((pin) => {
          if (pin === 'openrouter' || pin === 'custom' || pin === 'local') {
            flowProviders = { ...flowProviders, [flow]: pin }
          }
        })
        .catch(() => {})
    }
    if (LOCAL_ML) {
      ocrhInfoRead = localOcrhInfo().then((info) => {
        ocrhInfo = info
      })
    }
    // subscribe delivers its current snapshot immediately, including on mount.
    const unsubscribeStore = batchStore.subscribe((summary) => {
      const init = summary.init
      if (init?.recovered && !recoveryDismissed) {
        recovered = {
          batches: init.pendingBatches,
          done: init.succeededTasks,
          todo: init.activeTasks,
          stuck: init.interruptedTasks,
        }
      }
      if (detailId) void refreshDetail()
      if (draftId) {
        const id = draftId
        void processingGetBatch(id)
          .then((snapshot) => {
            if (draftId === id) draft = snapshot
          })
          .catch((error) => fail(error, 'draft'))
      }
      void loadLists()
    })
    void batchStore.initialize()
    const unsubscribeFocus = batchStore.subscribeFocus((focus) => {
      if (focus.batchId) void openDetail(focus.batchId)
    })
    return () => {
      unsubscribeStore()
      unsubscribeFocus()
    }
  })

  onDestroy(() => {
    destroyed = true
    // Module-level store outlives the tab (indicator keeps polling).
  })
</script>

<section class="batch-tab" aria-label={t('batch.title')}>
  <div class="batch-tab__header">
    <div>
      <h2>{t('batch.title')}</h2>
      <p>{t('batch.subtitle')}</p>
    </div>
  </div>

  {#if feedback}
    <p
      class={[
        'surface-message',
        {
          'surface-message--error': feedback.tone === 'error',
          'surface-message--success': feedback.tone === 'success',
        },
      ]}
      role={feedback.tone === 'error' ? 'alert' : 'status'}
    >
      {feedback.text}
    </p>
  {/if}

  {#if loadError}
    <div class="surface-message surface-message--error" role="alert">
      <span>{t('batch.loadError', { error: loadError })}</span>
      <Button
        variant="secondary"
        size="sm"
        onclick={() => {
          loadError = null
          void loadCollections()
        }}
      >
        {t('settings.retryLoad')}
      </Button>
    </div>
  {/if}

  {#if recovered && !recoveryDismissed}
    <div class="surface-message batch-tab__recovery" role="status">
      <span>
        {t('batch.recovered', {
          batches: recovered.batches,
          done: recovered.done,
          todo: recovered.todo,
          stuck: recovered.stuck,
        })}
      </span>
      <div class="batch-tab__recovery-actions">
        <Button
          variant="secondary"
          size="sm"
          onclick={() => {
            recoveryDismissed = true
          }}
        >
          {t('batch.keepPaused')}
        </Button>
        <Button
          variant="secondary"
          size="sm"
          onclick={() => {
            recoveryDismissed = true
            void processingControl('resume').catch((error) => fail(error, 'resume'))
          }}
        >
          {t('batch.resumeSelected')}
        </Button>
      </div>
    </div>
  {/if}

  {#if detail && detailId}
    <Card padding="sm">
      {const collectionNames = $derived(
        detail.collections.map((collection) => collection.name).join(', ')
      )}
      <!-- Back, title, subject and controls on one line. The title stacked
           over the collection names was most of this header's height, and the
           names are what identifies the batch — so they sit beside the title
           and take the slack as an ellipsis. -->
      <div class="batch-tab__detail-head">
        <Button variant="secondary" size="sm" onclick={() => (detailId = null)}>
          <ActionIcon name="chevron-left" size={14} />
          {t('batch.active')}
        </Button>
        <div class="batch-detail__title">
          <h3 class="batch-tab__panel-title">{t('batch.detail')}</h3>
          <span class="batch-detail__subject" {@attach fromAction(tooltip, () => collectionNames)}>
            {collectionNames}
          </span>
        </div>
        <div class="batch-tab__detail-actions">
          {#if canPause(detail.state)}
            <Button
              variant="secondary"
              size="sm"
              disabled={busyBatchId === detail.id}
              onclick={() => handleControl(detail!, 'pause')}
            >
              {t('batch.pause')}
            </Button>
          {:else if canResume(detail.state)}
            <Button
              variant="secondary"
              size="sm"
              disabled={busyBatchId === detail.id}
              onclick={() => handleControl(detail!, 'resume')}
            >
              {t('batch.resume')}
            </Button>
          {/if}
          {#if canCancel(detail.state)}
            <Button
              variant="secondary"
              size="sm"
              disabled={busyBatchId === detail.id}
              onclick={() => handleControl(detail!, 'cancel')}
            >
              {t('batch.cancel')}
            </Button>
          {/if}
          {#if canRetry(detail)}
            <Button
              variant="secondary"
              size="sm"
              disabled={busyBatchId === detail.id}
              onclick={() => handleRetryFailed(detail!.id)}
            >
              {#if retryingAll}
                {t('batch.retrying')}
              {:else if (detail.configurationBlockedTasks ?? 0) > 0}
                {t('batch.retry')}
              {:else}
                {t('batch.retryFailed')}
              {/if}
            </Button>
          {/if}
        </div>
      </div>

      <div class="batch-tab__priority">
        {#if isTerminalBatchState(detail.state)}
          <p>{priorityText(detail.priority)}</p>
        {:else}
          <span class="batch-toolbar__label" id="batch-priority-label">
            {t('batch.priority')}
          </span>
          <ToolbarMenu label={t('batch.priority')} items={priorityItems}>
            {#snippet trigger(props, { open })}
              <SelectTrigger
                {...props}
                id="batch-priority-value"
                size="sm"
                {open}
                label={priorityLabel(detail!.priority)}
                aria-labelledby="batch-priority-label batch-priority-value"
                disabled={busyBatchId === detail!.id}
              />
            {/snippet}
          </ToolbarMenu>
        {/if}
      </div>

      {#if planningWaits(detail)}
        <p class="surface-message" role="status">{t('batch.planWaitsOcr')}</p>
      {/if}
      {#if ocrlWaitingBytes !== null}
        {const bytes = $derived(ocrlWaitingBytes)}
        <div class="surface-message batch-tab__recovery" role="status">
          <span>{t('batch.ocrlPackageMissing')}</span>
          <!-- The backend requeues what waited once the package is in. -->
          <Button
            variant="secondary"
            size="sm"
            onclick={() => askOcrlConsent(bytes, refreshDetail)}
          >
            {t('deps.models.install')}
          </Button>
        </div>
      {/if}

      {const progress = $derived(progressOf(detail))}
      {#if progress.ratio === null}
        <p class="batch-tab__empty">{t('batch.noWork')}</p>
      {:else}
        <!-- The counts were three sentences spread down the panel. As one row
             of stats they are comparable at a glance and cost one line. -->
        <div class="batch-stats">
          <span class="batch-stats__item">
            <b>{progress.settled}</b>
            {t('batch.summarySettled')}
          </span>
          <span class="batch-stats__item">
            <b>{progress.total - progress.settled}</b>
            {t('batch.summaryPending')}
          </span>
          <span class={['batch-stats__item', { 'batch-stats__item--alert': progress.failed > 0 }]}>
            <b>{progress.failed}</b>
            {t('batch.summaryErrors')}
          </span>
          <span class="batch-stats__item">
            <b>{progress.total}</b>
            {t('batch.summaryTotal')}
          </span>
        </div>
        <div
          class="batch-tab__progress"
          role="progressbar"
          aria-valuemin={0}
          aria-valuemax={100}
          aria-valuenow={Math.round(progress.ratio * 100)}
          aria-label={primaryProgressLabel(progress)}
        >
          <div
            class="batch-tab__progress-bar"
            style={`width: ${Math.round(progress.ratio * 100)}%`}
          ></div>
        </div>
        <!-- The stats above already count settled units; pages or chunks
             are the one total they cannot show. -->
        {#if progress.basis === 'units'}
          <p>{primaryProgressLabel(progress)}</p>
        {:else if progress.unknownUnitTasks > 0 && progress.settled < progress.total}
          <p>{t('batch.unknownProgressTotals', { count: progress.unknownUnitTasks })}</p>
        {/if}
      {/if}

      <BatchUsage
        usage={detail.usage}
        state={detail.state}
        stateLabel={batchStateLabel(detail.state)}
        operationLabel={taskKindLabel}
      />

      <div class="batch-toolbar">
        <span class="batch-toolbar__label" id="batch-task-filter-label">
          {t('batch.filterState')}
        </span>
        <ToolbarMenu label={t('batch.filterState')} items={taskFilterItems}>
          {#snippet trigger(props, { open })}
            <SelectTrigger
              {...props}
              id="batch-task-filter-value"
              size="sm"
              {open}
              label={taskFilterLabel}
              aria-labelledby="batch-task-filter-label batch-task-filter-value"
            />
          {/snippet}
        </ToolbarMenu>
        <span class="batch-toolbar__count">
          {t('batch.resultCount', { count: taskTotal })}
        </span>
      </div>

      <!-- Asked of the snapshot's own counts, not of `tasks`, which is empty
           for a tick every time a page is fetched: "sin resultados" flashing
           over a list that is merely loading is a lie, and a brief one is
           still one. -->
      {#if taskTotal === 0}
        <p class="batch-tab__empty">{t('batch.noFilterResults')}</p>
      {:else}
        {#if tasks.length > 0}
          <div class="batch-tasks">
            <p class="batch-tasks__scroll-hint">{t('batch.usageScroll')}</p>
            <!-- svelte-ignore a11y_no_noninteractive_tabindex (Keyboard users must be able to scroll this region.) -->
            <div
              class="batch-table__scroll"
              role="region"
              aria-label={t('batch.tasksTable')}
              tabindex="0"
            >
              <div
                class="batch-table batch-table--tasks"
                role="table"
                aria-label={t('batch.tasksTable')}
              >
                <div class="batch-table__row batch-table__row--head" role="row">
                  <span class="batch-table__cell batch-table__cell--text" role="columnheader">
                    {t('batch.colOperation')}
                  </span>
                  <span class="batch-table__cell batch-table__cell--text" role="columnheader">
                    {t('batch.colState')}
                  </span>
                  <span class="batch-table__cell batch-table__cell--text" role="columnheader">
                    {t('batch.colDocument')}
                  </span>
                  <span class="batch-table__cell batch-table__cell--text" role="columnheader">
                    {t('batch.usageModel')}
                  </span>
                  <span class="batch-table__cell batch-table__cell--num" role="columnheader">
                    {t('batch.colProgress')}
                  </span>
                  <span class="batch-table__cell batch-table__cell--num" role="columnheader">
                    {t('batch.colAttempts')}
                  </span>
                  <span class="batch-table__cell batch-table__cell--num" role="columnheader">
                    {t('batch.usageTokens')}
                  </span>
                  <span class="batch-table__cell batch-table__cell--num" role="columnheader">
                    {t('batch.usageCost')}
                  </span>
                </div>
                {#each tasks as task (task.taskId)}
                  {const usage = $derived(sumUsage(task.usage))}
                  {const models = $derived([...new Set(task.usage?.map((entry) => entry.model))])}
                  {const providers = $derived(usageProviders(task.usage))}
                  {const keptOriginal = $derived(
                    task.kind === 'ocr_correction' &&
                      task.state === 'succeeded' &&
                      task.outcome.startsWith('correction_rejected:')
                  )}
                  <div class="batch-table__row" role="row">
                    <span class="batch-table__cell batch-table__cell--text" role="cell">
                      <!-- The whole row used to be the disclosure button, which
                           a grid row carrying `role="row"` cannot also be. The
                           control lives in the first cell instead, with the
                           chevron next to the operation it opens — and only on
                           the units that have something under it to open. -->
                      {#if taskHasDetail(task)}
                        <button
                          type="button"
                          class="batch-table__open batch-tasks__trigger"
                          aria-expanded={expandedTaskId === task.taskId}
                          aria-label={t('batch.expandTask', {
                            kind: taskKindLabel(task.kind),
                            asset: task.assetId,
                          })}
                          onclick={() => toggleExpanded(detailId!, task.taskId)}
                        >
                          <ActionIcon
                            name={expandedTaskId === task.taskId ? 'chevron-down' : 'chevron-right'}
                            size={12}
                          />
                          <span>{taskKindLabel(task.kind)}</span>
                        </button>
                      {:else}
                        <span class="batch-tasks__plain">{taskKindLabel(task.kind)}</span>
                      {/if}
                    </span>
                    <!-- The message has no column of its own: it is empty on
                         every row that succeeded, which is nearly all of them.
                         It reaches the eye through the tooltip and the whole of
                         it through the chevron. -->
                    <span
                      class={[
                        'batch-table__cell batch-table__cell--text',
                        {
                          'batch-table__cell--alert': keptOriginal || Boolean(task.errorMessage),
                          'batch-tasks__state--running': task.state === 'running',
                          'batch-tasks__state--succeeded': task.state === 'succeeded',
                          'batch-tasks__state--failed': task.state === 'failed',
                        },
                      ]}
                      role="cell"
                      {@attach fromAction(tooltip, () => taskError(task) ?? undefined)}
                    >
                      {stateLabel(task.state)}
                      {#if keptOriginal}
                        <span class="batch-tasks__correction-warning">
                          {correctionWarning(task.outcome)}
                        </span>
                      {/if}
                    </span>
                    <span class="batch-table__cell batch-table__cell--text" role="cell">
                      {#if task.document}
                        {const document = $derived(task.document)}
                        {const label = $derived(
                          getAssetPathLabel(document.assetPath).trim() +
                            (document.pageNumber !== null ? ` · p. ${document.pageNumber}` : '')
                        )}
                        <button
                          type="button"
                          class="batch-tasks__link"
                          {@attach fromAction(tooltip, () => `${document.itemTitle} · ${label}`)}
                          onclick={() =>
                            navigation.navigate({
                              name: 'item',
                              collectionId: document.collectionId,
                              collectionName: document.collectionName,
                              itemId: document.itemId,
                              itemTitle: document.itemTitle,
                              assetId: task.assetId,
                              assetLabel: label,
                            })}
                        >
                          {label}
                        </button>
                      {:else}
                        <span class="batch-tasks__missing">—</span>
                      {/if}
                    </span>
                    <span
                      class="batch-table__cell batch-table__cell--text batch-tasks__model"
                      role="cell"
                    >
                      {#if models.length > 0}
                        {models.join(' · ')}
                        {#if providers.length > 0}
                          <span class="batch-tasks__providers">
                            {t('batch.usageProviders', { providers: providers.join(', ') })}
                          </span>
                        {/if}
                      {:else if task.plannedModel && (task.state === 'succeeded' || task.state === 'failed')}
                        {task.plannedModel}
                      {:else if task.plannedModel}
                        <span class="batch-tasks__planned">
                          {t('batch.usagePlannedModel', { model: task.plannedModel })}
                        </span>
                      {:else}
                        <span class="batch-tasks__missing">—</span>
                      {/if}
                    </span>
                    <span
                      class={[
                        'batch-table__cell batch-table__cell--num',
                        { 'batch-tasks__progress-text': task.kind === 'bibliography_sync' },
                      ]}
                      role="cell"
                      aria-label={task.kind === 'bibliography_sync'
                        ? bibliographyProgressLabel(task)
                        : undefined}
                    >
                      {#if task.kind === 'bibliography_sync'}
                        {bibliographyProgressLabel(task)}
                      {:else if task.progressTotal > 0}
                        {task.progressDone}/{task.progressTotal}
                      {:else}
                        —
                      {/if}
                    </span>
                    <span class="batch-table__cell batch-table__cell--num" role="cell">
                      {task.attemptCount}
                    </span>
                    <span class="batch-table__cell batch-table__cell--num" role="cell">
                      {task.usage?.length ? formatUsageTokens(usage.totalTokens) : '—'}
                    </span>
                    <span
                      class="batch-table__cell batch-table__cell--num batch-tasks__cost"
                      role="cell"
                    >
                      {task.usage?.length ? formatUsageCost(usage.costUsd) : '—'}
                    </span>
                  </div>
                  {#if expandedTaskId === task.taskId && expandedTask}
                    <!-- Its own row with one full-width cell, not a stowaway
                         inside the task's row: a row may hold cells and nothing
                         else. -->
                    <div class="batch-table__row batch-tasks__detail-row" role="row">
                      <div
                        class="batch-table__cell batch-tasks__detail"
                        role="cell"
                        aria-colspan={8}
                      >
                        {#if taskError(task)}
                          <p class="batch-tasks__detail-error">{taskError(task)}</p>
                        {/if}
                        {#if expandedTask.nextRetryAt}
                          <p>
                            {t('batch.nextRetry', { when: formatWhen(expandedTask.nextRetryAt) })}
                          </p>
                        {/if}
                        <p>
                          {t('batch.cycle', { n: expandedTask.retryCycle })} ·
                          {t('batch.checkpointCount', { count: expandedTask.checkpoints.length })}
                        </p>
                        {#if expandedTask.sharedWithBatches.length > 1}
                          <p>
                            {t('batch.sharedWith', {
                              ids: expandedTask.sharedWithBatches.join(', '),
                            })}
                          </p>
                        {/if}
                        <ol>
                          {#each expandedTask.attempts as attempt (attempt.attemptNumber)}
                            {const took = $derived(
                              formatDuration(attempt.startedAt, attempt.finishedAt)
                            )}
                            <li>
                              #{attempt.attemptNumber} · {attemptOutcomeLabel(attempt.outcome)}{took
                                ? ` · ${took}`
                                : ''}{attempt.errorCode
                                ? ` · ${attempt.errorCode}`
                                : ''}{attempt.errorMessage ? ` · ${attempt.errorMessage}` : ''}
                            </li>
                          {/each}
                        </ol>
                        {#if task.state === 'failed'}
                          <div class="batch-tasks__detail-actions">
                            <Button
                              variant="secondary"
                              size="sm"
                              disabled={retryingTaskId === task.taskId}
                              onclick={() => handleRetryTask(detailId!, task.taskId)}
                            >
                              {t('batch.retry')}
                            </Button>
                          </div>
                        {/if}
                      </div>
                    </div>
                  {/if}
                {/each}
              </div>
            </div>
          </div>
        {/if}

        {const from = $derived((tasksPage - 1) * TASKS_PER_PAGE + 1)}
        {const to = $derived(Math.min(tasksPage * TASKS_PER_PAGE, taskTotal))}
        <nav class="batch-pager" aria-label={t('batch.pagination')}>
          <span class="batch-pager__range">
            {t('batch.pageRange', { from, to, total: taskTotal })}
          </span>
          <div class="batch-pager__controls">
            <button
              type="button"
              class="batch-pager__step"
              disabled={tasksPage === 1 || tasksLoading}
              aria-label={t('batch.firstPage')}
              {@attach fromAction(tooltip, () => t('batch.firstPage'))}
              onclick={() => goToPage(1)}
            >
              <ActionIcon name="chevrons-left" size={14} />
            </button>
            <button
              type="button"
              class="batch-pager__step"
              disabled={tasksPage === 1 || tasksLoading}
              aria-label={t('batch.prevPage')}
              {@attach fromAction(tooltip, () => t('batch.prevPage'))}
              onclick={() => goToPage(tasksPage - 1)}
            >
              <ActionIcon name="chevron-left" size={14} />
            </button>
            <PageJump
              page={tasksPage}
              total={pageCount}
              label={t('paginator.pageInput')}
              disabled={tasksLoading}
              onNavigate={goToPage}
            />
            <button
              type="button"
              class="batch-pager__step"
              disabled={tasksPage === pageCount || tasksLoading}
              aria-label={t('batch.nextPage')}
              {@attach fromAction(tooltip, () => t('batch.nextPage'))}
              onclick={() => goToPage(tasksPage + 1)}
            >
              <ActionIcon name="chevron-right" size={14} />
            </button>
            <button
              type="button"
              class="batch-pager__step"
              disabled={tasksPage === pageCount || tasksLoading}
              aria-label={t('batch.lastPage')}
              {@attach fromAction(tooltip, () => t('batch.lastPage'))}
              onclick={() => goToPage(pageCount)}
            >
              <ActionIcon name="chevrons-right" size={14} />
            </button>
          </div>
        </nav>
      {/if}
    </Card>
  {:else}
    <Card padding="sm">
      <h3 class="batch-tab__panel-title">{t('batch.newBatch')}</h3>
      {#if collectionsLoading}
        <p role="status">{t('batch.preparing')}</p>
      {:else}
        <!-- A <fieldset> renders its <legend> OUTSIDE the flex formatting
             context it establishes, so no `gap` and no `align-items` ever
             reached it: that is what let the legend sit on top of the row it
             was supposed to head. `role="group"` + `aria-labelledby` names the
             group exactly as a legend does, and the label becomes an ordinary
             flex item that the row can actually lay out. -->
        <div class="batch-field" role="group" aria-labelledby="batch-collections-label">
          <div class="batch-field__head">
            <span class="batch-field__legend" id="batch-collections-label">
              {t('batch.collections')}
            </span>
            <Checkbox size="sm" checked={allSelected} onchange={toggleSelectAll}>
              <span class="batch-field__select-all">
                {t('batch.selectAll')} · {t(
                  selectedCount === 1 ? 'batch.selectedCount.one' : 'batch.selectedCount',
                  {
                    count: selectedCount,
                  }
                )}
              </span>
            </Checkbox>
          </div>
          <div class="batch-field__scope-list">
            {#each collections as collection (collection.id)}
              <div class="batch-field__scope">
                <Checkbox
                  variant="card"
                  checked={Boolean(selected[collection.id])}
                  onchange={() => toggleCollection(collection.id)}
                >
                  <span class="batch-field__scope-row">
                    <span
                      class="batch-field__scope-name"
                      {@attach fromAction(tooltip, () => collection.name)}
                    >
                      {collection.name}
                    </span>
                    <span class="batch-field__count">{collection.items}</span>
                  </span>
                </Checkbox>
              </div>
            {/each}
          </div>
        </div>
        <BatchFlowPicker steps={flowSteps} onapply={applyFlow} />
        <div class="batch-ops" role="group" aria-labelledby="batch-ops-label">
          <span class="batch-field__legend" id="batch-ops-label">{t('batch.operations')}</span>
          <span
            class="batch-ops__hinted"
            {@attach fromAction(tooltip, () => t('batch.opPreprocessHint'))}
          >
            <Checkbox variant="card" size="sm" bind:checked={runPreprocess}>
              {t('batch.opPreprocess')}
            </Checkbox>
          </span>
          <Checkbox variant="card" size="sm" bind:checked={runOcr}>{t('batch.opOcr')}</Checkbox>
          <span
            class="batch-ops__hinted batch-ops__ocr-choice"
            {@attach fromAction(tooltip, () =>
              t(LOCAL_ML ? 'batch.ocrChoiceHint' : 'batch.ocrChoiceHintLite')
            )}
          >
            <RadioGroup
              label={t('batch.ocrChoice')}
              hideLabel
              columnMin="4.5rem"
              value={ocrChoice}
              disabled={!runOcr}
              onchange={(value) => (chosenOcr = value === 'ocrl' ? 'ocrl' : 'ocrh')}
            >
              <RadioCard value="ocrl" label={ocrLabel('ocrl')} disabled={!runOcr} />
              <RadioCard value="ocrh" label={ocrLabel('ocrh')} disabled={!runOcr} />
            </RadioGroup>
          </span>
          <span
            class="batch-ops__hinted"
            {@attach fromAction(tooltip, () => t('batch.opOcrIncludeNativeHint'))}
          >
            <Checkbox variant="card" size="sm" bind:checked={ocrIncludeNative} disabled={!runOcr}>
              {t('batch.opOcrIncludeNative')}
            </Checkbox>
          </span>
          <!-- The hint used to be a paragraph under the row, which is the one
               place a single-line control strip cannot afford. The tooltip
               action also wires `aria-describedby`, so the sentence still
               reaches a screen reader off the checkbox it explains. -->
          <span
            class="batch-ops__hinted"
            {@attach fromAction(tooltip, () => t('batch.opEmbeddingsHint'))}
          >
            <Checkbox variant="card" size="sm" bind:checked={runEmbeddings}>
              {t('batch.opEmbeddings')}
            </Checkbox>
          </span>
          <span class="batch-ops__hinted" {@attach fromAction(tooltip, () => t('batch.opNerHint'))}>
            <Checkbox variant="card" size="sm" bind:checked={runNer}>{t('batch.opNer')}</Checkbox>
          </span>
          <span
            class="batch-ops__hinted"
            {@attach fromAction(tooltip, () => t('batch.opTriplesHint'))}
          >
            <Checkbox variant="card" size="sm" bind:checked={runTriples}>
              {t('batch.opTriples')}
            </Checkbox>
          </span>
          <span
            class="batch-ops__hinted"
            {@attach fromAction(tooltip, () => t('batch.opOcrCorrectionHint'))}
          >
            <Checkbox variant="card" size="sm" bind:checked={runOcrCorrection}>
              {t('batch.opOcrCorrection')}
            </Checkbox>
          </span>
          <span
            class="batch-ops__hinted"
            {@attach fromAction(tooltip, () => t('batch.opSummaryHint'))}
          >
            <Checkbox variant="card" size="sm" bind:checked={runSummary}>
              {t('batch.opSummary')}
            </Checkbox>
          </span>
          <!-- The span carries the tooltip: a disabled button gets no pointer events. -->
          <span
            class="batch-ops__hinted batch-ops__action-slot"
            {@attach fromAction(tooltip, () =>
              missingOpenrouterKey ? openrouterKeyMessage : undefined
            )}
          >
            <Button
              class="batch-ops__action"
              variant="primary"
              size="sm"
              disabled={selectedCount === 0 ||
                (!runPreprocess &&
                  !runOcr &&
                  !runEmbeddings &&
                  !runNer &&
                  !runTriples &&
                  !runOcrCorrection &&
                  !runSummary &&
                  !schemaId) ||
                missingOpenrouterKey ||
                analyzing ||
                ocrlChecking}
              onclick={handleAnalyze}
            >
              {t('batch.analyze')}
            </Button>
          </span>
        </div>
        {#if slowLocalOcrh}
          <p class="surface-message" role="status">{t('batch.ocrhCpuNotice')}</p>
        {/if}
        <BatchSchemaPanel
          bind:schemaId
          collectionIds={Object.keys(selected)}
          blockedReason={trialEngine === 'remote' &&
          schemaOnOpenrouter &&
          openrouterKey !== 'usable'
            ? openrouterKeyMessage
            : ''}
          engineNotice={trialNotice}
          onprovider={(provider) => (flowProviders = { ...flowProviders, schema: provider })}
        />
        {#if draft && draftId}
          <div class="batch-tab__draft">
            {#if draft.planningDone}
              <p>{draftPlanSummary(draft.membersByClassification)}</p>
            {:else}
              <p>{t('batch.preparing')} {draft.membersClassified}/{draft.membersTotal}</p>
            {/if}
            {#if planningWaits(draft)}
              <p class="surface-message" role="status">{t('batch.planWaitsOcr')}</p>
            {/if}
            {#if draftOcr}
              <p>{t(draftOcr === 'ocrl' ? 'batch.draftOcrl' : 'batch.draftOcrh')}</p>
            {/if}
            {#if draft.planningDone && draft.operations.some((op) => op.startsWith('schema:'))}
              {const count = $derived(
                draft.tasksByKind.find((kind) => kind.name === 'schema_extract')?.count ?? 0
              )}
              <p>
                {count === 1 ? t('batch.schemaCount.one') : t('batch.schemaCount', { count })}
                {#if !LOCAL_ML && count > 0 && schemaOnOpenrouter}{t(
                    'batch.extractionPaidNotice'
                  )}{/if}
              </p>
            {/if}
            {#each extractionCounts as extraction (extraction.kind)}
              {#if draft.planningDone && draft.operations.includes(extraction.kind)}
                {const count = $derived(
                  draft.tasksByKind.find((kind) => kind.name === extraction.kind)?.count ?? 0
                )}
                <p>
                  {count === 1 ? t(extraction.one) : t(extraction.label, { count })}
                  {#if paidOnOpenrouter(extraction.kind) && count > 0}
                    {t(
                      LOCAL_ML && extraction.kind === 'ner'
                        ? 'batch.nerLocalFirstNotice'
                        : 'batch.extractionPaidNotice'
                    )}
                  {/if}
                </p>
              {/if}
            {/each}
            <div class="batch-tab__actions">
              <Button variant="secondary" size="sm" onclick={handleDiscardDraft}>
                {t('batch.discard')}
              </Button>
              <Button
                variant="primary"
                size="sm"
                disabled={starting || ocrlChecking || !draft.planningDone || draftIsEmpty(draft)}
                onclick={handleStart}
              >
                {t('batch.start')}
              </Button>
            </div>
          </div>
        {/if}
      {/if}
    </Card>

    <div class="batch-tab__panels">
      <Card padding="sm">
        <h3 class="batch-tab__panel-title">{t('batch.active')}</h3>
        {#if activeBatches?.length === 0}
          <p class="batch-tab__empty">{t('batch.noWork')}</p>
        {:else if activeBatches}
          <ul class="batch-tab__batches">
            {#each activeBatches as batch (batch.id)}
              {const summary = $derived(batch)}
              <li class="batch-tab__batch">
                <button
                  type="button"
                  class="batch-tab__batch-row"
                  onclick={() => openDetail(batch.id)}
                >
                  <span class="batch-tab__batch-id" {@attach fromAction(tooltip, () => summary.id)}>
                    {summary.id}
                  </span>
                  <span class="batch-tab__batch-state">{batchStateLabel(summary.state)}</span>
                  <span class="batch-tab__counts">
                    <span
                      class="batch-tab__count"
                      {@attach fromAction(tooltip, () => t('batch.stateSucceeded'))}
                    >
                      {summary.succeededUnits}
                      <ActionIcon name="circle-check" size={12} /><span class="sr-only">
                        {t('batch.stateSucceeded')}
                      </span>
                    </span>
                    <span aria-hidden="true">·</span>
                    <span
                      class="batch-tab__count"
                      {@attach fromAction(tooltip, () => t('batch.stateFailed'))}
                    >
                      {summary.failedUnits}
                      <ActionIcon name="circle-x" size={12} /><span class="sr-only">
                        {t('batch.stateFailed')}
                      </span>
                    </span>
                    <span aria-hidden="true">·</span>
                    <span
                      class="batch-tab__count"
                      {@attach fromAction(tooltip, () => t('batch.stateRunning'))}
                    >
                      {summary.activeUnits}
                      <ActionIcon name="loader" size={12} /><span class="sr-only">
                        {t('batch.stateRunning')}
                      </span>
                    </span>
                  </span>
                </button>
                <div class="batch-tab__batch-actions">
                  {#if canPause(batch.state)}
                    <Button
                      variant="secondary"
                      size="sm"
                      disabled={busyBatchId === batch.id}
                      onclick={() => handleControl(batch, 'pause')}
                      aria-label={t('batch.pause')}
                    >
                      <ActionIcon name="pause" size={16} />
                    </Button>
                  {:else if canResume(batch.state)}
                    <Button
                      variant="secondary"
                      size="sm"
                      disabled={busyBatchId === batch.id}
                      onclick={() => handleControl(batch, 'resume')}
                      aria-label={t('batch.resume')}
                    >
                      <ActionIcon name="play" size={16} />
                    </Button>
                  {/if}
                  {#if canCancel(batch.state)}
                    <Button
                      variant="secondary"
                      size="sm"
                      disabled={busyBatchId === batch.id}
                      onclick={() => handleControl(batch, 'cancel')}
                      aria-label={t('batch.cancel')}
                    >
                      <ActionIcon name="close" size={16} />
                    </Button>
                  {/if}
                </div>
              </li>
            {/each}
          </ul>
        {/if}
      </Card>

      <Card padding="sm">
        <h3 class="batch-tab__panel-title">{t('batch.history')}</h3>
        {#if historyBatches?.length === 0}
          <p class="batch-tab__empty">{t('batch.noWork')}</p>
        {:else if historyBatches}
          <!-- Every number here used to be a clause in a sentence ("4 ✓ · 1 ✗"),
               which is unscannable down a column: a table lets the eye compare
               row to row instead of re-reading each line.

               Built from ARIA roles rather than <table>, because an {#each}
               inside a real one compiles to a template whose root is a bare
               <tr>, and the test environment's parser drops a row with no
               table around it — the fragment comes back empty and the block
               throws on mount. The roles give assistive tech the same table;
               the grid gives the columns something <table> cannot: one
               declaration that every row, header included, shares. -->
          <div class="batch-table__scroll">
            <div
              class="batch-table batch-table--history"
              role="table"
              aria-label={t('batch.historyTable')}
            >
              <div class="batch-table__row batch-table__row--head" role="row">
                <span class="batch-table__cell batch-table__cell--id" role="columnheader">
                  {t('batch.colBatch')}
                </span>
                <span class="batch-table__cell batch-table__cell--text" role="columnheader">
                  {t('batch.colState')}
                </span>
                <span class="batch-table__cell batch-table__cell--text" role="columnheader">
                  {t('batch.colDate')}
                </span>
                <span
                  class="batch-table__cell batch-table__cell--flag"
                  role="columnheader"
                  {@attach fromAction(tooltip, () => t('batch.opOcr'))}
                >
                  {t('batch.colOcrShort')}
                </span>
                <span
                  class="batch-table__cell batch-table__cell--flag"
                  role="columnheader"
                  {@attach fromAction(tooltip, () => t('batch.opEmbeddings'))}
                >
                  {t('batch.colEmbeddingsShort')}
                </span>
                <span class="batch-table__cell batch-table__cell--num" role="columnheader">
                  {t('batch.colTotal')}
                </span>
                <span class="batch-table__cell batch-table__cell--num" role="columnheader">
                  {t('batch.colErrors')}
                </span>
              </div>
              {#each historyBatches as batch (batch.id)}
                {const ocr = $derived(namedOcr(batch.operations))}
                <div class="batch-table__row" role="row">
                  <span class="batch-table__cell batch-table__cell--id" role="cell">
                    <button
                      type="button"
                      class="batch-table__open"
                      {@attach fromAction(tooltip, () => batch.id)}
                      onclick={() => openDetail(batch.id)}
                    >
                      {batch.id}
                    </button>
                  </span>
                  <span
                    class="batch-table__cell batch-table__cell--text"
                    role="cell"
                    {@attach fromAction(tooltip, () => batchStateLabel(batch.state))}
                  >
                    {batchStateLabel(batch.state)}
                  </span>
                  <span class="batch-table__cell batch-table__cell--text" role="cell">
                    {formatDay(batch.createdAt)}
                  </span>
                  <span class="batch-table__cell batch-table__cell--flag" role="cell">
                    {#if ocr}
                      {ocrLabel(ocr)}
                    {:else if batch.operations.includes('ocr')}
                      <ActionIcon name="check" size={12} />
                      <span class="sr-only">{t('batch.opIncluded')}</span>
                    {:else}
                      <span aria-hidden="true">—</span>
                      <span class="sr-only">{t('batch.opNotIncluded')}</span>
                    {/if}
                  </span>
                  <span class="batch-table__cell batch-table__cell--flag" role="cell">
                    {#if batch.operations.includes('embeddings')}
                      <ActionIcon name="check" size={12} />
                      <span class="sr-only">{t('batch.opIncluded')}</span>
                    {:else}
                      <span aria-hidden="true">—</span>
                      <span class="sr-only">{t('batch.opNotIncluded')}</span>
                    {/if}
                  </span>
                  <span class="batch-table__cell batch-table__cell--num" role="cell">
                    {unitTotal(batch)}
                  </span>
                  <span
                    class={[
                      'batch-table__cell batch-table__cell--num',
                      { 'batch-table__cell--alert': batch.failedUnits > 0 },
                    ]}
                    role="cell"
                  >
                    {batch.failedUnits}
                  </span>
                </div>
              {/each}
            </div>
          </div>
          {#if historyCursor}
            <Button
              variant="secondary"
              size="sm"
              disabled={historyLoading}
              onclick={loadMoreHistory}
            >
              {t('batch.loadMore')}
            </Button>
          {/if}
        {/if}
      </Card>
    </div>
  {/if}

  {#if ocrlConsent}
    {const size = $derived(ocrlPackageSize(ocrlConsent.bytes))}
    <ConfirmDialog
      title={t('batch.ocrlConsentTitle')}
      message={t('batch.ocrlConsentMessage', { size })}
      cancelLabel={t('collections.cancel')}
      confirmLabel={`${t('deps.models.install')} (${size})`}
      confirming={ocrlDownloading}
      cancelDisabled={ocrlDownloading}
      error={ocrlError}
      oncancel={declineOcrlConsent}
      onconfirm={acceptOcrlConsent}
    >
      {#if ocrlDownloading}
        <p role="status">{t('settings.glmOcrLocal.downloading')}</p>
      {/if}
    </ConfirmDialog>
  {/if}

  {#if orientationConsent}
    {const size = $derived(
      `${formatNumber(orientationConsent.bytes / 1_048_576, {
        maximumFractionDigits: 1,
      })} MiB`
    )}
    <ConfirmDialog
      title={t('item.preprocess.consentTitle')}
      message={t('item.preprocess.consentMessage', { size })}
      cancelLabel={t('item.preprocess.consentSkip')}
      confirmLabel={`${t('deps.models.install')} (${size})`}
      confirming={orientationDownloading}
      cancelDisabled={orientationDownloading}
      error={orientationError}
      oncancel={declineOrientationConsent}
      onconfirm={acceptOrientationConsent}
    >
      {#if orientationDownloadPct !== null}
        <p>{t('item.preprocess.downloading', { percent: orientationDownloadPct })}</p>
      {/if}
    </ConfirmDialog>
  {/if}

  {#if cancelTarget}
    <ConfirmDialog
      title={t('batch.confirmCancelTitle')}
      titleId="batch-cancel-title"
      message={t('batch.confirmCancelMessage')}
      cancelLabel={t('settings.discardCancel')}
      confirmLabel={t('batch.confirmCancel')}
      variant="destructive"
      oncancel={() => (cancelTarget = null)}
      onconfirm={handleConfirmCancel}
    />
  {/if}
</section>

<style>
  .batch-tab {
    display: flex;
    flex-direction: column;
    gap: var(--space-4);
  }

  /* The two panels below the composer share the row 50/50 and drop to one
     column when the row is too narrow for both. `auto-fit` + `minmax` measures
     the GRID's own box, which is the only measurement that is right here: the
     tab sits beside the Configuración sidebar, so the viewport width a media
     query would read is not the width these panels get.
     `min(100%, 320px)` keeps the floor from exceeding the track in the
     one-column case, which is what would otherwise force an overflow.
     `align-items: start` is what stops an empty "Sin trabajo pendiente" panel
     from being stretched to the height of a long history. */
  .batch-tab__panels {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(min(100%, 320px), 1fr));
    gap: var(--space-4);
    align-items: start;
  }

  .batch-tab__panel-title {
    margin: 0;
  }

  .batch-tab__empty {
    margin: 0;
    color: var(--color-text-secondary);
  }

  .batch-field {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
  }

  /* Label and "seleccionar todas" share one line instead of stacking: two
     rows of chrome above a picker is most of the empty space this panel had. */
  .batch-field__head {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-2);
  }

  .batch-field__legend {
    padding: 0;
    color: var(--color-text-secondary);
    font-weight: var(--font-weight-medium);
  }

  .batch-field__select-all {
    color: var(--color-text-secondary);
  }

  /* Operaciones is one strip: label, both toggles, and the action. The action
     takes the leftover space as a start margin, so it sits hard right on a
     full-width row and still lands at the END of whatever line it wraps onto —
     an absolute or floated right would have been the thing that overlaps. */
  .batch-ops {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-2);
    padding-top: var(--space-2);
    border-top: 1px solid var(--border-subtle);
  }

  /* The push to the right belongs to the wrapper now: the button sits inside it. */
  .batch-ops__action-slot {
    margin-inline-start: auto;
  }

  /* The tooltip action measures its own element, so the wrapper has to be a
     real box — `display: contents` would give it a zero rect to anchor to. */
  .batch-ops__hinted {
    display: inline-flex;
    min-width: 0;
  }

  /* The group's columns fit its own box, so the box needs a width: without one
     the two options would stack and make the strip two rows tall. */
  .batch-ops__ocr-choice {
    inline-size: 11rem;
  }

  .batch-ops__ocr-choice :global(.radio-group) {
    flex: 1;
  }

  /* The collection picker is the Colecciones grid in miniature: the same 260px
     track floor that page uses, and the card inside it is what gets tighter,
     since the only job here is ticking boxes.

     260 rather than a smaller floor because of what it yields, not by analogy:
     across the Lotes panel it steps 6 / 5 / 4 / 2 / 1 cards per row as the
     window narrows. A 220 floor packs eight into a wide window, which is denser
     than a picker wants.

     `auto-fit` + `minmax` measures the grid's OWN box, so the cards already
     reflow to whatever width the panel has — a container query would only
     restate what the track function is doing. */
  /* Four and a half cards tall, so a cut row always shows there is more to
     scroll. A fixed pixel box could end exactly on a row boundary, since the
     card height follows the font. A card is one line of text (1lh, the card
     inherits this font) plus the checkbox's vertical padding and border; the
     box adds four gaps, its own padding and border (border-box). */
  .batch-field__scope-list {
    --scope-card-height: calc(1lh + 2 * var(--space-2) + 2px);
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(260px, 1fr));
    gap: var(--space-2);
    max-height: calc(4.5 * var(--scope-card-height) + 6 * var(--space-2) + 2px);
    overflow-y: auto;
    padding: var(--space-2);
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-input);
    background: var(--surface-input);
  }

  /* The card is Checkbox variant="card": its <label> is the click target,
     toggles on Space and draws the one focus ring, and the variant owns the
     lift off this sunken list and the firmer checked border. The div around
     it is only a grid item the view owns, so a long collection name shrinks
     into its ellipsis instead of widening the track. */
  .batch-field__scope {
    min-width: 0;
  }

  .batch-field__scope-row {
    display: flex;
    align-items: baseline;
    gap: var(--space-2);
    min-width: 0;
  }

  /* The name takes the slack and gives it back as an ellipsis, so a long
     collection can never widen its own card or push the count off the edge. */
  .batch-field__scope-name {
    flex: 1 1 auto;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-weight: var(--font-weight-medium);
  }

  .batch-field__count {
    flex: none;
    color: var(--color-text-muted);
    font-size: var(--font-size-xs);
    font-variant-numeric: tabular-nums;
  }

  .batch-tab__progress {
    height: var(--space-1);
    border-radius: var(--radius-full);
    background: var(--surface-input);
    border: 1px solid var(--border-subtle);
    overflow: hidden;
  }

  /* Progress reads by fill, not by hue: the palette stays monochrome. */
  .batch-tab__progress-bar {
    height: 100%;
    background: color-mix(in srgb, var(--color-text-primary) 45%, transparent);
    transition: width var(--transition-smooth);
  }

  .batch-tab__batches {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
  }

  .batch-tab__batch-row {
    display: flex;
    gap: var(--space-3);
    align-items: baseline;
    width: 100%;
    text-align: start;
    background: none;
    border: 1px solid transparent;
    border-radius: var(--radius-control);
    color: inherit;
    cursor: pointer;
    padding: var(--space-2) var(--space-3);
    transition: background-color var(--transition-base);
  }

  .batch-tab__batch {
    display: flex;
    align-items: center;
    gap: var(--space-2);
  }

  /* Three tracks, not a baseline flex row: a grid is what keeps the state and
     the counts in the same place down the list however long an id is. */
  .batch-tab__batch-row {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto auto;
    gap: var(--space-2);
    align-items: center;
    padding: var(--space-1) var(--space-2);
  }

  .batch-tab__batch-id {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .batch-tab__batch-state {
    color: var(--color-text-secondary);
    font-size: var(--font-size-xs);
    white-space: nowrap;
  }

  .batch-tab__batch-row:hover {
    background: var(--state-hover-row);
  }

  .batch-tab__batch-row:focus-visible {
    outline: none;
    box-shadow: var(--focus-ring);
  }

  /* The counts sit in a baseline-aligned row, so each one is its own
     inline-flex box: the icon centres against its own number rather than
     dropping to the row's baseline. */
  .batch-tab__counts,
  .batch-tab__count {
    display: inline-flex;
    align-items: center;
    gap: var(--space-1);
  }

  /* ActionIcon is aria-hidden by contract, so the glyph it replaced ('✓', '✗')
     took its meaning with it. This puts that meaning back as text the row's
     accessible name picks up. */
  .sr-only {
    position: absolute;
    width: 1px;
    height: 1px;
    padding: 0;
    margin: -1px;
    overflow: hidden;
    clip: rect(0, 0, 0, 0);
    clip-path: inset(50%);
    white-space: nowrap;
    border: 0;
  }

  .batch-tab__detail-actions,
  .batch-tab__batch-actions,
  .batch-tab__actions,
  .batch-tab__recovery-actions {
    display: flex;
    gap: var(--space-2);
    flex-wrap: wrap;
  }

  .batch-tab__batch-actions {
    flex: none;
  }

  .batch-tab__actions {
    justify-content: flex-end;
  }

  /* Below its min-width the table scrolls sideways inside the panel rather
     than widening it — a grid track that grows is what breaks the 50/50. */
  .batch-table__scroll {
    overflow-x: auto;
  }

  .batch-table {
    font-size: var(--font-size-xs);
    font-variant-numeric: tabular-nums;
  }

  /* One flexible column takes the slack and gives it back as an ellipsis; the
     rest are sized so the numbers line up down the panel. Each row repeats the
     track list rather than the rows sharing one grid through
     `display: contents`, which drops a role-bearing element out of the
     accessibility tree in browsers that still carry that bug. */
  .batch-table__row {
    display: grid;
    align-items: center;
    gap: var(--space-2);
  }

  /* Wide enough for every track and gap below, so a narrow pane scrolls the
     table instead of squeezing the batch id out of sight. */
  .batch-table--history {
    min-width: 42rem;
  }

  .batch-table--history .batch-table__row {
    grid-template-columns: minmax(8rem, 1fr) 10.5rem 6.5rem 3.25rem 2.75rem 3.5rem 3.5rem;
  }

  .batch-tasks {
    container-type: inline-size;
  }

  .batch-tasks__scroll-hint {
    display: none;
    margin: 0 0 var(--space-1);
    color: var(--color-text-secondary);
    font-size: var(--font-size-xs);
  }

  @container (width < 56rem) {
    .batch-tasks__scroll-hint {
      display: block;
    }
  }

  .batch-tasks .batch-table__scroll:focus-visible {
    outline: none;
    box-shadow: var(--focus-ring);
  }

  /* One table for comparison. Narrow panels scroll rather than hide columns. */
  .batch-table--tasks {
    min-width: 57rem;
  }

  .batch-table--tasks .batch-table__row {
    grid-template-columns:
      minmax(7.5rem, 1fr) minmax(5.5rem, 0.65fr) minmax(9rem, 1.5fr)
      minmax(8rem, 1.2fr) 6.5rem 4.75rem 5.75rem 6.5rem;
  }

  .batch-tasks__link {
    display: block;
    max-width: 100%;
    padding: 0;
    border: 0;
    background: none;
    color: var(--color-text-primary);
    font: inherit;
    text-align: left;
    text-decoration: underline;
    cursor: pointer;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .batch-tasks__missing {
    color: var(--color-text-muted);
  }

  .batch-table--tasks .batch-tasks__detail-row {
    grid-template-columns: minmax(0, 1fr);
  }

  .batch-table__cell {
    padding: var(--space-1) var(--space-2);
    min-width: 0;
    white-space: nowrap;
  }

  .batch-table__row--head .batch-table__cell {
    color: var(--color-text-muted);
    font-weight: var(--font-weight-medium);
  }

  /* One hairline under the header and between rows, nothing around the whole
     thing: the Card already draws the box, so a full border would be a second
     frame inside the first. */
  .batch-table__row--head {
    border-bottom: 1px solid var(--border-subtle);
  }

  .batch-table__row + .batch-table__row:not(.batch-table__row--head) {
    border-top: 1px solid color-mix(in srgb, var(--border-subtle) 55%, transparent);
  }

  .batch-table__row:not(.batch-table__row--head):hover {
    background: var(--surface-toolbar);
  }

  .batch-table__cell--id,
  .batch-table__cell--text {
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .batch-table__cell--text {
    color: var(--color-text-secondary);
  }

  .batch-table__cell--flag {
    text-align: center;
    color: var(--color-text-muted);
  }

  .batch-table__cell--flag :global(svg) {
    vertical-align: middle;
  }

  .batch-table__cell--num {
    text-align: end;
  }

  /* Fixed-width column (it fits "< 0,000001"); tabular figures keep the
     digits of every row on the same columns. */
  .batch-tasks__cost {
    font-variant-numeric: tabular-nums;
  }

  .batch-table__cell--alert {
    color: var(--color-text-primary);
    font-weight: var(--font-weight-medium);
  }

  .batch-tasks__model,
  .batch-tasks__progress-text {
    white-space: normal;
    overflow-wrap: anywhere;
  }

  .batch-tasks__providers {
    display: block;
    font-size: var(--font-size-xs);
    color: var(--color-text-muted);
  }

  .batch-tasks__planned,
  .batch-tasks__correction-warning {
    color: var(--color-warning);
  }

  .batch-tasks__state--running {
    color: var(--color-info);
  }

  .batch-tasks__state--succeeded {
    color: var(--color-success);
  }

  .batch-tasks__state--failed {
    color: var(--color-danger);
  }

  .batch-tasks__correction-warning {
    display: block;
    white-space: normal;
  }

  .batch-table__open {
    display: block;
    width: 100%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    text-align: start;
    padding: 0;
    background: none;
    border: 0;
    border-radius: var(--radius-control);
    color: inherit;
    font: inherit;
    cursor: pointer;
  }

  .batch-table__open:hover {
    text-decoration: underline;
  }

  .batch-table__open:focus-visible {
    outline: none;
    box-shadow: var(--focus-ring);
  }

  .batch-tasks__trigger {
    display: inline-flex;
    align-items: center;
    gap: var(--space-1);
  }

  .batch-tasks__trigger :global(svg) {
    flex: none;
    color: var(--color-text-muted);
  }

  .batch-tasks__trigger > span {
    overflow: hidden;
    text-overflow: ellipsis;
  }

  /* Indented by exactly the chevron it does not have, so the operation names
     line up down the column whether or not a row can be opened. */
  .batch-tasks__plain {
    display: block;
    padding-inline-start: calc(var(--space-3) + var(--space-1));
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .batch-tasks__detail {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
    padding: var(--space-2) var(--space-3);
    color: var(--color-text-secondary);
    white-space: normal;
  }

  .batch-tasks__detail p {
    margin: 0;
  }

  .batch-tasks__detail ol {
    margin: 0;
    padding-inline-start: var(--space-4);
  }

  .batch-tasks__detail-error {
    color: var(--color-text-primary);
  }

  .batch-tasks__detail-actions {
    display: flex;
    padding-top: var(--space-1);
  }

  .batch-pager {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-2);
    font-size: var(--font-size-xs);
    color: var(--color-text-secondary);
  }

  .batch-pager__range {
    font-variant-numeric: tabular-nums;
  }

  /* An auto start margin, so the controls sit hard right on a full line and
     still land at the end of whichever line they wrap onto. */
  .batch-pager__controls {
    display: flex;
    align-items: center;
    gap: 2px;
    margin-inline-start: auto;
  }

  .batch-pager__step {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    min-width: var(--control-height-sm);
    height: var(--control-height-sm);
    padding: 0 var(--space-1);
    border: 1px solid transparent;
    border-radius: var(--radius-control);
    background: none;
    color: var(--color-text-secondary);
    font: inherit;
    font-variant-numeric: tabular-nums;
    cursor: pointer;
    transition:
      background-color var(--transition-base),
      border-color var(--transition-base),
      color var(--transition-base);
  }

  .batch-pager__step:hover:not(:disabled) {
    background: var(--surface-toolbar);
    color: var(--color-text-primary);
  }

  .batch-pager__step:focus-visible {
    outline: none;
    box-shadow: var(--focus-ring);
  }

  .batch-pager__step:disabled {
    opacity: var(--opacity-disabled);
    cursor: not-allowed;
  }

  /* Header, subject and controls on one line; the subject is what shrinks. */
  .batch-detail__title {
    display: flex;
    align-items: baseline;
    gap: var(--space-2);
    min-width: 0;
  }

  .batch-detail__subject {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--color-text-secondary);
    font-size: var(--font-size-sm);
  }

  .batch-stats {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: var(--space-2) var(--space-4);
    color: var(--color-text-secondary);
    font-size: var(--font-size-xs);
  }

  .batch-stats__item {
    display: inline-flex;
    align-items: baseline;
    gap: var(--space-1);
  }

  .batch-stats__item b {
    color: var(--color-text-primary);
    font-size: var(--font-size-sm);
    font-weight: var(--font-weight-medium);
    font-variant-numeric: tabular-nums;
  }

  .batch-toolbar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-2);
    font-size: var(--font-size-xs);
    color: var(--color-text-secondary);
  }

  .batch-toolbar__count {
    margin-inline-start: auto;
    color: var(--color-text-muted);
    font-variant-numeric: tabular-nums;
  }

  .batch-tab__detail-head {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-2) var(--space-3);
    align-items: center;
    justify-content: space-between;
  }

  .batch-tab__draft {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
    padding-top: var(--space-3);
    border-top: 1px solid var(--border-subtle);
  }

  @media (prefers-reduced-motion: reduce) {
    .batch-tab__progress-bar,
    .batch-pager__step,
    .batch-tab__batch-row {
      transition: none;
    }
  }
</style>
