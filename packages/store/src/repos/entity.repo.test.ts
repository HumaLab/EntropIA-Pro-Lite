import { readFileSync } from 'node:fs'
import { DatabaseSync } from 'node:sqlite'
import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest'
import { EntityRepo } from './entity.repo'
import { TripleRepo } from './triple.repo'
import { applyMigrations } from '../runner'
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

describe('EntityRepo', () => {
  let db: ReturnType<typeof createMockDrizzle>
  let repo: EntityRepo

  beforeEach(() => {
    db = createMockDrizzle()
    repo = new EntityRepo(db.db)
  })

  describe('findByItemId', () => {
    it('returns empty array when no entities exist for item', async () => {
      const selectResult = createChainMock([])
      ;(db.db.select as ReturnType<typeof vi.fn>).mockReturnValue(selectResult.proxy)

      const result = await repo.findByItemId('item-1')
      expect(result).toEqual([])
    })

    it('returns entities for a given item', async () => {
      const now = Date.now()
      const entityRows = [
        {
          id: 'e1',
          itemId: 'item-1',
          entityType: 'person',
          value: 'Don Pedro',
          startOffset: 0,
          endOffset: 9,
          confidence: 0.95,
          createdAt: now,
        },
        {
          id: 'e2',
          itemId: 'item-1',
          entityType: 'place',
          value: 'Buenos Aires',
          startOffset: 20,
          endOffset: 32,
          confidence: 1.0,
          createdAt: now,
        },
      ]
      const selectResult = createChainMock(entityRows)
      ;(db.db.select as ReturnType<typeof vi.fn>).mockReturnValue(selectResult.proxy)

      const result = await repo.findByItemId('item-1')
      expect(result).toHaveLength(2)
      expect(result[0]!.value).toBe('Don Pedro')
      expect(result[1]!.value).toBe('Buenos Aires')
    })
  })

  describe('findByItemIdAndType', () => {
    it('returns only entities matching the specified type', async () => {
      const now = Date.now()
      const entityRows = [
        {
          id: 'e1',
          itemId: 'item-1',
          entityType: 'person',
          value: 'Don Pedro',
          startOffset: 0,
          endOffset: 9,
          confidence: 0.9,
          createdAt: now,
        },
      ]
      const selectResult = createChainMock(entityRows)
      ;(db.db.select as ReturnType<typeof vi.fn>).mockReturnValue(selectResult.proxy)

      const result = await repo.findByItemIdAndType('item-1', 'person')
      expect(result).toHaveLength(1)
      expect(result[0]!.entityType).toBe('person')
    })

    it('returns empty array when no entities match type', async () => {
      const selectResult = createChainMock([])
      ;(db.db.select as ReturnType<typeof vi.fn>).mockReturnValue(selectResult.proxy)

      const result = await repo.findByItemIdAndType('item-1', 'date')
      expect(result).toEqual([])
    })
  })

  describe('create', () => {
    it('creates and returns a new entity with generated id', async () => {
      const now = Date.now()
      const newEntity = {
        id: 'generated-uuid',
        itemId: 'item-1',
        entityType: 'person',
        value: 'Don Pedro',
        startOffset: 0,
        endOffset: 9,
        confidence: 0.95,
        createdAt: now,
      }

      const returningMock = vi.fn().mockResolvedValue([newEntity])
      const valuesMock = vi.fn().mockReturnValue({ returning: returningMock })
      db.mocks.insert.chain['values'] = valuesMock

      const result = await repo.create({
        itemId: 'item-1',
        entityType: 'person',
        value: 'Don Pedro',
        startOffset: 0,
        endOffset: 9,
        confidence: 0.95,
        createdAt: now,
      })

      expect(result.value).toBe('Don Pedro')
      expect(result.entityType).toBe('person')
      expect(result.itemId).toBe('item-1')
    })

    it('creates entity with default confidence when not provided', async () => {
      const now = Date.now()
      const newEntity = {
        id: 'uuid-2',
        itemId: 'item-2',
        entityType: 'place',
        value: 'Córdoba',
        startOffset: 5,
        endOffset: 12,
        confidence: 1.0,
        createdAt: now,
      }

      const returningMock = vi.fn().mockResolvedValue([newEntity])
      const valuesMock = vi.fn().mockReturnValue({ returning: returningMock })
      db.mocks.insert.chain['values'] = valuesMock

      const result = await repo.create({
        itemId: 'item-2',
        entityType: 'place',
        value: 'Córdoba',
        startOffset: 5,
        endOffset: 12,
        createdAt: now,
      })

      expect(result.value).toBe('Córdoba')
      expect(result.confidence).toBe(1.0)
    })
  })

  describe('update', () => {
    it('invalidates stale coordinates when an entity value changes', async () => {
      await repo.update('place-1', { entityType: 'place', value: 'Mar del Plata' })

      expect(db.mocks.update.chain['set']).toHaveBeenCalledWith(
        expect.objectContaining({
          value: 'Mar del Plata',
          latitude: null,
          longitude: null,
          geoStatus: 'pending',
        })
      )
    })
  })

  describe('manual location', () => {
    it('persists signed coordinates separately from geocoding coordinates', async () => {
      await repo.setManualLocation('place-1', -34.6037, -58.3816)

      expect(db.mocks.update.chain['set']).toHaveBeenCalledWith({
        manualLatitude: -34.6037,
        manualLongitude: -58.3816,
      })
    })

    it('resets the entity to its automatic location', async () => {
      await repo.resetManualLocation('place-1')

      expect(db.mocks.update.chain['set']).toHaveBeenCalledWith({
        manualLatitude: null,
        manualLongitude: null,
      })
    })

    it('rejects coordinates outside Leaflet latitude bounds', async () => {
      await expect(repo.setManualLocation('place-1', 91, -58.3816)).rejects.toThrow(RangeError)
    })
  })

  describe('deleteByItemId', () => {
    it('calls delete for the given item id without error', async () => {
      await expect(repo.deleteByItemId('item-1')).resolves.toBeUndefined()
    })

    it('delete is called on the db (verifies the method executes)', async () => {
      const deleteSpy = vi.fn().mockReturnValue({
        where: vi.fn().mockResolvedValue({ rowsAffected: 3 }),
      })
      ;(db.db.delete as ReturnType<typeof vi.fn>).mockImplementation(deleteSpy)

      await repo.deleteByItemId('item-1')
      expect(deleteSpy).toHaveBeenCalled()
    })
  })

  describe('collection queries with SQLite', () => {
    let sqlite: DatabaseSync
    let realRepo: EntityRepo

    function shim(source: DatabaseSync): DbClient {
      return {
        async execute(sql, params = []) {
          return {
            rowsAffected: Number(source.prepare(sql).run(...(params as never[])).changes),
          }
        },
        async executeBatch(sql) {
          source.exec(sql)
        },
        async select<T>(sql: string, params: unknown[] = []) {
          return source.prepare(sql).all(...(params as never[])) as T[]
        },
        async selectRows(sql, params = []) {
          return source
            .prepare(sql)
            .all(...(params as never[]))
            .map(Object.values)
        },
      }
    }

    beforeEach(async () => {
      sqlite = new DatabaseSync(':memory:')
      sqlite.exec('PRAGMA foreign_keys = ON;')
      await applyMigrations(shim(sqlite))
      sqlite.exec(
        `INSERT INTO collections (id, name, created_at, updated_at) VALUES ('col-1', 'One', 0, 0)`
      )
      sqlite.exec(
        `INSERT INTO items (id, title, collection_id, metadata, created_at, updated_at)
         VALUES ('item-1', 'Doc', 'col-1', NULL, 0, 0)`
      )
      realRepo = new EntityRepo(createDrizzleClient(shim(sqlite)) as DrizzleClient)
    })

    afterEach(() => {
      sqlite.close()
    })

    it('loads graph rows in three reads with the same order and exclusions as item queries', async () => {
      sqlite.exec(`
        INSERT INTO collections (id, name, created_at, updated_at) VALUES ('other', 'Other', 0, 0);
        INSERT INTO items (id, title, collection_id, created_at, updated_at) VALUES
          ('b', 'abc', 'col-1', 0, 0), ('a', 'ABC', 'col-1', 0, 0), ('c', 'C', 'other', 0, 0);
        INSERT INTO triples (id, item_id, subject, predicate, object, created_at) VALUES
          ('x', 'c', 'X', 'p', 'Y', 0), ('z', 'b', 'B', 'p', 'C', 0),
          ('t', 'a', 'A', 'p', 'B', 0), ('s', 'a', 'A', 'p', 'C', 0);
        INSERT INTO entities (id, item_id, entity_type, value, source, created_at) VALUES
          ('1', 'b', 'place', 'B', NULL, 0), ('2', 'a', 'person', 'A', 'manual', 0),
          ('3', 'a', 'place', 'C', 'manual_deleted', 0), ('4', 'c', 'place', 'X', NULL, 0);
      `)
      const client = shim(sqlite)
      const reads = vi.spyOn(client, 'selectRows')
      const repo = new TripleRepo(createDrizzleClient(client))
      const rows = await repo.findGraphRows('col-1')
      expect(reads).toHaveBeenCalledTimes(3)
      expect(rows.items).toEqual([
        { id: 'a', title: 'ABC' },
        { id: 'b', title: 'abc' },
        { id: 'item-1', title: 'Doc' },
      ])
      const ids = rows.items.map((item) => item.id)
      expect(rows.triples).toEqual(
        (await Promise.all(ids.map((id) => repo.findByItemId(id)))).flat()
      )
      expect(rows.entities).toEqual(
        (await Promise.all(ids.map((id) => realRepo.findByItemId(id)))).flat()
      )
    })

    it('ships only passage fields for the viewer without losing evidence or mention order', async () => {
      sqlite.exec(`
        INSERT INTO triples (id, item_id, asset_id, subject, predicate, object, created_at, evidence_text, evidence_start, evidence_end)
        VALUES ('z', 'item-1', 'page', 'A', 'p', 'B', 1700000000001, 'A p B', 0, 5),
               ('a', 'item-1', NULL, 'A', 'q', 'B', 1700000000000, 'A q B', NULL, NULL);
        INSERT INTO entities (id, item_id, asset_id, entity_type, value, source, created_at, start_offset, end_offset) VALUES
          ('z', 'item-1', 'page', 'person', 'A', 'manual', 0, 0, 1),
          ('y', 'item-1', NULL, 'organization', 'A', NULL, 0, 0, 1),
          ('x', 'item-1', NULL, 'place', 'C', 'manual_deleted', 0, 0, 1);
      `)
      const insert = sqlite.prepare(`
        INSERT INTO triples (id, item_id, subject, predicate, object, created_at)
        VALUES (?, 'item-1', 'Álvaro', 'visita', 'Lima', 1700000000002)
      `)
      for (let i = 0; i < 1000; i++) insert.run(`synthetic-${i}`)

      const client = shim(sqlite)
      const reads = vi.spyOn(client, 'selectRows')
      const repo = new TripleRepo(createDrizzleClient(client))
      const full = await repo.findGraphRows('col-1')
      const fullTripleRows = await reads.mock.results[1]!.value
      reads.mockClear()
      const view = await repo.findGraphPassages('col-1')
      expect(reads).toHaveBeenCalledTimes(3)
      const passageTripleRows = await reads.mock.results[1]!.value
      const bytes = (data: unknown) => new TextEncoder().encode(JSON.stringify(data)).byteLength
      // Removing a timestamp from a JSON row also removes one comma.
      const timestampBytes = full.triples.reduce(
        (sum, { createdAt }) => sum + bytes(createdAt) + 1,
        0
      )
      expect(bytes(fullTripleRows) - bytes(passageTripleRows)).toBe(timestampBytes)
      expect(view.items).toEqual(full.items)
      expect(full.triples.slice(0, 2).map(({ id, createdAt }) => [id, createdAt])).toEqual([
        ['z', 1700000000001],
        ['a', 1700000000000],
      ])
      expect(view.triples).toEqual(
        full.triples.map(({ createdAt: _createdAt, ...triple }) => triple)
      )
      expect(view.entities).toEqual([
        {
          itemId: 'item-1',
          assetId: 'page',
          entityType: 'person',
          value: 'A',
          startOffset: 0,
          endOffset: 1,
        },
        {
          itemId: 'item-1',
          assetId: null,
          entityType: 'organization',
          value: 'A',
          startOffset: 0,
          endOffset: 1,
        },
      ])
      const mentions = await reads.mock.results[2]!.value
      expect(mentions).toHaveLength(2)
      expect(mentions[0]).toHaveLength(6)
    })

    function seed(value: string, type: string, source: string | null, count: number): void {
      const insert = sqlite.prepare(
        `INSERT INTO entities (id, item_id, entity_type, value, source, created_at)
         VALUES (?, 'item-1', ?, ?, ?, 0)`
      )
      for (let index = 0; index < count; index += 1) {
        insert.run(`${value}-${type}-${source ?? 'live'}-${index}`, type, value, source)
      }
    }

    it('returns distinct person values with mention counts across the archive', async () => {
      seed('Carmela Cuevas', 'person', null, 2)
      seed('Mdme. Cuevas', 'person', null, 3)
      seed('Buenos Aires', 'place', null, 5)

      expect(await realRepo.listDistinctValues({ types: ['person'] })).toEqual([
        { value: 'Mdme. Cuevas', mentions: 3 },
        { value: 'Carmela Cuevas', mentions: 2 },
      ])
    })

    function installAliasSchema() {
      sqlite.exec(
        readFileSync(
          new URL(
            '../../../../apps/desktop/src-tauri/src/alias_revisions/schema.sql',
            import.meta.url
          ),
          'utf8'
        )
      )
    }

    it('distinguishes equal names on different pages and translates OCR and transcript spans', async () => {
      sqlite.exec(`
        INSERT INTO assets(id,item_id,path,type,created_at,sort_index) VALUES
          ('p2','item-1','two','image',0,2), ('p1','item-1','one','image',0,1);
        INSERT INTO extractions(id,asset_id,text_content,method,created_at) VALUES
          ('x2','p2','Ana','ocr',1), ('x1','p1','🙂 Ana','ocr',2);
        INSERT INTO transcriptions(id,asset_id,text_content,model,created_at) VALUES
          ('t2','p2','Ana','audio',1), ('t1','p1','Ana','audio',2);
      `)
      installAliasSchema()
      // Item: "🙂 Ana Ana Ana Ana". Page one: "🙂 Ana Ana". Page two: "Ana Ana".
      const claim = sqlite.prepare(`
        INSERT INTO entities(id,item_id,asset_id,entity_type,value,created_at,start_offset,end_offset)
        VALUES (?,'item-1',?,'person','Ana',0,?,?)
      `)
      const read = () => realRepo.listDistinctValues({ types: ['person'] }, 'alias')
      claim.run('first', null, 2, 5)
      claim.run('second-page', 'p2', 0, 3)
      expect(await read()).toEqual([{ value: 'Ana', mentions: 2 }])
      claim.run('second', null, 6, 9)
      expect(await read()).toEqual([{ value: 'Ana', mentions: 2 }])
      claim.run('third-page', 'p1', 6, 9)
      claim.run('third', null, 10, 13)
      expect(await read()).toEqual([{ value: 'Ana', mentions: 3 }])
    })

    it('matches a name across OCR and transcript only when contiguous in both scopes', async () => {
      sqlite.exec(`
        INSERT INTO assets(id,item_id,path,type,created_at,sort_index)
          VALUES ('p1','item-1','one','image',0,1);
        INSERT INTO extractions(id,asset_id,text_content,method,created_at)
          VALUES ('x1','p1','Ana','ocr',0);
        INSERT INTO transcriptions(id,asset_id,text_content,model,created_at)
          VALUES ('t1','p1','Paz','audio',0);
        INSERT INTO entities(id,item_id,asset_id,entity_type,value,created_at,start_offset,end_offset)
          VALUES ('a','item-1',NULL,'person','Ana Paz',0,0,7),
                 ('b','item-1','p1','person','Ana Paz',0,0,7);
      `)
      installAliasSchema()
      const read = () => realRepo.listDistinctValues({ types: ['person'] }, 'alias')
      expect(await read()).toEqual([{ value: 'Ana Paz', mentions: 1 }])
      // Same words, but the aggregate now ends the name with page two's OCR.
      sqlite.exec(`
        INSERT INTO assets(id,item_id,path,type,created_at,sort_index)
          VALUES ('p2','item-1','two','image',0,2);
        INSERT INTO extractions(id,asset_id,text_content,method,created_at)
          VALUES ('x2','p2','Paz','ocr',0);
        INSERT INTO alias_evidence_revisions
          SELECT stream,evidence_id,change_id FROM alias_evidence_status;
      `)
      expect(await read()).toEqual([{ value: 'Ana Paz', mentions: 2 }])
    })

    it('counts overlapping page and item claims once only in Alias reads', async () => {
      installAliasSchema()
      sqlite.exec(`
        INSERT INTO assets(id,item_id,path,type,created_at,sort_index) VALUES
          ('p1','item-1','one','image',0,1), ('p2','item-1','two','image',0,2);
        INSERT INTO extractions(id,asset_id,text_content,method,created_at) VALUES
          ('x1','p1','Ana','ocr',0), ('x2','p2','Ana Ana','ocr',0);
        INSERT INTO entities(id,item_id,asset_id,entity_type,value,created_at,start_offset,end_offset) VALUES
          ('a','item-1',NULL,'person','Ana',0,0,3),
          ('b','item-1',NULL,'person','Ana',0,4,7),
          ('c','item-1',NULL,'person','Ana',0,8,11),
          ('d','item-1','p1','person','Ana',0,0,3),
          ('e','item-1','p2','person','Ana',0,0,3);
      `)
      seed('Ana', 'person', 'manual', 1)
      seed('Eva', 'person', null, 1)
      sqlite.exec(`
        INSERT INTO alias_evidence_revisions
          SELECT stream,evidence_id,change_id FROM alias_evidence_status;
      `)
      const input = { types: ['person'] }
      expect(await realRepo.listDistinctValues(input)).toEqual([
        { value: 'Ana', mentions: 6 },
        { value: 'Eva', mentions: 1 },
      ])
      expect(await realRepo.listDistinctValues(input, 'alias')).toEqual([
        { value: 'Ana', mentions: 4 },
        { value: 'Eva', mentions: 1 },
      ])
    })

    it('merges rows that normalize to the same alias key', async () => {
      seed('Carmela Cuevas', 'person', null, 2)
      seed('  carmela   cuevas ', 'person', null, 1)

      expect(await realRepo.listDistinctValues({ types: ['person'] })).toEqual([
        { value: 'Carmela Cuevas', mentions: 3 },
      ])
    })

    it('shows the best written spelling of values that only differ in case', async () => {
      seed('CAYO AYALA', 'person', null, 3)
      seed('Cayo Ayala', 'person', null, 2)

      expect(await realRepo.listDistinctValues({ types: ['person'] })).toEqual([
        { value: 'Cayo Ayala', mentions: 5 },
      ])
    })

    it('excludes manually deleted mentions', async () => {
      seed('Carmela Cuevas', 'person', null, 2)
      seed('Carmela Cuevas', 'person', 'manual_deleted', 4)
      seed('Juan Cuevas', 'person', 'manual', 1)

      expect(await realRepo.listDistinctValues({ types: ['person'] })).toEqual([
        { value: 'Carmela Cuevas', mentions: 2 },
        { value: 'Juan Cuevas', mentions: 1 },
      ])
    })

    it('returns nothing for an empty type filter', async () => {
      seed('Carmela Cuevas', 'person', null, 1)

      await expect(realRepo.listDistinctValues({ types: [] })).resolves.toEqual([])
    })
  })
})
