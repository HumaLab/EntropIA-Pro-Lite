import { afterEach, describe, expect, it, vi } from 'vitest'
import {
  FtsSearchController,
  getFtsTerms,
  getHighlightTerms,
  splitHighlightedSegments,
} from './item-view-search'

describe('item view search helpers', () => {
  afterEach(() => {
    vi.useRealTimers()
  })

  it('extracts unique lower-case FTS terms while removing operators and punctuation', () => {
    expect(getFtsTerms('Acta AND (OCR) NOT pdf:* acta')).toEqual(['acta', 'ocr', 'pdf'])
  })

  it('splits hyphenated names into the words the index holds', () => {
    expect(getFtsTerms('OTIZ-DE-ZARATE')).toEqual(['otiz', 'de', 'zarate'])
  })

  it('marks the words looked for, not the empty ones between them', () => {
    expect(getHighlightTerms('huelga de los obreros')).toEqual(['huelga', 'obreros'])
    // Nothing else to mark: the query is taken as typed.
    expect(getHighlightTerms('de la')).toEqual(['de', 'la'])
    expect(
      splitHighlightedSegments('la huelga de 1921', 'huelga de').filter((part) => part.isMatch)
    ).toEqual([{ text: 'huelga', isMatch: true }])
  })

  it('returns a single non-match segment for empty queries or empty text', () => {
    expect(splitHighlightedSegments('Acta secreta', '')).toEqual([
      { text: 'Acta secreta', isMatch: false },
    ])
    expect(splitHighlightedSegments('', 'acta')).toEqual([{ text: '', isMatch: false }])
  })

  it('splits text into highlighted and non-highlighted segments case-insensitively', () => {
    expect(splitHighlightedSegments('Acta secreta de archivo', 'secreta archivo')).toEqual([
      { text: 'Acta ', isMatch: false },
      { text: 'secreta', isMatch: true },
      { text: ' de ', isMatch: false },
      { text: 'archivo', isMatch: true },
    ])
  })

  it('prefers longer terms before shorter overlapping terms', () => {
    expect(splitHighlightedSegments('metadata meta', 'meta metadata')).toEqual([
      { text: 'metadata', isMatch: true },
      { text: ' ', isMatch: false },
      { text: 'meta', isMatch: true },
    ])
  })

  it('debounces FTS input and searches only the latest query', () => {
    vi.useFakeTimers()
    let query = ''
    const search = vi.fn()
    const reset = vi.fn()
    const controller = new FtsSearchController({
      getQuery: () => query,
      setQuery: (value) => {
        query = value
      },
      reset,
      search,
    })

    controller.handleInput('ca')
    vi.advanceTimersByTime(200)
    controller.handleInput('cabildo')
    vi.advanceTimersByTime(249)

    expect(search).not.toHaveBeenCalled()

    vi.advanceTimersByTime(1)

    expect(search).toHaveBeenCalledTimes(1)
    expect(search).toHaveBeenCalledWith('cabildo')
    expect(reset).not.toHaveBeenCalled()
  })

  it('runs an immediate FTS search on Enter and cancels the pending debounce', () => {
    vi.useFakeTimers()
    let query = ''
    const search = vi.fn()
    const preventDefault = vi.fn()
    const controller = new FtsSearchController({
      getQuery: () => query,
      setQuery: (value) => {
        query = value
      },
      reset: vi.fn(),
      search,
    })

    controller.handleInput('cabildo')
    controller.handleKeydown({ key: 'Enter', preventDefault })
    vi.advanceTimersByTime(250)

    expect(preventDefault).toHaveBeenCalledTimes(1)
    expect(search).toHaveBeenCalledTimes(1)
    expect(search).toHaveBeenCalledWith('cabildo')
  })

  // E2E 5090 finding: a caller whose query lives in a store (the Escritura
  // corpus and notes tabs) only sees it change once a search runs; an Enter
  // inside the debounce must search the pending input, not that stale value.
  it('searches the pending input on Enter even when the caller keeps no query', () => {
    vi.useFakeTimers()
    const search = vi.fn()
    const controller = new FtsSearchController({
      getQuery: () => 'fileteros',
      setQuery: () => {},
      reset: vi.fn(),
      search,
    })

    controller.handleInput('gobernador CGT')
    controller.handleKeydown({ key: 'Enter', preventDefault: vi.fn() })
    vi.advanceTimersByTime(250)

    expect(search).toHaveBeenCalledTimes(1)
    expect(search).toHaveBeenCalledWith('gobernador CGT')
  })

  it('clears a pending FTS query without starting an empty search', () => {
    vi.useFakeTimers()
    let query = ''
    const setQuery = vi.fn((value: string) => {
      query = value
    })
    const reset = vi.fn()
    const search = vi.fn()
    const controller = new FtsSearchController({
      getQuery: () => query,
      setQuery,
      reset,
      search,
    })

    controller.handleInput('alpha')
    controller.handleInput('')
    vi.advanceTimersByTime(250)

    expect(setQuery).toHaveBeenLastCalledWith('')
    expect(reset).toHaveBeenCalledOnce()
    expect(search).not.toHaveBeenCalled()
  })

  it('resets blank input and Escape while cancelling pending searches', () => {
    vi.useFakeTimers()
    let query = ''
    const search = vi.fn()
    const reset = vi.fn()
    const preventDefault = vi.fn()
    const controller = new FtsSearchController({
      getQuery: () => query,
      setQuery: (value) => {
        query = value
      },
      reset,
      search,
    })

    controller.handleInput('cabildo')
    controller.handleInput('   ')
    vi.advanceTimersByTime(250)

    expect(query).toBe('   ')
    expect(reset).toHaveBeenCalledTimes(1)
    expect(search).not.toHaveBeenCalled()

    controller.handleInput('acta')
    controller.handleKeydown({ key: 'Escape', preventDefault })
    vi.advanceTimersByTime(250)

    expect(preventDefault).toHaveBeenCalledTimes(1)
    expect(query).toBe('')
    expect(reset).toHaveBeenCalledTimes(2)
    expect(search).not.toHaveBeenCalled()
  })

  it('cancels pending FTS search cleanup', () => {
    vi.useFakeTimers()
    const search = vi.fn()
    const controller = new FtsSearchController({
      getQuery: () => 'cabildo',
      setQuery: vi.fn(),
      reset: vi.fn(),
      search,
    })

    controller.handleInput('cabildo')
    controller.cancel()
    vi.advanceTimersByTime(250)

    expect(search).not.toHaveBeenCalled()
  })
})
