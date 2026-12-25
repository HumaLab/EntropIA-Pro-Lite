import { DatabaseSync } from 'node:sqlite'
import { readFileSync } from 'node:fs'
import { fileURLToPath } from 'node:url'
import { dirname, resolve } from 'node:path'
import { describe, it, expect, vi, beforeEach } from 'vitest'
import { SQLiteSyncDialect } from 'drizzle-orm/sqlite-core/dialect'
import type { SQL } from 'drizzle-orm'
import { AssetRepo } from './asset.repo'
import { ItemRepo } from './item.repo'
import type { ItemCursor, ItemPage } from './item.repo'
import { FtsRepo, compileCardSearchQuery } from './fts.repo'
import type { DrizzleClient } from '../types'
import type { DbClient } from '../types'

// Helper: create a chainable mock that resolves with the given value
function createChainMock(resolveValue: unknown = []) {
  const chain: Record<string, ReturnType<typeof vi.fn>> = {}

  const createProxy = (): unknown =>
    new Proxy(() => {}, {
      apply: () => (resolveValue instanceof Promise ? resolveValue : Promise.resolve(resolveValue)),
      get: (_target, prop) => {
        if (prop === 'then') {
          return (resolve: (v: unknown) => void) => resolve(resolveValue)
        }
        if (!chain[prop as string]) {
          chain[prop as string] = vi.fn().mockReturnValue(createProxy())
        }
        return chain[prop as string]
      },
    })

  return { proxy: createProxy(), chain }
}

function createMockDrizzle() {
  const selectMock = createChainMock([])
  const insertMock = createChainMock([])
  const updateMock = createChainMock([])
  const deleteMock = createChainMock([])

  const db = {
    select: vi.fn().mockReturnValue(selectMock.proxy),
    insert: vi.fn().mockReturnValue(insertMock.proxy),
    update: vi.fn().mockReturnValue(updateMock.proxy),
    delete: vi.fn().mockReturnValue(deleteMock.proxy),
  } as unknown as DrizzleClient

  return {
    db,
    mocks: {
      select: selectMock,
      insert: insertMock,
      update: updateMock,
      delete: deleteMock,
    },
  }
}

describe('ItemRepo', () => {
  let db: ReturnType<typeof createMockDrizzle>
  let repo: ItemRepo

  beforeEach(() => {
    db = createMockDrizzle()
    repo = new ItemRepo(db.db)
  })

  describe('create', () => {
    it('returns a locally-constructed item and inserts it without returning()', async () => {
      const valuesMock = vi.fn().mockResolvedValue(undefined)
      db.mocks.insert.chain['values'] = valuesMock

      const result = await repo.create({
        title: 'Test Document',
        collectionId: 'col-1',
      })

      expect(valuesMock).toHaveBeenCalledOnce()
      expect(valuesMock.mock.calls[0]?.[0]).toEqual(result)
      expect(typeof result.id).toBe('string')
      expect(result.title).toBe('Test Document')
      expect(result.collectionId).toBe('col-1')
      expect(result.metadata).toBeNull()
      expect(typeof result.createdAt).toBe('number')
      expect(typeof result.updatedAt).toBe('number')
    })

    it('includes metadata when provided', async () => {
      const meta = JSON.stringify({ author: 'Jane' })
      const valuesMock = vi.fn().mockResolvedValue(undefined)
      db.mocks.insert.chain['values'] = valuesMock

      const result = await repo.create({
        title: 'With Metadata',
        collectionId: 'col-1',
        metadata: meta,
      })

      expect(valuesMock).toHaveBeenCalledOnce()
      expect(valuesMock.mock.calls[0]?.[0]).toEqual(result)
      expect(result.metadata).toBe(meta)
    })

    it('uses raw client INSERT when provided', async () => {
      const rawExecuteMock = vi.fn().mockResolvedValue({ rowsAffected: 1 })
      const rawClient = {
        execute: rawExecuteMock,
        select: vi.fn().mockResolvedValue([{ id: 'col-raw' }]),
      } as unknown as DbClient
      const repo2 = new ItemRepo(db.db, rawClient)

      const result = await repo2.create({
        title: 'Raw Insert',
        collectionId: 'col-raw',
        metadata: null,
      })

      expect(rawExecuteMock).toHaveBeenCalledOnce()
      expect(rawExecuteMock).toHaveBeenCalledWith(
        'INSERT INTO items (id, title, collection_id, metadata, created_at, updated_at) VALUES (?, ?, ?, ?, ?, ?)',
        [
          result.id,
          result.title,
          result.collectionId,
          result.metadata,
          result.createdAt,
          result.updatedAt,
        ]
      )
      expect(db.db.insert).not.toHaveBeenCalled()
    })

    it('throws when collection does not exist (raw client)', async () => {
      const rawExecuteMock = vi.fn().mockResolvedValue({ rowsAffected: 1 })
      const rawClient = {
        execute: rawExecuteMock,
        select: vi.fn().mockResolvedValue([]),
      } as unknown as DbClient
      const repo2 = new ItemRepo(db.db, rawClient)

      await expect(
        repo2.create({
          title: 'Orphan Item',
          collectionId: 'non-existent-col',
          metadata: null,
        })
      ).rejects.toThrow('collection "non-existent-col" does not exist')

      expect(rawExecuteMock).not.toHaveBeenCalled()
    })
  })

  describe('findByCollection', () => {
    it('returns empty array when collection has no items', async () => {
      const result = await repo.findByCollection('empty-col')
      expect(result).toEqual([])
    })

    it('returns items for a specific collection', async () => {
      const items = [
        {
          id: 'i1',
          title: 'Doc A',
          collectionId: 'col-1',
          metadata: null,
          createdAt: 100,
          updatedAt: 200,
        },
        {
          id: 'i2',
          title: 'Doc B',
          collectionId: 'col-1',
          metadata: null,
          createdAt: 150,
          updatedAt: 250,
        },
      ]

      const selectResult = createChainMock(items)
      ;(db.db.select as ReturnType<typeof vi.fn>).mockReturnValue(selectResult.proxy)

      const result = await repo.findByCollection('col-1')
      expect(result).toEqual(items)
      expect(result).toHaveLength(2)
      expect(selectResult.chain['orderBy']).toHaveBeenCalledOnce()
    })
  })

  describe('findCardSummariesByCollection', () => {
    it('uses one raw query for item card summaries with asset counts and primary asset fields', async () => {
      const rawSelectMock = vi.fn().mockResolvedValue([
        {
          id: 'item-1',
          title: 'Doc A',
          collection_id: 'col-1',
          metadata: null,
          created_at: 100,
          updated_at: 200,
          asset_count: 2,
          pdf_page_count: 0,
          image_count: 2,
          audio_count: 0,
          primary_asset_id: 'asset-image-1',
          primary_asset_path: '/assets/doc-a.jpg',
          primary_asset_type: 'image',
        },
      ])
      const rawClient = {
        execute: vi.fn().mockResolvedValue({ rowsAffected: 0 }),
        executeBatch: vi.fn().mockResolvedValue(undefined),
        select: rawSelectMock,
      } as unknown as DbClient
      const repoWithRaw = new ItemRepo(db.db, rawClient)

      const result = await repoWithRaw.findCardSummariesByCollection('col-1')

      expect(rawSelectMock).toHaveBeenCalledOnce()
      expect(rawSelectMock.mock.calls[0]?.[0]).toContain('AS asset_count')
      expect(rawSelectMock.mock.calls[0]?.[0]).toContain('AS pdf_page_count')
      expect(rawSelectMock.mock.calls[0]?.[0]).toContain('AS image_count')
      expect(rawSelectMock.mock.calls[0]?.[0]).toContain('AS audio_count')
      expect(rawSelectMock.mock.calls[0]?.[0]).toContain('LEFT JOIN assets pa')
      expect(rawSelectMock.mock.calls[0]?.[0]).toContain('NOT EXISTS')
      expect(rawSelectMock.mock.calls[0]?.[0]).toContain('child.parent_asset_id = leaf.id')
      expect(rawSelectMock.mock.calls[0]?.[0]).toContain('p.parent_asset_id IS NULL')
      // Documents are read one imported directory at a time, so the ordering
      // puts the group first and the document name second.
      expect(rawSelectMock.mock.calls[0]?.[0]).toContain('MIN(g.imported_at)')
      expect(rawSelectMock.mock.calls[0]?.[0]).toContain('i.title COLLATE NOCASE ASC')
      expect(rawSelectMock.mock.calls[0]?.[1]).toEqual(['col-1'])
      expect(db.db.select).not.toHaveBeenCalled()
      expect(result).toEqual([
        {
          id: 'item-1',
          title: 'Doc A',
          collectionId: 'col-1',
          metadata: null,
          createdAt: 100,
          updatedAt: 200,
          assetCount: 2,
          pdfPageCount: 0,
          imageCount: 2,
          audioCount: 0,
          primaryAssetId: 'asset-image-1',
          primaryAssetPath: '/assets/doc-a.jpg',
          primaryAssetType: 'image',
          sourceDir: null,
        },
      ])
    })

    it('uses existing text search results to filter summary queries when searching', async () => {
      const rawSelectMock = vi.fn().mockResolvedValue([])
      const rawClient = {
        execute: vi.fn().mockResolvedValue({ rowsAffected: 0 }),
        executeBatch: vi.fn().mockResolvedValue(undefined),
        select: rawSelectMock,
      } as unknown as DbClient
      const repoWithRaw = new ItemRepo(db.db, rawClient)
      vi.spyOn(repoWithRaw, 'searchByText').mockResolvedValue([
        {
          id: 'item-match',
          title: 'Acta con texto OCR',
          collectionId: 'col-1',
          metadata: null,
          createdAt: 100,
          updatedAt: 200,
        },
      ])

      await repoWithRaw.findCardSummariesByCollection('col-1', 'acta')

      expect(repoWithRaw.searchByText).toHaveBeenCalledWith('col-1', 'acta')
      expect(rawSelectMock.mock.calls[0]?.[0]).toContain('i.id IN (?)')
      expect(rawSelectMock.mock.calls[0]?.[1]).toEqual(['item-match'])
    })
  })

  describe('findById', () => {
    it('returns null when item not found', async () => {
      const selectResult = createChainMock([])
      ;(db.db.select as ReturnType<typeof vi.fn>).mockReturnValue(selectResult.proxy)

      const result = await repo.findById('non-existent')
      expect(result).toBeNull()
    })

    it('returns the item when found', async () => {
      const item = {
        id: 'found-1',
        title: 'Found Item',
        collectionId: 'col-1',
        metadata: null,
        createdAt: 1,
        updatedAt: 2,
      }
      const selectResult = createChainMock([item])
      ;(db.db.select as ReturnType<typeof vi.fn>).mockReturnValue(selectResult.proxy)

      const result = await repo.findById('found-1')
      expect(result).toEqual(item)
      expect(result!.id).toBe('found-1')
    })
  })

  describe('update', () => {
    it('returns updated item with new title and updatedAt', async () => {
      const updated = {
        id: 'u1',
        title: 'New Title',
        collectionId: 'col-1',
        metadata: null,
        createdAt: 100,
        updatedAt: 999,
      }

      const returningMock = vi.fn().mockResolvedValue([updated])
      const whereMock = vi.fn().mockReturnValue({ returning: returningMock })
      const setMock = vi.fn().mockReturnValue({ where: whereMock })
      db.mocks.update.chain['set'] = setMock

      const result = await repo.update('u1', { title: 'New Title' })
      expect(result).toEqual(updated)
      expect(result.title).toBe('New Title')
    })

    it('updates metadata field', async () => {
      const newMeta = JSON.stringify({ tags: ['important'] })
      const updated = {
        id: 'u2',
        title: 'Same',
        collectionId: 'col-1',
        metadata: newMeta,
        createdAt: 100,
        updatedAt: 999,
      }

      const returningMock = vi.fn().mockResolvedValue([updated])
      const whereMock = vi.fn().mockReturnValue({ returning: returningMock })
      const setMock = vi.fn().mockReturnValue({ where: whereMock })
      db.mocks.update.chain['set'] = setMock

      const result = await repo.update('u2', { metadata: newMeta })
      expect(result.metadata).toBe(newMeta)
    })
  })

  describe('delete', () => {
    it('completes without error', async () => {
      await expect(repo.delete('del-1')).resolves.toBeUndefined()
    })
  })

  describe('deleteWithCascade', () => {
    it('throws when rawClient is not provided', async () => {
      const repoNoRaw = new ItemRepo(db.db)
      await expect(repoNoRaw.deleteWithCascade('item-1')).rejects.toThrow(
        'deleteWithCascade requires a rawClient'
      )
    })

    it('executes one parameterized transaction for core tables', async () => {
      const executeTransaction = vi.fn().mockResolvedValue(undefined)
      const rawClient = {
        execute: vi.fn().mockResolvedValue({ rowsAffected: 1 }),
        executeBatch: vi.fn().mockResolvedValue(undefined),
        executeTransaction,
        select: vi.fn().mockResolvedValue([]),
      } as unknown as DbClient
      const repoWithRaw = new ItemRepo(db.db, rawClient)

      await repoWithRaw.deleteWithCascade('item-1')

      expect(executeTransaction).toHaveBeenCalledOnce()
      const statements = executeTransaction.mock.calls[0]?.[0] as Array<{
        sql: string
        params: unknown[]
      }>
      const sql = statements.map((statement) => statement.sql).join('\n')
      // The command holds the transaction; each entry is a single statement.
      expect(sql).not.toContain('BEGIN')
      expect(sql).not.toContain('COMMIT')
      expect(statements.every((statement) => !statement.sql.includes(';'))).toBe(true)
      expect(sql).toContain('DELETE FROM extractions')
      expect(sql).toContain('DELETE FROM layouts')
      expect(sql).toContain('DELETE FROM llm_results')
      expect(sql).toContain('DELETE FROM assets')
      expect(sql).toContain('DELETE FROM entities')
      expect(sql).toContain('DELETE FROM triples')
      expect(sql).toContain('DELETE FROM notes')
      expect(sql).toContain('DELETE FROM items')
      // Deleting documents never deletes their collection: the owner deletes
      // collections explicitly (odd/tasks/macos-lite-1.3.0-followups.md).
      expect(sql).not.toContain('DELETE FROM collections')
      // Optional tables should NOT be in the batch
      expect(sql).not.toContain('DELETE FROM vec_items')
      expect(sql).not.toContain('DELETE FROM embeddings_fallback')
      expect(sql).not.toContain('DELETE FROM fts_index')
      // The item's own index row leaves by rowid inside the same transaction.
      expect(sql).toContain('DELETE FROM fts_items WHERE rowid IN (SELECT rowid FROM items WHERE')
      // Ids travel bound, never interpolated into the SQL.
      expect(statements.some((statement) => statement.sql.includes('item-1'))).toBe(false)
      expect(statements.some((statement) => statement.params.includes('item-1'))).toBe(true)
    })

    it('deletes vec_assets inside the transaction when the table exists', async () => {
      const executeTransaction = vi.fn().mockResolvedValue(undefined)
      const select = vi
        .fn()
        .mockImplementation(async (sql: string) =>
          sql.includes('sqlite_master') ? [{ name: 'vec_assets' }] : []
        )
      const rawClient = {
        execute: vi.fn().mockResolvedValue({ rowsAffected: 0 }),
        executeBatch: vi.fn().mockResolvedValue(undefined),
        executeTransaction,
        select,
      } as unknown as DbClient
      const repoWithRaw = new ItemRepo(db.db, rawClient)

      await repoWithRaw.deleteWithCascade('item-1')

      const statements = executeTransaction.mock.calls[0]?.[0] as Array<{
        sql: string
        params: unknown[]
      }>
      const vecStatements = statements.filter((statement) => statement.sql.includes('vec_assets'))
      expect(vecStatements).toHaveLength(1)
      expect(vecStatements[0]?.sql).toBe('DELETE FROM vec_assets WHERE item_id = ?')
      expect(vecStatements[0]?.params).toEqual(['item-1'])
      expect(select).toHaveBeenCalledWith(
        "SELECT name FROM sqlite_master WHERE type = 'table' AND name = 'vec_assets'",
        []
      )
      // The embedding cleanup is part of the transaction, not a later execute.
      expect(rawClient.execute).not.toHaveBeenCalled()
    })

    it('skips vec_assets when the table does not exist', async () => {
      const executeTransaction = vi.fn().mockResolvedValue(undefined)
      const rawClient = {
        execute: vi.fn().mockResolvedValue({ rowsAffected: 0 }),
        executeBatch: vi.fn().mockResolvedValue(undefined),
        executeTransaction,
        select: vi.fn().mockResolvedValue([]),
      } as unknown as DbClient
      const repoWithRaw = new ItemRepo(db.db, rawClient)

      await repoWithRaw.deleteWithCascade('item-1')

      const statements = executeTransaction.mock.calls[0]?.[0] as Array<{
        sql: string
        params: unknown[]
      }>
      const sql = statements.map((statement) => statement.sql).join('\n')
      expect(sql).not.toContain('vec_assets')
      expect(rawClient.execute).not.toHaveBeenCalled()
    })

    it('rethrows error when the transaction fails', async () => {
      const executeTransaction = vi.fn().mockRejectedValue(new Error('constraint violation'))
      const rawClient = {
        execute: vi.fn().mockResolvedValue({ rowsAffected: 1 }),
        executeBatch: vi.fn(),
        executeTransaction,
        select: vi.fn().mockResolvedValue([]),
      } as unknown as DbClient
      const repoWithRaw = new ItemRepo(db.db, rawClient)

      await expect(repoWithRaw.deleteWithCascade('item-1')).rejects.toThrow(
        'Failed to delete item cascade for item-1: constraint violation'
      )
      // The command is atomic and rolls back server-side; the repo sends no ROLLBACK.
      expect(executeTransaction).toHaveBeenCalledOnce()
      expect(rawClient.executeBatch).not.toHaveBeenCalled()
    })

    it('binds an item ID with single quotes instead of interpolating it', async () => {
      const executeTransaction = vi.fn().mockResolvedValue(undefined)
      const rawClient = {
        execute: vi.fn().mockResolvedValue({ rowsAffected: 1 }),
        executeBatch: vi.fn(),
        executeTransaction,
        select: vi.fn().mockResolvedValue([]),
      } as unknown as DbClient
      const repoWithRaw = new ItemRepo(db.db, rawClient)

      await repoWithRaw.deleteWithCascade("item'; DROP TABLE items;--")

      const statements = executeTransaction.mock.calls[0]?.[0] as Array<{
        sql: string
        params: unknown[]
      }>
      expect(statements.some((statement) => statement.sql.includes("item'; DROP TABLE"))).toBe(
        false
      )
      expect(
        statements.some((statement) => statement.params.includes("item'; DROP TABLE items;--"))
      ).toBe(true)
    })
  })

  describe('searchByText', () => {
    it('returns empty when no matches found', async () => {
      const selectResult = createChainMock([])
      ;(db.db.select as ReturnType<typeof vi.fn>).mockReturnValue(selectResult.proxy)

      const result = await repo.searchByText('col-1', 'nonexistent')
      expect(result).toEqual([])
    })

    it('returns matching items for the collection', async () => {
      const matchingItems = [
        {
          id: 'i1',
          title: 'Machine Learning Paper',
          collectionId: 'col-1',
          metadata: null,
          createdAt: 100,
          updatedAt: 200,
        },
      ]

      const selectResult = createChainMock(matchingItems)
      ;(db.db.select as ReturnType<typeof vi.fn>).mockReturnValue(selectResult.proxy)

      const result = await repo.searchByText('col-1', 'machine')
      expect(result).toEqual(matchingItems)
      expect(result).toHaveLength(1)
      expect(result[0]!.title).toBe('Machine Learning Paper')
    })

    it('returns items matching metadata field', async () => {
      const matchingItems = [
        {
          id: 'i2',
          title: 'Untitled Document',
          collectionId: 'col-1',
          metadata: JSON.stringify({ author: 'Darwin', year: '1859' }),
          createdAt: 100,
          updatedAt: 200,
        },
      ]

      const selectResult = createChainMock(matchingItems)
      ;(db.db.select as ReturnType<typeof vi.fn>).mockReturnValue(selectResult.proxy)

      const result = await repo.searchByText('col-1', 'Darwin')
      expect(result).toHaveLength(1)
      expect(result[0]!.metadata).toContain('Darwin')
    })
  })

  describe('searchByFts5', () => {
    it('returns FtsResult[] with itemId and rank from FTS5 search', async () => {
      const rawClient = {
        execute: vi.fn().mockResolvedValue({ rowsAffected: 0 }),
        select: vi.fn().mockResolvedValue([
          { item_id: 'item-1', rank: -0.5 },
          { item_id: 'item-2', rank: -1.2 },
        ]),
      } as unknown as DbClient

      const repo2 = new ItemRepo(db.db, rawClient)
      const results = await repo2.searchByFts5('cabildo')
      expect(results).toHaveLength(2)
      expect(results[0]!.itemId).toBe('item-1')
      expect(results[1]!.itemId).toBe('item-2')
    })

    it('returns empty array when FTS5 finds no matches', async () => {
      const rawClient = {
        execute: vi.fn().mockResolvedValue({ rowsAffected: 0 }),
        select: vi.fn().mockResolvedValue([]),
      } as unknown as DbClient

      const repo2 = new ItemRepo(db.db, rawClient)
      const results = await repo2.searchByFts5('xyznonexistentterm')
      expect(results).toEqual([])
    })

    it('falls back to LIKE search when rawClient is not provided', async () => {
      const matchingItems = [
        {
          id: 'i1',
          title: 'Acta de cabildo',
          collectionId: 'col-1',
          metadata: null,
          createdAt: 100,
          updatedAt: 200,
        },
      ]

      const selectResult = createChainMock(matchingItems)
      ;(db.db.select as ReturnType<typeof vi.fn>).mockReturnValue(selectResult.proxy)

      // No rawClient — uses LIKE fallback
      const result = await repo.searchByText('col-1', 'cabildo')
      expect(result).toHaveLength(1)
      expect(result[0]!.title).toBe('Acta de cabildo')
    })

    it('returns empty for empty query in FTS5 path', async () => {
      const rawClient = {
        execute: vi.fn().mockResolvedValue({ rowsAffected: 0 }),
        select: vi.fn().mockResolvedValue([]),
      } as unknown as DbClient

      const repo2 = new ItemRepo(db.db, rawClient)
      const results = await repo2.searchByFts5('')
      expect(results).toEqual([])
    })
  })

  describe('searchByText with FTS5 integration', () => {
    it('uses FTS5 results when rawClient is provided and FTS5 returns matches', async () => {
      // FTS5 returns specific item IDs
      const rawSelectMock = vi.fn().mockResolvedValue([
        { item_id: 'item-fts-1', rank: -0.5 },
        { item_id: 'item-fts-2', rank: -1.0 },
      ])
      const rawClient = {
        execute: vi.fn().mockResolvedValue({ rowsAffected: 0 }),
        select: rawSelectMock,
      } as unknown as DbClient

      const ftsItem1 = {
        id: 'item-fts-1',
        title: 'Acta notarial de cabildo',
        collectionId: 'col-1',
        metadata: null,
        createdAt: 100,
        updatedAt: 200,
      }
      const ftsItem2 = {
        id: 'item-fts-2',
        title: 'Documento de cabildo',
        collectionId: 'col-1',
        metadata: null,
        createdAt: 50,
        updatedAt: 150,
      }

      // Drizzle mock returns the two items (for the follow-up findByIds query)
      const selectResult = createChainMock([ftsItem1, ftsItem2])
      ;(db.db.select as ReturnType<typeof vi.fn>).mockReturnValue(selectResult.proxy)

      const repo2 = new ItemRepo(db.db, rawClient)
      const results = await repo2.searchByText('col-1', 'cabildo')

      // FTS5 was called (rawClient.select was invoked)
      expect(rawSelectMock).toHaveBeenCalled()
      // Results contain both FTS5-matched items
      expect(results).toHaveLength(2)
    })

    it('falls back to LIKE when FTS5 returns no results', async () => {
      // FTS5 returns nothing
      const rawSelectMock = vi.fn().mockResolvedValue([])
      const rawClient = {
        execute: vi.fn().mockResolvedValue({ rowsAffected: 0 }),
        select: rawSelectMock,
      } as unknown as DbClient

      const likeItems = [
        {
          id: 'like-1',
          title: 'Rare Document',
          collectionId: 'col-1',
          metadata: null,
          createdAt: 100,
          updatedAt: 200,
        },
      ]
      const selectResult = createChainMock(likeItems)
      ;(db.db.select as ReturnType<typeof vi.fn>).mockReturnValue(selectResult.proxy)

      const repo2 = new ItemRepo(db.db, rawClient)
      const results = await repo2.searchByText('col-1', 'rare')

      // FTS5 was tried (rawClient.select was invoked)
      expect(rawSelectMock).toHaveBeenCalled()
      // FTS5 returned nothing, so Drizzle LIKE fallback was used
      expect(results).toHaveLength(1)
      expect(results[0]!.id).toBe('like-1')
    })
  })

  describe('searchGlobal', () => {
    const item = (id: string, title: string) => ({
      id,
      title,
      collectionId: 'col-1',
      metadata: null,
      createdAt: 100,
      updatedAt: 200,
    })

    it('keeps the FTS relevance order, not the title order', async () => {
      // FTS ranks the test PDF first; the database hands rows back by title.
      const rawClient = {
        execute: vi.fn().mockResolvedValue({ rowsAffected: 0 }),
        select: vi.fn().mockResolvedValue([
          { item_id: 'pdf', rank: -13.75 },
          { item_id: 'dsc-2', rank: -6.1 },
          { item_id: 'dsc-1', rank: -2.4 },
        ]),
      } as unknown as DbClient
      const selectResult = createChainMock([
        item('dsc-1', 'DSC01001'),
        item('dsc-2', 'DSC01002'),
        item('pdf', 'prueba-pdf-2paginas'),
      ])
      ;(db.db.select as ReturnType<typeof vi.fn>).mockReturnValue(selectResult.proxy)

      const repo2 = new ItemRepo(db.db, rawClient)
      const results = await repo2.searchGlobal('petitorio patronal')

      expect(results.map((r) => r.id)).toEqual(['pdf', 'dsc-2', 'dsc-1'])
    })

    it('still sorts the LIKE fallback by title', async () => {
      const rawClient = {
        execute: vi.fn().mockResolvedValue({ rowsAffected: 0 }),
        select: vi.fn().mockResolvedValue([]),
      } as unknown as DbClient
      const selectResult = createChainMock([item('a', 'Acta'), item('b', 'Boletín')])
      ;(db.db.select as ReturnType<typeof vi.fn>).mockReturnValue(selectResult.proxy)

      const repo2 = new ItemRepo(db.db, rawClient)
      const results = await repo2.searchGlobal('acta')

      expect(results.map((r) => r.id)).toEqual(['a', 'b'])
      expect(selectResult.chain.orderBy).toHaveBeenCalled()
    })
  })

  describe('getCollectionStats', () => {
    function createStatsSqlite() {
      const db = new DatabaseSync(':memory:')
      db.exec(`
        CREATE TABLE items (
          id TEXT PRIMARY KEY, title TEXT, collection_id TEXT NOT NULL,
          metadata TEXT, created_at INTEGER, updated_at INTEGER
        );
        CREATE TABLE assets (
          id TEXT PRIMARY KEY, item_id TEXT NOT NULL, path TEXT,
          type TEXT, sort_index INTEGER, size INTEGER, parent_asset_id TEXT,
          page_number INTEGER, created_at INTEGER
        );
        CREATE TABLE extractions (
          id TEXT PRIMARY KEY, asset_id TEXT NOT NULL, text_content TEXT NOT NULL,
          method TEXT NOT NULL, confidence REAL, created_at INTEGER
        );
        CREATE TABLE transcriptions (
          id TEXT PRIMARY KEY, asset_id TEXT NOT NULL, text_content TEXT NOT NULL,
          language TEXT, duration_ms INTEGER, model TEXT NOT NULL, segments TEXT,
          confidence REAL, created_at INTEGER
        );
        CREATE TABLE vec_assets (
          asset_id TEXT PRIMARY KEY, item_id TEXT NOT NULL, embedding BLOB NOT NULL,
          embedding_model TEXT NOT NULL DEFAULT 'legacy',
          embedding_contract TEXT NOT NULL DEFAULT 'legacy',
          dimensions INTEGER NOT NULL DEFAULT 0
        );
        CREATE TABLE entities (
          id TEXT PRIMARY KEY NOT NULL, item_id TEXT NOT NULL, asset_id TEXT,
          entity_type TEXT NOT NULL, value TEXT NOT NULL,
          start_offset INTEGER NOT NULL DEFAULT 0, end_offset INTEGER NOT NULL DEFAULT 0,
          confidence REAL NOT NULL DEFAULT 1.0, source TEXT, model_name TEXT,
          latitude REAL, longitude REAL, manual_lat REAL, manual_lon REAL,
          geo_status TEXT NOT NULL DEFAULT 'pending', created_at INTEGER NOT NULL
        );
        CREATE TABLE triples (
          id TEXT PRIMARY KEY NOT NULL, item_id TEXT NOT NULL, asset_id TEXT,
          subject TEXT NOT NULL, predicate TEXT NOT NULL, object TEXT NOT NULL,
          created_at INTEGER NOT NULL
        );
      `)
      // col-1: 3 items, 5 VIEWABLE assets (a2 is a PDF parent container and
      // is never counted, even though it owns page child a3 and has its own
      // extraction row e3 — parents are not viewable assets).
      //   i1: a1 (OCR direct + embedding direct + entity direct, image)
      //   i2: a2 (PDF parent, excluded) + a3 (page child, pdf) — item-level
      //       entity covers the leaf a3
      //   i3: a4 (embedding direct + item-level triple covers it, image)
      //       + a6 (audio, non-empty transcription -> STT)
      //       + a7 (audio, empty transcription -> never counts as STT)
      // col-2: i4 with a5 — must stay outside the counts.
      db.exec(`
        INSERT INTO items VALUES
          ('i1','A','col-1',NULL,0,0), ('i2','B','col-1',NULL,0,0),
          ('i3','C','col-1',NULL,0,0), ('i4','D','col-2',NULL,0,0);
        INSERT INTO assets (id, item_id, path, type, created_at) VALUES
          ('a1','i1','p','image',0),
          ('a2','i2','p','pdf',0),
          ('a3','i2','p','pdf',0),
          ('a4','i3','p','image',0),
          ('a5','i4','p','image',0),
          ('a6','i3','p','audio',0),
          ('a7','i3','p','audio',0),
          ('a8','i4','p','text',0);
        UPDATE assets SET parent_asset_id = 'a2', page_number = 1 WHERE id = 'a3';
        INSERT INTO extractions VALUES
          ('e1','a1','text','ocr',0.9,0),
          ('e2','a3','text','native',0.9,0),
          ('e3','a2','text','ocr',0.9,0),
          ('e4','a8','comment','native',1,0);
        INSERT INTO transcriptions (id, asset_id, text_content, model, created_at) VALUES
          ('tr1','a6','audio text','whisper',0),
          ('tr2','a7','','whisper',0);
        INSERT INTO vec_assets (asset_id, item_id, embedding) VALUES
          ('a1','i1',X'01'), ('a4','i3',X'02');
        INSERT INTO entities (id, item_id, asset_id, entity_type, value, created_at) VALUES
          ('en1','i1','a1','person','X',0),
          ('en2','i2',NULL,'place','Y',0);
        INSERT INTO triples VALUES
          ('t1','i2','a3','S','P','O',0),
          ('t2','i3',NULL,'S','P','O',0);
      `)
      return db
    }

    it('skips document lookups when all entities and triples belong to individual files', async () => {
      const db = createStatsSqlite()
      let documentReads = 0
      db.function('read_item', (value) => {
        documentReads++
        return value
      })
      // Count real SQLite evaluations, not elapsed time or a particular query plan.
      for (const table of ['entities', 'triples']) {
        db.exec(`
          DELETE FROM ${table} WHERE asset_id IS NULL;
          ALTER TABLE ${table} RENAME TO stored_${table};
          CREATE VIEW ${table} AS
            SELECT read_item(item_id) AS item_id, asset_id FROM stored_${table};
        `)
      }

      expect(await repoOver(db).getCollectionStats('col-1')).toEqual({
        items: 3,
        assets: 5,
        ocr: 2,
        embeddings: 2,
        ner: 1,
        triples: 1,
        pdfPages: 1,
        images: 2,
        audios: 2,
        texts: 0,
        stt: 1,
      })
      expect(documentReads).toBe(0)
    })

    it('counts items, all assets, and processed assets across real SQLite rows', async () => {
      const db = createStatsSqlite()
      const rawClient = {
        select: async <T>(sql: string, params: unknown[] = []): Promise<T[]> =>
          db
            .prepare(sql)
            .all(...(params as Array<null | string | number | bigint | Uint8Array>)) as T[],
      } as unknown as DbClient
      const repoWithRaw = new ItemRepo({} as unknown as DrizzleClient, rawClient)

      const result = await repoWithRaw.getCollectionStats('col-1')

      // 3 items, 5 viewable assets — the PDF parent a2 (with its own
      // extraction e3) never counts. OCR: a1 + a3. Embed: a1 + a4.
      // NER: a1 direct + a3 via item-level entity on i2. Triples: a3 direct
      // + every viewable asset of i3 (a4, a6, a7) via its item-level triple.
      // pdfPages: a3. images: a1, a4. audios: a6, a7. stt: a6 only — a7's
      // transcription is empty.
      expect(result).toEqual({
        items: 3,
        assets: 5,
        ocr: 2,
        embeddings: 2,
        ner: 2,
        triples: 4,
        pdfPages: 1,
        images: 2,
        audios: 2,
        texts: 0,
        stt: 1,
      })

      // Rows outside the collection are never counted. col-2's imported
      // comment page a8 carries its text, yet it is no OCR: it counts in texts.
      const otherCollection = await repoWithRaw.getCollectionStats('col-2')
      expect(otherCollection).toEqual({
        items: 1,
        assets: 2,
        ocr: 0,
        embeddings: 0,
        ner: 0,
        triples: 0,
        pdfPages: 0,
        images: 1,
        audios: 0,
        texts: 1,
        stt: 0,
      })
    })

    it('scans collection assets once and still counts documents without files', async () => {
      const sqlite = createStatsSqlite()
      let reads = 0
      sqlite.function('read_item', (itemId) => {
        reads++
        return itemId
      })
      sqlite.exec(`
        INSERT INTO items VALUES ('empty','Empty','col-1',NULL,0,0);
        CREATE TEMP VIEW assets AS
          SELECT id, read_item(item_id) AS item_id, type, parent_asset_id FROM main.assets;
      `)
      const result = await repoOver(sqlite).getCollectionStats('col-1')
      expect(result).toEqual({
        items: 4,
        assets: 5,
        ocr: 2,
        embeddings: 2,
        ner: 2,
        triples: 4,
        pdfPages: 1,
        images: 2,
        audios: 2,
        texts: 0,
        stt: 1,
      })
      expect(reads).toBeLessThanOrEqual(7)
    })

    it('maps raw row counts into the typed result', async () => {
      const rawSelectMock = vi.fn().mockResolvedValue([
        {
          items_count: 3,
          assets_count: 16,
          ocr_count: 13,
          embed_count: 13,
          ner_count: 8,
          triples_count: 2,
          pdf_pages_count: 9,
          images_count: 5,
          audios_count: 2,
          texts_count: 4,
          stt_count: 1,
        },
      ])
      const rawClient = {
        execute: vi.fn(),
        select: rawSelectMock,
      } as unknown as DbClient
      const repoWithRaw = new ItemRepo(db.db, rawClient)

      const result = await repoWithRaw.getCollectionStats('col-1')

      expect(rawSelectMock).toHaveBeenCalledWith(expect.stringContaining('FROM extractions e'), [
        'col-1',
        'col-1',
      ])
      const sql = rawSelectMock.mock.calls[0]?.[0] as string
      expect(sql).toContain('vec_assets')
      expect(sql).toContain('entities')
      expect(sql).toContain('triples')
      expect(sql).toContain('en.asset_id IS NULL')
      expect(sql).toContain('tr.asset_id IS NULL')
      // Parent containers that own page children never count as assets.
      expect(sql).toContain('viewable_assets')
      expect(sql).toContain('child.parent_asset_id')
      // Media breakdown and STT reuse the same viewable-assets CTE.
      expect(sql).toContain("va.type = 'pdf'")
      expect(sql).toContain("va.type = 'image'")
      expect(sql).toContain("va.type = 'audio'")
      expect(sql).toContain('transcriptions')
      expect(sql).toContain("va.type = 'text'")
      expect(result).toEqual({
        items: 3,
        assets: 16,
        ocr: 13,
        embeddings: 13,
        ner: 8,
        triples: 2,
        pdfPages: 9,
        images: 5,
        audios: 2,
        texts: 4,
        stt: 1,
      })
    })

    it('sends one statement the Tauri db_select validator accepts', async () => {
      // Mirrors the getCorpusStats guard below and validate_sql_row_query
      // (src-tauri/src/db/commands.rs): the renderer's raw SELECTs are
      // rejected when the text holds any ';', even inside an SQL comment, and
      // must start with SELECT or WITH.
      const db = createStatsSqlite()
      const sent: string[] = []
      const rawClient = {
        select: async <T>(sql: string, params: unknown[] = []): Promise<T[]> => {
          sent.push(sql)
          return db
            .prepare(sql)
            .all(...(params as Array<null | string | number | bigint | Uint8Array>)) as T[]
        },
      } as unknown as DbClient
      await new ItemRepo({} as unknown as DrizzleClient, rawClient).getCollectionStats('col-1')

      expect(sent).toHaveLength(1)
      const normalized = sent[0]!.split(/\s+/).filter(Boolean).join(' ').toLowerCase()
      expect(normalized).not.toContain(';')
      expect(normalized.startsWith('select ') || normalized.startsWith('with ')).toBe(true)
    })

    it('falls back to zero stats through Drizzle when no raw client is available', async () => {
      const result = await repo.getCollectionStats('col-1')
      expect(result).toEqual({
        items: 0,
        assets: 0,
        ocr: 0,
        embeddings: 0,
        ner: 0,
        triples: 0,
        pdfPages: 0,
        images: 0,
        audios: 0,
        texts: 0,
        stt: 0,
      })
    })
  })

  function repoOver(db: DatabaseSync) {
    const rawClient = {
      select: async <T>(sql: string, params: unknown[] = []): Promise<T[]> =>
        db
          .prepare(sql)
          .all(...(params as Array<null | string | number | bigint | Uint8Array>)) as T[],
    } as unknown as DbClient
    return new ItemRepo({} as unknown as DrizzleClient, rawClient)
  }

  describe('getCorpusStats', () => {
    function createCorpusStatsSqlite() {
      const db = new DatabaseSync(':memory:')
      db.exec(`
        CREATE TABLE collections (
          id TEXT PRIMARY KEY, name TEXT, created_at INTEGER, updated_at INTEGER
        );
        CREATE TABLE items (
          id TEXT PRIMARY KEY, title TEXT, collection_id TEXT NOT NULL,
          metadata TEXT, created_at INTEGER, updated_at INTEGER
        );
        CREATE TABLE assets (
          id TEXT PRIMARY KEY, item_id TEXT NOT NULL, path TEXT,
          type TEXT, sort_index INTEGER, size INTEGER, parent_asset_id TEXT,
          page_number INTEGER, created_at INTEGER
        );
        CREATE TABLE extractions (
          id TEXT PRIMARY KEY, asset_id TEXT NOT NULL, text_content TEXT NOT NULL,
          method TEXT NOT NULL, confidence REAL, created_at INTEGER
        );
        CREATE TABLE transcriptions (
          id TEXT PRIMARY KEY, asset_id TEXT NOT NULL, text_content TEXT NOT NULL,
          language TEXT, duration_ms INTEGER, model TEXT NOT NULL, segments TEXT,
          confidence REAL, created_at INTEGER
        );
        CREATE TABLE vec_assets (
          asset_id TEXT PRIMARY KEY, item_id TEXT NOT NULL, embedding BLOB NOT NULL,
          embedding_model TEXT NOT NULL DEFAULT 'legacy',
          embedding_contract TEXT NOT NULL DEFAULT 'legacy',
          dimensions INTEGER NOT NULL DEFAULT 0
        );
        CREATE TABLE processing_tasks (
          id TEXT PRIMARY KEY, kind TEXT NOT NULL, asset_id_snapshot TEXT NOT NULL,
          state TEXT NOT NULL, outcome TEXT, created_at INTEGER, updated_at INTEGER
        );
      `)
      // Two collections: col-1 (item-a, item-b, item-c), col-2 (item-d,
      // item-e, item-f). Fixtures at FILE (viewable-asset) granularity
      // (T7), deliberately different from a document-level count:
      //   item-a: a split PDF ('cap' container, excluded) with THREE pages,
      //     only some OCRed — cap-ocr (OCR text), cap-native (a native text
      //     layer: has text but never needed OCR, excluded from the OCR
      //     universe), cap-none (no extraction at all: in the OCR universe,
      //     pending). A document-level count would have counted item-a once
      //     for OCR; the file-level count counts cap-ocr and cap-none
      //     separately in the universe and only cap-ocr in the numerator.
      //   item-b: two images — img-none (no extraction, pending OCR),
      //     img-ocr (OCR text, counts in OCR and Texto).
      //   item-c: two audios — audio-yes (transcribed, counts in STT and
      //     Texto), audio-no (no transcription, in the STT universe only).
      //   item-d: img-vec-only has a vec_assets row but NO extraction or
      //     transcription at all -> the explicit guard: a vector without
      //     text must never count as Texto or Embeddings.
      //   item-e: pdf-ocr-vec, OCR extraction + a vec_assets row -> counts
      //     in OCR, Texto and Embeddings (OCR-sourced text feeds embeddings
      //     too, not just native text).
      //   item-f: pdf-native-vec, native extraction + a vec_assets row ->
      //     counts in Texto and Embeddings, but NOT in OCR (native text is
      //     not OCR-derived) and is excluded from the OCR universe.
      // processing_tasks: one active OCR task (cap-none, pending) and one
      // terminal OCR task (cap-ocr, succeeded, never counted); one active
      // embedding task (img-vec-only, running), one terminal embedding
      // task (pdf-ocr-vec, failed) and one embedding task parked on a
      // configuration change (img-ocr, blocked): paused, not pending.
      db.exec(`
        INSERT INTO collections VALUES ('col-1','Uno',0,0), ('col-2','Dos',0,0);
        INSERT INTO items VALUES
          ('item-a','A','col-1',NULL,0,0), ('item-b','B','col-1',NULL,0,0),
          ('item-c','C','col-1',NULL,0,0), ('item-d','D','col-2',NULL,0,0),
          ('item-e','E','col-2',NULL,0,0), ('item-f','F','col-2',NULL,0,0);
        INSERT INTO assets (id, item_id, path, type, created_at) VALUES
          ('cap','item-a','p','pdf',0),
          ('cap-ocr','item-a','p','pdf',0),
          ('cap-native','item-a','p','pdf',0),
          ('cap-none','item-a','p','pdf',0),
          ('img-none','item-b','p','image',0),
          ('img-ocr','item-b','p','image',0),
          ('audio-yes','item-c','p','audio',0),
          ('audio-no','item-c','p','audio',0),
          ('img-vec-only','item-d','p','image',0),
          ('pdf-ocr-vec','item-e','p','pdf',0),
          ('pdf-native-vec','item-f','p','pdf',0);
        UPDATE assets SET parent_asset_id = 'cap', page_number = 1 WHERE id = 'cap-ocr';
        UPDATE assets SET parent_asset_id = 'cap', page_number = 2 WHERE id = 'cap-native';
        UPDATE assets SET parent_asset_id = 'cap', page_number = 3 WHERE id = 'cap-none';
        INSERT INTO extractions VALUES
          ('ex1','cap-ocr','ocr text 1','ocr',0.9,0),
          ('ex2','cap-native','native text 1','native',0.9,0),
          ('ex3','img-ocr','ocr text 2','ocr',0.9,0),
          ('ex4','pdf-ocr-vec','ocr text 3','ocr',0.9,0),
          ('ex5','pdf-native-vec','native text 2','native',0.9,0);
        INSERT INTO transcriptions (id, asset_id, text_content, model, created_at) VALUES
          ('tr1','audio-yes','stt text','whisper',0);
        INSERT INTO vec_assets (asset_id, item_id, embedding) VALUES
          ('img-vec-only','item-d',X'01'),
          ('pdf-ocr-vec','item-e',X'01'),
          ('pdf-native-vec','item-f',X'01');
        INSERT INTO processing_tasks VALUES
          ('t1','ocr','cap-none','pending',NULL,0,0),
          ('t2','ocr','cap-ocr','succeeded',NULL,0,0),
          ('t3','embedding','img-vec-only','running',NULL,0,0),
          ('t4','embedding','pdf-ocr-vec','failed',NULL,0,0),
          ('t5','embedding','img-ocr','blocked','configuration_changed',0,0),
          ('t6','embedding','img-none','blocked','source_unstable',0,0),
          ('t7','embedding','audio-no','blocked',NULL,0,0),
          ('t8','embedding','pdf-native-vec','blocked','configuration_required_embedding',0,0);
      `)
      return db
    }

    it('counts collections, documents and the OCR/STT -> Texto -> Embeddings pipeline at viewable-file granularity across the whole corpus', async () => {
      const result = await repoOver(createCorpusStatsSqlite()).getCorpusStats()

      // viewable files (textUniverse, 10): cap-ocr, cap-native, cap-none,
      // img-none, img-ocr, audio-yes, audio-no, img-vec-only, pdf-ocr-vec,
      // pdf-native-vec. 'cap' itself (a container with children) is excluded.
      // ocrUniverse (6): cap-ocr, cap-none (scanned pages), img-none, img-ocr
      // (images), img-vec-only (image), pdf-ocr-vec (pdf, no native layer).
      // cap-native and pdf-native-vec are excluded (native text layer).
      // ocr (3): cap-ocr, img-ocr, pdf-ocr-vec — a genuine OCR-derived
      // extraction. cap-none has none yet; img-vec-only has none at all.
      // sttUniverse (2): audio-yes, audio-no. stt (1): audio-yes only.
      // text (6): cap-ocr, cap-native, img-ocr, audio-yes, pdf-ocr-vec,
      // pdf-native-vec — any non-empty text, native included.
      // embeddings (2): pdf-ocr-vec, pdf-native-vec — both have text AND a
      // vector. img-vec-only is excluded: a vector without text never counts.
      expect(result).toEqual({
        collections: 2,
        items: 6,
        ocr: 3,
        ocrUniverse: 6,
        stt: 1,
        sttUniverse: 2,
        text: 6,
        textUniverse: 10,
        embeddings: 2,
        pendingOcr: 1,
        pendingEmbeddings: 1,
        pausedEmbeddings: 2,
      })
      // Numerators are always a subset of their universe.
      expect(result.ocr).toBeLessThanOrEqual(result.ocrUniverse)
      expect(result.stt).toBeLessThanOrEqual(result.sttUniverse)
      expect(result.text).toBeLessThanOrEqual(result.textUniverse)
      expect(result.embeddings).toBeLessThanOrEqual(result.text)
    })

    it('checks each extraction once and combines nonblank methods per file', async () => {
      const sqlite = createCorpusStatsSqlite()
      let reads = 0
      sqlite.function('read_text', (value) => {
        reads++
        return value
      })
      sqlite.exec(`
        INSERT INTO extractions VALUES
          ('ex6','img-vec-only','   ','ocr',0.9,0),
          ('ex7','cap-ocr','   ','native',0.9,0),
          ('ex8','img-ocr','native layer','native',0.9,0),
          ('ex9','cap-none','  text  ','ocr',0.9,0),
          ('ex10','cap-none','native layer','native',0.9,0);
        INSERT INTO processing_tasks VALUES
          ('t9','ocr','img-none','blocked','configuration_changed',0,0),
          ('t10','embedding','audio-yes','skipped',NULL,0,0),
          ('t11','ocr','img-ocr','cancelled',NULL,0,0),
          ('t12','ner','img-ocr','pending',NULL,0,0);
        CREATE TEMP VIEW extractions AS
          SELECT asset_id, method, read_text(text_content) AS text_content FROM main.extractions;
      `)

      const result = await repoOver(sqlite).getCorpusStats()
      expect(result).toEqual({
        collections: 2,
        items: 6,
        ocr: 3,
        ocrUniverse: 5,
        stt: 1,
        sttUniverse: 2,
        text: 7,
        textUniverse: 10,
        embeddings: 2,
        pendingOcr: 2,
        pendingEmbeddings: 1,
        pausedEmbeddings: 2,
      })
      expect(reads).toBe(10)
    })

    it('maps raw row counts into the typed result', async () => {
      const rawSelectMock = vi.fn().mockResolvedValue([
        {
          collections_count: 4,
          items_count: 20,
          ocr_count: 12,
          ocr_universe_count: 15,
          stt_count: 2,
          stt_universe_count: 3,
          text_count: 13,
          text_universe_count: 40,
          embed_count: 10,
          pending_ocr_count: 3,
          pending_embed_count: 1,
          paused_embed_count: 17,
        },
      ])
      const rawClient = {
        execute: vi.fn(),
        select: rawSelectMock,
      } as unknown as DbClient
      const repoWithRaw = new ItemRepo(db.db, rawClient)

      const result = await repoWithRaw.getCorpusStats()

      const sql = rawSelectMock.mock.calls[0]?.[0] as string
      expect(sql).toContain('FROM collections')
      expect(sql).toContain('FROM processing_tasks')
      expect(sql).toContain("kind = 'ocr'")
      expect(sql).toContain("kind = 'embedding'")
      expect(sql).toContain('viewable_assets')
      expect(sql).toContain('transcriptions')
      expect(sql).toContain("method <> 'native'")
      expect(sql).toContain('ocr_universe')
      expect(sql).toContain('stt_universe')
      expect(sql).toContain('text_universe_count')
      expect(sql).toContain("type = 'image'")
      expect(sql).toContain("type = 'pdf'")
      expect(sql).toContain("type = 'audio'")
      expect(sql).toContain("state = 'blocked'")
      expect(sql).toContain("outcome IN ('configuration_changed', 'source_unstable')")
      expect(result).toEqual({
        collections: 4,
        items: 20,
        ocr: 12,
        ocrUniverse: 15,
        stt: 2,
        sttUniverse: 3,
        text: 13,
        textUniverse: 40,
        embeddings: 10,
        pendingOcr: 3,
        pendingEmbeddings: 1,
        pausedEmbeddings: 17,
      })
    })

    it('counts only resumable blocked embeddings in the Drizzle fallback', async () => {
      const sqlite = new DatabaseSync(':memory:')
      sqlite.exec(`
        CREATE TABLE processing_tasks (
          kind TEXT NOT NULL, state TEXT NOT NULL, outcome TEXT
        );
        INSERT INTO processing_tasks VALUES
          ('embedding','blocked','configuration_changed'),
          ('embedding','blocked','source_unstable'),
          ('embedding','blocked',NULL),
          ('embedding','blocked','configuration_required_embedding'),
          ('ocr','blocked','configuration_changed');
      `)
      const dialect = new SQLiteSyncDialect()
      let queryIndex = 0
      const dbWithRealPausedFilter = {
        select: vi.fn(() => {
          const index = queryIndex++
          let condition: SQL | undefined
          const query = {
            from: vi.fn(() => query),
            where: vi.fn((next: SQL | undefined) => {
              condition = next
              return query
            }),
            then: (resolve: (value: unknown) => unknown, reject: (reason: unknown) => unknown) => {
              try {
                if (index !== 11 || !condition) {
                  return Promise.resolve([{ count: 0 }]).then(resolve, reject)
                }
                const compiled = dialect.sqlToQuery(condition)
                const row = sqlite
                  .prepare(`SELECT COUNT(*) AS count FROM processing_tasks WHERE ${compiled.sql}`)
                  .get(...(compiled.params as Array<null | string | number | bigint | Uint8Array>))
                return Promise.resolve([row]).then(resolve, reject)
              } catch (caught) {
                return Promise.reject(caught).then(resolve, reject)
              }
            },
          }
          return query
        }),
      } as unknown as DrizzleClient

      const result = await new ItemRepo(dbWithRealPausedFilter).getCorpusStats()

      expect(result.pausedEmbeddings).toBe(2)
    })

    it('falls back to zero stats through Drizzle when no raw client is available', async () => {
      const result = await repo.getCorpusStats()
      expect(result).toEqual({
        collections: 0,
        items: 0,
        ocr: 0,
        ocrUniverse: 0,
        stt: 0,
        sttUniverse: 0,
        text: 0,
        textUniverse: 0,
        embeddings: 0,
        pendingOcr: 0,
        pendingEmbeddings: 0,
        pausedEmbeddings: 0,
      })
    })
  })

  describe('getCorpusStats: OCR/STT universes (T3i)', () => {
    /**
     * A focused fixture for the universe fix, separate from the pipeline
     * fixture above: each item isolates exactly one rule from
     * odd/tasks/home-view.md T3i.
     *   - u1: audio only -> never enters the OCR universe, even though it
     *     carries an 'ocr'-labeled extraction on that very audio asset (a
     *     malformed/mislabeled row a future bug could produce). Proves the
     *     numerator is filtered by universe membership, not just by method.
     *   - u2: a PDF with ONLY a native text layer -> has usable text (counts
     *     in Texto) but is excluded from the OCR universe (no OCR needed).
     *   - u3: a scanned PDF (OCR text, no native layer) -> in the OCR
     *     universe and in its numerator.
     *   - u4: an image with no extraction at all -> in the OCR universe
     *     (denominator) but not in its numerator (no OCR done yet).
     *   - u5: one item with BOTH an image asset and an audio asset -> counted
     *     in both the OCR universe and the STT universe at once.
     */
    function createUniverseSqlite() {
      const db = new DatabaseSync(':memory:')
      db.exec(`
        CREATE TABLE collections (
          id TEXT PRIMARY KEY, name TEXT, created_at INTEGER, updated_at INTEGER
        );
        CREATE TABLE items (
          id TEXT PRIMARY KEY, title TEXT, collection_id TEXT NOT NULL,
          metadata TEXT, created_at INTEGER, updated_at INTEGER
        );
        CREATE TABLE assets (
          id TEXT PRIMARY KEY, item_id TEXT NOT NULL, path TEXT,
          type TEXT, sort_index INTEGER, size INTEGER, parent_asset_id TEXT,
          page_number INTEGER, created_at INTEGER
        );
        CREATE TABLE extractions (
          id TEXT PRIMARY KEY, asset_id TEXT NOT NULL, text_content TEXT NOT NULL,
          method TEXT NOT NULL, confidence REAL, created_at INTEGER
        );
        CREATE TABLE transcriptions (
          id TEXT PRIMARY KEY, asset_id TEXT NOT NULL, text_content TEXT NOT NULL,
          language TEXT, duration_ms INTEGER, model TEXT NOT NULL, segments TEXT,
          confidence REAL, created_at INTEGER
        );
        CREATE TABLE vec_assets (
          asset_id TEXT PRIMARY KEY, item_id TEXT NOT NULL, embedding BLOB NOT NULL,
          embedding_model TEXT NOT NULL DEFAULT 'legacy',
          embedding_contract TEXT NOT NULL DEFAULT 'legacy',
          dimensions INTEGER NOT NULL DEFAULT 0
        );
        CREATE TABLE processing_tasks (
          id TEXT PRIMARY KEY, kind TEXT NOT NULL, asset_id_snapshot TEXT NOT NULL,
          state TEXT NOT NULL, outcome TEXT, created_at INTEGER, updated_at INTEGER
        );
        INSERT INTO collections VALUES ('col-1','Uno',0,0);
        INSERT INTO items VALUES
          ('u1','Audio only','col-1',NULL,0,0),
          ('u2','Native PDF','col-1',NULL,0,0),
          ('u3','Scanned PDF','col-1',NULL,0,0),
          ('u4','Image, no OCR yet','col-1',NULL,0,0),
          ('u5','Image and audio','col-1',NULL,0,0);
        INSERT INTO assets (id, item_id, path, type, created_at) VALUES
          ('asset-u1','u1','p','audio',0),
          ('asset-u2','u2','p','pdf',0),
          ('asset-u3','u3','p','pdf',0),
          ('asset-u4','u4','p','image',0),
          ('asset-u5a','u5','p','image',0),
          ('asset-u5b','u5','p','audio',0);
        INSERT INTO extractions VALUES
          ('e-u1','asset-u1','mislabeled ocr text','ocr',0.9,0),
          ('e-u2','asset-u2','native pdf text','native',0.9,0),
          ('e-u3','asset-u3','scanned ocr text','ocr',0.9,0);
      `)
      return db
    }

    async function runUniverseStats() {
      const db = createUniverseSqlite()
      const rawClient = {
        select: async <T>(sql: string, params: unknown[] = []): Promise<T[]> =>
          db
            .prepare(sql)
            .all(...(params as Array<null | string | number | bigint | Uint8Array>)) as T[],
      } as unknown as DbClient
      const repoWithRaw = new ItemRepo({} as unknown as DrizzleClient, rawClient)
      return repoWithRaw.getCorpusStats()
    }

    it('sends one statement the Tauri db_select validator accepts', async () => {
      // Mirrors validate_sql_row_query (src-tauri/src/db/commands.rs): the
      // renderer's raw SELECTs are rejected when the text holds any ';', even
      // inside an SQL comment, and must start with SELECT or WITH. SQLite here
      // runs the statement happily, so only this check catches a stray ';'.
      const db = createUniverseSqlite()
      const sent: string[] = []
      const rawClient = {
        select: async <T>(sql: string, params: unknown[] = []): Promise<T[]> => {
          sent.push(sql)
          return db
            .prepare(sql)
            .all(...(params as Array<null | string | number | bigint | Uint8Array>)) as T[]
        },
      } as unknown as DbClient
      await new ItemRepo({} as unknown as DrizzleClient, rawClient).getCorpusStats()

      expect(sent).toHaveLength(1)
      const normalized = sent[0]!.split(/\s+/).filter(Boolean).join(' ').toLowerCase()
      expect(normalized).not.toContain(';')
      expect(normalized.startsWith('select ') || normalized.startsWith('with ')).toBe(true)
    })

    it('never counts an audio-only document in the OCR universe, even with an OCR-labeled extraction on its audio asset', async () => {
      const result = await runUniverseStats()
      // ocr universe: u3 (scanned pdf), u4 (image), u5 (image+audio) = 3.
      // u1 (audio only) is excluded despite its mislabeled 'ocr' extraction,
      // and that extraction never reaches the OCR numerator either.
      expect(result.ocrUniverse).toBe(3)
      expect(result.ocr).toBe(1) // only u3 has real OCR text
    })

    it('excludes a PDF with only a native text layer from the OCR universe', async () => {
      const result = await runUniverseStats()
      // u2 has usable text (native layer) but never needed OCR, so it does
      // not count in the OCR universe at all (numerator or denominator).
      expect(result.text).toBeGreaterThanOrEqual(1) // u2 contributes to Texto
      expect(result.ocrUniverse).toBe(3) // u1/u2 excluded, u3/u4/u5 included
    })

    it('includes a scanned PDF and a bare image in the OCR universe', async () => {
      const result = await runUniverseStats()
      expect(result.ocrUniverse).toBe(3) // u3, u4, u5
      expect(result.ocr).toBe(1) // only u3 has OCR text; u4 has none yet
    })

    it('counts a document with both an image and an audio asset in both universes at once', async () => {
      const result = await runUniverseStats()
      expect(result.ocrUniverse).toBe(3) // includes u5 via its image asset
      expect(result.sttUniverse).toBe(2) // includes u5 via its audio asset (u1, u5)
    })

    it('keeps every numerator a subset of its own universe', async () => {
      const result = await runUniverseStats()
      expect(result.ocr).toBeLessThanOrEqual(result.ocrUniverse)
      expect(result.stt).toBeLessThanOrEqual(result.sttUniverse)
    })
  })

  // Release 1.8.7 findings: OCR and transcription work never reached Inicio's
  // "Actividad reciente", which listed imports only.
  describe('findRecentActivity', () => {
    function createActivitySqlite() {
      const db = new DatabaseSync(':memory:')
      db.exec(`
        CREATE TABLE collections (
          id TEXT PRIMARY KEY, name TEXT, created_at INTEGER, updated_at INTEGER
        );
        CREATE TABLE items (
          id TEXT PRIMARY KEY, title TEXT, collection_id TEXT NOT NULL,
          metadata TEXT, created_at INTEGER, updated_at INTEGER
        );
        CREATE TABLE assets (id TEXT PRIMARY KEY, item_id TEXT NOT NULL);
        CREATE TABLE asset_process_events (
          id TEXT PRIMARY KEY, asset_id TEXT NOT NULL, process TEXT NOT NULL,
          created_at INTEGER NOT NULL
        );
      `)
      db.exec(`
        INSERT INTO collections VALUES ('col-1','Uno',0,0), ('col-2','Dos',0,0);
        INSERT INTO items VALUES
          ('i1','OCR hoy','col-1',NULL,1000,1000),
          ('i2','Solo embeddings','col-2',NULL,3000,3000),
          ('i3','Recortada','col-1',NULL,2000,2000),
          ('i4','Recien importada','col-2',NULL,6000,6000),
          ('i5','Transcripta','col-1',NULL,500,500);
        INSERT INTO assets VALUES ('a1','i1'), ('a1p','i1'), ('a2','i2'), ('a3','i3'), ('a5','i5');
        INSERT INTO asset_process_events VALUES
          ('e1','a1','import',1000),
          ('e2','a1p','ocr',5000),
          ('e3','a2','embedding',9000),
          ('e4','a3','image_crop',4000),
          ('e5','a5','transcription',4500),
          ('e6','a5','entities',8000);
      `)
      return db
    }

    it('orders documents by their latest import, OCR, transcription or image edit, ignoring embeddings', async () => {
      const result = await repoOver(createActivitySqlite()).findRecentActivity(10)

      expect(result).toEqual([
        {
          id: 'i4',
          title: 'Recien importada',
          collectionId: 'col-2',
          collectionName: 'Dos',
          process: 'import',
          activityAt: 6000,
        },
        {
          id: 'i1',
          title: 'OCR hoy',
          collectionId: 'col-1',
          collectionName: 'Uno',
          process: 'ocr',
          activityAt: 5000,
        },
        {
          id: 'i5',
          title: 'Transcripta',
          collectionId: 'col-1',
          collectionName: 'Uno',
          process: 'transcription',
          activityAt: 4500,
        },
        {
          id: 'i3',
          title: 'Recortada',
          collectionId: 'col-1',
          collectionName: 'Uno',
          process: 'image_crop',
          activityAt: 4000,
        },
        {
          id: 'i2',
          title: 'Solo embeddings',
          collectionId: 'col-2',
          collectionName: 'Dos',
          process: 'import',
          activityAt: 3000,
        },
      ])
    })

    it('skips old history and resolves ties across pages before limiting distinct documents', async () => {
      const sqlite = createActivitySqlite()
      let reads = 0
      sqlite.function('read_process', (value) => {
        reads++
        return value
      })
      sqlite.exec(`
        CREATE INDEX idx_assets_item ON assets(item_id);
        CREATE INDEX idx_asset_process_events_asset ON asset_process_events(asset_id, created_at);
        UPDATE items SET created_at = 6000 WHERE id = 'i3';
        WITH RECURSIVE edits(n) AS (VALUES(1) UNION ALL SELECT n + 1 FROM edits WHERE n < 100)
        INSERT INTO asset_process_events SELECT 'edit-' || n, 'a1', 'text_edit', 6000 + n FROM edits;
        INSERT INTO asset_process_events VALUES
          ('import','a1','import',7000),
          ('z','a1p','ocr_correction',7000),
          ('a','a1','image_crop',7000),
          ('newer','a1p','embedding',8000),
          ('tie','a3','pdf_rotate',6000);
        CREATE TEMP VIEW asset_process_events AS
          SELECT rowid, id, asset_id, read_process(process) AS process, created_at
            FROM main.asset_process_events;
      `)

      const result = await repoOver(sqlite).findRecentActivity(3)
      expect(result.map(({ id, process, activityAt }) => [id, process, activityAt])).toEqual([
        ['i1', 'ocr_correction', 7000],
        ['i4', 'import', 6000],
        ['i3', 'pdf_rotate', 6000],
      ])
      expect(reads).toBeLessThan(100) // No need to inspect the 100 superseded edits.
    })

    it('lists each document once and caps the result at the requested limit', async () => {
      const result = await repoOver(createActivitySqlite()).findRecentActivity(2)
      expect(result.map((row) => row.id)).toEqual(['i4', 'i1'])
    })

    it('falls back to imports only through Drizzle when no raw client is available', async () => {
      const result = await repo.findRecentActivity(5)
      expect(result).toEqual([])
    })
  })
})

// ============================================================================
// Keyset pagination, paginated search, and sibling navigation.
//
// These run against the real checked-in schema fixture rather than an ad-hoc
// CREATE TABLE, because the whole point of work unit 1 is that the composite
// index exists and is actually chosen by the planner.
// ============================================================================
describe('keyset pagination against the real schema', () => {
  const fixturePath = resolve(
    dirname(fileURLToPath(import.meta.url)),
    '../../../../apps/desktop/src-tauri/tests/fixtures/schema_full.sql'
  )

  type Seed = { id: string; title: string; collectionId?: string; metadata?: string }

  function createRealDb(seeds: Seed[]) {
    const sqlite = new DatabaseSync(':memory:')
    sqlite.exec(readFileSync(fixturePath, 'utf8'))
    sqlite.exec(
      `INSERT INTO collections (id, name, created_at, updated_at)
       VALUES ('col-1', 'One', 0, 0), ('col-2', 'Two', 0, 0)`
    )

    const insertItem = sqlite.prepare(
      'INSERT INTO items (id, title, collection_id, metadata, created_at, updated_at) VALUES (?, ?, ?, ?, 0, 0)'
    )
    const insertAsset = sqlite.prepare(
      'INSERT INTO assets (id, item_id, path, type, created_at, sort_index) VALUES (?, ?, ?, ?, 0, 0)'
    )
    for (const seed of seeds) {
      insertItem.run(seed.id, seed.title, seed.collectionId ?? 'col-1', seed.metadata ?? null)
      insertAsset.run(`asset-${seed.id}`, seed.id, `/p/${seed.id}.png`, 'image')
    }

    const executed: string[] = []
    const rawClient = {
      select: async <T>(sql: string, params: unknown[] = []): Promise<T[]> => {
        executed.push(sql)
        return sqlite
          .prepare(sql)
          .all(...(params as Array<null | string | number | bigint | Uint8Array>)) as T[]
      },
      execute: async (sql: string, params: unknown[] = []) => {
        executed.push(sql)
        sqlite.prepare(sql).run(...(params as Array<null | string | number | bigint | Uint8Array>))
        return { rowsAffected: 0 }
      },
      executeBatch: async (sql: string) => {
        sqlite.exec(sql)
      },
      executeTransaction: async (statements: Array<{ sql: string; params?: unknown[] }>) => {
        sqlite.exec('BEGIN IMMEDIATE')
        try {
          for (const statement of statements) {
            sqlite
              .prepare(statement.sql)
              .run(
                ...((statement.params ?? []) as Array<null | string | number | bigint | Uint8Array>)
              )
          }
          sqlite.exec('COMMIT')
        } catch (error) {
          sqlite.exec('ROLLBACK')
          throw error
        }
      },
    } as unknown as DbClient

    const realRepo = new ItemRepo({} as unknown as DrizzleClient, rawClient)
    return { sqlite, rawClient, repo: realRepo, executed }
  }

  async function indexFts(rawClient: DbClient) {
    await new FtsRepo(rawClient).rebuildIndex()
  }

  const fiveDocs: Seed[] = [
    { id: 'doc-a', title: 'Alpha' },
    { id: 'doc-b', title: 'Bravo' },
    { id: 'doc-09', title: 'Luna' },
    { id: 'doc-10', title: 'Mosaic' },
    { id: 'doc-11', title: 'Nimbus' },
  ]

  describe('deleting a document from the search index', () => {
    it('drops only its own index row, keeping every other document searchable', async () => {
      const { sqlite, rawClient, repo: realRepo } = createRealDb(fiveDocs)
      await indexFts(rawClient)
      const matches = (term: string) =>
        sqlite.prepare('SELECT rowid FROM fts_items WHERE fts_items MATCH ?').all(term).length

      await realRepo.deleteWithCascade('doc-a')

      expect(matches('alpha')).toBe(0)
      expect(matches('bravo')).toBe(1)
      expect(sqlite.prepare('SELECT COUNT(*) AS n FROM fts_items').get()).toEqual({ n: 4 })
    })
  })

  describe('deleting a document keeps its collection', () => {
    const collectionCount = (sqlite: DatabaseSync, id: string) =>
      sqlite.prepare('SELECT COUNT(*) AS n FROM collections WHERE id = ?').get(id)

    it('keeps the collection that the deleted document emptied', async () => {
      const { sqlite, repo: realRepo } = createRealDb([
        { id: 'doc-a', title: 'Alpha', collectionId: 'col-1' },
        { id: 'doc-b', title: 'Bravo', collectionId: 'col-2' },
      ])

      await realRepo.deleteWithCascade('doc-a')

      expect(collectionCount(sqlite, 'col-1')).toEqual({ n: 1 })
      expect(collectionCount(sqlite, 'col-2')).toEqual({ n: 1 })
    })

    it('keeps a collection that still holds another document', async () => {
      const { sqlite, repo: realRepo } = createRealDb([
        { id: 'doc-a', title: 'Alpha', collectionId: 'col-1' },
        { id: 'doc-b', title: 'Bravo', collectionId: 'col-1' },
      ])

      await realRepo.deleteWithCascade('doc-a')

      expect(collectionCount(sqlite, 'col-1')).toEqual({ n: 1 })
      expect(sqlite.prepare('SELECT COUNT(*) AS n FROM items').get()).toEqual({ n: 1 })
    })
  })

  describe('finding a document already imported from the same file', () => {
    const acta = { originalPath: 'D:\\Fondo\\acta.pdf', sizeBytes: 1000, modifiedAt: 1302811932000 }
    const importedFrom = (source: Partial<typeof acta>) =>
      JSON.stringify({ __entropia_file_metadata: { originalName: 'acta.pdf', ...acta, ...source } })

    it('finds the item imported from the exact same file in this collection', async () => {
      const { repo: realRepo } = createRealDb([
        { id: 'doc-a', title: 'Acta', metadata: importedFrom({}) },
      ])

      await expect(realRepo.findImportedFromSource('col-1', acta)).resolves.toBe('doc-a')
    })

    it('looks the file up through the source index, not by scanning the collection', async () => {
      const {
        sqlite,
        repo: realRepo,
        executed,
      } = createRealDb([{ id: 'doc-a', title: 'Acta', metadata: importedFrom({}) }])

      await realRepo.findImportedFromSource('col-1', acta)

      const plan = sqlite
        .prepare(`EXPLAIN QUERY PLAN ${executed.at(-1)}`)
        .all('col-1', acta.originalPath, acta.sizeBytes, acta.modifiedAt)
      expect(JSON.stringify(plan)).toContain('idx_items_import_source')
    })

    it('matches the path without regard to case, as Windows does', async () => {
      const { repo: realRepo } = createRealDb([
        { id: 'doc-a', title: 'Acta', metadata: importedFrom({}) },
      ])

      await expect(
        realRepo.findImportedFromSource('col-1', { ...acta, originalPath: 'd:\\fondo\\ACTA.pdf' })
      ).resolves.toBe('doc-a')
    })

    it('ignores a file that changed since, or one imported into another collection', async () => {
      const { repo: realRepo } = createRealDb([
        { id: 'doc-a', title: 'Acta', metadata: importedFrom({ sizeBytes: 999 }) },
        { id: 'doc-b', title: 'Acta', metadata: importedFrom({ modifiedAt: 1 }) },
        { id: 'doc-c', title: 'Acta', collectionId: 'col-2', metadata: importedFrom({}) },
      ])

      await expect(realRepo.findImportedFromSource('col-1', acta)).resolves.toBeNull()
    })
  })

  describe('finding the copies of one web capture', () => {
    const copyOf = (captureId: string) =>
      JSON.stringify({
        __entropia_web_capture: { sourceId: 's1', captureId, sha256: 'abc' },
        __entropia_file_metadata: { originalName: 'a.pdf' },
      })

    it('finds the item a collection already holds for that capture', async () => {
      const { repo: realRepo } = createRealDb([
        { id: 'doc-a', title: 'Paper', metadata: copyOf('cap-1') },
        { id: 'doc-b', title: 'Other', metadata: copyOf('cap-2') },
      ])

      await expect(realRepo.findByWebCapture('col-1', 'cap-1')).resolves.toEqual({
        id: 'doc-a',
        title: 'Paper',
      })
    })

    it('ignores copies in another collection, other captures and items without provenance', async () => {
      const { repo: realRepo } = createRealDb([
        { id: 'doc-a', title: 'Paper', collectionId: 'col-2', metadata: copyOf('cap-1') },
        { id: 'doc-b', title: 'Other', metadata: copyOf('cap-2') },
        { id: 'doc-c', title: 'Plain' },
      ])

      await expect(realRepo.findByWebCapture('col-1', 'cap-1')).resolves.toBeNull()
    })

    it('does not treat the id as a pattern', async () => {
      const { repo: realRepo } = createRealDb([
        { id: 'doc-a', title: 'Paper', metadata: copyOf('cap-1') },
      ])

      await expect(realRepo.findByWebCapture('col-1', "%' OR 1=1 --")).resolves.toBeNull()
      await expect(realRepo.findByWebCapture('col-1', '')).resolves.toBeNull()
    })
  })

  it('returns a stable first page and next cursor', async () => {
    const { repo: realRepo } = createRealDb(fiveDocs)

    const page = await realRepo.findCardSummariesPage('col-1', { limit: 2 })

    expect(page.items.map((row) => row.id)).toEqual(['doc-a', 'doc-b'])
    // These seeds carry no import metadata, so they form one unnamed group and
    // the cursor records that rather than a directory.
    expect(page.nextCursor).toEqual({
      title: 'Bravo',
      id: 'doc-b',
      sourceDir: null,
      groupFirstImport: null,
    })
    expect(page.hasMore).toBe(true)
    expect(page.items[0]).toMatchObject({
      title: 'Alpha',
      collectionId: 'col-1',
      assetCount: 1,
      primaryAssetId: 'asset-doc-a',
      primaryAssetPath: '/p/doc-a.png',
      primaryAssetType: 'image',
    })
  })

  it('walks the whole collection with no duplicates and no skips', async () => {
    const { repo: realRepo } = createRealDb(fiveDocs)

    const seen: string[] = []
    let cursor: ItemCursor | null = null
    let guard = 0
    for (;;) {
      const page: ItemPage = await realRepo.findCardSummariesPage('col-1', { cursor, limit: 2 })
      seen.push(...page.items.map((row) => row.id))
      if (!page.hasMore) break
      cursor = page.nextCursor
      if ((guard += 1) > 10) throw new Error('pagination did not terminate')
    }

    expect(seen).toEqual(['doc-a', 'doc-b', 'doc-09', 'doc-10', 'doc-11'])
    expect(new Set(seen).size).toBe(seen.length)
  })

  it('ends with hasMore false and a null cursor', async () => {
    const { repo: realRepo } = createRealDb(fiveDocs)

    const page = await realRepo.findCardSummariesPage('col-1', {
      cursor: { title: 'Mosaic', id: 'doc-10' },
      limit: 2,
    })

    expect(page.items.map((row) => row.id)).toEqual(['doc-11'])
    expect(page.hasMore).toBe(false)
    expect(page.nextCursor).toBeNull()
  })

  it('never returns rows from another collection', async () => {
    const { repo: realRepo } = createRealDb([
      ...fiveDocs,
      { id: 'other-1', title: 'Alpha', collectionId: 'col-2' },
    ])

    const page = await realRepo.findCardSummariesPage('col-1', { limit: 50 })

    expect(page.items.map((row) => row.id)).toEqual([
      'doc-a',
      'doc-b',
      'doc-09',
      'doc-10',
      'doc-11',
    ])
  })

  it('skips no document when an already-read row is deleted mid-scroll', async () => {
    // This is the property OFFSET cannot provide: the cursor is a data value,
    // so removing an earlier row does not shift the rows still to come.
    const { repo: realRepo, sqlite } = createRealDb(fiveDocs)

    const first = await realRepo.findCardSummariesPage('col-1', { limit: 2 })
    sqlite.exec("DELETE FROM assets WHERE item_id = 'doc-a'; DELETE FROM items WHERE id = 'doc-a'")
    const second = await realRepo.findCardSummariesPage('col-1', {
      cursor: first.nextCursor,
      limit: 2,
    })

    expect(second.items.map((row) => row.id)).toEqual(['doc-09', 'doc-10'])
  })

  it('reads both the group list and the page through an index, with no temp b-tree', async () => {
    // A page request runs two statements now, and neither may fall back to a
    // scan-and-sort. Grouping the collection is only worth doing if it stays as
    // cheap at document 1272 as at document 1 — which is what the composite
    // indexes are for.
    const { sqlite, repo: realRepo, executed } = createRealDb(fiveDocs)
    await realRepo.findCardSummariesPage('col-1', { limit: 2 })

    const groupSql = executed.find((sql) => sql.includes('GROUP BY i.source_dir'))!
    const groupPlan = sqlite.prepare(`EXPLAIN QUERY PLAN ${groupSql}`).all('col-1') as Array<{
      detail: string
    }>
    const groupSteps = groupPlan.map((row) => row.detail).join('\n')

    expect(groupSteps).toContain('idx_items_collection_source_dir')
    expect(groupSteps).not.toContain('USE TEMP B-TREE FOR GROUP BY')

    const pageSql = executed.find((sql) => sql.includes('i.source_dir IS ?'))!
    const pagePlan = sqlite
      .prepare(`EXPLAIN QUERY PLAN ${pageSql}`)
      .all('col-1', null, 3) as Array<{ detail: string }>
    const outerSteps = pagePlan
      .map((row) => row.detail)
      .slice(0, 2)
      .join('\n')

    expect(outerSteps).toContain('idx_items_collection_source_dir')
    expect(outerSteps).not.toContain('USE TEMP B-TREE FOR ORDER BY')
    expect(outerSteps).not.toContain('SCAN i')
  })

  describe('paginated search', () => {
    const searchDocs: Seed[] = Array.from({ length: 120 }, (_, index) => ({
      id: `hit-${String(index).padStart(3, '0')}`,
      title: `Cronica roja ${String(index).padStart(3, '0')}`,
    }))

    it('returns FTS matches past the old hardcoded limit of 50', async () => {
      const { repo: realRepo, rawClient } = createRealDb(searchDocs)
      await indexFts(rawClient)

      const seen: string[] = []
      let cursor: ItemCursor | null = null
      for (;;) {
        const page: ItemPage = await realRepo.findCardSummariesPage('col-1', {
          cursor,
          limit: 40,
          search: compileCardSearchQuery('cronica'),
        })
        seen.push(...page.items.map((row) => row.id))
        if (!page.hasMore) break
        cursor = page.nextCursor
      }

      expect(seen).toHaveLength(120)
      expect(new Set(seen).size).toBe(120)
    })

    it('applies the relaxed OR retry when the strict match finds nothing', async () => {
      const { repo: realRepo, rawClient } = createRealDb([
        { id: 'doc-a', title: 'Sindicato Obrero' },
        { id: 'doc-b', title: 'Industria del Pescado' },
        { id: 'doc-c', title: 'Acta capitular' },
      ])
      await indexFts(rawClient)

      const page = await realRepo.findCardSummariesPage('col-1', {
        search: compileCardSearchQuery('Sindicato Pescado'),
      })

      expect(page.items.map((row) => row.id)).toEqual(['doc-b', 'doc-a'])
    })

    describe('approximate', () => {
      // Four titles spelled right, one the OCR misread, one unrelated.
      const docs: Seed[] = [
        { id: 'right-1', title: 'Sindicato de pescadores' },
        { id: 'right-2', title: 'Sindicato obrero' },
        { id: 'right-3', title: 'Nota al sindicato' },
        { id: 'right-4', title: 'Sindicato y patronal' },
        { id: 'misread', title: 'Acta del sindigato' },
        { id: 'other', title: 'Acta capitular' },
      ]

      it('also finds the misread spellings a fuzzy plan carries', async () => {
        const { repo: realRepo, rawClient } = createRealDb(docs)
        await indexFts(rawClient)
        const plan = await new FtsRepo(rawClient).compileCardSearch('sindicato', { fuzzy: true })

        const page = await realRepo.findCardSummariesPage('col-1', { search: plan })

        expect(page.items.map((row) => row.id).sort()).toEqual([
          'misread',
          'right-1',
          'right-2',
          'right-3',
          'right-4',
        ])
      })

      it('says which variant each card was found as, and nothing on exact ones', async () => {
        const { repo: realRepo, rawClient } = createRealDb(docs)
        await indexFts(rawClient)
        const plan = await new FtsRepo(rawClient).compileCardSearch('sindicato', { fuzzy: true })

        const page = await realRepo.findCardSummariesPage('col-1', { search: plan })
        const byId = new Map(page.items.map((row) => [row.id, row.foundAs]))

        expect(byId.get('misread')).toEqual(['sindigato'])
        expect(byId.get('right-1')).toBeUndefined()
      })

      it('keeps the plan exact when approximate search is off', async () => {
        const { repo: realRepo, rawClient } = createRealDb(docs)
        await indexFts(rawClient)
        const plan = await new FtsRepo(rawClient).compileCardSearch('sindicato', { fuzzy: false })

        const page = await realRepo.findCardSummariesPage('col-1', { search: plan })

        expect(plan.fuzzyMatch).toBeNull()
        expect(page.items.map((row) => row.id)).not.toContain('misread')
      })
    })

    it('falls back to LIKE when FTS matches nothing at all', async () => {
      // No rebuildIndex() call: fts_items is empty, so both MATCH branches miss
      // and only the LIKE seam can find the row.
      const { repo: realRepo } = createRealDb([
        { id: 'doc-a', title: 'Alpha' },
        { id: 'doc-b', title: 'Bravo', metadata: '{"fondo":"expediente"}' },
      ])

      const byTitle = await realRepo.findCardSummariesPage('col-1', {
        search: compileCardSearchQuery('Bravo'),
      })
      const byMetadata = await realRepo.findCardSummariesPage('col-1', {
        search: compileCardSearchQuery('expediente'),
      })

      expect(byTitle.items.map((row) => row.id)).toEqual(['doc-b'])
      expect(byMetadata.items.map((row) => row.id)).toEqual(['doc-b'])
    })

    it('returns an empty page for a query that sanitizes away entirely', async () => {
      const { repo: realRepo, rawClient } = createRealDb(fiveDocs)
      await indexFts(rawClient)

      const page = await realRepo.findCardSummariesPage('col-1', {
        search: compileCardSearchQuery('   '),
      })

      expect(page.items).toEqual([])
      expect(page.hasMore).toBe(false)
      expect(page.nextCursor).toBeNull()
    })

    it('accepts a raw user query and compiles it internally', async () => {
      const { repo: realRepo, rawClient } = createRealDb(searchDocs)
      await indexFts(rawClient)

      const fromString = await realRepo.findCardSummariesPage('col-1', {
        limit: 5,
        search: 'cronica',
      })
      const fromPlan = await realRepo.findCardSummariesPage('col-1', {
        limit: 5,
        search: compileCardSearchQuery('cronica'),
      })

      expect(fromString.items.map((row) => row.id)).toEqual(fromPlan.items.map((row) => row.id))
      expect(fromString.items).toHaveLength(5)
    })

    it('treats a blank query as no search rather than as no results', async () => {
      const { repo: realRepo } = createRealDb(fiveDocs)

      const page = await realRepo.findCardSummariesPage('col-1', { search: '   ' })

      expect(page.items).toHaveLength(5)
    })

    it('never builds one SQL placeholder per matched id', async () => {
      // The old path expanded `i.id IN (?, ?, ...)`, which caps out against
      // SQLITE_MAX_VARIABLE_NUMBER as soon as the FTS limit is raised.
      const { repo: realRepo, rawClient, executed } = createRealDb(searchDocs)
      await indexFts(rawClient)
      executed.length = 0

      await realRepo.findCardSummariesPage('col-1', {
        limit: 120,
        search: compileCardSearchQuery('cronica'),
      })

      for (const sql of executed) expect(sql).not.toMatch(/\?(\s*,\s*\?){10,}/)
    })
  })

  describe('sibling keyset navigation', () => {
    it('returns previous and next siblings with single-row keyset queries', async () => {
      const { repo: realRepo, executed } = createRealDb(fiveDocs)
      executed.length = 0

      const previous = await realRepo.findPreviousCardSummary('col-1', {
        title: 'Mosaic',
        id: 'doc-10',
      })
      const next = await realRepo.findNextCardSummary('col-1', { title: 'Mosaic', id: 'doc-10' })

      expect(previous).toMatchObject({ id: 'doc-09', title: 'Luna', collectionId: 'col-1' })
      expect(next).toMatchObject({ id: 'doc-11', title: 'Nimbus', collectionId: 'col-1' })
      expect(executed).toHaveLength(2)
      for (const sql of executed) expect(sql).toContain('LIMIT 1')
    })

    it('returns null at each edge of the collection', async () => {
      const { repo: realRepo } = createRealDb(fiveDocs)

      await expect(
        realRepo.findPreviousCardSummary('col-1', { title: 'Alpha', id: 'doc-a' })
      ).resolves.toBeNull()
      await expect(
        realRepo.findNextCardSummary('col-1', { title: 'Nimbus', id: 'doc-11' })
      ).resolves.toBeNull()
    })

    it('does not cross into another collection to find a sibling', async () => {
      const { repo: realRepo } = createRealDb([
        { id: 'doc-a', title: 'Alpha' },
        { id: 'other-1', title: 'Bravo', collectionId: 'col-2' },
      ])

      await expect(
        realRepo.findNextCardSummary('col-1', { title: 'Alpha', id: 'doc-a' })
      ).resolves.toBeNull()
    })
  })

  // ==========================================================================
  // Grouping by source directory.
  //
  // A collection is imported one directory at a time, and the directory is the
  // unit the archivist thinks in: a legajo, a box, a folder of scans. Ordering
  // the whole collection by title shuffles those together — three directories
  // that each number their pages 0001, 0002, 0003 interleave into a list where
  // nothing sits next to what it belongs with.
  //
  // The source directory and the import timestamp already live in every item's
  // metadata, so this is about the order rows come back in, not about asking
  // the user for anything new.
  // ==========================================================================
  describe('grouping by source directory', () => {
    /** The metadata shape the importer writes for every imported file. */
    function imported(originalPath: string, importedAt: string): string {
      return JSON.stringify({
        __entropia_file_metadata: { originalPath, importedAt },
      })
    }

    const DIR_B = String.raw`D:\Arch\Dir B`
    const DIR_A = String.raw`D:\Arch\Dir A`

    // "Dir A" sorts before "Dir B" alphabetically but was imported SECOND, and
    // both directories number their pages identically. Each fact carries its
    // own weight: the first proves groups follow import date rather than
    // directory name, the second proves pages stay inside their own group.
    const twoDirectories: Seed[] = [
      {
        id: 'b-0001',
        title: '0001',
        metadata: imported(`${DIR_B}\\0001.jpg`, '2026-09-10T01:00:00.000Z'),
      },
      {
        id: 'b-0002',
        title: '0002',
        metadata: imported(`${DIR_B}\\0002.jpg`, '2026-09-10T01:00:01.000Z'),
      },
      {
        id: 'a-0001',
        title: '0001',
        metadata: imported(`${DIR_A}\\0001.jpg`, '2026-09-10T02:00:00.000Z'),
      },
      {
        id: 'a-0002',
        title: '0002',
        metadata: imported(`${DIR_A}\\0002.jpg`, '2026-09-10T02:00:01.000Z'),
      },
    ]

    it('keeps each directory together and orders the groups by import date', async () => {
      const { repo: realRepo } = createRealDb(twoDirectories)

      const page = await realRepo.findCardSummariesPage('col-1', { limit: 10 })

      // Ordered by title alone this reads 0001, 0001, 0002, 0002 — one page of
      // documents with no way to tell which legajo any of them came from.
      expect(page.items.map((row) => row.id)).toEqual(['b-0001', 'b-0002', 'a-0001', 'a-0002'])
    })

    it('reports the source directory on every row without touching the title', async () => {
      const { repo: realRepo } = createRealDb(twoDirectories)

      const page = await realRepo.findCardSummariesPage('col-1', { limit: 10 })

      expect(page.items.map((row) => row.title)).toEqual(['0001', '0002', '0001', '0002'])
      expect(page.items.map((row) => row.sourceDir)).toEqual([DIR_B, DIR_B, DIR_A, DIR_A])
    })

    it('walks the grouped order across pages with no duplicates and no skips', async () => {
      // The grouped order is only worth anything if the cursor can express it.
      // A keyset built on title alone cannot: two rows here share '0001'.
      const { repo: realRepo } = createRealDb(twoDirectories)

      const seen: string[] = []
      let cursor: ItemCursor | null = null
      let guard = 0
      for (;;) {
        const page: ItemPage = await realRepo.findCardSummariesPage('col-1', { cursor, limit: 1 })
        seen.push(...page.items.map((row) => row.id))
        if (!page.hasMore) break
        cursor = page.nextCursor
        if ((guard += 1) > 20) throw new Error('pagination did not terminate')
      }

      expect(seen).toEqual(['b-0001', 'b-0002', 'a-0001', 'a-0002'])
      expect(new Set(seen).size).toBe(seen.length)
    })

    it('steps through siblings in the same grouped order the list shows', async () => {
      // The viewer's previous/next arrows must walk the list the reader sees.
      // By title alone, next of b-0001 would be a-0001 (the other '0001').
      const { repo: realRepo } = createRealDb(twoDirectories)
      const order = ['b-0001', 'b-0002', 'a-0001', 'a-0002']

      const forward: string[] = []
      let current: { id: string; title: string } | null = { id: 'b-0001', title: '0001' }
      while (current) {
        forward.push(current.id)
        current = await realRepo.findNextCardSummary('col-1', current)
        if (forward.length > 10) throw new Error('next did not terminate')
      }

      const backward: string[] = []
      current = { id: 'a-0002', title: '0002' }
      while (current) {
        backward.push(current.id)
        current = await realRepo.findPreviousCardSummary('col-1', current)
        if (backward.length > 10) throw new Error('previous did not terminate')
      }

      expect(forward).toEqual(order)
      expect(backward).toEqual([...order].reverse())
    })
  })

  /**
   * The card and the viewer must show the same asset of an item. The card asks
   * SQL (the summary query); the viewer holds the rows `findByItem` returned and
   * asks `AssetRepo.primaryOf`. Two languages, one rule: each case below runs
   * both over the same rows and requires the same answer.
   */
  describe('the asset a card shows is the asset the viewer opens', () => {
    type AssetSeed = {
      id: string
      path: string
      type?: string
      sortIndex?: number
      createdAt: number
      parent?: string
    }

    async function cardAndViewer(assetSeeds: AssetSeed[]) {
      const { sqlite, rawClient, repo: realRepo } = createRealDb([{ id: 'doc', title: 'Doc' }])
      sqlite.prepare('DELETE FROM assets').run()
      const insert = sqlite.prepare(
        `INSERT INTO assets (id, item_id, path, type, sort_index, parent_asset_id, created_at)
         VALUES (?, 'doc', ?, ?, ?, ?, ?)`
      )
      for (const seed of assetSeeds) {
        insert.run(
          seed.id,
          seed.path,
          seed.type ?? 'image',
          seed.sortIndex ?? 0,
          seed.parent ?? null,
          seed.createdAt
        )
      }

      const page = await realRepo.findCardSummariesPage('col-1', { limit: 5 })
      const listed = await new AssetRepo({} as unknown as DrizzleClient, rawClient).findByItem(
        'doc'
      )
      return {
        card: page.items[0]!.primaryAssetId,
        viewer: AssetRepo.primaryOf(listed)?.id ?? null,
        listed: listed.map((asset) => asset.id),
      }
    }

    it('agrees when path order and import order disagree and no page order was set', async () => {
      const result = await cardAndViewer([
        { id: 'first-imported', path: '/p/zeta.jpg', createdAt: 10 },
        { id: 'second-imported', path: '/p/alpha.jpg', createdAt: 20 },
      ])

      expect(result.card).toBe('first-imported')
      expect(result.viewer).toBe('first-imported')
      // The strip itself keeps its A-Z order; only the opening asset follows the card.
      expect(result.listed).toEqual(['second-imported', 'first-imported'])
    })

    it('keeps the explicit page order, and both open its first page', async () => {
      const result = await cardAndViewer([
        { id: 'page-10', path: '/p/scan_10.png', sortIndex: 2, createdAt: 10 },
        { id: 'page-2', path: '/p/scan_2.png', sortIndex: 1, createdAt: 20 },
        { id: 'page-1', path: '/p/scan_1.png', sortIndex: 0, createdAt: 30 },
      ])

      expect(result.listed).toEqual(['page-1', 'page-2', 'page-10'])
      expect(result.card).toBe('page-1')
      expect(result.viewer).toBe('page-1')
    })

    it('agrees on the image when a PDF sorts ahead of it', async () => {
      const result = await cardAndViewer([
        { id: 'pdf', path: '/p/a.pdf', type: 'pdf', createdAt: 10 },
        { id: 'photo', path: '/p/b.jpg', createdAt: 20 },
      ])

      expect(result.listed).toEqual(['pdf', 'photo'])
      expect(result.card).toBe('photo')
      expect(result.viewer).toBe('photo')
    })

    it('never picks a generated page over its container', async () => {
      const result = await cardAndViewer([
        { id: 'container', path: '/p/z.pdf', type: 'pdf', createdAt: 20 },
        { id: 'page', path: '/p/a_page_1.pdf', type: 'pdf', createdAt: 10, parent: 'container' },
      ])

      expect(result.card).toBe('container')
      expect(result.viewer).toBe('container')
    })

    it('settles two assets imported in the same millisecond the same way', async () => {
      const seeds: AssetSeed[] = [
        { id: 'b', path: '/p/one.jpg', createdAt: 10 },
        { id: 'a', path: '/p/two.jpg', createdAt: 10 },
      ]

      const forward = await cardAndViewer(seeds)
      const reversed = await cardAndViewer([...seeds].reverse())

      expect(forward.card).toBe('a')
      expect(forward.viewer).toBe('a')
      expect(reversed.card).toBe('a')
      expect(reversed.viewer).toBe('a')
    })
  })
})
