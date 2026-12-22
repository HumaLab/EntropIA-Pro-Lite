/** @vitest-environment jsdom */

import { cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/svelte'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { tick } from 'svelte'
import { invoke } from '@tauri-apps/api/core'
import * as db from '$lib/db'
import { locale } from '$lib/i18n'
import * as research from '$lib/research'
import type {
  HomeSnapshot,
  HomeActivityEntry,
  HomeRecentActivitySource,
  HomeWritingDocumentSource,
} from '$lib/home'
import type { SyncStatus } from '$lib/sync'
import type { BatchGlobalSummary, BatchSummary } from '$lib/batch-processing'
import {
  CREATE_COLLECTION_EVENT,
  DOCUMENT_EXPLORER_COLLECTION_CHANGED_EVENT,
  DOCUMENT_EXPLORER_COLLECTIONS_CHANGED_EVENT,
} from '$lib/document-explorer'
import { LOCAL_ML } from '$lib/capabilities'
import HomeView from './HomeView.svelte'
import { onSettingsTabRequest } from '$lib/settings-tab-request'

/** Drains the pending Settings tab request, as a Settings view mounting would. */
function takeSettingsTab(): string[] {
  const tabs: string[] = []
  onSettingsTabRequest((tab) => tabs.push(tab))()
  return tabs
}

const EMPTY_BATCH_SUMMARY: BatchGlobalSummary = {
  init: null,
  initError: null,
  active: [],
  recoveredBatches: 0,
}

const {
  homeRef,
  navigationRef,
  workspaceRef,
  syncStoreRef,
  batchStoreRef,
  writingRef,
  ragChatRef,
} = vi.hoisted(() => ({
  homeRef: {
    loadHomeSnapshot: vi.fn(),
    refreshHomeProcessing: vi.fn(),
    resumePausedEmbeddings: vi.fn(),
  },
  navigationRef: {
    navigate: vi.fn(),
    openRootSection: vi.fn(),
  },
  workspaceRef: {
    navigateActive: vi.fn(),
  },
  writingRef: {
    createDocument: vi.fn(),
    // Plain mutable snapshot, read once per click (not a live subscription):
    // tests set it directly before firing the "Escribir" action.
    snapshot: { open: null, content: null, refusal: null } as {
      open: { id: string; title: string } | null
      content: unknown
      refusal: unknown
    },
  },
  ragChatRef: {
    initialize: vi.fn(),
    startNew: vi.fn(),
  },
  syncStoreRef: {
    status: { state: 'disabled' } as SyncStatus,
    subscribers: new Set<(status: SyncStatus) => void>(),
  },
  batchStoreRef: {
    summary: {
      init: null,
      initError: null,
      active: [],
      recoveredBatches: 0,
    } as BatchGlobalSummary,
    subscribers: new Set<(summary: BatchGlobalSummary) => void>(),
    requestFocus: vi.fn(),
  },
}))

vi.mock('$lib/home', async (importOriginal) => {
  const actual = await importOriginal<typeof import('$lib/home')>()
  return {
    ...actual,
    loadHomeSnapshot: homeRef.loadHomeSnapshot,
    refreshHomeProcessing: homeRef.refreshHomeProcessing,
    resumePausedEmbeddings: homeRef.resumePausedEmbeddings,
  }
})

vi.mock('@tauri-apps/api/event', () => ({ listen: processingEventRef.listen }))

const processingEventRef = vi.hoisted(() => {
  const listeners = new Map<string, (event: { payload: unknown }) => void>()
  const listen = vi.fn((name: string, callback: (event: { payload: unknown }) => void) => {
    listeners.set(name, callback)
    return Promise.resolve(() => {
      listeners.delete(name)
    })
  })
  return { listeners, listen }
})

const sampleRef = vi.hoisted(() => ({
  loadSampleCollection: vi.fn(async () => ({ id: 'sample', name: 'Ejemplo' })),
}))
vi.mock('$lib/sample-collection', () => sampleRef)

const settingsRef = vi.hoisted(() => ({ values: new Map<string, string>() }))
vi.mock('$lib/settings', () => ({
  settingsGet: vi.fn(async (key: string) => settingsRef.values.get(key) ?? null),
  settingsSet: vi.fn(async (key: string, value: string) => void settingsRef.values.set(key, value)),
}))

vi.mock('$lib/pane-context', () => ({
  getNavigation: () => navigationRef,
  getPaneId: () => 'pane-test',
}))

// `$lib/document-explorer`'s `requestCreateCollection` now reaches the
// active tab through `workspace.navigateActive` (Task 1.6): the same
// `workspaceRef` mock below observes that indirect call.
vi.mock('$lib/workspace', () => ({
  workspace: workspaceRef,
}))

vi.mock('$lib/writing', async (importOriginal) => {
  const actual = await importOriginal<typeof import('$lib/writing')>()
  return {
    ...actual,
    writing: writingRef,
  }
})

vi.mock('$lib/rag-chat', () => ({
  ragChat: ragChatRef,
}))

vi.mock('$lib/batch-processing', () => ({
  batchStore: {
    snapshot: () => batchStoreRef.summary,
    subscribe: (run: (summary: BatchGlobalSummary) => void) => {
      batchStoreRef.subscribers.add(run)
      run(batchStoreRef.summary)
      return () => batchStoreRef.subscribers.delete(run)
    },
    initialize: vi.fn().mockResolvedValue(undefined),
    requestFocus: batchStoreRef.requestFocus,
  },
}))

function setBatchSummary(summary: BatchGlobalSummary) {
  batchStoreRef.summary = summary
  batchStoreRef.subscribers.forEach((run) => run(summary))
}

function makeActiveBatch(overrides: Partial<BatchSummary> = {}): BatchSummary {
  return {
    id: 'batch-1',
    state: 'running',
    desiredState: 'running',
    operations: ['ocr'],
    revision: 1,
    priority: 0,
    createdAt: 0,
    updatedAt: 0,
    activeUnits: 816,
    failedUnits: 0,
    succeededUnits: 428,
    ...overrides,
  }
}

vi.mock('$lib/sync-store', () => ({
  syncStore: {
    get status() {
      return syncStoreRef.status
    },
    subscribe: (run: (status: SyncStatus) => void) => {
      syncStoreRef.subscribers.add(run)
      run(syncStoreRef.status)
      return () => syncStoreRef.subscribers.delete(run)
    },
    initialize: vi.fn().mockResolvedValue(undefined),
  },
}))

function setSyncStatus(status: SyncStatus) {
  syncStoreRef.status = status
  syncStoreRef.subscribers.forEach((run) => run(status))
}

function deferred<T>() {
  let resolve!: (value: T) => void
  let reject!: (reason: unknown) => void
  const promise = new Promise<T>((res, rej) => {
    resolve = res
    reject = rej
  })
  return { promise, resolve, reject }
}

const now = new Date('2026-09-23T12:00:00Z')

const ACTIVITY_ENTRIES: HomeActivityEntry[] = [
  {
    id: 'item-1',
    title: 'Acta fundacional',
    collectionName: 'Historia argentina',
    process: 'ocr',
    activityAt: new Date(now.getTime() - 1 * 60 * 60 * 1000),
    view: {
      name: 'item',
      collectionId: 'col-1',
      collectionName: 'Historia argentina',
      itemId: 'item-1',
      itemTitle: 'Acta fundacional',
    },
  },
  {
    id: 'item-2',
    title: 'Carta abierta',
    collectionName: 'Filosofía antigua',
    process: 'import',
    activityAt: new Date(now.getTime() - 5 * 60 * 60 * 1000),
    view: {
      name: 'item',
      collectionId: 'col-2',
      collectionName: 'Filosofía antigua',
      itemId: 'item-2',
      itemTitle: 'Carta abierta',
    },
  },
  {
    id: 'item-3',
    title: 'Informe preliminar',
    collectionName: 'Historia argentina',
    process: 'import',
    activityAt: new Date(now.getTime() - 1 * 24 * 60 * 60 * 1000),
    view: {
      name: 'item',
      collectionId: 'col-1',
      collectionName: 'Historia argentina',
      itemId: 'item-3',
      itemTitle: 'Informe preliminar',
    },
  },
  {
    id: 'item-4',
    title: 'Nota de archivo',
    collectionName: 'Colección extra',
    process: 'import',
    activityAt: new Date(now.getTime() - 2 * 24 * 60 * 60 * 1000),
    view: {
      name: 'item',
      collectionId: 'col-3',
      collectionName: 'Colección extra',
      itemId: 'item-4',
      itemTitle: 'Nota de archivo',
    },
  },
  {
    id: 'item-5',
    title: 'Registro fotográfico',
    collectionName: 'Historia argentina',
    process: 'import',
    activityAt: new Date(now.getTime() - 3 * 24 * 60 * 60 * 1000),
    view: {
      name: 'item',
      collectionId: 'col-1',
      collectionName: 'Historia argentina',
      itemId: 'item-5',
      itemTitle: 'Registro fotográfico',
    },
  },
  {
    id: 'item-6',
    title: 'Documento excedente',
    collectionName: 'Colección extra',
    process: 'import',
    activityAt: new Date(now.getTime() - 4 * 24 * 60 * 60 * 1000),
    view: {
      name: 'item',
      collectionId: 'col-3',
      collectionName: 'Colección extra',
      itemId: 'item-6',
      itemTitle: 'Documento excedente',
    },
  },
]

function makeSnapshot(overrides: Partial<HomeSnapshot> = {}): HomeSnapshot {
  return {
    stats: {
      collections: 14,
      items: 2193,
      ocr: 618,
      ocrUniverse: 2060,
      stt: 24,
      sttUniverse: 60,
      text: 1087,
      textUniverse: 3105,
      embeddings: 630,
      pendingOcr: 4,
      pendingEmbeddings: 12,
      pausedEmbeddings: 0,
    },
    continuar: [
      {
        kind: 'collection',
        id: 'col-1',
        title: 'Historia argentina',
        size: 19,
        wordCount: null,
        updatedAt: new Date(now.getTime() - 8 * 60 * 60 * 1000),
        view: { name: 'collection', id: 'col-1', collectionName: 'Historia argentina' },
      },
      {
        kind: 'writing',
        id: 'doc-1',
        title: 'Borrador de tesis',
        size: null,
        wordCount: null,
        updatedAt: new Date(now.getTime() - 24 * 60 * 60 * 1000),
        view: { name: 'writing', documentId: 'doc-1', documentTitle: 'Borrador de tesis' },
      },
      {
        kind: 'research',
        id: 'job-1',
        title: 'Impacto de la reforma',
        size: null,
        wordCount: null,
        updatedAt: null,
        view: { name: 'investigation', jobId: 'job-1', title: 'Impacto de la reforma' },
      },
      {
        kind: 'collection',
        id: 'col-2',
        title: 'Filosofía antigua',
        size: 7,
        wordCount: null,
        updatedAt: new Date(now.getTime() - 2 * 24 * 60 * 60 * 1000),
        view: { name: 'collection', id: 'col-2', collectionName: 'Filosofía antigua' },
      },
      {
        kind: 'collection',
        id: 'col-3',
        title: 'Sociología rural',
        size: 3,
        wordCount: null,
        updatedAt: new Date(now.getTime() - 3 * 24 * 60 * 60 * 1000),
        view: { name: 'collection', id: 'col-3', collectionName: 'Sociología rural' },
      },
    ],
    activity: ACTIVITY_ENTRIES,
    isFirstRun: false,
    errors: {},
    ...overrides,
  }
}

describe('HomeView', () => {
  beforeEach(() => {
    locale.set('es')
    navigationRef.navigate.mockReset()
    navigationRef.openRootSection.mockReset()
    workspaceRef.navigateActive.mockReset()
    syncStoreRef.status = { state: 'disabled' } as SyncStatus
    syncStoreRef.subscribers.clear()
    homeRef.loadHomeSnapshot.mockReset()
    homeRef.refreshHomeProcessing.mockReset().mockResolvedValue(undefined)
    writingRef.createDocument.mockReset()
    writingRef.snapshot = { open: null, content: null, refusal: null }
    ragChatRef.initialize.mockReset().mockResolvedValue(undefined)
    ragChatRef.startNew.mockReset()
    batchStoreRef.requestFocus.mockReset()
    batchStoreRef.summary = { ...EMPTY_BATCH_SUMMARY, active: [] }
    batchStoreRef.subscribers.clear()
    processingEventRef.listeners.clear()
    processingEventRef.listen.mockClear()
  })

  afterEach(() => {
    cleanup()
    locale.set('es')
  })

  it('renders the startup page shell with the Inicio header', async () => {
    homeRef.loadHomeSnapshot.mockResolvedValue(makeSnapshot())
    const { container } = render(HomeView)

    const root = container.querySelector('.home-view')
    expect(root).not.toBeNull()
    expect(root).toHaveClass('page-shell')

    // Eyebrow "Inicio" over the heading "Espacio de trabajo", then the short line.
    expect(
      screen.getByRole('heading', { level: 1, name: 'Espacio de trabajo' })
    ).toBeInTheDocument()
    expect(root!.querySelector('.page-header__eyebrow')).toHaveTextContent('Inicio')
    expect(
      screen.getByText('Para organizar, procesar, explorar, analizar y escribir con trazabilidad.')
    ).toBeInTheDocument()
    await waitFor(() => expect(homeRef.loadHomeSnapshot).toHaveBeenCalled())
  })

  it('renders the English header when the locale is English', async () => {
    homeRef.loadHomeSnapshot.mockResolvedValue(makeSnapshot())
    locale.set('en')
    const { container } = render(HomeView)

    expect(screen.getByRole('heading', { level: 1, name: 'Workspace' })).toBeInTheDocument()
    expect(container.querySelector('.page-header__eyebrow')).toHaveTextContent('Home')
    expect(
      screen.getByText('To organize, process, explore, analyze and write with traceability.')
    ).toBeInTheDocument()
    await waitFor(() => expect(homeRef.loadHomeSnapshot).toHaveBeenCalled())
  })

  describe('loading state', () => {
    it('renders the layout skeleton without numbers while the snapshot loads', async () => {
      const { promise, resolve } = deferred<HomeSnapshot>()
      homeRef.loadHomeSnapshot.mockReturnValue(promise)

      render(HomeView)

      expect(screen.getByText('Continuar')).toBeInTheDocument()
      expect(screen.getByText('Estado del corpus')).toBeInTheDocument()
      expect(screen.queryByText('2.193')).not.toBeInTheDocument()

      resolve(makeSnapshot())
      await waitFor(() => expect(screen.getByText('2.193')).toBeInTheDocument())
    })
  })

  describe('panel loading and processing refresh', () => {
    const corpus = vi.fn<() => Promise<NonNullable<HomeSnapshot['stats']>>>()
    const recent = vi.fn<() => Promise<HomeRecentActivitySource[]>>()
    const findAllWithItemCounts = vi.fn()
    const readWriting = vi.fn<() => Promise<HomeWritingDocumentSource[]>>()
    const defaultInvoke = vi.mocked(invoke).getMockImplementation()!
    const collection = {
      id: 'col-1',
      name: 'Historia argentina',
      updatedAt: now.getTime(),
      itemCount: 19,
    }
    const acta: HomeRecentActivitySource = {
      id: 'item-1',
      title: 'Acta fundacional',
      collectionId: 'col-1',
      collectionName: 'Historia argentina',
      process: 'ocr',
      activityAt: now.getTime(),
    }

    beforeEach(async () => {
      const home = await vi.importActual<typeof import('$lib/home')>('$lib/home')
      homeRef.loadHomeSnapshot.mockImplementation(home.loadHomeSnapshot)
      homeRef.refreshHomeProcessing.mockImplementation(home.refreshHomeProcessing)
      corpus.mockReset().mockResolvedValue(makeSnapshot().stats!)
      recent.mockReset().mockResolvedValue([acta])
      findAllWithItemCounts.mockReset().mockResolvedValue([collection])
      vi.spyOn(db, 'getStore').mockReturnValue({
        items: { getCorpusStats: corpus, findRecentActivity: recent },
        collections: { findAllWithItemCounts },
      } as unknown as ReturnType<typeof db.getStore>)
      vi.spyOn(research, 'researchList').mockResolvedValue({
        jobs: [],
        collections: [],
        modalidades: [],
      })
      readWriting.mockReset().mockResolvedValue([])
      vi.mocked(invoke).mockImplementation((command, args, options) =>
        command === 'writing_list_documents' ? readWriting() : defaultInvoke(command, args, options)
      )
    })

    afterEach(() => {
      vi.mocked(db.getStore).mockRestore()
      vi.mocked(research.researchList).mockRestore()
      vi.mocked(invoke).mockImplementation(defaultInvoke)
      vi.useRealTimers()
    })

    it('renders fresh dated rows before a slow source and keeps focus as the final list fills in', async () => {
      vi.useFakeTimers()
      const started = Date.now()
      const collections = deferred<(typeof collection)[]>()
      const writing = deferred<HomeWritingDocumentSource[]>()
      const jobs = deferred<Awaited<ReturnType<typeof research.researchList>>>()
      findAllWithItemCounts.mockReturnValueOnce(collections.promise)
      readWriting.mockReturnValueOnce(writing.promise)
      vi.mocked(research.researchList).mockReturnValueOnce(jobs.promise)
      setTimeout(() => collections.resolve([collection]), 20)
      setTimeout(
        () =>
          writing.resolve([
            {
              id: 'doc-1',
              title: 'Manuscrito reciente',
              updated_at: collection.updatedAt + 1,
              current_content_json: JSON.stringify({
                doc: { content: [{ text: 'dos palabras' }] },
              }),
            },
          ]),
        1500
      )
      setTimeout(
        () =>
          jobs.resolve({
            jobs: [
              {
                id: 'job-1',
                title: 'Pregunta abierta',
                question: 'Pregunta abierta',
                status: 'done',
                phase: 'report',
                llm_calls: 0,
                max_llm_calls: null,
                cost: null,
                max_cost: null,
                close_reason: null,
              },
            ],
            collections: [],
            modalidades: [],
          }),
        6000
      )
      render(HomeView)
      const section = within(screen.getByRole('region', { name: 'Continuar' }))
      const timeline: Array<{ ms: number; rows: string[] }> = []
      function observeRows() {
        timeline.push({
          ms: Date.now() - started,
          rows: section
            .queryAllByRole('button')
            .map((row) => row.querySelector('.home-view__continuar-row-title')!.textContent!),
        })
      }

      await vi.advanceTimersByTimeAsync(20)
      await tick()
      observeRows()
      const firstRow = section.queryByRole('button', { name: /Historia argentina/ })
      firstRow?.focus()

      await vi.advanceTimersByTimeAsync(1480)
      await tick()
      observeRows()
      if (firstRow) expect(firstRow).toHaveFocus()

      await vi.advanceTimersByTimeAsync(4500)
      await tick()
      observeRows()
      expect(timeline).toEqual([
        { ms: 20, rows: ['Historia argentina'] },
        { ms: 1500, rows: ['Manuscrito reciente', 'Historia argentina'] },
        { ms: 6000, rows: ['Manuscrito reciente', 'Historia argentina', 'Pregunta abierta'] },
      ])
      expect(section.getByText(/2 palabras/)).toBeInTheDocument()
      expect(section.getByRole('button', { name: /Historia argentina/ })).toBe(firstRow)
      expect(firstRow).toHaveFocus()
      await fireEvent.click(firstRow!)
      expect(workspaceRef.navigateActive).toHaveBeenCalledWith(makeSnapshot().continuar[0]!.view)
    })

    it('keeps cross-pane collection changes when the initial read arrives late', async () => {
      const initial = deferred<Array<typeof collection>>()
      const initialJobs = deferred<Awaited<ReturnType<typeof research.researchList>>>()
      findAllWithItemCounts.mockReturnValueOnce(initial.promise)
      vi.mocked(research.researchList).mockReturnValueOnce(initialJobs.promise)
      const view = render(HomeView)
      await vi.waitFor(() => expect(findAllWithItemCounts).toHaveBeenCalledTimes(1))
      const refresh = deferred<Awaited<ReturnType<typeof research.researchList>>>()
      findAllWithItemCounts.mockResolvedValueOnce([{ ...collection, name: 'Archivo nuevo' }])
      vi.mocked(research.researchList).mockReturnValueOnce(refresh.promise)
      window.dispatchEvent(new Event(DOCUMENT_EXPLORER_COLLECTIONS_CHANGED_EVENT))
      initial.resolve([collection])
      await vi.waitFor(() => expect(findAllWithItemCounts).toHaveBeenCalledTimes(2))
      await tick()
      expect(screen.queryByRole('button', { name: /Historia argentina|Archivo nuevo/ })).toBeNull()
      refresh.resolve({ jobs: [], collections: [], modalidades: [] })
      expect(await screen.findByRole('button', { name: /Archivo nuevo/ })).toBeInTheDocument()
      initialJobs.resolve({ jobs: [], collections: [], modalidades: [] })
      await homeRef.loadHomeSnapshot.mock.results[0]!.value
      await tick()
      expect(screen.getByRole('button', { name: /Archivo nuevo/ })).toBeInTheDocument()
      expect(screen.queryByRole('button', { name: /Historia argentina/ })).not.toBeInTheDocument()
      window.dispatchEvent(new Event(DOCUMENT_EXPLORER_COLLECTION_CHANGED_EVENT))
      expect(await screen.findByRole('button', { name: /Historia argentina/ })).toBeInTheDocument()
      view.unmount()
      window.dispatchEvent(new Event(DOCUMENT_EXPLORER_COLLECTIONS_CHANGED_EVENT))
      expect(findAllWithItemCounts).toHaveBeenCalledTimes(3)
    })

    it('opens recent activity and shows corpus numbers while Continuar is still loading', async () => {
      const slowContinuar = deferred<Array<typeof collection>>()
      findAllWithItemCounts.mockReturnValueOnce(slowContinuar.promise)
      render(HomeView)

      await vi.waitFor(() => expect(screen.queryByText('2.193')).toBeInTheDocument())
      const row = screen.getByRole('row', { name: /Acta fundacional/ })
      expect(screen.queryByRole('button', { name: /Historia argentina/ })).not.toBeInTheDocument()
      await fireEvent.keyDown(row, { key: 'Enter' })
      expect(workspaceRef.navigateActive).toHaveBeenCalledWith(ACTIVITY_ENTRIES[0]!.view)

      slowContinuar.resolve([collection])
      expect(await screen.findByRole('button', { name: /Historia argentina/ })).toBeInTheDocument()
    })

    it('opens Continuar while corpus and activity are pending, then reports a corpus failure locally', async () => {
      const slowCorpus = deferred<NonNullable<HomeSnapshot['stats']>>()
      const slowActivity = deferred<HomeRecentActivitySource[]>()
      corpus.mockReturnValueOnce(slowCorpus.promise)
      recent.mockReturnValueOnce(slowActivity.promise)
      render(HomeView)

      await vi.waitFor(() =>
        expect(screen.queryByRole('button', { name: /Historia argentina/ })).toBeInTheDocument()
      )
      const entry = screen.getByRole('button', { name: /Historia argentina/ })
      expect(screen.queryByText('2.193')).not.toBeInTheDocument()
      expect(screen.queryByRole('table', { name: 'Actividad reciente' })).not.toBeInTheDocument()
      await fireEvent.click(entry)
      expect(workspaceRef.navigateActive).toHaveBeenCalledWith(makeSnapshot().continuar[0]!.view)

      slowCorpus.reject(new Error('stats unavailable'))
      expect(await screen.findByRole('alert')).toHaveTextContent('stats unavailable')
      expect(entry).toBeInTheDocument()
      slowActivity.resolve([acta])
      expect(await screen.findByRole('row', { name: /Acta fundacional/ })).toBeInTheDocument()
    })

    it('autoloads once when Continuar is empty without waiting for the other panels', async () => {
      const initialCorpus = deferred<NonNullable<HomeSnapshot['stats']>>()
      const initialActivity = deferred<HomeRecentActivitySource[]>()
      const stats = makeSnapshot().stats!
      corpus
        .mockReturnValueOnce(initialCorpus.promise)
        .mockResolvedValueOnce({ ...stats, items: 9 })
      recent.mockReturnValueOnce(initialActivity.promise)
      findAllWithItemCounts.mockResolvedValueOnce([])
      const remaining = deferred<Awaited<ReturnType<typeof research.researchList>>>()
      vi.mocked(research.researchList).mockReturnValueOnce(remaining.promise)
      sampleRef.loadSampleCollection.mockClear()
      settingsRef.values.delete('sample_collection_autoloaded')
      render(HomeView)

      await vi.waitFor(() => expect(research.researchList).toHaveBeenCalledTimes(1))
      expect(screen.queryByText('Empezá con EntropIA')).not.toBeInTheDocument()
      expect(sampleRef.loadSampleCollection).not.toHaveBeenCalled()
      expect(settingsRef.values.has('sample_collection_autoloaded')).toBe(false)
      remaining.resolve({ jobs: [], collections: [], modalidades: [] })
      await vi.waitFor(() => expect(corpus).toHaveBeenCalledTimes(2))
      expect(sampleRef.loadSampleCollection).toHaveBeenCalledTimes(1)
      expect(await screen.findByRole('button', { name: /Historia argentina/ })).toBeInTheDocument()
      expect(screen.getByText('9')).toBeInTheDocument()
      expect(screen.queryByText('Empezá con EntropIA')).not.toBeInTheDocument()

      initialCorpus.resolve(stats)
      initialActivity.resolve([{ ...acta, title: 'Acta anterior' }])
      await homeRef.loadHomeSnapshot.mock.results[0]!.value
      await tick()
      expect(screen.getByRole('row', { name: /Acta fundacional/ })).toBeInTheDocument()
      expect(screen.getByText('9')).toBeInTheDocument()
      expect(screen.queryByRole('row', { name: /Acta anterior/ })).not.toBeInTheDocument()
    })

    it('coalesces processing events, updates only processing data, and rejects older responses', async () => {
      const slowActivity = deferred<HomeRecentActivitySource[]>()
      const stats = makeSnapshot().stats!
      const view = render(HomeView)
      await screen.findByRole('row', { name: /Acta fundacional/ })
      const entry = await screen.findByRole('button', { name: /Historia argentina/ })
      entry.focus()
      corpus
        .mockResolvedValueOnce({ ...stats, items: 2194 })
        .mockResolvedValueOnce({ ...stats, items: 2195 })
      recent
        .mockReturnValueOnce(slowActivity.promise)
        .mockResolvedValueOnce([{ ...acta, title: 'Acta actualizada' }])

      vi.useFakeTimers()
      const event = processingEventRef.listeners.get('processing:changed')!
      event({ payload: null })
      event({ payload: null })
      await vi.advanceTimersByTimeAsync(1999)
      expect(corpus).toHaveBeenCalledTimes(1)
      await vi.advanceTimersByTimeAsync(1)
      await tick()
      expect(corpus).toHaveBeenCalledTimes(2)
      expect(recent).toHaveBeenCalledTimes(2)
      expect(findAllWithItemCounts).toHaveBeenCalledTimes(1)
      expect(readWriting).toHaveBeenCalledTimes(1)
      expect(research.researchList).toHaveBeenCalledTimes(1)
      expect(screen.getByText('2.194')).toBeInTheDocument()
      expect(screen.getByRole('row', { name: /Acta fundacional/ })).toBeInTheDocument()

      event({ payload: null })
      await vi.advanceTimersByTimeAsync(2000)
      expect(screen.getByText('2.195')).toBeInTheDocument()
      expect(screen.getByRole('row', { name: /Acta actualizada/ })).toBeInTheDocument()
      slowActivity.resolve([{ ...acta, title: 'Acta anterior' }])
      await vi.advanceTimersByTimeAsync(0)
      await tick()
      expect(screen.getByRole('row', { name: /Acta actualizada/ })).toBeInTheDocument()
      expect(screen.queryByRole('row', { name: /Acta anterior/ })).not.toBeInTheDocument()
      expect(entry).toHaveFocus()

      event({ payload: null })
      view.unmount()
      expect(processingEventRef.listeners.has('processing:changed')).toBe(false)
      await vi.advanceTimersByTimeAsync(2000)
      expect(corpus).toHaveBeenCalledTimes(3)
      expect(recent).toHaveBeenCalledTimes(3)
      expect(findAllWithItemCounts).toHaveBeenCalledTimes(1)
      expect(readWriting).toHaveBeenCalledTimes(1)
      expect(research.researchList).toHaveBeenCalledTimes(1)
    })
  })

  describe('error state', () => {
    it('shows an inline message when the snapshot fails to load', async () => {
      homeRef.loadHomeSnapshot.mockRejectedValue(new Error('boom'))
      render(HomeView)

      expect(await screen.findByRole('alert')).toBeInTheDocument()
    })
  })

  describe('per-panel degradation (T3l)', () => {
    it('shows the error inside the corpus panel when stats failed, leaving Continuar and Actividad unaffected', async () => {
      homeRef.loadHomeSnapshot.mockResolvedValue(
        makeSnapshot({ stats: null, errors: { stats: 'stats unavailable' } })
      )
      const { container } = render(HomeView)

      await waitFor(() =>
        expect(container.querySelector('.home-view__continuar-list')).not.toBeNull()
      )

      const corpusPanel = container.querySelector('.home-view__corpus') as HTMLElement
      expect(within(corpusPanel).getByRole('alert')).toHaveTextContent('stats unavailable')
      expect(corpusPanel.querySelector('.home-view__corpus-grid')).toBeNull()

      expect(container.querySelector('.home-view__continuar-row-title')?.textContent).toBe(
        'Historia argentina'
      )
      expect(screen.getByText('Actividad reciente')).toBeInTheDocument()
    })

    it('shows the error inside Actividad reciente when it failed, leaving stats and Continuar unaffected', async () => {
      homeRef.loadHomeSnapshot.mockResolvedValue(
        makeSnapshot({ activity: [], errors: { activity: 'activity unavailable' } })
      )
      const { container } = render(HomeView)

      await waitFor(() =>
        expect(container.querySelector('.home-view__continuar-list')).not.toBeNull()
      )

      const recentSection = container.querySelector('.home-view__recent') as HTMLElement
      expect(recentSection).not.toBeNull()
      expect(within(recentSection).getByRole('alert')).toHaveTextContent('activity unavailable')

      expect(screen.getByText('2.193')).toBeInTheDocument()
      expect(container.querySelector('.home-view__continuar-row-title')?.textContent).toBe(
        'Historia argentina'
      )
    })

    it('shows the error inside Continuar instead of the first-run block when every Continuar source fails', async () => {
      homeRef.loadHomeSnapshot.mockResolvedValue(
        makeSnapshot({
          continuar: [],
          isFirstRun: false,
          errors: { continuar: 'continuar unavailable' },
        })
      )
      const { container } = render(HomeView)

      await waitFor(() => expect(container.querySelector('.home-view__continuar')).not.toBeNull())

      expect(screen.queryByText('Empezá con EntropIA')).not.toBeInTheDocument()
      const continuarPanel = container.querySelector('.home-view__continuar') as HTMLElement
      expect(within(continuarPanel).getByRole('alert')).toHaveTextContent('continuar unavailable')
    })
  })

  describe('in-use layout', () => {
    beforeEach(() => {
      homeRef.loadHomeSnapshot.mockResolvedValue(makeSnapshot())
    })

    it('shows at most 4 rows in Continuar, most recent first', async () => {
      const { container } = render(HomeView)

      await waitFor(() =>
        expect(container.querySelector('.home-view__continuar-list')).not.toBeNull()
      )
      const list = container.querySelector<HTMLElement>('.home-view__continuar-list')!
      const titles = within(list)
        .getAllByText(/./, { selector: '.home-view__continuar-row-title' })
        .map((el) => el.textContent)

      expect(titles).toEqual([
        'Historia argentina',
        'Borrador de tesis',
        'Impacto de la reforma',
        'Filosofía antigua',
      ])
    })

    it('titles Actividad reciente above its table, like Acceso rápido, and names the first column Documento', async () => {
      const { container } = render(HomeView)

      await screen.findByText('Acta fundacional')
      const label = screen.getByText('Actividad reciente')
      expect(label).toHaveClass('home-view__section-label')
      // The title sits outside the table, not in its header row.
      expect(label.closest('[role="table"]')).toBeNull()
      const table = container.querySelector('.home-view__recent[role="table"]')!
      expect(table).toHaveAttribute('aria-labelledby', label.id)
      const headers = Array.from(table.querySelectorAll('[role="columnheader"]')).map((cell) =>
        cell.textContent?.trim()
      )
      expect(headers).toEqual(['Documento', 'Colección', 'Última actividad'])
    })

    // Release 1.8.7 findings: OCR and transcription work never showed here.
    it('says what happened last to each Actividad reciente document, and when', async () => {
      render(HomeView)

      const ocr = (await screen.findByText('Acta fundacional')).closest('.home-view__recent-row')!
      expect(ocr.lastElementChild?.textContent?.trim()).toMatch(/^OCR · hace /)
      const imported = screen.getByText('Registro fotográfico').closest('.home-view__recent-row')!
      expect(imported.lastElementChild?.textContent?.startsWith('Importación · hace')).toBe(true)
    })

    it('shows at most 5 rows in Actividad reciente, most recent first', async () => {
      render(HomeView)

      await screen.findByText('Registro fotográfico')
      expect(screen.queryByText('Documento excedente')).not.toBeInTheDocument()
    })

    it('shows the recently imported document collection instead of an item count', async () => {
      render(HomeView)

      const cell = await screen.findByText('Acta fundacional')
      const row = cell.closest('.home-view__recent-row')!
      expect(within(row as HTMLElement).getByText('Historia argentina')).toBeInTheDocument()
    })

    it('shows a small document icon before the name in every Actividad reciente row', async () => {
      const { container } = render(HomeView)

      await screen.findByText('Acta fundacional')
      const rows = container.querySelectorAll(
        '.home-view__recent-row:not(.home-view__recent-row--header)'
      )

      expect(rows.length).toBeGreaterThan(0)
      rows.forEach((row) => {
        expect(row.querySelector('[data-action-icon="file-text"]')).toBeInTheDocument()
      })
    })

    it('formats the corpus numbers with locale grouping', async () => {
      render(HomeView)

      expect(await screen.findByText('2.193')).toBeInTheDocument()
    })

    it('labels the corpus item figure and Continuar counts as Documentos, not ítems', async () => {
      const { container } = render(HomeView)

      expect(await screen.findByText('Documentos')).toBeInTheDocument()
      expect(screen.queryByText('Ítems')).not.toBeInTheDocument()

      const continuarList = container.querySelector<HTMLElement>('.home-view__continuar-list')!
      expect(within(continuarList).getByText(/19 Documentos/)).toBeInTheDocument()
    })

    it('shows a trailing arrow on every quick-access card, signalling it navigates', async () => {
      const { container } = render(HomeView)

      await waitFor(() =>
        expect(container.querySelectorAll('.home-view__quick-access-arrow')).toHaveLength(4)
      )
    })

    it('shows the pending OCR and embeddings lines when their counts are above zero', async () => {
      render(HomeView)

      expect(await screen.findByText('4 pendientes de OCR')).toBeInTheDocument()
      expect(screen.getByText('12 pendientes de embeddings')).toBeInTheDocument()
    })

    it('hides a pending line whose count is zero', async () => {
      homeRef.loadHomeSnapshot.mockResolvedValue(
        makeSnapshot({
          stats: {
            collections: 14,
            items: 2193,
            ocr: 618,
            ocrUniverse: 2060,
            stt: 24,
            sttUniverse: 60,
            text: 1087,
            textUniverse: 3105,
            embeddings: 630,
            pendingOcr: 0,
            pendingEmbeddings: 0,
            pausedEmbeddings: 0,
          },
        })
      )
      render(HomeView)

      await screen.findByText('Estado del corpus')
      expect(screen.queryByText(/pendientes de OCR/)).not.toBeInTheDocument()
      expect(screen.queryByText(/pendientes de embeddings/)).not.toBeInTheDocument()
    })

    it('does not show Reanudar when paused embeddings are zero', async () => {
      homeRef.loadHomeSnapshot.mockResolvedValue(
        makeSnapshot({ stats: { ...makeSnapshot().stats!, pausedEmbeddings: 0 } })
      )
      render(HomeView)

      await screen.findByText('Estado del corpus')
      expect(screen.queryByRole('button', { name: 'Reanudar' })).not.toBeInTheDocument()
    })

    it('keeps rendering when the processing event API is unavailable outside Tauri', async () => {
      processingEventRef.listen.mockRejectedValueOnce(new Error('not running in Tauri'))
      homeRef.loadHomeSnapshot.mockResolvedValue(makeSnapshot())
      render(HomeView)

      expect(await screen.findByText('2.193')).toBeInTheDocument()
      await waitFor(() =>
        expect(processingEventRef.listen).toHaveBeenCalledWith(
          'processing:changed',
          expect.any(Function)
        )
      )
      expect(screen.queryByRole('alert')).not.toBeInTheDocument()
    })

    // 1.8.6: 17 embedding units parked on a configuration change read as
    // "17 pendientes de embeddings" forever; they never run on their own.
    it('shows paused embeddings apart from pending ones, with a resume action', async () => {
      const stats = { ...makeSnapshot().stats!, pendingEmbeddings: 0, pausedEmbeddings: 17 }
      homeRef.loadHomeSnapshot.mockResolvedValue(makeSnapshot({ stats }))
      homeRef.resumePausedEmbeddings.mockResolvedValue(17)
      render(HomeView)

      expect(
        await screen.findByText('17 embeddings en pausa: cambió la configuración')
      ).toBeInTheDocument()
      expect(screen.queryByText(/pendientes de embeddings/)).not.toBeInTheDocument()

      await fireEvent.click(screen.getByRole('button', { name: 'Reanudar' }))

      expect(homeRef.resumePausedEmbeddings).toHaveBeenCalledTimes(1)
      await waitFor(() => expect(homeRef.refreshHomeProcessing).toHaveBeenCalledTimes(1))
      expect(homeRef.loadHomeSnapshot).toHaveBeenCalledTimes(1)
    })

    it('says why paused embeddings could not be resumed', async () => {
      const stats = { ...makeSnapshot().stats!, pendingEmbeddings: 0, pausedEmbeddings: 17 }
      homeRef.loadHomeSnapshot.mockResolvedValue(makeSnapshot({ stats }))
      homeRef.resumePausedEmbeddings.mockRejectedValue(new Error('db busy'))
      render(HomeView)

      await fireEvent.click(await screen.findByRole('button', { name: 'Reanudar' }))

      expect(
        await screen.findByText('No se pudieron reanudar los embeddings: db busy')
      ).toBeInTheDocument()
    })

    // 1.8.6: 1.377 / 1.378 read "100 %" with one file still missing.
    it('never reads 100 % while a file with text still lacks its embedding', async () => {
      const stats = { ...makeSnapshot().stats!, text: 1372, embeddings: 1371 }
      homeRef.loadHomeSnapshot.mockResolvedValue(makeSnapshot({ stats }))
      render(HomeView)

      expect(await screen.findByText('1.371 / 1.372')).toBeInTheDocument()
      expect(screen.getByText(/con embeddings/)).toHaveTextContent('con embeddings · 99 %')
    })

    it('opens Lotes when a pending OCR/embeddings line is clicked', async () => {
      render(HomeView)

      await fireEvent.click(await screen.findByText('4 pendientes de OCR'))

      expect(batchStoreRef.requestFocus).toHaveBeenCalledWith(null)
      expect(navigationRef.openRootSection).toHaveBeenCalledWith({ name: 'settings' })
      expect(takeSettingsTab()).toEqual(['batch'])
    })

    it('shows the corpus as an OCR/STT -> Texto -> Embeddings pipeline, each stage a ratio with a computed percentage', async () => {
      render(HomeView)

      // OCR and STT are each a ratio of their OWN universe (T3i), not of
      // every document — items.total (2.193) mixes audio-only and
      // image/PDF-only documents together, which is exactly the bug fixed.
      expect(await screen.findByText('618 / 2.060')).toBeInTheDocument()
      expect(screen.getByText(/con OCR/)).toHaveTextContent('con OCR · 30 %')
      expect(await screen.findByText('24 / 60')).toBeInTheDocument()
      expect(screen.getByText(/con STT/)).toHaveTextContent('con STT · 40 %')
      // Texto is a ratio of every viewable file in the corpus (textUniverse,
      // T7) — pages, images and audios together, not the document count.
      expect(await screen.findByText('1.087 / 3.105')).toBeInTheDocument()
      expect(screen.getByText(/con texto/)).toHaveTextContent('con texto · 35 %')
      // Embeddings is a ratio of files WITH TEXT, not of the total.
      expect(await screen.findByText('630 / 1.087')).toBeInTheDocument()
      expect(screen.getByText(/con embeddings/)).toHaveTextContent('con embeddings · 58 %')
    })

    it('shows an em dash instead of a percentage when a stage universe is empty, never dividing by zero', async () => {
      homeRef.loadHomeSnapshot.mockResolvedValue(
        makeSnapshot({
          stats: {
            collections: 0,
            items: 0,
            ocr: 0,
            ocrUniverse: 0,
            stt: 0,
            sttUniverse: 0,
            text: 0,
            textUniverse: 0,
            embeddings: 0,
            pendingOcr: 0,
            pendingEmbeddings: 0,
            pausedEmbeddings: 0,
          },
        })
      )
      render(HomeView)

      await screen.findByText('Estado del corpus')
      expect(screen.getAllByText('0 / 0').length).toBeGreaterThan(0)
      expect(screen.getByText(/con OCR/)).toHaveTextContent('con OCR · —')
      expect(screen.getByText(/con STT/)).toHaveTextContent('con STT · —')
      expect(screen.getByText(/con texto/)).toHaveTextContent('con texto · —')
      expect(screen.getByText(/con embeddings/)).toHaveTextContent('con embeddings · —')
    })

    it('draws a distinct icon for each corpus stage, through ActionIcon only', async () => {
      const { container } = render(HomeView)

      await screen.findByText('Estado del corpus')
      const corpusPanel = container.querySelector('.home-view__corpus')!
      const icons = [...corpusPanel.querySelectorAll('[data-action-icon]')].map((el) =>
        el.getAttribute('data-action-icon')
      )

      expect(icons).toEqual(
        expect.arrayContaining(['folder', 'file', 'scan', 'mic', 'file-text', 'nodes'])
      )
    })

    describe('Continuar meta and title formatting', () => {
      // Pins `Date.now()`/`new Date()` to `now` so `formatRelativeDate`
      // produces a deterministic label; real timers stay untouched, so
      // `waitFor`/`findByText` still poll in real time.
      beforeEach(() => {
        vi.useFakeTimers({ toFake: ['Date'] })
        vi.setSystemTime(now)
      })

      afterEach(() => {
        vi.useRealTimers()
      })

      it('shows a writing entry meta as type · relative time · word count', async () => {
        homeRef.loadHomeSnapshot.mockResolvedValue(
          makeSnapshot({
            continuar: [
              {
                kind: 'writing',
                id: 'doc-1',
                title: 'Borrador de tesis',
                size: null,
                wordCount: 4280,
                updatedAt: new Date(now.getTime() - 3 * 60 * 60 * 1000),
                view: { name: 'writing', documentId: 'doc-1', documentTitle: 'Borrador de tesis' },
              },
            ],
          })
        )
        const { container } = render(HomeView)

        await waitFor(() =>
          expect(container.querySelector('.home-view__continuar-list')).not.toBeNull()
        )
        const meta = container.querySelector('.home-view__continuar-row-meta')
        expect(meta?.textContent).toBe('Escritura · hace 3 horas · 4.280 palabras')
      })

      it('shows a singular word count', async () => {
        homeRef.loadHomeSnapshot.mockResolvedValue(
          makeSnapshot({
            continuar: [
              {
                kind: 'writing',
                id: 'doc-1',
                title: 'Borrador',
                size: null,
                wordCount: 1,
                updatedAt: new Date(now.getTime() - 3 * 60 * 60 * 1000),
                view: { name: 'writing', documentId: 'doc-1', documentTitle: 'Borrador' },
              },
            ],
          })
        )
        const { container } = render(HomeView)

        await waitFor(() =>
          expect(container.querySelector('.home-view__continuar-list')).not.toBeNull()
        )
        expect(container.querySelector('.home-view__continuar-row-meta')?.textContent).toBe(
          'Escritura · hace 3 horas · 1 palabra'
        )
      })

      it('shows a research entry meta with no trailing datum', async () => {
        homeRef.loadHomeSnapshot.mockResolvedValue(
          makeSnapshot({
            continuar: [
              {
                kind: 'research',
                id: 'job-1',
                title: 'Impacto de la reforma',
                size: null,
                wordCount: null,
                updatedAt: null,
                view: { name: 'investigation', jobId: 'job-1', title: 'Impacto de la reforma' },
              },
            ],
          })
        )
        const { container } = render(HomeView)

        await waitFor(() =>
          expect(container.querySelector('.home-view__continuar-list')).not.toBeNull()
        )
        expect(container.querySelector('.home-view__continuar-row-meta')?.textContent).toBe(
          'Investigación'
        )
      })

      it('shows the collection meta as type · relative time · document count', async () => {
        homeRef.loadHomeSnapshot.mockResolvedValue(
          makeSnapshot({
            continuar: [
              {
                kind: 'collection',
                id: 'col-1',
                title: 'Historia argentina',
                size: 19,
                wordCount: null,
                updatedAt: new Date(now.getTime() - 8 * 60 * 60 * 1000),
                view: { name: 'collection', id: 'col-1', collectionName: 'Historia argentina' },
              },
            ],
          })
        )
        const { container } = render(HomeView)

        await waitFor(() =>
          expect(container.querySelector('.home-view__continuar-list')).not.toBeNull()
        )
        expect(container.querySelector('.home-view__continuar-row-meta')?.textContent).toBe(
          'Colección · hace 8 horas · 19 Documentos'
        )
      })

      it('names the collection type in the singular in English too', async () => {
        locale.set('en')
        homeRef.loadHomeSnapshot.mockResolvedValue(
          makeSnapshot({
            continuar: [
              {
                kind: 'collection',
                id: 'col-1',
                title: 'Argentine history',
                size: 19,
                wordCount: null,
                updatedAt: new Date(now.getTime() - 8 * 60 * 60 * 1000),
                view: { name: 'collection', id: 'col-1', collectionName: 'Argentine history' },
              },
            ],
          })
        )
        const { container } = render(HomeView)

        await waitFor(() =>
          expect(container.querySelector('.home-view__continuar-list')).not.toBeNull()
        )
        expect(container.querySelector('.home-view__continuar-row-meta')?.textContent).toBe(
          'Collection · 8 hours ago · 19 Documents'
        )
      })

      it('shows the English word count with English thousands grouping', async () => {
        locale.set('en')
        homeRef.loadHomeSnapshot.mockResolvedValue(
          makeSnapshot({
            continuar: [
              {
                kind: 'writing',
                id: 'doc-1',
                title: 'Thesis draft',
                size: null,
                wordCount: 4280,
                updatedAt: new Date(now.getTime() - 3 * 60 * 60 * 1000),
                view: { name: 'writing', documentId: 'doc-1', documentTitle: 'Thesis draft' },
              },
            ],
          })
        )
        const { container } = render(HomeView)

        await waitFor(() =>
          expect(container.querySelector('.home-view__continuar-list')).not.toBeNull()
        )
        expect(container.querySelector('.home-view__continuar-row-meta')?.textContent).toBe(
          'Writing · 3 hours ago · 4,280 words'
        )
      })

      it('shows the untitled placeholder for a writing document with an empty stored title', async () => {
        homeRef.loadHomeSnapshot.mockResolvedValue(
          makeSnapshot({
            continuar: [
              {
                kind: 'writing',
                id: 'doc-1',
                title: '',
                size: null,
                wordCount: null,
                updatedAt: new Date(now.getTime() - 3 * 60 * 60 * 1000),
                view: { name: 'writing', documentId: 'doc-1', documentTitle: '' },
              },
            ],
          })
        )
        render(HomeView)

        expect(await screen.findByText('Documento sin título')).toBeInTheDocument()
      })

      it('shows the untitled placeholder for a writing document still at its default stored title', async () => {
        homeRef.loadHomeSnapshot.mockResolvedValue(
          makeSnapshot({
            continuar: [
              {
                kind: 'writing',
                id: 'doc-1',
                title: 'Sin título',
                size: null,
                wordCount: null,
                updatedAt: new Date(now.getTime() - 3 * 60 * 60 * 1000),
                view: { name: 'writing', documentId: 'doc-1', documentTitle: 'Sin título' },
              },
            ],
          })
        )
        render(HomeView)

        expect(await screen.findByText('Documento sin título')).toBeInTheDocument()
        expect(screen.queryByText('Sin título')).not.toBeInTheDocument()
      })

      it('never shows the untitled placeholder for a collection named "Sin título"', async () => {
        homeRef.loadHomeSnapshot.mockResolvedValue(
          makeSnapshot({
            continuar: [
              {
                kind: 'collection',
                id: 'col-1',
                title: 'Sin título',
                size: 3,
                wordCount: null,
                updatedAt: new Date(now.getTime() - 8 * 60 * 60 * 1000),
                view: { name: 'collection', id: 'col-1', collectionName: 'Sin título' },
              },
            ],
          })
        )
        render(HomeView)

        expect(await screen.findByText('Sin título')).toBeInTheDocument()
        expect(screen.queryByText('Documento sin título')).not.toBeInTheDocument()
      })
    })

    it('navigates to the entry view when a Continuar row is clicked', async () => {
      const { container } = render(HomeView)

      await waitFor(() =>
        expect(container.querySelector('.home-view__continuar-list')).not.toBeNull()
      )
      const list = container.querySelector<HTMLElement>('.home-view__continuar-list')!
      const row = within(list).getByText('Historia argentina').closest('button')
      expect(row).not.toBeNull()
      await fireEvent.click(row!)

      expect(workspaceRef.navigateActive).toHaveBeenCalledWith({
        name: 'collection',
        id: 'col-1',
        collectionName: 'Historia argentina',
      })
    })

    it('navigates to the item view when an Actividad reciente row is clicked', async () => {
      render(HomeView)

      const cell = await screen.findByText('Informe preliminar')
      const row = cell.closest('.home-view__recent-row')!
      await fireEvent.click(row)

      expect(workspaceRef.navigateActive).toHaveBeenCalledWith({
        name: 'item',
        collectionId: 'col-1',
        collectionName: 'Historia argentina',
        itemId: 'item-3',
        itemTitle: 'Informe preliminar',
      })
    })

    /**
     * Fix round 1: `openEntry()` used to call `navigation.navigate(entry.view)`
     * directly, bypassing the Writing single-tab rule the same way the header
     * "Escritura" actions did (Task 1.5's controller ruling covered only those
     * two). A Continuar row for a writing document must route through
     * `workspace.navigateActive` too, so clicking it activates an
     * already-open Writing tab instead of pushing a second one.
     */
    it('navigates a writing Continuar row through the workspace so it obeys the Writing single-tab rule', async () => {
      const { container } = render(HomeView)

      await waitFor(() =>
        expect(container.querySelector('.home-view__continuar-list')).not.toBeNull()
      )
      const list = container.querySelector<HTMLElement>('.home-view__continuar-list')!
      const row = within(list).getByText('Borrador de tesis').closest('button')
      expect(row).not.toBeNull()
      await fireEvent.click(row!)

      expect(workspaceRef.navigateActive).toHaveBeenCalledWith({
        name: 'writing',
        documentId: 'doc-1',
        documentTitle: 'Borrador de tesis',
      })
      expect(navigationRef.navigate).not.toHaveBeenCalled()
    })

    it('opens the collections view from the quick-access card', async () => {
      render(HomeView)

      await fireEvent.click(await screen.findByRole('button', { name: /Colecciones/ }))

      expect(navigationRef.navigate).toHaveBeenCalledWith({ name: 'collections' })
    })

    it('opens the chat section from the quick-access card', async () => {
      render(HomeView)

      await fireEvent.click(await screen.findByRole('button', { name: /Chat/ }))

      expect(navigationRef.openRootSection).toHaveBeenCalledWith({ name: 'rag-chat' })
    })

    it('starts a new chat from the header action: initialize, then a fresh conversation, then Chat', async () => {
      const calls: string[] = []
      ragChatRef.initialize.mockImplementation(async () => {
        calls.push('initialize')
      })
      ragChatRef.startNew.mockImplementation(() => calls.push('startNew'))
      navigationRef.openRootSection.mockImplementation(() => calls.push('navigate'))
      render(HomeView)

      await fireEvent.click(await screen.findByRole('button', { name: 'Recuperar' }))

      await waitFor(() => expect(calls).toEqual(['initialize', 'startNew', 'navigate']))
      expect(navigationRef.openRootSection).toHaveBeenCalledWith({ name: 'rag-chat' })
      expect(screen.queryByRole('button', { name: 'Nueva investigación' })).not.toBeInTheDocument()
    })

    it('opens the writing list from the "Escritura" quick-access card', async () => {
      render(HomeView)

      await fireEvent.click(await screen.findByRole('button', { name: /Escritura/ }))

      expect(workspaceRef.navigateActive).toHaveBeenCalledWith({ name: 'writing' })
      expect(navigationRef.openRootSection).not.toHaveBeenCalled()
    })

    it("creates a new document and opens it directly from the header action, exactly like Escritura's own new-document action", async () => {
      writingRef.createDocument.mockResolvedValue('doc-new-1')
      render(HomeView)

      await fireEvent.click(await screen.findByRole('button', { name: 'Escribir' }))

      await waitFor(() => expect(writingRef.createDocument).toHaveBeenCalledWith('Sin título'))
      expect(workspaceRef.navigateActive).toHaveBeenCalledWith({
        name: 'writing',
        documentId: 'doc-new-1',
        documentTitle: 'Sin título',
      })
      expect(navigationRef.navigate).not.toHaveBeenCalledWith({
        name: 'writing',
        documentId: 'doc-new-1',
        documentTitle: 'Sin título',
      })
    })

    it('reuses the currently open document instead of creating another, when it is still an untouched blank one', async () => {
      // Chrome-like reuse of a blank new tab: the writing document already
      // open is default-titled and carries no content yet.
      writingRef.snapshot = {
        open: { id: 'doc-blank-1', title: 'Sin título' },
        content: { schemaVersion: 1, doc: { type: 'doc', content: [{ type: 'paragraph' }] } },
        refusal: null,
      }
      render(HomeView)

      await fireEvent.click(await screen.findByRole('button', { name: 'Escribir' }))

      expect(writingRef.createDocument).not.toHaveBeenCalled()
      expect(workspaceRef.navigateActive).toHaveBeenCalledWith({
        name: 'writing',
        documentId: 'doc-blank-1',
        documentTitle: 'Sin título',
      })
    })

    it('still creates a new document when the open one already has a title', async () => {
      writingRef.snapshot = {
        open: { id: 'doc-titled-1', title: 'Puertos en llamas' },
        content: { schemaVersion: 1, doc: { type: 'doc', content: [{ type: 'paragraph' }] } },
        refusal: null,
      }
      writingRef.createDocument.mockResolvedValue('doc-new-2')
      render(HomeView)

      await fireEvent.click(await screen.findByRole('button', { name: 'Escribir' }))

      await waitFor(() => expect(writingRef.createDocument).toHaveBeenCalledWith('Sin título'))
    })

    it('still creates a new document when the open blank-titled one already has content', async () => {
      writingRef.snapshot = {
        open: { id: 'doc-blank-2', title: 'Sin título' },
        content: {
          schemaVersion: 1,
          doc: {
            type: 'doc',
            content: [{ type: 'paragraph', content: [{ type: 'text', text: 'ya escribí algo' }] }],
          },
        },
        refusal: null,
      }
      writingRef.createDocument.mockResolvedValue('doc-new-3')
      render(HomeView)

      await fireEvent.click(await screen.findByRole('button', { name: 'Escribir' }))

      await waitFor(() => expect(writingRef.createDocument).toHaveBeenCalledWith('Sin título'))
    })

    it('shows an inline error and stays on Inicio when creating a new document fails', async () => {
      writingRef.createDocument.mockResolvedValue(null)
      render(HomeView)

      await fireEvent.click(await screen.findByRole('button', { name: 'Escribir' }))

      expect(await screen.findByRole('alert')).toHaveTextContent('No se pudo crear el documento.')
      expect(navigationRef.navigate).not.toHaveBeenCalled()
      expect(workspaceRef.navigateActive).not.toHaveBeenCalled()
    })

    it('opens the import dialog from the header action', async () => {
      render(HomeView)

      await fireEvent.click(await screen.findByRole('button', { name: 'Importar' }))

      expect(await screen.findByRole('button', { name: 'Elegir archivos' })).toBeInTheDocument()
      expect(navigationRef.navigate).not.toHaveBeenCalled()
    })

    it('every header action button has an accessible name', async () => {
      render(HomeView)

      expect(await screen.findByRole('button', { name: 'Importar' })).toBeInTheDocument()
      expect(screen.getByRole('button', { name: 'Recuperar' })).toBeInTheDocument()
      expect(screen.getByRole('button', { name: 'Escribir' })).toBeInTheDocument()
    })

    it('leaves sync to the status bar: no sync line in the corpus panel, even while syncing', async () => {
      setSyncStatus({
        state: 'syncing',
        last_sync_at: null,
        pending: 0,
        blobs_pending: 0,
        pending_blob_bytes: 0,
        conflicts: 0,
        clock_warning: false,
      })
      const { container } = render(HomeView)

      await screen.findByText('Estado del corpus')
      expect(screen.queryByText('Sincronizando…')).not.toBeInTheDocument()
      expect(container.querySelector('.home-view__corpus-sync')).toBeNull()
    })

    it('renders no corpus footer when nothing is pending', async () => {
      const snapshot = makeSnapshot()
      homeRef.loadHomeSnapshot.mockResolvedValue({
        ...snapshot,
        stats: { ...snapshot.stats!, pendingOcr: 0, pendingEmbeddings: 0 },
      })
      const { container } = render(HomeView)

      await screen.findByText('Estado del corpus')
      expect(container.querySelector('.home-view__corpus-footer')).toBeNull()
    })
  })

  describe('active-process band', () => {
    beforeEach(() => {
      homeRef.loadHomeSnapshot.mockResolvedValue(makeSnapshot())
    })

    it('takes no space when no batch is active', async () => {
      render(HomeView)

      await screen.findByText('Estado del corpus')
      expect(screen.queryByRole('status')).not.toBeInTheDocument()
    })

    it('shows the running OCR batch with its progress', async () => {
      setBatchSummary({ ...EMPTY_BATCH_SUMMARY, active: [makeActiveBatch()] })
      render(HomeView)

      const band = await screen.findByRole('status')
      // Scoped to the band: the corpus panel's pipeline also has an "OCR"
      // stage label, so an unscoped query would be ambiguous.
      expect(within(band).getByText('OCR')).toBeInTheDocument()
      expect(within(band).getByText('428 / 1.244 páginas · 34 %')).toBeInTheDocument()
      expect(within(band).getByRole('button', { name: 'Ver lote →' })).toBeInTheDocument()
    })

    it('labels an embeddings batch accordingly', async () => {
      setBatchSummary({
        ...EMPTY_BATCH_SUMMARY,
        active: [makeActiveBatch({ operations: ['embeddings'] })],
      })
      render(HomeView)

      const band = await screen.findByRole('status')
      // Scoped for the same reason: the corpus panel also has an
      // "Embeddings" stage label.
      expect(within(band).getByText('Embeddings')).toBeInTheDocument()
    })

    it('opens Lotes with the active batch focused when "Ver lote" is clicked', async () => {
      setBatchSummary({ ...EMPTY_BATCH_SUMMARY, active: [makeActiveBatch()] })
      render(HomeView)

      await fireEvent.click(await screen.findByRole('button', { name: 'Ver lote →' }))

      expect(batchStoreRef.requestFocus).toHaveBeenCalledWith('batch-1')
      expect(navigationRef.openRootSection).toHaveBeenCalledWith({ name: 'settings' })
      expect(takeSettingsTab()).toEqual(['batch'])
    })
  })

  describe('first-run layout', () => {
    beforeEach(() => {
      // The autoload already happened in this archive; its own test clears it.
      settingsRef.values.set('sample_collection_autoloaded', '1')
      sampleRef.loadSampleCollection.mockClear()
      homeRef.loadHomeSnapshot.mockResolvedValue(
        makeSnapshot({
          continuar: [],
          activity: [],
          isFirstRun: true,
          stats: {
            collections: 0,
            items: 0,
            ocr: 0,
            ocrUniverse: 0,
            stt: 0,
            sttUniverse: 0,
            text: 0,
            textUniverse: 0,
            embeddings: 0,
            pendingOcr: 0,
            pendingEmbeddings: 0,
            pausedEmbeddings: 0,
          },
        })
      )
    })

    it('loads the sample collection by itself once, never again after', async () => {
      settingsRef.values.delete('sample_collection_autoloaded')
      const first = render(HomeView)
      await vi.waitFor(() => expect(sampleRef.loadSampleCollection).toHaveBeenCalledTimes(1))
      expect(homeRef.loadHomeSnapshot).toHaveBeenCalledTimes(2)
      first.unmount()

      render(HomeView)
      await screen.findByText('Empezá con EntropIA')
      expect(sampleRef.loadSampleCollection).toHaveBeenCalledTimes(1)
    })

    // Audit item 17: loading the samples keeps running after leaving Inicio.
    it('keeps the sample loading in progress after leaving and coming back', async () => {
      let finishSample: (value: { id: string; name: string }) => void = () => {}
      sampleRef.loadSampleCollection.mockImplementationOnce(
        () =>
          new Promise((resolve) => {
            finishSample = resolve
          })
      )
      const first = render(HomeView)
      await fireEvent.click(
        await screen.findByRole('button', { name: 'Probar con documentos de ejemplo' })
      )
      first.unmount()

      render(HomeView)
      const again = await screen.findByRole('button', { name: 'Cargando los ejemplos…' })
      expect(again).toBeDisabled()

      finishSample({ id: 'sample', name: 'Ejemplo' })
      expect(
        await screen.findByRole('button', { name: 'Probar con documentos de ejemplo' })
      ).toBeEnabled()
      expect(sampleRef.loadSampleCollection).toHaveBeenCalledTimes(1)
    })

    it('shows "Inicio rápido" instead of Continuar', async () => {
      render(HomeView)

      expect(await screen.findByText('Empezá con EntropIA')).toBeInTheDocument()
      expect(screen.queryByText('Continuar')).not.toBeInTheDocument()
    })

    it('hides Actividad reciente entirely', async () => {
      render(HomeView)

      await screen.findByText('Empezá con EntropIA')
      expect(screen.queryByText('Actividad reciente')).not.toBeInTheDocument()
    })

    it('opens collections from the first-run "Crear colección" action', async () => {
      // requestCreateCollection fires CREATE_COLLECTION_EVENT on a 200ms
      // timer after switching sections; wait for it inside the test so the
      // timer never outlives the test environment (an unhandled
      // "window is not defined" failed CI when it fired after teardown).
      const createRequested = vi.fn()
      window.addEventListener(CREATE_COLLECTION_EVENT, createRequested)
      try {
        render(HomeView)

        await fireEvent.click(await screen.findByRole('button', { name: 'Crear colección' }))

        expect(workspaceRef.navigateActive).toHaveBeenCalledWith({ name: 'collections' })
        await waitFor(() => expect(createRequested).toHaveBeenCalledTimes(1), { timeout: 1000 })
      } finally {
        window.removeEventListener(CREATE_COLLECTION_EVENT, createRequested)
      }
    })

    it('does not duplicate "Importar": the header omits it and the first-run block carries it', async () => {
      render(HomeView)

      await screen.findByText('Empezá con EntropIA')
      const importButtons = screen.getAllByRole('button', { name: 'Importar' })
      expect(importButtons).toHaveLength(1)

      await fireEvent.click(importButtons[0]!)
      expect(await screen.findByRole('button', { name: 'Elegir archivos' })).toBeInTheDocument()
    })

    it('still shows Recuperar and Escribir in the header', async () => {
      render(HomeView)

      await screen.findByText('Empezá con EntropIA')
      expect(screen.getByRole('button', { name: 'Recuperar' })).toBeInTheDocument()
      expect(screen.getByRole('button', { name: 'Escribir' })).toBeInTheDocument()
    })
  })

  // Pro only: Lite has no local engines to offer.
  describe.runIf(LOCAL_ML)('local modes offer (R6)', () => {
    const offer = [
      { key: 'stt_mode', current: 'assemblyai', local: 'local' },
      { key: 'ocrh_mode', current: 'glm_ocr', local: 'local' },
    ]

    beforeEach(async () => {
      const { invoke } = await import('@tauri-apps/api/core')
      vi.mocked(invoke).mockImplementation(async (command: string) =>
        command === 'local_modes_offer' ? offer : undefined
      )
      settingsRef.values.clear()
      settingsRef.values.set('sample_collection_autoloaded', '1')
      homeRef.loadHomeSnapshot.mockResolvedValue(makeSnapshot())
    })

    afterEach(async () => {
      const { invoke } = await import('@tauri-apps/api/core')
      vi.mocked(invoke).mockImplementation(async (command: string) =>
        command === 'resolve_data_dir' ? '/mock/app-data' : undefined
      )
    })

    it('switches the offered modes to local and closes for good', async () => {
      render(HomeView)

      expect(await screen.findByText('Este archivo usa servicios en la nube')).toBeInTheDocument()
      expect(screen.getByText(/Dictado y transcripción con Parakeet/)).toBeInTheDocument()
      expect(screen.queryByText(/IA de texto con el modelo local/)).not.toBeInTheDocument()

      await fireEvent.click(screen.getByRole('button', { name: 'Usar los motores locales' }))
      await waitFor(() =>
        expect(screen.queryByText('Este archivo usa servicios en la nube')).not.toBeInTheDocument()
      )
      expect(settingsRef.values.get('stt_mode')).toBe('local')
      expect(settingsRef.values.get('ocrh_mode')).toBe('local')
      expect(settingsRef.values.get('pro_local_modes_offered')).toBe('1')
    })

    it('keeps the cloud modes when dismissed', async () => {
      render(HomeView)

      await fireEvent.click(await screen.findByRole('button', { name: 'Seguir con la nube' }))
      await waitFor(() => expect(settingsRef.values.get('pro_local_modes_offered')).toBe('1'))
      expect(settingsRef.values.has('stt_mode')).toBe(false)
    })
  })
})
