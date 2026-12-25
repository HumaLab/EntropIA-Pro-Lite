import type { EntityAlias } from '@entropia/store'
import { getStore } from './db'

// Only the last opened analysis: the list is short and serves one early drawing.
let latest: { collectionId: string; read: Promise<EntityAlias[] | null> } | undefined

/**
 * Reads the alias list before the long passages read takes the shared
 * connection. Resolves when the read is over, failed or not; the caller waits
 * for it because the store sends its query later than a direct `invoke`.
 */
export async function prefetchGraphAliases(collectionId: string): Promise<void> {
  const read = (async () => getStore().entityAliases.list())().catch(() => null)
  latest = { collectionId, read }
  await read
}

/**
 * The early list, once: a later drawing must not reuse an old one. It may be
 * outdated, so it only serves a drawing that the live list still confirms.
 */
export function takeGraphAliases(collectionId: string): Promise<EntityAlias[] | null> | undefined {
  if (latest?.collectionId !== collectionId) return
  const { read } = latest
  latest = undefined
  return read
}
