import { fireEvent, render, screen, waitFor } from '@testing-library/svelte'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import CollectionsView from './CollectionsView.svelte'
import { locale } from '$lib/i18n'
import { tick } from 'svelte'

const { storeRef, navigationRef, workspaceRef } = vi.hoisted(() => ({
  storeRef: {
    current: {
      collections: {
        findAllWithItemCounts: vi.fn(),
        findAllNonEmpty: vi.fn(),
        countItems: vi.fn(),
        create: vi.fn(),
        delete: vi.fn(),
      },
    },
  },
  navigationRef: {
    navigate: vi.fn(),
  },
  workspaceRef: {
    forgetCollection: vi.fn(),
  },
}))

type CollectionRow = {
  id: string
  name: string
  description: string | null
  aiContext?: string | null
  createdAt: number
  updatedAt: number
}

function createStore(collections: CollectionRow[], count = 0) {
  return {
    collections: {
      findAllWithItemCounts: vi
        .fn()
        .mockResolvedValue(collections.map((collection) => ({ ...collection, itemCount: count }))),
      findAllNonEmpty: vi.fn().mockResolvedValue(collections),
      countItems: vi.fn(),
      create: vi.fn(),
      update: vi.fn(),
      delete: vi.fn(),
    },
  }
}

function deferred<T>() {
  let resolve!: (value: T) => void
  let reject!: (reason?: unknown) => void
  const promise = new Promise<T>((res, rej) => {
    resolve = res
    reject = rej
  })
  return { promise, resolve, reject }
}

vi.mock('$lib/db', () => ({
  getStore: () => storeRef.current,
}))

vi.mock('$lib/pane-context', () => ({
  getNavigation: () => navigationRef,
  getPaneId: () => 'pane-test',
}))

vi.mock('$lib/workspace', () => ({
  workspace: workspaceRef,
}))

describe('CollectionsView project context for the AI', () => {
  let store: ReturnType<typeof createStore>

  beforeEach(() => {
    locale.set('es')
    store = createStore([
      {
        id: 'col-1',
        name: 'Historia',
        description: 'Prensa obrera',
        aiContext: 'Buenos Aires, 1890–1930.',
        createdAt: Date.now(),
        updatedAt: Date.now(),
      },
    ])
    storeRef.current = store
  })

  it('edits the collection context and saves it with the name and description', async () => {
    render(CollectionsView)
    await fireEvent.click(await screen.findByTestId('edit-button'))
    const context = screen.getByLabelText('Contexto para la IA') as HTMLTextAreaElement
    expect(context.value).toBe('Buenos Aires, 1890–1930.')
    expect(screen.getByText(/tema, período, convenciones y grafías de nombres/)).toBeInTheDocument()

    await fireEvent.input(context, {
      target: { value: 'Buenos Aires, 1890–1930. Grafía: «Yrigoyen».' },
    })
    await fireEvent.click(screen.getByRole('button', { name: 'Guardar' }))

    await waitFor(() =>
      expect(store.collections.update).toHaveBeenCalledWith('col-1', {
        name: 'Historia',
        description: 'Prensa obrera',
        aiContext: 'Buenos Aires, 1890–1930. Grafía: «Yrigoyen».',
      })
    )
  })
})

describe('CollectionsView collection deletion', () => {
  beforeEach(() => {
    locale.set('es')
    storeRef.current = createStore(
      [
        {
          id: 'col-1',
          name: 'Historia',
          description: null,
          createdAt: Date.now(),
          updatedAt: Date.now(),
        },
      ],
      3
    )
  })

  async function deleteTheCollection() {
    render(CollectionsView)
    await fireEvent.click(await screen.findByRole('button', { name: 'Delete collection' }))
    await fireEvent.click(screen.getByRole('button', { name: 'Eliminar colección' }))
  }

  it('leaves the collection folder to the backend delete service', async () => {
    const { remove } = await import('@tauri-apps/plugin-fs')
    vi.mocked(remove).mockClear()
    storeRef.current.collections.delete.mockResolvedValue(undefined)

    await deleteTheCollection()

    await waitFor(() => {
      expect(storeRef.current.collections.delete).toHaveBeenCalledWith('col-1')
    })
    // The routed store call is Rust's corpus_collection_delete: it removes the
    // folder after the commit, so the renderer must not remove it too.
    expect(remove).not.toHaveBeenCalled()
  })

  it('does not touch the collection folder from the renderer when the delete fails', async () => {
    const { remove } = await import('@tauri-apps/plugin-fs')
    vi.mocked(remove).mockClear()
    storeRef.current.collections.delete.mockRejectedValue(new Error('database is locked'))

    await deleteTheCollection()

    await waitFor(() => expect(storeRef.current.collections.delete).toHaveBeenCalledWith('col-1'))
    await new Promise((resolve) => setTimeout(resolve, 20))
    expect(remove).not.toHaveBeenCalled()
  })

  /**
   * Regression: `back()` could land on a deleted collection or one of its
   * documents once neither existed anymore. Only a successful delete prunes
   * history — a rejected one leaves it alone, matching that it also leaves
   * the collection's files alone.
   */
  it('prunes history for the collection once the delete succeeds', async () => {
    workspaceRef.forgetCollection.mockClear()
    storeRef.current.collections.delete.mockResolvedValue(undefined)

    await deleteTheCollection()

    await waitFor(() => {
      expect(workspaceRef.forgetCollection).toHaveBeenCalledWith('col-1')
    })
  })

  it('does not prune history when the database delete fails', async () => {
    workspaceRef.forgetCollection.mockClear()
    storeRef.current.collections.delete.mockRejectedValue(new Error('database is locked'))

    await deleteTheCollection()

    await waitFor(() => expect(storeRef.current.collections.delete).toHaveBeenCalledWith('col-1'))
    await new Promise((resolve) => setTimeout(resolve, 20))
    expect(workspaceRef.forgetCollection).not.toHaveBeenCalled()
  })
})

describe('CollectionsView consumer compatibility', () => {
  beforeEach(() => {
    locale.set('es')
    navigationRef.navigate.mockReset()
    storeRef.current = createStore(
      [
        {
          id: 'col-1',
          name: 'Historia',
          description: 'Colección histórica',
          createdAt: Date.now(),
          updatedAt: Date.now() - 11 * 60 * 60 * 1000,
        },
      ],
      7
    )
  })

  it('exposes the localized clear action for a non-empty search', async () => {
    render(CollectionsView)

    await fireEvent.input(screen.getByRole('searchbox'), { target: { value: 'historia' } })

    const clearButton = screen.getByRole('button', { name: 'Limpiar búsqueda' })
    expect(clearButton).toHaveAttribute('data-tooltip', 'Limpiar búsqueda')
    await fireEvent.click(clearButton)
  })

  it('keeps the search field accessible without a redundant external label', async () => {
    const { container } = render(CollectionsView)

    expect(
      await screen.findByRole('searchbox', { name: 'Buscar colecciones...' })
    ).toBeInTheDocument()
    expect(container.querySelector('.collections-controls__label')).not.toBeInTheDocument()
  })

  it('renders new collection as a folder-only control and opens the create form', async () => {
    render(CollectionsView)

    const newCollection = await screen.findByRole('button', { name: 'Nueva colección' })

    expect(newCollection).toHaveAttribute('data-tooltip', 'Nueva colección')
    expect(newCollection.querySelector('svg')).not.toBeNull()
    expect(newCollection.textContent?.trim()).toBe('')

    await fireEvent.click(newCollection)

    expect(screen.getByPlaceholderText('Nombre de la colección')).toBeInTheDocument()
    expect(screen.getAllByRole('button', { name: 'Cancelar' })).toHaveLength(2)
  })

  // Release 1.8.7 findings: an empty name gave no message.
  it('says a name is needed when creating with an empty name, and creates nothing', async () => {
    render(CollectionsView)
    await fireEvent.click(await screen.findByRole('button', { name: 'Nueva colección' }))
    const name = screen.getByPlaceholderText('Nombre de la colección')
    await fireEvent.input(name, { target: { value: '   ' } })

    const create = screen.getByRole('button', { name: 'Crear colección' })
    expect(create).toBeEnabled()
    await fireEvent.click(create)

    expect(screen.getByText('Escribí un nombre para la colección.')).toBeInTheDocument()
    expect(name).toHaveFocus()
    expect(storeRef.current.collections.create).not.toHaveBeenCalled()

    await fireEvent.input(name, { target: { value: 'Huelgas' } })
    expect(screen.queryByText('Escribí un nombre para la colección.')).not.toBeInTheDocument()
  })

  it('passes CollectionCard props and preserves onclick navigation contract', async () => {
    const { container } = render(CollectionsView)

    expect(await screen.findByText('Historia')).toBeInTheDocument()
    expect(screen.getByRole('heading', { name: 'Colecciones' })).toBeInTheDocument()
    expect(container.querySelector('.page-header')).not.toBeInTheDocument()
    expect(container.querySelector('.page-toolbar')).not.toBeInTheDocument()
    expect(
      screen.getByText('Gestioná tus espacios de trabajo y organizá el archivo por tema.')
    ).toBeInTheDocument()
    const count = screen.getByText('1 colección')
    expect(count.tagName).toBe('SPAN')
    expect(count).toHaveClass('collections-intro__meta')
    expect(screen.queryByRole('button', { name: '1 colección' })).not.toBeInTheDocument()
    expect(await screen.findByText('7 documentos')).toBeInTheDocument()
    expect(storeRef.current.collections.findAllWithItemCounts).toHaveBeenCalledOnce()
    expect(storeRef.current.collections.countItems).not.toHaveBeenCalled()
    expect(await screen.findByText('Colección histórica')).toBeInTheDocument()

    const card = (await screen.findByRole('button', { name: /Historia/i })) as HTMLButtonElement

    await fireEvent.click(card)

    await waitFor(() => {
      expect(navigationRef.navigate).toHaveBeenCalledWith({
        name: 'collection',
        id: 'col-1',
        collectionName: 'Historia',
      })
    })
  })

  it('shows the empty-state guidance when there are no collections', async () => {
    storeRef.current = createStore([], 0)

    render(CollectionsView)

    expect(screen.getByRole('heading', { name: 'Colecciones' })).toBeInTheDocument()
    expect(screen.getByText('0 colecciones')).toBeInTheDocument()

    expect(
      await screen.findByText(
        'Todavía no hay colecciones. Creá una para empezar a ordenar el material.'
      )
    ).toBeInTheDocument()
  })

  it('shows the name once when the collection has no description', async () => {
    storeRef.current = createStore(
      [
        {
          id: 'col-without-description',
          name: 'Archivo 1930',
          description: null,
          createdAt: Date.now(),
          updatedAt: Date.now(),
        },
      ],
      0
    )

    render(CollectionsView)

    expect(await screen.findByRole('heading', { name: 'Archivo 1930' })).toBeInTheDocument()
    expect(screen.queryByTestId('collection-description')).not.toBeInTheDocument()
  })

  // A destructive confirm names what it does (release 1.8.7 findings).
  it('confirms the delete with a button that says Eliminar', async () => {
    render(CollectionsView)

    await fireEvent.click(await screen.findByRole('button', { name: 'Delete collection' }))

    const confirmBtn = screen.getByRole('button', { name: 'Eliminar colección' })
    expect(confirmBtn).toHaveTextContent(/^Eliminar$/)
    expect(confirmBtn.querySelector('svg')).not.toBeInTheDocument()
  })

  it('updates critical collection copy when locale changes', async () => {
    render(CollectionsView)

    expect(await screen.findByRole('heading', { name: 'Colecciones' })).toBeInTheDocument()
    expect(await screen.findByTestId('collection-date')).toHaveTextContent('hace 11 horas')
    await fireEvent.input(screen.getByRole('searchbox'), { target: { value: 'historia' } })
    expect(screen.getByRole('button', { name: 'Limpiar búsqueda' })).toHaveAttribute(
      'data-tooltip',
      'Limpiar búsqueda'
    )

    locale.set('en')

    await waitFor(() => {
      expect(screen.getByRole('heading', { name: 'Collections' })).toBeInTheDocument()
      expect(screen.getByText('1 collection')).toBeInTheDocument()
      expect(screen.getByTestId('collection-date')).toHaveTextContent('11 hours ago')
      const clearButton = screen.getByRole('button', { name: 'Clear search' })
      expect(clearButton).toHaveAttribute('data-tooltip', 'Clear search')
    })
  })

  it('tells the document explorer to reload after creating, renaming, or deleting', async () => {
    const listener = vi.fn()
    window.addEventListener('entropia:document-explorer-collections-changed', listener)

    try {
      render(CollectionsView)

      await fireEvent.click(await screen.findByRole('button', { name: 'Nueva colección' }))
      await fireEvent.input(screen.getByPlaceholderText('Nombre de la colección'), {
        target: { value: 'Prensa' },
      })
      await fireEvent.click(screen.getByRole('button', { name: 'Crear colección' }))

      await waitFor(() => expect(listener).toHaveBeenCalledTimes(1))

      await fireEvent.click(await screen.findByRole('button', { name: 'Edit collection' }))
      await fireEvent.click(screen.getByRole('button', { name: 'Guardar' }))

      await waitFor(() => expect(listener).toHaveBeenCalledTimes(2))

      await fireEvent.click(await screen.findByRole('button', { name: 'Delete collection' }))
      await fireEvent.click(screen.getByRole('button', { name: 'Eliminar colección' }))

      await waitFor(() => expect(listener).toHaveBeenCalledTimes(3))
    } finally {
      window.removeEventListener('entropia:document-explorer-collections-changed', listener)
    }
  })

  it('reloads the list when an assistant changed the collections', async () => {
    render(CollectionsView)
    await waitFor(() =>
      expect(storeRef.current.collections.findAllWithItemCounts).toHaveBeenCalledOnce()
    )
    window.dispatchEvent(new CustomEvent('entropia:collections-changed-externally'))
    await waitFor(() =>
      expect(storeRef.current.collections.findAllWithItemCounts).toHaveBeenCalledTimes(2)
    )
  })

  it('does not notify the document explorer when the write fails', async () => {
    const listener = vi.fn()
    storeRef.current.collections.create.mockRejectedValue(new Error('disco lleno'))
    window.addEventListener('entropia:document-explorer-collections-changed', listener)

    try {
      render(CollectionsView)

      await fireEvent.click(await screen.findByRole('button', { name: 'Nueva colección' }))
      await fireEvent.input(screen.getByPlaceholderText('Nombre de la colección'), {
        target: { value: 'Prensa' },
      })
      await fireEvent.click(screen.getByRole('button', { name: 'Crear colección' }))

      expect(await screen.findByText('disco lleno')).toBeInTheDocument()
      expect(listener).not.toHaveBeenCalled()
    } finally {
      window.removeEventListener('entropia:document-explorer-collections-changed', listener)
    }
  })

  it.each(['resolve', 'reject'] as const)(
    'ignores stale collection loads that %s after a newer refresh',
    async (settle) => {
      type CountedRow = CollectionRow & { itemCount: number }
      const firstLoad = deferred<CountedRow[]>()
      const secondLoad = deferred<CountedRow[]>()
      const oldCollection: CollectionRow = {
        id: 'col-old',
        name: 'Historia vieja',
        description: null,
        createdAt: Date.now(),
        updatedAt: Date.now(),
      }
      const newCollection: CollectionRow = {
        id: 'col-new',
        name: 'Historia nueva',
        description: null,
        createdAt: Date.now(),
        updatedAt: Date.now(),
      }
      storeRef.current = createStore([])
      storeRef.current.collections.findAllWithItemCounts
        .mockReturnValueOnce(firstLoad.promise)
        .mockReturnValueOnce(secondLoad.promise)
      storeRef.current.collections.create.mockResolvedValue(newCollection)

      render(CollectionsView)

      await fireEvent.click(screen.getByRole('button', { name: 'Nueva colección' }))
      await fireEvent.input(screen.getByPlaceholderText('Nombre de la colección'), {
        target: { value: 'Historia nueva' },
      })
      await fireEvent.click(screen.getByRole('button', { name: 'Crear colección' }))

      secondLoad.resolve([{ ...newCollection, itemCount: 7 }])
      expect(await screen.findByRole('heading', { name: 'Historia nueva' })).toBeInTheDocument()

      if (settle === 'resolve') {
        firstLoad.resolve([{ ...oldCollection, itemCount: 2 }])
      } else {
        firstLoad.reject(new Error('stale database error'))
      }
      await firstLoad.promise.catch(() => undefined)
      await tick()

      expect(screen.getByRole('heading', { name: 'Historia nueva' })).toBeInTheDocument()
      expect(screen.getByText('7 documentos')).toBeInTheDocument()
      expect(screen.queryByRole('heading', { name: 'Historia vieja' })).not.toBeInTheDocument()
      expect(screen.queryByText('stale database error')).not.toBeInTheDocument()
    }
  )
})

describe('CollectionsView import action', () => {
  beforeEach(() => {
    locale.set('es')
    storeRef.current = createStore([
      { id: 'col-1', name: 'Historia', description: null, createdAt: 1, updatedAt: 1 },
    ])
  })

  it('opens the same "Importar fuentes" dialog as Home, beside new collection', async () => {
    render(CollectionsView)
    await screen.findByText('Historia')

    const importButton = screen.getByRole('button', { name: 'Importar' })
    const createButton = screen.getByRole('button', { name: 'Nueva colección' })
    expect(importButton.compareDocumentPosition(createButton)).toBe(
      Node.DOCUMENT_POSITION_FOLLOWING
    )

    await fireEvent.click(importButton)
    expect(await screen.findByText('Importar fuentes')).toBeInTheDocument()
  })
})
