/**
 * OCR frontend client for EntropIA desktop app.
 * Plain TypeScript (not .svelte.ts) for full testability in Vitest.
 *
 * Communicates with the Rust backend via Tauri invoke + event listeners.
 */

import { invoke } from '@tauri-apps/api/core'

// ─────────────────────────────────────────────────────────────────────────────
// Types
// ─────────────────────────────────────────────────────────────────────────────

export type OcrStatus = 'idle' | 'pending' | 'running' | 'done' | 'error'

export interface OcrProgress {
  assetId: string
  pct: number
  stage: string
}

export interface OcrResult {
  assetId: string
  method: 'native' | 'ocr'
  textLength: number
}

export interface AssetOcrState {
  status: OcrStatus
  progress: number
  stage?: string
  /** When the running OCR started (ms since the epoch): the panel shows the
   *  time elapsed since, because the backend reports stages, not a measure. */
  startedAt?: number
  error?: string
  textLength?: number
  method?: string
  textContent?: string
  warning?: string
}

// ─────────────────────────────────────────────────────────────────────────────
// Payload shapes emitted by the Rust backend
// ─────────────────────────────────────────────────────────────────────────────

interface ProgressPayload {
  asset_id: string
  pct: number
  stage: string
}

interface CompletePayload {
  asset_id: string
  method: string
  text_length: number
  text_content: string
  created_page_asset_count?: number
  degradation_reason?: string
}

interface ErrorPayload {
  asset_id: string
  error: string
}

/** Elapsed time as a clock: `0:07`, `12:34`, `1:02:03`. */
export function formatElapsed(ms: number): string {
  const total = Math.max(0, Math.floor(ms / 1000))
  const hours = Math.floor(total / 3600)
  const minutes = Math.floor((total % 3600) / 60)
  const seconds = String(total % 60).padStart(2, '0')
  return hours > 0
    ? `${hours}:${String(minutes).padStart(2, '0')}:${seconds}`
    : `${minutes}:${seconds}`
}

// ─────────────────────────────────────────────────────────────────────────────
// OcrStore
// ─────────────────────────────────────────────────────────────────────────────

const IDLE_STATE: AssetOcrState = { status: 'idle', progress: 0 }

export interface OcrStoreOptions {
  /** Called when an OCR job completes successfully with the assetId and OCR method. */
  onComplete?: (assetId: string, method: string, createdPageAssetCount?: number) => void
}

export class OcrStore {
  private states = new Map<string, AssetOcrState>()
  private cleanupFns: Array<() => void> = []
  private listenGeneration = 0
  private onComplete?: (assetId: string, method: string, createdPageAssetCount?: number) => void

  constructor(options?: OcrStoreOptions) {
    this.onComplete = options?.onComplete
  }

  /** Returns the current OCR state for an asset, or idle if unknown. */
  getState(assetId: string): AssetOcrState {
    return this.states.get(assetId) ?? { ...IDLE_STATE }
  }

  /**
   * Registers Tauri event listeners for ocr:progress, ocr:complete, ocr:error.
   * The `listen` function is injected (from @tauri-apps/api/event) for testability.
   */
  async startListening(
    listen: (event: string, callback: (e: { payload: unknown }) => void) => Promise<() => void>
  ): Promise<void> {
    const generation = ++this.listenGeneration

    const unlistenProgress = await listen('ocr:progress', (e) => {
      const p = e.payload as ProgressPayload
      const current = this.states.get(p.asset_id)
      // A run already counting (live, or read from the queue) keeps its start.
      const startedAt =
        current?.status === 'running' && current.startedAt !== undefined
          ? current.startedAt
          : Date.now()
      this._updateState(p.asset_id, {
        status: 'running',
        progress: p.pct,
        stage: p.stage,
        startedAt,
      })
    })

    const unlistenComplete = await listen('ocr:complete', (e) => {
      const p = e.payload as CompletePayload
      this._updateState(p.asset_id, {
        status: 'done',
        progress: 100,
        stage: 'done',
        textLength: p.text_length,
        method: p.method,
        textContent: p.text_content,
        warning: p.degradation_reason,
      })
      // Notify caller so views can refresh visible OCR-dependent state.
      if (p.created_page_asset_count === undefined) {
        this.onComplete?.(p.asset_id, p.method)
      } else {
        this.onComplete?.(p.asset_id, p.method, p.created_page_asset_count)
      }
    })

    const unlistenError = await listen('ocr:error', (e) => {
      const p = e.payload as ErrorPayload
      this._updateState(p.asset_id, { status: 'error', error: p.error, stage: 'error' })
    })

    const cleanupFns = [unlistenProgress, unlistenComplete, unlistenError]

    // stopListening may run while the listen() promises above are still in
    // flight; unlisten late registrations immediately instead of leaking them.
    if (generation !== this.listenGeneration) {
      for (const fn of cleanupFns) {
        fn()
      }
      return
    }

    this.cleanupFns = cleanupFns
  }

  /** Calls all cleanup functions returned by listen(), removing event listeners. */
  stopListening(): void {
    this.listenGeneration++
    for (const fn of this.cleanupFns) {
      fn()
    }
    this.cleanupFns = []
  }

  /** Merges partial state into the map for the given assetId. */
  _updateState(assetId: string, partial: Partial<AssetOcrState>): void {
    const current = this.states.get(assetId) ?? { ...IDLE_STATE }
    this.states.set(assetId, { ...current, ...partial })
  }

  /** Updates the extracted text content for an asset (user edit). */
  setTextContent(assetId: string, text: string): void {
    const current = this.states.get(assetId)
    if (!current) return
    this.states.set(assetId, { ...current, textContent: text, textLength: text.length })
  }

  /** Returns the extracted text content for an asset, or undefined if not available. */
  getTextContent(assetId: string): string | undefined {
    return this.states.get(assetId)?.textContent
  }
}

// ─────────────────────────────────────────────────────────────────────────────
// OCR Mode
// ─────────────────────────────────────────────────────────────────────────────

export type OcrMode = 'light' | 'high' | 'v6_tiny'

// ─────────────────────────────────────────────────────────────────────────────
// extractText — triggers a backend OCR job
// ─────────────────────────────────────────────────────────────────────────────

/**
 * Calls the Rust `extract_text` command to kick off an OCR job.
 * Does not mutate store state; callers own pending-state handling
 * (see runPendingAssetJob in item-view-media-jobs.ts).
 *
 * @param mode - 'v6_tiny' for the OCRL engine Lite and Pro share, 'light' for
 * Pro's OCRL with PP-OCRv5 Latin (Lite's backend reads it as GLM-OCR), or
 * 'high' for OCRH.
 */
export async function extractText(
  assetId: string,
  assetPath: string,
  assetType: string,
  mode: OcrMode = 'light'
): Promise<void> {
  await invoke('extract_text', { assetId, assetPath, assetType, mode })
}

/**
 * Whether an asset's OCR text was last written by a manual correction. An OCR
 * the person asks for replaces the text either way, so the item view asks first.
 */
export async function extractionIsEditedByHand(assetId: string): Promise<boolean> {
  return invoke<boolean>('extraction_is_edited_by_hand', { assetId })
}

/**
 * Whether the stored PDF of an asset still holds a quality text layer worth
 * going back to. Never throws: not knowing means no restore button, as in Lite.
 */
export async function nativeTextAvailable(assetId: string): Promise<boolean> {
  try {
    return (await invoke<boolean>('native_text_available', { assetId })) === true
  } catch {
    return false
  }
}

/** Re-derives an asset's text from its stored PDF's text layer as `native`. */
export async function restoreNativeText(assetId: string): Promise<void> {
  await invoke('restore_native_text', { assetId })
}

/** How OCRH would run right now (`ocr_local_high_info`). */
export interface LocalOcrhInfo {
  /** The OCRH mode is local: a batch runs OCRL unless it asks for OCRH. */
  local_mode: boolean
  /** OCRH would run locally on the CPU, at ~15 min per page. */
  high_on_cpu: boolean
}

/** Never throws: not knowing means no warning, as in Lite. */
export async function localOcrhInfo(): Promise<LocalOcrhInfo> {
  try {
    const info = await invoke<LocalOcrhInfo | undefined>('ocr_local_high_info')
    return info ?? { local_mode: false, high_on_cpu: false }
  } catch {
    return { local_mode: false, high_on_cpu: false }
  }
}
