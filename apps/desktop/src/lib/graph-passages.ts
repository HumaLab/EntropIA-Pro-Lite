import { invoke } from '@tauri-apps/api/core'
import type { TripleRepo } from '@entropia/store'
import { analysisSlot } from './analysis-cache'
import { getStore } from './db'

type PassageRows = Awaited<ReturnType<TripleRepo['findGraphPassages']>>
type Snapshot = { revision: string; rows: PassageRows }
const snapshots = analysisSlot<Snapshot | { raw: ArrayBuffer }>()
const pending = new Map<string, Promise<void>>()

/** Overlap the cold read with OCR. Leave decoding and validation to the actual graph tab. */
export function prefetchGraphPassages(collectionId: string) {
  const inflight = pending.get(collectionId)
  if (inflight || snapshots.get(collectionId)) return inflight
  const request = invoke<ArrayBuffer>('db_graph_passages', { collectionId, known: null })
    .then((raw) => {
      if (raw && !snapshots.get(collectionId)) {
        snapshots.setIfFits(collectionId, { raw }, raw.byteLength)
      }
    })
    // Only a real read should pay for the individual-row fallback or report errors.
    .catch(() => undefined)
    .finally(() => pending.delete(collectionId))
  pending.set(collectionId, request)
  return request
}

/** Passages read before, decoded or not. They still need the confirmation of `readGraphPassages`. */
export function hasGraphPassages(collectionId: string): boolean {
  return snapshots.get(collectionId) !== undefined
}

function decode(payload: ArrayBuffer, previous?: Snapshot): Snapshot {
  const { revision, rows }: { revision: string; rows?: PassageRows } = JSON.parse(
    new TextDecoder('utf-8', { fatal: true }).decode(payload)
  )
  if (rows === undefined && previous && previous.revision === revision) return previous
  if (
    !rows ||
    typeof revision !== 'string' ||
    !/^[a-f0-9]{64}$/.test(revision) ||
    !Array.isArray(rows.items) ||
    !Array.isArray(rows.triples) ||
    !Array.isArray(rows.entities)
  ) {
    throw new Error('Unverified graph snapshot')
  }
  return { revision, rows }
}

/** Even an in-flight prefetch may predate an edit. Confirm it after the tab opens. */
export async function readGraphPassages(collectionId: string): Promise<PassageRows> {
  const inflight = pending.get(collectionId)
  if (inflight) await inflight
  const cached = snapshots.get(collectionId)
  let previous: Snapshot | undefined
  if (cached && 'raw' in cached) {
    try {
      previous = decode(cached.raw)
    } catch {
      // An unusable speculative reply is a cache miss, not a graph failure.
      previous = undefined
    }
  } else {
    previous = cached
  }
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

  const snapshot = decode(payload, previous)
  if (snapshot === cached) return snapshot.rows

  // Charge the original full payload, not the small confirmation response.
  const bytes =
    snapshot === previous && cached && 'raw' in cached ? cached.raw.byteLength : payload.byteLength
  const { rows } = snapshot
  const count = rows.items.length + rows.triples.length + rows.entities.length
  snapshots.set(collectionId, snapshot, 2 * bytes + 192 * count)
  return rows
}
