import type { Collection, Item } from '@entropia/store'
import { getStore } from './db'

/**
 * The corpus leg of global search, shared by TopBar and the command
 * palette (F03). Same command (`items.searchGlobal`), same stale-response
 * discipline: the caller passes `isCurrent`, which it flips when a newer
 * query starts, and a `null` answer means "a newer query already won — drop
 * this, never render it". Errors propagate to the caller, which owns its own
 * error copy.
 */

// How many bibliography works the dropdown offers. The corpus keeps its own
// 20: the two groups are separate lists with unrelated score scales.
export const BIBLIOGRAPHY_LIMIT = 5
export interface CatalogDocumentHit {
  item: Item
  collection: Collection
}

export async function searchCatalogDocuments(
  query: string,
  limit: number,
  isCurrent: () => boolean
): Promise<CatalogDocumentHit[] | null> {
  const store = getStore()
  const matchedItems = await store.items.searchGlobal(query, limit)
  if (!isCurrent()) return null

  const results: CatalogDocumentHit[] = []

  // Cache collections to avoid repeated lookups
  const collectionCache = new Map<string, Collection>()
  for (const item of matchedItems) {
    let collection = collectionCache.get(item.collectionId)
    if (!collection) {
      const found = await store.collections.findById(item.collectionId)
      if (!isCurrent()) return null
      if (!found) continue
      collection = found
      collectionCache.set(item.collectionId, collection)
    }
    results.push({ item, collection })
  }

  return results
}
