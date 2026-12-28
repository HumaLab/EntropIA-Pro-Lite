// @vitest-environment node
import { DatabaseSync } from 'node:sqlite'
import { readFileSync } from 'node:fs'
import { fileURLToPath } from 'node:url'
import { dirname, resolve } from 'node:path'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { EntityAliasRepo, EntityRepo, createDrizzleClient, type DbClient } from '@entropia/store'
import { invalidateEntityAliases } from './entity-aliases'
import { readDistinctValues } from './entity-distinct'
import { MAX_PLACES_PER_PAGE, loadDistinctTriples, loadMatchContext } from './entity-match-context'

const { state } = vi.hoisted(() => ({
  state: { client: null as unknown, store: null as unknown },
}))
vi.mock('./tauri-db-client', () => ({ createTauriDbClient: () => state.client }))
vi.mock('./db', () => ({ getStore: () => state.store }))

const schema = readFileSync(
  resolve(
    dirname(fileURLToPath(import.meta.url)),
    '../../src-tauri/tests/fixtures/schema_full.sql'
  ),
  'utf8'
)

let sqlite: DatabaseSync
let statements: string[]
let nextId: number

function run(sql: string, params: unknown[] = []) {
  statements.push(sql)
  return sqlite.prepare(sql).all(...(params as Array<null | string | number>)) as Array<
    Record<string, unknown>
  >
}

beforeEach(() => {
  sqlite = new DatabaseSync(':memory:')
  sqlite.exec(schema)
  sqlite.exec("INSERT INTO collections (id, name, created_at, updated_at) VALUES ('c', 'C', 0, 0)")
  statements = []
  nextId = 0
  const client = {
    select: async (sql: string, params?: unknown[]) => run(sql, params),
    selectRows: async (sql: string, params?: unknown[]) =>
      run(sql, params).map((row) => Object.values(row)),
  } as unknown as DbClient
  const db = createDrizzleClient(client)
  state.client = client
  state.store = { entities: new EntityRepo(db), entityAliases: new EntityAliasRepo(db) }
  invalidateEntityAliases()
})

afterEach(() => sqlite.close())

function item(id: string) {
  sqlite
    .prepare(
      "INSERT OR IGNORE INTO items (id, title, collection_id, created_at, updated_at) VALUES (?, ?, 'c', 0, 0)"
    )
    .run(id, id)
}

function mention(
  itemId: string,
  entityType: string,
  value: string,
  { page = null, source = null }: { page?: string | null; source?: string | null } = {}
) {
  item(itemId)
  sqlite
    .prepare(
      'INSERT INTO entities (id, item_id, asset_id, entity_type, value, source, created_at) VALUES (?, ?, ?, ?, ?, ?, 0)'
    )
    .run(`e${nextId++}`, itemId, page, entityType, value, source)
}

function triple(itemId: string, subject: string, predicate: string, object: string) {
  item(itemId)
  sqlite
    .prepare(
      'INSERT INTO triples (id, item_id, subject, predicate, object, created_at) VALUES (?, ?, ?, ?, ?, 0)'
    )
    .run(`t${nextId++}`, itemId, subject, predicate, object)
}

function alias(aliasName: string, canonical: string) {
  const key = aliasName.toLowerCase()
  sqlite
    .prepare(
      'INSERT INTO entity_aliases (id, alias_key, alias, canonical, created_at, updated_at) VALUES (?, ?, ?, ?, 0, 0)'
    )
    .run(`alias:${key}`, key, aliasName, canonical)
}

describe('loadMatchContext', () => {
  it('returns an empty map for an empty archive', async () => {
    expect(await loadMatchContext()).toEqual(new Map())
  })

  it('collects the documents of each person under the normalized name (S4)', async () => {
    mention('doc-2', 'person', 'JUAN  CROSSITTO')
    mention('doc-1', 'person', 'Juan Crossitto')
    mention('doc-1', 'person', 'Juan Crossitto')
    mention('doc-1', 'person', 'J. Crosito')
    mention('doc-3', 'institution', 'Aduana')

    expect(await loadMatchContext()).toEqual(
      new Map([
        [
          'juan crossitto',
          { name: 'Juan Crossitto', documents: ['doc-1', 'doc-2'], relations: [], places: [] },
        ],
        ['j. crosito', { name: 'J. Crosito', documents: ['doc-1'], relations: [], places: [] }],
      ])
    )
  })

  it('ignores mentions the owner deleted', async () => {
    mention('doc-1', 'person', 'Ana Paz')
    mention('doc-2', 'person', 'Ana Paz', { source: 'manual_deleted' })
    mention('doc-1', 'person', 'Error OCR', { source: 'manual_deleted' })
    mention('doc-1', 'place', 'Rosario', { source: 'manual_deleted' })

    const context = await loadMatchContext()
    expect([...context.keys()]).toEqual(['ana paz'])
    expect(context.get('ana paz')).toMatchObject({ documents: ['doc-1'], places: [] })
  })

  it('gives two names the same signature for the same relation, whatever the entity type (S7)', async () => {
    mention('doc-1', 'person', 'Juan Crossitto')
    mention('doc-2', 'person', 'J. Crosito')
    triple('doc-1', 'Juan Crossitto', 'Trabajó en', 'Aduana')
    triple('doc-2', 'J. Crosito', 'trabajó  en', 'ADUANA')

    const context = await loadMatchContext()
    const relations = context.get('juan crossitto')!.relations
    expect(relations).toHaveLength(1)
    expect(context.get('j. crosito')!.relations).toEqual(relations)
  })

  it('keeps direction, predicate and the other entity apart', async () => {
    mention('doc-1', 'person', 'Ana Paz')
    mention('doc-1', 'person', 'Luis Paz')
    triple('doc-1', 'Ana Paz', 'madre de', 'Luis Paz')
    triple('doc-1', 'Luis Paz', 'madre de', 'Ana Paz')
    triple('doc-1', 'Ana Paz', 'socia de', 'Luis Paz')
    triple('doc-1', 'Ana Paz', 'madre de', 'Eva Paz')
    triple('doc-1', 'Ana Paz', 'madre de', 'Luis Paz')

    const context = await loadMatchContext()
    expect(context.get('ana paz')!.relations).toHaveLength(4)
    expect(context.get('luis paz')!.relations).toHaveLength(3)
    expect(context.has('eva paz')).toBe(false)
  })

  it('ignores self-references and blank endpoints or predicates', async () => {
    mention('doc-1', 'person', 'Ana Paz')
    triple('doc-1', 'Ana Paz', 'es', 'ANA PAZ')
    triple('doc-1', 'Ana Paz', 'es', '  ')
    triple('doc-1', 'Ana Paz', ' ', 'Aduana')

    expect((await loadMatchContext()).get('ana paz')!.relations).toEqual([])
  })

  it('compares the other entity by its accepted canonical name, but keeps each person apart', async () => {
    alias('Bco. Nación', 'Banco Nación')
    alias('A. Paz', 'Ana Paz')
    mention('doc-1', 'person', 'Ana Paz')
    mention('doc-2', 'person', 'A. Paz')
    triple('doc-1', 'Ana Paz', 'empleada de', 'Banco Nación')
    triple('doc-2', 'A. Paz', 'empleada de', 'Bco. Nación')

    const context = await loadMatchContext()
    expect(context.get('a. paz')).toMatchObject({ name: 'A. Paz', documents: ['doc-2'] })
    expect(context.get('ana paz')!.documents).toEqual(['doc-1'])
    expect(context.get('a. paz')!.relations).toEqual(context.get('ana paz')!.relations)
  })

  it('takes places from relations and from the same page only', async () => {
    mention('doc-1', 'person', 'Ana Paz', { page: 'p1' })
    mention('doc-1', 'place', 'Rosario', { page: 'p1' })
    mention('doc-1', 'place', 'Salta', { page: 'p2' })
    mention('doc-2', 'place', 'Córdoba')
    triple('doc-1', 'Ana Paz', 'nació en', 'CÓRDOBA')
    triple('doc-1', 'Ana Paz', 'empleada de', 'Aduana')

    expect((await loadMatchContext()).get('ana paz')!.places).toEqual(['córdoba', 'rosario'])
  })

  it('takes no co-mentioned places from a page that lists too many', async () => {
    mention('doc-1', 'person', 'Ana Paz', { page: 'full' })
    mention('doc-1', 'person', 'Luis Paz', { page: 'over' })
    for (let i = 0; i < MAX_PLACES_PER_PAGE; i++) {
      mention('doc-1', 'place', `Lugar ${i}`, { page: 'full' })
      mention('doc-1', 'place', `Lugar ${i}`, { page: 'over' })
    }
    mention('doc-1', 'place', 'Uno más', { page: 'over' })

    const context = await loadMatchContext()
    expect(context.get('ana paz')!.places).toHaveLength(MAX_PLACES_PER_PAGE)
    expect(context.get('luis paz')!.places).toEqual([])
  })

  it('exposes no dates: neither ingestion nor date mentions are activity (S5)', async () => {
    mention('doc-1', 'person', 'Ana Paz')
    mention('doc-1', 'date', '1850')

    expect(Object.keys((await loadMatchContext()).get('ana paz')!).sort()).toEqual([
      'documents',
      'name',
      'places',
      'relations',
    ])
    const evidence = statements.filter((sql) => /from\s+"?(entities|triples)/i.test(sql))
    expect(evidence.length).toBeGreaterThan(0)
    expect(evidence.join('\n')).not.toContain('created_at')
  })

  it('only reads, with the same number of queries for one document or two hundred', async () => {
    mention('doc-0', 'person', 'Persona 0')
    await loadMatchContext()
    const few = statements.length

    for (let i = 1; i < 200; i++) {
      mention(`doc-${i}`, 'person', `Persona ${i}`)
      triple(`doc-${i}`, `Persona ${i}`, 'vive en', 'Rosario')
    }
    statements = []
    invalidateEntityAliases()
    expect((await loadMatchContext()).size).toBe(200)

    expect(statements).toHaveLength(few)
    expect(statements.every((sql) => /^\s*select/i.test(sql))).toBe(true)
  })

  it('rejects when the archive cannot be read', async () => {
    sqlite.exec('DROP TABLE triples')
    await expect(loadMatchContext()).rejects.toThrow('triples')
  })

  it('takes the reads it is given, and makes only the others', async () => {
    mention('i1', 'person', 'Ana Paz')
    triple('i1', 'Ana Paz', 'vive en', 'Rosario')
    const fresh = await loadMatchContext()
    const people = await readDistinctValues(['person'])
    const relations = await loadDistinctTriples()
    expect(relations).toEqual([{ subject: 'Ana Paz', predicate: 'vive en', object: 'Rosario' }])
    statements = []

    const context = await loadMatchContext({
      distinct: async () => people,
      triples: async () => relations,
    })

    expect(context).toEqual(fresh)
    expect(statements.filter((sql) => sql.includes('triples'))).toEqual([])
    expect(statements).toHaveLength(1)
  })
})
