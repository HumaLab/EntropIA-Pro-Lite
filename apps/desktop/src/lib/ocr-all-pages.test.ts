import { describe, expect, it } from 'vitest'
import type { OcrStatus } from './ocr'
import { planOcrAllPages, summarizeOcrAllPages, type PageOcrProbe } from './ocr-all-pages'

/**
 * "OCR every page" in the Texto tab: which pages of the open document go to
 * the queue. The reported gap was that a PDF could only be read one page at a
 * time from its own view, and the whole document needed Lotes.
 */

const page = (id: string, type = 'image') => ({ id, path: `/a/${id}.png`, type })

function probe(state: {
  text?: string[]
  edited?: string[]
  queued?: string[]
  failing?: string[]
}): PageOcrProbe {
  const has = (list: string[] | undefined, id: string) => list?.includes(id) ?? false
  const fail = (id: string) => {
    if (has(state.failing, id)) throw new Error('unreadable')
  }
  return {
    hasText: async (id) => (fail(id), has(state.text, id)),
    editedByHand: async (id) => (fail(id), has(state.edited, id)),
    inQueue: async (id) => (fail(id), has(state.queued, id)),
  }
}

describe('planning OCR for every page of a document', () => {
  it('queues the pages without text, in order', async () => {
    const plan = await planOcrAllPages(
      [page('p1'), page('p2'), page('p3')],
      probe({ text: ['p2'] })
    )

    expect(plan.queue.map((asset) => asset.id)).toEqual(['p1', 'p3'])
    expect(plan.skipped).toBe(1)
  })

  it('leaves out pages corrected by hand, already queued, or audio', async () => {
    const plan = await planOcrAllPages(
      [page('p1'), page('p2'), page('p3'), page('a1', 'audio'), page('p4')],
      probe({ text: ['p1'], edited: ['p1', 'p2'], queued: ['p3'] })
    )

    expect(plan.queue.map((asset) => asset.id)).toEqual(['p4'])
    expect(plan.skipped).toBe(3)
  })

  it('leaves out a page it cannot read the state of, rather than overwrite it', async () => {
    const plan = await planOcrAllPages([page('p1'), page('p2')], probe({ failing: ['p1'] }))

    expect(plan.queue.map((asset) => asset.id)).toEqual(['p2'])
    expect(plan.skipped).toBe(1)
  })

  it('queues nothing when every page already has text', async () => {
    const plan = await planOcrAllPages([page('p1'), page('p2')], probe({ text: ['p1', 'p2'] }))

    expect(plan).toEqual({ queue: [], skipped: 2 })
  })
})

describe('the live state of an "every page" run', () => {
  const run = (assetIds: string[], skipped = 0) => ({ mode: 'light' as const, assetIds, skipped })
  const statuses =
    (map: Record<string, OcrStatus>) =>
    (id: string): OcrStatus | undefined =>
      map[id]

  it('says which page is being read while the run goes on', () => {
    const progress = summarizeOcrAllPages(
      run(['a', 'b', 'c'], 2),
      statuses({ a: 'done', b: 'running', c: 'pending' })
    )
    expect(progress.phase).toBe('running')
    expect(progress.current).toBe(2)
    expect(progress.total).toBe(3)
    expect(progress.segments).toEqual(['ok', 'now', 'waiting'])
  })

  it('points at the next waiting page when none is running yet', () => {
    const progress = summarizeOcrAllPages(run(['a', 'b']), statuses({ a: 'done', b: 'pending' }))
    expect(progress.current).toBe(2)
    expect(progress.segments).toEqual(['ok', 'waiting'])
  })

  it('counts pages up even when the queue reads them out of order', () => {
    // The queue does not follow the document's order: the last page may go first.
    const progress = summarizeOcrAllPages(
      run(['a', 'b', 'c']),
      statuses({ a: 'pending', b: 'pending', c: 'running' })
    )
    expect(progress.current).toBe(1)
    expect(progress.segments).toEqual(['waiting', 'waiting', 'now'])
  })

  it('ends as done when every page was read', () => {
    const progress = summarizeOcrAllPages(run(['a', 'b']), statuses({ a: 'done', b: 'done' }))
    expect(progress.phase).toBe('done')
    expect(progress.read).toBe(2)
    expect(progress.failed).toEqual([])
  })

  it('ends as failed, naming the pages that failed', () => {
    const progress = summarizeOcrAllPages(
      run(['a', 'b', 'c']),
      statuses({ a: 'done', b: 'error', c: 'done' })
    )
    expect(progress.phase).toBe('failed')
    expect(progress.read).toBe(2)
    expect(progress.failed).toEqual(['b'])
    expect(progress.segments).toEqual(['ok', 'err', 'ok'])
  })

  it('does not wait forever on a page taken off the queue', () => {
    // A cancelled page goes back to idle: it ends the page, neither read nor failed.
    const progress = summarizeOcrAllPages(run(['a', 'b']), statuses({ a: 'done', b: 'idle' }))
    expect(progress.phase).toBe('done')
    expect(progress.read).toBe(1)
    expect(progress.segments).toEqual(['ok', 'off'])
  })

  it('has nothing to show when no page was sent', () => {
    expect(summarizeOcrAllPages(run([], 3), statuses({})).phase).toBe('nothing')
  })
})
