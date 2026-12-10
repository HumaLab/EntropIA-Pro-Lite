import { fireEvent, render, screen, waitFor } from '@testing-library/svelte'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { invoke } from '@tauri-apps/api/core'
import { locale } from '$lib/i18n'
import BibliotecaView from './BibliotecaView.svelte'

const mockInvoke = vi.mocked(invoke)

const { navigationRef, workspaceRef } = vi.hoisted(() => ({
  navigationRef: { navigate: vi.fn() },
  workspaceRef: { navigateActive: vi.fn() },
}))

vi.mock('$lib/pane-context', () => ({
  getNavigation: () => navigationRef,
  getPaneId: () => 'pane-test',
}))

vi.mock('$lib/workspace', () => ({
  workspace: workspaceRef,
}))

/** A controllable IntersectionObserver: tests decide when the sentinel shows. */
const observerRef = vi.hoisted(() => ({
  callbacks: [] as Array<(entries: Array<{ isIntersecting: boolean }>) => void>,
}))

function work(over: Record<string, unknown> = {}) {
  return {
    itemId: 'item-1',
    itemKey: 'AAAA1111',
    libraryRowId: 'lib-row-1',
    title: 'El oficio de historiador',
    authors: 'Bloch',
    year: 1949,
    libraryName: 'Mi biblioteca',
    libraryType: 'user',
    libraryNativeId: '0',
    cslJson: '{"id":"x"}',
    ...over,
  }
}

function library(over: Record<string, unknown> = {}) {
  return {
    libraryType: 'user',
    libraryId: '0',
    name: 'Mi biblioteca',
    works: 3,
    passages: 0,
    ...over,
  }
}

function installObserverStub() {
  observerRef.callbacks.length = 0
  vi.stubGlobal(
    'IntersectionObserver',
    class {
      callback: (entries: Array<{ isIntersecting: boolean }>) => void
      constructor(callback: (entries: Array<{ isIntersecting: boolean }>) => void) {
        this.callback = callback
        observerRef.callbacks.push(callback)
      }
      observe() {}
      unobserve() {}
      disconnect() {}
    }
  )
}

/** Fires every live sentinel as visible, like a scroll past the list end. */
function revealSentinel() {
  for (const callback of observerRef.callbacks) {
    callback([{ isIntersecting: true }])
  }
}

function backend(
  options: {
    libraries?: unknown[]
    works?: unknown[]
    /** Rows per block. Narrower than the view's 50-row block to exercise
      multi-block flows without building fifty rows per test. */
    blockSize?: number
    pageErrorAt?: number[]
    search?: unknown
  } = {}
) {
  const all = options.works ?? [work()]
  const blockSize = options.blockSize ?? all.length
  mockInvoke.mockImplementation(async (command: string, payload?: unknown) => {
    switch (command) {
      case 'bibliography_library_status':
        return { libraries: options.libraries ?? [library()], vectorReady: false }
      case 'bibliography_list_works': {
        const { offset } = (payload as { request: { offset: number } }).request
        if (options.pageErrorAt?.includes(offset)) throw new Error('boom')
        return { works: all.slice(offset, offset + blockSize), total: all.length }
      }
      case 'bibliography_search_works':
        return (
          options.search ?? {
            hits: [],
            vectorAvailable: false,
            activeGenerationId: null,
            contractHash: 'hash',
            librarySynced: true,
          }
        )
      case 'bibliography_reprocess_candidates':
        return []
      default:
        throw new Error(`unexpected command ${command}`)
    }
  })
}

function listWorksCalls() {
  return mockInvoke.mock.calls.filter(([name]) => name === 'bibliography_list_works')
}

beforeEach(() => {
  mockInvoke.mockReset()
  navigationRef.navigate.mockReset()
  workspaceRef.navigateActive.mockReset()
  localStorage.clear()
  locale.set('es')
  installObserverStub()
})

describe('BibliotecaView infinite scroll', () => {
  it('loads without the «Cargar más obras» button', async () => {
    mockInvoke.mockImplementation(async (command: string) => {
      if (command === 'bibliography_library_status') {
        return { libraries: [library()], vectorReady: false }
      }
      if (command === 'bibliography_list_works') {
        return { works: [work()], total: 2 }
      }
      if (command === 'bibliography_reprocess_candidates') return []
      throw new Error(`unexpected command ${command}`)
    })
    render(BibliotecaView)

    await screen.findByText('El oficio de historiador')
    // One of two blocks is on screen: the old button would show here.
    expect(screen.queryByRole('button', { name: 'Cargar más obras' })).toBeNull()
    expect(screen.getByTestId('biblioteca-sentinel')).toBeInTheDocument()
  })

  it('requests the next block when the sentinel scrolls into view', async () => {
    backend({
      works: [work(), work({ itemId: 'item-2', title: 'La sociedad' })],
      blockSize: 1,
    })
    render(BibliotecaView)

    await screen.findByText('El oficio de historiador')
    expect(listWorksCalls()).toHaveLength(1)

    revealSentinel()

    expect(await screen.findByText('La sociedad')).toBeInTheDocument()
    await waitFor(() => {
      expect(listWorksCalls()).toHaveLength(2)
    })
    expect(listWorksCalls()[1]?.[1]).toEqual({
      request: {
        offset: 1,
        limit: 50,
        query: null,
        zoteroLibraryType: null,
        zoteroLibraryId: null,
        sort: 'title',
      },
    })
  })

  it('requests the next block only once while one is in flight', async () => {
    let releaseSecondPage!: () => void
    const secondPage = new Promise<{ works: unknown[]; total: number }>((resolve) => {
      releaseSecondPage = () =>
        resolve({ works: [work({ itemId: 'item-2', title: 'La sociedad' })], total: 2 })
    })
    mockInvoke.mockImplementation(async (command: string, payload?: unknown) => {
      if (command === 'bibliography_library_status') {
        return { libraries: [library()], vectorReady: false }
      }
      if (command === 'bibliography_list_works') {
        const { offset } = (payload as { request: { offset: number } }).request
        if (offset === 0) return { works: [work()], total: 2 }
        return secondPage
      }
      if (command === 'bibliography_reprocess_candidates') return []
      throw new Error(`unexpected command ${command}`)
    })
    render(BibliotecaView)

    await screen.findByText('El oficio de historiador')
    revealSentinel()
    revealSentinel()
    revealSentinel()
    releaseSecondPage()

    expect(await screen.findByText('La sociedad')).toBeInTheDocument()
    await waitFor(() => {
      expect(
        listWorksCalls().filter(([, payload]) => {
          return (payload as { request: { offset: number } }).request.offset === 1
        })
      ).toHaveLength(1)
    })
  })

  it('never renders a row twice when blocks overlap', async () => {
    mockInvoke.mockImplementation(async (command: string, payload?: unknown) => {
      if (command === 'bibliography_library_status') {
        return { libraries: [library()], vectorReady: false }
      }
      if (command === 'bibliography_list_works') {
        const { offset } = (payload as { request: { offset: number } }).request
        // A sync moved the first row into the second block as well.
        if (offset === 0) return { works: [work()], total: 2 }
        return {
          works: [work(), work({ itemId: 'item-2', title: 'La sociedad' })],
          total: 2,
        }
      }
      if (command === 'bibliography_reprocess_candidates') return []
      throw new Error(`unexpected command ${command}`)
    })
    render(BibliotecaView)

    await screen.findByText('El oficio de historiador')
    revealSentinel()

    await screen.findByText('La sociedad')
    expect(screen.getAllByText('El oficio de historiador')).toHaveLength(1)
  })

  it('restarts from the first block when the order changes', async () => {
    backend({
      works: [work(), work({ itemId: 'item-2', title: 'La sociedad' })],
      blockSize: 1,
    })
    render(BibliotecaView)

    await screen.findByText('El oficio de historiador')
    revealSentinel()
    await screen.findByText('La sociedad')

    await fireEvent.click(screen.getByRole('button', { name: 'Elegir orden' }))
    await fireEvent.click(await screen.findByRole('menuitemradio', { name: 'Recientes' }))

    await waitFor(() => {
      const offsets = listWorksCalls().map(
        ([, payload]) => (payload as { request: { offset: number } }).request.offset
      )
      expect(offsets.at(-1)).toBe(0)
    })
    const lastCall = listWorksCalls().at(-1)?.[1] as { request: { sort: string } }
    expect(lastCall.request.sort).toBe('recent')
  })

  it('restarts from the first block when the library changes', async () => {
    backend({
      libraries: [library(), library({ libraryType: 'group', libraryId: '7', name: 'Grupo' })],
      works: [work(), work({ itemId: 'item-2', title: 'La sociedad' })],
      blockSize: 1,
    })
    render(BibliotecaView)

    await screen.findByText('El oficio de historiador')
    revealSentinel()
    await screen.findByText('La sociedad')

    await fireEvent.click(screen.getByRole('button', { name: /Elegir biblioteca/ }))
    await fireEvent.click(await screen.findByRole('menuitemradio', { name: /Grupo/ }))

    await waitFor(() => {
      expect(mockInvoke).toHaveBeenCalledWith('bibliography_list_works', {
        request: {
          offset: 0,
          limit: 50,
          query: null,
          zoteroLibraryType: 'group',
          zoteroLibraryId: '7',
          sort: 'title',
        },
      })
    })
  })

  it('starts a search from its own first block and keeps the loaded page on clear', async () => {
    backend({
      works: [work()],
      search: {
        hits: [work({ itemId: 'item-9', title: 'La extraña derrota' })],
        vectorAvailable: false,
        activeGenerationId: null,
        contractHash: 'hash',
        librarySynced: true,
      },
    })
    render(BibliotecaView)

    await screen.findByText('El oficio de historiador')
    await fireEvent.input(screen.getByRole('searchbox'), { target: { value: 'derrota' } })

    expect(await screen.findByText('La extraña derrota')).toBeInTheDocument()
    // The browse pagination is untouched by the overlay: no second block.
    expect(listWorksCalls()).toHaveLength(1)

    await fireEvent.click(screen.getByRole('button', { name: 'Limpiar búsqueda' }))
    expect(await screen.findByText('El oficio de historiador')).toBeInTheDocument()
    expect(listWorksCalls()).toHaveLength(1)
  })

  it('keeps the loaded rows and retries the same block after a continuation error', async () => {
    backend({
      works: [work(), work({ itemId: 'item-2', title: 'La sociedad' })],
      blockSize: 1,
      pageErrorAt: [1],
    })
    render(BibliotecaView)

    await screen.findByText('El oficio de historiador')
    revealSentinel()

    expect(await screen.findByText('No se pudieron cargar las obras.')).toBeInTheDocument()
    expect(screen.getByText('El oficio de historiador')).toBeInTheDocument()
    const before = listWorksCalls().length

    // The failed block is fetched again, not skipped.
    mockInvoke.mockImplementation(async (command: string, payload?: unknown) => {
      if (command === 'bibliography_library_status') {
        return { libraries: [library()], vectorReady: false }
      }
      if (command === 'bibliography_list_works') {
        const { offset, limit } = (payload as { request: { offset: number; limit: number } })
          .request
        const all = [work(), work({ itemId: 'item-2', title: 'La sociedad' })]
        return { works: all.slice(offset, offset + limit), total: all.length }
      }
      if (command === 'bibliography_reprocess_candidates') return []
      throw new Error(`unexpected command ${command}`)
    })
    await fireEvent.click(screen.getByRole('button', { name: 'Reintentar' }))

    expect(await screen.findByText('La sociedad')).toBeInTheDocument()
    const retried = listWorksCalls()
      .slice(before)
      .map(([, payload]) => (payload as { request: { offset: number } }).request.offset)
    expect(retried[0]).toBe(1)
    expect(screen.queryByText('No se pudieron cargar las obras.')).toBeNull()
  })

  it('falls back to a manual block where IntersectionObserver is missing', async () => {
    vi.stubGlobal('IntersectionObserver', undefined)
    backend({
      works: [work(), work({ itemId: 'item-2', title: 'La sociedad' })],
      blockSize: 1,
    })
    render(BibliotecaView)

    await screen.findByText('El oficio de historiador')
    expect(screen.queryByTestId('biblioteca-sentinel')).toBeNull()
    await fireEvent.click(screen.getByRole('button', { name: 'Cargar más obras' }))

    expect(await screen.findByText('La sociedad')).toBeInTheDocument()
  })

  it('stops requesting once the whole library is loaded', async () => {
    backend({ works: [work()] })
    render(BibliotecaView)

    await screen.findByText('El oficio de historiador')
    const before = listWorksCalls().length
    revealSentinel()
    revealSentinel()

    await new Promise((resolve) => setTimeout(resolve, 50))
    expect(listWorksCalls()).toHaveLength(before)
  })

  it('ignores a late block that arrives after the scope changed', async () => {
    let releaseLate!: (page: { works: unknown[]; total: number }) => void
    const latePage = new Promise<{ works: unknown[]; total: number }>((resolve) => {
      releaseLate = resolve
    })
    let calls = 0
    const all = [work(), work({ itemId: 'item-2', title: 'La sociedad' })]
    mockInvoke.mockImplementation(async (command: string, payload?: unknown) => {
      if (command === 'bibliography_library_status') {
        return { libraries: [library()], vectorReady: false }
      }
      if (command === 'bibliography_list_works') {
        calls += 1
        const { offset } = (payload as { request: { offset: number } }).request
        // First continuation hangs; the reset after the order change is fast.
        if (calls === 2 && offset === 1) return latePage
        return { works: all.slice(offset, offset + 1), total: 3 }
      }
      if (command === 'bibliography_reprocess_candidates') return []
      throw new Error(`unexpected command ${command}`)
    })
    render(BibliotecaView)

    await screen.findByText('El oficio de historiador')
    revealSentinel()

    await fireEvent.click(screen.getByRole('button', { name: 'Elegir orden' }))
    await fireEvent.click(await screen.findByRole('menuitemradio', { name: 'Recientes' }))
    await screen.findByText('El oficio de historiador')

    releaseLate({ works: [work({ itemId: 'item-stale', title: 'Obra vieja' })], total: 3 })
    await new Promise((resolve) => setTimeout(resolve, 50))

    expect(screen.queryByText('Obra vieja')).toBeNull()
  })
})
