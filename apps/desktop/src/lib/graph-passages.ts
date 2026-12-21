import { invoke } from '@tauri-apps/api/core'
import type { TripleRepo } from '@entropia/store'
import { analysisSlot } from './analysis-cache'
import { getStore } from './db'

type PassageRows = Awaited<ReturnType<TripleRepo['findGraphPassages']>>
const snapshots = analysisSlot<{ revision: string; rows: PassageRows }>()

/** The preview never authorizes navigation. Revalidate the complete projection on every read. */
export async function readGraphPassages(collectionId: string): Promise<PassageRows> {
  const previous = snapshots.get(collectionId)
  let payload: ArrayBuffer
  try {
    payload = await invoke<ArrayBuffer>('db_graph_passages', {
      collectionId,
      known: previous?.revision ?? null,
    })
  } catch (error) {
    // An aggregate can exceed SQLite's single-value limit even when each row fits.
    if (String(error) !== 'string or blob too big') throw error
    return getStore().triples.findGraphPassages(collectionId)
  }

  const { revision, rows }: { revision: string; rows?: PassageRows } = JSON.parse(
    new TextDecoder('utf-8', { fatal: true }).decode(payload)
  )
  if (rows === undefined && previous && previous.revision === revision) return previous.rows
  if (
    !rows || typeof revision !== 'string' || !/^[a-f0-9]{64}$/.test(revision) ||
    !Array.isArray(rows.items) || !Array.isArray(rows.triples) || !Array.isArray(rows.entities)
  ) {
    throw new Error('Unverified graph snapshot')
  }

  // Charge decoded strings and row objects to the shared analysis LRU.
  const count = rows.items.length + rows.triples.length + rows.entities.length
  snapshots.set(collectionId, { revision, rows }, 2 * payload.byteLength + 192 * count)
  return rows
}
