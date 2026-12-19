/**
 * Transcription frontend client for EntropIA desktop app.
 * Plain TypeScript (not .svelte.ts) for full testability in Vitest.
 *
 * Communicates with the Rust backend via Tauri invoke + event listeners.
 * Mirrors the OcrStore architecture for consistency.
 */

import { invoke } from '@tauri-apps/api/core'
import { join } from '@tauri-apps/api/path'
import { mkdir, remove, writeFile } from '@tauri-apps/plugin-fs'
import { t } from '$lib/i18n'
import { startLiveDictation } from './live-dictation'

// ─────────────────────────────────────────────────────────────────────────────
// Types
// ─────────────────────────────────────────────────────────────────────────────

export type TranscriptionStatus = 'idle' | 'pending' | 'running' | 'done' | 'error'

export interface TranscriptionProgress {
  assetId: string
  pct: number
  stage: string
}

export interface TranscriptionResult {
  assetId: string
  text: string
  language: string
  durationMs: number
  segmentsCount: number
}
// ─────────────────────────────────────────────────────────────────────────────
// Speaker labels ("Hablante A: ..." line prefixes written by diarization)
// ─────────────────────────────────────────────────────────────────────────────

/** Matches a speaker-turn line prefix: up to 40 chars before the first colon. */
const SPEAKER_PREFIX_RE = /^([^:\n]{1,40}):[ \t]+/u

/**
 * Distinct speaker labels in first-appearance order, parsed from the
 * transcription text. Pure text-level parsing (no backend round trip), so a
 * second rename pass keeps working on already-renamed labels.
 */
export function extractSpeakerLabels(text: string): string[] {
  const labels: string[] = []
  for (const line of text.split('\n')) {
    const match = SPEAKER_PREFIX_RE.exec(line.trim())
    const label = (match?.[1] ?? '').trim()
    if (label && !labels.includes(label)) {
      labels.push(label)
    }
  }
  return labels
}

/**
 * Rewrite speaker-turn prefixes per `mapping` (old label → new label).
 * New labels are sanitized (no colons/newlines, max 40 chars); empty or
 * unchanged entries keep the original prefix.
 */
export function renameSpeakers(text: string, mapping: Record<string, string>): string {
  const clean = (name: string) =>
    name
      .replace(/[\r\n:]+/g, ' ')
      .trim()
      .slice(0, 40)
  return text
    .split('\n')
    .map((line) => {
      const match = SPEAKER_PREFIX_RE.exec(line.trim())
      if (!match) return line
      const current = (match[1] ?? '').trim()
      const replacement = mapping[current]
      const next = replacement !== undefined ? clean(replacement) : ''
      if (!next || !current || next === current) return line
      return line.replace(current, next)
    })
    .join('\n')
}

export interface AssetTranscriptionState {
  status: TranscriptionStatus
  editedByHand?: boolean
  progress: number
  stage?: string
  error?: string
  warning?: string
  text?: string
  language?: string
  durationMs?: number
  segmentsCount?: number
}

const DICTATION_TEMP_DIR = ['temp', 'dictation']

export function resolveDictationExtension(mimeType: string): string {
  const normalized = mimeType.toLowerCase()

  if (normalized.includes('ogg')) return 'ogg'
  if (normalized.includes('mp4') || normalized.includes('m4a')) return 'm4a'
  if (normalized.includes('mpeg') || normalized.includes('mp3')) return 'mp3'
  if (normalized.includes('wav')) return 'wav'

  return 'webm'
}

async function createDictationTempPath(blob: Blob): Promise<string> {
  const dataDir = await invoke<string>('resolve_data_dir')
  const tempDir = await join(dataDir, ...DICTATION_TEMP_DIR)
  await mkdir(tempDir, { recursive: true })

  const extension = resolveDictationExtension(blob.type)
  return join(tempDir, `${crypto.randomUUID()}.${extension}`)
}

async function removeTempFileIfPresent(path: string): Promise<void> {
  try {
    await remove(path)
  } catch (error) {
    const message = error instanceof Error ? error.message : String(error)
    if (
      message.includes('ENOENT') ||
      message.includes('not found') ||
      message.includes('NotFound')
    ) {
      return
    }
    console.warn('[transcription] Failed to remove temp dictation file:', path, message)
  }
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
  text?: string
  text_content?: string
  language?: string
  duration_ms?: number
  segments_count?: number
  warning?: string
}

interface ErrorPayload {
  asset_id: string
  error: string
}

// ─────────────────────────────────────────────────────────────────────────────
// TranscriptionStore
// ─────────────────────────────────────────────────────────────────────────────

const IDLE_STATE: AssetTranscriptionState = { status: 'idle', progress: 0 }

export interface TranscriptionStoreOptions {
  /** Called when a transcription job completes successfully with the assetId. */
  onComplete?: (assetId: string) => void
}

export class TranscriptionStore {
  private states = new Map<string, AssetTranscriptionState>()
  private cleanupFns: Array<() => void> = []
  private listenGeneration = 0
  private onComplete?: (assetId: string) => void

  constructor(options?: TranscriptionStoreOptions) {
    this.onComplete = options?.onComplete
  }

  /** Returns the current transcription state for an asset, or idle if unknown. */
  getState(assetId: string): AssetTranscriptionState {
    return this.states.get(assetId) ?? { ...IDLE_STATE }
  }

  /**
   * Registers Tauri event listeners for transcription:progress, transcription:complete,
   * transcription:error. The `listen` function is injected for testability.
   */
  async startListening(
    listen: (event: string, callback: (e: { payload: unknown }) => void) => Promise<() => void>
  ): Promise<void> {
    const generation = ++this.listenGeneration

    const unlistenProgress = await listen('transcription:progress', (e) => {
      const p = e.payload as ProgressPayload
      this._updateState(p.asset_id, { status: 'running', progress: p.pct, stage: p.stage })
    })

    const unlistenComplete = await listen('transcription:complete', (e) => {
      const p = e.payload as CompletePayload
      this._updateState(p.asset_id, {
        status: 'done',
        editedByHand: false,
        progress: 100,
        stage: 'done',
        text: p.text ?? p.text_content ?? '',
        language: p.language,
        durationMs: p.duration_ms ?? 0,
        segmentsCount: p.segments_count ?? 0,
        warning: p.warning,
      })
      // Notify caller so views can refresh visible transcription-dependent state.
      this.onComplete?.(p.asset_id)
    })

    const unlistenError = await listen('transcription:error', (e) => {
      const p = e.payload as ErrorPayload
      this._updateState(p.asset_id, {
        status: 'error',
        error: transcriptionErrorText(p.error),
        stage: 'error',
      })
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
  _updateState(assetId: string, partial: Partial<AssetTranscriptionState>): void {
    const current = this.states.get(assetId) ?? { ...IDLE_STATE }
    this.states.set(assetId, { ...current, ...partial })
  }

  /** Updates the transcription text content (user edit). */
  setTextContent(assetId: string, text: string): void {
    const current = this.states.get(assetId)
    if (!current) return
    this.states.set(assetId, { ...current, text, editedByHand: true })
  }
}

// ─────────────────────────────────────────────────────────────────────────────
// transcribeAudio — triggers a backend transcription job
// ─────────────────────────────────────────────────────────────────────────────

/**
 * Calls the Rust `transcribe_audio` command to kick off a transcription job.
 * Does not mutate store state; callers own pending-state handling
 * (see runPendingAssetJob in item-view-media-jobs.ts).
 */
export async function transcriptionIsEditedByHand(assetId: string): Promise<boolean> {
  return invoke<boolean>('transcription_is_edited_by_hand', { assetId })
}

export async function transcribeAudio(assetId: string, assetPath: string): Promise<void> {
  await invoke('transcribe_audio', { assetId, assetPath })
}

/** A transcript a re-transcription replaced (kept on this device only). */
export interface TranscriptVersion {
  id: string
  textContent: string
  model: string | null
  language: string | null
  durationMs: number | null
  /** When this transcript was made (epoch ms). */
  transcribedAt: number
  /** When it stopped being the current transcript (epoch ms). */
  replacedAt: number
}

/** The asset's previous transcripts, the most recently replaced first. */
export async function listTranscriptionVersions(assetId: string): Promise<TranscriptVersion[]> {
  return invoke<TranscriptVersion[]>('list_transcription_versions', { assetId })
}

/**
 * Makes a previous transcript current again; the current one becomes a
 * version, so nothing is lost. Resolves with the asset id.
 */
export async function restoreTranscriptionVersion(versionId: string): Promise<string> {
  return invoke<string>('restore_transcription_version', { versionId })
}

export const transcribeDictation = Object.assign(transcribeRecording, {
  startLive: startLiveDictation,
})

async function transcribeRecording(blob: Blob): Promise<string> {
  const tempPath = await createDictationTempPath(blob)

  try {
    const bytes = new Uint8Array(await blob.arrayBuffer())
    await writeFile(tempPath, bytes)

    const text = await invoke<string>('transcribe_dictation', {
      audioPath: tempPath,
    })

    return text.trim()
  } finally {
    await removeTempFileIfPresent(tempPath)
  }
}

// Only the Pro (local-ML) build ships Parakeet; under Lite these stay inert
// like the other local-model wrappers.
const LOCAL_ML_OFF = import.meta.env.VITE_LOCAL_ML !== '1'

/** The local Parakeet model on disk. Dictation never downloads it (R11). */
export interface ParakeetModelInfo {
  installed: boolean
  downloading: boolean
  missing_bytes: number
  total_bytes: number
  directory: string
}

export interface ParakeetDownloadProgressPayload {
  pct: number
  downloaded_bytes: number
  total_bytes: number | null
}

export interface ParakeetDownloadErrorPayload {
  error: string
}

export function parakeetModelInfo(): Promise<ParakeetModelInfo | null> {
  if (LOCAL_ML_OFF) return Promise.resolve(null)
  return invoke<ParakeetModelInfo>('stt_parakeet_model_info')
}

/** Start (or resume) the Parakeet download; progress arrives as events. */
export function parakeetDownloadModel(): Promise<string> {
  if (LOCAL_ML_OFF) return Promise.resolve('')
  return invoke<string>('stt_parakeet_download_model')
}

/** The code the backend gives a transcription its package consent refuses. */
const CONSENT_REFUSES_TRANSCRIPTION_SERVICE = 'consent_refuses_transcription_service'

/**
 * The error a transcription shows. A refusal by an imported interview's consent
 * (`app_package/consent.rs`) reads in the interface's language; any other error
 * is shown as the backend wrote it.
 */
export function transcriptionErrorText(error: string): string {
  return error.startsWith(CONSENT_REFUSES_TRANSCRIPTION_SERVICE)
    ? t('appPackage.consent.noTranscriptionService')
    : error
}
