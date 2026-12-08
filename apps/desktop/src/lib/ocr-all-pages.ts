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
}

export interface OcrAllPagesPlan<T> {
  /** The pages to send, in the document's order. */
  queue: T[]
  /** Pages left out: with text, corrected by hand, queued, or unreadable. */
  skipped: number
}

export async function planOcrAllPages<T extends { id: string; type: string }>(
  assets: T[],
  probe: PageOcrProbe
): Promise<OcrAllPagesPlan<T>> {
  // Audio has a transcription, not an OCR.
  const pages = assets.filter((asset) => asset.type !== 'audio')
  const needed = await Promise.all(
    pages.map(async (asset) => {
      try {
        const [text, edited, queued] = await Promise.all([
          probe.hasText(asset.id),
          probe.editedByHand(asset.id),
          probe.inQueue(asset.id),
        ])
        return !text && !edited && !queued
      } catch {
        return false
      }
    })
  )
  const queue = pages.filter((_, index) => needed[index])
  return { queue, skipped: pages.length - queue.length }
}

/** One "every page" request, kept by the view while its pages run. */
export interface OcrAllPagesRun {
  mode: OcrMode
  /** The pages sent to the queue, in the document's order. */
  assetIds: string[]
  skipped: number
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
