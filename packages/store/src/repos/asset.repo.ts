import { and, asc, eq, inArray, sql } from 'drizzle-orm'
import type { DrizzleClient, DbClient } from '../types'
import { assets, extractions } from '../schema'
import { ExtractionRepo } from './extraction.repo'

// The relationship fields were added after existing callers and persisted
// fixtures. Keep them optional at this boundary so legacy asset records remain
// readable while database reads always populate them as nullable values.
export type Asset = Omit<typeof assets.$inferSelect, 'parentAssetId' | 'pageNumber'> & {
  parentAssetId?: string | null
  pageNumber?: number | null
}
export type NewAsset = typeof assets.$inferInsert
export type NewRelativeAsset = Omit<NewAsset, 'id' | 'createdAt' | 'sortIndex'>

type AssetRow = {
  id: string
  item_id: string
  path: string
  type: string
  sort_index: number
  size: number | null
  parent_asset_id: string | null
  page_number: number | null
  created_at: number
}

type AssetSnapshotRow = AssetRow & {
  snapshot_revision: string
}

function orderAssetsForDisplay(rows: Asset[]): Asset[] {
  const preservesPageOrder = rows.length > 1 && rows.some((asset) => asset.sortIndex !== 0)
  return [...rows].sort((a, b) => {
    if (preservesPageOrder) {
      const bySortIndex = a.sortIndex - b.sortIndex
      if (bySortIndex !== 0) return bySortIndex
    }

    const byPath = a.path.localeCompare(b.path, undefined, { sensitivity: 'base' })
    if (byPath !== 0) return byPath
    return a.id.localeCompare(b.id)
  })
}

// Bound each SQLite request, including the number of potentially large OCR values.
const PASSAGE_READ_BATCH_SIZE = 64

async function readInBatches<T>(
  ids: readonly string[],
  readBatch: (ids: string[]) => PromiseLike<T[]>,
  readOne: (id: string) => Promise<T[]>,
  cancelled?: () => boolean
): Promise<T[]> {
  const uniqueIds = [...new Set(ids)]
  const rows: T[] = []
  for (let i = 0; i < uniqueIds.length && !cancelled?.(); i += PASSAGE_READ_BATCH_SIZE) {
    const batch = uniqueIds.slice(i, i + PASSAGE_READ_BATCH_SIZE)
    try {
      for (const row of await readBatch(batch)) rows.push(row)
    } catch {
      // A failed batch does not make every item or page in it unreadable.
      for (const id of batch) {
        if (cancelled?.()) return rows
        for (const row of await readOne(id).catch(() => [])) rows.push(row)
      }
    }
  }
  return rows
}

/** A card prefers a picture, then a PDF, then whatever else the item holds. */
function primaryTypeRank(type: string): number {
  if (type === 'image') return 0
  if (type === 'pdf') return 1
  return 2
}

/**
 * Whether `a` is a better primary asset than `b`.
 *
 * This is the `ORDER BY` of the primary-asset subquery in `item.repo.ts`
 * (`CARD_SUMMARY_SOURCE_SQL`), term by term. `item.repo.test.ts` runs both over
 * the same rows; change one and the other must follow.
 */
function isBetterPrimary(a: Asset, b: Asset): boolean {
  const byType = primaryTypeRank(a.type) - primaryTypeRank(b.type)
  if (byType !== 0) return byType < 0
  const bySortIndex = (a.sortIndex ?? 0) - (b.sortIndex ?? 0)
  if (bySortIndex !== 0) return bySortIndex < 0
  const byCreatedAt = (a.createdAt ?? 0) - (b.createdAt ?? 0)
  if (byCreatedAt !== 0) return byCreatedAt < 0
  return a.id < b.id
}

function isAssetOrderSnapshotConflict(error: unknown): boolean {
  return (
    error instanceof Error &&
    error.message.toLowerCase().includes('not null constraint failed: assets.sort_index')
  )
}

export class AssetRepo {
  constructor(
    private db: DrizzleClient,
    private rawClient?: DbClient
  ) {}

  /**
   * The asset a collection card shows for an item, picked from that item's
   * assets: the same one the card summary query picks in SQL.
   *
   * It is always a root asset, so for a split PDF it is the container. A
   * viewer that hides containers opens that container's first page.
   */
  static primaryOf(assets: Asset[]): Asset | null {
    let primary: Asset | null = null
    for (const asset of assets) {
      if (asset.parentAssetId) continue
      if (!primary || isBetterPrimary(asset, primary)) primary = asset
    }
    return primary
  }

  async create(data: Omit<NewAsset, 'id' | 'createdAt'>): Promise<Asset> {
    const createdAsset: Asset = {
      id: crypto.randomUUID(),
      itemId: data.itemId,
      path: data.path,
      type: data.type,
      sortIndex: data.sortIndex ?? 0,
      size: data.size ?? null,
      parentAssetId: data.parentAssetId ?? null,
      pageNumber: data.pageNumber ?? null,
      createdAt: Date.now(),
    }

    if (this.rawClient) {
      // Validate that the parent item exists before inserting (FK constraint)
      const itemExists = await this.rawClient.select('SELECT id FROM items WHERE id = ?', [
        createdAsset.itemId,
      ])
      if (itemExists.length === 0) {
        throw new Error(`Cannot create asset: item "${createdAsset.itemId}" does not exist`)
      }

      await this.rawClient.execute(
        'INSERT INTO assets (id, item_id, path, type, sort_index, size, parent_asset_id, page_number, created_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)',
        [
          createdAsset.id,
          createdAsset.itemId,
          createdAsset.path,
          createdAsset.type,
          createdAsset.sortIndex,
          createdAsset.size,
          createdAsset.parentAssetId,
          createdAsset.pageNumber,
          createdAsset.createdAt,
        ]
      )
    } else {
      await this.db.insert(assets).values(createdAsset)
    }

    return createdAsset
  }

  /**
   * Insert an asset immediately after a source in the item's canonical order.
   *
   * The transaction writes final positions for every affected row, so legacy
   * all-zero indexes and existing duplicate indexes cannot survive insertion.
   */
  async createAfter(sourceId: string, data: NewRelativeAsset): Promise<Asset> {
    const rawClient = this.rawClient
    if (!rawClient?.executeTransaction) {
      throw new Error('createAfter requires a rawClient with executeTransaction')
    }

    for (let attempt = 0; attempt < 3; attempt++) {
      const snapshotRows = await rawClient.select<AssetSnapshotRow>(
        `SELECT id, item_id, path, type, sort_index, size, parent_asset_id, page_number, created_at,
                (
                  SELECT COALESCE(group_concat(row_fingerprint, ','), '')
                  FROM (
                    SELECT hex(id) || ':' || sort_index || ':' || hex(path)
                           AS row_fingerprint
                    FROM assets
                    WHERE item_id = ?
                    ORDER BY id
                  )
                ) AS snapshot_revision
         FROM assets
         WHERE item_id = ?
         ORDER BY path COLLATE NOCASE ASC, id ASC`,
        [data.itemId, data.itemId]
      )
      const orderedAssets = orderAssetsForDisplay(
        snapshotRows.map((row) => ({
          id: row.id,
          itemId: row.item_id,
          path: row.path,
          type: row.type,
          sortIndex: row.sort_index,
          size: row.size,
          parentAssetId: row.parent_asset_id,
          pageNumber: row.page_number,
          createdAt: row.created_at,
        }))
      )
      const sourceIndex = orderedAssets.findIndex((asset) => asset.id === sourceId)
      if (sourceIndex < 0) {
        throw new Error(`Asset ${sourceId} does not belong to item ${data.itemId}`)
      }

      const createdAsset: Asset = {
        id: crypto.randomUUID(),
        itemId: data.itemId,
        path: data.path,
        type: data.type,
        sortIndex: sourceIndex + 1,
        size: data.size ?? null,
        parentAssetId: data.parentAssetId ?? null,
        pageNumber: data.pageNumber ?? null,
        createdAt: Date.now(),
      }
      const snapshotRevision = snapshotRows[0]!.snapshot_revision
      // Avoid temporary crossings in row-level triggers: move earlier pages
      // from the front and later pages from the back.
      const earlier: { sql: string; params: (string | number)[] }[] = []
      const later: typeof earlier = []
      orderedAssets.forEach((asset, index) => {
        const finalSortIndex = index > sourceIndex ? index + 1 : index
        if (asset.sortIndex === finalSortIndex) return
        const updates = finalSortIndex < asset.sortIndex ? earlier : later
        updates.push({
          sql: 'UPDATE assets SET sort_index = ? WHERE id = ? AND item_id = ?',
          params: [finalSortIndex, asset.id, data.itemId],
        })
      })

      try {
        await rawClient.executeTransaction([
          {
            sql: `INSERT INTO assets
                    (id, item_id, path, type, sort_index, size, parent_asset_id, page_number, created_at)
                  VALUES
                    (?, ?, ?, ?,
                     (
                       SELECT CASE
                         WHEN EXISTS (
                           SELECT 1 FROM assets WHERE id = ? AND item_id = ?
                         )
                         AND ? = (
                           SELECT COALESCE(group_concat(row_fingerprint, ','), '')
                           FROM (
                             SELECT hex(id) || ':' || sort_index || ':' || hex(path)
                                    AS row_fingerprint
                             FROM assets
                             WHERE item_id = ?
                             ORDER BY id
                           )
                         )
                         THEN ?
                         ELSE NULL
                       END
                     ),
                     ?, ?, ?, ?)`,
            params: [
              createdAsset.id,
              createdAsset.itemId,
              createdAsset.path,
              createdAsset.type,
              sourceId,
              createdAsset.itemId,
              snapshotRevision,
              createdAsset.itemId,
              createdAsset.sortIndex,
              createdAsset.size,
              createdAsset.parentAssetId,
              createdAsset.pageNumber,
              createdAsset.createdAt,
            ],
          },
          ...earlier,
          ...later.reverse(),
        ])
        return createdAsset
      } catch (error) {
        if (!isAssetOrderSnapshotConflict(error)) throw error
        if (attempt === 2) {
          throw new Error('Asset order changed repeatedly while creating the duplicate', {
            cause: error,
          })
        }
      }
    }

    throw new Error('Asset order changed repeatedly while creating the duplicate')
  }

  async findByItem(itemId: string): Promise<Asset[]> {
    if (this.rawClient) {
      const rows = await this.rawClient.select<AssetRow>(
        `SELECT id, item_id, path, type, sort_index, size, parent_asset_id, page_number, created_at
         FROM assets
         WHERE item_id = ?
         ORDER BY path COLLATE NOCASE ASC, id ASC`,
        [itemId]
      )

      return orderAssetsForDisplay(
        rows.map((row) => ({
          id: row.id,
          itemId: row.item_id,
          path: row.path,
          type: row.type,
          sortIndex: row.sort_index,
          size: row.size,
          parentAssetId: row.parent_asset_id,
          pageNumber: row.page_number,
          createdAt: row.created_at,
        }))
      )
    }

    const rows = await this.db
      .select()
      .from(assets)
      .where(eq(assets.itemId, itemId))
      .orderBy(asc(assets.path), asc(assets.id))
    return orderAssetsForDisplay(rows)
  }

  /** Assets grouped by requested item, in the same display order as findByItem. */
  async findByItems(
    itemIds: readonly string[],
    cancelled?: () => boolean
  ): Promise<Map<string, Asset[]>> {
    const rows = await readInBatches<Asset>(
      itemIds,
      (ids) =>
        this.db
          .select()
          .from(assets)
          .where(inArray(assets.itemId, ids))
          .orderBy(asc(sql`${assets.path} COLLATE NOCASE`), asc(assets.id)),
      (id) => this.findByItem(id),
      cancelled
    )
    const grouped = new Map<string, Asset[]>()
    for (const row of rows) {
      const group = grouped.get(row.itemId)
      if (group) group.push(row)
      else grouped.set(row.itemId, [row])
    }
    for (const [id, group] of grouped) grouped.set(id, orderAssetsForDisplay(group))
    return grouped
  }

  /** Only the latest extraction text of each requested page, omitting missing reads. */
  async findExtractionTexts(
    assetIds: readonly string[],
    cancelled?: () => boolean
  ): Promise<Map<string, string>> {
    const extractionRepo = new ExtractionRepo(this.db)
    const rows = await readInBatches<{ assetId: string; textContent: string }>(
      assetIds,
      (ids) =>
        this.db
          .select({ assetId: extractions.assetId, textContent: extractions.textContent })
          .from(extractions)
          .where(
            and(
              inArray(extractions.assetId, ids),
              sql`${extractions.id} = (
                SELECT id FROM extractions AS latest WHERE latest.asset_id = ${extractions.assetId}
                ORDER BY latest.created_at DESC LIMIT 1
              )`
            )
          ),
      async (id) => {
        const row = await extractionRepo.findByAsset(id)
        return row ? [row] : []
      },
      cancelled
    )
    return new Map(rows.map((row) => [row.assetId, row.textContent]))
  }

  /**
   * Whether the asset already has a stored embedding vector.
   *
   * `vec_assets` is outside the Drizzle schema, so this goes through the raw
   * client; without one there is nothing to read and the answer is "no".
   */
  async hasEmbedding(assetId: string): Promise<boolean> {
    if (!this.rawClient) return false

    const rows = await this.rawClient.select<{ embedded: number }>(
      'SELECT COUNT(*) AS embedded FROM vec_assets WHERE asset_id = ?',
      [assetId]
    )

    return (rows[0]?.embedded ?? 0) > 0
  }

  async findById(id: string): Promise<Asset | null> {
    const rows = await this.db.select().from(assets).where(eq(assets.id, id))

    return rows[0] ?? null
  }

  async findByParentAssetId(parentAssetId: string): Promise<Asset[]> {
    if (this.rawClient) {
      const rows = await this.rawClient.select<AssetRow>(
        `SELECT id, item_id, path, type, sort_index, size, parent_asset_id, page_number, created_at
         FROM assets
         WHERE parent_asset_id = ?
         ORDER BY page_number ASC, id ASC`,
        [parentAssetId]
      )

      return rows.map((row) => ({
        id: row.id,
        itemId: row.item_id,
        path: row.path,
        type: row.type,
        sortIndex: row.sort_index,
        size: row.size,
        parentAssetId: row.parent_asset_id,
        pageNumber: row.page_number,
        createdAt: row.created_at,
      }))
    }

    return this.db
      .select()
      .from(assets)
      .where(eq(assets.parentAssetId, parentAssetId))
      .orderBy(asc(assets.pageNumber), asc(assets.id))
  }

  async delete(id: string): Promise<void> {
    await this.db.delete(assets).where(eq(assets.id, id))
  }

  /**
   * Update the path of an asset (e.g. after JPEG → PNG conversion).
   */
  async updatePath(id: string, newPath: string): Promise<void> {
    if (this.rawClient) {
      await this.rawClient.execute('UPDATE assets SET path = ? WHERE id = ?', [newPath, id])
    } else {
      await this.db.update(assets).set({ path: newPath }).where(eq(assets.id, id))
    }
  }

  /**
   * Delete an asset and all its dependent records
   * in a single atomic transaction. Returns the deleted asset record
   * so the caller can remove the associated file from the filesystem.
   *
   * @throws Error if the asset is not found
   * @throws Error if the transaction fails before committing
   */
  async deleteWithCascade(id: string): Promise<Asset> {
    const rawClient = this.rawClient
    if (!rawClient?.executeTransaction) {
      throw new Error('deleteWithCascade requires a rawClient for transactional execution')
    }

    // Step 1: Fetch the asset to get its path and verify it exists
    const asset = await this.findById(id)
    if (!asset) {
      throw new Error(`Asset not found: ${id}`)
    }

    // Step 2: Execute all deletes in a single atomic transaction. The
    // database command owns BEGIN/COMMIT and rolls back a failing statement
    // itself, so no value is interpolated into the SQL and the repo sends no
    // ROLLBACK round trip.
    try {
      await rawClient.executeTransaction([
        { sql: 'DELETE FROM extractions WHERE asset_id = ?', params: [id] },
        { sql: 'DELETE FROM layouts WHERE asset_id = ?', params: [id] },
        { sql: 'DELETE FROM transcriptions WHERE asset_id = ?', params: [id] },
        { sql: 'DELETE FROM transcription_versions WHERE asset_id = ?', params: [id] },
        {
          sql: "DELETE FROM llm_results WHERE target_id = ? AND (target_type = 'asset' OR target_type = 'unknown')",
          params: [id],
        },
        { sql: 'DELETE FROM annotations WHERE asset_id = ?', params: [id] },
        {
          sql: 'DELETE FROM extractions WHERE asset_id IN (SELECT id FROM assets WHERE parent_asset_id = ?)',
          params: [id],
        },
        {
          sql: 'DELETE FROM layouts WHERE asset_id IN (SELECT id FROM assets WHERE parent_asset_id = ?)',
          params: [id],
        },
        {
          sql: 'DELETE FROM transcriptions WHERE asset_id IN (SELECT id FROM assets WHERE parent_asset_id = ?)',
          params: [id],
        },
        {
          sql: 'DELETE FROM transcription_versions WHERE asset_id IN (SELECT id FROM assets WHERE parent_asset_id = ?)',
          params: [id],
        },
        {
          sql: "DELETE FROM llm_results WHERE target_id IN (SELECT id FROM assets WHERE parent_asset_id = ?) AND (target_type = 'asset' OR target_type = 'unknown')",
          params: [id],
        },
        {
          sql: 'DELETE FROM annotations WHERE asset_id IN (SELECT id FROM assets WHERE parent_asset_id = ?)',
          params: [id],
        },
        {
          sql: 'DELETE FROM entities WHERE asset_id IN (SELECT id FROM assets WHERE parent_asset_id = ?)',
          params: [id],
        },
        {
          sql: 'DELETE FROM triples WHERE asset_id IN (SELECT id FROM assets WHERE parent_asset_id = ?)',
          params: [id],
        },
        {
          sql: 'DELETE FROM vec_assets WHERE asset_id IN (SELECT id FROM assets WHERE parent_asset_id = ?)',
          params: [id],
        },
        { sql: 'DELETE FROM entities WHERE asset_id = ?', params: [id] },
        { sql: 'DELETE FROM triples WHERE asset_id = ?', params: [id] },
        { sql: 'DELETE FROM vec_assets WHERE asset_id = ?', params: [id] },
        { sql: 'DELETE FROM assets WHERE parent_asset_id = ?', params: [id] },
        { sql: 'DELETE FROM assets WHERE id = ?', params: [id] },
      ])
    } catch (e) {
      throw new Error(
        `Failed to delete asset cascade for ${id}: ${e instanceof Error ? e.message : String(e)}`,
        { cause: e }
      )
    }

    return asset
  }
}
