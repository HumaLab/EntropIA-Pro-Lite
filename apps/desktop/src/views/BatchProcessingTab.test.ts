import { readFileSync } from 'node:fs'
import { resolve } from 'node:path'
import { act, fireEvent, render, screen, waitFor, within } from '@testing-library/svelte'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { get } from 'svelte/store'
import { invoke } from '@tauri-apps/api/core'
import BatchProcessingTab from './BatchProcessingTab.svelte'
import {
  batchStore,
  type BatchCursor,
  type BatchSummary,
  type BatchTaskSummary,
  type BatchUsageEntry,
} from '$lib/batch-processing'
import { LOCAL_ML } from '$lib/capabilities'
import { locale } from '$lib/i18n'

const mockInvoke = vi.mocked(invoke)
const navigate = vi.hoisted(() => vi.fn())
vi.mock('$lib/pane-context', () => ({ getNavigation: () => ({ navigate }) }))

const { storeRef } = vi.hoisted(() => ({
  storeRef: {
    current: {
      collections: {
        findAllWithItemCounts: vi.fn(),
      },
    },
  },
}))

vi.mock('$lib/db', () => ({
  getStore: () => storeRef.current,
  getProcessingInitState: () => ({ summary: null, error: null }),
}))

const COLLECTIONS = [
  { id: 'c1', name: 'Legajo 1', description: null, createdAt: 1, updatedAt: 1 },
  { id: 'c2', name: 'Fotos', description: null, createdAt: 2, updatedAt: 2 },
]

function draftSnapshot() {
  return {
    id: 'b-draft',
    requestId: 'req-1',
    origin: 'user',
    state: 'preparing',
    desiredState: 'pause',
    operations: ['ocr'],
    planningCursor: 0,
    planningDone: false,
    revision: 0,
    priority: 0,
    createdAt: 1,
    updatedAt: 1,
    startedAt: null,
    finishedAt: null,
    lastError: null,
    membersTotal: 4,
    membersClassified: 1,
    progressDone: 0,
    progressTotal: null,
    progressUnknownTasks: 0,
    tasksByState: [],
    tasksByKind: [],
    collections: [{ id: 'c1', name: 'Legajo 1' }],
  }
}

function runningSnapshot() {
  return {
    ...draftSnapshot(),
    id: 'b-run',
    state: 'running',
    desiredState: 'run',
    planningDone: true,
    revision: 2,
    priority: 0,
    membersClassified: 4,
    progressDone: 7,
    progressTotal: 10,
    progressUnknownTasks: 0,
    tasksByState: [
      { name: 'pending', count: 1 },
      { name: 'failed', count: 1 },
      { name: 'succeeded', count: 2 },
    ],
    tasksByKind: [{ name: 'ocr', count: 4 }],
  }
}

function failedTask() {
  return {
    taskId: 'ocr-a9',
    kind: 'ocr',
    assetId: 'a9',
    state: 'failed',
    stage: '',
    progressDone: 0,
    progressTotal: 1,
    outcome: '',
    attemptCount: 3,
    retryCycle: 0,
    nextRetryAt: null,
    errorCode: 'corrupt_pdf',
    errorMessage: 'encrypted and locked',
    updatedAt: 5,
    requestState: 'active',
    dependencyTaskId: null,
  }
}

function taskDetail() {
  const { requestState: _state, dependencyTaskId: _dependency, ...summary } = failedTask()
  return {
    ...summary,
    checkpoints: [],
    attempts: [
      {
        attemptNumber: 3,
        leaseEpoch: 1,
        startedAt: 1_000,
        finishedAt: 2_500,
        outcome: 'failed',
        retryable: true,
        errorCode: 'corrupt_pdf',
        errorMessage: null,
      },
    ],
    sharedWithBatches: ['b-run'],
  }
}

function bibliographyTask(taskId: string, itemsSeen: number | null, remoteTotal: number | null) {
  return {
    taskId,
    kind: 'bibliography_sync',
    assetId: `library-${taskId}`,
    domain: 'bibliography',
    subjectKind: 'library',
    subjectId: `library-${taskId}`,
    state: 'running',
    stage: '',
    progressDone: 1,
    progressTotal: 0,
    itemsSeen,
    remoteTotal,
    outcome: '',
    attemptCount: 1,
    retryCycle: 0,
    nextRetryAt: null,
    errorCode: null,
    errorMessage: null,
    updatedAt: 5,
    requestState: 'active',
    dependencyTaskId: null,
  }
}

beforeEach(() => {
  storeRef.current.collections.findAllWithItemCounts
    .mockReset()
    .mockResolvedValue(COLLECTIONS.map((collection) => ({ ...collection, itemCount: 3 })))
  mockInvoke.mockImplementation(async (command: string) => {
    switch (command) {
      case 'processing_list_batches':
        return { batches: [], nextCursor: null }
      default:
        return undefined
    }
  })
})

afterEach(() => {
  batchStore.destroy()
  vi.useRealTimers()
  vi.clearAllMocks()
})

describe('batch list loading', () => {
  type Page = { batches: BatchSummary[]; nextCursor: BatchCursor | null }
  type ListArgs = { states: string[]; cursorId: string | null }
  const empty: Page = { batches: [], nextCursor: null }
  const active = vi.fn<() => Promise<Page>>()
  const history = vi.fn<(args: ListArgs) => Promise<Page>>()

  function deferredPage() {
    let resolve!: (page: Page) => void
    const promise = new Promise<Page>((done) => (resolve = done))
    return { promise, resolve }
  }

  function page(id: string, state: string, nextCursor: BatchCursor | null = null): Page {
    return {
      batches: [
        { ...runningSnapshot(), id, state, activeUnits: 0, failedUnits: 0, succeededUnits: 4 },
      ],
      nextCursor,
    }
  }

  beforeEach(async () => {
    // The app-wide indicator may already own the store when this tab opens.
    // Complete bootstrap separately so these counts concern the tab's own reads.
    await batchStore.initialize()
    active.mockReset().mockResolvedValue(empty)
    history.mockReset().mockResolvedValue(empty)
    mockInvoke.mockImplementation(async (command, args) => {
      if (command !== 'processing_list_batches') return undefined
      const request = args as ListArgs
      return request.states.includes('completed') ? history(request) : active()
    })
  })

  it('requests each initial list once and does not show empty states before they resolve', async () => {
    const pending = deferredPage()
    active.mockReturnValue(pending.promise)
    history.mockReturnValue(pending.promise)
    render(BatchProcessingTab)

    expect(storeRef.current.collections.findAllWithItemCounts).toHaveBeenCalledTimes(1)
    expect.soft(active).toHaveBeenCalledTimes(1)
    expect.soft(history).toHaveBeenCalledTimes(1)
    expect.soft(screen.queryAllByText('Sin trabajo pendiente')).toHaveLength(0)

    await act(() => pending.resolve(empty))
    expect(screen.getAllByText('Sin trabajo pendiente')).toHaveLength(2)
  })

  it.each(['history', 'active'] as const)(
    'shows %s at 10 ms without waiting for the other list at 1000 ms',
    async (first) => {
      vi.useFakeTimers()
      const pendingActive = deferredPage()
      const pendingHistory = deferredPage()
      active.mockReturnValue(pendingActive.promise)
      history.mockReturnValue(pendingHistory.promise)
      setTimeout(
        () => pendingActive.resolve(page('active-batch', 'running')),
        first === 'active' ? 10 : 1000
      )
      setTimeout(
        () => pendingHistory.resolve(page('historic-batch', 'completed')),
        first === 'history' ? 10 : 1000
      )
      render(BatchProcessingTab)
      const [fast, slow] =
        first === 'history'
          ? ['historic-batch', 'active-batch']
          : ['active-batch', 'historic-batch']

      await act(() => vi.advanceTimersByTimeAsync(10))
      expect.soft(screen.queryByText(fast)).toBeInTheDocument()
      expect(screen.queryByText(slow)).not.toBeInTheDocument()

      await act(() => vi.advanceTimersByTimeAsync(990))
      expect(screen.getByText(fast)).toBeInTheDocument()
      expect(screen.getByText(slow)).toBeInTheDocument()
    }
  )

  it('renders ready history even while the next live refresh is pending', async () => {
    const initial = deferredPage()
    const refreshed = deferredPage()
    history.mockReturnValueOnce(initial.promise).mockReturnValueOnce(refreshed.promise)
    render(BatchProcessingTab)
    await batchStore.refresh()

    await act(() => initial.resolve(page('initial-history', 'completed')))
    expect.soft(screen.queryByText('initial-history')).toBeInTheDocument()

    await act(() => refreshed.resolve(page('refreshed-history', 'completed')))
    expect(screen.getByText('refreshed-history')).toBeInTheDocument()
    expect(screen.queryByText('initial-history')).not.toBeInTheDocument()
  })

  it('keeps the latest live results when the initial requests finish later', async () => {
    const oldActive = deferredPage()
    const oldHistory = deferredPage()
    active.mockReturnValue(oldActive.promise)
    history.mockReturnValue(oldHistory.promise)
    render(BatchProcessingTab)

    active.mockResolvedValue(page('current-active', 'running'))
    history.mockResolvedValue(page('current-history', 'completed'))
    await batchStore.refresh()
    expect(await screen.findByText('current-active')).toBeInTheDocument()
    expect(await screen.findByText('current-history')).toBeInTheDocument()

    await act(async () => {
      oldActive.resolve(page('old-active', 'running'))
      oldHistory.resolve(page('old-history', 'completed'))
      // Drain the promise chains before checking that neither response rendered.
      await new Promise<void>((resolve) => setTimeout(resolve, 0))
    })
    expect.soft(screen.queryByText('old-active')).not.toBeInTheDocument()
    expect.soft(screen.queryByText('old-history')).not.toBeInTheDocument()
    expect.soft(screen.queryByText('current-active')).toBeInTheDocument()
    expect(screen.queryByText('current-history')).toBeInTheDocument()
  })

  it('keeps cursor pagination without appending a page from a previous history', async () => {
    const pending = deferredPage()
    const refreshed = deferredPage()
    const oldFirst = page('old-first', 'completed', { id: 'old-first', createdAt: 4 })
    const currentFirst = page('current-first', 'completed', { id: 'current-first', createdAt: 8 })
    history.mockImplementation(({ cursorId }) => {
      if (cursorId === 'old-first') return pending.promise
      if (cursorId === 'current-first') return Promise.resolve(page('current-next', 'completed'))
      return Promise.resolve(cursorId === null ? oldFirst : empty)
    })
    render(BatchProcessingTab)

    const loadMore = await screen.findByRole('button', { name: 'Cargar más' })
    history.mockReturnValueOnce(refreshed.promise)
    await batchStore.refresh()
    // The refresh is pending, so pagination still uses the visible page's cursor.
    await fireEvent.click(loadMore)
    expect(loadMore).toBeDisabled()
    expect(history).toHaveBeenLastCalledWith({
      states: ['completed', 'completed_with_errors', 'cancelled'],
      cursorId: 'old-first',
      cursorCreatedAt: 4,
      limit: 20,
    })

    await act(() => refreshed.resolve(currentFirst))
    expect(await screen.findByText('current-first')).toBeInTheDocument()
    await act(() =>
      pending.resolve(page('old-next', 'completed', { id: 'old-next', createdAt: 3 }))
    )
    expect.soft(screen.queryByText('old-next')).not.toBeInTheDocument()
    expect(screen.queryByText('old-first')).not.toBeInTheDocument()

    await fireEvent.click(screen.getByRole('button', { name: 'Cargar más' }))
    expect.soft(history).toHaveBeenLastCalledWith({
      states: ['completed', 'completed_with_errors', 'cancelled'],
      cursorId: 'current-first',
      cursorCreatedAt: 8,
      limit: 20,
    })
    const table = screen.getByRole('table', { name: 'Historial de lotes' })
    expect(
      within(table)
        .getAllByRole('button')
        .map((button) => button.textContent?.trim())
    ).toEqual(['current-first', 'current-next'])
    expect(screen.queryByRole('button', { name: 'Cargar más' })).not.toBeInTheDocument()
  })
})

describe('BatchProcessingTab batch controls', () => {
  it('shows the localized kept-original warning on a succeeded OCR correction row', async () => {
    mockInvoke.mockImplementation(async (command: string) => {
      if (command === 'processing_list_batches') return { batches: [], nextCursor: null }
      if (command === 'processing_get_batch') return runningSnapshot()
      if (command === 'processing_list_tasks') {
        const correction = {
          ...failedTask(),
          taskId: 'correction-rejected',
          kind: 'ocr_correction',
          state: 'succeeded',
          outcome: 'correction_rejected:deleted',
          errorCode: null,
          errorMessage: null,
        }
        return {
          tasks: [
            correction,
            { ...correction, taskId: 'correction-written', outcome: 'corrected' },
            {
              ...failedTask(),
              taskId: 'correction-provider-failed',
              kind: 'ocr_correction',
              errorCode: 'ocr_correction_failed',
              errorMessage: 'provider unavailable',
            },
          ],
          nextCursor: null,
        }
      }
      return undefined
    })
    render(BatchProcessingTab)
    batchStore.requestFocus('b-run')

    const message = 'La corrección borró buena parte del texto; se conservó el original.'
    const warning = await screen.findByText(message)
    const row = warning.closest<HTMLElement>('[role="row"]')
    expect(row).not.toBeNull()
    expect(within(row!).getByText('Completados')).toBeInTheDocument()
    expect(screen.getAllByText(message)).toHaveLength(1)
    expect(screen.queryByText('correction_rejected:deleted')).not.toBeInTheDocument()
  })

  it('analyzes the selected collections and offers to start the draft', async () => {
    mockInvoke.mockImplementation(async (command: string, ...rest: unknown[]) => {
      const args = rest[0] as Record<string, unknown> | undefined
      if (command === 'processing_list_batches') return { batches: [], nextCursor: null }
      if (command === 'processing_prepare') {
        expect(args?.['collectionIds']).toEqual(['c1'])
        expect(args?.['operations']).toEqual(['ocr', 'embeddings'])
        return { batchId: 'b-draft', created: true, members: 4 }
      }
      if (command === 'processing_get_batch') return draftSnapshot()
      return undefined
    })
    render(BatchProcessingTab)

    await screen.findByText('Legajo 1')
    await fireEvent.click(screen.getByText('Legajo 1'))
    await fireEvent.click(screen.getByRole('button', { name: 'Analizar selección' }))

    expect(await screen.findByRole('button', { name: 'Iniciar lote' })).toBeDisabled()
  })

  it.runIf(!LOCAL_ML)(
    'without an OpenRouter key the analyze button is off and says why',
    async () => {
      mockInvoke.mockImplementation(async (command: string) => {
        if (command === 'processing_list_batches') return { batches: [], nextCursor: null }
        if (command === 'settings_get') return null
        return undefined
      })
      render(BatchProcessingTab)

      await screen.findByText('Legajo 1')
      await fireEvent.click(screen.getByText('Legajo 1'))

      const analyze = screen.getByRole('button', { name: 'Analizar selección' })
      await waitFor(() => expect(analyze).toBeDisabled())
      expect(analyze.closest('[data-tooltip]')).toHaveAttribute(
        'data-tooltip',
        expect.stringContaining('Primero cargá tu API key de OpenRouter')
      )

      // OCR alone goes through GLM, not OpenRouter: unticking the rest frees the button.
      await fireEvent.click(screen.getByRole('checkbox', { name: 'Embeddings' }))
      await waitFor(() => expect(analyze).toBeEnabled())
    }
  )

  it('sends entities when asked and says how many documents will go through it', async () => {
    mockInvoke.mockImplementation(async (command: string, ...rest: unknown[]) => {
      const args = rest[0] as Record<string, unknown> | undefined
      if (command === 'processing_list_batches') return { batches: [], nextCursor: null }
      if (command === 'processing_prepare') {
        expect(args?.['operations']).toEqual(['ocr', 'embeddings', 'ner'])
        return { batchId: 'b-draft', created: true, members: 4 }
      }
      if (command === 'processing_get_batch')
        return {
          ...draftSnapshot(),
          operations: ['embeddings', 'ner', 'ocr'],
          planningDone: true,
          tasksByKind: [{ name: 'ner', count: 3 }],
        }
      return undefined
    })
    render(BatchProcessingTab)

    await screen.findByText('Legajo 1')
    await fireEvent.click(screen.getByText('Legajo 1'))
    const ner = screen.getByRole('checkbox', { name: 'Entidades' })
    expect(ner).not.toBeChecked()
    await fireEvent.click(ner)
    await fireEvent.click(screen.getByRole('button', { name: 'Analizar selección' }))

    expect(
      await screen.findByText(/3 documentos pasan por la búsqueda de entidades\./)
    ).toBeInTheDocument()
  })

  it('says what the analysis decided once planning ends, leaving out PDF containers', async () => {
    mockInvoke.mockImplementation(async (command: string) => {
      if (command === 'processing_list_batches') return { batches: [], nextCursor: null }
      if (command === 'processing_prepare') return { batchId: 'b-draft', created: true, members: 7 }
      if (command === 'processing_get_batch')
        return {
          ...draftSnapshot(),
          planningDone: true,
          membersTotal: 7,
          membersClassified: 7,
          membersByClassification: [
            { name: 'admitted', count: 2 },
            { name: 'already_done', count: 4 },
            { name: 'parent_has_pages', count: 1 },
          ],
          tasksByKind: [{ name: 'ocr', count: 2 }],
        }
      return undefined
    })
    render(BatchProcessingTab)

    await screen.findByText('Legajo 1')
    await fireEvent.click(screen.getByText('Legajo 1'))
    await fireEvent.click(screen.getByRole('button', { name: 'Analizar selección' }))

    expect(
      await screen.findByText('Análisis listo: 2 para procesar · 4 ya procesados.')
    ).toBeInTheDocument()
    expect(screen.queryByText(/Analizando selección/)).not.toBeInTheDocument()
    expect(screen.queryByText(/7\/7/)).not.toBeInTheDocument()
  })

  it('names skipped documents and says when nothing is left to process', async () => {
    let classes = [
      { name: 'already_done', count: 1 },
      { name: 'unsupported_type', count: 2 },
    ]
    mockInvoke.mockImplementation(async (command: string) => {
      if (command === 'processing_list_batches') return { batches: [], nextCursor: null }
      if (command === 'processing_prepare') return { batchId: 'b-draft', created: true, members: 3 }
      if (command === 'processing_get_batch')
        return {
          ...draftSnapshot(),
          planningDone: true,
          membersClassified: 3,
          membersByClassification: classes,
        }
      return undefined
    })
    render(BatchProcessingTab)

    await screen.findByText('Legajo 1')
    await fireEvent.click(screen.getByText('Legajo 1'))
    await fireEvent.click(screen.getByRole('button', { name: 'Analizar selección' }))
    expect(
      await screen.findByText('Análisis listo: 1 ya procesado · 2 omitidos.')
    ).toBeInTheDocument()

    classes = [{ name: 'parent_has_pages', count: 1 }]
    await fireEvent.click(screen.getByRole('button', { name: 'Descartar borrador' }))
    await fireEvent.click(screen.getByRole('button', { name: 'Analizar selección' }))
    expect(await screen.findByText('Análisis listo: no hay nada que procesar.')).toBeInTheDocument()
  })

  it('excludes native-text pages by default and sends them only when asked', async () => {
    const sent: unknown[] = []
    mockInvoke.mockImplementation(async (command: string, ...rest: unknown[]) => {
      const args = rest[0] as Record<string, unknown> | undefined
      if (command === 'processing_list_batches') return { batches: [], nextCursor: null }
      if (command === 'processing_prepare') {
        sent.push(args?.['operations'])
        return { batchId: 'b-draft', created: true, members: 4 }
      }
      if (command === 'processing_get_batch')
        return { ...draftSnapshot(), operations: ['embeddings', 'ocr', 'ocr_include_native'] }
      return undefined
    })
    render(BatchProcessingTab)

    await screen.findByText('Legajo 1')
    await fireEvent.click(screen.getByText('Legajo 1'))
    const native = screen.getByRole('checkbox', { name: 'Incluir texto nativo' })
    expect(native).not.toBeChecked()
    // The option only refines OCR: without OCR it cannot be chosen.
    await fireEvent.click(screen.getByRole('checkbox', { name: 'OCR' }))
    expect(native).toBeDisabled()
    await fireEvent.click(screen.getByRole('checkbox', { name: 'OCR' }))
    expect(native).toBeEnabled()
    await fireEvent.click(native)
    await fireEvent.click(screen.getByRole('button', { name: 'Analizar selección' }))

    await vi.waitFor(() => expect(sent).toHaveLength(1))
    expect(sent[0]).toEqual(['ocr', 'ocr_include_native', 'embeddings'])
  })

  it('sends triples when asked and says how many documents will go through it', async () => {
    mockInvoke.mockImplementation(async (command: string, ...rest: unknown[]) => {
      const args = rest[0] as Record<string, unknown> | undefined
      if (command === 'processing_list_batches') return { batches: [], nextCursor: null }
      if (command === 'processing_prepare') {
        expect(args?.['operations']).toEqual(['ocr', 'embeddings', 'triples'])
        return { batchId: 'b-draft', created: true, members: 4 }
      }
      if (command === 'processing_get_batch')
        return {
          ...draftSnapshot(),
          operations: ['embeddings', 'ocr', 'triples'],
          planningDone: true,
          tasksByKind: [{ name: 'triples', count: 2 }],
        }
      return undefined
    })
    render(BatchProcessingTab)

    await screen.findByText('Legajo 1')
    await fireEvent.click(screen.getByText('Legajo 1'))
    const triples = screen.getByRole('checkbox', { name: 'Tripletes' })
    expect(triples).not.toBeChecked()
    await fireEvent.click(triples)
    await fireEvent.click(screen.getByRole('button', { name: 'Analizar selección' }))

    expect(
      await screen.findByText(/2 documentos pasan por la extracción de tripletes\./)
    ).toBeInTheDocument()
  })

  it('keeps watching the draft until background planning finishes', async () => {
    // processing_prepare returns as soon as the batch row exists; classifying
    // its members and flipping planning_done happens on the supervisor thread
    // afterwards, and no event announces it. The tab has to keep looking.
    vi.useFakeTimers()
    // At mount there is no work at all, so nothing is polling yet — that is
    // precisely the state the draft has to wake up from.
    let prepared = false
    let planningDone = false
    mockInvoke.mockImplementation(async (command: string, ...rest: unknown[]) => {
      const args = rest[0] as Record<string, unknown> | undefined
      if (command === 'processing_list_batches') {
        const states = args?.['states']
        const wantsActive = Array.isArray(states) && states.includes('preparing')
        if (!wantsActive || !prepared) return { batches: [], nextCursor: null }
        return {
          batches: [
            {
              id: 'b-draft',
              state: planningDone ? 'ready' : 'preparing',
              desiredState: 'pause',
              operations: ['ocr'],
              revision: 0,
              createdAt: 1,
              updatedAt: 1,
              activeUnits: 0,
              failedUnits: 0,
              succeededUnits: 0,
            },
          ],
          nextCursor: null,
        }
      }
      if (command === 'processing_prepare') {
        prepared = true
        return { batchId: 'b-draft', created: true, members: 4 }
      }
      if (command === 'processing_get_batch') {
        return planningDone
          ? {
              ...draftSnapshot(),
              state: 'ready',
              planningDone: true,
              planningCursor: 4,
              membersClassified: 4,
            }
          : draftSnapshot()
      }
      return undefined
    })
    render(BatchProcessingTab)

    await screen.findByText('Legajo 1')
    await fireEvent.click(screen.getByText('Legajo 1'))
    await fireEvent.click(screen.getByRole('button', { name: 'Analizar selección' }))
    expect(await screen.findByRole('button', { name: 'Iniciar lote' })).toBeDisabled()

    planningDone = true
    await vi.advanceTimersByTimeAsync(3000)

    await waitFor(() => expect(screen.getByRole('button', { name: 'Iniciar lote' })).toBeEnabled())
    vi.useRealTimers()
  })

  it('starts the draft and opens its detail', async () => {
    mockInvoke.mockImplementation(async (command: string) => {
      if (command === 'processing_list_batches') return { batches: [], nextCursor: null }
      if (command === 'processing_prepare') return { batchId: 'b-draft', created: true, members: 4 }
      if (command === 'processing_get_batch')
        return { ...draftSnapshot(), state: 'ready', planningDone: true }
      if (command === 'processing_start') return runningSnapshot()
      if (command === 'processing_list_tasks') return { tasks: [failedTask()], nextCursor: null }
      return undefined
    })
    render(BatchProcessingTab)

    await screen.findByText('Legajo 1')
    await fireEvent.click(screen.getByText('Legajo 1'))
    await fireEvent.click(screen.getByRole('button', { name: 'Analizar selección' }))
    await fireEvent.click(await screen.findByText('Iniciar lote'))

    expect(mockInvoke).toHaveBeenCalledWith(
      'processing_start',
      expect.objectContaining({ batchId: 'b-draft' })
    )
    await screen.findByText('Detalle del lote')
  })

  it('renders durable page/chunk progress with settled tasks as a secondary readout', async () => {
    const running = runningSnapshot()
    mockInvoke.mockImplementation(async (command: string, ...rest: unknown[]) => {
      const args = rest[0] as { states?: string[] } | undefined
      if (command === 'processing_list_batches') {
        if (!args?.states?.includes('running')) return { batches: [], nextCursor: null }
        return {
          batches: [
            {
              id: 'b-run',
              state: 'running',
              desiredState: 'run',
              operations: ['ocr'],
              revision: 2,
              createdAt: 1,
              updatedAt: 2,
              activeUnits: 1,
              failedUnits: 1,
              succeededUnits: 2,
            },
          ],
          nextCursor: null,
        }
      }
      if (command === 'processing_get_batch') return running
      if (command === 'processing_list_tasks') return { tasks: [failedTask()], nextCursor: null }
      return undefined
    })
    render(BatchProcessingTab)

    await fireEvent.click(await screen.findByText('b-run'))

    expect(
      await screen.findByRole('progressbar', {
        name: '7 de 10 páginas o fragmentos procesados',
      })
    ).toHaveAttribute('aria-valuenow', '70')
    // Settled tasks are the stats line's to count; the unit total is the one
    // readout it cannot give.
    expect(screen.getByText('7 de 10 páginas o fragmentos procesados')).toBeInTheDocument()
    expect(screen.queryByText('3 de 4 resueltos')).toBeNull()
  })

  it('labels known and unknown bibliography totals without presenting unknown work as 0/0', async () => {
    const bibliography = {
      ...draftSnapshot(),
      id: 'b-bibliography',
      origin: 'bibliography',
      state: 'running',
      desiredState: 'run',
      operations: ['bibliography_sync'],
      planningDone: true,
      // A stale/mismatched read model must not promote bibliography's
      // page-count numerator over its remote item-count denominator.
      progressDone: 1,
      progressTotal: 100,
      progressUnknownTasks: 0,
      tasksByState: [{ name: 'running', count: 2 }],
      tasksByKind: [{ name: 'bibliography_sync', count: 2 }],
      collections: [],
    }
    mockInvoke.mockImplementation(async (command: string, ...rest: unknown[]) => {
      const args = rest[0] as { states?: string[] } | undefined
      if (command === 'processing_list_batches') {
        if (!args?.states?.includes('running')) return { batches: [], nextCursor: null }
        return {
          batches: [
            {
              id: bibliography.id,
              state: 'running',
              desiredState: 'run',
              operations: ['bibliography_sync'],
              revision: 1,
              createdAt: 1,
              updatedAt: 2,
              activeUnits: 2,
              failedUnits: 0,
              succeededUnits: 0,
            },
          ],
          nextCursor: null,
        }
      }
      if (command === 'processing_get_batch') return bibliography
      if (command === 'processing_list_tasks') {
        return {
          tasks: [bibliographyTask('known', 25, 50), bibliographyTask('unknown', 3, null)],
          nextCursor: null,
        }
      }
      return undefined
    })
    render(BatchProcessingTab)

    await fireEvent.click(await screen.findByText('b-bibliography'))

    expect(await screen.findByRole('progressbar', { name: '0 de 2 resueltos' })).toHaveAttribute(
      'aria-valuenow',
      '0'
    )
    expect(
      screen.queryByRole('progressbar', {
        name: '1 de 100 páginas o fragmentos procesados',
      })
    ).not.toBeInTheDocument()
    expect(await screen.findByLabelText('25 de 50 registros sincronizados')).toBeInTheDocument()
    expect(
      screen.getByLabelText('3 registros sincronizados; total remoto desconocido')
    ).toBeInTheDocument()
    expect(
      screen.getByText('Tareas con total de páginas o fragmentos aún desconocido: 2.')
    ).toBeInTheDocument()
    expect(screen.queryByText('0/0')).not.toBeInTheDocument()
  })

  it('drops the unknown-total line once every unit is settled', async () => {
    const done = {
      ...draftSnapshot(),
      id: 'b-done',
      origin: 'bibliography',
      state: 'completed',
      desiredState: 'run',
      operations: ['bibliography_sync'],
      planningDone: true,
      progressDone: 0,
      progressTotal: 0,
      progressUnknownTasks: 1,
      tasksByState: [{ name: 'succeeded', count: 1 }],
      tasksByKind: [{ name: 'bibliography_sync', count: 1 }],
      collections: [],
    }
    mockInvoke.mockImplementation(async (command: string, ...rest: unknown[]) => {
      const args = rest[0] as { states?: string[] } | undefined
      if (command === 'processing_list_batches') {
        if (!args?.states?.includes('completed')) return { batches: [], nextCursor: null }
        return {
          batches: [
            {
              id: done.id,
              state: 'completed',
              desiredState: 'run',
              operations: ['bibliography_sync'],
              revision: 1,
              createdAt: 1,
              updatedAt: 2,
              activeUnits: 0,
              failedUnits: 0,
              succeededUnits: 1,
            },
          ],
          nextCursor: null,
        }
      }
      if (command === 'processing_get_batch') return done
      if (command === 'processing_list_tasks') {
        return { tasks: [bibliographyTask('unknown', 3, null)], nextCursor: null }
      }
      return undefined
    })
    render(BatchProcessingTab)

    await fireEvent.click(await screen.findByText('b-done'))

    expect(await screen.findByRole('progressbar', { name: '1 de 1 resueltos' })).toBeInTheDocument()
    expect(screen.queryByText(/aún desconocido/)).not.toBeInTheDocument()
  })

  it('pauses a running batch with its revision', async () => {
    const running = runningSnapshot()
    mockInvoke.mockImplementation(async (command: string) => {
      if (command === 'processing_list_batches') {
        return {
          batches: [
            {
              id: 'b-run',
              state: 'running',
              desiredState: 'run',
              operations: ['ocr'],
              revision: 2,
              createdAt: 1,
              updatedAt: 2,
              activeUnits: 1,
              failedUnits: 1,
              succeededUnits: 2,
            },
          ],
          nextCursor: null,
        }
      }
      if (command === 'processing_get_batch') return running
      if (command === 'processing_list_tasks') return { tasks: [failedTask()], nextCursor: null }
      if (command === 'processing_control') return { affected: 1, snapshot: running }
      return undefined
    })
    render(BatchProcessingTab)

    const pause = await screen.findByRole('button', { name: 'Pausar' })
    await fireEvent.click(pause)

    expect(mockInvoke).toHaveBeenCalledWith(
      'processing_control',
      expect.objectContaining({
        request: expect.objectContaining({
          action: 'pause',
          batchId: 'b-run',
          expectedRevision: 2,
        }),
      })
    )
  })

  it.each([
    { state: 'running', configurationBlockedTasks: 1, failed: 0, label: 'Reintentar' },
    { state: 'running', configurationBlockedTasks: 0, failed: 0, label: null },
    { state: 'running', configurationBlockedTasks: 0, failed: 1, label: 'Reintentar fallidos' },
    { state: 'cancelling', configurationBlockedTasks: 1, failed: 0, label: null },
    { state: 'cancelled', configurationBlockedTasks: 1, failed: 0, label: null },
  ])(
    'offers the right batch Retry for $state ($configurationBlockedTasks blocked by configuration, $failed failed)',
    async ({ state, configurationBlockedTasks, failed, label }) => {
      const snapshot = {
        ...runningSnapshot(),
        state,
        configurationBlockedTasks,
        tasksByState: [
          { name: 'blocked', count: 2 },
          { name: 'failed', count: failed },
        ],
      }
      mockInvoke.mockImplementation(async (command, args) => {
        if (command === 'processing_list_batches') {
          const states = args && 'states' in args ? args.states : undefined
          return {
            batches:
              Array.isArray(states) && states.includes(state)
                ? [{ ...snapshot, activeUnits: 2, failedUnits: failed, succeededUnits: 0 }]
                : [],
            nextCursor: null,
          }
        }
        if (command === 'processing_get_batch') return snapshot
        if (command === 'processing_list_tasks') return { tasks: [], nextCursor: null }
        if (command === 'processing_retry') return { reopened: 1, operationId: 'req-x' }
        return undefined
      })
      render(BatchProcessingTab)
      await fireEvent.click(await screen.findByRole('button', { name: /^b-run/ }))
      await screen.findByText('Detalle del lote')

      if (label === null) {
        expect(screen.queryByRole('button', { name: /^Reintentar/ })).not.toBeInTheDocument()
        expect(mockInvoke).not.toHaveBeenCalledWith('processing_retry', expect.anything())
        return
      }
      await fireEvent.click(await screen.findByRole('button', { name: label }))
      expect(mockInvoke).toHaveBeenCalledWith(
        'processing_retry',
        expect.objectContaining({ batchId: 'b-run', taskId: null, failedOnly: true })
      )
    }
  )

  it('retries one failed unit without touching the rest', async () => {
    const running = runningSnapshot()
    mockInvoke.mockImplementation(async (command: string) => {
      if (command === 'processing_list_batches') return { batches: [], nextCursor: null }
      if (command === 'processing_prepare') return { batchId: 'b-draft', created: true, members: 4 }
      if (command === 'processing_get_batch')
        return running.id === 'b-run' ? running : draftSnapshot()
      if (command === 'processing_start') return running
      if (command === 'processing_list_tasks') return { tasks: [failedTask()], nextCursor: null }
      if (command === 'processing_get_task') return taskDetail()
      if (command === 'processing_retry') return { reopened: 1, operationId: 'req-x' }
      return undefined
    })
    render(BatchProcessingTab)

    await screen.findByText('Legajo 1')
    await fireEvent.click(screen.getByText('Legajo 1'))
    await fireEvent.click(screen.getByRole('button', { name: 'Analizar selección' }))
    await fireEvent.click(await screen.findByText('Iniciar lote'))
    // Retry still lives inside the unit's own detail, next to the failure.
    await fireEvent.click(await screen.findByRole('button', { name: 'Ver intentos de OCR · a9' }))
    await fireEvent.click(await screen.findByText('Reintentar'))

    await waitFor(() => {
      expect(mockInvoke).toHaveBeenCalledWith(
        'processing_retry',
        expect.objectContaining({ batchId: 'b-run', taskId: 'ocr-a9' })
      )
    })
  })

  it('does not offer pause or resume while cancellation is converging', async () => {
    mockInvoke.mockImplementation(async (command: string) => {
      if (command === 'processing_list_batches') {
        return {
          batches: [
            {
              id: 'b-cancelling',
              state: 'cancelling',
              desiredState: 'cancel',
              operations: ['ocr'],
              revision: 3,
              createdAt: 1,
              updatedAt: 3,
              activeUnits: 1,
              failedUnits: 0,
              succeededUnits: 0,
            },
          ],
          nextCursor: null,
        }
      }
      return undefined
    })
    render(BatchProcessingTab)

    await screen.findAllByText('b-cancelling')
    expect(screen.queryByRole('button', { name: 'Pausar' })).not.toBeInTheDocument()
    expect(screen.queryByRole('button', { name: 'Reanudar' })).not.toBeInTheDocument()
  })

  it('offers to start a prepared draft that outlived its panel', async () => {
    // The draft panel is component state: reload the app, or leave the tab, and
    // a batch prepared but never started is only reachable through the active
    // list. Without a resume there, its only exit is cancellation.
    mockInvoke.mockImplementation(async (command: string) => {
      if (command === 'processing_list_batches') {
        return {
          batches: [
            {
              id: 'b-ready',
              state: 'ready',
              desiredState: 'pause',
              operations: ['ocr'],
              revision: 0,
              createdAt: 1,
              updatedAt: 2,
              activeUnits: 0,
              failedUnits: 0,
              succeededUnits: 0,
            },
          ],
          nextCursor: null,
        }
      }
      if (command === 'processing_get_batch') return draftSnapshot()
      return undefined
    })
    render(BatchProcessingTab)

    await screen.findAllByText('b-ready')
    await fireEvent.click(screen.getByRole('button', { name: 'Reanudar' }))

    await waitFor(() => {
      expect(mockInvoke).toHaveBeenCalledWith(
        'processing_control',
        expect.objectContaining({
          request: expect.objectContaining({ action: 'resume', batchId: 'b-ready' }),
        })
      )
    })
  })

  it('shows the batch priority and changes it through a fenced request', async () => {
    const running = { ...runningSnapshot(), priority: 2 }
    let priorityArg: unknown = null
    mockInvoke.mockImplementation(async (command: string, ...rest: unknown[]) => {
      if (command === 'processing_list_batches') {
        return {
          batches: [
            {
              id: 'b-run',
              state: 'running',
              desiredState: 'run',
              operations: ['ocr'],
              revision: 2,
              priority: 2,
              createdAt: 1,
              updatedAt: 2,
              activeUnits: 1,
              failedUnits: 0,
              succeededUnits: 0,
            },
          ],
          nextCursor: null,
        }
      }
      if (command === 'processing_get_batch') return running
      if (command === 'processing_list_tasks') return { tasks: [failedTask()], nextCursor: null }
      if (command === 'processing_set_priority') {
        priorityArg = (rest[0] as { request: unknown }).request
        running.priority = 0
        return running
      }
      return undefined
    })
    render(BatchProcessingTab)

    const [firstRow] = await screen.findAllByText('b-run')
    if (!firstRow) throw new Error('expected a batch row')
    await fireEvent.click(firstRow)

    const trigger = await screen.findByRole('button', { name: 'Prioridad Interactiva' })
    expect(screen.queryByText('Prioridad: Interactiva')).not.toBeInTheDocument()
    await fireEvent.click(trigger)
    await fireEvent.click(screen.getByRole('menuitemradio', { name: 'Fondo' }))

    await waitFor(() => {
      expect(priorityArg).toEqual({ batchId: 'b-run', priority: 0, expectedRevision: 2 })
    })
    expect(await screen.findByRole('button', { name: 'Prioridad Fondo' })).toBeInTheDocument()
    expect(screen.queryByText('Prioridad: Fondo')).not.toBeInTheDocument()
  })

  it('keeps the static priority line, with no dropdown, once the batch is terminal', async () => {
    const done = {
      ...runningSnapshot(),
      id: 'b-done',
      state: 'completed',
      priority: 0,
    }
    mockInvoke.mockImplementation(async (command: string, ...rest: unknown[]) => {
      const args = rest[0] as { states?: string[] } | undefined
      if (command === 'processing_list_batches') {
        if (!args?.states?.includes('completed')) return { batches: [], nextCursor: null }
        return {
          batches: [
            {
              id: done.id,
              state: 'completed',
              desiredState: 'run',
              operations: ['ocr'],
              revision: 2,
              priority: 0,
              createdAt: 1,
              updatedAt: 2,
              activeUnits: 0,
              failedUnits: 0,
              succeededUnits: 4,
            },
          ],
          nextCursor: null,
        }
      }
      if (command === 'processing_get_batch') return done
      if (command === 'processing_list_tasks') return { tasks: [], nextCursor: null }
      return undefined
    })
    render(BatchProcessingTab)

    await fireEvent.click(await screen.findByText('b-done'))

    expect(await screen.findByText('Prioridad: Fondo')).toBeInTheDocument()
    expect(screen.queryByRole('button', { name: /^Prioridad / })).not.toBeInTheDocument()
  })

  it('discloses that an in-flight unit may finish on cancel', async () => {
    mockInvoke.mockImplementation(async (command: string) => {
      if (command === 'processing_list_batches') {
        return {
          batches: [
            {
              id: 'b-run',
              state: 'running',
              desiredState: 'run',
              operations: ['ocr'],
              revision: 2,
              createdAt: 1,
              updatedAt: 2,
              activeUnits: 1,
              failedUnits: 0,
              succeededUnits: 0,
            },
          ],
          nextCursor: null,
        }
      }
      return undefined
    })
    render(BatchProcessingTab)

    await screen.findAllByText('b-run')
    await fireEvent.click(screen.getByRole('button', { name: 'Cancelar' }))

    expect(await screen.findByRole('heading', { name: 'Cancelar lote' })).toBeInTheDocument()
    expect(
      screen.getByText(/la unidad en curso puede terminarse/i, { exact: false })
    ).toBeInTheDocument()
  })
})

describe('the batch detail is compact and dark all the way down', () => {
  function succeededTask() {
    return {
      ...failedTask(),
      taskId: 'ocr-a1',
      assetId: 'a1',
      document: {
        assetPath: 'folder/a1.png',
        pageNumber: 2,
        itemId: 'i1',
        itemTitle: 'doc',
        collectionId: 'c1',
        collectionName: 'legajo',
      },
      state: 'succeeded',
      progressDone: 1,
      attemptCount: 1,
      errorCode: null,
      errorMessage: null,
    }
  }

  async function openDetail() {
    const result = render(BatchProcessingTab)
    await fireEvent.click(await screen.findByText('b-run'))
    await screen.findByText('Detalle del lote')
    return result
  }

  beforeEach(() => {
    const running = runningSnapshot()
    mockInvoke.mockImplementation(async (command: string, ...rest: unknown[]) => {
      if (command === 'processing_list_batches') {
        const args = rest[0] as Record<string, unknown> | undefined
        const states = args?.['states']
        const wantsActive = Array.isArray(states) && states.includes('running')
        if (!wantsActive) return { batches: [], nextCursor: null }
        return {
          batches: [
            {
              id: 'b-run',
              state: 'running',
              desiredState: 'run',
              operations: ['ocr'],
              revision: 2,
              createdAt: 1,
              updatedAt: 2,
              activeUnits: 1,
              failedUnits: 1,
              succeededUnits: 2,
            },
          ],
          nextCursor: null,
        }
      }
      if (command === 'processing_get_batch') return running
      if (command === 'processing_list_tasks') {
        return { tasks: [succeededTask(), failedTask()], nextCursor: null }
      }
      if (command === 'processing_get_task') return taskDetail()
      return undefined
    })
  })

  it('opens the state filter as the app menu, never a native select', async () => {
    // The native popup is drawn by the operating system — white surface, blue
    // focus ring — and no stylesheet in this app can reach it.
    const { container } = await openDetail()

    expect(container.querySelector('select')).toBeNull()

    const trigger = screen.getByRole('button', { name: 'Estado Todos' })
    expect(trigger).toHaveAttribute('aria-haspopup', 'menu')

    await fireEvent.click(trigger)

    const options = screen.getAllByRole('menuitemradio')
    expect(options[0]).toHaveAccessibleName('Todos')
    expect(options[0]).toHaveAttribute('aria-checked', 'true')
  })

  it('draws the state filter and the priority with the shared SelectTrigger', async () => {
    // One trigger for every one-of-many menu in the app, not a local copy.
    await openDetail()

    expect(screen.getByRole('button', { name: 'Estado Todos' })).toHaveClass('select-trigger')
    expect(screen.getByRole('button', { name: /^Prioridad / })).toHaveClass('select-trigger')
  })

  it('reloads the tasks through the chosen state', async () => {
    await openDetail()
    await fireEvent.click(screen.getByRole('button', { name: 'Estado Todos' }))

    await fireEvent.click(screen.getByRole('menuitemradio', { name: 'Fallidos' }))

    await waitFor(() => {
      expect(mockInvoke).toHaveBeenCalledWith(
        'processing_list_tasks',
        expect.objectContaining({ batchId: 'b-run', state: 'failed' })
      )
    })
    expect(screen.getByRole('button', { name: 'Estado Fallidos' })).toBeInTheDocument()
  })

  function usageRows(): [BatchUsageEntry, BatchUsageEntry] {
    return [
      {
        kind: 'ocr_correction',
        model: 'provider/alpha',
        inputTokens: 1_000,
        outputTokens: 200,
        totalTokens: 1_200,
        costUsd: 0.0024,
        missingRequests: 0,
        updatedAt: Date.UTC(2026, 0, 25, 14, 30, 10),
      },
      {
        kind: 'triples',
        model: 'provider/beta',
        inputTokens: 500,
        outputTokens: null,
        totalTokens: 500,
        costUsd: 0.0012,
        missingRequests: 1,
        updatedAt: Date.UTC(2026, 0, 25, 14, 30, 12),
      },
    ]
  }

  function mockUsage(
    getUsage: () => BatchUsageEntry[],
    getTasks: (state?: string) => BatchTaskSummary[]
  ) {
    const existing = mockInvoke.getMockImplementation()!
    mockInvoke.mockImplementation(async (command, args, options) => {
      if (command === 'processing_get_batch') return { ...runningSnapshot(), usage: getUsage() }
      if (command === 'processing_list_tasks') {
        const { state } = (args ?? {}) as { state?: string }
        return { tasks: getTasks(state), nextCursor: null }
      }
      return existing(command, args, options)
    })
  }

  it('compares task models and costs in one table without removing the existing columns', async () => {
    await openDetail()

    const tables = screen.getAllByRole('table', { name: 'Tareas del lote' })
    expect(tables).toHaveLength(1)
    const headers = within(tables[0]!)
      .getAllByRole('columnheader')
      .map((cell) => cell.textContent?.trim())
    expect(headers).toEqual([
      'Operación',
      'Estado',
      'Documento',
      'Modelo',
      'Progreso',
      'Intentos',
      'Tokens',
      'Gasto (US$)',
    ])
  })

  it('shows batch-wide confirmed usage by operation and model even with a task filter', async () => {
    mockUsage(usageRows, (state) =>
      state === 'failed' ? [failedTask()] : [succeededTask(), failedTask()]
    )
    await openDetail()

    const summary = screen.getByRole('button', { name: /^Consumo del lote/ })
    expect(summary).toHaveAttribute('aria-expanded', 'true')
    expect(within(summary).getByText('Gasto confirmado · OpenRouter')).toBeInTheDocument()
    expect(within(summary).getByText(/^US\$\s*0,0036$/)).toBeInTheDocument()
    for (const value of ['1.500', '200', '1.700']) {
      expect(within(summary).getByText(value)).toBeInTheDocument()
    }
    expect(within(summary).getByText('En ejecución', { exact: false })).toBeInTheDocument()
    expect(summary.querySelector('time')).toHaveAttribute('datetime', '2026-01-25T14:30:12.000Z')

    const breakdown = screen.getByRole('table', { name: 'Desglose por operación y modelo' })
    const cells = (model: string) =>
      within(within(breakdown).getByText(model).closest('tr')!)
        .getAllByRole('cell')
        .map((cell) => cell.textContent?.trim())
    expect(cells('provider/alpha')).toEqual([
      'Corrección OCR',
      'provider/alpha',
      '1.000',
      '200',
      '1.200',
      '0,002400',
    ])
    expect(cells('provider/beta')).toEqual([
      'Tripletes',
      'provider/beta',
      '500',
      'Sin dato',
      '500',
      '0,001200',
    ])
    expect(
      screen.getByText('En 1 solicitud faltan tokens o gasto. Solo se suman los datos disponibles.')
    ).toBeInTheDocument()
    expect(
      screen.getByText('Se suma cada respuesta recibida, incluidos los reintentos.')
    ).toBeInTheDocument()

    await fireEvent.click(summary)
    expect(summary).toHaveAttribute('aria-expanded', 'false')
    expect(
      screen.queryByRole('table', { name: 'Desglose por operación y modelo' })
    ).not.toBeInTheDocument()
    expect(within(summary).getByText(/^US\$\s*0,0036$/)).toBeInTheDocument()
    await fireEvent.click(summary)

    await fireEvent.click(screen.getByRole('button', { name: 'Estado Todos' }))
    await fireEvent.click(screen.getByRole('menuitemradio', { name: 'Fallidos' }))
    await waitFor(() => {
      expect(screen.queryByRole('button', { name: 'a1.png · p. 2' })).not.toBeInTheDocument()
    })
    expect(within(summary).getByText('1.700')).toBeInTheDocument()
    expect(within(summary).getByText(/^US\$\s*0,0036$/)).toBeInTheDocument()
    expect(cells('provider/beta')).toHaveLength(6)
  })

  it('distinguishes used and planned models, unreported usage, and a confirmed zero', async () => {
    const [alpha, beta] = usageRows()
    mockUsage(
      () => [],
      () => [
        {
          ...succeededTask(),
          kind: 'ocr_correction',
          plannedModel: 'unused/model',
          usage: [alpha, { ...beta, kind: 'ocr_correction' }],
        },
        {
          ...failedTask(),
          taskId: 'blocked-task',
          kind: 'ocr_correction',
          state: 'blocked',
          attemptCount: 0,
          plannedModel: 'provider/planned',
          usage: [],
        },
        {
          ...failedTask(),
          taskId: 'unknown-task',
          kind: 'ocr_correction',
          usage: [
            {
              ...alpha,
              model: 'provider/unreported',
              totalTokens: null,
              costUsd: null,
              missingRequests: 1,
            },
          ],
        },
        {
          ...failedTask(),
          taskId: 'zero-task',
          kind: 'ocr_correction',
          usage: [{ ...alpha, model: 'provider/free', totalTokens: 0, costUsd: 0 }],
        },
        {
          ...failedTask(),
          taskId: 'small-charge',
          kind: 'ocr_correction',
          usage: [{ ...alpha, model: 'provider/small', totalTokens: 4, costUsd: 0.000012 }],
        },
        failedTask(),
      ]
    )
    await openDetail()

    const table = screen.getByRole('table', { name: 'Tareas del lote' })
    const amounts = (row: HTMLElement) =>
      within(row)
        .getAllByRole('cell')
        .slice(-2)
        .map((cell) => cell.textContent?.trim())
    const rowFor = (model: string | RegExp) =>
      within(table).getByText(model).closest<HTMLElement>('[role="row"]')!
    expect(amounts(rowFor(/provider\/alpha.*provider\/beta/))).toEqual(['1.700', '0,003600'])
    expect(within(table).queryByText('unused/model', { exact: false })).not.toBeInTheDocument()
    expect(amounts(rowFor('provider/planned · previsto'))).toEqual(['—', '—'])
    expect(amounts(rowFor('provider/unreported'))).toEqual(['Sin dato', 'Sin dato'])
    expect(amounts(rowFor('provider/free'))).toEqual(['0', '0,000000'])
    expect(amounts(rowFor('provider/small'))).toEqual(['4', '0,000012'])
    const legacy = within(table).getAllByRole('row').at(-1)!
    expect(within(legacy).getAllByRole('cell')[3]).toHaveTextContent(/^—$/)
    expect(amounts(legacy)).toEqual(['—', '—'])
  })

  it('keeps every cost cell at six decimals so digits and share bars line up', async () => {
    const [alpha, beta] = usageRows()
    const tiny = { ...alpha, model: 'provider/tiny', costUsd: 0.00004507 }
    const rows = [alpha, beta, tiny]
    mockUsage(
      () => rows,
      () => [
        { ...succeededTask(), taskId: 'big', kind: 'ocr_correction', usage: [alpha] },
        { ...succeededTask(), taskId: 'tiny', kind: 'ocr_correction', usage: [tiny] },
        {
          ...succeededTask(),
          taskId: 'sub',
          kind: 'ocr_correction',
          usage: [{ ...alpha, model: 'provider/sub', costUsd: 0.0000001 }],
        },
        {
          ...succeededTask(),
          taskId: 'zero',
          kind: 'ocr_correction',
          usage: [{ ...alpha, model: 'provider/free', costUsd: 0 }],
        },
        {
          ...succeededTask(),
          taskId: 'nodata',
          kind: 'ocr_correction',
          usage: [{ ...alpha, model: 'provider/unreported', costUsd: null }],
        },
      ]
    )
    await openDetail()

    const breakdown = screen.getByRole('table', { name: 'Desglose por operación y modelo' })
    const breakdownCost = (model: string) =>
      within(within(breakdown).getByText(model).closest('tr')!)
        .getAllByRole('cell')
        .at(-1)!
        .textContent?.trim()
    expect(breakdownCost('provider/alpha')).toBe('0,002400')
    expect(breakdownCost('provider/beta')).toBe('0,001200')
    expect(breakdownCost('provider/tiny')).toBe('0,000045')

    const table = screen.getByRole('table', { name: 'Tareas del lote' })
    const taskCost = (model: string) =>
      within(within(table).getByText(model).closest<HTMLElement>('[role="row"]')!)
        .getAllByRole('cell')
        .at(-1)!
        .textContent?.trim()
    expect(taskCost('provider/alpha')).toBe('0,002400')
    expect(taskCost('provider/tiny')).toBe('0,000045')
    expect(taskCost('provider/sub')).toBe('< 0,000001')
    expect(taskCost('provider/free')).toBe('0,000000')
    expect(taskCost('provider/unreported')).toBe('Sin dato')
  })

  it('shows Sin dato, not zero, for an unreported cost and keeps the headline format', async () => {
    const [alpha] = usageRows()
    const unreported = { ...alpha, model: 'provider/unreported', costUsd: null }
    mockUsage(
      () => [unreported, { ...alpha, model: 'provider/small', costUsd: 0.0000001 }],
      () => []
    )
    await openDetail()

    const summary = screen.getByRole('button', { name: /^Consumo del lote/ })
    expect(within(summary).getByText(/^US\$\s*0,0000001$/)).toBeInTheDocument()
    const breakdown = screen.getByRole('table', { name: 'Desglose por operación y modelo' })
    const cost = (model: string) =>
      within(within(breakdown).getByText(model).closest('tr')!)
        .getAllByRole('cell')
        .at(-1)!
        .textContent?.trim()
    expect(cost('provider/unreported')).toBe('Sin dato')
    expect(cost('provider/small')).toBe('< 0,000001')
  })

  it('toggles the breakdown with an icon-only button named by its action', async () => {
    await openDetail()

    const hide = screen.getByRole('button', { name: /Ocultar desglose/ })
    expect(hide).toHaveAttribute('aria-expanded', 'true')
    expect(hide.querySelector('.disclosure__meta svg')).not.toBeNull()
    expect(hide.querySelector('.disclosure__meta')).toHaveTextContent(/^Ocultar desglose$/)
    expect(hide.querySelector('.disclosure__meta .sr-only')).not.toBeNull()
    const openEye = hide.querySelector('.disclosure__meta svg')!.innerHTML

    await fireEvent.click(hide)
    const show = screen.getByRole('button', { name: /Mostrar desglose/ })
    expect(show).toHaveAttribute('aria-expanded', 'false')
    expect(show.querySelector('.disclosure__meta .sr-only')).toHaveTextContent('Mostrar desglose')
    expect(show.querySelector('.disclosure__meta svg')!.innerHTML).not.toBe(openEye)
    expect(screen.queryByRole('button', { name: /Ocultar desglose/ })).not.toBeInTheDocument()
  })

  it('shows one model row with the serving providers apart, and tolerates payloads without them', async () => {
    const [alpha, beta] = usageRows()
    const served = { ...alpha, kind: 'embedding', model: 'baai/bge-m3', providers: ['Parasail'] }
    mockUsage(
      () => [served, beta],
      () => [
        {
          ...succeededTask(),
          kind: 'embedding',
          usage: [served, { ...beta, providers: undefined }],
        },
      ]
    )
    await openDetail()

    const breakdown = screen.getByRole('table', { name: 'Desglose por operación y modelo' })
    const modelCell = within(breakdown).getByText('baai/bge-m3').closest('td')!
    expect(within(breakdown).getAllByText('baai/bge-m3')).toHaveLength(1)
    const line = within(modelCell).getByText('vía Parasail')
    expect(line).toHaveClass('usage-providers')
    // The older payload (no `providers`) keeps its single-line model cell.
    expect(within(breakdown).getByText('provider/beta').closest('td')).toHaveTextContent(
      /^provider\/beta$/
    )

    const table = screen.getByRole('table', { name: 'Tareas del lote' })
    const taskCell = within(table)
      .getByText(/baai\/bge-m3 · provider\/beta/)
      .closest('[role="cell"]')!
    expect(within(taskCell as HTMLElement).getByText('vía Parasail')).toHaveClass(
      'batch-tasks__providers'
    )
  })

  it('refreshes batch and row usage after three seconds without a queue revision or event', async () => {
    vi.useFakeTimers()
    const [entry] = usageRows()
    let usage = [entry]
    mockUsage(
      () => usage,
      () => [{ ...succeededTask(), kind: entry.kind, usage }]
    )
    await openDetail()

    const summary = screen.getByRole('button', { name: /^Consumo del lote/ })
    const tasks = screen.getByRole('table', { name: 'Tareas del lote' })
    expect(within(summary).getByText('1.200')).toBeInTheDocument()
    expect(within(tasks).getByText('1.200')).toBeInTheDocument()
    usage = [{ ...entry, totalTokens: 2_400, costUsd: 0.0048, updatedAt: entry.updatedAt + 1_000 }]

    await vi.advanceTimersByTimeAsync(2999)
    expect(within(summary).queryByText('2.400')).not.toBeInTheDocument()
    await vi.advanceTimersByTimeAsync(1)
    expect(within(summary).getByText('2.400')).toBeInTheDocument()
    expect(within(summary).getByText(/^US\$\s*0,0048$/)).toBeInTheDocument()
    expect(within(tasks).getByText('2.400')).toBeInTheDocument()
    expect(within(tasks).getByText('0,004800')).toBeInTheDocument()
  })

  it('labels absent batch usage in each supported language', async () => {
    const originalLocale = get(locale)
    await openDetail()
    const summary = screen.getByRole('button', { name: /^Consumo del lote/ })
    expect(within(summary).getAllByText('Sin dato')).toHaveLength(4)
    expect(screen.getByText('Todavía no hay datos de consumo de OpenRouter.')).toBeInTheDocument()

    try {
      for (const [language, title, missing] of [
        ['en', 'Batch usage', 'No data'],
        ['pt', 'Consumo do lote', 'Sem dados'],
        ['fr', 'Consommation du lot', 'Non communiqué'],
      ] as const) {
        locale.set(language)
        await waitFor(() => expect(summary).toHaveAccessibleName(new RegExp(`^${title}`)))
        expect(within(summary).getAllByText(missing)).toHaveLength(4)
      }
    } finally {
      locale.set(originalLocale)
    }
  })

  it('links the document asset and leaves unavailable documents muted', async () => {
    await openDetail()
    const link = screen.getByRole('button', { name: 'a1.png · p. 2' })
    expect(link).toHaveAttribute('data-tooltip', 'doc · a1.png · p. 2')
    await fireEvent.click(link)
    expect(navigate).toHaveBeenCalledWith({
      name: 'item',
      collectionId: 'c1',
      collectionName: 'legajo',
      itemId: 'i1',
      itemTitle: 'doc',
      assetId: 'a1',
      assetLabel: 'a1.png · p. 2',
    })
    const failed = screen.getAllByRole('row').find((row) => within(row).queryByText('Fallidos'))!
    expect(within(failed).getAllByRole('cell')[2]).toHaveTextContent(/^—$/)
    expect(within(failed).queryByRole('button', { name: /a1.png/ })).not.toBeInTheDocument()
  })

  it('sums the batch into one row of stats', async () => {
    await openDetail()

    // runningSnapshot counts 1 pending, 1 failed and 2 succeeded: settled is
    // everything that will not move again, so pending is the only one left.
    for (const [value, label] of [
      ['3', 'Resueltos'],
      ['1', 'Pendientes'],
      ['1', 'Errores'],
      ['4', 'Total'],
    ] as const) {
      expect(screen.getByText(label).closest('span')).toHaveTextContent(`${value} ${label}`)
    }
  })

  it('offers no chevron on a unit that worked the first time', async () => {
    await openDetail()

    // succeededTask() is one attempt, no retry cycle, no error: opening it
    // would only repeat Estado, Progreso and Intentos back.
    expect(
      screen.queryByRole('button', { name: 'Ver intentos de ocr · a1' })
    ).not.toBeInTheDocument()
    expect(screen.getByRole('button', { name: 'Ver intentos de OCR · a9' })).toBeInTheDocument()
  })

  it('says how an attempt ended in Spanish, and how long it took', async () => {
    await openDetail()

    await fireEvent.click(screen.getByRole('button', { name: 'Ver intentos de OCR · a9' }))

    // The duration is the one thing about an attempt the row cannot show —
    // and `failed` was reaching a Spanish interface untranslated.
    const attempt = await screen.findByText(/#3/)
    expect(attempt).toHaveTextContent('Fallido')
    expect(attempt).toHaveTextContent('1.5 s')
    expect(screen.queryByText(/failed/)).not.toBeInTheDocument()
  })

  it('reaches the error message through the row rather than a blank column', async () => {
    await openDetail()

    // Hovering the state says what went wrong without a column standing empty
    // on every other row…
    const rows = screen.getAllByRole('row')
    const failed = rows.find((row) => within(row).queryByText('Fallidos'))
    expect(within(failed!).getByText('Fallidos')).toHaveAttribute(
      'data-tooltip',
      'encrypted and locked'
    )

    // …and the chevron opens the whole of it.
    await fireEvent.click(screen.getByRole('button', { name: 'Ver intentos de OCR · a9' }))

    expect(await screen.findByText('encrypted and locked')).toBeInTheDocument()
  })
})

describe('the unit list is paged, not grown', () => {
  const PAGE = 48

  function pagedInvoke(total: number) {
    return async (command: string, ...rest: unknown[]) => {
      if (command === 'processing_list_batches') {
        const args = rest[0] as Record<string, unknown> | undefined
        const states = args?.['states']
        const wantsActive = Array.isArray(states) && states.includes('running')
        if (!wantsActive) return { batches: [], nextCursor: null }
        return {
          batches: [
            {
              id: 'b-run',
              state: 'running',
              desiredState: 'run',
              operations: ['ocr'],
              revision: 2,
              createdAt: 1,
              updatedAt: 2,
              activeUnits: 0,
              failedUnits: 0,
              succeededUnits: total,
            },
          ],
          nextCursor: null,
        }
      }
      if (command === 'processing_get_batch') {
        return {
          ...runningSnapshot(),
          tasksByState: [
            { name: 'succeeded', count: total - 10 },
            { name: 'pending', count: 10 },
          ],
        }
      }
      if (command === 'processing_list_tasks') {
        const args = rest[0] as Record<string, unknown> | undefined
        const offset = Number(args?.['offset'] ?? 0)
        const rows = Math.max(0, Math.min(PAGE, total - offset))
        return {
          tasks: Array.from({ length: rows }, (_, index) => ({
            ...failedTask(),
            taskId: `t-${offset + index}`,
            state: 'succeeded',
            errorMessage: null,
          })),
          nextCursor: null,
        }
      }
      return undefined
    }
  }

  async function openPaged(total: number) {
    mockInvoke.mockImplementation(pagedInvoke(total))
    render(BatchProcessingTab)
    await fireEvent.click(await screen.findByText('b-run'))
    await screen.findByText('Detalle del lote')
  }

  it('counts the whole result set from the snapshot, not the loaded page', async () => {
    // 482 units, 48 to a page: the total can never come from `tasks.length`,
    // and no extra query is needed for it either.
    await openPaged(482)

    expect(screen.getByText('482 resultados')).toBeInTheDocument()
    expect(screen.getByText('1–48 de 482')).toBeInTheDocument()
  })

  it('asks the backend for the page it jumped to', async () => {
    await openPaged(482)

    await fireEvent.click(screen.getByRole('button', { name: 'Última página' }))

    await waitFor(() => {
      expect(mockInvoke).toHaveBeenCalledWith(
        'processing_list_tasks',
        expect.objectContaining({ offset: 10 * 48, limit: 48 })
      )
    })
    expect(screen.getByText('481–482 de 482')).toBeInTheDocument()
  })

  it('jumps straight to the typed page on Enter without stepping through the middle', async () => {
    await openPaged(482)

    const input = screen.getByRole('textbox', { name: 'Ir a la página' })
    expect(input).toHaveValue('1')
    await fireEvent.input(input, { target: { value: '7' } })
    await fireEvent.keyDown(input, { key: 'Enter' })

    // Page 7 of 48-unit pages starts at offset 288.
    await waitFor(() => {
      expect(mockInvoke).toHaveBeenCalledWith(
        'processing_list_tasks',
        expect.objectContaining({ offset: 6 * 48, limit: 48 })
      )
    })
    const offsets = mockInvoke.mock.calls
      .filter(([command]) => command === 'processing_list_tasks')
      .map(([, args]) => (args as { offset: number }).offset)
    expect(offsets).toEqual([0, 6 * 48])
    expect(input).toHaveValue('7')
  })

  it('puts the current page back on an invalid jump', async () => {
    await openPaged(482)

    const input = screen.getByRole('textbox', { name: 'Ir a la página' })
    await fireEvent.input(input, { target: { value: '99' } })
    await fireEvent.keyDown(input, { key: 'Enter' })

    expect(
      mockInvoke.mock.calls.filter(([command]) => command === 'processing_list_tasks')
    ).toHaveLength(1)
    expect(input).toHaveValue('1')
  })

  it('disables the way back on the first page and the way on at the end', async () => {
    await openPaged(482)

    expect(screen.getByRole('button', { name: 'Primera página' })).toBeDisabled()
    expect(screen.getByRole('button', { name: 'Página anterior' })).toBeDisabled()
    expect(screen.getByRole('button', { name: 'Página siguiente' })).toBeEnabled()
    expect(screen.getByRole('button', { name: 'Última página' })).toBeEnabled()

    await fireEvent.click(screen.getByRole('button', { name: 'Última página' }))

    await waitFor(() =>
      expect(screen.getByRole('button', { name: 'Página siguiente' })).toBeDisabled()
    )
    expect(screen.getByRole('button', { name: 'Última página' })).toBeDisabled()
    expect(screen.getByRole('button', { name: 'Primera página' })).toBeEnabled()
  })

  it('returns to the first page when the filter changes under an advanced one', async () => {
    await openPaged(482)
    await fireEvent.click(screen.getByRole('button', { name: 'Última página' }))
    await waitFor(() => expect(screen.getByText('481–482 de 482')).toBeInTheDocument())

    await fireEvent.click(screen.getByRole('button', { name: 'Estado Todos' }))
    await fireEvent.click(screen.getByRole('menuitemradio', { name: 'Pendientes' }))

    // Page 11 of an unfiltered list is past the end of a 10-unit one; staying
    // there would show an empty table with no way to tell why.
    await waitFor(() => {
      expect(mockInvoke).toHaveBeenCalledWith(
        'processing_list_tasks',
        expect.objectContaining({ state: 'pending', offset: 0 })
      )
    })
    expect(screen.getByText('10 resultados')).toBeInTheDocument()
  })

  it('leaves nowhere to page to when a single page holds everything', async () => {
    await openPaged(12)

    expect(screen.getByRole('button', { name: 'Página siguiente' })).toBeDisabled()
    expect(screen.getByRole('button', { name: 'Última página' })).toBeDisabled()
    expect(screen.getByText('1–12 de 12')).toBeInTheDocument()
  })

  it('says a filter matched nothing instead of showing an empty table', async () => {
    await openPaged(482)

    await fireEvent.click(screen.getByRole('button', { name: 'Estado Todos' }))
    await fireEvent.click(screen.getByRole('menuitemradio', { name: 'Fallidos' }))

    expect(await screen.findByText('Sin resultados para este filtro')).toBeInTheDocument()
    expect(screen.getByText('0 resultados')).toBeInTheDocument()
    expect(screen.queryByRole('table', { name: 'Tareas del lote' })).not.toBeInTheDocument()
  })
})

describe('the composer keeps its operations on one strip', () => {
  const HINT =
    'Genera embeddings cuando el OCR produzca texto. Si lo destildás, esas páginas no se vectorizan solas y quedan fuera de la búsqueda semántica hasta que las vectorices.'

  it('holds the label, both toggles and the action in one labelled group', async () => {
    render(BatchProcessingTab)

    const operations = await screen.findByRole('group', { name: 'Operaciones' })

    expect(within(operations).getByRole('checkbox', { name: 'OCR' })).toBeInTheDocument()
    expect(within(operations).getByRole('checkbox', { name: 'Embeddings' })).toBeInTheDocument()
    expect(within(operations).getByRole('button', { name: 'Analizar selección' })).toBeVisible()
  })

  it('carries the embeddings hint on the toggle instead of a line under it', async () => {
    // The hint as its own paragraph is what a single-line strip cannot afford,
    // and dropping it outright would take the explanation with it.
    render(BatchProcessingTab)

    const embeddings = await screen.findByRole('checkbox', { name: 'Embeddings' })

    expect(embeddings.closest('[data-tooltip]')).toHaveAttribute('data-tooltip', HINT)
    expect(screen.queryByText(HINT)).not.toBeInTheDocument()
  })
})

describe('the history reads as a table', () => {
  const LONG_ID = 'b-0123456789abcdef0123456789abcdef'

  function completedBatch() {
    return {
      id: LONG_ID,
      state: 'completed',
      desiredState: 'run',
      operations: ['ocr'],
      revision: 4,
      createdAt: Date.UTC(2026, 0, 15, 12),
      updatedAt: Date.UTC(2026, 0, 15, 12),
      activeUnits: 0,
      failedUnits: 2,
      succeededUnits: 6,
    }
  }

  beforeEach(() => {
    mockInvoke.mockImplementation(async (command: string, ...rest: unknown[]) => {
      if (command !== 'processing_list_batches') return undefined
      const args = rest[0] as Record<string, unknown> | undefined
      const states = args?.['states']
      const wantsHistory = Array.isArray(states) && states.includes('completed')
      if (!wantsHistory) return { batches: [], nextCursor: null }
      return { batches: [completedBatch()], nextCursor: null }
    })
  })

  it('gives every metric its own column instead of one running sentence', async () => {
    render(BatchProcessingTab)

    const table = await screen.findByRole('table', { name: 'Historial de lotes' })
    const headers = within(table)
      .getAllByRole('columnheader')
      .map((cell) => cell.textContent?.trim())

    expect(headers).toEqual(['Lote', 'Estado', 'Fecha', 'OCR', 'Emb.', 'Total', 'Errores'])
  })

  it('names the batch state in the interface language, not the backend one', async () => {
    render(BatchProcessingTab)

    expect(await screen.findByText('Completado')).toBeInTheDocument()
    expect(screen.queryByText('completed')).not.toBeInTheDocument()
  })

  it('counts the units per column and marks which operations ran', async () => {
    render(BatchProcessingTab)
    await screen.findByRole('table', { name: 'Historial de lotes' })

    const cells = screen.getAllByRole('cell')

    // Total is summed from the unit counts: the summary carries no such field.
    expect(cells[3]).toHaveTextContent('Incluida')
    expect(cells[4]).toHaveTextContent('No incluida')
    expect(cells[5]).toHaveTextContent('8')
    expect(cells[6]).toHaveTextContent('2')
  })

  it('truncates a long id but keeps the whole of it reachable', async () => {
    render(BatchProcessingTab)

    const open = await screen.findByRole('button', { name: LONG_ID })

    expect(open).toHaveAttribute('data-tooltip', LONG_ID)
  })
})

/**
 * jsdom performs no layout, so the two ways this picker breaks silently are the
 * two it cannot see: a track rule that stops reflowing, and a name that stops
 * truncating. Both are asserted against the stylesheet itself.
 */
describe('the collection picker reflows and truncates', () => {
  // Comments are stripped: the rules below are explained in prose that names
  // the very declarations under test, and a check that reads its own
  // documentation is a check that proves nothing.
  const STYLES = readFileSync(
    resolve(import.meta.dirname, 'BatchProcessingTab.svelte'),
    'utf-8'
  ).replace(/\/\*[\s\S]*?\*\//g, '')

  function ruleFor(selector: string): string {
    const at = STYLES.indexOf(selector)
    expect(at, `${selector} is no longer in the stylesheet`).toBeGreaterThan(-1)
    const rule = STYLES.slice(at)
    return rule.slice(0, rule.indexOf('}'))
  }

  it('sizes its columns from the space available, not from a column count', () => {
    const list = ruleFor('.batch-field__scope-list {')

    // A fixed count — repeat(4, 1fr) — renders fine and stops reflowing, which
    // is exactly the regression no rendering test would catch.
    expect(list).toMatch(
      /grid-template-columns:\s*repeat\(auto-(fit|fill),\s*minmax\(\d+px,\s*1fr\)\)/
    )
  })

  it('drops the two panels to one column when their row cannot hold both', () => {
    const panels = ruleFor('.batch-tab__panels {')

    // A viewport media query reads a width these panels never get: the
    // Configuración sidebar sits beside them. `min(100%, …)` is what keeps the
    // track floor from exceeding the track once there is only one column.
    expect(panels).toMatch(
      /grid-template-columns:\s*repeat\(auto-fit,\s*minmax\(min\(100%,\s*\d+px\),\s*1fr\)\)/
    )
    // Without this an empty "Sin trabajo pendiente" panel is stretched to the
    // height of a long history — the reserved emptiness this redesign removed.
    expect(panels).toMatch(/align-items:\s*start/)
  })

  it('sends the analyze action to the end of its line without leaving the flow', () => {
    // `position: absolute` or a float would put it over the label it follows
    // the moment the strip wraps; an auto start margin cannot overlap anything.
    // The margin sits on the wrapper that carries the tooltip, not on the
    // button: inside the wrapper the button's own margin pushes against nothing.
    expect(ruleFor('.batch-ops__action-slot {')).toMatch(/margin-inline-start:\s*auto/)
    expect(ruleFor('.batch-ops {')).toMatch(/flex-wrap:\s*wrap/)
  })

  it('gives a long batch id every declaration an ellipsis needs', () => {
    const open = ruleFor('.batch-table__open {')

    expect([
      /overflow:\s*hidden/.test(open),
      /text-overflow:\s*ellipsis/.test(open),
      /white-space:\s*nowrap/.test(open),
    ]).toEqual([true, true, true])
  })

  it('gives a long collection name every declaration an ellipsis needs', () => {
    const name = ruleFor('.batch-field__scope-name {')

    // min-width is the one that gets dropped as redundant and is not: without
    // it a flex item refuses to shrink below its content, so the text never
    // overflows its box, the ellipsis never appears, and the card widens.
    expect([
      /min-width:\s*0/.test(name),
      /overflow:\s*hidden/.test(name),
      /text-overflow:\s*ellipsis/.test(name),
      /white-space:\s*nowrap/.test(name),
    ]).toEqual([true, true, true, true])
  })
})

describe('batch OCR correction and page summaries', () => {
  const OPENROUTER_TOOLTIP = 'Primero cargá tu API key de OpenRouter'

  function analysisMock(
    prepareOperations: string[],
    draft: Record<string, unknown>,
    prepareAssert?: (args: Record<string, unknown> | undefined) => void
  ) {
    return async (command: string, ...rest: unknown[]) => {
      const args = rest[0] as Record<string, unknown> | undefined
      if (command === 'processing_list_batches') return { batches: [], nextCursor: null }
      if (command === 'processing_prepare') {
        expect(args?.['operations']).toEqual(prepareOperations)
        prepareAssert?.(args)
        return { batchId: 'b-draft', created: true, members: 4 }
      }
      if (command === 'processing_get_batch') return { ...draftSnapshot(), ...draft }
      return undefined
    }
  }

  it('offers correction and summaries right after triples and sends their ids', async () => {
    mockInvoke.mockImplementation(
      analysisMock(['ocr', 'embeddings', 'ocr_correction', 'summary'], {
        operations: ['embeddings', 'ocr', 'ocr_correction', 'summary'],
        planningDone: true,
        tasksByKind: [
          { name: 'ocr_correction', count: 2 },
          { name: 'summary', count: 3 },
        ],
      })
    )
    render(BatchProcessingTab)

    await screen.findByText('Legajo 1')
    const operations = screen.getByRole('group', { name: 'Operaciones' })
    const labels = within(operations)
      .getAllByRole('checkbox')
      .map((box) => box.closest('label')?.textContent?.trim())
    expect(labels).toEqual([
      'Preprocesado',
      'OCR',
      'Incluir texto nativo',
      'Embeddings',
      'Entidades',
      'Tripletes',
      'Corrección OCR',
      'Resúmenes',
    ])

    const correction = within(operations).getByRole('checkbox', { name: 'Corrección OCR' })
    const summary = within(operations).getByRole('checkbox', { name: 'Resúmenes' })
    // Paid calls nobody asked for: both start off.
    expect(correction).not.toBeChecked()
    expect(summary).not.toBeChecked()

    await fireEvent.click(screen.getByText('Legajo 1'))
    await fireEvent.click(correction)
    await fireEvent.click(summary)
    await fireEvent.click(screen.getByRole('button', { name: 'Analizar selección' }))

    expect(
      await screen.findByText(/2 páginas pasan por la corrección de OCR\./)
    ).toBeInTheDocument()
    expect(screen.getByText(/3 páginas reciben un resumen\./)).toBeInTheDocument()
  })

  async function analyzeCorrectionAndSummary(
    counts: { correction: number; summary: number },
    settings: Record<string, string> = {}
  ) {
    const analysis = analysisMock(['ocr', 'embeddings', 'ocr_correction', 'summary'], {
      operations: ['embeddings', 'ocr', 'ocr_correction', 'summary'],
      planningDone: true,
      tasksByKind: [
        { name: 'ocr_correction', count: counts.correction },
        { name: 'summary', count: counts.summary },
      ],
    })
    mockInvoke.mockImplementation(async (command: string, ...rest: unknown[]) => {
      const args = rest[0] as Record<string, unknown> | undefined
      // Unset keys answer nothing, so the OpenRouter key reads as unknown (not blocked).
      if (command === 'settings_get') return settings[String(args?.['key'])]
      return analysis(command, ...rest)
    })
    render(BatchProcessingTab)
    await screen.findByText('Legajo 1')
    await fireEvent.click(screen.getByText('Legajo 1'))
    await fireEvent.click(screen.getByRole('checkbox', { name: 'Corrección OCR' }))
    await fireEvent.click(screen.getByRole('checkbox', { name: 'Resúmenes' }))
    await fireEvent.click(screen.getByRole('button', { name: 'Analizar selección' }))
  }

  it('says one page in the singular', async () => {
    await analyzeCorrectionAndSummary({ correction: 1, summary: 1 })

    expect(
      await screen.findByText(/1 página pasa por la corrección de OCR\. Si ya está corregida/)
    ).toBeInTheDocument()
    expect(
      screen.getByText(/1 página recibe un resumen\. Si ya tiene uno, se saltea\./)
    ).toBeInTheDocument()
    expect(screen.queryByText(/1 páginas/)).not.toBeInTheDocument()
  })

  it('marks only the flows pinned to OpenRouter as paid', async () => {
    await analyzeCorrectionAndSummary(
      { correction: 2, summary: 3 },
      {
        openai_compatible_base_url: 'http://127.0.0.1:11434',
        ocrCorrection_provider: 'custom',
        summary_provider: 'openrouter',
        llm_mode: 'openrouter',
      }
    )

    expect(await screen.findByText(/2 páginas pasan por la corrección de OCR/)).toBeInTheDocument()
    // Correction runs on the custom server: only the summary bills OpenRouter.
    expect(await screen.findAllByText(/consulta paga a OpenRouter/)).toHaveLength(1)
  })

  it.runIf(LOCAL_ML)('in Pro, local mode runs correction here, so nothing is paid', async () => {
    await analyzeCorrectionAndSummary({ correction: 2, summary: 3 }, { llm_mode: 'local' })

    expect(await screen.findByText(/2 páginas pasan por la corrección de OCR/)).toBeInTheDocument()
    expect(screen.queryByText(/consulta paga a OpenRouter/)).not.toBeInTheDocument()
  })

  it.runIf(LOCAL_ML)('in Pro, OpenRouter mode marks correction and summaries paid', async () => {
    await analyzeCorrectionAndSummary({ correction: 2, summary: 3 }, { llm_mode: 'openrouter' })

    expect(await screen.findAllByText(/consulta paga a OpenRouter/)).toHaveLength(2)
  })

  it.runIf(!LOCAL_ML)('in Lite without a custom server, both are paid', async () => {
    await analyzeCorrectionAndSummary({ correction: 2, summary: 3 })

    expect(await screen.findAllByText(/consulta paga a OpenRouter/)).toHaveLength(2)
  })

  it('carries a hint on each new toggle instead of a line under it', async () => {
    render(BatchProcessingTab)

    const correction = await screen.findByRole('checkbox', { name: 'Corrección OCR' })
    const summary = screen.getByRole('checkbox', { name: 'Resúmenes' })

    expect(correction.closest('[data-tooltip]')).toHaveAttribute(
      'data-tooltip',
      'Corrige el texto OCR de cada página con el modelo de Prompts; guarda el original.'
    )
    expect(summary.closest('[data-tooltip]')).toHaveAttribute(
      'data-tooltip',
      'Escribe un resumen por página.'
    )
  })

  it.runIf(!LOCAL_ML)(
    'without an OpenRouter key either new operation blocks the batch on its own',
    async () => {
      mockInvoke.mockImplementation(async (command: string) => {
        if (command === 'processing_list_batches') return { batches: [], nextCursor: null }
        if (command === 'settings_get') return null
        return undefined
      })
      render(BatchProcessingTab)

      await screen.findByText('Legajo 1')
      await fireEvent.click(screen.getByText('Legajo 1'))
      const analyze = screen.getByRole('button', { name: 'Analizar selección' })
      await waitFor(() => expect(analyze).toBeDisabled())

      // Free the button from embeddings first, so each new toggle is the only
      // thing that could close it again.
      await fireEvent.click(screen.getByRole('checkbox', { name: 'Embeddings' }))
      await waitFor(() => expect(analyze).toBeEnabled())

      const correction = screen.getByRole('checkbox', { name: 'Corrección OCR' })
      await fireEvent.click(correction)
      await waitFor(() => expect(analyze).toBeDisabled())
      expect(analyze.closest('[data-tooltip]')).toHaveAttribute(
        'data-tooltip',
        expect.stringContaining(OPENROUTER_TOOLTIP)
      )

      await fireEvent.click(correction)
      await waitFor(() => expect(analyze).toBeEnabled())
      await fireEvent.click(screen.getByRole('checkbox', { name: 'Resúmenes' }))
      await waitFor(() => expect(analyze).toBeDisabled())
    }
  )

  // S6, T4 finding 1: correction has no local path (`force_remote_ocr_correction`),
  // so Pro pre-flights it too. Summaries stay local in Pro, as the per-page button is.
  it.runIf(LOCAL_ML)('in Pro, correction alone needs the key while summaries do not', async () => {
    mockInvoke.mockImplementation(async (command: string) => {
      if (command === 'processing_list_batches') return { batches: [], nextCursor: null }
      if (command === 'settings_get') return null
      return undefined
    })
    render(BatchProcessingTab)

    await screen.findByText('Legajo 1')
    await fireEvent.click(screen.getByText('Legajo 1'))
    // In Pro embeddings run on the local engine, so the batch is not blocked yet.
    const analyze = await screen.findByRole('button', { name: 'Analizar selección' })
    await waitFor(() => expect(analyze).toBeEnabled())

    const correction = screen.getByRole('checkbox', { name: 'Corrección OCR' })
    await fireEvent.click(correction)
    await waitFor(() => expect(analyze).toBeDisabled())
    expect(analyze.closest('[data-tooltip]')).toHaveAttribute(
      'data-tooltip',
      expect.stringContaining(OPENROUTER_TOOLTIP)
    )
    expect(mockInvoke).not.toHaveBeenCalledWith('processing_prepare', expect.anything())

    await fireEvent.click(correction)
    await waitFor(() => expect(analyze).toBeEnabled())

    // A summary runs on the local engine in Pro, like the per-page button does.
    await fireEvent.click(screen.getByRole('checkbox', { name: 'Resúmenes' }))
    await waitFor(() => expect(analyze).toBeEnabled())
  })

  it('a custom server takes correction without an OpenRouter key', async () => {
    mockInvoke.mockImplementation(async (command: string, ...rest: unknown[]) => {
      const args = rest[0] as Record<string, unknown> | undefined
      if (command === 'processing_list_batches') return { batches: [], nextCursor: null }
      if (command === 'settings_get')
        return args?.['key'] === 'openai_compatible_base_url' ? 'http://127.0.0.1:11434' : null
      return undefined
    })
    render(BatchProcessingTab)

    await screen.findByText('Legajo 1')
    await fireEvent.click(screen.getByText('Legajo 1'))
    // Embeddings stay on OpenRouter in Lite: free the button from them first.
    if (!LOCAL_ML) await fireEvent.click(screen.getByRole('checkbox', { name: 'Embeddings' }))
    const analyze = screen.getByRole('button', { name: 'Analizar selección' })
    await fireEvent.click(screen.getByRole('checkbox', { name: 'Corrección OCR' }))
    await fireEvent.click(screen.getByRole('checkbox', { name: 'Resúmenes' }))
    await waitFor(() => expect(analyze).toBeEnabled())
  })

  it('saves a flow with both toggles and restores them', async () => {
    let stored: string | null = null
    mockInvoke.mockImplementation(async (command: string, ...rest: unknown[]) => {
      const args = rest[0] as Record<string, unknown> | undefined
      if (command === 'processing_list_batches') return { batches: [], nextCursor: null }
      if (command === 'settings_get') return args?.['key'] === 'batch_flows' ? stored : null
      if (command === 'settings_set') {
        stored = String(args?.['value'])
        return undefined
      }
      return undefined
    })
    render(BatchProcessingTab)

    const correction = await screen.findByRole('checkbox', { name: 'Corrección OCR' })
    const summary = screen.getByRole('checkbox', { name: 'Resúmenes' })
    await fireEvent.click(correction)
    await fireEvent.click(summary)
    await fireEvent.click(screen.getByRole('button', { name: 'Guardar como flujo' }))
    await fireEvent.input(screen.getByLabelText('Nombre del flujo'), {
      target: { value: 'Corregir y resumir' },
    })
    await fireEvent.click(screen.getByRole('button', { name: 'Guardar' }))

    await waitFor(() =>
      expect(JSON.parse(stored ?? '[]')[0].steps).toMatchObject({
        ocrCorrection: true,
        summary: true,
      })
    )

    // Back to the plain ticks, then the saved flow puts both back.
    await fireEvent.click(correction)
    await fireEvent.click(summary)
    expect(correction).not.toBeChecked()
    await fireEvent.click(screen.getByRole('button', { name: /Flujo guardado/ }))
    await fireEvent.click(screen.getByRole('menuitemradio', { name: 'Corregir y resumir' }))
    await waitFor(() => expect(correction).toBeChecked())
    expect(summary).toBeChecked()
  })

  it('draws the flow picker with the shared SelectTrigger', async () => {
    mockInvoke.mockImplementation(async (command: string) => {
      if (command === 'processing_list_batches') return { batches: [], nextCursor: null }
      return null
    })
    render(BatchProcessingTab)

    const trigger = await screen.findByRole('button', { name: 'Flujo guardado Elegir a mano' })
    expect(trigger).toHaveClass('select-trigger')
  })

  it('loads a flow saved before the two toggles existed with both off', async () => {
    mockInvoke.mockImplementation(async (command: string, ...rest: unknown[]) => {
      const args = rest[0] as Record<string, unknown> | undefined
      if (command === 'processing_list_batches') return { batches: [], nextCursor: null }
      if (command === 'settings_get')
        return args?.['key'] === 'batch_flows'
          ? JSON.stringify([
              {
                name: 'Viejo',
                steps: { ocr: true, embeddings: false, ner: false, triples: false, schemaId: '' },
              },
            ])
          : null
      return undefined
    })
    render(BatchProcessingTab)

    const correction = await screen.findByRole('checkbox', { name: 'Corrección OCR' })
    await fireEvent.click(await screen.findByRole('button', { name: /Flujo guardado/ }))
    await fireEvent.click(screen.getByRole('menuitemradio', { name: 'Viejo' }))

    await waitFor(() => expect(screen.getByRole('checkbox', { name: 'OCR' })).toBeChecked())
    expect(correction).not.toBeChecked()
    expect(screen.getByRole('checkbox', { name: 'Resúmenes' })).not.toBeChecked()
    expect(screen.getByRole('checkbox', { name: 'Incluir texto nativo' })).not.toBeChecked()
  })

  it('names the two new kinds in the task list like the other units', async () => {
    mockInvoke.mockImplementation(async (command: string, ...rest: unknown[]) => {
      const args = rest[0] as Record<string, unknown> | undefined
      if (command === 'processing_list_batches') {
        const states = args?.['states']
        if (Array.isArray(states) && states.includes('completed')) {
          return { batches: [], nextCursor: null }
        }
        return {
          batches: [
            {
              id: 'b-run',
              state: 'running',
              desiredState: 'run',
              operations: ['ocr_correction', 'summary'],
              revision: 2,
              createdAt: 1,
              updatedAt: 1,
              activeUnits: 2,
              failedUnits: 0,
              succeededUnits: 0,
            },
          ],
          nextCursor: null,
        }
      }
      if (command === 'processing_get_batch') return runningSnapshot()
      if (command === 'processing_list_tasks') {
        return {
          tasks: [
            { ...failedTask(), taskId: 'c1', kind: 'ocr_correction', state: 'succeeded' },
            { ...failedTask(), taskId: 's1', kind: 'summary', state: 'succeeded' },
          ],
          total: 2,
        }
      }
      return undefined
    })
    render(BatchProcessingTab)

    const [row] = await screen.findAllByText('b-run')
    if (!row) throw new Error('expected a batch row')
    await fireEvent.click(row)

    // Named as the operation picker names them, not by their internal kind.
    const cell = '.batch-tasks__plain, .batch-tasks__trigger span'
    expect(await screen.findByText('Corrección OCR', { selector: cell })).toBeInTheDocument()
    expect(screen.getByText('Resúmenes', { selector: cell })).toBeInTheDocument()
    expect(screen.queryByText('ocr_correction')).not.toBeInTheDocument()
    expect(screen.queryByText('summary')).not.toBeInTheDocument()
  })
})

describe('batch per-flow providers (ENT-004b)', () => {
  it('a custom pin skips the OpenRouter gate where the URL alone would not matter', async () => {
    mockInvoke.mockImplementation(async (command: string, ...rest: unknown[]) => {
      const args = rest[0] as Record<string, unknown> | undefined
      if (command === 'processing_list_batches') return { batches: [], nextCursor: null }
      if (command === 'settings_get') {
        const key = String(args?.['key'])
        // No key, no URL: only the explicit pin takes entities off OpenRouter.
        if (key === 'ner_provider') return 'custom'
        return null
      }
      return undefined
    })
    render(BatchProcessingTab)

    await screen.findByText('Legajo 1')
    await fireEvent.click(screen.getByText('Legajo 1'))
    // Free the button from embeddings first (Lite), then entities alone
    // must not close it: the pin says they run on the custom server.
    if (!LOCAL_ML) await fireEvent.click(screen.getByRole('checkbox', { name: 'Embeddings' }))
    const analyze = screen.getByRole('button', { name: 'Analizar selección' })
    await waitFor(() => expect(analyze).toBeEnabled())
    await fireEvent.click(screen.getByRole('checkbox', { name: 'Entidades' }))
    await waitFor(() => expect(analyze).toBeEnabled())
  })

  it('an explicit openrouter pin re-arms the gate in remote mode even with a custom URL', async () => {
    mockInvoke.mockImplementation(async (command: string, ...rest: unknown[]) => {
      const args = rest[0] as Record<string, unknown> | undefined
      if (command === 'processing_list_batches') return { batches: [], nextCursor: null }
      if (command === 'settings_get') {
        const key = String(args?.['key'])
        if (key === 'openai_compatible_base_url') return 'http://127.0.0.1:11434'
        if (key === 'ner_provider') return 'openrouter'
        // The pin alone does not force remote: the backend (`nlp/mod.rs`
        // `ner_fallback_config`) routes `llm_mode=local` to the local
        // engine, so this gate needs the explicit remote mode.
        if (key === 'llm_mode') return 'openrouter'
        return null
      }
      return undefined
    })
    render(BatchProcessingTab)

    await screen.findByText('Legajo 1')
    await fireEvent.click(screen.getByText('Legajo 1'))
    if (!LOCAL_ML) await fireEvent.click(screen.getByRole('checkbox', { name: 'Embeddings' }))
    const analyze = screen.getByRole('button', { name: 'Analizar selección' })
    await waitFor(() => expect(analyze).toBeEnabled())
    // The URL alone would take entities to the custom server; the pin
    // keeps them on OpenRouter, so the missing key blocks again.
    await fireEvent.click(screen.getByRole('checkbox', { name: 'Entidades' }))
    await waitFor(() => expect(analyze).toBeDisabled())
  })

  it.runIf(LOCAL_ML)(
    'in Pro, local mode runs pinned entities locally without a key or billing hint',
    async () => {
      mockInvoke.mockImplementation(async (command: string, ...rest: unknown[]) => {
        const args = rest[0] as Record<string, unknown> | undefined
        if (command === 'processing_list_batches') return { batches: [], nextCursor: null }
        if (command === 'settings_get') {
          const key = String(args?.['key'])
          if (key === 'ner_provider') return 'openrouter'
          if (key === 'llm_mode') return 'local'
          return null
        }
        if (command === 'processing_prepare')
          return { batchId: 'b-draft', created: true, members: 4 }
        if (command === 'processing_get_batch')
          return {
            ...draftSnapshot(),
            operations: ['embeddings', 'ner', 'ocr'],
            planningDone: true,
            tasksByKind: [{ name: 'ner', count: 2 }],
          }
        return undefined
      })
      render(BatchProcessingTab)

      await screen.findByText('Legajo 1')
      await fireEvent.click(screen.getByText('Legajo 1'))
      // The backend (`nlp/mod.rs` `ner_fallback_config`) routes
      // `llm_mode=local` to the local engine regardless of the pin, so
      // the missing OpenRouter key must not block the batch.
      await fireEvent.click(screen.getByRole('checkbox', { name: 'Entidades' }))
      const analyze = screen.getByRole('button', { name: 'Analizar selección' })
      await waitFor(() => expect(analyze).toBeEnabled())
      await fireEvent.click(analyze)

      expect(
        await screen.findByText(/2 documentos pasan por la búsqueda de entidades\./)
      ).toBeInTheDocument()
      expect(screen.queryByText(/consulta paga a OpenRouter/)).not.toBeInTheDocument()
    }
  )

  it('shows the translated sentence for a routing failure instead of the raw code', async () => {
    mockInvoke.mockImplementation(async (command: string, ...rest: unknown[]) => {
      const args = rest[0] as Record<string, unknown> | undefined
      if (command === 'processing_list_batches') {
        throw new Error('provider_disabled: the custom provider is disabled')
      }
      if (command === 'settings_get')
        return String(args?.['key']) === 'llm_mode' ? 'openrouter' : null
      return undefined
    })
    render(BatchProcessingTab)

    expect(
      await screen.findByText(
        'Proveedor deshabilitado: habilitalo en Configuración para volver a usarlo, sin perder tus modelos.'
      )
    ).toBeInTheDocument()
  })
})

describe('batch image preprocessing (S9/D9)', () => {
  function preprocessDraft() {
    return {
      ...draftSnapshot(),
      state: 'ready',
      planningDone: true,
      membersClassified: 4,
      operations: ['preprocess', 'ocr'],
      tasksByKind: [{ name: 'preprocess', count: 2 }],
    }
  }

  it('offers preprocess first and sends it alongside ocr', async () => {
    mockInvoke.mockImplementation(async (command: string, ...rest: unknown[]) => {
      const args = rest[0] as Record<string, unknown> | undefined
      if (command === 'processing_list_batches') return { batches: [], nextCursor: null }
      if (command === 'processing_prepare') {
        expect(args?.['operations']).toEqual(['preprocess', 'ocr', 'embeddings'])
        return { batchId: 'b-draft', created: true, members: 4 }
      }
      if (command === 'processing_get_batch') return preprocessDraft()
      return undefined
    })
    render(BatchProcessingTab)

    await screen.findByText('Legajo 1')
    const operations = screen.getByRole('group', { name: 'Operaciones' })
    const labels = within(operations)
      .getAllByRole('checkbox')
      .map((box) => box.closest('label')?.textContent?.trim())
    expect(labels[0]).toBe('Preprocesado')

    const preprocess = within(operations).getByRole('checkbox', { name: 'Preprocesado' })
    expect(preprocess).not.toBeChecked()
    await fireEvent.click(screen.getByText('Legajo 1'))
    await fireEvent.click(preprocess)
    await fireEvent.click(screen.getByRole('button', { name: 'Analizar selección' }))

    expect(await screen.findByText(/2 imágenes pasan por el preprocesado\./)).toBeInTheDocument()
  })

  it('lets preprocess alone enable the batch', async () => {
    mockInvoke.mockImplementation(async (command: string, ...rest: unknown[]) => {
      const args = rest[0] as Record<string, unknown> | undefined
      if (command === 'processing_list_batches') return { batches: [], nextCursor: null }
      if (command === 'processing_prepare') {
        expect(args?.['operations']).toEqual(['preprocess'])
        return { batchId: 'b-draft', created: true, members: 4 }
      }
      if (command === 'processing_get_batch')
        return { ...preprocessDraft(), operations: ['preprocess'] }
      return undefined
    })
    render(BatchProcessingTab)

    await screen.findByText('Legajo 1')
    await fireEvent.click(screen.getByText('Legajo 1'))
    await fireEvent.click(screen.getByRole('checkbox', { name: 'OCR' }))
    await fireEvent.click(screen.getByRole('checkbox', { name: 'Embeddings' }))
    const analyze = screen.getByRole('button', { name: 'Analizar selección' })
    await waitFor(() => expect(analyze).toBeDisabled())

    await fireEvent.click(screen.getByRole('checkbox', { name: 'Preprocesado' }))
    await waitFor(() => expect(analyze).toBeEnabled())
    await fireEvent.click(analyze)

    expect(await screen.findByRole('button', { name: 'Iniciar lote' })).toBeEnabled()
  })

  it('counts preprocess units as durable progress, not as unknown work', async () => {
    const running = {
      ...runningSnapshot(),
      operations: ['preprocess'],
      progressDone: 7,
      progressTotal: 10,
      tasksByKind: [{ name: 'preprocess', count: 4 }],
    }
    mockInvoke.mockImplementation(async (command: string, ...rest: unknown[]) => {
      const args = rest[0] as { states?: string[] } | undefined
      if (command === 'processing_list_batches') {
        if (!args?.states?.includes('running')) return { batches: [], nextCursor: null }
        return {
          batches: [
            {
              id: 'b-run',
              state: 'running',
              desiredState: 'run',
              operations: ['preprocess'],
              revision: 2,
              createdAt: 1,
              updatedAt: 2,
              activeUnits: 1,
              failedUnits: 0,
              succeededUnits: 2,
            },
          ],
          nextCursor: null,
        }
      }
      if (command === 'processing_get_batch') return running
      if (command === 'processing_list_tasks') return { tasks: [failedTask()], nextCursor: null }
      return undefined
    })
    render(BatchProcessingTab)

    await fireEvent.click(await screen.findByText('b-run'))

    expect(
      await screen.findByRole('progressbar', {
        name: '7 de 10 páginas o fragmentos procesados',
      })
    ).toHaveAttribute('aria-valuenow', '70')
    expect(screen.queryByText(/aún desconocido/)).not.toBeInTheDocument()
  })

  it('names preprocess in the task list like the other units', async () => {
    mockInvoke.mockImplementation(async (command: string, ...rest: unknown[]) => {
      const args = rest[0] as Record<string, unknown> | undefined
      if (command === 'processing_list_batches') {
        const states = args?.['states']
        if (Array.isArray(states) && states.includes('completed')) {
          return { batches: [], nextCursor: null }
        }
        return {
          batches: [
            {
              id: 'b-run',
              state: 'running',
              desiredState: 'run',
              operations: ['preprocess'],
              revision: 2,
              createdAt: 1,
              updatedAt: 1,
              activeUnits: 1,
              failedUnits: 0,
              succeededUnits: 0,
            },
          ],
          nextCursor: null,
        }
      }
      if (command === 'processing_get_batch') return runningSnapshot()
      if (command === 'processing_list_tasks') {
        return {
          tasks: [{ ...failedTask(), taskId: 'p1', kind: 'preprocess', state: 'succeeded' }],
          total: 1,
        }
      }
      return undefined
    })
    render(BatchProcessingTab)

    const [row] = await screen.findAllByText('b-run')
    if (!row) throw new Error('expected a batch row')
    await fireEvent.click(row)

    const cell = '.batch-tasks__plain, .batch-tasks__trigger span'
    expect(await screen.findByText('Preprocesado', { selector: cell })).toBeInTheDocument()
    expect(screen.queryByText('preprocess')).not.toBeInTheDocument()
  })

  it('saves a flow with preprocess and restores it', async () => {
    let stored: string | null = null
    mockInvoke.mockImplementation(async (command: string, ...rest: unknown[]) => {
      const args = rest[0] as Record<string, unknown> | undefined
      if (command === 'processing_list_batches') return { batches: [], nextCursor: null }
      if (command === 'settings_get') return args?.['key'] === 'batch_flows' ? stored : null
      if (command === 'settings_set') {
        stored = String(args?.['value'])
        return undefined
      }
      return undefined
    })
    render(BatchProcessingTab)

    const preprocess = await screen.findByRole('checkbox', { name: 'Preprocesado' })
    await fireEvent.click(preprocess)
    await fireEvent.click(screen.getByRole('button', { name: 'Guardar como flujo' }))
    await fireEvent.input(screen.getByLabelText('Nombre del flujo'), {
      target: { value: 'Preprocesar' },
    })
    await fireEvent.click(screen.getByRole('button', { name: 'Guardar' }))

    await waitFor(() =>
      expect(JSON.parse(stored ?? '[]')[0].steps).toMatchObject({ preprocess: true })
    )

    await fireEvent.click(preprocess)
    expect(preprocess).not.toBeChecked()
    await fireEvent.click(screen.getByRole('button', { name: /Flujo guardado/ }))
    await fireEvent.click(screen.getByRole('menuitemradio', { name: 'Preprocesar' }))
    await waitFor(() => expect(preprocess).toBeChecked())
  })

  it.runIf(!LOCAL_ML)(
    'asks for the orientation model before starting, and still starts when declined',
    async () => {
      mockInvoke.mockImplementation(async (command: string) => {
        if (command === 'processing_list_batches') return { batches: [], nextCursor: null }
        if (command === 'processing_prepare')
          return { batchId: 'b-draft', created: true, members: 4 }
        if (command === 'processing_get_batch') return preprocessDraft()
        if (command === 'doc_orientation_model_status')
          return { installed: false, bundled: false, bytes: 6_714_052 }
        if (command === 'processing_start') return runningSnapshot()
        if (command === 'processing_list_tasks') return { tasks: [failedTask()], nextCursor: null }
        return undefined
      })
      render(BatchProcessingTab)

      await screen.findByText('Legajo 1')
      await fireEvent.click(screen.getByText('Legajo 1'))
      await fireEvent.click(screen.getByRole('checkbox', { name: 'Preprocesado' }))
      await fireEvent.click(screen.getByRole('button', { name: 'Analizar selección' }))
      await fireEvent.click(await screen.findByText('Iniciar lote'))

      expect(
        await screen.findByRole('heading', { name: 'Modelo de orientación de documentos' })
      ).toBeInTheDocument()
      expect(mockInvoke).not.toHaveBeenCalledWith('processing_start', expect.anything())

      await fireEvent.click(screen.getByRole('button', { name: 'Solo enderezar' }))

      await waitFor(() => {
        expect(mockInvoke).toHaveBeenCalledWith(
          'processing_start',
          expect.objectContaining({ batchId: 'b-draft' })
        )
      })
      expect(mockInvoke).not.toHaveBeenCalledWith(
        'download_doc_orientation_model',
        expect.anything()
      )
      await screen.findByText('Detalle del lote')
    }
  )

  it.runIf(!LOCAL_ML)(
    'downloads the orientation model first when accepted, then starts',
    async () => {
      const order: string[] = []
      mockInvoke.mockImplementation(async (command: string) => {
        if (command === 'processing_list_batches') return { batches: [], nextCursor: null }
        if (command === 'processing_prepare')
          return { batchId: 'b-draft', created: true, members: 4 }
        if (command === 'processing_get_batch') return preprocessDraft()
        if (command === 'doc_orientation_model_status')
          return { installed: false, bundled: false, bytes: 6_714_052 }
        if (command === 'download_doc_orientation_model') {
          order.push('download')
          return { installed: true, bundled: false, bytes: 6_714_052 }
        }
        if (command === 'processing_start') {
          order.push('start')
          return runningSnapshot()
        }
        if (command === 'processing_list_tasks') return { tasks: [failedTask()], nextCursor: null }
        return undefined
      })
      render(BatchProcessingTab)

      await screen.findByText('Legajo 1')
      await fireEvent.click(screen.getByText('Legajo 1'))
      await fireEvent.click(screen.getByRole('checkbox', { name: 'Preprocesado' }))
      await fireEvent.click(screen.getByRole('button', { name: 'Analizar selección' }))
      await fireEvent.click(await screen.findByText('Iniciar lote'))

      await screen.findByRole('heading', { name: 'Modelo de orientación de documentos' })
      await fireEvent.click(screen.getByRole('button', { name: /^Descargar/ }))

      await waitFor(() => expect(order).toEqual(['download', 'start']))
      await screen.findByText('Detalle del lote')
    }
  )

  it.runIf(!LOCAL_ML)(
    'asks before resuming a paused batch with preprocess, and still resumes when declined',
    async () => {
      mockInvoke.mockImplementation(async (command: string) => {
        if (command === 'processing_list_batches') {
          return {
            batches: [
              {
                id: 'b-paused',
                state: 'paused',
                desiredState: 'pause',
                operations: ['preprocess', 'ocr'],
                revision: 3,
                createdAt: 1,
                updatedAt: 2,
                activeUnits: 0,
                failedUnits: 0,
                succeededUnits: 0,
              },
            ],
            nextCursor: null,
          }
        }
        if (command === 'doc_orientation_model_status')
          return { installed: false, bundled: false, bytes: 6_714_052 }
        if (command === 'processing_get_batch') return preprocessDraft()
        if (command === 'processing_control') return { affected: 1, snapshot: null }
        return undefined
      })
      render(BatchProcessingTab)

      await screen.findAllByText('b-paused')
      await fireEvent.click(screen.getByRole('button', { name: 'Reanudar' }))

      expect(
        await screen.findByRole('heading', { name: 'Modelo de orientación de documentos' })
      ).toBeInTheDocument()
      expect(mockInvoke).not.toHaveBeenCalledWith('processing_control', expect.anything())

      await fireEvent.click(screen.getByRole('button', { name: 'Solo enderezar' }))

      await waitFor(() => {
        expect(mockInvoke).toHaveBeenCalledWith(
          'processing_control',
          expect.objectContaining({
            request: expect.objectContaining({ action: 'resume', batchId: 'b-paused' }),
          })
        )
      })
      expect(mockInvoke).not.toHaveBeenCalledWith(
        'download_doc_orientation_model',
        expect.anything()
      )
    }
  )

  it.runIf(LOCAL_ML)('in Pro, preprocess starts without asking for the model', async () => {
    mockInvoke.mockImplementation(async (command: string) => {
      if (command === 'processing_list_batches') return { batches: [], nextCursor: null }
      if (command === 'processing_prepare') return { batchId: 'b-draft', created: true, members: 4 }
      if (command === 'processing_get_batch') return preprocessDraft()
      if (command === 'processing_start') return runningSnapshot()
      if (command === 'processing_list_tasks') return { tasks: [failedTask()], nextCursor: null }
      return undefined
    })
    render(BatchProcessingTab)

    await screen.findByText('Legajo 1')
    await fireEvent.click(screen.getByText('Legajo 1'))
    await fireEvent.click(screen.getByRole('checkbox', { name: 'Preprocesado' }))
    await fireEvent.click(screen.getByRole('button', { name: 'Analizar selección' }))
    await fireEvent.click(await screen.findByText('Iniciar lote'))

    await screen.findByText('Detalle del lote')
    expect(mockInvoke).not.toHaveBeenCalledWith('doc_orientation_model_status', expect.anything())
    expect(
      screen.queryByRole('heading', { name: 'Modelo de orientación de documentos' })
    ).not.toBeInTheDocument()
  })
})

describe('schema trial from the batch composer', () => {
  function backend(settings: Record<string, string | null>) {
    mockInvoke.mockImplementation(async (command: string, ...rest: unknown[]) => {
      const args = rest[0] as Record<string, unknown> | undefined
      if (command === 'processing_list_batches') return { batches: [], nextCursor: null }
      if (command === 'settings_get') return settings[String(args?.['key'])] ?? null
      if (command === 'extraction_schemas_list')
        return [{ id: 's1', name: 'Ficha', model: '', fields: [] }]
      if (command === 'extraction_trial_samples_list') return []
      return undefined
    })
  }

  async function chooseSchema() {
    render(BatchProcessingTab)
    await screen.findByText('Legajo 1')
    await fireEvent.click(await screen.findByRole('button', { name: 'Esquema propio Ninguno' }))
    await fireEvent.click(await screen.findByRole('menuitemradio', { name: 'Ficha' }))
    return screen.findByRole('button', { name: 'Procesar muestra aleatoria' })
  }

  it('samples the selected collections, whatever the other operations need', async () => {
    // No OpenRouter key: Lite embeddings are blocked, a custom-server schema is not.
    backend({ schema_provider: 'custom' })
    const start = await chooseSchema()
    expect(start).toBeDisabled()
    await fireEvent.click(screen.getByText('Legajo 1'))
    await waitFor(() => expect(start).toBeEnabled())
    expect(screen.queryByText(/consulta paga a OpenRouter/)).not.toBeInTheDocument()
    await fireEvent.click(start)
    await waitFor(() =>
      expect(mockInvoke).toHaveBeenCalledWith('extraction_trial_sample_create', {
        schemaId: 's1',
        collectionIds: ['c1'],
        size: 5,
      })
    )
  })

  it('is off, with the reason, when the schema goes to OpenRouter without a key', async () => {
    backend({ schema_provider: 'openrouter', llm_mode: 'openrouter' })
    const start = await chooseSchema()
    await fireEvent.click(screen.getByText('Legajo 1'))
    await waitFor(() =>
      expect(start).toHaveAccessibleDescription(/Primero cargá tu API key de OpenRouter/)
    )
    expect(start).toBeDisabled()
    expect(
      screen.getByText('Cada documento de la prueba es una consulta paga a OpenRouter.')
    ).toBeInTheDocument()
  })

  it('says the API is switched off when the key is there but disabled', async () => {
    backend({
      schema_provider: 'openrouter',
      llm_mode: 'openrouter',
      openrouter_api_key: 'secret_ref:openrouter_api_key',
      openrouter_api_key_disabled: '1',
    })
    const start = await chooseSchema()
    await waitFor(() => expect(start).toHaveAccessibleDescription(/OpenRouter está desactivada/))
    expect(start).toBeDisabled()
  })

  it.each([
    ['openrouter', 'ervidor', 'custom', true],
    ['custom', 'OpenRouter', 'openrouter', false],
  ])('follows a provider changed in the editor: %s to %s', async (from, row, to, enabled) => {
    const settings: Record<string, string> = {
      schema_provider: from,
      llm_mode: 'openrouter',
      openai_compatible_base_url: 'http://127.0.0.1:1',
    }
    backend(settings)
    const base = mockInvoke.getMockImplementation()!
    mockInvoke.mockImplementation(async (command: string, ...rest: unknown[]) => {
      const args = rest[0] as Record<string, unknown> | undefined
      if (command === 'settings_set') {
        settings[String(args?.['key'])] = String(args?.['value'])
        return undefined
      }
      if (command === 'llm_model_catalog')
        return [{ id: 'vendor/x', name: 'X', context_length: 1000 }]
      if (command === 'llm_local_model_ids') return { generation: 'g', ocrCorrection: 'q' }
      if (command === 'extraction_schemas_list')
        return [
          {
            id: 's1',
            name: 'Ficha',
            model: '',
            fields: [{ name: 'barco', description: '', repeatable: false }],
          },
        ]
      if (command === 'extraction_schema_save') return args?.['schema']
      return base(command, ...(rest as []))
    })
    await chooseSchema()
    await fireEvent.click(screen.getByText('Legajo 1'))
    await fireEvent.click(screen.getByRole('button', { name: 'Editar' }))
    const model = await screen.findByRole('combobox', { name: 'Modelo' })
    await waitFor(() => expect(model).toBeEnabled())
    await fireEvent.focus(model)
    const option = await waitFor(() => {
      const found = screen
        .getAllByRole('option')
        .find((o) => o.textContent!.includes('vendor/x') && o.textContent!.includes(row))
      expect(found).toBeDefined()
      return found!
    })
    await fireEvent.click(option)
    await fireEvent.click(screen.getByRole('button', { name: /Guardar esquema/ }))
    await waitFor(() => expect(settings['schema_provider']).toBe(to))
    await waitFor(() => {
      expect(screen.queryByRole('button', { name: /Guardar esquema/ })).not.toBeInTheDocument()
      const start = screen.getByRole('button', { name: 'Procesar muestra aleatoria' })
      if (enabled) expect(start).toBeEnabled()
      else expect(start).toBeDisabled()
    })
  })

  // In Pro `llm_mode` picks the engine before the schema's provider does.
  it.runIf(LOCAL_ML)('neither bills nor needs a key when llm_mode runs it locally', async () => {
    backend({ schema_provider: 'openrouter', llm_mode: 'local' })
    const start = await chooseSchema()
    await fireEvent.click(screen.getByText('Legajo 1'))
    await waitFor(() => expect(start).toBeEnabled())
    expect(screen.queryByText(/consulta paga a OpenRouter/)).not.toBeInTheDocument()
    expect(screen.getByText(/corre con el modelo local/)).toBeInTheDocument()
  })

  it.runIf(LOCAL_ML)('says auto mode may bill when the local model cannot run', async () => {
    backend({ schema_provider: 'openrouter', llm_mode: 'auto' })
    const start = await chooseSchema()
    await fireEvent.click(screen.getByText('Legajo 1'))
    await waitFor(() => expect(start).toBeEnabled())
    expect(screen.getByText(/Si no puede correr, cada documento/)).toBeInTheDocument()
  })
})

describe('which OCR a batch reads with', () => {
  const TINY_BYTES = 73_400_320
  const NOTICE = /unos 15 minutos por página/
  const CONSENT = 'Paquete de OCRL'

  interface Setup {
    mode?: { local_mode: boolean; high_on_cpu: boolean }
    engine?: string | null
    installed?: boolean
    operations?: string[]
    flows?: unknown[]
    download?: () => Promise<string>
    orientationMissing?: boolean
    batches?: unknown[]
    history?: unknown[]
    /** Fields over the snapshot the backend answers with. */
    snapshot?: Record<string, unknown>
    tasks?: unknown[]
  }

  /** With the shared engine chosen, unless `engine` says otherwise. */
  function setup(options: Setup = {}) {
    const engine = options.engine === undefined ? 'tiny' : options.engine
    const calls: string[] = []
    const sent: string[][] = []
    const state = { installed: options.installed ?? true, flows: '' }
    state.flows = JSON.stringify(options.flows ?? [])
    mockInvoke.mockImplementation(async (command: string, ...rest: unknown[]) => {
      const args = rest[0] as Record<string, unknown> | undefined
      switch (command) {
        case 'processing_list_batches': {
          const history = (args?.['states'] as string[]).includes('completed')
          return {
            batches: (history ? options.history : options.batches) ?? [],
            nextCursor: null,
          }
        }
        case 'ocr_local_high_info':
          return options.mode ?? { local_mode: false, high_on_cpu: false }
        case 'settings_get':
          if (args?.['key'] === 'ocrl_engine') return engine
          if (args?.['key'] === 'batch_flows') return state.flows
          return null
        case 'settings_set':
          state.flows = String(args?.['value'])
          return undefined
        case 'ppocr_v6_local_info':
          calls.push('info')
          return {
            installed: state.installed,
            download_bytes: TINY_BYTES,
            models_dir: '/models',
            repo_url: 'https://example.org',
          }
        case 'ppocr_v6_download_models': {
          calls.push('download')
          const answer = await (options.download?.() ?? Promise.resolve('already complete'))
          state.installed = true
          return answer
        }
        case 'doc_orientation_model_status':
          return {
            installed: !options.orientationMissing,
            bundled: false,
            bytes: 6_714_052,
          }
        case 'processing_prepare':
          calls.push('prepare')
          sent.push(args?.['operations'] as string[])
          return { batchId: 'b-draft', created: true, members: 4 }
        case 'processing_get_batch': {
          const operations = options.operations ?? sent.at(-1) ?? ['ocr']
          return {
            ...draftSnapshot(),
            state: 'ready',
            planningDone: true,
            operations,
            needsSharedOcrEngine: operations.includes('ocr_local_light'),
            ...options.snapshot,
          }
        }
        case 'processing_start':
          calls.push('start')
          return runningSnapshot()
        case 'processing_control':
          calls.push('control')
          return { affected: 1, snapshot: null }
        case 'processing_list_tasks':
          return { tasks: options.tasks ?? [], nextCursor: null }
        default:
          return undefined
      }
    })
    return { calls, sent, state }
  }

  const LOCAL = { local_mode: true, high_on_cpu: true }
  const choice = (name: 'OCRL' | 'OCRH') => screen.getByRole('radio', { name })

  /** Renders the form with a collection and OCR alone, so no other key counts. */
  async function open() {
    render(BatchProcessingTab)
    await fireEvent.click(await screen.findByText('Legajo 1'))
    await fireEvent.click(screen.getByRole('checkbox', { name: 'Embeddings' }))
    await waitFor(() =>
      expect(
        screen.getAllByRole('radio').some((radio) => (radio as HTMLInputElement).checked)
      ).toBe(true)
    )
  }

  const analyze = () => fireEvent.click(screen.getByRole('button', { name: 'Analizar selección' }))

  /** The draft is on screen and the form takes another analysis. */
  async function draftReady() {
    await screen.findByRole('button', { name: 'Iniciar lote' })
    await waitFor(() =>
      expect(screen.getByRole('button', { name: 'Analizar selección' })).toBeEnabled()
    )
  }

  it('discards the draft it replaces, whose pages would hold the new one back', async () => {
    const { calls, sent } = setup()
    await open()
    await analyze()
    await draftReady()
    await fireEvent.click(choice('OCRL'))
    await analyze()
    await waitFor(() => expect(sent).toHaveLength(2))
    expect(calls.filter((call) => call === 'prepare' || call === 'control')).toEqual([
      'prepare',
      'control',
      'prepare',
    ])
    expect(mockInvoke).toHaveBeenCalledWith('processing_control', {
      request: { action: 'cancel', batchId: 'b-draft', expectedRevision: 0 },
    })
  })

  // Resumed, cancelled or finished from the list of active batches.
  const SETTLED = [
    { state: 'running', desiredState: 'run', startedAt: 5 },
    { state: 'ready', desiredState: 'run', startedAt: null },
    { state: 'paused', desiredState: 'pause', startedAt: 5 },
    { state: 'cancelled', desiredState: 'cancel', startedAt: null },
    { state: 'completed', desiredState: 'run', startedAt: 5 },
  ]

  it.each(SETTLED)('forgets a draft that is $state by now, never cancels it', async (settled) => {
    const snapshot: Record<string, unknown> = {}
    const { calls, sent } = setup({ snapshot })
    await open()
    await analyze()
    await draftReady()
    Object.assign(snapshot, settled)
    await analyze()
    await waitFor(() => expect(sent).toHaveLength(2))
    expect(calls).not.toContain('control')
  })

  it.each(SETTLED)('discarding a draft that is $state by now only closes it', async (settled) => {
    const snapshot: Record<string, unknown> = {}
    const { calls } = setup({ snapshot })
    await open()
    await analyze()
    await draftReady()
    Object.assign(snapshot, settled)
    await fireEvent.click(screen.getByRole('button', { name: 'Descartar borrador' }))
    await waitFor(() =>
      expect(screen.queryByRole('button', { name: 'Iniciar lote' })).not.toBeInTheDocument()
    )
    expect(calls).not.toContain('control')
  })

  it('leaves alone the draft of other collections, to start it from the list', async () => {
    const { calls, sent } = setup({ snapshot: { collections: [{ id: 'other', name: 'Otra' }] } })
    await open()
    await analyze()
    await draftReady()
    await analyze()
    await waitFor(() => expect(sent).toHaveLength(2))
    expect(calls).not.toContain('control')
  })

  it('reads the draft again when it moves before the cancel lands', async () => {
    const { sent } = setup()
    const answer = mockInvoke.getMockImplementation()!
    let refusals = 1
    mockInvoke.mockImplementation(async (command: string, ...rest: unknown[]) => {
      if (command === 'processing_control' && refusals-- > 0) throw 'revision_conflict: moved'
      return answer(command, ...(rest as []))
    })
    await open()
    await analyze()
    await draftReady()
    await analyze()
    await waitFor(() => expect(sent).toHaveLength(2))
  })

  it('keeps the draft when the new analysis is not accepted', async () => {
    const { calls } = setup({ installed: false })
    await open()
    await analyze()
    await screen.findByRole('button', { name: 'Iniciar lote' })
    await fireEvent.click(choice('OCRL'))
    await analyze()
    await fireEvent.click(await screen.findByRole('button', { name: 'Cancelar' }))
    expect(calls).not.toContain('control')
    expect(screen.getByRole('button', { name: 'Iniciar lote' })).toBeInTheDocument()
  })

  it('starts in OCRH and offers OCRL only while OCR is ticked', async () => {
    setup()
    await open()

    expect(screen.getByRole('radiogroup', { name: 'Qué OCR usar' })).toBeEnabled()
    expect(choice('OCRH')).toBeChecked()
    expect(choice('OCRL')).not.toBeChecked()
    expect(screen.queryByRole('checkbox', { name: 'OCRH local' })).not.toBeInTheDocument()

    await fireEvent.click(screen.getByRole('checkbox', { name: 'OCR' }))
    expect(choice('OCRL')).toBeDisabled()
    expect(choice('OCRH')).toBeDisabled()
  })

  it.runIf(LOCAL_ML)('in Pro, starts in OCRL when the OCRH mode is local', async () => {
    setup({ mode: LOCAL })
    await open()

    expect(choice('OCRL')).toBeChecked()
  })

  it.each([
    { pick: 'OCRL', mode: undefined, expected: ['ocr', 'ocr_local_light'] },
    { pick: 'OCRH', mode: undefined, expected: ['ocr'] },
    ...(LOCAL_ML
      ? ([
          { pick: 'OCRL', mode: LOCAL, expected: ['ocr', 'ocr_local_light'] },
          { pick: 'OCRH', mode: LOCAL, expected: ['ocr', 'ocr_local_high'] },
        ] as const)
      : []),
  ] as const)('sends $expected for $pick with mode $mode', async ({ pick, mode, expected }) => {
    const { sent } = setup(mode ? { mode } : {})
    await open()

    await fireEvent.click(choice(pick))
    await analyze()

    // No GLM or OpenRouter key exists here: neither choice is gated on one.
    await waitFor(() => expect(sent).toEqual([expected]))
  })

  it('keeps native text independent of the choice, and sends no choice without OCR', async () => {
    const { sent } = setup()
    await open()

    await fireEvent.click(choice('OCRL'))
    await fireEvent.click(screen.getByRole('checkbox', { name: 'Incluir texto nativo' }))
    await analyze()
    await waitFor(() => expect(sent).toEqual([['ocr', 'ocr_include_native', 'ocr_local_light']]))

    await fireEvent.click(screen.getByRole('checkbox', { name: 'OCR' }))
    await fireEvent.click(screen.getByRole('checkbox', { name: 'Preprocesado' }))
    await analyze()
    await waitFor(() => expect(sent[1]).toEqual(['preprocess']))
  })

  it('asks for the missing package before preparing, and declining prepares nothing', async () => {
    const { calls } = setup({ installed: false })
    await open()
    await fireEvent.click(choice('OCRL'))
    await analyze()

    const dialog = await screen.findByRole('dialog', { name: CONSENT })
    expect(dialog).toHaveTextContent('70 MiB')
    await fireEvent.click(within(dialog).getByRole('button', { name: 'Cancelar' }))

    await waitFor(() => expect(screen.queryByRole('dialog')).not.toBeInTheDocument())
    expect(calls).toEqual(['info'])
    expect(choice('OCRL')).toBeChecked()
    expect(screen.getByRole('button', { name: 'Analizar selección' })).toBeEnabled()
  })

  it('downloads the package when accepted and then prepares', async () => {
    let finish!: (answer: string) => void
    const { calls, sent } = setup({
      installed: false,
      download: () => new Promise((resolve) => (finish = resolve)),
    })
    await open()
    await fireEvent.click(choice('OCRL'))
    await analyze()
    await fireEvent.click(await screen.findByRole('button', { name: 'Descargar (70 MiB)' }))

    await waitFor(() => expect(calls).toEqual(['info', 'download']))
    expect(screen.getByRole('button', { name: 'Cancelar' })).toBeDisabled()

    await act(() => finish('already complete'))
    await waitFor(() => expect(calls).toEqual(['info', 'download', 'prepare']))
    expect(sent).toEqual([['ocr', 'ocr_local_light']])
    expect(screen.queryByRole('dialog')).not.toBeInTheDocument()
  })

  it('shows a failed download and prepares nothing', async () => {
    const { calls } = setup({
      installed: false,
      download: () => Promise.reject(new Error('sin red')),
    })
    await open()
    await fireEvent.click(choice('OCRL'))
    await analyze()
    await fireEvent.click(await screen.findByRole('button', { name: 'Descargar (70 MiB)' }))

    expect(await screen.findByRole('alert')).toHaveTextContent('sin red')
    expect(calls).toEqual(['info', 'download'])
  })

  it('never asks with OCRH or with the package installed', async () => {
    const { calls } = setup({ installed: false })
    await open()
    await analyze()
    await waitFor(() => expect(calls).toEqual(['prepare']))
  })

  it('goes straight on with OCRL when the package is installed', async () => {
    const { calls } = setup()
    await open()
    await fireEvent.click(choice('OCRL'))
    await analyze()
    await waitFor(() => expect(calls).toEqual(['info', 'prepare']))
    expect(screen.queryByRole('dialog')).not.toBeInTheDocument()
  })

  it.runIf(LOCAL_ML).each([null, 'v5_latin'])(
    'never asks when Pro reads OCRL with PP-OCRv5 Latin (stored %j)',
    async (engine) => {
      const { calls, sent } = setup({
        installed: false,
        engine,
        mode: LOCAL,
        snapshot: { needsSharedOcrEngine: false },
      })
      await open()
      await fireEvent.click(choice('OCRL'))
      await analyze()
      await fireEvent.click(await screen.findByRole('button', { name: 'Iniciar lote' }))
      await waitFor(() => expect(calls).toEqual(['prepare', 'start']))
      expect(sent).toEqual([['ocr', 'ocr_local_light']])
      expect(screen.queryByRole('dialog')).not.toBeInTheDocument()
    }
  )

  it('asks again before starting a draft whose package is gone', async () => {
    const { calls, state } = setup()
    await open()
    await fireEvent.click(choice('OCRL'))
    await analyze()
    const start = await screen.findByRole('button', { name: 'Iniciar lote' })
    state.installed = false
    await fireEvent.click(start)

    await fireEvent.click(await screen.findByRole('button', { name: 'Cancelar' }))
    expect(calls).not.toContain('start')

    await fireEvent.click(start)
    await fireEvent.click(await screen.findByRole('button', { name: 'Descargar (70 MiB)' }))
    await waitFor(() => expect(calls.slice(-2)).toEqual(['download', 'start']))
  })

  it.runIf(!LOCAL_ML)('asks for both downloads, one after the other', async () => {
    const { calls } = setup({
      installed: false,
      orientationMissing: true,
      operations: ['ocr', 'ocr_local_light', 'preprocess'],
    })
    await open()
    await analyze()
    await fireEvent.click(await screen.findByRole('button', { name: 'Iniciar lote' }))

    await fireEvent.click(await screen.findByRole('button', { name: 'Descargar (70 MiB)' }))
    expect(
      await screen.findByRole('heading', { name: 'Modelo de orientación de documentos' })
    ).toBeInTheDocument()
    expect(calls).not.toContain('start')

    await fireEvent.click(screen.getByRole('button', { name: 'Solo enderezar' }))
    await waitFor(() => expect(calls.at(-1)).toBe('start'))
  })

  const paused = (operations: string[]) => ({
    id: 'b-paused',
    state: 'paused',
    desiredState: 'pause',
    operations,
    revision: 3,
    createdAt: 1,
    updatedAt: 2,
    activeUnits: 0,
    failedUnits: 0,
    succeededUnits: 0,
  })

  // Plain `ocr` too: in Pro with the OCRH mode in local it also means OCRL.
  it.each([[['ocr', 'ocr_local_light']], [['ocr']]])(
    'asks before resuming %j with pages for the shared engine; declining leaves it paused',
    async (operations) => {
      const { calls } = setup({
        installed: false,
        batches: [paused(operations)],
        snapshot: { needsSharedOcrEngine: true },
      })
      render(BatchProcessingTab)
      await screen.findAllByText('b-paused')
      await fireEvent.click(screen.getByRole('button', { name: 'Reanudar' }))

      const dialog = await screen.findByRole('dialog', { name: CONSENT })
      await fireEvent.click(within(dialog).getByRole('button', { name: 'Cancelar' }))
      expect(calls).not.toContain('control')

      await fireEvent.click(screen.getByRole('button', { name: 'Reanudar' }))
      await fireEvent.click(await screen.findByRole('button', { name: 'Descargar (70 MiB)' }))
      await waitFor(() => expect(calls.at(-1)).toBe('control'))
    }
  )

  it('resumes without asking a batch planned with another engine', async () => {
    const { calls } = setup({
      installed: false,
      batches: [paused(['ocr', 'ocr_local_light'])],
      snapshot: { needsSharedOcrEngine: false },
    })
    render(BatchProcessingTab)
    await screen.findAllByText('b-paused')
    await fireEvent.click(screen.getByRole('button', { name: 'Reanudar' }))

    await waitFor(() => expect(calls).toEqual(['control']))
  })

  describe('when pages wait for a missing package', () => {
    const SENTENCE = /paquete de OCRL falta o está dañado/i
    const waiting = {
      ...failedTask(),
      state: 'blocked',
      errorCode: 'configuration_required_ocrl',
      errorMessage: 'configuration: PP-OCRv6 Tiny models missing',
    }

    async function openDetail(options: Setup) {
      const context = setup({
        tasks: [waiting],
        ...options,
        snapshot: {
          ...runningSnapshot(),
          needsSharedOcrEngine: true,
          configurationBlockedTasks: 1,
          ...options.snapshot,
        },
      })
      render(BatchProcessingTab)
      batchStore.requestFocus('b-run')
      await screen.findByText('Detalle del lote')
      await screen.findByRole('table', { name: 'Tareas del lote' })
      return context
    }

    it('says so in the detail and downloads it after asking', async () => {
      const { calls } = await openDetail({ installed: false })

      const notice = (await screen.findByText(SENTENCE)).closest<HTMLElement>('[role="status"]')!
      expect(document.querySelector('[data-tooltip*="models missing"]')).toBeNull()
      await fireEvent.click(within(notice).getByRole('button', { name: 'Descargar' }))
      expect(calls).not.toContain('download')

      await fireEvent.click(await screen.findByRole('button', { name: 'Descargar (70 MiB)' }))
      await waitFor(() => expect(calls).toContain('download'))
      await waitFor(() => expect(screen.queryByText(SENTENCE)).not.toBeInTheDocument())
      // The backend requeues the tasks itself.
      expect(calls).not.toContain('control')
      expect(mockInvoke).not.toHaveBeenCalledWith('processing_retry', expect.anything())
    })

    it.each([
      { installed: true, snapshot: {} },
      { installed: false, snapshot: { needsSharedOcrEngine: false } },
      { installed: false, snapshot: { configurationBlockedTasks: 0 } },
    ])('shows no download for %j', async (options) => {
      await openDetail(options)
      await new Promise((done) => setTimeout(done, 20))
      expect(screen.queryByText(SENTENCE)).not.toBeInTheDocument()
    })
  })

  describe('while planning waits for another OCR engine', () => {
    const SENTENCE = /otro trabajo tiene en cola con otro motor de OCR/
    const busy = 'ocr_contract_busy: Ya hay un trabajo OCR incompatible en curso.'

    it('says it in the draft instead of looking stuck', async () => {
      setup({ snapshot: { planningDone: false, lastError: busy } })
      await open()
      await analyze()

      expect(await screen.findByText(SENTENCE)).toBeInTheDocument()
      expect(screen.queryByText(/ocr_contract_busy/)).not.toBeInTheDocument()
    })

    it('says it in the detail of a draft that outlived its panel', async () => {
      setup({ snapshot: { planningDone: false, lastError: busy } })
      render(BatchProcessingTab)
      batchStore.requestFocus('b-draft')

      expect(await screen.findByText(SENTENCE)).toBeInTheDocument()
    })

    it('says nothing once planning ends or without that error', async () => {
      setup({ snapshot: { planningDone: true, lastError: busy } })
      await open()
      await analyze()

      await screen.findByRole('button', { name: 'Iniciar lote' })
      expect(screen.queryByText(SENTENCE)).not.toBeInTheDocument()
    })
  })

  it.runIf(LOCAL_ML)('warns about the slow CPU only with local OCRH', async () => {
    setup({ mode: LOCAL })
    await open()
    expect(screen.queryByText(NOTICE)).not.toBeInTheDocument()

    await fireEvent.click(choice('OCRH'))
    expect(screen.getByText(NOTICE)).toBeInTheDocument()

    await fireEvent.click(choice('OCRL'))
    expect(screen.queryByText(NOTICE)).not.toBeInTheDocument()
  })

  it.runIf(LOCAL_ML)('drops the slow CPU notice with OCRL in auto mode without a key', async () => {
    setup({ mode: { local_mode: false, high_on_cpu: true } })
    await open()
    expect(screen.getByText(NOTICE)).toBeInTheDocument()

    await fireEvent.click(choice('OCRL'))
    expect(screen.queryByText(NOTICE)).not.toBeInTheDocument()
  })

  it.each([
    { pick: 'OCRL', line: 'El OCR se hace con OCRL, en este equipo.' },
    { pick: 'OCRH', line: 'El OCR se hace con OCRH.' },
  ] as const)('says in the draft that it reads with $pick', async ({ pick, line }) => {
    setup()
    await open()
    await fireEvent.click(choice(pick))
    await analyze()

    expect(await screen.findByText(line)).toBeInTheDocument()
  })

  it('names in the history the OCR a batch asked for', async () => {
    const batch = (id: string, operations: string[]) => ({
      id,
      state: 'completed',
      desiredState: 'run',
      operations,
      revision: 1,
      createdAt: 1,
      updatedAt: 1,
      activeUnits: 0,
      failedUnits: 0,
      succeededUnits: 1,
    })
    setup({
      history: [
        batch('b-light', ['ocr', 'ocr_local_light']),
        batch('b-high', ['ocr', 'ocr_local_high']),
        batch('b-plain', ['ocr']),
      ],
    })
    render(BatchProcessingTab)

    const ocrCell = async (id: string) =>
      within(
        (await screen.findByRole('button', { name: id })).closest<HTMLElement>('[role="row"]')!
      ).getAllByRole('cell')[3]!
    expect((await ocrCell('b-light')).textContent?.trim()).toBe('OCRL')
    expect((await ocrCell('b-high')).textContent?.trim()).toBe('OCRH')
    // An older batch followed the OCRH mode of its day, which it did not keep.
    expect((await ocrCell('b-plain')).textContent?.trim()).toBe('Incluida')
  })

  describe('in saved flows', () => {
    const old = (ocrLocalHigh: boolean) => ({
      name: 'Viejo',
      steps: { ocr: true, ocrLocalHigh, embeddings: false, schemaId: '' },
    })

    async function apply(name: string) {
      await fireEvent.click(screen.getByRole('button', { name: /Flujo guardado/ }))
      await fireEvent.click(await screen.findByRole('menuitemradio', { name }))
    }

    it('saves the choice and restores it', async () => {
      const { state } = setup()
      await open()
      await fireEvent.click(choice('OCRL'))
      await fireEvent.click(screen.getByRole('button', { name: 'Guardar como flujo' }))
      await fireEvent.input(screen.getByLabelText('Nombre del flujo'), {
        target: { value: 'Rápido' },
      })
      await fireEvent.click(screen.getByRole('button', { name: 'Guardar' }))
      await waitFor(() =>
        expect(JSON.parse(state.flows)[0].steps).toMatchObject({
          ocrChoice: 'ocrl',
          ocrLocalHigh: false,
        })
      )

      await fireEvent.click(choice('OCRH'))
      await apply('Rápido')
      await waitFor(() => expect(choice('OCRL')).toBeChecked())
    })

    it('tells an older build to run local OCRH when the flow chose OCRH', async () => {
      const { state } = setup()
      await open()
      await fireEvent.click(screen.getByRole('button', { name: 'Guardar como flujo' }))
      await fireEvent.input(screen.getByLabelText('Nombre del flujo'), {
        target: { value: 'Preciso' },
      })
      await fireEvent.click(screen.getByRole('button', { name: 'Guardar' }))
      await waitFor(() =>
        expect(JSON.parse(state.flows)[0].steps).toMatchObject({
          ocrChoice: 'ocrh',
          ocrLocalHigh: true,
        })
      )
    })

    it.each([
      { high: false, mode: undefined, expected: 'OCRH' },
      { high: true, mode: undefined, expected: 'OCRH' },
      ...(LOCAL_ML
        ? ([
            { high: false, mode: LOCAL, expected: 'OCRL' },
            { high: true, mode: LOCAL, expected: 'OCRH' },
          ] as const)
        : []),
    ] as const)(
      'runs an older flow (local OCRH $high, mode $mode) as before: $expected',
      async ({ high, mode, expected }) => {
        setup({ flows: [old(high)], ...(mode ? { mode } : {}) })
        await open()
        await fireEvent.click(choice(expected === 'OCRL' ? 'OCRH' : 'OCRL'))
        await apply('Viejo')
        await waitFor(() => expect(choice(expected)).toBeChecked())
      }
    )
  })
})
