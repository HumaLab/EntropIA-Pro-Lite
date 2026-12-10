import { fireEvent, render, screen } from '@testing-library/svelte'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import type { NotesSnapshot } from '$lib/writing-notes'

const { notesStore, snapshot, tokens } = vi.hoisted(() => {
  const snapshot: NotesSnapshot = {
    query: '',
    searching: false,
    results: [],
    open: null,
    scope: [],
    targets: [],
    error: null,
  }
  const subscribers = new Set<(value: NotesSnapshot) => void>()
  const emit = () => {
    const value: NotesSnapshot = {
      ...snapshot,
      results: [...snapshot.results],
      targets: [...snapshot.targets],
      scope: [...snapshot.scope],
    }
    for (const run of subscribers) run(value)
  }
  const tokens = { search: 0, targets: 0, dispatchedSearch: 0 }
  const notesStore = {
    snapshot,
    subscribe: vi.fn((run: (value: NotesSnapshot) => void) => {
      subscribers.add(run)
      run({
        ...snapshot,
        results: [...snapshot.results],
        targets: [...snapshot.targets],
        scope: [...snapshot.scope],
      })
      return () => {
        subscribers.delete(run)
      }
    }),
    cancelSearch: vi.fn(() => {
      tokens.search += 1
    }),
    cancelTargets: vi.fn(() => {
      tokens.targets += 1
    }),
    settleRetiredSearch: vi.fn((): void => {
      if (tokens.dispatchedSearch === tokens.search) return
      if (!snapshot.searching) return
      snapshot.searching = false
      emit()
    }),
    search: vi.fn(async (rawQuery: string) => {
      tokens.search += 1
      tokens.dispatchedSearch = tokens.search
      snapshot.query = rawQuery
      snapshot.searching = true
      snapshot.error = null
      emit()
      snapshot.searching = false
      const trimmed = rawQuery.trim()
      snapshot.results = trimmed
        ? [
            {
              id: 'n1',
              itemId: 'it1',
              itemTitle: 'Acta del gremio',
              collectionId: 'col1',
              assetId: null,
              content: `<p>nota sobre ${trimmed}</p>`,
              createdAt: 1,
              updatedAt: 1,
            },
          ]
        : []
      emit()
    }),
    findTargets: vi.fn(async (_query: string) => {}),
    openNote: vi.fn((id: string) => {
      snapshot.open = snapshot.results.find((note) => note.id === id) ?? null
      emit()
    }),
    closeNote: vi.fn(() => {
      snapshot.open = null
      emit()
    }),
    createFromSelection: vi.fn(async () => null),
    setScope: vi.fn(),
  }
  return { notesStore, snapshot, tokens }
})

vi.mock('$lib/writing-notes', async (importOriginal) => ({
  ...(await importOriginal<typeof import('$lib/writing-notes')>()),
  writingNotes: notesStore,
}))

import WritingNotesTab from './WritingNotesTab.svelte'

function resetSnapshot() {
  snapshot.query = ''
  snapshot.searching = false
  snapshot.results = []
  snapshot.open = null
  snapshot.scope = []
  snapshot.targets = []
  snapshot.error = null
}

function publish() {
  const value: NotesSnapshot = {
    ...snapshot,
    results: [...snapshot.results],
    targets: [...snapshot.targets],
    scope: [...snapshot.scope],
  }
  notesStore.subscribe.mock.calls.forEach(([run]) =>
    (run as (value: NotesSnapshot) => void)(value)
  )
}

beforeEach(() => {
  resetSnapshot()
  vi.mocked(notesStore.search).mockClear()
  vi.mocked(notesStore.findTargets).mockClear()
})

describe('WritingNotesTab unified search', () => {
  it('uses the shared search field without a submit button', () => {
    render(WritingNotesTab)

    expect(screen.getByRole('searchbox', { name: 'Buscar en las notas' })).toBeInTheDocument()
    expect(screen.getByTestId('search-icon')).toBeInTheDocument()
    expect(document.querySelector('.search-bar')).toHaveClass('search-bar--md')
    expect(screen.queryByRole('button', { name: 'Buscar' })).toBeNull()
    expect(screen.queryByRole('button', { name: 'Enviar' })).toBeNull()
  })

  it('searches automatically while typing, without submitting', async () => {
    render(WritingNotesTab)

    await fireEvent.input(screen.getByRole('searchbox'), { target: { value: 'filet' } })

    expect(await screen.findByText('nota sobre filet')).toBeInTheDocument()
    expect(notesStore.search).toHaveBeenCalledWith('filet')
  })

  it('searches only the latest query after rapid typing', async () => {
    render(WritingNotesTab)

    const box = screen.getByRole('searchbox')
    await fireEvent.input(box, { target: { value: 'fi' } })
    await fireEvent.input(box, { target: { value: 'filet' } })

    await screen.findByText('nota sobre filet')
    expect(notesStore.search).toHaveBeenCalledTimes(1)
    expect(notesStore.search).toHaveBeenCalledWith('filet')
  })

  it('keeps previous results visible while the replacement loads', async () => {
    const { rerender } = render(WritingNotesTab)

    snapshot.query = 'viejo'
    snapshot.searching = false
    snapshot.results = [
      {
        id: 'n1',
        itemId: 'it1',
        itemTitle: 'Acta',
        collectionId: 'col1',
        assetId: null,
        content: '<p>nota vieja</p>',
        createdAt: 1,
        updatedAt: 1,
      },
    ]
    notesStore.subscribe.mock.calls.forEach(([run]) =>
      (run as (value: NotesSnapshot) => void)({
        ...snapshot,
        results: [...snapshot.results],
        targets: [],
        scope: [],
      })
    )
    await rerender({})

    expect(await screen.findByText('nota vieja')).toBeInTheDocument()

    snapshot.query = 'nuevo'
    snapshot.searching = true
    notesStore.subscribe.mock.calls.forEach(([run]) =>
      (run as (value: NotesSnapshot) => void)({
        ...snapshot,
        results: [...snapshot.results],
        targets: [],
        scope: [],
      })
    )
    await rerender({})

    expect(await screen.findByText('Buscando…')).toBeInTheDocument()
    expect(screen.getByText('nota vieja')).toBeInTheDocument()
  })

  it('says plainly when the search ran and found no notes', async () => {
    render(WritingNotesTab)

    snapshot.query = 'nada'
    snapshot.searching = false
    snapshot.results = []
    snapshot.error = null
    notesStore.subscribe.mock.calls.forEach(([run]) =>
      (run as (value: NotesSnapshot) => void)({
        ...snapshot,
        results: [],
        targets: [],
        scope: [],
      })
    )

    expect(await screen.findByText('Sin notas para esa búsqueda.')).toBeInTheDocument()
  })

  it('shows failures in the same status line', async () => {
    render(WritingNotesTab)

    snapshot.query = 'filet'
    snapshot.searching = false
    snapshot.results = []
    snapshot.error = 'no such table: notes'
    notesStore.subscribe.mock.calls.forEach(([run]) =>
      (run as (value: NotesSnapshot) => void)({
        ...snapshot,
        results: [],
        targets: [],
        scope: [],
      })
    )

    expect(await screen.findByText('no such table: notes')).toBeInTheDocument()
  })

  it('shows the clear button only while there is text', async () => {
    render(WritingNotesTab)

    expect(screen.queryByTestId('search-clear')).not.toBeInTheDocument()

    await fireEvent.input(screen.getByRole('searchbox'), { target: { value: 'filet' } })

    expect(await screen.findByTestId('search-clear')).toBeInTheDocument()
  })

  it('clears through the X without leaving a stale query behind', async () => {
    render(WritingNotesTab)

    await fireEvent.input(screen.getByRole('searchbox'), { target: { value: 'filet' } })
    expect(await screen.findByText('nota sobre filet')).toBeInTheDocument()

    await fireEvent.click(screen.getByTestId('search-clear'))

    expect(screen.getByRole('searchbox')).toHaveValue('')
    expect(notesStore.search).toHaveBeenLastCalledWith('')
    expect(await screen.findByText('Buscá entre tus notas para citarlas o vincularlas.'))
      .toBeInTheDocument()
    expect(screen.queryByText('nota sobre filet')).not.toBeInTheDocument()
  })

  it('searches the live box content when Enter beats the debounce', async () => {
    render(WritingNotesTab)

    const box = screen.getByRole('searchbox')
    await fireEvent.input(box, { target: { value: 'gobernador CGT' } })
    await fireEvent.keyDown(box, { key: 'Enter' })

    expect(await screen.findByText('nota sobre gobernador CGT')).toBeInTheDocument()
    expect(notesStore.search).toHaveBeenCalledTimes(1)
    expect(notesStore.search).toHaveBeenCalledWith('gobernador CGT')
  })

  it('keeps the newer results when an in-flight search finishes late', async () => {
    let releaseOld!: () => void
    notesStore.search.mockImplementationOnce(async (rawQuery: string) => {
      tokens.search += 1
      tokens.dispatchedSearch = tokens.search
      const seen = tokens.search
      snapshot.query = rawQuery
      snapshot.searching = true
      snapshot.error = null
      publish()
      await new Promise<void>((resolve) => {
        releaseOld = resolve
      })
      if (seen !== tokens.search) return
      snapshot.searching = false
      snapshot.results = [
        {
          id: 'n1',
          itemId: 'it1',
          itemTitle: 'Acta',
          collectionId: 'col1',
          assetId: null,
          content: '<p>nota vieja</p>',
          createdAt: 1,
          updatedAt: 1,
        },
      ]
      publish()
    })
    render(WritingNotesTab)

    await fireEvent.input(screen.getByRole('searchbox'), { target: { value: 'viejo' } })
    await new Promise((resolve) => setTimeout(resolve, 400))
    expect(await screen.findByText('Buscando…')).toBeInTheDocument()

    await fireEvent.input(screen.getByRole('searchbox'), { target: { value: 'nuevo' } })
    expect(await screen.findByText('nota sobre nuevo')).toBeInTheDocument()

    releaseOld()
    await new Promise((resolve) => setTimeout(resolve, 50))

    expect(screen.getByText('nota sobre nuevo')).toBeInTheDocument()
    expect(screen.queryByText('nota vieja')).not.toBeInTheDocument()
    expect(notesStore.search).toHaveBeenCalledTimes(2)
  })

  it('settles a retired search on unmount instead of loading forever', async () => {
    let releaseOld!: () => void
    notesStore.search.mockImplementationOnce(async (rawQuery: string) => {
      tokens.search += 1
      tokens.dispatchedSearch = tokens.search
      const seen = tokens.search
      snapshot.query = rawQuery
      snapshot.searching = true
      snapshot.error = null
      publish()
      await new Promise<void>((resolve) => {
        releaseOld = resolve
      })
      if (seen !== tokens.search) return
      snapshot.searching = false
      snapshot.results = [
        {
          id: 'n1',
          itemId: 'it1',
          itemTitle: 'Acta',
          collectionId: 'col1',
          assetId: null,
          content: '<p>nota vieja</p>',
          createdAt: 1,
          updatedAt: 1,
        },
      ]
      publish()
    })
    const first = render(WritingNotesTab)

    await fireEvent.input(screen.getByRole('searchbox'), { target: { value: 'viejo' } })
    await new Promise((resolve) => setTimeout(resolve, 400))
    expect(await screen.findByText('Buscando…')).toBeInTheDocument()

    // A keystroke retires the in-flight search; unmounting drops the
    // debounced replacement before it dispatches.
    await fireEvent.input(screen.getByRole('searchbox'), { target: { value: 'nuevo' } })
    first.unmount()
    releaseOld()
    await new Promise((resolve) => setTimeout(resolve, 50))

    expect(notesStore.search).toHaveBeenCalledTimes(1)
    render(WritingNotesTab)

    expect(screen.getByRole('searchbox')).toHaveValue('viejo')
    expect(screen.queryByText('Buscando…')).toBeNull()
    expect(await screen.findByText('Sin notas para esa búsqueda.')).toBeInTheDocument()
    expect(screen.queryByText('nota vieja')).not.toBeInTheDocument()
  })

  it('shows operation errors even with a note open', async () => {
    render(WritingNotesTab)

    snapshot.open = {
      id: 'n1',
      itemId: 'it1',
      itemTitle: 'Acta',
      collectionId: 'col1',
      assetId: null,
      content: '<p>nota abierta</p>',
      createdAt: 1,
      updatedAt: 1,
    }
    snapshot.searching = false
    snapshot.error = 'FOREIGN KEY constraint failed'
    publish()

    expect(await screen.findByText('FOREIGN KEY constraint failed')).toBeInTheDocument()
    expect(screen.getByText('nota abierta')).toBeInTheDocument()
  })
})

describe('WritingNotesTab target picker', () => {
  async function openPicker() {
    render(WritingNotesTab, { props: { selection: () => 'pasaje del manuscrito' } })
    await fireEvent.click(
      screen.getByRole('button', { name: 'Guardar la selección como nota' })
    )
    return screen.getByPlaceholderText('Buscá el documento al que pertenece la nota')
  }

  it('debounces the destination search to the latest query', async () => {
    const box = await openPicker()
    expect(notesStore.findTargets).toHaveBeenCalledWith('')

    await fireEvent.input(box, { target: { value: 'ac' } })
    await fireEvent.input(box, { target: { value: 'acta' } })
    expect(notesStore.findTargets).toHaveBeenCalledTimes(1)

    await new Promise((resolve) => setTimeout(resolve, 400))

    expect(notesStore.findTargets).toHaveBeenCalledTimes(2)
    expect(notesStore.findTargets).toHaveBeenLastCalledWith('acta')
  })

  it('clears the destination through the X', async () => {
    const box = await openPicker()

    await fireEvent.input(box, { target: { value: 'acta' } })
    await new Promise((resolve) => setTimeout(resolve, 400))
    expect(notesStore.findTargets).toHaveBeenLastCalledWith('acta')

    await fireEvent.click(screen.getByTestId('search-clear'))

    expect(box).toHaveValue('')
    expect(notesStore.findTargets).toHaveBeenLastCalledWith('')
  })

  it('drops stale destination offers without re-asking', async () => {
    let releaseFirst!: () => void
    notesStore.findTargets.mockImplementation(async (rawQuery: string) => {
      tokens.targets += 1
      const seen = tokens.targets
      if (!rawQuery.trim()) {
        snapshot.targets = []
        publish()
        return
      }
      if (rawQuery === 'primer') {
        await new Promise<void>((resolve) => {
          releaseFirst = resolve
        })
      }
      if (seen !== tokens.targets) return
      snapshot.targets = [
        {
          id: `id-${rawQuery}`,
          title: `Título ${rawQuery}`,
          collectionId: 'col1',
        } as unknown as NotesSnapshot['targets'][number],
      ]
      publish()
    })
    const box = await openPicker()

    await fireEvent.input(box, { target: { value: 'primer' } })
    await new Promise((resolve) => setTimeout(resolve, 400))
    await fireEvent.input(box, { target: { value: 'segundo' } })
    await screen.findByText('Título segundo')

    releaseFirst()
    await new Promise((resolve) => setTimeout(resolve, 50))

    expect(screen.getByText('Título segundo')).toBeInTheDocument()
    expect(screen.queryByText('Título primer')).not.toBeInTheDocument()
    expect(notesStore.findTargets).toHaveBeenCalledTimes(3)
    expect(notesStore.findTargets).toHaveBeenLastCalledWith('segundo')
  })
})
