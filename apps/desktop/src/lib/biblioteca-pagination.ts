import type { BibliographyWorkRow } from './bibliography-library'

/**
 * Biblioteca progressive loading (ENT-003): the browse list grows block by
 * block from the catalog instead of paging behind a button, the way the
 * image collections do. The backend stays offset-based (`offset`/`limit`
 * with a `total`), unlike the collections' keyset cursor, so this module
 * holds the Biblioteca's own append rules: fresh rows go after the loaded
 * ones, rows already on screen are dropped, and a block is only requested
 * while the loaded rows are below the scope total. Guards against
 * concurrent requests and resets on scope changes live in the view, next
 * to the `$state` they protect.
 */

/** Rows per block, the same size the «Cargar más» button used to fetch. */
export const BIBLIOTECA_PAGE_SIZE = 50

/**
 * How far ahead of the list end the next block is requested. The sentinel
 * observer uses it as its `rootMargin`, so a fast scroll usually finds the
 * next block already on screen — the anticipation the collections get from
 * their prefetch rows.
 */
export const BIBLIOTECA_SENTINEL_ROOT_MARGIN = '600px 0px'

/**
 * The row shape the append rules need. `BibliographyWorkRow` carries the
 * catalog payload beside it; only the stable id matters here.
 */
export type BibliographyWorkRowLike = Pick<
  BibliographyWorkRow,
  'itemId' | 'itemKey' | 'libraryRowId' | 'title' | 'authors' | 'year' | 'libraryName'
>

/**
 * Appends one offset block after the loaded rows, dropping any row already
 * on screen. A sync (or a reordered scope) can legitimately hand back a row
 * the client already has; rendering it twice would be the visible bug, so
 * the stable `itemId` wins over the block order.
 */
export function appendBibliotecaWorks<T extends BibliographyWorkRowLike>(
  current: T[],
  incoming: T[]
): T[] {
  if (incoming.length === 0) return current
  const seen = new Set(current.map((work) => work.itemId))
  const fresh = incoming.filter((work) => !seen.has(work.itemId))
  if (fresh.length === 0) return current
  return [...current, ...fresh]
}

/**
 * Whether another block may exist. The total comes from the same catalog
 * read as the rows, so a Zotero sync that grows the scope reopens the list
 * and one that shrinks it ends it — the view never counts on its own.
 */
export function hasMoreBibliotecaWorks(loaded: number, total: number): boolean {
  return loaded < total
}
