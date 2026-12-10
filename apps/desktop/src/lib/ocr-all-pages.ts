/**
 * Which pages of the open document "OCR every page" sends to the queue.
 *
 * Each page then goes through the same admission a single page's OCRL or
 * OCRH button uses (`extract_text`), so the queue runs them one after another
 * and every page shows its own progress. What this decides is only which
 * pages: the ones with no text yet. A page with text is left alone — above
 * all one corrected by hand, which a bulk action must never overwrite without
 * the question the single-page button asks — and so is one already queued.
 *
 * A page whose state cannot be read is left out too: not knowing is no reason
 * to replace someone's text.
 */

import type { OcrMode, OcrStatus } from './ocr'

export interface PageOcrProbe {
  hasText: (assetId: string) => Promise<boolean>
  editedByHand: (assetId: string) => Promise<boolean>
  inQueue: (assetId: string) => Promise<boolean>
  /** The current `extractions.method` of a page with text, if it can be read. */
  methodOf?: (assetId: string) => Promise<string | null>
}

/** Why pages stay out of an "every page" run, shown in the «Salteadas» line. */
export interface OcrAllPagesSkipReasons {
  native: number
  previousOcr: number
  handEdited: number
  queued: number
  unreadable: number
}

export function zeroSkipReasons(): OcrAllPagesSkipReasons {
  return { native: 0, previousOcr: 0, handEdited: 0, queued: 0, unreadable: 0 }
}

/**
 * How a stored extraction method reads for a forced run. `native` is the
 * PDF's own text layer; `ocrl` is an unambiguous light-engine result
 * (`paddle`, or the legacy `ocr` the first worker stored) that OCRH may
 * replace. Anything else with text — a high-engine result (`glm_ocr`,
 * `paddle_vl`, …), a merged multi-page `pdf_ocr`, or a method that cannot
 * be read — stays out: replacing it could never be told apart from
 * overwriting a better reading.
 */
export type OcrMethodKind = 'native' | 'ocrl' | 'previousOcr'

export function ocrMethodKind(method: string | null | undefined): OcrMethodKind {
  if (method === 'native') return 'native'
  const normalized = (method ?? '').toLowerCase()
  if (normalized === 'paddle' || normalized === 'ocr') return 'ocrl'
  return 'previousOcr'
}

export interface PlanOcrAllPagesOptions {
  /** Include pages whose current text is the native layer (off by default). */
  forceNative?: boolean
  /** The engine the run sends with; only `high` replaces an OCRL result. */
  mode?: OcrMode
}

export interface OcrAllPagesPlan<T> {
  /** The pages to send, in the document's order. */
  queue: T[]
  /** Pages left out: with text, corrected by hand, queued, or unreadable. */
  skipped: number
  /** The skipped pages, broken down by reason. */
  skippedByReason: OcrAllPagesSkipReasons
}

export async function planOcrAllPages<T extends { id: string; type: string }>(
  assets: T[],
  probe: PageOcrProbe,
  options: PlanOcrAllPagesOptions = {}
): Promise<OcrAllPagesPlan<T>> {
  const { forceNative = false, mode = 'light' } = options
  // Audio has a transcription, not an OCR.
  const pages = assets.filter((asset) => asset.type !== 'audio')
  const skippedByReason = zeroSkipReasons()
  const verdicts = await Promise.all(
    pages.map(async (asset) => {
      try {
        const [text, edited, queued] = await Promise.all([
          probe.hasText(asset.id),
          probe.editedByHand(asset.id),
          probe.inQueue(asset.id),
        ])
        if (queued) {
          skippedByReason.queued += 1
          return false
        }
        // A bulk action never overwrites corrections made by hand without
        // the question the single-page button asks.
        if (edited) {
          skippedByReason.handEdited += 1
          return false
        }
        if (!text) return true
        let method: string | null = null
        try {
          method = (await probe.methodOf?.(asset.id)) ?? null
        } catch {
          skippedByReason.unreadable += 1
          return false
        }
        const kind = ocrMethodKind(method)
        if (kind === 'native' && forceNative) return true
        if (kind === 'ocrl' && forceNative && mode === 'high') return true
        skippedByReason[kind === 'native' ? 'native' : 'previousOcr'] += 1
        return false
      } catch {
        skippedByReason.unreadable += 1
        return false
      }
    })
  )
  const queue = pages.filter((_, index) => verdicts[index])
  return { queue, skipped: pages.length - queue.length, skippedByReason }
}

/** One "every page" request, kept by the view while its pages run. */
export interface OcrAllPagesRun {
  /**
   * The engine the run was sent with, or `unknown` when the run was rebuilt
   * from the live queue after leaving and reopening the document: the queue
   * holds the work, not the engine it was sent with.
   */
  mode: OcrMode | 'unknown'
  /** The pages sent to the queue, in the document's order. */
  assetIds: string[]
  skipped: number
  /** The skipped pages, broken down by reason. */
  skippedByReason: OcrAllPagesSkipReasons
}

/** How one sent page stands: read, failed, being read, waiting, or taken off the queue. */
export type OcrAllPagesSegment = 'ok' | 'err' | 'now' | 'waiting' | 'off'

export interface OcrAllPagesProgress {
  phase: 'nothing' | 'running' | 'done' | 'failed'
  total: number
  /**
   * Which page of the run is being read, counting up: the pages that ended
   * plus one. Not its place in the document, since the queue does not read
   * the pages in the document's order.
   */
  current: number
  read: number
  /** The pages that failed, in the document's order. */
  failed: string[]
  segments: OcrAllPagesSegment[]
}

/**
 * Rebuilds an "every page" run from the live queue, for a document opened
 * while its pages are still being read. Only the pages the queue still holds
 * belong to the rebuilt run: a page that ended before reopening cannot be
 * told apart from one read long ago, and the live per-page states and events
 * keep counting every page that ends after it. Returns null when no page of
 * the document has an active OCR task, so a document with nothing running
 * never grows a run notice.
 */
export function reconstructOcrAllPagesRun(
  pageAssetIds: string[],
  activeAssetIds: ReadonlySet<string> | string[]
): OcrAllPagesRun | null {
  const active = activeAssetIds instanceof Set ? activeAssetIds : new Set(activeAssetIds)
  const assetIds = pageAssetIds.filter((assetId) => active.has(assetId))
  if (assetIds.length === 0) return null
  return { mode: 'unknown', assetIds, skipped: 0, skippedByReason: zeroSkipReasons() }
}

/**
 * The live state of a run, read from each page's own OCR state, so the notice
 * follows the queue instead of describing the moment the pages were sent.
 * A page that goes back to idle was taken off the queue: it ends without
 * counting as read or failed, so the run never waits on it.
 */
export function summarizeOcrAllPages(
  run: OcrAllPagesRun,
  statusOf: (assetId: string) => OcrStatus | undefined
): OcrAllPagesProgress {
  const segments = run.assetIds.map((assetId): OcrAllPagesSegment => {
    switch (statusOf(assetId)) {
      case 'done':
        return 'ok'
      case 'error':
        return 'err'
      case 'running':
        return 'now'
      case 'idle':
        return 'off'
      default:
        return 'waiting'
    }
  })
  const failed = run.assetIds.filter((_, index) => segments[index] === 'err')
  const read = segments.filter((segment) => segment === 'ok').length
  const ended = segments.filter((segment) => segment !== 'now' && segment !== 'waiting').length
  const phase =
    segments.length === 0
      ? 'nothing'
      : ended < segments.length
        ? 'running'
        : failed.length > 0
          ? 'failed'
          : 'done'
  return {
    phase,
    total: segments.length,
    current: Math.min(ended + 1, segments.length),
    read,
    failed,
    segments,
  }
}
