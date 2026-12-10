import { beforeEach, describe, expect, it, vi } from 'vitest'
import { WritingCorpusStore, corpusPageLabel } from './writing-corpus'
import { SearchPreferences } from './search-preferences'

/**
 * Searching the corpus from inside Escritura (plan-editor.md §10.1).
 *
 * The plan is explicit that no second retrieval engine may be built: this
 * drives `store.fts`, the same index the item view searches. What is asserted
 * here is the part that is genuinely this store's own — that a result is
 * hydrated into something citable, and that a slow search cannot overwrite a
 * newer one.
 */

const ITEM = { id: 'it1', title: 'Molinos y molineros', collectionId: 'col1' }
const ASSETS = [
  { id: 'as1', itemId: 'it1', pageNumber: 1, type: 'pdf', path: '/a/1.png' },
  { id: 'as2', itemId: 'it1', pageNumber: 2, type: 'pdf', path: '/a/2.png' },
]

const search = vi.fn()
const findById = vi.fn()
const findByItem = vi.fn()
const findByAsset = vi.fn()
const findTranscription = vi.fn()
const findCollection = vi.fn()

const fakeStore = {
  fts: { search },
  items: { findById },
  collections: { findById: findCollection },
  assets: { findByItem },
  extractions: { findByAsset },
  transcriptions: { findByAsset: findTranscription },
}

let fuzzySetting: string | null = null
const prefs = {
  get: vi.fn(async () => fuzzySetting),
  set: vi.fn(async (_key: string, value: string) => {
    fuzzySetting = value
  }),
}

function makeStore() {
  return new WritingCorpusStore(() => fakeStore as never, new SearchPreferences(prefs))
}

beforeEach(() => {
  fuzzySetting = null
  prefs.set.mockClear()
  search.mockReset().mockResolvedValue([{ itemId: 'it1', rank: -1.2 }])
  findById.mockReset().mockResolvedValue(ITEM)
  findByItem.mockReset().mockResolvedValue(ASSETS)
  findByAsset.mockReset().mockResolvedValue({ id: 'e1', assetId: 'as1', textContent: 'el molino' })
  findTranscription.mockReset().mockResolvedValue(null)
  findCollection.mockReset().mockResolvedValue({ id: 'col1', name: 'Navales' })
})

describe('searching', () => {
  it('hydrates each hit into an item someone could cite', async () => {
    const store = makeStore()

    await store.search('molino')

    // A document nothing was read from has no text to quote, so the corpus
    // search never offers it, however well its title matches.
    expect(search).toHaveBeenCalledWith('molino', expect.any(Number), {
      withTextOnly: true,
      fuzzy: true,
    })
    expect(store.snapshot.results).toEqual([
      { itemId: 'it1', title: 'Molinos y molineros', collectionId: 'col1', rank: -1.2 },
    ])
    expect(store.snapshot.searching).toBe(false)
  })

  // Release 1.8.7 findings: results listed titles only, so choosing what to
  // cite meant opening each document.
  it('shows the passage each hit matched, with the words marked', async () => {
    const passage = [
      { text: 'Se paró el ', isMatch: false },
      { text: 'molino', isMatch: true },
      { text: ' del puerto.', isMatch: false },
    ]
    const snippets = vi.fn(async () => new Map([['it1', passage]]))
    const store = new WritingCorpusStore(
      () => fakeStore as never,
      new SearchPreferences(prefs),
      snippets
    )

    await store.search('molino')

    expect(snippets).toHaveBeenCalledWith(['it1'], ['molino'])
    expect(store.snapshot.results[0]?.snippet).toEqual(passage)
  })

  it('marks the variants an approximate hit was found as, and keeps a hit with no passage', async () => {
    search.mockResolvedValue([
      { itemId: 'it1', rank: -1.2, approximate: true, variants: ['molinso'] },
    ])
    const snippets = vi.fn(async () => new Map())
    const store = new WritingCorpusStore(
      () => fakeStore as never,
      new SearchPreferences(prefs),
      snippets
    )

    await store.search('molinos')

    expect(snippets).toHaveBeenCalledWith(['it1'], ['molinos', 'molinso'])
    expect(store.snapshot.results).toHaveLength(1)
    expect(store.snapshot.results[0]?.snippet).toBeUndefined()
  })

  it('carries the words an approximate hit was found as', async () => {
    search.mockResolvedValue([
      { itemId: 'it1', rank: -1.2, approximate: true, variants: ['molinso'] },
    ])
    const store = makeStore()

    await store.search('molinos')

    expect(store.snapshot.results[0]?.foundAs).toEqual(['molinso'])
  })

  it('searches exactly when approximate search was turned off', async () => {
    fuzzySetting = 'off'
    const store = makeStore()

    await store.search('molino')

    expect(search).toHaveBeenCalledWith('molino', expect.any(Number), {
      withTextOnly: true,
      fuzzy: false,
    })
    expect(store.snapshot.fuzzy).toBe(false)
  })

  it('remembers the switch and searches again with it', async () => {
    const store = makeStore()
    await store.search('molino')

    await store.setFuzzy(false)

    expect(prefs.set).toHaveBeenCalledWith('search_fuzzy', 'off')
    expect(search).toHaveBeenLastCalledWith('molino', expect.any(Number), {
      withTextOnly: true,
      fuzzy: false,
    })
    expect(store.snapshot.fuzzy).toBe(false)
  })

  /** A hit whose item is gone is dropped, not rendered as a blank row. */
  it('drops a hit whose item no longer exists', async () => {
    findById.mockResolvedValue(null)
    const store = makeStore()

    await store.search('molino')

    expect(store.snapshot.results).toEqual([])
  })

  it('clears the results for an empty query without asking the index', async () => {
    const store = makeStore()
    await store.search('molino')

    await store.search('   ')

    expect(store.snapshot.results).toEqual([])
    expect(search).toHaveBeenCalledTimes(1)
  })

  /**
   * Typing fast starts several searches. Without a guard the slowest one wins,
   * so the panel ends up showing results for a query the writer has already
   * moved on from.
   */
  it('ignores a slow search that finishes after a newer one', async () => {
    let releaseFirst: (value: unknown) => void = () => {}
    search
      .mockImplementationOnce(
        () =>
          new Promise((resolve) => {
            releaseFirst = resolve
          })
      )
      .mockResolvedValueOnce([{ itemId: 'nuevo', rank: -2 }])
    // Each id hydrates to its own title, so the assertion can actually tell
    // which search produced what. A blanket mock would pass either way.
    findById.mockImplementation(async (id: string) => ({ ...ITEM, id, title: `titulo de ${id}` }))

    const store = makeStore()
    const slow = store.search('molino')
    await store.search('molinero')
    releaseFirst([{ itemId: 'viejo', rank: -9 }])
    await slow

    expect(store.snapshot.results.map((row) => row.title)).toEqual(['titulo de nuevo'])
  })

  /**
   * The debounce gap: a keystroke retires the in-flight search before the
   * next search is even dispatched. Incrementing the token only at dispatch
   * leaves that gap unguarded, so a slow search answering the previous query
   * would commit while the box already shows the next one.
   */
  it('discards a search the query already moved past before dispatch', async () => {
    let releaseSlow: (value: unknown) => void = () => {}
    search.mockImplementationOnce(
      () =>
        new Promise((resolve) => {
          releaseSlow = resolve
        })
    )
    const store = makeStore()
    const slow = store.search('molino')
    // Let the dispatched search reach the index, so releasing below really
    // releases it instead of a not-yet-assigned noop.
    await vi.waitFor(() => expect(search).toHaveBeenCalledTimes(1))

    // The next keystroke lands during the gap: nothing is dispatched yet,
    // but the in-flight search is already answering another query.
    store.invalidateInflightSearch()
    releaseSlow([{ itemId: 'it1', rank: -1.2 }])
    await slow

    expect(store.snapshot.results).toEqual([])

    // The replacement search still goes through afterwards.
    await store.search('molinero')
    expect(store.snapshot.results.map((row) => row.itemId)).toEqual(['it1'])
  })

  it('keeps a cleared search cleared when the retired search lands', async () => {
    let releaseSlow: (value: unknown) => void = () => {}
    search.mockImplementationOnce(
      () =>
        new Promise((resolve) => {
          releaseSlow = resolve
        })
    )
    const store = makeStore()
    const slow = store.search('molino')
    await vi.waitFor(() => expect(search).toHaveBeenCalledTimes(1))

    // Clearing the box retires the in-flight search and empties the panel.
    await store.search('')
    expect(store.snapshot.query).toBe('')
    expect(store.snapshot.results).toEqual([])

    releaseSlow([{ itemId: 'it1', rank: -1.2 }])
    await slow

    expect(store.snapshot.query).toBe('')
    expect(store.snapshot.results).toEqual([])
    expect(store.snapshot.searching).toBe(false)
  })

  /**
   * Unmounting with debounced input still pending drops that dispatch, so a
   * search retired by the gap touch would strand the loading flag forever.
   * Abandoning settles it; the late completion is still discarded.
   */
  it('settles a loading flag stranded by unmount during the invalidated gap', async () => {
    let releaseSlow: (value: unknown) => void = () => {}
    search.mockImplementationOnce(
      () =>
        new Promise((resolve) => {
          releaseSlow = resolve
        })
    )
    const store = makeStore()
    const slow = store.search('molino')
    await vi.waitFor(() => expect(search).toHaveBeenCalledTimes(1))

    // A keystroke during the gap, then the tab unmounts before the debounce.
    store.invalidateInflightSearch()
    store.abandonRetiredSearch()
    expect(store.snapshot.searching).toBe(false)

    releaseSlow([{ itemId: 'it1', rank: -1.2 }])
    await slow

    expect(store.snapshot.searching).toBe(false)
    expect(store.snapshot.results).toEqual([])
  })

  it('leaves a live search alone when nothing was retired', async () => {
    let releaseSlow: (value: unknown) => void = () => {}
    search.mockImplementationOnce(
      () =>
        new Promise((resolve) => {
          releaseSlow = resolve
        })
    )
    const store = makeStore()
    const slow = store.search('molino')
    await vi.waitFor(() => expect(search).toHaveBeenCalledTimes(1))

    // No newer input: the in-flight search still owns the flag.
    store.abandonRetiredSearch()
    expect(store.snapshot.searching).toBe(true)

    releaseSlow([{ itemId: 'it1', rank: -1.2 }])
    await slow

    expect(store.snapshot.results).toHaveLength(1)
    expect(store.snapshot.searching).toBe(false)
  })

  it('reports a failure instead of leaving the panel spinning', async () => {
    search.mockRejectedValue(new Error('fts is not ready'))
    const store = makeStore()

    await store.search('molino')

    expect(store.snapshot.searching).toBe(false)
    expect(store.snapshot.error).toContain('fts is not ready')
  })
})

describe('opening an item', () => {
  it('lists its pages in order, because a page is what gets cited', async () => {
    const store = makeStore()

    await store.openItem('it1')

    expect(store.snapshot.openItem?.itemId).toBe('it1')
    expect(store.snapshot.pages.map((page) => page.assetId)).toEqual(['as1', 'as2'])
    expect(store.snapshot.pages.map((page) => page.pageNumber)).toEqual([1, 2])
  })

  it('names its collection, which the citation keeps for the list of sources', async () => {
    const store = makeStore()

    await store.openItem('it1')

    expect(findCollection).toHaveBeenCalledWith('col1')
    expect(store.snapshot.openItem?.collectionName).toBe('Navales')
  })

  it('opens an item whose collection cannot be read, without its name', async () => {
    findCollection.mockRejectedValue(new Error('gone'))
    const store = makeStore()

    await store.openItem('it1')

    expect(store.snapshot.error).toBeNull()
    expect(store.snapshot.openItem?.collectionName).toBeNull()
  })

  it('reads the extracted text of a page, which is what a citation quotes', async () => {
    const store = makeStore()
    await store.openItem('it1')

    await store.openPage('as1')

    expect(findByAsset).toHaveBeenCalledWith('as1')
    expect(store.snapshot.pageText).toBe('el molino')
  })

  it('says an OCR page is OCR, so the panel renders it, and where its file is', async () => {
    const store = makeStore()
    await store.openItem('it1')

    await store.openPage('as1')

    expect(store.snapshot.pageTextKind).toBe('extraction')
    expect(store.snapshot.pages[0]?.path).toBe('/a/1.png')
  })

  it('says a transcription is one, so the panel shows it as it is', async () => {
    findByAsset.mockResolvedValue(null)
    findTranscription.mockResolvedValue({ id: 't1', assetId: 'as1', textContent: 'Hablante 1' })
    const store = makeStore()
    await store.openItem('it1')

    await store.openPage('as1')

    expect(store.snapshot.pageTextKind).toBe('transcription')
  })

  it('reads the transcription of an audio, which the search already found words in', async () => {
    findByAsset.mockResolvedValue(null)
    findTranscription.mockResolvedValue({ id: 't1', assetId: 'as1', textContent: 'Crosito' })
    const store = makeStore()
    await store.openItem('it1')

    await store.openPage('as1')

    expect(store.snapshot.pageText).toBe('Crosito')
  })

  /** A page with no extraction is not an error; there is simply nothing to quote. */
  it('says nothing rather than failing when a page has no text', async () => {
    findByAsset.mockResolvedValue(null)
    const store = makeStore()
    await store.openItem('it1')

    await store.openPage('as1')

    expect(store.snapshot.pageText).toBe('')
    expect(store.snapshot.error).toBeNull()
  })

  it('marks the searched words and the variants the document was found as', async () => {
    search.mockResolvedValue([
      { itemId: 'it1', rank: -1.2, approximate: true, variants: ['crocitto'] },
    ])
    const store = makeStore()
    await store.search('Crosito ORTIZ-de')

    await store.openItem('it1')

    expect(store.snapshot.highlight).toEqual(['crosito', 'ortiz', 'de', 'crocitto'])
  })

  it('forgets what it marked once the item is closed', async () => {
    const store = makeStore()
    await store.search('molino')
    await store.openItem('it1')

    store.closeItem()

    expect(store.snapshot.highlight).toEqual([])
  })

  it('opens the only page straight away, named by its file', async () => {
    findByItem.mockResolvedValue([
      {
        id: 'as1',
        itemId: 'it1',
        pageNumber: null,
        type: 'image',
        path: 'C:\\fondo\\entrevista.jpg',
      },
    ])
    const store = makeStore()

    await store.openItem('it1')

    expect(store.snapshot.pages.map((page) => page.name)).toEqual(['entrevista.jpg'])
    expect(store.snapshot.openPageId).toBe('as1')
    expect(store.snapshot.pageText).toBe('el molino')
  })

  it('names a file as it was imported, without the storage prefix', async () => {
    findByItem.mockResolvedValue([
      {
        id: 'as1',
        itemId: 'it1',
        pageNumber: null,
        type: 'image',
        path: 'assets/c/i/28f65675-5390-4570-9569-23d093d2e316_Solicitada Crocitto_v2.JPG',
      },
    ])
    const store = makeStore()

    await store.openItem('it1')

    expect(store.snapshot.pages[0]?.name).toBe('Solicitada Crocitto_v2.JPG')
  })

  it('leaves out the container a split PDF came from', async () => {
    findByItem.mockResolvedValue([
      { id: 'pdf', itemId: 'it1', pageNumber: null, type: 'pdf', path: '/a/acta.pdf' },
      {
        id: 'p1',
        itemId: 'it1',
        pageNumber: 1,
        type: 'pdf',
        path: '/a/acta-1.png',
        parentAssetId: 'pdf',
      },
      {
        id: 'p2',
        itemId: 'it1',
        pageNumber: 2,
        type: 'pdf',
        path: '/a/acta-2.png',
        parentAssetId: 'pdf',
      },
    ])
    const store = makeStore()

    await store.openItem('it1')

    expect(store.snapshot.pages.map((page) => page.assetId)).toEqual(['p1', 'p2'])
    expect(store.snapshot.openPageId).toBeNull()
  })

  it('closes back to the results', async () => {
    const store = makeStore()
    await store.search('molino')
    await store.openItem('it1')

    store.closeItem()

    expect(store.snapshot.openItem).toBeNull()
    expect(store.snapshot.pages).toEqual([])
    expect(store.snapshot.results).toHaveLength(1)
  })
})

describe('naming a page', () => {
  const t = (key: string, params?: Record<string, string>) =>
    params ? `${key}(${Object.values(params).join(',')})` : key

  it('numbers a page that has a number', () => {
    expect(
      corpusPageLabel({ assetId: 'a', path: '', pageNumber: 3, type: 'pdf', name: 'acta.pdf' }, t)
    ).toBe('writing.corpusPage(3)')
  })

  it('names a page without a number by its file, audio or image alike', () => {
    expect(
      corpusPageLabel(
        { assetId: 'a', path: '', pageNumber: null, type: 'audio', name: 'entrevista.mp3' },
        t
      )
    ).toBe('entrevista.mp3')
    expect(
      corpusPageLabel(
        { assetId: 'a', path: '', pageNumber: null, type: 'image', name: 'DSC02373.jpg' },
        t
      )
    ).toBe('DSC02373.jpg')
  })

  it('still says so when there is not even a file name', () => {
    expect(
      corpusPageLabel({ assetId: 'a', path: '', pageNumber: null, type: 'image', name: '' }, t)
    ).toBe('writing.corpusPageUnnumbered')
  })
})
