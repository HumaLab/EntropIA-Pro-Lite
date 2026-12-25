/**
 * Typed client and global snapshot store for the durable batch queue.
 *
 * The backend owns all queue state (SQLite); this module only reads
 * snapshots and sends control intents. `processing:changed` events are
 * invalidation hints — after every event (and on a bounded poll while work
 * is active) the store re-reads the snapshot, reconciles by batch revision,
 * and drops stale responses. Losing events therefore degrades to polling,
 * never to a wrong progress bar.
 */

import { invoke } from '@tauri-apps/api/core'
import { t } from './i18n'
import { listen, type UnlistenFn } from '@tauri-apps/api/event'
import { getProcessingInitState, type ProcessingInitSummary } from './db'

// ── DTOs (mirror the serde camelCase contracts in processing/commands.rs) ──

export interface BatchPrepareResponse {
  batchId: string
  created: boolean
  members: number
}

/** Durable admission receipt for one selected Zotero library sync request. */
export interface BibliographySyncResponse {
  batchId: string
  taskId: string
  created: boolean
  requeued: boolean
}

export interface StateCount {
  name: string
  count: number
}

export interface BatchCollectionRef {
  id: string
  name: string
}

/** Confirmed OpenRouter usage grouped by operation and model. */
export interface BatchUsageEntry {
  kind: string
  model: string
  inputTokens: number | null
  outputTokens: number | null
  totalTokens: number | null
  costUsd: number | null
  missingRequests: number
  updatedAt: number
  /** Who served the requests, when known; absent on payloads from older builds. */
  providers?: string[]
}

export interface BatchSnapshot {
  usage?: BatchUsageEntry[]
  id: string
  requestId: string
  origin: string
  state: string
  desiredState: string
  operations: string[]
  planningCursor: number
  planningDone: boolean
  revision: number
  /** Scheduling priority: 0 = background, 1 = high, 2 = interactive. */
  priority: number
  createdAt: number
  updatedAt: number
  startedAt: number | null
  finishedAt: number | null
  lastError: string | null
  membersTotal: number
  membersClassified: number
  /** What planning decided per member: `admitted`, `already_done`, `parent_has_pages`, ... */
  membersByClassification: StateCount[]
  /** Durable OCR/embedding checkpoint units; incompatible task kinds are excluded. */
  progressDone: number
  /** Sum of declared positive OCR/embedding totals, or null when none are known. */
  progressTotal: number | null
  /** Linked tasks with unknown totals or units incompatible with this aggregate. */
  progressUnknownTasks: number
  /** Configuration-blocked tasks eligible for bulk Retry. */
  configurationBlockedTasks?: number
  /** The batch still has pages for the shared OCRL engine. The backend knows the
      engine each page was planned with, whatever Settings says now. */
  needsSharedOcrEngine?: boolean
  tasksByState: StateCount[]
  tasksByKind: StateCount[]
  collections: BatchCollectionRef[]
}

export interface BatchSummary {
  id: string
  state: string
  desiredState: string
  operations: string[]
  revision: number
  priority: number
  createdAt: number
  updatedAt: number
  activeUnits: number
  failedUnits: number
  succeededUnits: number
}

export interface BatchCursor {
  createdAt: number
  id: string
}

export interface BatchTaskSummary {
  usage?: BatchUsageEntry[]
  plannedModel?: string | null
  document?: {
    assetPath: string
    pageNumber: number | null
    itemId: string
    itemTitle: string
    collectionId: string
    collectionName: string
  } | null
  taskId: string
  kind: string
  assetId: string
  // E2a-3 additive subject identity (mirrors the Rust DTOs): documentary
  // rows report corpus/asset/<asset id>. Optional so old readers that
  // construct fixtures without them keep compiling; the backend always sends
  // them. No behavior/rendering change.
  domain?: string
  subjectKind?: string
  subjectId?: string
  state: string
  stage: string
  progressDone: number
  progressTotal: number
  /** Confirmed bibliography item cursor; absent/null for other task kinds or before a run exists. */
  itemsSeen?: number | null
  /** Zotero's durable remote item total; null means the total is genuinely unknown. */
  remoteTotal?: number | null
  outcome: string
  attemptCount: number
  retryCycle: number
  nextRetryAt: number | null
  errorCode: string | null
  errorMessage: string | null
  updatedAt: number
  requestState: string
  dependencyTaskId: string | null
}

export interface TaskAttempt {
  attemptNumber: number
  leaseEpoch: number
  startedAt: number
  finishedAt: number | null
  outcome: string
  retryable: boolean
  errorCode: string | null
  errorMessage: string | null
}

export interface TaskCheckpoint {
  unitKey: string
  checksum: string
  createdAt: number
}

export interface BatchTaskDetail extends Omit<
  BatchTaskSummary,
  'requestState' | 'dependencyTaskId'
> {
  checkpoints: TaskCheckpoint[]
  attempts: TaskAttempt[]
  sharedWithBatches: string[]
}

export type BatchControlAction = 'pause' | 'resume' | 'cancel'

// ── Command wrappers ────────────────────────────────────────────────────────

export function processingPrepare(
  requestId: string,
  collectionIds: string[],
  operations: string[]
): Promise<BatchPrepareResponse> {
  return invoke<BatchPrepareResponse>('processing_prepare', {
    requestId,
    collectionIds,
    operations,
  })
}

export function processingSyncBibliographyLibrary(
  requestId: string,
  libraryType: 'user' | 'group',
  libraryId: string
): Promise<BibliographySyncResponse> {
  return invoke<BibliographySyncResponse>('processing_sync_bibliography_library', {
    requestId,
    libraryType,
    libraryId,
  })
}

export function processingStart(
  batchId: string,
  expectedRevision?: number
): Promise<BatchSnapshot> {
  return invoke<BatchSnapshot>('processing_start', {
    batchId,
    expectedRevision: expectedRevision ?? null,
  })
}

export function processingControl(
  action: BatchControlAction,
  batchId?: string,
  expectedRevision?: number
): Promise<{ affected: number; snapshot: BatchSnapshot | null }> {
  return invoke('processing_control', {
    request: {
      batchId: batchId ?? null,
      action,
      expectedRevision: expectedRevision ?? null,
    },
  })
}

export function processingSetPriority(
  batchId: string,
  priority: number,
  expectedRevision?: number
): Promise<BatchSnapshot> {
  return invoke<BatchSnapshot>('processing_set_priority', {
    request: {
      batchId,
      priority,
      expectedRevision: expectedRevision ?? null,
    },
  })
}

export function processingRetry(
  requestId: string,
  batchId: string,
  taskId?: string,
  failedOnly = false
): Promise<{ reopened: number; operationId: string }> {
  return invoke('processing_retry', {
    requestId,
    batchId,
    taskId: taskId ?? null,
    failedOnly,
  })
}

export function processingListBatches(
  options: {
    states?: string[]
    cursorCreatedAt?: number
    cursorId?: string
    limit?: number
  } = {}
): Promise<{ batches: BatchSummary[]; nextCursor: BatchCursor | null }> {
  return invoke('processing_list_batches', {
    states: options.states ?? null,
    cursorCreatedAt: options.cursorCreatedAt ?? null,
    cursorId: options.cursorId ?? null,
    limit: options.limit ?? 50,
  })
}

export async function processingListActiveBatches(): Promise<BatchSummary[]> {
  const batches: BatchSummary[] = []
  let cursor: BatchCursor | null = null
  do {
    const page = await processingListBatches({
      states: ['preparing', 'ready', 'running', 'pausing', 'paused', 'interrupted', 'cancelling'],
      cursorCreatedAt: cursor?.createdAt,
      cursorId: cursor?.id,
      limit: 50,
    })
    batches.push(...page.batches)
    cursor = page.nextCursor
  } while (cursor)
  return batches
}

export function processingGetBatch(batchId: string): Promise<BatchSnapshot> {
  return invoke<BatchSnapshot>('processing_get_batch', { batchId })
}

/** A unit an asset is waiting on: `pending`, `retry_wait` or `running`. */
export interface AssetActiveTask {
  taskId: string
  state: 'pending' | 'retry_wait' | 'running'
  progressDone: number
  progressTotal: number | null
  queuedAt: number
  /** When its open attempt started (ms), while it is running. */
  startedAt?: number | null
}

/** The live unit of `kind` for an asset, read from the queue, or null. */
export function processingAssetActiveTask(
  assetId: string,
  kind: string
): Promise<AssetActiveTask | null> {
  return invoke<AssetActiveTask | null>('processing_asset_active_task', { assetId, kind })
}

// Keep in step with MAX_ACTIVE_OCR_ASSETS in processing/commands.rs.
export const OCR_ACTIVE_TASKS_BATCH_SIZE = 64

/** Returns only pages with live OCR; the queue still owns each page's state. */
export function processingAssetsActiveOcr(
  assetIds: string[]
): Promise<Record<string, AssetActiveTask>> {
  return invoke<Record<string, AssetActiveTask>>('processing_assets_active_ocr', { assetIds })
}

/**
 * `afterTaskId` walks forward from a cursor, `offset` jumps to a fixed place
 * in the same ordering. Numbered pages need the second: a cursor can only ever
 * answer "what comes next", never "page 7".
 */
export function processingListTasks(options: {
  batchId: string
  state?: string
  kind?: string
  afterTaskId?: string
  limit?: number
  offset?: number
}): Promise<{ tasks: BatchTaskSummary[]; nextCursor: string | null }> {
  return invoke('processing_list_tasks', {
    batchId: options.batchId,
    state: options.state ?? null,
    kind: options.kind ?? null,
    afterTaskId: options.afterTaskId ?? null,
    limit: options.limit ?? 50,
    offset: options.offset ?? 0,
  })
}

export function processingGetTask(
  batchId: string,
  taskId: string,
  attemptLimit = 20
): Promise<BatchTaskDetail> {
  return invoke<BatchTaskDetail>('processing_get_task', { batchId, taskId, attemptLimit })
}

export function newBatchRequestId(): string {
  if (typeof crypto !== 'undefined' && 'randomUUID' in crypto) return crypto.randomUUID()
  return `req-${Date.now()}-${Math.floor(Math.random() * 1_000_000)}`
}

// ── Progress math (mirrors plan-lote.md §10.2) ─────────────────────────────

const SETTLED_STATES: Record<string, true> = {
  succeeded: true,
  skipped: true,
  failed: true,
  cancelled: true,
}

// Local image preprocessing reports the same durable page units as OCR: it
// runs in the worker like any other unit and never bills a provider.
const UNIT_PROGRESS_KINDS = new Set(['ocr', 'embedding', 'preprocess'])

export function batchProgress(snapshot: BatchSnapshot): {
  total: number
  settled: number
  succeeded: number
  failed: number
  unitsDone: number
  unitsTotal: number | null
  unknownUnitTasks: number
  settledRatio: number | null
  unitRatio: number | null
  basis: 'units' | 'tasks' | null
  ratio: number | null
} {
  const byState = new Map(snapshot.tasksByState.map((entry) => [entry.name, entry.count]))
  const total = [...byState.values()].reduce((sum, count) => sum + count, 0)
  let settled = 0
  for (const [state, count] of byState) {
    if (SETTLED_STATES[state]) settled += count
  }
  const succeeded = byState.get('succeeded') ?? 0
  const failed = byState.get('failed') ?? 0
  const settledRatio = total > 0 ? settled / total : null
  const unitsDone = snapshot.progressDone
  const unitsTotal =
    snapshot.progressTotal != null && snapshot.progressTotal > 0 ? snapshot.progressTotal : null
  const incompatibleUnitTasks = snapshot.tasksByKind.reduce(
    (count, task) => count + (UNIT_PROGRESS_KINDS.has(task.name) ? 0 : Math.max(0, task.count)),
    0
  )
  // The backend excludes incompatible kinds from the aggregate. Keep this
  // guard so an older or malformed snapshot can never pair bibliography's
  // checkpoint-page numerator with its remote-item denominator.
  const unknownUnitTasks = Math.max(0, snapshot.progressUnknownTasks, incompatibleUnitTasks)
  // A partial total cannot be the denominator for all completed units: doing
  // so would silently count unknown tasks as zero work. Keep it available for
  // diagnostics, but use the settled-task model until every task declares a
  // compatible total.
  const unitRatio =
    unitsTotal !== null && unknownUnitTasks === 0
      ? Math.min(1, Math.max(0, unitsDone / unitsTotal))
      : null
  const basis = unitRatio !== null ? 'units' : settledRatio !== null ? 'tasks' : null

  return {
    total,
    settled,
    succeeded,
    failed,
    unitsDone,
    unitsTotal,
    unknownUnitTasks,
    settledRatio,
    unitRatio,
    basis,
    ratio: basis === 'units' ? unitRatio : settledRatio,
  }
}

// ── Global store (survives navigation like SyncStore) ───────────────────────

export interface BatchGlobalSummary {
  init: ProcessingInitSummary | null
  initError: string | null
  active: BatchSummary[]
  recoveredBatches: number
}

export interface BatchFocusRequest {
  batchId: string | null
  nonce: number
}

type BatchSubscriber = (summary: BatchGlobalSummary) => void

const EMPTY_SUMMARY: BatchGlobalSummary = {
  init: null,
  initError: null,
  active: [],
  recoveredBatches: 0,
}

class BatchStore {
  private _summary: BatchGlobalSummary = { ...EMPTY_SUMMARY }
  private readonly _subscribers = new Set<BatchSubscriber>()
  private _unlisten: UnlistenFn | null = null
  private _bootstrap: Promise<void> | null = null
  private _pollTimer: ReturnType<typeof setInterval> | null = null
  private _revision = 0
  private _focus: BatchFocusRequest = { batchId: null, nonce: 0 }
  private _focusPending = false
  private readonly _focusSubscribers = new Set<(focus: BatchFocusRequest) => void>()

  subscribe(run: BatchSubscriber): () => void {
    this._subscribers.add(run)
    run(this.snapshot())
    return () => {
      this._subscribers.delete(run)
    }
  }

  snapshot(): BatchGlobalSummary {
    return { ...this._summary, active: [...this._summary.active] }
  }

  private emit(): void {
    const snapshot = this.snapshot()
    this._subscribers.forEach((run) => run(snapshot))
  }

  /**
   * Idempotent bootstrap: subscribes to `processing:changed` BEFORE the
   * first snapshot read (no missed transitions in between), then starts
   * bounded polling while work is active. Coalesces bursts: at most one
   * refresh in flight, events during a refresh schedule exactly one more.
   */
  initialize(
    listenFn: (
      event: string,
      callback: (event: { payload: unknown }) => void
    ) => Promise<UnlistenFn> = listen
  ): Promise<void> {
    if (this._bootstrap) return this._bootstrap
    this._bootstrap = (async () => {
      this._unlisten = await listenFn('processing:changed', () => {
        void this.refresh()
      })
      await this.refresh()
    })()
    return this._bootstrap
  }

  destroy(): void {
    this._unlisten?.()
    this._unlisten = null
    this._bootstrap = null
    if (this._pollTimer) {
      clearInterval(this._pollTimer)
      this._pollTimer = null
    }
  }

  private _refreshInFlight: Promise<void> | null = null
  private _refreshQueued = false

  async refresh(): Promise<void> {
    if (this._refreshInFlight) {
      this._refreshQueued = true
      return
    }
    this._refreshInFlight = this.doRefresh().finally(() => {
      this._refreshInFlight = null
      if (this._refreshQueued) {
        this._refreshQueued = false
        void this.refresh()
      }
    })
    return this._refreshInFlight
  }

  private async doRefresh(): Promise<void> {
    const revision = ++this._revision
    try {
      const { summary, error } = getProcessingInitState()
      const active = await processingListActiveBatches()
      if (revision !== this._revision) return
      // A live peer owns recovery elsewhere: no banner here, it would
      // claim work another instance is already handling.
      const recoveredBatches =
        summary?.recovered != null && !summary.recovered.peerAlive
          ? summary.pendingBatches
          : this._summary.recoveredBatches
      this._summary = { init: summary, initError: error, active, recoveredBatches }
      this.armPolling(active.length > 0)
    } catch (error) {
      if (revision !== this._revision) return
      this._summary = {
        ...this._summary,
        initError: error instanceof Error ? error.message : String(error),
      }
      this.armPolling(this._summary.active.length > 0)
    }
    this.emit()
  }

  private armPolling(hasWork: boolean): void {
    if (hasWork && !this._pollTimer) {
      this._pollTimer = setInterval(() => {
        void this.refresh()
      }, 3000)
    } else if (!hasWork && this._pollTimer) {
      clearInterval(this._pollTimer)
      this._pollTimer = null
    }
  }

  /**
   * Asks the batch tab to open a batch once navigation lands there. The tab
   * itself is requested separately (`requestSettingsTab('batch')`).
   */
  requestFocus(batchId: string | null): void {
    this._focus = { batchId, nonce: this._focus.nonce + 1 }
    this._focusPending = this._focusSubscribers.size === 0
    this._focusSubscribers.forEach((run) => run({ ...this._focus }))
  }

  /**
   * Hands `run` a focus requested before it subscribed — once: a later
   * subscriber does not get it again — then every focus requested while it
   * stays subscribed.
   */
  subscribeFocus(run: (focus: BatchFocusRequest) => void): () => void {
    this._focusSubscribers.add(run)
    if (this._focusPending) {
      this._focusPending = false
      run({ ...this._focus })
    }
    return () => {
      this._focusSubscribers.delete(run)
    }
  }
}

/**
 * Whether opening this unit would tell you anything its row does not.
 *
 * A unit that succeeded on the first try has nothing underneath: its retry
 * cycle is 0 because Intentos says 1, its one checkpoint is the one unit of
 * work Progreso already counted, and its single attempt succeeded, which is
 * what Estado says. A chevron on every row promises something on all of them
 * and delivers on almost none — so the ones with nothing to add do not get
 * one.
 *
 * `failed` earns a chevron whether or not it carries a message, because retry
 * lives inside the detail and has to stay reachable.
 */
export function taskHasDetail(task: BatchTaskSummary): boolean {
  return (
    task.state === 'failed' ||
    task.attemptCount > 1 ||
    task.retryCycle > 0 ||
    task.nextRetryAt != null ||
    Boolean(task.errorMessage) ||
    Boolean(task.errorCode)
  )
}

export function isTerminalBatchState(state: string): boolean {
  return state === 'completed' || state === 'completed_with_errors' || state === 'cancelled'
}

/**
 * A batch analyzed but not started: «Analizar selección» leaves it preparing
 * or ready with `desired_state = 'pause'` until «Empezar» asks it to run.
 */
export function isDraftBatch(batch: { state: string; desiredState: string }): boolean {
  return (batch.state === 'preparing' || batch.state === 'ready') && batch.desiredState !== 'run'
}

/** The analysis is done and left no document to work on. */
export function draftIsEmpty(
  draft: Pick<BatchSnapshot, 'planningDone' | 'membersByClassification'>
): boolean {
  const classes = draft.membersByClassification ?? []
  return (
    draft.planningDone &&
    classes.length > 0 &&
    !classes.some(({ name, count }) => name === 'admitted' && count > 0)
  )
}

/**
 * The line that replaces the planning counter once a draft is classified.
 * A PDF that owns page members (`parent_has_pages`) is not a document of its
 * own: its pages are counted instead.
 */
export function draftPlanSummary(classes: StateCount[] | undefined): string {
  let admitted = 0
  let done = 0
  let skipped = 0
  for (const { name, count } of classes ?? []) {
    if (name === 'admitted') admitted += count
    else if (name === 'already_done') done += count
    else if (name !== 'parent_has_pages' && name !== 'unclassified') skipped += count
  }
  const parts = [
    admitted > 0 ? t('batch.planAdmitted', { count: admitted }) : null,
    done === 1
      ? t('batch.planDone.one')
      : done > 1
        ? t('batch.planDone.other', { count: done })
        : null,
    skipped === 1
      ? t('batch.planSkipped.one')
      : skipped > 1
        ? t('batch.planSkipped.other', { count: skipped })
        : null,
  ].filter((part): part is string => part !== null)
  return parts.length > 0
    ? t('batch.planReady', { parts: parts.join(' · ') })
    : t('batch.planNothing')
}

export const batchStore = new BatchStore()
