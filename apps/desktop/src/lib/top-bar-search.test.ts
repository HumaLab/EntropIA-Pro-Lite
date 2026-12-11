import { describe, expect, it, vi, beforeEach } from 'vitest'
import { searchCatalogDocuments } from './top-bar-search'

const storeRef = vi.hoisted(() => ({
  current: {
    items: { searchGlobal: vi.fn() },
    collections: { findById: vi.fn() },
  },
}))

vi.mock('$lib/db', () => ({
  getStore: () => storeRef.current,
}))

function collection(id: string, name: string) {
  return { id, name }
}

describe('searchCatalogDocuments', () => {
  beforeEach(() => {
    storeRef.current.items.searchGlobal.mockReset()
    storeRef.current.collections.findById.mockReset()
  })

  it('returns items with their collections', async () => {
    storeRef.current.items.searchGlobal.mockResolvedValue([
      { id: 'item-1', collectionId: 'col-1', title: 'Acta' },
    ])
    storeRef.current.collections.findById.mockResolvedValue(collection('col-1', 'Colección A'))
    const hits = await searchCatalogDocuments('acta', 20, () => true)
    expect(storeRef.current.items.searchGlobal).toHaveBeenCalledWith('acta', 20)
    expect(hits).toEqual([
      {
        item: { id: 'item-1', collectionId: 'col-1', title: 'Acta' },
        collection: collection('col-1', 'Colección A'),
      },
    ])
  })

  it('looks each collection up once', async () => {
    storeRef.current.items.searchGlobal.mockResolvedValue([
      { id: 'item-1', collectionId: 'col-1', title: 'Uno' },
      { id: 'item-2', collectionId: 'col-1', title: 'Dos' },
    ])
    storeRef.current.collections.findById.mockResolvedValue(collection('col-1', 'Colección A'))
    await searchCatalogDocuments('o', 20, () => true)
    expect(storeRef.current.collections.findById).toHaveBeenCalledTimes(1)
  })

  it('skips items whose collection is gone', async () => {
    storeRef.current.items.searchGlobal.mockResolvedValue([
      { id: 'item-1', collectionId: 'missing', title: 'Huérfano' },
    ])
    storeRef.current.collections.findById.mockResolvedValue(null)
    const hits = await searchCatalogDocuments('huerfano', 20, () => true)
    expect(hits).toEqual([])
  })

  it('returns null when the request went stale mid-flight', async () => {
    storeRef.current.items.searchGlobal.mockResolvedValue([
      { id: 'item-1', collectionId: 'col-1', title: 'Uno' },
    ])
    let calls = 0
    storeRef.current.collections.findById.mockImplementation(async () => {
      calls += 1
      return collection('col-1', 'Colección A')
    })
    const hits = await searchCatalogDocuments('o', 20, () => calls === 0)
    expect(hits).toBeNull()
  })

  it('returns null when the answer arrives after a newer query', async () => {
    storeRef.current.items.searchGlobal.mockResolvedValue([])
    const hits = await searchCatalogDocuments('o', 20, () => false)
    expect(hits).toBeNull()
  })
})
