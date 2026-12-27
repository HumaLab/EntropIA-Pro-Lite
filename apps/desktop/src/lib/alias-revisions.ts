import type { MentionRow } from './entity-match-context'
import { normalizeEntityAliasKey } from '@entropia/store'
import { createTauriDbClient } from './tauri-db-client'

export type AliasState = 'active' | 'noMentions' | 'review' | 'conflict'
type Stream = 'entities' | 'triples'

export interface AliasRevisionScope {
  itemId: string
  assetId: string | null
  changeId: number
  stream: Stream
}

interface SourceChange {
  changeId: number
  itemId: string
  assetId: string
  title: string | null
  page: number | null
  changedAt: number
  reason: string | null
}

export interface AliasRevisionChange extends SourceChange {
  pending: AliasRevisionScope[]
  completed: Stream[]
}

export interface AliasRevisions {
  unverified: boolean
  changes: AliasRevisionChange[]
  classify: (row: { alias: string; canonical: string }) => AliasState
}

// Match refresh::selected_scope independently for each stream. A successful
// empty run still establishes the scope. History survives removal of the source.
const HISTORY = `
  WITH streams(stream) AS (VALUES ('entities'), ('triples')),
  runs AS (
    SELECT item_id, asset_id, stream FROM alias_automatic_evidence
    UNION ALL
    SELECT item_id, asset_id, stream FROM alias_revision_completions
  ), whole AS (
    SELECT item_id, stream FROM runs GROUP BY item_id, stream HAVING count(asset_id)=0
  )
  SELECT c.change_id AS changeId, c.item_id AS itemId, c.asset_id AS assetId,
         i.title, a.page_number AS page, c.changed_at AS changedAt, c.reason,
         t.stream, s.change_id AS latest, s.asset_id AS scopeAsset,
         EXISTS(SELECT 1 FROM alias_revision_completions r
                WHERE r.item_id=c.item_id AND r.change_id=c.change_id AND r.stream=t.stream
                AND (r.asset_id IS NULL OR r.asset_id=c.asset_id)) AS done,
         EXISTS(SELECT 1 FROM alias_revision_completions r
                WHERE r.item_id=c.item_id AND r.change_id=c.change_id AND r.stream=t.stream
                AND r.asset_id IS s.asset_id) AS scopeDone
  FROM alias_revision_changes c CROSS JOIN streams t
  LEFT JOIN items i ON i.id=c.item_id
  LEFT JOIN assets a ON a.id=c.asset_id AND a.item_id=c.item_id
  LEFT JOIN whole w ON w.item_id=c.item_id AND w.stream=t.stream
  LEFT JOIN alias_revision_scopes s ON s.item_id=c.item_id
    AND s.asset_id IS CASE WHEN w.item_id IS NULL THEN c.asset_id END
    AND s.change_id=c.change_id
  ORDER BY c.change_id DESC, t.stream`

interface HistoryRow extends SourceChange {
  stream: Stream
  latest: number | null
  scopeAsset: string | null
  done: number
  scopeDone: number
}

function history(rows: HistoryRow[]): AliasRevisionChange[] {
  const changes = new Map<number, AliasRevisionChange>()
  for (const { stream, latest, scopeAsset, done, scopeDone, ...source } of rows) {
    const { changeId, itemId } = source
    let change = changes.get(changeId)
    if (!change) {
      change = { ...source, pending: [], completed: [] }
      changes.set(changeId, change)
    }
    if (done) change.completed.push(stream)
    if (latest !== null && !scopeDone) {
      change.pending.push({ itemId, assetId: scopeAsset, changeId, stream })
    }
  }
  return [...changes.values()]
}

type Evidence = Pick<MentionRow, 'value' | 'entityType' | 'status'>

function classifier(rows: Evidence[]): AliasRevisions['classify'] {
  // Historical evidence groups equivalent spellings without rewriting saved alias keys.
  const keyOf = (name: string) => normalizeEntityAliasKey(name.normalize('NFC'))
  const stale = new Set<string>()
  const current = new Map<string, Set<string>>()
  for (const { value, entityType: type, status } of rows) {
    const key = keyOf(value)
    if (status === 'stale') {
      stale.add(key)
      continue
    }
    const types = current.get(key) ?? new Set<string>()
    types.add(type === 'institution' ? 'organization' : type)
    current.set(key, types)
  }
  return ({ alias, canonical }) => {
    const variant = keyOf(alias)
    const target = keyOf(canonical)
    const types = current.get(variant)
    const destinations = current.get(target)
    // Same direction as typedCollision, including saved misc/custom aliases:
    // only the variant is renamed; a matching canonical can have other types.
    if (types) {
      if (types.size > 1) return 'conflict'
      if (destinations && ![...types].some((type) => destinations.has(type))) return 'conflict'
    }
    if (stale.has(variant) || stale.has(target)) return 'review'
    return types ? 'active' : 'noMentions'
  }
}

export async function loadAliasRevisions(
  mentions?: () => Promise<Evidence[]>
): Promise<AliasRevisions> {
  const db = createTauriDbClient()
  const [changes, evidence, legacy] = await Promise.all([
    db.select<HistoryRow>(HISTORY),
    mentions
      ? mentions()
      : db.select<Evidence>(`
      SELECT DISTINCT e.value, e.entity_type AS entityType, coalesce(s.status,'current') AS status
      FROM entities e LEFT JOIN alias_evidence_status s
        ON s.stream='entities' AND s.evidence_id=e.id
      WHERE coalesce(e.source,'') <> 'manual_deleted'`),
    db.select<{ found: number }>(`
      SELECT 1 AS found FROM alias_evidence_status WHERE status='unverified' LIMIT 1`),
  ])
  return {
    unverified: legacy.length > 0,
    changes: history(changes),
    classify: classifier(evidence),
  }
}
