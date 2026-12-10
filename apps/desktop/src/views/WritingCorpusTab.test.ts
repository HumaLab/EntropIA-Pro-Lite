import { fireEvent, render, screen } from '@testing-library/svelte'
import { describe, expect, it, vi } from 'vitest'
import type { CorpusSnapshot } from '$lib/writing-corpus'

const { snapshot, search, invalidateInflightSearch, abandonRetiredSearch } = vi.hoisted(() => ({
  search: vi.fn(async (_query: string) => {}),
  invalidateInflightSearch: vi.fn(),
  abandonRetiredSearch: vi.fn(),
  snapshot: {
    query: 'fileteros',
    searching: false,
    error: null,
    fuzzy: true,
    results: [
      {
        itemId: 'it1',
        title: '1965-04-10 - UH - Huelga STIA',
        collectionId: 'col1',
        rank: -1,
        snippet: [
          { text: '…paro de los ', isMatch: false },
          { text: 'fileteros', isMatch: true },
          { text: ' del puerto…', isMatch: false },
        ],
      },
      { itemId: 'it2', title: 'IMG_3026', collectionId: 'col1', rank: -2 },
    ],
    openItem: null,
    pages: [],
    openPageId: null,
    pageText: '',
    pageTextKind: null,
    highlight: [],
  },
}))

vi.mock('$lib/writing-corpus', async (importOriginal) => {
  const original = await importOriginal<typeof import('$lib/writing-corpus')>()
  return {
    ...original,
    writingCorpus: {
      snapshot,
      subscribe: (fn: (value: CorpusSnapshot) => void) => {
        fn(snapshot)
        return () => {}
      },
      loadPreferences: async () => {},
      search,
      invalidateInflightSearch,
      abandonRetiredSearch,
      openItem: async () => {},
    },
  }
})

import WritingCorpusTab from './WritingCorpusTab.svelte'

describe('WritingCorpusTab results', () => {
  // Release 1.8.7 findings: results listed titles only.
  it('shows each hit with the passage it matched, the matched word marked', () => {
    render(WritingCorpusTab, { props: { oninsertcitation: vi.fn() } })

    const passages = screen.getAllByTestId('corpus-snippet')
    expect(passages).toHaveLength(1)
    expect(passages[0]).toHaveTextContent('…paro de los fileteros del puerto…')
    expect(screen.getByText('fileteros', { selector: 'mark' })).toBeInTheDocument()
    // A hit whose passage could not be read still lists, by its title.
    expect(screen.getByText('IMG_3026')).toBeInTheDocument()
  })
})

describe('WritingCorpusTab search', () => {
  // E2E 5090 finding: pasting a query and pressing Enter at once searched the
  // previous query, because Enter cancelled the debounce and read the store.
  it('searches what is in the box when Enter comes before the debounce', async () => {
    search.mockClear()
    render(WritingCorpusTab, { props: { oninsertcitation: vi.fn() } })

    const box = screen.getByRole('searchbox', { name: 'Buscar en el corpus' })
    await fireEvent.input(box, { target: { value: 'gobernador CGT' } })
    await fireEvent.keyDown(box, { key: 'Enter' })

    expect(search).toHaveBeenCalledTimes(1)
    expect(search).toHaveBeenCalledWith('gobernador CGT')
  })
})

describe('WritingCorpusTab unified search status', () => {
  function save() {
    return {
      query: snapshot.query,
      searching: snapshot.searching,
      error: snapshot.error,
      results: snapshot.results,
      openItem: snapshot.openItem,
    }
  }

  function restore(prev: ReturnType<typeof save>) {
    snapshot.query = prev.query
    snapshot.searching = prev.searching
    snapshot.error = prev.error
    snapshot.results = prev.results
    snapshot.openItem = prev.openItem
  }

  it('touches the store on every keystroke so the gap is guarded', async () => {
    vi.useFakeTimers()
    const prev = save()
    try {
      invalidateInflightSearch.mockClear()
      search.mockClear()
      render(WritingCorpusTab, { props: { oninsertcitation: vi.fn() } })

      const box = screen.getByRole('searchbox', { name: 'Buscar en el corpus' })
      await fireEvent.input(box, { target: { value: 'gobernador CGT' } })

      expect(invalidateInflightSearch).toHaveBeenCalled()

      vi.advanceTimersByTime(250)
      expect(search).not.toHaveBeenCalled()

      vi.advanceTimersByTime(50)
      expect(search).toHaveBeenCalledTimes(1)
      expect(search).toHaveBeenCalledWith('gobernador CGT')
    } finally {
      restore(prev)
      vi.useRealTimers()
    }
  })

  it('keeps the previous results mounted while a replacement search runs', () => {
    const prev = save()
    snapshot.searching = true
    try {
      render(WritingCorpusTab, { props: { oninsertcitation: vi.fn() } })

      expect(screen.getByText('Buscando…')).toHaveAttribute('role', 'status')
      expect(screen.getByText('1965-04-10 - UH - Huelga STIA')).toBeInTheDocument()
    } finally {
      restore(prev)
    }
  })

  it('reports an empty search through the shared status line', () => {
    const prev = save()
    snapshot.searching = false
    snapshot.results = []
    snapshot.query = 'zzz sin nada'
    snapshot.error = null
    snapshot.openItem = null
    try {
      render(WritingCorpusTab, { props: { oninsertcitation: vi.fn() } })

      expect(screen.getByText('Sin resultados para esa búsqueda.')).toHaveAttribute(
        'role',
        'status'
      )
    } finally {
      restore(prev)
    }
  })

  it('clears the query through the shared clear action', async () => {
    const prev = save()
    try {
      search.mockClear()
      invalidateInflightSearch.mockClear()
      render(WritingCorpusTab, { props: { oninsertcitation: vi.fn() } })

      await fireEvent.click(screen.getByTestId('search-clear'))

      expect(invalidateInflightSearch).toHaveBeenCalled()
      expect(search).toHaveBeenCalledWith('')
    } finally {
      restore(prev)
    }
  })

  it('abandons a retired search on unmount instead of stranding it loading', () => {
    abandonRetiredSearch.mockClear()
    const view = render(WritingCorpusTab, { props: { oninsertcitation: vi.fn() } })

    view.unmount()

    expect(abandonRetiredSearch).toHaveBeenCalledTimes(1)
  })

  it('keeps the cleared box cleared instead of reverting to the old query', async () => {
    const prev = save()
    try {
      render(WritingCorpusTab, { props: { oninsertcitation: vi.fn() } })

      const box = screen.getByRole('searchbox', {
        name: 'Buscar en el corpus',
      }) as HTMLInputElement
      await fireEvent.click(screen.getByTestId('search-clear'))

      expect(box.value).toBe('')
    } finally {
      restore(prev)
    }
  })
})
