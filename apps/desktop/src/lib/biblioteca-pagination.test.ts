import { describe, expect, it } from 'vitest'
import {
  BIBLIOTECA_PAGE_SIZE,
  appendBibliotecaWorks,
  hasMoreBibliotecaWorks,
  type BibliographyWorkRowLike,
} from './biblioteca-pagination'

function row(itemId: string): BibliographyWorkRowLike {
  return {
    itemId,
    itemKey: `key-${itemId}`,
    libraryRowId: 'lib-row-1',
    title: `Title ${itemId}`,
    authors: 'Bloch',
    year: 1949,
    libraryName: 'Mi biblioteca',
  }
}

describe('biblioteca-pagination', () => {
  it('uses one fixed block size', () => {
    expect(BIBLIOTECA_PAGE_SIZE).toBe(50)
  })

  it('appends a fresh block after the loaded rows', () => {
    const next = appendBibliotecaWorks([row('a')], [row('b'), row('c')])

    expect(next.map((work) => work.itemId)).toEqual(['a', 'b', 'c'])
  })

  it('drops rows already on screen instead of rendering them twice', () => {
    const next = appendBibliotecaWorks([row('a'), row('b')], [row('b'), row('c')])

    expect(next.map((work) => work.itemId)).toEqual(['a', 'b', 'c'])
  })

  it('keeps the current rows when the block brings nothing new', () => {
    const current = [row('a')]
    const next = appendBibliotecaWorks(current, [row('a')])

    expect(next).toBe(current)
  })

  it('reports more blocks while the loaded rows are below the total', () => {
    expect(hasMoreBibliotecaWorks(50, 120)).toBe(true)
    expect(hasMoreBibliotecaWorks(120, 120)).toBe(false)
    expect(hasMoreBibliotecaWorks(130, 120)).toBe(false)
  })
})
