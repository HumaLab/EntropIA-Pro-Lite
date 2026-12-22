import { invoke } from '@tauri-apps/api/core'
import type { RelationTriple } from './relation-graph'

/**
 * Endpoints of every relation, in the order of `readGraphPassages`. Enough to
 * draw early; it carries no revision or evidence, so it never confirms a graph.
 */
export async function readGraphTopology(collectionId: string): Promise<RelationTriple[]> {
  const payload = await invoke<ArrayBuffer>('db_graph_topology', { collectionId })
  const rows: unknown = JSON.parse(new TextDecoder('utf-8', { fatal: true }).decode(payload))
  if (
    !Array.isArray(rows) ||
    !rows.every(
      (row) =>
        Array.isArray(row) && row.length === 3 && row.every((part) => typeof part === 'string')
    )
  ) {
    throw new Error('Unexpected graph topology')
  }
  return (rows as [string, string, string][]).map(([subject, predicate, object]) => ({
    subject,
    predicate,
    object,
  }))
}
