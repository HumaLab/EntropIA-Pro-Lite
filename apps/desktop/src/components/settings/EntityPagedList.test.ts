import { fireEvent, render, screen } from '@testing-library/svelte'
import { createRawSnippet } from 'svelte'
import { toStore } from 'svelte/store'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { locale } from '$lib/i18n'
import EntityPagedList from './EntityPagedList.svelte'

interface Row {
  name: string
  marked: boolean
}

/** Stands in for the consumer's own list, fed with the page it is given. */
const children = createRawSnippet<[Row[]]>((page) => ({
  render: () => '<ul data-testid="page"></ul>',
  setup: (node) =>
    toStore(page).subscribe((rows) => {
      node.replaceChildren(
        ...rows.map(({ name }) => {
          const item = document.createElement('li')
          item.textContent = name
          return item
        })
      )
    }),
}))

/** `Row 1`… in order; every third one is marked. */
const rows = (count: number): Row[] =>
  Array.from({ length: count }, (_, i) => ({ name: `Row ${i + 1}`, marked: i % 3 === 0 }))

type Kind = 'aliases' | 'suggestions' | 'exclusions'

function open(items: Row[], kind: Kind = 'aliases') {
  return render(EntityPagedList<Row>, {
    kind,
    items,
    text: (row: Row) => row.name,
    flagged: (row: Row) => row.marked,
    children,
  })
}

const shown = () => screen.queryAllByRole('listitem').map((item) => item.textContent)
const search = (query: string) =>
  fireEvent.input(screen.getByRole('searchbox'), { target: { value: query } })
const click = (name: string | RegExp) => fireEvent.click(screen.getByRole('button', { name }))
async function filter(option: string): Promise<void> {
  await click(/^Filter /)
  await fireEvent.click(screen.getByRole('menuitemradio', { name: option }))
}

beforeEach(() => locale.set('en'))

describe('EntityPagedList', () => {
  it('shows ten records per page and walks through them', async () => {
    open(rows(21))
    expect(shown()).toHaveLength(10)
    expect(screen.getByRole('status')).toHaveTextContent('1–10 of 21')
    expect(screen.getByRole('button', { name: /^Previous page/ })).toBeDisabled()

    await click(/^Next page/)
    expect(shown()[0]).toBe('Row 11')
    await click(/^Next page/)
    expect(shown()).toEqual(['Row 21'])
    expect(screen.getByRole('status')).toHaveTextContent('21–21 of 21')
    expect(screen.getByRole('button', { name: /^Next page/ })).toBeDisabled()

    await click(/^Previous page/)
    expect(shown()[0]).toBe('Row 11')
  })

  it('needs no pager for ten records', () => {
    open(rows(10))
    expect(shown()).toHaveLength(10)
    expect(screen.queryByRole('navigation')).not.toBeInTheDocument()
  })

  it('searches without accents or case, from the first page', async () => {
    open([...rows(20), { name: 'José PÉREZ', marked: false }])
    await click(/^Next page/)
    await search('jose perez')
    expect(shown()).toEqual(['José PÉREZ'])
    await search('')
    expect(shown()[0]).toBe('Row 1')
  })

  it('reads search text once per list, only when searching, and replaces it on reload', async () => {
    const text = vi.fn((row: Row) => row.name)
    const { rerender } = render(EntityPagedList<Row>, {
      kind: 'aliases',
      items: [{ name: 'José PÉREZ', marked: false }],
      text,
      flagged: (row: Row) => row.marked,
      children,
    })
    expect(text).not.toHaveBeenCalled()
    await search(' jose ')
    await search('  JOSÉ pe  ')
    expect(shown()).toEqual(['José PÉREZ'])
    await search('jose ez')
    expect(shown()).toEqual([])
    expect(text).toHaveBeenCalledTimes(1)

    await rerender({ items: [{ name: 'José Ezequiel', marked: false }] })
    expect(shown()).toEqual(['José Ezequiel'])
    expect(text).toHaveBeenCalledTimes(2)
  })

  it('filters by the mark, from the first page, together with the search', async () => {
    open(rows(33))
    await click(/^Next page/)
    await filter('With a reference name')
    expect(shown()).toHaveLength(10)
    expect(shown()[0]).toBe('Row 1')
    expect(screen.getByRole('status')).toHaveTextContent('1–10 of 11')
    await filter('Without a reference name')
    expect(shown()[0]).toBe('Row 2')
    await search('row 33')
    expect(shown()).toEqual(['Row 33'])
    await filter('All')
    expect(shown()).toEqual(['Row 33'])
  })

  it('stays on a page that exists when records go away', async () => {
    const view = open(rows(21))
    await click(/^Next page/)
    await click(/^Next page/)
    await view.rerender({ items: rows(20) })
    expect(shown()[0]).toBe('Row 11')
    await click(/^Previous page/)
    expect(shown()[0]).toBe('Row 1')
  })

  it('says when nothing matches, and recovers by clearing the search', async () => {
    open(rows(3))
    await search('nobody')
    expect(shown()).toEqual([])
    expect(screen.queryByTestId('page')).not.toBeInTheDocument()
    expect(screen.getByRole('status')).toHaveTextContent('No records match the search or filter.')
    await click(/^Clear search/)
    expect(shown()).toHaveLength(3)
  })

  it('names its controls apart when the three lists share the screen', () => {
    for (const kind of ['aliases', 'suggestions', 'exclusions'] as const) open(rows(11), kind)
    const controls = [
      ...screen.getAllByRole('searchbox'),
      ...screen.getAllByRole('button'),
      ...screen.getAllByRole('textbox'),
      ...screen.getAllByRole('navigation'),
    ].map((control) => control.getAttribute('aria-label'))
    expect(controls).toHaveLength(18)
    expect(controls).not.toContain(null)
    expect(new Set(controls).size).toBe(controls.length)
  })

  it.each(['es', 'en', 'pt', 'fr'] as const)('has every text in %s', async (language) => {
    locale.set(language)
    for (const kind of ['aliases', 'suggestions', 'exclusions'] as const) {
      const view = open(rows(11), kind)
      await fireEvent.click(view.container.querySelector('[aria-haspopup="menu"]')!)
      expect(screen.getAllByRole('menuitemradio')).toHaveLength(3)
      expect(document.body.innerHTML).not.toMatch(/entityAliases\.|entityAuthorities\./)
      await search('nobody')
      expect(document.body.innerHTML).not.toMatch(/entityAliases\.|entityAuthorities\./)
      view.unmount()
    }
  })

  it('goes back to the first page when the reset key changes, keeping search and filter', async () => {
    const { rerender } = open(rows(90))
    await rerender({ resetKey: 'a' })
    await search('row')
    await filter('Without a reference name')
    await click(/^Next page/)
    expect(screen.getByRole('status')).toHaveTextContent('11–20 of 60')

    // New records or the same key leave the page alone.
    await rerender({ items: rows(60), resetKey: 'a' })
    expect(screen.getByRole('status')).toHaveTextContent('11–20 of 40')

    await rerender({ resetKey: 'b' })
    expect(screen.getByRole('status')).toHaveTextContent('1–10 of 40')
    expect(screen.getByRole('searchbox')).toHaveValue('row')
    expect(screen.getByRole('button', { name: /^Filter / })).toHaveAccessibleName(
      /: Without a reference name$/
    )
    await click(/^Next page/)
    expect(screen.getByRole('status')).toHaveTextContent('11–20 of 40')
  })
})
