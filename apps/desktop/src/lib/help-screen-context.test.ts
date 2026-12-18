import { describe, expect, it } from 'vitest'
import { captureScreenContext } from './help-screen-context'

describe('captureScreenContext', () => {
  it('captures metadata only for an open item view without private text', () => {
    const ctx = captureScreenContext(
      {
        name: 'item',
        collectionId: 'col_alfa',
        collectionName: 'Alfa',
        itemId: 'ite_1',
        itemTitle: 'Acta 1948',
        assetId: 'ast_2',
        pageNumber: 3,
      },
      42
    )
    expect(ctx).toEqual({
      view: 'item',
      collectionId: 'col_alfa',
      collectionName: 'Alfa',
      itemId: 'ite_1',
      itemTitle: 'Acta 1948',
      assetId: 'ast_2',
      pageNumber: 3,
      selectionLength: 42,
    })
  })

  it('captures collection metadata and omits zero selection length', () => {
    const ctx = captureScreenContext(
      { name: 'collection', id: 'col_beta', collectionName: 'Beta' },
      0
    )
    expect(ctx).toEqual({
      view: 'collection',
      collectionId: 'col_beta',
      collectionName: 'Beta',
    })
  })

  it('captures root view name cleanly', () => {
    expect(captureScreenContext({ name: 'research' }, 0)).toEqual({ view: 'research' })
  })
})
