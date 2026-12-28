/**
 * Reads of the archive that several loaders make while the Alias tab opens (T2
 * of `odd/tasks/organization-initials.md`, S2). Nothing is shared by itself:
 * whoever starts a load creates its reads and hands them to each loader, and a
 * loader that gets none reads the archive. Only the first load may share them;
 * a check before a write never does.
 */
import type { DistinctEntityValue } from '@entropia/store'
import { getStore } from './db'

/** Distinct values of these stored types. The array may be shared: do not change it. */
export type DistinctReader = (types: readonly string[]) => Promise<DistinctEntityValue[]>

/** Always a new read. */
export const readDistinctValues: DistinctReader = (types) =>
  getStore().entities.listDistinctValues({ types: [...types] }, 'alias')

/** Reads once for every caller; a failed read is forgotten, so the next caller tries again. */
export function shareRead<T>(read: () => Promise<T>): () => Promise<T> {
  let shared: Promise<T> | null = null
  return () => {
    shared ??= read().catch((failure: unknown) => {
      shared = null
      throw failure
    })
    return shared
  }
}

/** A reader for one load: it reads each set of types once, in whatever order they come. */
export function shareDistinctReads(): DistinctReader {
  const reads = new Map<string, () => Promise<DistinctEntityValue[]>>()
  return (types) => {
    const key = JSON.stringify([...types].sort())
    let read = reads.get(key)
    if (!read) {
      read = shareRead(() => readDistinctValues(types))
      reads.set(key, read)
    }
    return read()
  }
}
