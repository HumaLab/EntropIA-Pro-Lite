import { mkdtempSync, readFileSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { DatabaseSync, type SQLInputValue } from 'node:sqlite'
import { describe, it, expect, vi, beforeEach } from 'vitest'
import { applyMigrations } from '../runner'
import { AssetRepo } from './asset.repo'
import { createDrizzleClient } from '../client'
import type { DbClient, DrizzleClient } from '../types'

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
  const deleteMock = createChainMock([])

  const db = {
    select: vi.fn().mockReturnValue(selectMock.proxy),
    insert: vi.fn().mockReturnValue(insertMock.proxy),
    delete: vi.fn().mockReturnValue(deleteMock.proxy),
  } as unknown as DrizzleClient

  return {
    db,
    mocks: {
      select: selectMock,
      insert: insertMock,
      delete: deleteMock,
    },
  }
}

function createOrderedRepo(
  databasePath = ':memory:',
  initialize = true,
  beforeFirstTransaction?: (sqlite: DatabaseSync) => void
) {
  const sqlite = new DatabaseSync(databasePath)
  if (initialize) {
    sqlite.exec(`
      PRAGMA foreign_keys = ON;
      CREATE TABLE items (id TEXT PRIMARY KEY);
      CREATE TABLE assets (
        id TEXT PRIMARY KEY,
        item_id TEXT NOT NULL REFERENCES items(id),
        path TEXT NOT NULL,
        type TEXT NOT NULL,
        sort_index INTEGER NOT NULL DEFAULT 0,
        size INTEGER,
        parent_asset_id TEXT,
        page_number INTEGER,
        created_at INTEGER NOT NULL
      );
      INSERT INTO items(id) VALUES ('item-1');
    `)
  }

  const params = (values: unknown[]) => values as SQLInputValue[]
  const rawClient: DbClient = {
    async execute(sql, values = []) {
      const result = sqlite.prepare(sql).run(...params(values))
      return { rowsAffected: Number(result.changes) }
    },
    async executeBatch(sql) {
      sqlite.exec(sql)
    },
    async executeTransaction(statements) {
      beforeFirstTransaction?.(sqlite)
      beforeFirstTransaction = undefined
      sqlite.exec('BEGIN IMMEDIATE')
      try {
        for (const statement of statements) {
          if (statement.sql.includes(';')) {
            throw new Error('db_execute accepts only a single SQL statement')
          }
          sqlite.prepare(statement.sql).run(...params(statement.params ?? []))
        }
        sqlite.exec('COMMIT')
      } catch (error) {
        sqlite.exec('ROLLBACK')
        throw error
      }
    },
    async select<T>(sql: string, values: unknown[] = []) {
      if (sql.includes(';')) {
        throw new Error('db_select/db_select_rows accept only a single SQL statement')
      }
      return sqlite.prepare(sql).all(...params(values)) as T[]
    },
    async selectRows(sql, values = []) {
      return sqlite
        .prepare(sql)
        .all(...params(values))
        .map((row) => Object.values(row))
    },
  }

  return {
    sqlite,
    rawClient,
    repo: new AssetRepo(createDrizzleClient(rawClient), rawClient),
  }
}

describe('AssetRepo', () => {
  let db: ReturnType<typeof createMockDrizzle>
  let repo: AssetRepo

  beforeEach(() => {
    db = createMockDrizzle()
    repo = new AssetRepo(db.db)
  })

  describe('create', () => {
    it('returns a locally-constructed asset and inserts it without returning()', async () => {
      const valuesMock = vi.fn().mockResolvedValue(undefined)
      db.mocks.insert.chain['values'] = valuesMock

      const result = await repo.create({
        itemId: 'item-1',
        path: '/data/files/paper.pdf',
        type: 'pdf',
        size: 1024,
      })

      expect(valuesMock).toHaveBeenCalledOnce()
      expect(valuesMock.mock.calls[0]?.[0]).toEqual(result)
      expect(typeof result.id).toBe('string')
      expect(result.itemId).toBe('item-1')
      expect(result.path).toBe('/data/files/paper.pdf')
      expect(result.type).toBe('pdf')
      expect(result.size).toBe(1024)
      expect(typeof result.createdAt).toBe('number')
    })

    it('creates asset without size (optional field)', async () => {
      const valuesMock = vi.fn().mockResolvedValue(undefined)
      db.mocks.insert.chain['values'] = valuesMock

      const result = await repo.create({
        itemId: 'item-1',
        path: '/data/files/photo.jpg',
        type: 'image',
      })

      expect(valuesMock).toHaveBeenCalledOnce()
      expect(valuesMock.mock.calls[0]?.[0]).toEqual(result)
      expect(result.size).toBeNull()
    })

    it('uses raw client INSERT when provided', async () => {
      const rawExecuteMock = vi.fn().mockResolvedValue({ rowsAffected: 1 })
      const rawClient = {
        execute: rawExecuteMock,
        select: vi.fn().mockResolvedValue([{ id: 'item-raw-1' }]),
      } as unknown as DbClient
      const repo2 = new AssetRepo(db.db, rawClient)

      const result = await repo2.create({
        itemId: 'item-raw-1',
        path: '/raw/path/file.pdf',
        type: 'pdf',
        size: 42,
      })

      expect(rawExecuteMock).toHaveBeenCalledOnce()
      expect(rawExecuteMock).toHaveBeenCalledWith(
        'INSERT INTO assets (id, item_id, path, type, sort_index, size, parent_asset_id, page_number, created_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)',
        [
          result.id,
          result.itemId,
          result.path,
          result.type,
          result.sortIndex,
          result.size,
          result.parentAssetId,
          result.pageNumber,
          result.createdAt,
        ]
      )
      expect(db.db.insert).not.toHaveBeenCalled()
    })

    it('throws when parent item does not exist (raw client)', async () => {
      const rawExecuteMock = vi.fn().mockResolvedValue({ rowsAffected: 1 })
      const rawClient = {
        execute: rawExecuteMock,
        select: vi.fn().mockResolvedValue([]),
      } as unknown as DbClient
      const repo2 = new AssetRepo(db.db, rawClient)

      await expect(
        repo2.create({
          itemId: 'non-existent-item',
          path: '/raw/path/file.pdf',
          type: 'pdf',
        })
      ).rejects.toThrow('item "non-existent-item" does not exist')

      expect(rawExecuteMock).not.toHaveBeenCalled()
    })
  })

  describe('findByItem', () => {
    it('returns empty array when item has no assets', async () => {
      const result = await repo.findByItem('no-assets-item')
      expect(result).toEqual([])
    })

    it('returns assets for a specific item', async () => {
      const assets = [
        {
          id: 'a1',
          itemId: 'item-1',
          path: '/a.pdf',
          type: 'pdf',
          sortIndex: 0,
          size: 100,
          createdAt: 10,
        },
        {
          id: 'a2',
          itemId: 'item-1',
          path: '/b.jpg',
          type: 'image',
          sortIndex: 0,
          size: 200,
          createdAt: 20,
        },
      ]

      const selectResult = createChainMock(assets)
      ;(db.db.select as ReturnType<typeof vi.fn>).mockReturnValue(selectResult.proxy)

      const result = await repo.findByItem('item-1')
      expect(result).toEqual(assets)
      expect(result).toHaveLength(2)
      expect(selectResult.chain['orderBy']).toHaveBeenCalledOnce()
      expect(result[0]!.type).toBe('pdf')
      expect(result[1]!.type).toBe('image')
    })

    it('keeps A-Z path ordering for multi-asset items without page sort indexes', async () => {
      const unorderedAssets = [
        {
          id: 'b',
          itemId: 'item-1',
          path: '/Zeta.jpg',
          type: 'image',
          sortIndex: 0,
          size: 100,
          createdAt: 10,
        },
        {
          id: 'a',
          itemId: 'item-1',
          path: '/alpha.jpg',
          type: 'image',
          sortIndex: 0,
          size: 100,
          createdAt: 20,
        },
      ]

      const selectResult = createChainMock(unorderedAssets)
      ;(db.db.select as ReturnType<typeof vi.fn>).mockReturnValue(selectResult.proxy)

      const result = await repo.findByItem('item-1')

      expect(result.map((asset) => asset.path)).toEqual(['/alpha.jpg', '/Zeta.jpg'])
    })

    it('preserves original PDF page order for multi-page assets with sort indexes', async () => {
      const lexicographicTrapAssets = [
        {
          id: 'page-10',
          itemId: 'item-1',
          path: '/scan_page_10.png',
          type: 'image',
          sortIndex: 9,
          size: 100,
          createdAt: 10,
        },
        {
          id: 'page-2',
          itemId: 'item-1',
          path: '/scan_page_2.png',
          type: 'image',
          sortIndex: 1,
          size: 100,
          createdAt: 20,
        },
        {
          id: 'page-1',
          itemId: 'item-1',
          path: '/scan_page_1.png',
          type: 'image',
          sortIndex: 0,
          size: 100,
          createdAt: 30,
        },
      ]

      const selectResult = createChainMock(lexicographicTrapAssets)
      ;(db.db.select as ReturnType<typeof vi.fn>).mockReturnValue(selectResult.proxy)

      const result = await repo.findByItem('item-1')

      expect(result.map((asset) => asset.id)).toEqual(['page-1', 'page-2', 'page-10'])
    })
  })

  describe('batched passage reads', () => {
    function seedExtractionTexts(sqlite: DatabaseSync) {
      sqlite.exec(`
        CREATE TABLE extractions (
          id TEXT PRIMARY KEY, asset_id TEXT NOT NULL, text_content TEXT NOT NULL,
          method TEXT NOT NULL, confidence REAL, created_at INTEGER NOT NULL,
          source_path TEXT, source_sha256 TEXT, edited_by_hand_at INTEGER
        );
        CREATE INDEX idx_extractions_asset_id ON extractions(asset_id);
        INSERT INTO extractions (id, asset_id, text_content, method, created_at) VALUES
          ('old', 'page-2', 'old text', 'light', 1),
          ('current', 'page-2', 'edited text', 'light', 2),
          ('empty', 'page-10', '', 'light', 1),
          ('unrequested', 'other-page', 'unrequested text', 'light', 1);
      `)
    }

    it('uses bounded queries and groups document assets in the same order as individual reads', async () => {
      const { sqlite, rawClient, repo } = createOrderedRepo()
      try {
        sqlite.exec(`
          INSERT INTO items(id) VALUES ('item-2'), ('unrequested-item');
          INSERT INTO assets (id, item_id, path, type, sort_index, parent_asset_id, page_number, created_at) VALUES
            ('page-10', 'item-1', 'page-10.png', 'image', 9, 'pdf', 10, 1),
            ('page-2', 'item-1', 'page-2.png', 'image', 1, 'pdf', 2, 2),
            ('pdf', 'item-1', 'source.pdf', 'pdf', 0, NULL, NULL, 3),
            ('other-page', 'item-2', 'Zulu.png', 'image', 0, NULL, NULL, 1),
            ('other-first', 'item-2', 'alpha.png', 'image', 0, NULL, NULL, 2),
            ('not-requested', 'unrequested-item', 'extra.png', 'image', 0, NULL, NULL, 3);
        `)
        const selectRows = rawClient.selectRows.bind(rawClient)
        const selects = vi.spyOn(rawClient, 'selectRows')
        const ids = ['item-2', ...Array.from({ length: 64 }, (_, i) => `missing-${i}`), 'item-1']
        const grouped = await repo.findByItems([...ids, 'item-2'])

        expect(selects.mock.calls.map(([, params]) => params)).toEqual([
          ids.slice(0, 64),
          ids.slice(64),
        ])
        const expected = new Map([
          ['item-2', await repo.findByItem('item-2')],
          ['item-1', await repo.findByItem('item-1')],
        ])
        expect(grouped).toEqual(expected)
        expect(grouped.get('item-1')?.map((asset) => asset.id)).toEqual([
          'pdf',
          'page-2',
          'page-10',
        ])

        const select = rawClient.select.bind(rawClient)
        selects.mockImplementation(async (sql, params) => {
          if (params?.includes('missing-63')) throw new Error('batch unreadable')
          return selectRows(sql, params)
        })
        const individual = vi.spyOn(rawClient, 'select').mockImplementation(async (sql, params) => {
          if (params?.includes('missing-63')) throw new Error('item unreadable')
          return select(sql, params)
        })
        expect(await repo.findByItems(ids)).toEqual(expected)
        expect(individual.mock.calls.map(([, params]) => params)).toEqual([
          ['missing-63'],
          ['item-1'],
        ])
      } finally {
        sqlite.close()
      }
    })

    it('reads only requested latest extraction texts and keeps successful reads when a batch fails', async () => {
      const { sqlite, rawClient, repo } = createOrderedRepo()
      try {
        seedExtractionTexts(sqlite)
        const selectRows = rawClient.selectRows.bind(rawClient)
        const selects = vi.spyOn(rawClient, 'selectRows')
        const ids = [
          'page-2',
          ...Array.from({ length: 63 }, (_, i) => `missing-${i}`),
          'page-10',
          'failed',
        ]
        expect(await repo.findExtractionTexts([...ids, 'page-2'])).toEqual(
          new Map([
            ['page-2', 'edited text'],
            ['page-10', ''],
          ])
        )
        expect(selects.mock.calls.map(([, params]) => params)).toEqual([
          ids.slice(0, 64),
          ids.slice(64),
        ])
        selects.mockClear().mockImplementation(async (sql, params) => {
          if (params?.includes('failed')) throw new Error('unreadable')
          return selectRows(sql, params)
        })
        expect(await repo.findExtractionTexts(ids)).toEqual(
          new Map([
            ['page-2', 'edited text'],
            ['page-10', ''],
          ])
        )
        expect(selects.mock.calls.map(([, params]) => params)).toEqual([
          ids.slice(0, 64),
          ['page-10', 'failed'],
          ['page-10', 1],
          ['failed', 1],
        ])
      } finally {
        sqlite.close()
      }
    })
  })

  describe('createAfter', () => {
    function seed(sqlite: DatabaseSync) {
      const insert = sqlite.prepare(
        'INSERT INTO assets (id, item_id, path, type, sort_index, size, created_at) VALUES (?, ?, ?, ?, ?, ?, ?)'
      )
      insert.run('a', 'item-1', '/A.png', 'image', 0, 10, 1)
      insert.run('b', 'item-1', '/B.png', 'image', 0, 20, 2)
      insert.run('c', 'item-1', '/C.png', 'image', 0, 30, 3)
      insert.run('d', 'item-1', '/D.png', 'image', 0, 40, 4)
    }

    async function copy(repo: AssetRepo, sourceId: string, path: string) {
      return repo.createAfter(sourceId, {
        itemId: 'item-1',
        path,
        type: 'image',
        size: 10,
      })
    }

    async function expectOrder(repo: AssetRepo, ids: string[]) {
      const rows = await repo.findByItem('item-1')
      expect(rows.map((asset) => asset.id)).toEqual(ids)
      expect(rows.map((asset) => asset.sortIndex)).toEqual(ids.map((_, index) => index))
    }

    it.each([false, true])('only invalidates when tied OCR order changes: %s', async (reversed) => {
      const { sqlite, rawClient, repo } = createOrderedRepo(':memory:', false)
      try {
        await applyMigrations(rawClient)
        sqlite.exec(`
          INSERT INTO collections(id,name,created_at,updated_at) VALUES ('c','C',0,0);
          INSERT INTO items(id,title,collection_id,created_at,updated_at)
            VALUES ('item-1','Doc','c',0,0);
        `)
        seed(sqlite)
        sqlite.exec(`
          INSERT INTO extractions(id,asset_id,text_content,method,created_at)
          SELECT id,id,id,'ocr',${reversed ? '-created_at' : '0'} FROM assets;
        `)
        sqlite.exec(
          readFileSync(
            new URL(
              '../../../../apps/desktop/src-tauri/src/alias_revisions/schema.sql',
              import.meta.url
            ),
            'utf8'
          )
        )
        const created = await copy(repo, 'a', '/copy.png')
        await expectOrder(repo, ['a', created.id, 'b', 'c', 'd'])
        const scope = sqlite
          .prepare(
            "SELECT change_id FROM alias_revision_scopes WHERE item_id='item-1' AND asset_id IS NULL"
          )
          .get()
        if (reversed) expect(scope?.change_id).toBeGreaterThan(0)
        else expect(scope?.change_id).toBe(0)
      } finally {
        sqlite.close()
      }
    })

    it('persists first, middle and last copies at source plus one with contiguous positions', async () => {
      const { sqlite, repo } = createOrderedRepo()
      try {
        seed(sqlite)

        const middle = await copy(repo, 'b', '/B-copy.png')
        await expectOrder(repo, ['a', 'b', middle.id, 'c', 'd'])

        const first = await copy(repo, 'a', '/A-copy.png')
        await expectOrder(repo, ['a', first.id, 'b', middle.id, 'c', 'd'])

        const last = await copy(repo, 'd', '/D-copy.png')
        await expectOrder(repo, ['a', first.id, 'b', middle.id, 'c', 'd', last.id])
      } finally {
        sqlite.close()
      }
    })

    it('keeps the persisted order after closing and reopening the database', async () => {
      const directory = mkdtempSync(join(tmpdir(), 'entropia-asset-order-'))
      const databasePath = join(directory, 'store.sqlite')
      let activeDatabase: DatabaseSync | null = null

      try {
        const firstSession = createOrderedRepo(databasePath)
        activeDatabase = firstSession.sqlite
        seed(firstSession.sqlite)
        const created = await copy(firstSession.repo, 'b', '/B-copy.png')
        const expectedIds = ['a', 'b', created.id, 'c', 'd']
        await expectOrder(firstSession.repo, expectedIds)

        firstSession.sqlite.close()
        activeDatabase = null

        const reopenedSession = createOrderedRepo(databasePath, false)
        activeDatabase = reopenedSession.sqlite
        await expectOrder(reopenedSession.repo, expectedIds)
      } finally {
        activeDatabase?.close()
        rmSync(directory, { recursive: true, force: true })
      }
    })

    it('puts the newest repeated copy after the original and can duplicate that copy', async () => {
      const { sqlite, repo } = createOrderedRepo()
      try {
        seed(sqlite)
        const older = await copy(repo, 'b', '/B-copy-1.png')
        const newer = await copy(repo, 'b', '/B-copy-2.png')
        const copyOfCopy = await copy(repo, newer.id, '/B-copy-2-copy.png')

        await expectOrder(repo, ['a', 'b', newer.id, copyOfCopy.id, older.id, 'c', 'd'])
      } finally {
        sqlite.close()
      }
    })

    it('normalizes an existing non-zero display order before insertion', async () => {
      const { sqlite, repo } = createOrderedRepo()
      try {
        sqlite.exec(`
          INSERT INTO assets VALUES
            ('late', 'item-1', '/Z.png', 'image', 4, NULL, NULL, NULL, 1),
            ('source', 'item-1', '/A.png', 'image', 2, NULL, NULL, NULL, 2),
            ('tie', 'item-1', '/B.png', 'image', 2, NULL, NULL, NULL, 3)
        `)
        const created = await copy(repo, 'source', '/source-copy.png')

        await expectOrder(repo, ['source', created.id, 'tie', 'late'])
      } finally {
        sqlite.close()
      }
    })

    it('keeps Unicode legacy order stable when insertion establishes sort indexes', async () => {
      const { sqlite, repo } = createOrderedRepo()
      try {
        sqlite.exec(`
          INSERT INTO assets VALUES
            ('accent', 'item-1', '/Á.png', 'image', 0, NULL, NULL, NULL, 1),
            ('ascii', 'item-1', '/Z.png', 'image', 0, NULL, NULL, NULL, 2)
        `)
        expect((await repo.findByItem('item-1')).map((asset) => asset.id)).toEqual([
          'accent',
          'ascii',
        ])

        const created = await copy(repo, 'accent', '/accent-copy.png')

        await expectOrder(repo, ['accent', created.id, 'ascii'])
      } finally {
        sqlite.close()
      }
    })

    it('retries a stale snapshot and returns the persisted source-relative position', async () => {
      const { sqlite, repo } = createOrderedRepo(':memory:', true, (database) => {
        database
          .prepare(
            'INSERT INTO assets (id, item_id, path, type, sort_index, size, created_at) VALUES (?, ?, ?, ?, ?, ?, ?)'
          )
          .run('between', 'item-1', '/AB.png', 'image', 0, 10, 5)
      })
      try {
        seed(sqlite)

        const created = await copy(repo, 'b', '/B-copy.png')

        expect(created.sortIndex).toBe(3)
        await expectOrder(repo, ['a', 'between', 'b', created.id, 'c', 'd'])
      } finally {
        sqlite.close()
      }
    })
  })

  describe('findById', () => {
    it('returns null when asset not found', async () => {
      const selectResult = createChainMock([])
      ;(db.db.select as ReturnType<typeof vi.fn>).mockReturnValue(selectResult.proxy)

      const result = await repo.findById('non-existent')
      expect(result).toBeNull()
    })

    it('returns the asset when found', async () => {
      const asset = {
        id: 'found-1',
        itemId: 'item-1',
        path: '/doc.pdf',
        type: 'pdf',
        size: 512,
        createdAt: 1,
      }
      const selectResult = createChainMock([asset])
      ;(db.db.select as ReturnType<typeof vi.fn>).mockReturnValue(selectResult.proxy)

      const result = await repo.findById('found-1')
      expect(result).toEqual(asset)
      expect(result!.id).toBe('found-1')
      expect(result!.size).toBe(512)
    })
  })

  describe('findByParentAssetId', () => {
    it('returns page children in deterministic page order', async () => {
      const rawClient = {
        execute: vi.fn(),
        executeBatch: vi.fn(),
        select: vi.fn().mockResolvedValue([
          {
            id: 'page-1',
            item_id: 'item-1',
            path: '/pages/0001.png',
            type: 'image',
            sort_index: 1,
            size: 10,
            parent_asset_id: 'pdf-1',
            page_number: 1,
            created_at: 1,
          },
          {
            id: 'page-2',
            item_id: 'item-1',
            path: '/pages/0002.png',
            type: 'image',
            sort_index: 2,
            size: 10,
            parent_asset_id: 'pdf-1',
            page_number: 2,
            created_at: 2,
          },
        ]),
      } as unknown as DbClient
      const repoWithRaw = new AssetRepo(db.db, rawClient)

      const children = await repoWithRaw.findByParentAssetId('pdf-1')

      expect(children.map((asset) => asset.pageNumber)).toEqual([1, 2])
      expect(children.every((asset) => asset.parentAssetId === 'pdf-1')).toBe(true)
    })
  })

  describe('hasEmbedding', () => {
    it('asks vec_assets for that one asset', async () => {
      const select = vi.fn().mockResolvedValue([{ embedded: 1 }])
      const rawClient = {
        execute: vi.fn(),
        executeBatch: vi.fn(),
        select,
      } as unknown as DbClient
      const repoWithRaw = new AssetRepo(db.db, rawClient)

      expect(await repoWithRaw.hasEmbedding('asset-9')).toBe(true)
      expect(select).toHaveBeenCalledWith(
        'SELECT COUNT(*) AS embedded FROM vec_assets WHERE asset_id = ?',
        ['asset-9']
      )
    })

    it('reports false when the asset has no vector row', async () => {
      const rawClient = {
        execute: vi.fn(),
        executeBatch: vi.fn(),
        select: vi.fn().mockResolvedValue([{ embedded: 0 }]),
      } as unknown as DbClient

      expect(await new AssetRepo(db.db, rawClient).hasEmbedding('asset-9')).toBe(false)
    })

    it('reports false without a raw client instead of throwing', async () => {
      await expect(new AssetRepo(db.db).hasEmbedding('asset-9')).resolves.toBe(false)
    })
  })

  describe('delete', () => {
    it('completes without error', async () => {
      await expect(repo.delete('del-1')).resolves.toBeUndefined()
    })
  })

  describe('deleteWithCascade', () => {
    it('throws when rawClient is not provided', async () => {
      const repoNoRaw = new AssetRepo(db.db)
      await expect(repoNoRaw.deleteWithCascade('asset-1')).rejects.toThrow(
        'deleteWithCascade requires a rawClient'
      )
    })

    it('throws when asset is not found', async () => {
      // Mock Drizzle select for findById to return empty
      const selectResult = createChainMock([])
      ;(db.db.select as ReturnType<typeof vi.fn>).mockReturnValue(selectResult.proxy)

      const rawClient = {
        execute: vi.fn().mockResolvedValue({ rowsAffected: 1 }),
        executeBatch: vi.fn().mockResolvedValue(undefined),
        executeTransaction: vi.fn().mockResolvedValue(undefined),
        select: vi.fn().mockResolvedValue([]),
      } as unknown as DbClient
      const repoWithRaw = new AssetRepo(db.db, rawClient)

      await expect(repoWithRaw.deleteWithCascade('non-existent')).rejects.toThrow(
        'Asset not found: non-existent'
      )
    })

    it('returns the deleted asset and executes one parameterized transaction', async () => {
      const asset = {
        id: 'asset-1',
        itemId: 'item-1',
        path: '/app-data/assets/coll-1/item-1/uuid_file.pdf',
        type: 'pdf',
        size: 1024,
        createdAt: 100,
      }

      // Mock Drizzle select for findById (used by deleteWithCascade)
      const selectResult = createChainMock([asset])
      ;(db.db.select as ReturnType<typeof vi.fn>).mockReturnValue(selectResult.proxy)

      const executeTransaction = vi.fn().mockResolvedValue(undefined)
      const rawClient = {
        execute: vi.fn().mockResolvedValue({ rowsAffected: 1 }),
        executeBatch: vi.fn().mockResolvedValue(undefined),
        executeTransaction,
        select: vi.fn().mockResolvedValue([asset]),
      } as unknown as DbClient & { executeTransaction: ReturnType<typeof vi.fn> }
      const repoWithRaw = new AssetRepo(db.db, rawClient)

      const result = await repoWithRaw.deleteWithCascade('asset-1')

      expect(result).toEqual(asset)
      expect(executeTransaction).toHaveBeenCalledOnce()
      const statements = executeTransaction.mock.calls[0]?.[0] as Array<{
        sql: string
        params: unknown[]
      }>
      const sql = statements.map((statement) => statement.sql).join('\n')
      // The command holds the transaction; every entry is a single statement.
      expect(sql).not.toContain('BEGIN')
      expect(sql).not.toContain('COMMIT')
      expect(statements.every((statement) => !statement.sql.includes(';'))).toBe(true)
      expect(sql).toContain('DELETE FROM extractions')
      expect(sql).toContain('DELETE FROM layouts')
      expect(sql).toContain('DELETE FROM transcriptions')
      expect(sql).toContain('DELETE FROM transcription_versions WHERE asset_id = ?')
      expect(sql).toContain('DELETE FROM llm_results')
      expect(sql).toContain('DELETE FROM annotations')
      expect(sql).toContain('DELETE FROM entities')
      expect(sql).toContain('DELETE FROM triples')
      expect(sql).toContain('DELETE FROM vec_assets')
      expect(sql).toContain(
        'DELETE FROM entities WHERE asset_id IN (SELECT id FROM assets WHERE parent_asset_id = ?)'
      )
      expect(sql).toContain(
        'DELETE FROM llm_results WHERE target_id IN (SELECT id FROM assets WHERE parent_asset_id = ?)'
      )
      expect(sql).toContain('DELETE FROM assets WHERE parent_asset_id = ?')
      expect(sql).toContain('DELETE FROM assets WHERE id = ?')
      // The id travels bound, never interpolated into the SQL.
      expect(statements.some((statement) => statement.sql.includes('asset-1'))).toBe(false)
      expect(statements.every((statement) => statement.params.includes('asset-1'))).toBe(true)
    })

    it('removes only deleted asset scoped derived data', async () => {
      const asset = {
        id: 'asset-1',
        itemId: 'item-1',
        path: '/app-data/assets/coll-1/item-1/asset-1.pdf',
        type: 'pdf',
        size: 1024,
        createdAt: 100,
      }
      const otherAsset = {
        id: 'asset-2',
        itemId: 'item-1',
        path: '/app-data/assets/coll-1/item-1/asset-2.pdf',
        type: 'pdf',
        size: 2048,
        createdAt: 101,
      }
      const itemLevelEntity = { id: 'entity-item', item_id: 'item-1', asset_id: null }
      const itemLevelTriple = { id: 'triple-item', item_id: 'item-1', asset_id: null }
      const tables = {
        assets: [asset, otherAsset],
        extractions: [
          { id: 'extraction-1', asset_id: 'asset-1' },
          { id: 'extraction-2', asset_id: 'asset-2' },
        ],
        layouts: [
          { id: 'layout-1', asset_id: 'asset-1' },
          { id: 'layout-2', asset_id: 'asset-2' },
        ],
        transcriptions: [
          { id: 'transcription-1', asset_id: 'asset-1' },
          { id: 'transcription-2', asset_id: 'asset-2' },
        ],
        llm_results: [
          { id: 'llm-1', target_id: 'asset-1', target_type: 'asset' },
          { id: 'llm-2', target_id: 'asset-2', target_type: 'asset' },
          { id: 'llm-item', target_id: 'item-1', target_type: 'item' },
        ],
        annotations: [
          { id: 'annotation-1', asset_id: 'asset-1' },
          { id: 'annotation-2', asset_id: 'asset-2' },
        ],
        entities: [
          { id: 'entity-1', asset_id: 'asset-1' },
          { id: 'entity-2', asset_id: 'asset-2' },
          itemLevelEntity,
        ],
        triples: [
          { id: 'triple-1', asset_id: 'asset-1' },
          { id: 'triple-2', asset_id: 'asset-2' },
          itemLevelTriple,
        ],
        vec_assets: [{ asset_id: 'asset-1' }, { asset_id: 'asset-2' }],
      }

      const selectResult = createChainMock([asset])
      ;(db.db.select as ReturnType<typeof vi.fn>).mockReturnValue(selectResult.proxy)

      const executeTransaction = vi
        .fn()
        .mockImplementation(async (statements: Array<{ sql: string; params?: unknown[] }>) => {
          for (const { sql } of statements) {
            if (sql.includes('DELETE FROM extractions')) {
              tables.extractions = tables.extractions.filter((row) => row.asset_id !== 'asset-1')
            } else if (sql.includes('DELETE FROM layouts')) {
              tables.layouts = tables.layouts.filter((row) => row.asset_id !== 'asset-1')
            } else if (sql.includes('DELETE FROM transcriptions')) {
              tables.transcriptions = tables.transcriptions.filter(
                (row) => row.asset_id !== 'asset-1'
              )
            } else if (sql.includes('DELETE FROM llm_results')) {
              tables.llm_results = tables.llm_results.filter(
                (row) =>
                  !(
                    row.target_id === 'asset-1' &&
                    (row.target_type === 'asset' || row.target_type === 'unknown')
                  )
              )
            } else if (sql.includes('DELETE FROM annotations')) {
              tables.annotations = tables.annotations.filter((row) => row.asset_id !== 'asset-1')
            } else if (sql.includes('DELETE FROM entities')) {
              tables.entities = tables.entities.filter((row) => row.asset_id !== 'asset-1')
            } else if (sql.includes('DELETE FROM triples')) {
              tables.triples = tables.triples.filter((row) => row.asset_id !== 'asset-1')
            } else if (sql.includes('DELETE FROM vec_assets')) {
              tables.vec_assets = tables.vec_assets.filter((row) => row.asset_id !== 'asset-1')
            } else if (sql.includes('DELETE FROM assets')) {
              tables.assets = tables.assets.filter((row) => row.id !== 'asset-1')
            }
          }
        })
      const rawClient = {
        execute: vi.fn().mockResolvedValue({ rowsAffected: 1 }),
        executeBatch: vi.fn().mockResolvedValue(undefined),
        executeTransaction,
        select: vi.fn().mockResolvedValue([asset]),
      } as unknown as DbClient
      const repoWithRaw = new AssetRepo(db.db, rawClient)

      const result = await repoWithRaw.deleteWithCascade('asset-1')

      expect(result).toEqual(asset)
      expect(executeTransaction).toHaveBeenCalledOnce()
      expect(tables.assets).toEqual([otherAsset])
      expect(tables.extractions).toEqual([{ id: 'extraction-2', asset_id: 'asset-2' }])
      expect(tables.layouts).toEqual([{ id: 'layout-2', asset_id: 'asset-2' }])
      expect(tables.transcriptions).toEqual([{ id: 'transcription-2', asset_id: 'asset-2' }])
      expect(tables.annotations).toEqual([{ id: 'annotation-2', asset_id: 'asset-2' }])
      expect(tables.entities).toEqual([{ id: 'entity-2', asset_id: 'asset-2' }, itemLevelEntity])
      expect(tables.triples).toEqual([{ id: 'triple-2', asset_id: 'asset-2' }, itemLevelTriple])
      expect(tables.vec_assets).toEqual([{ asset_id: 'asset-2' }])
      expect(tables.llm_results).toEqual([
        { id: 'llm-2', target_id: 'asset-2', target_type: 'asset' },
        { id: 'llm-item', target_id: 'item-1', target_type: 'item' },
      ])
    })

    it('binds an asset id with single quotes instead of interpolating it', async () => {
      const asset = {
        id: "asset-'quoted",
        itemId: 'item-1',
        path: '/app-data/assets/coll-1/item-1/quoted.pdf',
        type: 'pdf',
        size: 1024,
        createdAt: 100,
      }

      const selectResult = createChainMock([asset])
      ;(db.db.select as ReturnType<typeof vi.fn>).mockReturnValue(selectResult.proxy)

      const executeTransaction = vi.fn().mockResolvedValue(undefined)
      const rawClient = {
        execute: vi.fn().mockResolvedValue({ rowsAffected: 1 }),
        executeBatch: vi.fn(),
        executeTransaction,
        select: vi.fn().mockResolvedValue([asset]),
      } as unknown as DbClient & { executeTransaction: ReturnType<typeof vi.fn> }
      const repoWithRaw = new AssetRepo(db.db, rawClient)

      await repoWithRaw.deleteWithCascade("asset-'quoted")

      const statements = executeTransaction.mock.calls[0]?.[0] as Array<{
        sql: string
        params: unknown[]
      }>
      expect(statements.some((statement) => statement.sql.includes("asset-'quoted"))).toBe(false)
      expect(statements.every((statement) => statement.params.includes("asset-'quoted"))).toBe(true)
    })

    it('rethrows error when the transaction fails', async () => {
      const asset = {
        id: 'asset-1',
        itemId: 'item-1',
        path: '/app-data/assets/coll-1/item-1/uuid_file.pdf',
        type: 'pdf',
        size: 1024,
        createdAt: 100,
      }

      // Mock Drizzle select for findById (used by deleteWithCascade)
      const selectResult = createChainMock([asset])
      ;(db.db.select as ReturnType<typeof vi.fn>).mockReturnValue(selectResult.proxy)

      const rawClient = {
        execute: vi.fn().mockResolvedValue({ rowsAffected: 1 }),
        executeBatch: vi.fn(),
        executeTransaction: vi.fn().mockRejectedValue(new Error('constraint violation')),
        select: vi.fn().mockResolvedValue([asset]),
      } as unknown as DbClient
      const repoWithRaw = new AssetRepo(db.db, rawClient)

      await expect(repoWithRaw.deleteWithCascade('asset-1')).rejects.toThrow(
        'Failed to delete asset cascade for asset-1: constraint violation'
      )
      // The command is atomic and rolls back server-side; the repo sends no ROLLBACK.
      expect(rawClient.executeBatch).not.toHaveBeenCalled()
    })
  })
})
