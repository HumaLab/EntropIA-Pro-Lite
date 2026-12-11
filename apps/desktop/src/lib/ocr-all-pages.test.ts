import { describe, expect, it, beforeEach } from 'vitest'
import type { OcrStatus } from './ocr'
import {
  clearOcrAllPagesRun,
  loadOcrAllPagesRun,
  planOcrAllPages,
  reconstructOcrAllPagesRun,
  restoreRememberedOcrAllPagesRun,
  saveOcrAllPagesRun,
  summarizeOcrAllPages,
  type OcrAllPagesRun,
  type PageOcrProbe,
} from './ocr-all-pages'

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
  methods?: Record<string, string>
}): PageOcrProbe {
  const has = (list: string[] | undefined, id: string) => list?.includes(id) ?? false
  const fail = (id: string) => {
    if (has(state.failing, id)) throw new Error('unreadable')
  }
  return {
    hasText: async (id) => (fail(id), has(state.text, id)),
    editedByHand: async (id) => (fail(id), has(state.edited, id)),
    inQueue: async (id) => (fail(id), has(state.queued, id)),
    methodOf: async (id) => {
      fail(id)
      return state.methods?.[id] ?? null
    },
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

    expect(plan.queue).toEqual([])
    expect(plan.skipped).toBe(2)
    // Without a method probe the text cannot be told apart from previous
    // OCR, so it counts there rather than as native.
    expect(plan.skippedByReason).toMatchObject({ previousOcr: 2 })
  })

  it('does not re-queue a blank page the engine already read as empty', async () => {
    // p1 was OCRed and came back with no text (cover/separator/verso): the
    // extraction row exists with empty text, so the probe reports no text
    // but a method. Re-queueing it would re-pay every blank page on each run.
    const plan = await planOcrAllPages(
      [page('p1'), page('p2')],
      probe({ methods: { p1: 'glm_ocr' } })
    )

    expect(plan.queue.map((asset) => asset.id)).toEqual(['p2'])
    expect(plan.skipped).toBe(1)
    expect(plan.skippedByReason).toMatchObject({ previousOcr: 1 })
  })
})

describe('forced OCR over pages with native text (ENT-002)', () => {
  // p1 holds native text, p2 a previous OCRL result, p3 nothing yet.
  const mixed = () => probe({ text: ['p1', 'p2'], methods: { p1: 'native', p2: 'paddle' } })

  it('keeps today’s plan when forcing is off: native and previous OCR stay out', async () => {
    const plan = await planOcrAllPages([page('p1'), page('p2'), page('p3')], mixed())

    expect(plan.queue.map((asset) => asset.id)).toEqual(['p3'])
    expect(plan.skipped).toBe(2)
    expect(plan.skippedByReason).toEqual({
      native: 1,
      previousOcr: 1,
      handEdited: 0,
      queued: 0,
      unreadable: 0,
    })
  })

  it('includes native pages when forcing is on, in light mode', async () => {
    const plan = await planOcrAllPages([page('p1'), page('p2'), page('p3')], mixed(), {
      forceNative: true,
      mode: 'light',
    })

    expect(plan.queue.map((asset) => asset.id)).toEqual(['p1', 'p3'])
    expect(plan.skipped).toBe(1)
    expect(plan.skippedByReason.previousOcr).toBe(1)
  })

  it('never includes hand-corrected or queued pages, even when forcing', async () => {
    const plan = await planOcrAllPages(
      [page('p1'), page('p2'), page('p3')],
      probe({
        text: ['p1', 'p2'],
        methods: { p1: 'native', p2: 'native' },
        edited: ['p1'],
        queued: ['p2'],
      }),
      { forceNative: true, mode: 'high' }
    )

    expect(plan.queue.map((asset) => asset.id)).toEqual(['p3'])
    expect(plan.skippedByReason).toMatchObject({ handEdited: 1, queued: 1 })
  })

  it('lets OCRH replace an OCRL result, but never a previous OCRH', async () => {
    const plan = await planOcrAllPages(
      [page('p1'), page('p2'), page('p3')],
      probe({
        text: ['p1', 'p2'],
        methods: { p1: 'paddle', p2: 'glm_ocr' },
      }),
      { forceNative: true, mode: 'high' }
    )

    expect(plan.queue.map((asset) => asset.id)).toEqual(['p1', 'p3'])
    expect(plan.skippedByReason).toMatchObject({ previousOcr: 1 })
  })

  it('keeps previous OCR out of a forced OCRL run', async () => {
    const plan = await planOcrAllPages(
      [page('p1'), page('p2')],
      probe({ text: ['p1'], methods: { p1: 'paddle' } }),
      { forceNative: true, mode: 'light' }
    )

    expect(plan.queue.map((asset) => asset.id)).toEqual(['p2'])
    expect(plan.skipped).toBe(1)
    expect(plan.skippedByReason).toMatchObject({ previousOcr: 1 })
  })

  it('counts every skipped page by reason', async () => {
    const plan = await planOcrAllPages(
      [page('p1'), page('p2'), page('p3'), page('p4'), page('p5'), page('p6')],
      probe({
        text: ['p1', 'p2', 'p3'],
        methods: { p1: 'native', p2: 'paddle', p3: 'native' },
        edited: ['p3'],
        queued: ['p4'],
        failing: ['p5'],
      }),
      { forceNative: true, mode: 'light' }
    )

    expect(plan.queue.map((asset) => asset.id)).toEqual(['p1', 'p6'])
    expect(plan.skipped).toBe(4)
    expect(plan.skippedByReason).toEqual({
      native: 0,
      previousOcr: 1,
      handEdited: 1,
      queued: 1,
      unreadable: 1,
    })
  })
})
describe('the live state of an "every page" run', () => {
  const run = (assetIds: string[], skipped = 0) => ({
    mode: 'light' as const,
    assetIds,
    skipped,
    skippedByReason: {
      native: 0,
      previousOcr: 0,
      handEdited: 0,
      queued: 0,
      unreadable: 0,
    },
  })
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

describe('rebuilding an "every page" run from the live queue', () => {
  it('returns null when no page of the document has an active task', () => {
    expect(reconstructOcrAllPagesRun(['a', 'b'], new Set())).toBeNull()
    expect(reconstructOcrAllPagesRun([], new Set(['a']))).toBeNull()
  })

  it('keeps the active pages in the document order, without a known engine', () => {
    const rebuilt = reconstructOcrAllPagesRun(['a', 'b', 'c'], new Set(['c', 'a']))

    expect(rebuilt).toMatchObject({
      mode: 'unknown',
      assetIds: ['a', 'c'],
      skipped: 0,
      skippedByReason: {
        native: 0,
        previousOcr: 0,
        handEdited: 0,
        queued: 0,
        unreadable: 0,
      },
    })
  })

  it('follows the rebuilt pages live through their own states', () => {
    const rebuilt = reconstructOcrAllPagesRun(['a', 'b'], ['b'])
    expect(rebuilt).not.toBeNull()
    const progress = summarizeOcrAllPages(
      rebuilt!,
      (id) => ({ a: 'idle', b: 'running' })[id] as OcrStatus | undefined
    )
    // Only the pages the queue still holds belong to the rebuilt run.
    expect(progress.total).toBe(1)
    expect(progress.phase).toBe('running')
    expect(progress.segments).toEqual(['now'])
  })
})

describe('remembering an "every page" run across reopening the document', () => {
  const storedRun = (): OcrAllPagesRun => ({
    mode: 'high',
    assetIds: ['a', 'b', 'c', 'd', 'e'],
    skipped: 1,
    skippedByReason: {
      native: 1,
      previousOcr: 0,
      handEdited: 0,
      queued: 0,
      unreadable: 0,
    },
  })

  beforeEach(() => {
    localStorage.clear()
  })

  it('round-trips the run started here: mode, ordered pages, skipped', () => {
    saveOcrAllPagesRun('item-1', storedRun())

    expect(loadOcrAllPagesRun('item-1')).toEqual(storedRun())
  })

  it('returns null when nothing was remembered, without touching storage', () => {
    expect(loadOcrAllPagesRun('item-1')).toBeNull()
  })

  it('discards a malformed entry instead of rebuilding from it', () => {
    localStorage.setItem('entropia-ocr-all-pages:item-1', 'not json at all')

    expect(loadOcrAllPagesRun('item-1')).toBeNull()
    expect(localStorage.getItem('entropia-ocr-all-pages:item-1')).toBeNull()
  })

  it('discards an entry without a known engine', () => {
    saveOcrAllPagesRun('item-1', { ...storedRun(), mode: 'unknown' } as OcrAllPagesRun)

    // A queue-only fallback is never persisted: without an engine the reopen
    // keeps the neutral reconstruction below instead of a stale total.
    expect(loadOcrAllPagesRun('item-1')).toBeNull()
  })

  it('keeps the run of another document apart', () => {
    saveOcrAllPagesRun('item-1', storedRun())

    expect(loadOcrAllPagesRun('item-2')).toBeNull()
    expect(loadOcrAllPagesRun('item-1')).toEqual(storedRun())
  })

  it('forgets the entry when the run ends or is dismissed', () => {
    saveOcrAllPagesRun('item-1', storedRun())
    clearOcrAllPagesRun('item-1')

    expect(loadOcrAllPagesRun('item-1')).toBeNull()
  })

  it('keeps the full total and the engine while pages are still active', () => {
    const restored = restoreRememberedOcrAllPagesRun(
      storedRun(),
      ['a', 'b', 'c', 'd', 'e'],
      new Set(['d', 'e'])
    )

    // Pages a-c ended while the view was closed, but the total stays the
    // original five and the engine stays the one the run was sent with.
    expect(restored).toMatchObject({ mode: 'high', assetIds: ['a', 'b', 'c', 'd', 'e'] })
  })

  it('counts finished-while-closed pages as read or failed, never waiting', () => {
    const restored = restoreRememberedOcrAllPagesRun(
      storedRun(),
      ['a', 'b', 'c', 'd', 'e'],
      new Set(['e'])
    )
    expect(restored).not.toBeNull()
    const progress = summarizeOcrAllPages(
      restored!,
      (id) =>
        ({
          a: 'done',
          b: 'error',
          c: 'done',
          d: 'done',
          e: 'running',
        })[id] as OcrStatus | undefined
    )
    expect(progress.total).toBe(5)
    expect(progress.phase).toBe('running')
    expect(progress.current).toBe(5)
    expect(progress.read).toBe(3)
    expect(progress.failed).toEqual(['b'])
    expect(progress.segments).toEqual(['ok', 'err', 'ok', 'ok', 'now'])
  })

  it('restores nothing when no page of the run is still active', () => {
    expect(
      restoreRememberedOcrAllPagesRun(storedRun(), ['a', 'b', 'c', 'd', 'e'], new Set())
    ).toBeNull()
  })

  it('ignores pages that are no longer in the document', () => {
    const restored = restoreRememberedOcrAllPagesRun(storedRun(), ['b', 'c', 'd'], new Set(['d']))

    expect(restored).toMatchObject({ mode: 'high', assetIds: ['b', 'c', 'd'] })
  })

  it('restores nothing when no page of the run is left in the document', () => {
    expect(restoreRememberedOcrAllPagesRun(storedRun(), ['x', 'y'], new Set(['x']))).toBeNull()
  })
})
