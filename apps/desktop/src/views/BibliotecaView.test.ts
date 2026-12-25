import { fireEvent, render, screen, waitFor } from '@testing-library/svelte'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { invoke } from '@tauri-apps/api/core'
import { locale } from '$lib/i18n'
import BibliotecaView, { resetRememberedBibliotecaSearch } from './BibliotecaView.svelte'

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
    ...over,
  }
}

/** Answers each command on its own, as the real backend does. */
function backend(
  options: {
    libraries?: unknown[]
    metadataError?: boolean
    page?:
      | { works: unknown[]; total: number }
      | ((offset: number) => { works: unknown[]; total: number })
    pageError?: boolean
    search?: unknown
    reprocessCandidates?: unknown[]
  } = {}
) {
  mockInvoke.mockImplementation(async (command: string, payload?: unknown) => {
    switch (command) {
      case 'db_select':
        if (options.metadataError) throw new Error('catalog unavailable')
        return options.libraries ?? [library()]
      case 'bibliography_list_works': {
        if (options.pageError) throw new Error('boom')
        const offset = (payload as { request: { offset: number } }).request.offset
        const page =
          typeof options.page === 'function'
            ? options.page(offset)
            : (options.page ?? { works: [work()], total: 1 })
        return page
      }
      case 'bibliography_search_works':
        return (
          options.search ?? {
            hits: [work({ itemId: 'item-2', title: 'La sociedad' })],
            vectorAvailable: false,
            activeGenerationId: null,
            contractHash: 'hash',
            librarySynced: true,
          }
        )
      case 'bibliography_reprocess_candidates':
        return options.reprocessCandidates ?? []
      case 'bibliography_reprocess_preview':
        return {
          attachments: [],
          totals: {
            attachments: 0,
            pages: 0,
            ocrPages: 0,
            reusedOcrPages: 0,
            fixedWithoutOcr: 0,
            estimatedUsd: 0,
          },
          cancelled: false,
        }
      case 'bibliography_reprocess_preview_cancel':
        return undefined
      case 'bibliography_reprocess_confirm':
        return { batchId: 'batch-1', results: [] }
      default:
        throw new Error(`unexpected command ${command}`)
    }
  })
}

function callsFor(command: string) {
  return mockInvoke.mock.calls.filter(([name]) => name === command)
}

beforeEach(() => {
  mockInvoke.mockReset()
  navigationRef.navigate.mockReset()
  workspaceRef.navigateActive.mockReset()
  localStorage.clear()
  resetRememberedBibliotecaSearch()
  locale.set('es')
  installObserverStub()
})

describe('BibliotecaView', () => {
  it('lists the works of the synced libraries as rows', async () => {
    backend({
      page: {
        works: [
          work(),
          work({ itemId: 'item-2', title: 'La sociedad', authors: 'Bloch', year: 1949 }),
        ],
        total: 2,
      },
    })
    render(BibliotecaView)

    expect(callsFor('bibliography_library_status')).toEqual([])
    expect(mockInvoke).toHaveBeenCalledWith('db_select', {
      sql: expect.stringMatching(
        /^SELECT library_type AS libraryType, library_id AS libraryId, name\s+FROM zotero_libraries\s+ORDER BY library_type, library_id$/
      ),
      params: [],
    })
    expect(await screen.findByText('El oficio de historiador')).toBeInTheDocument()
    expect(screen.getByText('La sociedad')).toBeInTheDocument()
    // Reading line under the title: authors · year.
    expect(screen.getAllByText('Bloch · 1949')).toHaveLength(2)
    expect(callsFor('bibliography_list_works')[0]?.[1]).toEqual({
      request: {
        offset: 0,
        limit: 50,
        query: null,
        zoteroLibraryType: null,
        zoteroLibraryId: null,
        sort: 'title',
      },
    })
  })

  it('opens the work view when a row is clicked', async () => {
    backend()
    render(BibliotecaView)

    await fireEvent.click(await screen.findByText('El oficio de historiador'))

    expect(navigationRef.navigate).toHaveBeenCalledWith({
      name: 'bibliography-work',
      libraryRowId: 'lib-row-1',
      itemId: 'item-1',
      itemKey: 'AAAA1111',
      title: 'El oficio de historiador',
    })
  })

  it('shows the empty state and a way to the Zotero tab when no library is synced', async () => {
    backend({ libraries: [] })
    render(BibliotecaView)

    expect(await screen.findByText('Todavía no hay obras sincronizadas.')).toBeInTheDocument()
    expect(
      screen.getByText('Sincronizá una biblioteca de Zotero desde Escritura › Zotero.')
    ).toBeInTheDocument()
    expect(callsFor('bibliography_list_works')).toEqual([])

    await fireEvent.click(screen.getByRole('button', { name: 'Abrir Escritura' }))
    expect(workspaceRef.navigateActive).toHaveBeenCalledWith({ name: 'writing' })
  })

  it('offers the library picker only when more than one library is synced', async () => {
    backend({
      libraries: [library(), library({ libraryType: 'group', libraryId: '7', name: 'Grupo' })],
    })
    render(BibliotecaView)

    const trigger = await screen.findByRole('button', { name: /Elegir biblioteca/ })
    await fireEvent.click(trigger)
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

  it('hides the picker for a single synced library', async () => {
    backend()
    render(BibliotecaView)

    await screen.findByText('El oficio de historiador')
    expect(screen.queryByRole('button', { name: /Elegir biblioteca/ })).toBeNull()
  })

  it('comes back from a work with the search as it was left', async () => {
    backend()
    const first = render(BibliotecaView)
    await fireEvent.input(screen.getByRole('searchbox'), { target: { value: 'sociedad' } })
    await screen.findByText('La sociedad')
    first.unmount()

    render(BibliotecaView)

    expect(screen.getByRole('searchbox')).toHaveValue('sociedad')
    expect(await screen.findByText('La sociedad')).toBeInTheDocument()
    expect(screen.queryByText('El oficio de historiador')).not.toBeInTheDocument()
  })

  it('searches through the works search and renders the hits as the same rows', async () => {
    backend()
    render(BibliotecaView)

    await fireEvent.input(screen.getByRole('searchbox'), { target: { value: 'sociedad' } })

    await waitFor(() => {
      expect(mockInvoke).toHaveBeenCalledWith('bibliography_search_works', expect.anything())
    })
    expect(await screen.findByText('La sociedad')).toBeInTheDocument()
  })

  it('loads the next block of works when the sentinel scrolls into view', async () => {
    backend({
      page: (offset) =>
        offset === 0
          ? { works: [work()], total: 2 }
          : { works: [work({ itemId: 'item-2', title: 'La sociedad' })], total: 2 },
    })
    render(BibliotecaView)

    await screen.findByText('El oficio de historiador')
    revealSentinel()

    expect(await screen.findByText('La sociedad')).toBeInTheDocument()
    // The next block starts after the works already listed.
    await waitFor(() => {
      expect(mockInvoke).toHaveBeenCalledWith('bibliography_list_works', {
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
  })

  it('sends the chosen order to the works listing and remembers it', async () => {
    backend()
    render(BibliotecaView)
    await screen.findByText('El oficio de historiador')

    await fireEvent.click(screen.getByRole('button', { name: 'Elegir orden' }))
    await fireEvent.click(await screen.findByRole('menuitemradio', { name: 'Recientes' }))

    await waitFor(() => {
      expect(mockInvoke).toHaveBeenCalledWith('bibliography_list_works', {
        request: {
          offset: 0,
          limit: 50,
          query: null,
          zoteroLibraryType: null,
          zoteroLibraryId: null,
          sort: 'recent',
        },
      })
    })
    expect(localStorage.getItem('entropia:biblioteca:sort')).toBe('recent')
  })

  it('lists in the remembered order on the next mount', async () => {
    localStorage.setItem('entropia:biblioteca:sort', 'recent')
    backend()
    render(BibliotecaView)

    await screen.findByText('El oficio de historiador')
    expect(callsFor('bibliography_list_works')[0]?.[1]).toEqual({
      request: {
        offset: 0,
        limit: 50,
        query: null,
        zoteroLibraryType: null,
        zoteroLibraryId: null,
        sort: 'recent',
      },
    })
  })

  it('retries the catalog metadata before listing works when the metadata read fails', async () => {
    const options = { metadataError: true }
    backend(options)
    render(BibliotecaView)

    expect(await screen.findByText('No se pudieron cargar las obras.')).toBeInTheDocument()
    expect(callsFor('db_select')).toHaveLength(1)
    expect(callsFor('bibliography_list_works')).toEqual([])

    options.metadataError = false
    await fireEvent.click(screen.getByRole('button', { name: 'Reintentar' }))

    expect(await screen.findByText('El oficio de historiador')).toBeInTheDocument()
    expect(screen.queryByText('No se pudieron cargar las obras.')).toBeNull()
    expect(callsFor('db_select')).toHaveLength(2)
    expect(callsFor('bibliography_list_works')).toHaveLength(1)
    expect(callsFor('bibliography_library_status')).toEqual([])
  })

  it('says when the works could not be loaded, with a retry', async () => {
    backend({ pageError: true })
    render(BibliotecaView)

    expect(await screen.findByText('No se pudieron cargar las obras.')).toBeInTheDocument()
    await fireEvent.click(screen.getByRole('button', { name: 'Reintentar' }))
    await waitFor(() => {
      expect(callsFor('bibliography_list_works').length).toBeGreaterThan(1)
    })
  })

  it('offers the text reprocess action in the toolbar and opens the dialog', async () => {
    backend({ reprocessCandidates: [] })
    render(BibliotecaView)

    await screen.findByText('El oficio de historiador')
    await fireEvent.click(screen.getByRole('button', { name: 'Reprocesar texto' }))

    expect(await screen.findByRole('dialog')).toBeInTheDocument()
    await waitFor(() => {
      expect(callsFor('bibliography_reprocess_candidates').length).toBe(1)
    })
    expect(await screen.findByText('No hay obras con texto dañado.')).toBeInTheDocument()
  })
})
