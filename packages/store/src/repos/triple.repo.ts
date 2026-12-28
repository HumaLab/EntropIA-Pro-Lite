import { aliasedTable, eq, and, or, isNull, getTableColumns, ne, sql } from 'drizzle-orm'
import type { DrizzleClient } from '../types'
import { entities, items, triples } from '../schema'

export type Triple = typeof triples.$inferSelect

export type NewTriple = {
  subject: string
  predicate: string
  object: string
  assetId?: string | null
}

/** The only fields a manual edit may touch. */
export type TripleUpdate = Partial<Pick<NewTriple, 'subject' | 'predicate' | 'object'>>

const documentOrder = [sql`${items.title} COLLATE NOCASE`, items.id]
const relationOrder = [...documentOrder, sql`${triples}.rowid`]
const mentionOrder = [
  ...documentOrder,
  entities.createdAt,
  entities.startOffset,
  entities.value,
  sql`${entities}.rowid`,
]
function graphMentions(collectionId: string) {
  return and(
    eq(items.collectionId, collectionId),
    or(isNull(entities.source), ne(entities.source, 'manual_deleted'))
  )
}

export class TripleRepo {
  constructor(private db: DrizzleClient) {}

  findGraphRows(collectionId: string) {
    const mentions = this.db
      .select(getTableColumns(entities))
      .from(items)
      .innerJoin(entities, eq(entities.itemId, items.id))
      .where(graphMentions(collectionId))
      .orderBy(...mentionOrder)
    const relations = this.db
      .select(getTableColumns(triples))
      .from(items)
      .innerJoin(triples, eq(triples.itemId, items.id))
      .where(eq(items.collectionId, collectionId))
      .orderBy(...relationOrder)
    return this.graphRows(collectionId, mentions, relations)
  }

  /** Only the graph and passage fields; triple IDs still break ties in passage order. */
  findGraphPassages(collectionId: string) {
    const { itemId, assetId, entityType, value, startOffset, endOffset } = entities
    const mentions = this.db
      .select({ itemId, assetId, entityType, value, startOffset, endOffset })
      .from(items)
      .innerJoin(entities, eq(entities.itemId, items.id))
      .where(graphMentions(collectionId))
      .orderBy(...mentionOrder)
    const relations = this.db
      .select({
        id: triples.id,
        itemId: triples.itemId,
        assetId: triples.assetId,
        subject: triples.subject,
        predicate: triples.predicate,
        object: triples.object,
        evidenceText: triples.evidenceText,
        evidenceStart: triples.evidenceStart,
        evidenceEnd: triples.evidenceEnd,
      })
      .from(items)
      .innerJoin(triples, eq(triples.itemId, items.id))
      .where(eq(items.collectionId, collectionId))
      .orderBy(...relationOrder)
    return this.graphRows(collectionId, mentions, relations)
  }

  /** Keep document order and first-seen ties without one IPC per document. */
  private async graphRows<T, U>(
    collectionId: string,
    mentionQuery: PromiseLike<T[]>,
    relationQuery: PromiseLike<U[]>
  ) {
    const [documents, relations, mentions] = await Promise.all([
      this.db
        .select({ id: items.id, title: items.title })
        .from(items)
        .where(eq(items.collectionId, collectionId))
        .orderBy(...documentOrder),
      relationQuery,
      mentionQuery,
    ])
    return { items: documents, triples: relations, entities: mentions }
  }

  async findByItemId(itemId: string): Promise<Triple[]> {
    return this.db.select().from(triples).where(eq(triples.itemId, itemId))
  }

  /** Find triples scoped to a specific asset, plus item-level triples (assetId = null). */
  async findByAssetId(itemId: string, assetId: string): Promise<Triple[]> {
    return this.db
      .select()
      .from(triples)
      .where(
        and(eq(triples.itemId, itemId), or(eq(triples.assetId, assetId), isNull(triples.assetId)))
      )
  }

  // Desktop installs a writable view with the same columns. Standalone stores
  // have only the shared triples table and keep their original behavior.
  private async hasManualWrites() {
    const rows = await this.db
      .select({ name: sql<string>`name` })
      .from(sql`sqlite_master`)
      .where(sql`type = 'view' AND name = 'alias_manual_writes'`)
    return rows.length > 0
  }

  private async manualTarget() {
    return (await this.hasManualWrites()) ? aliasedTable(triples, 'alias_manual_writes') : triples
  }

  async create(data: NewTriple & { itemId: string }): Promise<Triple> {
    const rows = await this.db
      .insert(await this.manualTarget())
      .values({
        id: crypto.randomUUID(),
        itemId: data.itemId,
        assetId: data.assetId ?? null,
        subject: data.subject,
        predicate: data.predicate,
        object: data.object,
        createdAt: Date.now(),
      })
      .returning()

    return rows[0]!
  }

  /**
   * Edits one triple in place, by id.
   *
   * Only the S|P|O text is writable: `itemId`, `assetId` and `createdAt`
   * identify the row, so editing a triple can never move it to another
   * document or page, and never touches sibling rows.
   */
  async update(id: string, data: TripleUpdate): Promise<Triple> {
    const target = await this.manualTarget()
    const rows = await this.db
      .update(target)
      .set({
        ...(data.subject !== undefined ? { subject: data.subject } : {}),
        ...(data.predicate !== undefined ? { predicate: data.predicate } : {}),
        ...(data.object !== undefined ? { object: data.object } : {}),
      })
      .where(eq(target.id, id))
      .returning()

    return rows[0]!
  }

  /** Explicit deletion also removes any local manual provenance. */
  async delete(id: string): Promise<void> {
    await this.db.delete(triples).where(eq(triples.id, id))
  }

  async replaceByItemId(itemId: string, rows: NewTriple[]): Promise<void> {
    const automatic = (await this.hasManualWrites())
      ? sql`NOT EXISTS (SELECT 1 FROM alias_manual_triples WHERE triple_id = ${triples.id})`
      : undefined
    await this.db.delete(triples).where(and(eq(triples.itemId, itemId), automatic))
    if (rows.length === 0) return
    if (automatic) {
      const manual = await this.db
        .select()
        .from(triples)
        .where(and(eq(triples.itemId, itemId), sql`NOT (${automatic})`))
      const key = (row: NewTriple) =>
        JSON.stringify([row.assetId ?? null, row.subject, row.predicate, row.object])
      const preserved = new Set(manual.map(key))
      rows = rows.filter((row) => !preserved.has(key(row)))
      if (rows.length === 0) return
    }

    await this.db.insert(triples).values(
      rows.map((row) => ({
        id: crypto.randomUUID(),
        itemId,
        assetId: row.assetId ?? null,
        subject: row.subject,
        predicate: row.predicate,
        object: row.object,
        createdAt: Date.now(),
      }))
    )
  }
}
