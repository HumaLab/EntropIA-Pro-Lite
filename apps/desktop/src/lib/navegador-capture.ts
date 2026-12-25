/**
 * What the Navegador captures, seen from the frontend.
 *
 * Captures and downloads are drafts: data the backend read from a page or a
 * quarantined file, shown to the person before anything is kept. Saving one
 * names it by id: the backend holds the HTML and the quarantined file, and
 * checks the hash itself. Everything in them came from a web page, so the view
 * renders it as text and never as markup.
 */

import { invoke } from '@tauri-apps/api/core'
import { listen, type UnlistenFn } from '@tauri-apps/api/event'
import { formatNumber } from './i18n'
import { hostOf } from './navegador-tabs'

/** Mirrors `CaptureDraft` in `navegador/capture.rs` (the HTML stays in Rust). */
export type CaptureDraft = {
  /** Names the draft for the save command; the HTML itself stays in Rust. */
  id: string
  kind: 'page' | 'selection'
  finalUrl: string
  title: string | null
  canonicalUrl: string | null
  siteName: string | null
  lang: string | null
  text: string
  quote: string | null
  quotePrefix: string | null
  quoteSuffix: string | null
  htmlBytes: number
  /** Which content `sha256` covers: the HTML snapshot or the exact quote. */
  hashOf: 'html' | 'quote'
  sha256: string
  truncated: boolean
  accessedAt: string
}

/**
 * `ready`: a verified PDF EntropIA holds in quarantine. `saved`: a file EntropIA
 * does not keep (anything that is not a verified PDF), written to the person's
 * download folder. Nothing in that folder is ever opened.
 */
export type DownloadStatus = 'downloading' | 'ready' | 'saved' | 'rejected' | 'failed'

/** Mirrors `DownloadDraft` in `navegador/download.rs`. */
export type DownloadDraft = {
  id: string
  url: string
  fileName: string
  size: number | null
  sha256: string | null
  /** The folder a `saved` file was written to; `null` for anything else. */
  savedTo: string | null
  accessedAt: string
  status: DownloadStatus
  /** A stable code for a rejection or failure, `null` otherwise. */
  reason: string | null
  /** The browser tab whose page started it; `null` for a popup window. */
  tab: number | null
  /** The page it started from, as it was then: a snapshot, never the tab's live page. */
  pageUrl: string | null
  pageTitle: string | null
  /**
   * The saved source that already holds this exact PDF (same SHA-256), when the
   * archive says so. Such a download is not kept in quarantine and has no Save.
   */
  alreadySavedIn: string | null
}

export const NAVEGADOR_DOWNLOAD_EVENT = 'navegador://download'

/** The folder non-PDF downloads go to; mirrors `DownloadDir` in `navegador/commands.rs`. */
export type DownloadFolder = {
  path: string | null
  /** True when nobody chose a folder and the system's Downloads folder is used. */
  isDefault: boolean
}

export function navegadorDownloadDir(): Promise<DownloadFolder> {
  return invoke<DownloadFolder>('navegador_download_dir')
}

/** The backend checks that `path` exists and is a directory before it keeps it. */
export function navegadorSetDownloadDir(path: string): Promise<DownloadFolder> {
  return invoke<DownloadFolder>('navegador_set_download_dir', { path })
}

/** Capture the page of `tab`: the tab the person was looking at, not whichever is active now. */
export function navegadorCapturePage(tab: number): Promise<CaptureDraft> {
  return invoke<CaptureDraft>('navegador_capture_page', { tab })
}

export function navegadorCaptureSelection(tab: number): Promise<CaptureDraft> {
  return invoke<CaptureDraft>('navegador_capture_selection', { tab })
}

/** What a save returns: the ids of the source and the capture it created or joined. */
export type SavedCapture = { sourceId: string; captureId: string }

/** Save a capture draft: its files and its rows, together. */
export function navegadorSaveCapture(draftId: string): Promise<SavedCapture> {
  return invoke<SavedCapture>('navegador_save_capture', { draftId })
}

/** Save a verified PDF out of quarantine, the same way. */
export function navegadorSaveDownload(downloadId: string): Promise<SavedCapture> {
  return invoke<SavedCapture>('navegador_save_download', { downloadId })
}

/** Tell the backend to forget a draft nobody will save (frees its held HTML). */
export function navegadorDiscardDraft(draftId: string): Promise<void> {
  return invoke<void>('navegador_discard_draft', { draftId })
}

/** Follow downloads through quarantine. Only the main webview hears it. */
export function onNavegadorDownload(handler: (draft: DownloadDraft) => void): Promise<UnlistenFn> {
  return listen<DownloadDraft>(NAVEGADOR_DOWNLOAD_EVENT, (event) => handler(event.payload))
}

/** The first characters of a SHA-256, enough to tell two captures apart. */
export function shortHash(sha256: string | null | undefined, length = 12): string {
  return typeof sha256 === 'string' && /^[0-9a-f]{64}$/.test(sha256) ? sha256.slice(0, length) : ''
}

/** A one-line preview, cut on whole characters (never inside a surrogate pair). */
export function previewText(text: string | null | undefined, max = 500): string {
  const line = (text ?? '').replace(/\s+/g, ' ').trim()
  const chars = Array.from(line)
  return chars.length > max ? `${chars.slice(0, max).join('')}…` : line
}

export function formatBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return '0 B'
  if (bytes < 1024) return `${Math.round(bytes)} B`
  const units = ['KB', 'MB', 'GB']
  let value = bytes / 1024
  let unit = 0
  while (value >= 1024 && unit < units.length - 1) {
    value /= 1024
    unit++
  }
  return `${formatNumber(value, { minimumFractionDigits: 1, maximumFractionDigits: 1 })} ${units[unit]}`
}

export const CAPTURE_ERROR_CODES = [
  'no_selection',
  'pdf_document',
  'script_failed',
  'invalid_result',
  'too_large',
  'blocked_url',
  'timeout',
  'not_open',
] as const

export type CaptureErrorCode = (typeof CAPTURE_ERROR_CODES)[number] | 'unknown'

/**
 * The backend rejects with a stable code, optionally followed by `: detail`.
 * Anything else (a Tauri error, "not available in this build") is `unknown`
 * and keeps its message.
 */
export function parseCaptureError(reason: unknown): {
  code: CaptureErrorCode
  detail: string | null
} {
  const message = reason instanceof Error ? reason.message : String(reason)
  const [head, ...rest] = message.split(': ')
  const code = CAPTURE_ERROR_CODES.find((known) => known === head)
  if (!code) return { code: 'unknown', detail: message }
  return { code, detail: rest.length > 0 ? rest.join(': ') : null }
}

/** Why a save failed; mirrors `save::code` in `navegador/save.rs`. */
export const SAVE_ERROR_CODES = [
  'unknown_draft',
  'unknown_download',
  'invalid_capture',
  'hash_mismatch',
  'file_missing',
  'io_error',
  'db_error',
  'already_saved',
] as const

export type SaveErrorCode = (typeof SAVE_ERROR_CODES)[number] | 'unknown'

/** The same shape as capture errors: a stable code, then optionally `: detail`. */
export function parseSaveError(reason: unknown): { code: SaveErrorCode; detail: string | null } {
  const message = reason instanceof Error ? reason.message : String(reason)
  const [head, ...rest] = message.split(': ')
  const code = SAVE_ERROR_CODES.find((known) => known === head)
  if (!code) return { code: 'unknown', detail: message }
  return { code, detail: rest.length > 0 ? rest.join(': ') : null }
}

/** Reasons a download is refused or fails; mirrors `download::reason`. */
export const DOWNLOAD_REASON_CODES = [
  'not_pdf',
  'too_large',
  'empty',
  'interrupted',
  'io_error',
  'too_many',
  'blocked',
] as const

/** The message key for a reason; anything unrecognised is the generic one. */
export function downloadReasonKey(reason: string | null): string {
  const known = DOWNLOAD_REASON_CODES.find((code) => code === reason)
  return `navegador.download.reason.${known ?? 'unknown'}`
}

/** What the capture panel shows for a draft. */
export function describeCaptureDraft(draft: CaptureDraft) {
  return {
    id: draft.id,
    kind: draft.kind,
    title: draft.title || draft.finalUrl,
    finalUrl: draft.finalUrl,
    accessedAt: draft.accessedAt,
    textLength: draft.text.length,
    htmlBytes: draft.htmlBytes,
    shortSha: shortHash(draft.sha256),
    hashOf: draft.hashOf,
    preview: previewText(draft.kind === 'selection' ? (draft.quote ?? draft.text) : draft.text),
    truncated: draft.truncated,
  }
}

/**
 * What a download line shows. Downloads belong to the browser, not to a tab,
 * and a tab keeps navigating: the label is the page the download started from,
 * as the backend saw it at that moment, never the tab's page now.
 */
export function describeDownload(draft: DownloadDraft) {
  return {
    id: draft.id,
    fileName: draft.fileName,
    url: draft.url,
    host: hostOf(draft.pageUrl) ?? hostOf(draft.url),
    pageTitle: draft.pageTitle?.trim() || null,
    accessedAt: draft.accessedAt,
    size: draft.size === null ? '' : formatBytes(draft.size),
    shortSha: shortHash(draft.sha256),
    savedTo: draft.savedTo,
    status: draft.status,
    reason: draft.reason,
    alreadySavedIn: draft.alreadySavedIn,
  }
}

/** A PDF that ended verified: the only kind two downloads can be "the same file" for. */
function isVerifiedPdf(draft: DownloadDraft): boolean {
  return draft.status === 'ready' && draft.sha256 !== null
}

/**
 * Newest first; an update replaces the entry in place; only the last few stay.
 *
 * The same PDF downloaded again (same SHA-256) is one entry, not several: when a
 * verified PDF arrives, the earlier verified entries with the same hash go. The
 * backend keeps only one quarantined copy of them too (the newest), so the
 * entry that stays is always one that can still be acted on. Files that are not
 * verified PDFs (running, rejected, saved to the person's folder) never collapse.
 */
export function upsertDownload(
  list: readonly DownloadDraft[],
  next: DownloadDraft,
  max = 5
): DownloadDraft[] {
  const exists = list.some((entry) => entry.id === next.id)
  const merged = exists
    ? list.map((entry) => (entry.id === next.id ? next : entry))
    : [next, ...list]
  const unique = isVerifiedPdf(next)
    ? merged.filter(
        (entry) => entry.id === next.id || !(isVerifiedPdf(entry) && entry.sha256 === next.sha256)
      )
    : merged
  return unique.slice(0, max)
}
