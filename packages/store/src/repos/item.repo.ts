import { eq, and, like, or, asc, desc, inArray, sql } from 'drizzle-orm'
import type { DrizzleClient, DbClient } from '../types'
import { items, assets, collections, processingTasks } from '../schema'
import { FtsRepo, compileCardSearchQuery, type CardSearchPlan, type FtsResult } from './fts.repo'

export type Item = typeof items.$inferSelect
export type NewItem = typeof items.$inferInsert

export type CollectionItemCardSummary = Item & {
  assetCount: number
  /**
   * The same leaf/viewable assets as `assetCount`, split by media
   * (`assets.type`) so the card chip can word itself as pages, images or
   * audio instead of a media-blind "N assets". Optional so a caller that
   * only has `assetCount` (a fallback path with no per-media breakdown)
   * still satisfies this type; absent means "unknown", not zero.
   */
  pdfPageCount?: number
  imageCount?: number
  audioCount?: number
  primaryAssetId: string | null
  primaryAssetPath: string | null
  primaryAssetType: string | null
  /**
   * The directory this document was imported from, derived by the database
   * from the importer's metadata. `null` for a document that arrived without
   * a source path. It is the group heading, never part of the title.
   */
  sourceDir: string | null
  /**
   * Set when only a close variant of the searched words brought this card in:
   * the variants it holds (see FtsRepo). Absent on an exact match.
   */
  foundAs?: string[]
}

type CollectionItemCardSummaryRow = {
  id: string
  title: string
  collection_id: string
  metadata: string | null
  created_at: number
  updated_at: number
  asset_count: number | null
  pdf_page_count: number | null
  image_count: number | null
  audio_count: number | null
  primary_asset_id: string | null
  primary_asset_path: string | null
  primary_asset_type: string | null
  source_dir: string | null
}

/**
 * Collection-wide statistics for the header stats line:
 * - items: total documents in the collection
 * - assets: total viewable assets (images, PDF pages, audio files, ...) in
 *   the collection
 * - pdfPages / images / audios: the same viewable assets, split by media
 *   (`assets.type`). A split PDF page always carries `type = 'pdf'` — see
 *   `splitPdfIntoPageAssets` — so a viewable asset's own type already tells
 *   the media apart; the container that owns those pages is never viewable,
 *   so it never needs a separate marker. `pdfPages + images + audios +
 *   texts === assets` (every viewable asset is exactly one of the four).
 *   `texts` are pages imported with their text (posts and comments): they
 *   hold no OCR, so `ocr` leaves them out.
 * - ocr / embeddings / ner / triples: distinct viewable assets that have
 *   that analysis stage applied. NER and triples can be stored at item level
 *   (asset_id NULL); in that case every asset of the item counts.
 * - stt: distinct viewable assets with a non-empty speech-to-text
 *   transcription — the same per-asset unit as `ocr`.
 * Each counter is independent — one asset may be counted in several stages.
 */
export type CollectionStats = {
  items: number
  assets: number
  ocr: number
  embeddings: number
  ner: number
  triples: number
  pdfPages: number
  images: number
  audios: number
  /** Pages imported with their text already loaded (posts and comments). */
  texts: number
  stt: number
}

type CollectionStatsRow = {
  items_count: number | null
  assets_count: number | null
  ocr_count: number | null
  embed_count: number | null
  ner_count: number | null
  triples_count: number | null
  pdf_pages_count: number | null
  images_count: number | null
  audios_count: number | null
  texts_count: number | null
  stt_count: number | null
}

/**
 * Corpus-wide statistics for the home overview's text pipeline: OCR / STT ->
 * Texto -> Embeddings, plus how much OCR/embedding work the processing queue
 * still has open. Every pipeline figure (`ocr`, `ocrUniverse`, `stt`,
 * `sttUniverse`, `text`, `textUniverse`, `embeddings`) is at VIEWABLE-FILE
 * (asset) granularity, not document granularity — a document with two OCRed
 * pages and one still-scanned page counts 2 OCRed and 3 in the OCR universe,
 * not "1 document with OCR" (odd/tasks/home-view.md T7). `collections` and
 * `items` stay document-level: they count collections and documents
 * (`items` rows), never assets.
 *
 * A "viewable file" is a leaf asset — a split PDF page, an image, or an
 * audio file — never the PDF container that owns split pages (a container
 * always has children and is excluded, the same `viewable_assets` filter
 * `getCollectionStats` uses).
 *
 * OCR and STT are each measured against their OWN universe of applicable
 * files, not against every viewable file in the corpus (odd/tasks/home-view.md
 * T3i) — mixing audio files into the OCR denominator, or images/PDF pages
 * into the STT denominator, produced a misleading low percentage for both.
 *
 * - `ocrUniverse`: viewable files that are an IMAGE, or a SCANNED PDF page —
 *   a PDF page asset with no non-empty `method = 'native'` extraction. A PDF
 *   page that already carries a native text layer never needs OCR, so it is
 *   excluded from this universe entirely (it can still count in `text`). A
 *   PDF page not yet processed for native text counts as scanned.
 * - `ocr`: the subset of `ocrUniverse` that has at least one OCR-derived
 *   extraction (`method` other than `'native'`) whose text is non-empty. By
 *   construction `ocr <= ocrUniverse` — OCR text on a file outside the
 *   universe (should it ever occur) is never counted here.
 * - `sttUniverse`: viewable AUDIO files.
 * - `stt`: the subset of `sttUniverse` with at least one non-empty
 *   speech-to-text transcription (the `transcriptions` table). By
 *   construction `stt <= sttUniverse`.
 * - `textUniverse`: every viewable file in the corpus (pages, images and
 *   audios together) — the Texto denominator.
 * - `text`: viewable files with ANY non-empty usable text — the union of
 *   OCR, STT and every other extraction source that exists (native PDF text
 *   layer included), measured over `textUniverse`. By construction
 *   `ocr <= text`, `stt <= text` and `text <= textUniverse`.
 * - `embeddings`: viewable files that have BOTH a vector (`vec_assets`) AND
 *   text — the intersection with `text`, so `embeddings <= text` by
 *   construction. A file can have a queued/embedded vector without ever
 *   having usable text (e.g. embedding was requested before extraction);
 *   that file must never count here.
 *
 * `pendingOcr`/`pendingEmbeddings` count assets with a non-terminal
 * `processing_tasks` row of that kind — the same "active" definition the
 * queue's own `idx_processing_tasks_active_unique` index uses (any state
 * other than `succeeded`, `failed`, `skipped` or `cancelled`) — except that
 * `pendingEmbeddings` leaves out `blocked` units.
 * - `pausedEmbeddings`: embedding units parked `blocked` because the
 *   configuration changed or the source was unstable. They never run on their
 *   own; counting them as pending read as work in progress that never finished.
 */
export type CorpusStats = {
  collections: number
  items: number
  ocr: number
  ocrUniverse: number
  stt: number
  sttUniverse: number
  text: number
  textUniverse: number
  embeddings: number
  pendingOcr: number
  pendingEmbeddings: number
  pausedEmbeddings: number
}

type CorpusStatsRow = {
  collections_count: number | null
  items_count: number | null
  ocr_count: number | null
  ocr_universe_count: number | null
  stt_count: number | null
  stt_universe_count: number | null
  text_count: number | null
  text_universe_count: number | null
  embed_count: number | null
  pending_ocr_count: number | null
  pending_embed_count: number | null
  paused_embed_count: number | null
}

/**
 * One recently touched document, for the home overview's "Actividad reciente"
 * panel: distinct from the corpus stats above (which only count), and distinct
 * from Continuar (which resumes collections/writing/research, never individual
 * documents).
 */
export type RecentActivityItem = {
  id: string
  title: string
  collectionId: string
  collectionName: string
  /** The latest thing that happened to it, an `asset_process_events.process`. */
  process: string
  activityAt: number
}

type RecentActivityItemRow = {
  id: string
  title: string
  collection_id: string
  collection_name: string
  process: string
  activity_at: number
}

/**
 * The processes that count as activity on a document: work a person started
 * on it. Embeddings, entities, triples and summaries run on their own after
 * every text change, hundreds at a time, and would bury everything else.
 */
export const RECENT_ACTIVITY_PROCESSES = [
  'import',
  'ocr',
  'layout_box_ocr',
  'ocr_correction',
  'ocr_restore',
  'text_edit',
  'text_replace',
  'transcription',
  'transcription_edit',
  'image_crop',
  'image_erase',
  'image_rotate',
  'image_rotate_fine',
  'image_undo',
  'image_redo',
  'image_use_version',
  'pdf_crop',
  'pdf_erase',
  'pdf_rotate',
] as const

/**
 * Position in the collection's ordering.
 *
 * A collection is read one imported directory at a time, so the ordering is
 * `(group, title COLLATE NOCASE, id)` and the cursor has to name the group as
 * well as the row. It carries two facts about the group rather than one:
 * `sourceDir` identifies it, and `groupFirstImport` is where it sorts. The
 * second is what keeps the cursor placeable when the group it named is deleted
 * mid-scroll — without it, a vanished directory would take the reader's
 * position with it.
 *
 * Both are optional so a cursor built by an older caller, or by a view that
 * only knows a title and an id, still resolves.
 */
export type ItemCursor = {
  title: string
  id: string
  sourceDir?: string | null
  groupFirstImport?: string | null
}

/** One keyset page plus the cursor that continues it. */
export type ItemPage = {
  items: CollectionItemCardSummary[]
  nextCursor: ItemCursor | null
  hasMore: boolean
}

const DEFAULT_PAGE_SIZE = 100

const EMPTY_PAGE: ItemPage = { items: [], nextCursor: null, hasMore: false }

// The collation is spelled out on both sides so the comparison matches the
// `title COLLATE NOCASE` term of idx_items_collection_title. Comparing the bare
// column would fall back to BINARY and disagree with the ORDER BY.
const KEYSET_AFTER_SQL = `(
            i.title COLLATE NOCASE > ?
            OR (i.title COLLATE NOCASE = ? AND i.id > ?)
          )`

const KEYSET_BEFORE_SQL = `(
            i.title COLLATE NOCASE < ?
            OR (i.title COLLATE NOCASE = ? AND i.id < ?)
          )`

const FTS_FILTER_SQL = 'i.rowid IN (SELECT f.rowid FROM fts_items f WHERE fts_items MATCH ?)'

/**
 * The card summary projection shared by the full-collection query, the
 * paginated query, and the two sibling queries. Kept in one place so a change
 * to what a card shows cannot drift between the four callers.
 *
 * The `ORDER BY` that picks the primary asset is mirrored by
 * `AssetRepo.primaryOf`, which the viewer uses to open on the same asset.
 * Change them together; `item.repo.test.ts` runs both over the same rows.
 */
const CARD_SUMMARY_SOURCE_SQL = `
        SELECT
          i.id,
          i.title,
          i.collection_id,
          i.metadata,
          i.created_at,
          i.updated_at,
          (SELECT COUNT(*)
             FROM assets leaf
             WHERE leaf.item_id = i.id
               AND NOT EXISTS (
                 SELECT 1 FROM assets child WHERE child.parent_asset_id = leaf.id
               )
          ) AS asset_count,
          (SELECT COUNT(*)
             FROM assets leaf
             WHERE leaf.item_id = i.id
               AND leaf.type = 'pdf'
               AND NOT EXISTS (
                 SELECT 1 FROM assets child WHERE child.parent_asset_id = leaf.id
               )
          ) AS pdf_page_count,
          (SELECT COUNT(*)
             FROM assets leaf
             WHERE leaf.item_id = i.id
               AND leaf.type = 'image'
               AND NOT EXISTS (
                 SELECT 1 FROM assets child WHERE child.parent_asset_id = leaf.id
               )
          ) AS image_count,
          (SELECT COUNT(*)
             FROM assets leaf
             WHERE leaf.item_id = i.id
               AND leaf.type = 'audio'
               AND NOT EXISTS (
                 SELECT 1 FROM assets child WHERE child.parent_asset_id = leaf.id
               )
          ) AS audio_count,
          pa.id AS primary_asset_id,
          pa.path AS primary_asset_path,
          pa.type AS primary_asset_type,
          i.source_dir
        FROM items i
        LEFT JOIN assets pa ON pa.id = (
          SELECT p.id
          FROM assets p
          WHERE p.item_id = i.id AND p.parent_asset_id IS NULL
          ORDER BY
            CASE p.type
              WHEN 'image' THEN 0
              WHEN 'pdf' THEN 1
              ELSE 2
            END,
            p.sort_index ASC,
            p.created_at ASC,
            p.id ASC
          LIMIT 1
        )`

function mapCardSummaryRow(row: CollectionItemCardSummaryRow): CollectionItemCardSummary {
  return {
    id: row.id,
    title: row.title,
    collectionId: row.collection_id,
    metadata: row.metadata,
    createdAt: row.created_at,
    updatedAt: row.updated_at,
    assetCount: Number(row.asset_count ?? 0),
    pdfPageCount: Number(row.pdf_page_count ?? 0),
    imageCount: Number(row.image_count ?? 0),
    audioCount: Number(row.audio_count ?? 0),
    primaryAssetId: row.primary_asset_id,
    primaryAssetPath: row.primary_asset_path,
    primaryAssetType: row.primary_asset_type,
    sourceDir: row.source_dir ?? null,
  }
}

/** One directory group of a collection, and where it sorts. */
type DirectoryGroup = { sourceDir: string | null; firstImport: string | null }

/**
 * Turn an over-fetched row set (limit + 1) into a page. The extra row is the
 * evidence that a next page exists; it is never delivered.
 *
 * `groupOf` supplies the sort position of the last delivered row's group, so
 * the cursor can name where to resume even if that directory is later removed.
 */
function buildPage(
  rows: CollectionItemCardSummary[],
  limit: number,
  groupOf: (sourceDir: string | null) => string | null = () => null
): ItemPage {
  const hasMore = rows.length > limit
  const items = hasMore ? rows.slice(0, limit) : rows
  const last = items[items.length - 1]

  return {
    items,
    hasMore,
    nextCursor:
      hasMore && last
        ? {
            title: last.title,
            id: last.id,
            sourceDir: last.sourceDir,
            groupFirstImport: groupOf(last.sourceDir),
          }
        : null,
  }
}

/**
 * Where a cursor resumes in an ordered group list.
 *
 * The named directory first: that is the ordinary case, and it is exact. When
 * it is gone — the whole directory deleted while someone was reading it — the
 * recorded import time still places it, and reading continues at the first
 * group that now sorts at or after where it used to be. Falling back to the
 * start of the list instead would re-deliver everything already seen.
 */
function resumeIndex(groups: DirectoryGroup[], cursor: ItemCursor): number {
  const named = groups.findIndex((group) => group.sourceDir === (cursor.sourceDir ?? null))
  if (named >= 0) return named

  const from = cursor.groupFirstImport
  if (from == null) return 0

  const after = groups.findIndex((group) => group.firstImport != null && group.firstImport >= from)
  return after >= 0 ? after : groups.length
}

export { compileCardSearchQuery }
export type { CardSearchPlan }

/**
 * Normalize the two accepted search inputs into one plan. An empty or
 * whitespace-only query is not a search at all, so it returns undefined and the
 * page comes back unfiltered rather than empty.
 */
function toSearchPlan(search: string | CardSearchPlan | undefined): CardSearchPlan | undefined {
  if (search === undefined) return undefined
  if (typeof search !== 'string') return search
  return search.trim() ? compileCardSearchQuery(search) : undefined
}

export class ItemRepo {
  private ftsRepo: FtsRepo | null
  private rawClient?: DbClient

  constructor(
    private db: DrizzleClient,
    rawClient?: DbClient
  ) {
    this.rawClient = rawClient
    this.ftsRepo = rawClient ? new FtsRepo(rawClient) : null
  }

  async create(data: Omit<NewItem, 'id' | 'createdAt' | 'updatedAt'>): Promise<Item> {
    const now = Date.now()
    const createdItem: Item = {
      id: crypto.randomUUID(),
      title: data.title,
      collectionId: data.collectionId,
      metadata: data.metadata ?? null,
      createdAt: now,
      updatedAt: now,
    }

    if (this.rawClient) {
      // Validate that the parent collection exists before inserting (FK constraint)
      const collectionExists = await this.rawClient.select(
        'SELECT id FROM collections WHERE id = ?',
        [createdItem.collectionId]
      )
      if (collectionExists.length === 0) {
        throw new Error(
          `Cannot create item: collection "${createdItem.collectionId}" does not exist`
        )
      }

      await this.rawClient.execute(
        'INSERT INTO items (id, title, collection_id, metadata, created_at, updated_at) VALUES (?, ?, ?, ?, ?, ?)',
        [
          createdItem.id,
          createdItem.title,
          createdItem.collectionId,
          createdItem.metadata,
          createdItem.createdAt,
          createdItem.updatedAt,
        ]
      )
    } else {
      await this.db.insert(items).values(createdItem)
    }

    return createdItem
  }

  async findByCollection(collectionId: string): Promise<Item[]> {
    if (this.rawClient) {
      const rows = await this.rawClient.select<CollectionItemCardSummaryRow>(
        `SELECT id, title, collection_id, metadata, created_at, updated_at
         FROM items
         WHERE collection_id = ?
         ORDER BY title COLLATE NOCASE ASC, id ASC`,
        [collectionId]
      )

      return rows.map((row) => ({
        id: row.id,
        title: row.title,
        collectionId: row.collection_id,
        metadata: row.metadata,
        createdAt: row.created_at,
        updatedAt: row.updated_at,
      }))
    }

    return this.db
      .select()
      .from(items)
      .where(eq(items.collectionId, collectionId))
      .orderBy(asc(items.title), asc(items.id))
  }

  async findCardSummariesByCollection(
    collectionId: string,
    query = ''
  ): Promise<CollectionItemCardSummary[]> {
    if (!this.rawClient) {
      const baseItems = query.trim()
        ? await this.searchByText(collectionId, query)
        : await this.findByCollection(collectionId)

      return baseItems.map((item) => ({
        ...item,
        assetCount: 0,
        primaryAssetId: null,
        primaryAssetPath: null,
        primaryAssetType: null,
        sourceDir: null,
      }))
    }

    const trimmedQuery = query.trim()
    const matchedIds = trimmedQuery
      ? (await this.searchByText(collectionId, trimmedQuery)).map((item) => item.id)
      : []
    if (trimmedQuery && matchedIds.length === 0) return []

    const params: unknown[] = trimmedQuery ? matchedIds : [collectionId]
    const filterSql = trimmedQuery
      ? `i.id IN (${matchedIds.map(() => '?').join(', ')})`
      : 'i.collection_id = ?'

    // This path loads the whole collection at once, so the group's sort
    // position can be a correlated subquery rather than the resolved group list
    // the paged path needs — there is no index to protect here.
    const rows = await this.rawClient.select<CollectionItemCardSummaryRow>(
      `${CARD_SUMMARY_SOURCE_SQL}
        WHERE ${filterSql}
        ORDER BY
          (SELECT MIN(g.imported_at)
             FROM items g
            WHERE g.collection_id = i.collection_id
              AND g.source_dir IS i.source_dir) IS NULL ASC,
          (SELECT MIN(g.imported_at)
             FROM items g
            WHERE g.collection_id = i.collection_id
              AND g.source_dir IS i.source_dir) ASC,
          i.source_dir ASC,
          i.title COLLATE NOCASE ASC,
          i.id ASC
      `,
      params
    )

    return rows.map(mapCardSummaryRow)
  }

  /**
   * One page of collection card summaries, addressed by a keyset cursor.
   *
   * The cursor is the `(title, id)` pair of the last row already delivered, not
   * a row offset. That is a correctness requirement rather than an
   * optimization: with OFFSET, deleting a document mid-scroll shifts every
   * later page and silently skips a row, and inserting one produces a
   * duplicate. A data-valued cursor is stable under both, and it costs the
   * same at page 1 and page 100.
   *
   * `search` is a plan compiled once by {@link compileCardSearchQuery}. The
   * strict -> relaxed OR -> LIKE ordering is resolved per call against the
   * whole collection rather than against the current page, so every page of one
   * search resolves to the same branch and pagination stays coherent.
   */
  async findCardSummariesPage(
    collectionId: string,
    options: {
      cursor?: ItemCursor | null
      limit?: number
      /** A raw user query, or a plan already compiled by
       *  {@link compileCardSearchQuery}. Accepting the raw string keeps FTS5
       *  syntax out of the callers: no view should know what a MATCH is. */
      search?: string | CardSearchPlan
    } = {}
  ): Promise<ItemPage> {
    const limit = Math.max(1, options.limit ?? DEFAULT_PAGE_SIZE)
    const cursor = options.cursor ?? null
    const search = toSearchPlan(options.search)

    if (!this.rawClient) {
      return this.findCardSummariesPageWithDrizzle(collectionId, cursor, limit, search)
    }

    const conditions = ['i.collection_id = ?']
    const params: unknown[] = [collectionId]

    let widened = false
    if (search) {
      const filter = await this.resolveSearchFilter(collectionId, search)
      if (filter === null) return EMPTY_PAGE
      conditions.push(filter.sql)
      params.push(...filter.params)
      widened = filter.fuzzy === true
    }

    const groups = await this.resolveDirectoryGroups(collectionId, conditions, params)
    if (groups.length === 0) return EMPTY_PAGE

    const start = cursor ? resumeIndex(groups, cursor) : 0

    // One row beyond the page is the evidence that a next page exists, without
    // a second COUNT over the whole collection.
    const wanted = limit + 1
    const collected: CollectionItemCardSummary[] = []

    // A page ends where the limit does, not where a directory does: a group
    // smaller than the page is topped up from the next one, so the reader never
    // gets a short page just because a legajo held four scans.
    for (let index = start; index < groups.length && collected.length < wanted; index += 1) {
      const group = groups[index]
      if (!group) break

      const rows = await this.selectGroupRows(
        group.sourceDir,
        conditions,
        params,
        // Only the group the cursor stopped inside resumes mid-way. Every group
        // after it starts at its first document.
        index === start ? cursor : null,
        wanted - collected.length
      )
      collected.push(...rows.map(mapCardSummaryRow))
    }

    if (widened && search) await this.markApproximate(collected, search)

    const firstImportOf = new Map(groups.map((group) => [group.sourceDir, group.firstImport]))
    return buildPage(collected, limit, (sourceDir) => firstImportOf.get(sourceDir) ?? null)
  }

  /**
   * A collection's directory groups, oldest import first.
   *
   * This is an aggregate, so it cannot live on the rows themselves — and that
   * is the point. Materialising each group's import time onto every item would
   * mean writing it on every insert path, including the one the sync engine
   * owns, and a column the sync path forgets is a divergence waiting to happen.
   * A collection holds a handful of directories (twenty in the largest real
   * archive), so resolving them once per page request is cheaper than carrying
   * that risk.
   *
   * Directories with no import time sort last: a document that arrived without
   * a source path has no claim on a position among the ones that did.
   */
  private async resolveDirectoryGroups(
    collectionId: string,
    conditions: string[],
    params: unknown[]
  ): Promise<DirectoryGroup[]> {
    const rows = await this.rawClient!.select<{
      source_dir: string | null
      first_import: string | null
    }>(
      `SELECT i.source_dir AS source_dir, MIN(i.imported_at) AS first_import
         FROM items i
        WHERE ${conditions.join('\n          AND ')}
        GROUP BY i.source_dir
        ORDER BY first_import IS NULL ASC, first_import ASC, i.source_dir ASC
      `,
      params
    )

    return rows.map((row) => ({
      sourceDir: row.source_dir ?? null,
      firstImport: row.first_import ?? null,
    }))
  }

  /** One group's slice of a page, in document-name order. */
  private async selectGroupRows(
    sourceDir: string | null,
    conditions: string[],
    baseParams: unknown[],
    cursor: ItemCursor | null,
    limit: number
  ): Promise<CollectionItemCardSummaryRow[]> {
    // `IS` rather than `=` so the group of documents without a source path is
    // selectable like any other.
    const groupConditions = [...conditions, 'i.source_dir IS ?']
    const params = [...baseParams, sourceDir]

    if (cursor) {
      groupConditions.push(KEYSET_AFTER_SQL)
      params.push(cursor.title, cursor.title, cursor.id)
    }
    params.push(limit)

    return this.rawClient!.select<CollectionItemCardSummaryRow>(
      `${CARD_SUMMARY_SOURCE_SQL}
        WHERE ${groupConditions.join('\n          AND ')}
        ORDER BY i.title COLLATE NOCASE ASC, i.id ASC
        LIMIT ?
      `,
      params
    )
  }

  /**
   * The card summary immediately before `cursor` in collection order.
   * One indexed row, never the whole collection.
   */
  async findPreviousCardSummary(
    collectionId: string,
    cursor: ItemCursor
  ): Promise<CollectionItemCardSummary | null> {
    return this.findSiblingCardSummary(collectionId, cursor, 'previous')
  }

  /** The card summary immediately after `cursor` in collection order. */
  async findNextCardSummary(
    collectionId: string,
    cursor: ItemCursor
  ): Promise<CollectionItemCardSummary | null> {
    return this.findSiblingCardSummary(collectionId, cursor, 'next')
  }

  private async findSiblingCardSummary(
    collectionId: string,
    cursor: ItemCursor,
    direction: 'previous' | 'next'
  ): Promise<CollectionItemCardSummary | null> {
    const forward = direction === 'next'
    const keyset = forward ? KEYSET_AFTER_SQL : KEYSET_BEFORE_SQL
    const beyondGroup = forward ? 'g.rank > anchor.rank' : 'g.rank < anchor.rank'
    const dir = forward ? 'ASC' : 'DESC'
    const order = `g.rank ${dir}, i.title COLLATE NOCASE ${dir}, i.id ${dir}`

    if (!this.rawClient) {
      const all = await this.findCardSummariesByCollection(collectionId)
      const index = all.findIndex((row) => row.id === cursor.id)
      if (index < 0) return null
      return all[forward ? index + 1 : index - 1] ?? null
    }

    // The same (directory group, title, id) order the paginated list reads in:
    // groups ranked exactly as resolveDirectoryGroups orders them, and the
    // cursor's group taken from its own row. A cursor whose row is gone has no
    // group to stand in, so it has no siblings.
    const rows = await this.rawClient.select<CollectionItemCardSummaryRow>(
      `WITH groups AS (
          SELECT i.source_dir AS source_dir,
                 ROW_NUMBER() OVER (
                   ORDER BY MIN(i.imported_at) IS NULL ASC, MIN(i.imported_at) ASC, i.source_dir ASC
                 ) AS rank
            FROM items i
           WHERE i.collection_id = ?
           GROUP BY i.source_dir
        ),
        anchor AS (
          SELECT g.rank AS rank
            FROM items a
            JOIN groups g ON g.source_dir IS a.source_dir
           WHERE a.id = ? AND a.collection_id = ?
        )
        ${CARD_SUMMARY_SOURCE_SQL}
        JOIN groups g ON g.source_dir IS i.source_dir
        CROSS JOIN anchor
        WHERE i.collection_id = ?
          AND (${beyondGroup} OR (g.rank = anchor.rank AND ${keyset}))
        ORDER BY ${order}
        LIMIT 1
      `,
      [collectionId, cursor.id, collectionId, collectionId, cursor.title, cursor.title, cursor.id]
    )

    const row = rows[0]
    return row ? mapCardSummaryRow(row) : null
  }

  /**
   * Resolve one search plan to a SQL predicate, preserving the existing
   * strict -> relaxed OR -> LIKE ordering.
   *
   * Returns `null` when the plan can never match anything (the query sanitized
   * away entirely), so the caller can answer with an empty page without a
   * round trip.
   *
   * The FTS branches filter with `i.rowid IN (SELECT ... MATCH ?)` rather than
   * an expanded `i.id IN (?, ?, ...)`. Expanding one placeholder per matched id
   * is what forced the old hardcoded limit of 50: raising it would eventually
   * blow past SQLITE_MAX_VARIABLE_NUMBER.
   */
  private async resolveSearchFilter(
    collectionId: string,
    plan: CardSearchPlan
  ): Promise<{ sql: string; params: unknown[]; fuzzy?: boolean } | null> {
    if (!plan.strictMatch && !plan.raw) return null

    const likeFilter = {
      sql: '(i.title LIKE ? OR i.metadata LIKE ?)',
      params: [`%${plan.raw}%`, `%${plan.raw}%`],
    }

    if (!plan.strictMatch) return likeFilter

    // The approximate match holds the strict one, so when it is present it is
    // tried first: exact documents and misread ones, filtered together.
    if (plan.fuzzyMatch && (await this.ftsMatchesAnything(collectionId, plan.fuzzyMatch))) {
      return { sql: FTS_FILTER_SQL, params: [plan.fuzzyMatch], fuzzy: true }
    }

    if (await this.ftsMatchesAnything(collectionId, plan.strictMatch)) {
      return { sql: FTS_FILTER_SQL, params: [plan.strictMatch] }
    }

    if (plan.relaxedMatch && (await this.ftsMatchesAnything(collectionId, plan.relaxedMatch))) {
      return { sql: FTS_FILTER_SQL, params: [plan.relaxedMatch] }
    }

    return likeFilter
  }

  /**
   * Marks the cards on this page that only a variant brought in, with the
   * variants each one holds — the label the card shows.
   *
   * Asked per page rather than computed in the page query: the page is at most
   * a few dozen rows, and the alternative is threading a second MATCH into a
   * SELECT that already carries the group and keyset conditions.
   */
  private async markApproximate(
    rows: CollectionItemCardSummary[],
    plan: CardSearchPlan
  ): Promise<void> {
    const variants = plan.variants ?? []
    if (!this.rawClient || !this.ftsRepo || rows.length === 0 || variants.length === 0) return

    try {
      const placeholders = rows.map(() => '?').join(', ')
      const exact = await this.rawClient.select<{ item_id: string }>(
        `SELECT i.id AS item_id
           FROM fts_items f
           JOIN items i ON i.rowid = f.rowid
          WHERE fts_items MATCH ? AND i.id IN (${placeholders})`,
        [plan.strictMatch, ...rows.map((row) => row.id)]
      )
      const found = new Set(exact.map((row) => row.item_id))
      const approximate = rows.filter((row) => !found.has(row.id))
      if (approximate.length === 0) return

      const held = await this.ftsRepo.variantsHeldBy(
        approximate.map((row) => row.id),
        variants
      )
      for (const row of approximate) row.foundAs = held.get(row.id) ?? []
    } catch {
      // The label is an extra. Without it the cards are the same cards.
    }
  }

  /**
   * Whether one MATCH expression hits anything in this collection at all.
   *
   * Deliberately cursor-independent: the branch a search resolves to must not
   * change between page 1 and page 5, or the cursor would be walking a
   * different result set than the one it came from.
   */
  private async ftsMatchesAnything(collectionId: string, match: string): Promise<boolean> {
    if (!this.rawClient) return false

    try {
      const rows = await this.rawClient.select(
        `SELECT 1 AS hit
           FROM fts_items f
           JOIN items i ON i.rowid = f.rowid
          WHERE fts_items MATCH ?
            AND i.collection_id = ?
          LIMIT 1`,
        [match, collectionId]
      )
      return rows.length > 0
    } catch {
      // fts_items may be missing or corrupt; the LIKE seam still answers.
      return false
    }
  }

  /**
   * Drizzle-only page path, for the same no-raw-client mode the rest of this
   * repository already supports. Asset columns are not available here, exactly
   * as in {@link findCardSummariesByCollection}'s fallback.
   */
  private async findCardSummariesPageWithDrizzle(
    collectionId: string,
    cursor: ItemCursor | null,
    limit: number,
    search?: CardSearchPlan
  ): Promise<ItemPage> {
    const base = search?.raw
      ? await this.searchByText(collectionId, search.raw)
      : await this.findByCollection(collectionId)

    const after = cursor
      ? base.filter((row) => {
          const byTitle = row.title.localeCompare(cursor.title, undefined, {
            sensitivity: 'accent',
          })
          return byTitle > 0 || (byTitle === 0 && row.id > cursor.id)
        })
      : base

    return buildPage(
      after.slice(0, limit + 1).map((item) => ({
        ...item,
        assetCount: 0,
        primaryAssetId: null,
        primaryAssetPath: null,
        primaryAssetType: null,
        // The Drizzle path does not read the generated column, so it cannot
        // group. It is the fallback for a client without raw SQL, not the path
        // the app takes.
        sourceDir: null,
      })),
      limit
    )
  }

  /**
   * Collection-wide statistics for the header stats line:
   * - items: total documents in the collection
   * - assets: viewable assets — leaf rows only, i.e. excluding parent
   *   containers that own page children (matches the item-card asset counts)
   * - pdfPages / images / audios: the same viewable assets split by media
   *   (`va.type`); a split PDF page is always stored as `type = 'pdf'`
   *   (see `splitPdfIntoPageAssets`), so the type column alone tells the
   *   media apart once containers are excluded
   * - ocr: distinct viewable assets with at least one extraction
   * - stt: distinct viewable assets with a non-empty transcription (same
   *   per-asset unit as `ocr`)
   * - embeddings: distinct viewable assets with a row in vec_assets
   * - ner: distinct viewable assets with a direct entity, or whose item has
   *   item-level entities (asset_id NULL)
   * - triples: distinct viewable assets with a direct triple, or whose item
   *   has item-level triples (asset_id NULL)
   */
  async getCollectionStats(collectionId: string): Promise<CollectionStats> {
    if (this.rawClient) {
      const rows = await this.rawClient.select<CollectionStatsRow>(
        `
          WITH viewable_assets AS (
            SELECT a.id, a.item_id, a.type AS type
              FROM assets a
             WHERE NOT EXISTS (
               SELECT 1 FROM assets child WHERE child.parent_asset_id = a.id
             )
          )
          SELECT
            (SELECT COUNT(*)
               FROM items i
              WHERE i.collection_id = ?
            ) AS items_count,
            (SELECT COUNT(*)
               FROM viewable_assets va
               JOIN items i ON i.id = va.item_id
              WHERE i.collection_id = ?
            ) AS assets_count,
            (SELECT COUNT(DISTINCT va.id)
               FROM viewable_assets va
               JOIN items i ON i.id = va.item_id
              WHERE i.collection_id = ?
                AND va.type <> 'text'
                AND EXISTS (
                  SELECT 1 FROM extractions e WHERE e.asset_id = va.id
                )
            ) AS ocr_count,
            (SELECT COUNT(DISTINCT va.id)
               FROM viewable_assets va
               JOIN items i ON i.id = va.item_id
              WHERE i.collection_id = ?
                AND EXISTS (
                  SELECT 1 FROM vec_assets v WHERE v.asset_id = va.id
                )
            ) AS embed_count,
            (SELECT COUNT(DISTINCT va.id)
               FROM viewable_assets va
               JOIN items i ON i.id = va.item_id
              WHERE i.collection_id = ?
                AND (
                  EXISTS (SELECT 1 FROM entities en WHERE en.asset_id = va.id)
                  OR EXISTS (
                    SELECT 1 FROM entities en
                    WHERE en.item_id = i.id AND en.asset_id IS NULL
                  )
                )
            ) AS ner_count,
            (SELECT COUNT(DISTINCT va.id)
               FROM viewable_assets va
               JOIN items i ON i.id = va.item_id
              WHERE i.collection_id = ?
                AND (
                  EXISTS (SELECT 1 FROM triples tr WHERE tr.asset_id = va.id)
                  OR EXISTS (
                    SELECT 1 FROM triples tr
                    WHERE tr.item_id = i.id AND tr.asset_id IS NULL
                  )
                )
            ) AS triples_count,
            (SELECT COUNT(*)
               FROM viewable_assets va
               JOIN items i ON i.id = va.item_id
              WHERE i.collection_id = ?
                AND va.type = 'pdf'
            ) AS pdf_pages_count,
            (SELECT COUNT(*)
               FROM viewable_assets va
               JOIN items i ON i.id = va.item_id
              WHERE i.collection_id = ?
                AND va.type = 'image'
            ) AS images_count,
            (SELECT COUNT(*)
               FROM viewable_assets va
               JOIN items i ON i.id = va.item_id
              WHERE i.collection_id = ?
                AND va.type = 'audio'
            ) AS audios_count,
            (SELECT COUNT(*)
               FROM viewable_assets va
               JOIN items i ON i.id = va.item_id
              WHERE i.collection_id = ?
                AND va.type = 'text'
            ) AS texts_count,
            (SELECT COUNT(DISTINCT va.id)
               FROM viewable_assets va
               JOIN items i ON i.id = va.item_id
              WHERE i.collection_id = ?
                AND EXISTS (
                  SELECT 1 FROM transcriptions t
                   WHERE t.asset_id = va.id
                     AND t.text_content IS NOT NULL AND TRIM(t.text_content) <> ''
                )
            ) AS stt_count
        `,
        [
          collectionId,
          collectionId,
          collectionId,
          collectionId,
          collectionId,
          collectionId,
          collectionId,
          collectionId,
          collectionId,
          collectionId,
          collectionId,
        ]
      )

      const row = rows[0] ?? ({} as CollectionStatsRow)
      return {
        items: Number(row.items_count ?? 0),
        assets: Number(row.assets_count ?? 0),
        ocr: Number(row.ocr_count ?? 0),
        embeddings: Number(row.embed_count ?? 0),
        ner: Number(row.ner_count ?? 0),
        triples: Number(row.triples_count ?? 0),
        pdfPages: Number(row.pdf_pages_count ?? 0),
        images: Number(row.images_count ?? 0),
        audios: Number(row.audios_count ?? 0),
        texts: Number(row.texts_count ?? 0),
        stt: Number(row.stt_count ?? 0),
      }
    }

    // Drizzle fallback (no raw client): one aggregate per statistic.
    // Leaf filter mirrors the raw query: assets that own page children are
    // parent containers and never count.
    const leafFilter = sql`NOT EXISTS (
      SELECT 1 FROM assets child WHERE child.parent_asset_id = ${assets.id}
    )`
    const [
      itemsRows,
      assetsRows,
      ocrRows,
      embedRows,
      nerRows,
      triplesRows,
      pdfPagesRows,
      imagesRows,
      audiosRows,
      textsRows,
      sttRows,
    ] = await Promise.all([
      this.db
        .select({ count: sql<number>`count(*)` })
        .from(items)
        .where(eq(items.collectionId, collectionId)),
      this.db
        .select({ count: sql<number>`count(*)` })
        .from(assets)
        .innerJoin(items, eq(assets.itemId, items.id))
        .where(and(eq(items.collectionId, collectionId), leafFilter)),
      this.db
        .select({ count: sql<number>`count(*)` })
        .from(assets)
        .innerJoin(items, eq(assets.itemId, items.id))
        .where(
          and(
            eq(items.collectionId, collectionId),
            leafFilter,
            sql`${assets.type} <> 'text'`,
            sql`EXISTS (SELECT 1 FROM extractions e WHERE e.asset_id = ${assets.id})`
          )
        ),
      this.db
        .select({ count: sql<number>`count(*)` })
        .from(assets)
        .innerJoin(items, eq(assets.itemId, items.id))
        .where(
          and(
            eq(items.collectionId, collectionId),
            leafFilter,
            sql`EXISTS (SELECT 1 FROM vec_assets v WHERE v.asset_id = ${assets.id})`
          )
        ),
      this.db
        .select({ count: sql<number>`count(*)` })
        .from(assets)
        .innerJoin(items, eq(assets.itemId, items.id))
        .where(
          and(
            eq(items.collectionId, collectionId),
            leafFilter,
            sql`(
              EXISTS (SELECT 1 FROM entities en WHERE en.asset_id = ${assets.id})
              OR EXISTS (
                SELECT 1 FROM entities en
                WHERE en.item_id = ${items.id} AND en.asset_id IS NULL
              )
            )`
          )
        ),
      this.db
        .select({ count: sql<number>`count(*)` })
        .from(assets)
        .innerJoin(items, eq(assets.itemId, items.id))
        .where(
          and(
            eq(items.collectionId, collectionId),
            leafFilter,
            sql`(
              EXISTS (SELECT 1 FROM triples tr WHERE tr.asset_id = ${assets.id})
              OR EXISTS (
                SELECT 1 FROM triples tr
                WHERE tr.item_id = ${items.id} AND tr.asset_id IS NULL
              )
            )`
          )
        ),
      this.db
        .select({ count: sql<number>`count(*)` })
        .from(assets)
        .innerJoin(items, eq(assets.itemId, items.id))
        .where(and(eq(items.collectionId, collectionId), leafFilter, eq(assets.type, 'pdf'))),
      this.db
        .select({ count: sql<number>`count(*)` })
        .from(assets)
        .innerJoin(items, eq(assets.itemId, items.id))
        .where(and(eq(items.collectionId, collectionId), leafFilter, eq(assets.type, 'image'))),
      this.db
        .select({ count: sql<number>`count(*)` })
        .from(assets)
        .innerJoin(items, eq(assets.itemId, items.id))
        .where(and(eq(items.collectionId, collectionId), leafFilter, eq(assets.type, 'audio'))),
      this.db
        .select({ count: sql<number>`count(*)` })
        .from(assets)
        .innerJoin(items, eq(assets.itemId, items.id))
        .where(and(eq(items.collectionId, collectionId), leafFilter, eq(assets.type, 'text'))),
      this.db
        .select({ count: sql<number>`count(*)` })
        .from(assets)
        .innerJoin(items, eq(assets.itemId, items.id))
        .where(
          and(
            eq(items.collectionId, collectionId),
            leafFilter,
            sql`EXISTS (
              SELECT 1 FROM transcriptions t
               WHERE t.asset_id = ${assets.id}
                 AND t.text_content IS NOT NULL AND TRIM(t.text_content) <> ''
            )`
          )
        ),
    ])

    return {
      items: Number(itemsRows[0]?.count ?? 0),
      assets: Number(assetsRows[0]?.count ?? 0),
      ocr: Number(ocrRows[0]?.count ?? 0),
      embeddings: Number(embedRows[0]?.count ?? 0),
      ner: Number(nerRows[0]?.count ?? 0),
      triples: Number(triplesRows[0]?.count ?? 0),
      pdfPages: Number(pdfPagesRows[0]?.count ?? 0),
      images: Number(imagesRows[0]?.count ?? 0),
      audios: Number(audiosRows[0]?.count ?? 0),
      texts: Number(textsRows[0]?.count ?? 0),
      stt: Number(sttRows[0]?.count ?? 0),
    }
  }

  async getCorpusStats(): Promise<CorpusStats> {
    if (this.rawClient) {
      const rows = await this.rawClient.select<CorpusStatsRow>(`
          WITH
          -- One pass over the text and one over the viewable files: each file
          -- is classified once and the counts are sums of its flags. The
          -- earlier shape re-ran the viewable_assets CTE for every count and
          -- read every extraction three times, 3.4 s at 200k pages. No
          -- semicolons in this statement, comments included: db_select
          -- rejects any.
          extraction_text AS (
            SELECT e.asset_id,
                   MAX(e.method = 'native' AND TRIM(e.text_content) <> '') AS has_native,
                   -- OCR-derived text: any extraction method other than 'native'.
                   MAX(e.method <> 'native' AND TRIM(e.text_content) <> '') AS has_ocr
              FROM extractions e
             WHERE e.text_content IS NOT NULL
             GROUP BY e.asset_id
          ),
          transcription_text AS (
            SELECT t.asset_id, 1 AS has_stt
              FROM transcriptions t
             WHERE t.text_content IS NOT NULL AND TRIM(t.text_content) <> ''
             GROUP BY t.asset_id
          ),
          viewable_assets AS (
            SELECT a.id, a.type AS type,
                   COALESCE(et.has_native, 0) AS has_native,
                   COALESCE(et.has_ocr, 0) AS has_ocr,
                   COALESCE(tt.has_stt, 0) AS has_stt,
                   EXISTS (SELECT 1 FROM vec_assets v WHERE v.asset_id = a.id) AS has_vec
              FROM assets a
              LEFT JOIN extraction_text et ON et.asset_id = a.id
              LEFT JOIN transcription_text tt ON tt.asset_id = a.id
             WHERE NOT EXISTS (
               SELECT 1 FROM assets child WHERE child.parent_asset_id = a.id
             )
          ),
          classified AS (
            SELECT va.*,
                   -- OCR universe: a viewable IMAGE, or a viewable PDF page with
                   -- no non-empty native text layer (a scanned page). A page not
                   -- yet checked for a native layer counts as scanned.
                   (va.type = 'image' OR (va.type = 'pdf' AND NOT va.has_native)) AS in_ocr_universe,
                   -- STT universe: a viewable AUDIO file.
                   (va.type = 'audio') AS in_stt_universe,
                   -- Texto: any non-empty text, native, OCR or transcription alike.
                   (va.has_native OR va.has_ocr OR va.has_stt) AS has_text
              FROM viewable_assets va
          ),
          totals AS (
            SELECT COALESCE(SUM(in_ocr_universe AND has_ocr), 0) AS ocr_count,
                   COALESCE(SUM(in_ocr_universe), 0) AS ocr_universe_count,
                   COALESCE(SUM(in_stt_universe AND has_stt), 0) AS stt_count,
                   COALESCE(SUM(in_stt_universe), 0) AS stt_universe_count,
                   COALESCE(SUM(has_text), 0) AS text_count,
                   COUNT(*) AS text_universe_count,
                   -- Embeddings: a vector without text must never count.
                   COALESCE(SUM(has_text AND has_vec), 0) AS embed_count
              FROM classified
          )
          SELECT
            (SELECT COUNT(*) FROM collections) AS collections_count,
            (SELECT COUNT(*) FROM items) AS items_count,
            totals.*,
            (SELECT COUNT(*)
               FROM processing_tasks pt
              WHERE pt.kind = 'ocr'
                AND pt.state NOT IN ('succeeded', 'failed', 'skipped', 'cancelled')
            ) AS pending_ocr_count,
            (SELECT COUNT(*)
               FROM processing_tasks pt
              WHERE pt.kind = 'embedding'
                AND pt.state NOT IN ('succeeded', 'failed', 'skipped', 'cancelled', 'blocked')
            ) AS pending_embed_count,
            (SELECT COUNT(*)
               FROM processing_tasks pt
              WHERE pt.kind = 'embedding'
                AND pt.state = 'blocked'
                AND pt.outcome IN ('configuration_changed', 'source_unstable')
            ) AS paused_embed_count
            FROM totals
        `)

      const row = rows[0] ?? ({} as CorpusStatsRow)
      return {
        collections: Number(row.collections_count ?? 0),
        items: Number(row.items_count ?? 0),
        ocr: Number(row.ocr_count ?? 0),
        ocrUniverse: Number(row.ocr_universe_count ?? 0),
        stt: Number(row.stt_count ?? 0),
        sttUniverse: Number(row.stt_universe_count ?? 0),
        text: Number(row.text_count ?? 0),
        textUniverse: Number(row.text_universe_count ?? 0),
        embeddings: Number(row.embed_count ?? 0),
        pendingOcr: Number(row.pending_ocr_count ?? 0),
        pendingEmbeddings: Number(row.pending_embed_count ?? 0),
        pausedEmbeddings: Number(row.paused_embed_count ?? 0),
      }
    }

    // Drizzle fallback (no raw client): one aggregate per statistic, each an
    // EXISTS predicate over individual viewable (leaf) assets — file
    // granularity, mirroring the raw path's asset-level CTEs above without
    // reproducing them verbatim.
    const leafFilter = sql`NOT EXISTS (
      SELECT 1 FROM assets child WHERE child.parent_asset_id = ${assets.id}
    )`
    const nativeTextExists = sql`
      EXISTS (
        SELECT 1 FROM extractions e
         WHERE e.asset_id = ${assets.id}
           AND e.method = 'native'
           AND e.text_content IS NOT NULL AND TRIM(e.text_content) <> ''
      )
    `
    // OCR universe: an image asset, or a PDF asset with no non-empty native
    // text layer (mirrors ocr_universe_assets in the raw path above).
    const ocrUniversePredicate = sql`(
      ${assets.type} = 'image'
      OR (${assets.type} = 'pdf' AND NOT ${nativeTextExists})
    )`
    const ocrTextExists = sql`
      EXISTS (
        SELECT 1 FROM extractions e
         WHERE e.asset_id = ${assets.id}
           AND e.method <> 'native'
           AND e.text_content IS NOT NULL AND TRIM(e.text_content) <> ''
      )
    `
    const transcriptionTextExists = sql`
      EXISTS (
        SELECT 1 FROM transcriptions t
         WHERE t.asset_id = ${assets.id}
           AND t.text_content IS NOT NULL AND TRIM(t.text_content) <> ''
      )
    `
    const anyExtractionTextExists = sql`
      EXISTS (
        SELECT 1 FROM extractions e
         WHERE e.asset_id = ${assets.id}
           AND e.text_content IS NOT NULL AND TRIM(e.text_content) <> ''
      )
    `
    const vecAssetExists = sql`EXISTS (SELECT 1 FROM vec_assets v WHERE v.asset_id = ${assets.id})`
    const textExists = sql`(${anyExtractionTextExists} OR ${transcriptionTextExists})`
    const ocrPredicate = and(leafFilter, ocrUniversePredicate, ocrTextExists)
    const ocrUniverseFilter = and(leafFilter, ocrUniversePredicate)
    const sttPredicate = and(leafFilter, eq(assets.type, 'audio'), transcriptionTextExists)
    const sttUniverseFilter = and(leafFilter, eq(assets.type, 'audio'))
    const textPredicate = and(leafFilter, textExists)
    const embedPredicate = and(leafFilter, vecAssetExists, textExists)

    const [
      collectionsRows,
      itemsRows,
      ocrRows,
      ocrUniverseRows,
      sttRows,
      sttUniverseRows,
      textRows,
      textUniverseRows,
      embedRows,
      pendingOcrRows,
      pendingEmbedRows,
      pausedEmbedRows,
    ] = await Promise.all([
      this.db.select({ count: sql<number>`count(*)` }).from(collections),
      this.db.select({ count: sql<number>`count(*)` }).from(items),
      this.db
        .select({ count: sql<number>`count(*)` })
        .from(assets)
        .where(ocrPredicate),
      this.db
        .select({ count: sql<number>`count(*)` })
        .from(assets)
        .where(ocrUniverseFilter),
      this.db
        .select({ count: sql<number>`count(*)` })
        .from(assets)
        .where(sttPredicate),
      this.db
        .select({ count: sql<number>`count(*)` })
        .from(assets)
        .where(sttUniverseFilter),
      this.db
        .select({ count: sql<number>`count(*)` })
        .from(assets)
        .where(textPredicate),
      this.db
        .select({ count: sql<number>`count(*)` })
        .from(assets)
        .where(leafFilter),
      this.db
        .select({ count: sql<number>`count(*)` })
        .from(assets)
        .where(embedPredicate),
      this.db
        .select({ count: sql<number>`count(*)` })
        .from(processingTasks)
        .where(
          and(
            eq(processingTasks.kind, 'ocr'),
            sql`${processingTasks.state} NOT IN ('succeeded', 'failed', 'skipped', 'cancelled')`
          )
        ),
      this.db
        .select({ count: sql<number>`count(*)` })
        .from(processingTasks)
        .where(
          and(
            eq(processingTasks.kind, 'embedding'),
            sql`${processingTasks.state} NOT IN ('succeeded', 'failed', 'skipped', 'cancelled', 'blocked')`
          )
        ),
      this.db
        .select({ count: sql<number>`count(*)` })
        .from(processingTasks)
        .where(
          and(
            eq(processingTasks.kind, 'embedding'),
            eq(processingTasks.state, 'blocked'),
            inArray(processingTasks.outcome, ['configuration_changed', 'source_unstable'])
          )
        ),
    ])

    return {
      collections: Number(collectionsRows[0]?.count ?? 0),
      items: Number(itemsRows[0]?.count ?? 0),
      ocr: Number(ocrRows[0]?.count ?? 0),
      ocrUniverse: Number(ocrUniverseRows[0]?.count ?? 0),
      stt: Number(sttRows[0]?.count ?? 0),
      sttUniverse: Number(sttUniverseRows[0]?.count ?? 0),
      text: Number(textRows[0]?.count ?? 0),
      textUniverse: Number(textUniverseRows[0]?.count ?? 0),
      embeddings: Number(embedRows[0]?.count ?? 0),
      pendingOcr: Number(pendingOcrRows[0]?.count ?? 0),
      pendingEmbeddings: Number(pendingEmbedRows[0]?.count ?? 0),
      pausedEmbeddings: Number(pausedEmbedRows[0]?.count ?? 0),
    }
  }

  /**
   * The documents most recently worked on across the whole corpus, newest
   * first, each once, with what happened last and its collection's name — the
   * home overview's "Actividad reciente" panel. A document's own creation
   * counts as its import, so documents from before the process history
   * (migration 0061) still appear.
   */
  async findRecentActivity(limit: number): Promise<RecentActivityItem[]> {
    if (this.rawClient) {
      const marks = RECENT_ACTIVITY_PROCESSES.map(() => '?').join(', ')
      const rows = await this.rawClient.select<RecentActivityItemRow>(
        `WITH touched AS (
           SELECT a.item_id AS item_id, e.process AS process, e.created_at AS at
             FROM asset_process_events e
             JOIN assets a ON a.id = e.asset_id
            WHERE e.process IN (${marks})
           UNION ALL
           SELECT id, 'import', created_at FROM items
         ), ranked AS (
           SELECT item_id, process, at,
                  ROW_NUMBER() OVER (
                    PARTITION BY item_id ORDER BY at DESC, (process = 'import') ASC
                  ) AS rn
             FROM touched
         )
         SELECT i.id, i.title, i.collection_id, c.name AS collection_name,
                r.process, r.at AS activity_at
           FROM ranked r
           JOIN items i ON i.id = r.item_id
           JOIN collections c ON c.id = i.collection_id
          WHERE r.rn = 1
          ORDER BY r.at DESC, i.id DESC
          LIMIT ?`,
        [...RECENT_ACTIVITY_PROCESSES, limit]
      )

      return rows.map((row) => ({
        id: row.id,
        title: row.title,
        collectionId: row.collection_id,
        collectionName: row.collection_name,
        process: row.process,
        activityAt: row.activity_at,
      }))
    }

    // Without the raw client there is no process history to read: imports only.
    const rows = await this.db
      .select({
        id: items.id,
        title: items.title,
        collectionId: items.collectionId,
        collectionName: collections.name,
        createdAt: items.createdAt,
      })
      .from(items)
      .innerJoin(collections, eq(items.collectionId, collections.id))
      .orderBy(desc(items.createdAt), desc(items.id))
      .limit(limit)
    return rows.map(({ createdAt, ...row }) => ({
      ...row,
      process: 'import',
      activityAt: createdAt,
    }))
  }

  /**
   * The item this collection already holds for this exact source file — same
   * path (compared without case, as Windows does), size and modification
   * time — or null. Importing that file again would only duplicate it.
   */
  async findImportedFromSource(
    collectionId: string,
    source: { originalPath: string; sizeBytes: number; modifiedAt: number | null }
  ): Promise<string | null> {
    if (!this.rawClient) return null

    const rows = await this.rawClient.select<{ id: string }>(
      `SELECT id FROM items
        WHERE collection_id = ?
          AND lower(json_extract(metadata, '$.__entropia_file_metadata.originalPath')) = lower(?)
          AND json_extract(metadata, '$.__entropia_file_metadata.sizeBytes') = ?
          AND json_extract(metadata, '$.__entropia_file_metadata.modifiedAt') IS ?
        LIMIT 1`,
      [collectionId, source.originalPath, source.sizeBytes, source.modifiedAt]
    )
    return rows[0]?.id ?? null
  }

  /**
   * The item this collection already holds as a copy of one web capture, read
   * from the `__entropia_web_capture` provenance a copy is written with, or null.
   * The capture id is a bound parameter, never part of the SQL.
   */
  async findByWebCapture(
    collectionId: string,
    captureId: string
  ): Promise<{ id: string; title: string } | null> {
    if (!this.rawClient || !captureId) return null

    const rows = await this.rawClient.select<{ id: string; title: string }>(
      `SELECT id, title FROM items
        WHERE collection_id = ?
          AND json_extract(metadata, '$.__entropia_web_capture.captureId') = ?
        ORDER BY created_at, id
        LIMIT 1`,
      [collectionId, captureId]
    )
    return rows[0] ?? null
  }

  async findById(id: string): Promise<Item | null> {
    const rows = await this.db.select().from(items).where(eq(items.id, id))

    return rows[0] ?? null
  }

  async update(id: string, data: Partial<Pick<NewItem, 'title' | 'metadata'>>): Promise<Item> {
    const rows = await this.db
      .update(items)
      .set({ ...data, updatedAt: Date.now() })
      .where(eq(items.id, id))
      .returning()

    return rows[0]!
  }

  async delete(id: string): Promise<void> {
    await this.db.delete(items).where(eq(items.id, id))
  }

  /**
   * Delete an item and ALL its associated data in a single atomic transaction.
   * This is used when the last asset of an item is removed — the item becomes
   * an orphan and should be fully cleaned up.
   *
   * Cleanup order (dependencies first):
   * 1. Extractions (FK → assets)
   * 2. Assets (FK → items)
   * 3. Entities (FK → items)
   * 4. Triples (FK → items)
   * 5. Asset embeddings (item_id in vec_assets, only when that table exists)
   * 6. The item's own FTS row, by rowid (contentless_delete=1, 0034)
   * 7. Notes (FK → items)
   * 8. Item itself
   *
   * The item's collection is never touched, not even when this was its last
   * item: an emptied collection stays until the owner deletes it explicitly.
   *
   * The database command owns the transaction and rolls back a failing
   * statement itself, so the repo never sends BEGIN/COMMIT/ROLLBACK and every
   * value travels bound instead of interpolated into the SQL.
   *
   * @throws Error if rawClient is not available
   * @throws Error if the transaction fails
   */
  async deleteWithCascade(id: string): Promise<void> {
    const rawClient = this.rawClient
    if (!rawClient?.executeTransaction) {
      throw new Error('deleteWithCascade requires a rawClient for transactional execution')
    }

    // The embedding table is optional: join its cleanup to the transaction only
    // when it exists, so the delete never fails on a missing virtual table.
    const vecAssetsExists =
      (
        await rawClient.select<{ name: string }>(
          "SELECT name FROM sqlite_master WHERE type = 'table' AND name = 'vec_assets'",
          []
        )
      ).length > 0

    const statements: Array<{ sql: string; params: unknown[] }> = [
      {
        sql: 'DELETE FROM extractions WHERE asset_id IN (SELECT id FROM assets WHERE item_id = ?)',
        params: [id],
      },
      {
        sql: 'DELETE FROM layouts WHERE asset_id IN (SELECT id FROM assets WHERE item_id = ?)',
        params: [id],
      },
      {
        sql: "DELETE FROM llm_results WHERE (target_type = 'asset' OR target_type = 'unknown') AND target_id IN (SELECT id FROM assets WHERE item_id = ?)",
        params: [id],
      },
      {
        sql: "DELETE FROM llm_results WHERE target_id = ? AND (target_type = 'item' OR target_type = 'unknown')",
        params: [id],
      },
      { sql: 'DELETE FROM assets WHERE item_id = ?', params: [id] },
      { sql: 'DELETE FROM entities WHERE item_id = ?', params: [id] },
      { sql: 'DELETE FROM triples WHERE item_id = ?', params: [id] },
      { sql: 'DELETE FROM notes WHERE item_id = ?', params: [id] },
      {
        sql: 'DELETE FROM fts_items WHERE rowid IN (SELECT rowid FROM items WHERE id = ?)',
        params: [id],
      },
      { sql: 'DELETE FROM items WHERE id = ?', params: [id] },
    ]
    if (vecAssetsExists) {
      statements.push({ sql: 'DELETE FROM vec_assets WHERE item_id = ?', params: [id] })
    }

    try {
      await rawClient.executeTransaction(statements)
    } catch (e) {
      throw new Error(
        `Failed to delete item cascade for ${id}: ${e instanceof Error ? e.message : String(e)}`,
        { cause: e }
      )
    }

    this.ftsRepo?.forgetVocabulary()
  }

  /**
   * Search items by text.
   * - If a rawClient was provided (FTS5 available), tries FTS5 first.
   *   If FTS5 returns results, fetches those items from Drizzle and returns them.
   * - Falls back to SQL LIKE on title and metadata if FTS5 is unavailable or returns nothing.
   */
  async searchByText(collectionId: string, query: string): Promise<Item[]> {
    // Try FTS5 first if rawClient is available
    if (this.ftsRepo && query.trim()) {
      const ftsResults = await this.ftsRepo.search(query, 50)
      if (ftsResults.length > 0) {
        // Fetch the actual items from Drizzle using the IDs returned by FTS5
        const ids = ftsResults.map((r) => r.itemId)
        const rows = await this.db
          .select()
          .from(items)
          .where(
            and(
              eq(items.collectionId, collectionId),
              // Filter to items whose IDs are in the FTS5 result set
              // We use an OR chain over all matched IDs
              ids.length === 1 ? eq(items.id, ids[0]!) : or(...ids.map((id) => eq(items.id, id)))!
            )
          )
          .orderBy(asc(items.title), asc(items.id))

        return rows
      }
    }

    // Fallback: SQL LIKE on title and metadata
    const pattern = `%${query}%`
    return this.db
      .select()
      .from(items)
      .where(
        and(
          eq(items.collectionId, collectionId),
          or(like(items.title, pattern), like(items.metadata, pattern))
        )
      )
      .orderBy(asc(items.title), asc(items.id))
  }

  /**
   * FTS5-based search. Returns FtsResult[] with itemId and rank.
   * Requires a rawClient (DbClient) to be provided at construction time.
   * Returns empty array if no rawClient or empty query.
   */
  async searchByFts5(query: string, _collectionId?: string): Promise<FtsResult[]> {
    if (!this.ftsRepo || !query.trim()) return []
    return this.ftsRepo.search(query, 50)
  }

  /**
   * Search items across ALL collections.
   * Tries FTS5 first, falls back to SQL LIKE on title and metadata.
   */
  async searchGlobal(query: string, limit = 20): Promise<Item[]> {
    if (!query.trim()) return []

    // Try FTS5 first
    if (this.ftsRepo) {
      const ftsResults = await this.ftsRepo.search(query, limit)
      if (ftsResults.length > 0) {
        const ids = ftsResults.map((r) => r.itemId)
        const rows = await this.db
          .select()
          .from(items)
          .where(
            ids.length === 1 ? eq(items.id, ids[0]!) : or(...ids.map((id) => eq(items.id, id)))!
          )
        // Keep FTS's BM25 order: the best match first, not the first title.
        const position = new Map(ids.map((id, index) => [id, index]))
        return rows.sort(
          (a, b) =>
            (position.get(a.id) ?? Number.MAX_SAFE_INTEGER) -
            (position.get(b.id) ?? Number.MAX_SAFE_INTEGER)
        )
      }
    }

    // Fallback: SQL LIKE on title and metadata
    const pattern = `%${query}%`
    return this.db
      .select()
      .from(items)
      .where(or(like(items.title, pattern), like(items.metadata, pattern)))
      .orderBy(asc(items.title), asc(items.id))
      .limit(limit)
  }
}
