// @vitest-environment node
import { DatabaseSync } from 'node:sqlite'
import { readFileSync } from 'node:fs'
import { fileURLToPath } from 'node:url'
import { dirname, resolve } from 'node:path'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import {
  EntityAliasRepo,
  EntityRepo,
  TripleRepo,
  createDrizzleClient,
  type DbClient,
} from '@entropia/store'
import { invalidateEntityAliases } from './entity-aliases'
import { loadAliasKinds } from './entity-alias-kinds'
import { checkTypedMerge } from './entity-typed-store'
import { loadAliasRevisions } from './alias-revisions'
import { readDistinctValues, shareRead } from './entity-distinct'
import {
  MAX_PLACES_PER_PAGE,
  loadAliasMentions,
  loadDistinctTriples,
  loadMatchContext,
} from './entity-match-context'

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

const revisionSchema = readFileSync(
  new URL('../../src-tauri/src/alias_revisions/schema.sql', import.meta.url),
  'utf8'
)

let sqlite: DatabaseSync
let statements: string[]
let nextId: number
let relations: TripleRepo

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
    execute: async (sql: string, params?: unknown[]) => run(sql, params),
    select: async (sql: string, params?: unknown[]) => run(sql, params),
    selectRows: async (sql: string, params?: unknown[]) =>
      run(sql, params).map((row) => Object.values(row)),
  } as unknown as DbClient
  const db = createDrizzleClient(client)
  relations = new TripleRepo(db)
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
  if (page) {
    sqlite
      .prepare(
        "INSERT OR IGNORE INTO assets (id,item_id,path,type,created_at) VALUES (?,?,'','image',0)"
      )
      .run(page, itemId)
  }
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

it('keeps standalone store writes and replacement working without local revision tables', async () => {
  item('doc')
  const row = await relations.create({
    itemId: 'doc',
    subject: 'Ana',
    predicate: 'visits',
    object: 'Lima',
  })
  expect(await relations.update(row.id, { object: 'Salta' })).toEqual({ ...row, object: 'Salta' })
  await relations.replaceByItemId('doc', [])
  expect(await relations.findByItemId('doc')).toEqual([])
})

describe('loadMatchContext', () => {
  beforeEach(() => sqlite.exec(revisionSchema))

  it('uses the page once in both shared and standalone Alias context', async () => {
    mention('doc', 'person', 'Ana')
    mention('doc', 'person', 'Ana', { page: 'p' })
    mention('doc', 'place', 'Lima', { page: 'p' })
    mention('doc', 'place', 'Quito')
    sqlite.exec(`
      INSERT INTO extractions(id,asset_id,text_content,method,created_at)
        VALUES ('x','p','Ana Lima Quito','ocr',0);
      UPDATE entities SET end_offset=3 WHERE value='Ana';
      INSERT INTO alias_evidence_revisions
        SELECT stream,evidence_id,change_id FROM alias_evidence_status;
    `)
    alias('Ana', 'Ana Paz')
    const mentions = shareRead(loadAliasMentions)
    const standalone = await loadMatchContext()
    expect(await loadMatchContext({ mentions })).toEqual(standalone)
    expect(standalone.get('ana')?.places).toEqual(['lima'])
    expect((await mentions()).filter(({ value }) => value === 'Ana')).toEqual([
      expect.objectContaining({ assetId: 'p' }),
    ])
  })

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

  it('keeps created and corrected relations across edits and automatic replacement, not reused ids', async () => {
    mention('doc', 'person', 'Ana', { page: 'page' })
    const original = { subject: 'Ana', predicate: 'visits', object: 'Salta' }
    const corrected = { ...original, object: 'Lima' }
    const manual = { ...original, object: 'Rosario' }
    await relations.replaceByItemId('doc', [original, { ...original, assetId: 'page' }])
    const page = (await relations.findByItemId('doc')).find((row) => row.assetId === 'page')!
    const created = await relations.create({ itemId: 'doc', ...manual })
    expect(created).toMatchObject({ ...manual, itemId: 'doc', assetId: null })
    expect(await relations.update(page.id, { object: 'Lima' })).toEqual({ ...page, ...corrected })
    sqlite.exec(revisionSchema)
    sqlite.exec(`INSERT INTO processing_asset_revisions(asset_id,source_revision,invalidated_at)
                 VALUES ('page',1,1)`)
    expect(await loadDistinctTriples()).toEqual(expect.arrayContaining([manual, corrected]))
    expect(await loadDistinctTriples()).not.toContainEqual(original)
    await relations.replaceByItemId('doc', [original])
    expect(await relations.findByItemId('doc')).toHaveLength(3)
    expect(await loadDistinctTriples()).toEqual(expect.arrayContaining([manual, corrected]))
    expect(await loadDistinctTriples()).not.toContainEqual(original)
    sqlite
      .prepare(
        `INSERT OR REPLACE INTO triples(id,item_id,subject,predicate,object,created_at)
                    VALUES (?, 'doc', 'Ana', 'visits', 'Paris', 0)`
      )
      .run(created.id)
    expect(await loadDistinctTriples()).toEqual([corrected])
  })

  it('keeps one manual copy per scope across repeated matching extractions', async () => {
    mention('doc', 'person', 'Ana', { page: 'page' })
    const relation = { subject: 'Ana', predicate: 'visits', object: 'Lima' }
    const manual = await relations.create({ itemId: 'doc', ...relation })
    const page = { ...relation, assetId: 'page' }
    for (let i = 0; i < 2; i++) {
      await relations.replaceByItemId('doc', [relation, page])
      const rows = await relations.findByItemId('doc')
      expect(rows).toHaveLength(2)
      expect(rows).toContainEqual(manual)
      expect(rows).toContainEqual(expect.objectContaining(page))
    }
    await relations.replaceByItemId('doc', [])
    expect(await relations.findByItemId('doc')).toEqual([manual])
  })

  it('rechecks alias types and collisions against the changed page and item, not its siblings', async () => {
    mention('doc', 'person', 'Ana Paz', { page: 'edited' })
    mention('doc', 'person', 'Ana Paz', { page: 'other' })
    mention('doc', 'person', 'Old')
    mention('doc', 'person', 'Luis Paz')
    mention('keep', 'person', 'Luis Paz')
    mention('doc', 'place', 'Rosario', { source: 'manual' })
    mention('doc', 'person', 'New', { page: 'edited' })
    mention('doc', 'person', 'Deleted', { source: 'manual_deleted' })
    mention('doc', 'place', 'Paz', { page: 'edited' })
    mention('doc', 'place', 'Salta', { page: 'other' })
    mention('doc', 'place', 'Lima', { page: 'edited', source: 'manual' })
    triple('doc', 'Ana Paz', 'visits', 'Salta')
    triple('doc', 'Ana Paz', 'visits', 'Lima')
    const saved = [{ id: 'a', alias: 'Paz', canonical: 'Ana Paz' }]
    const check = () => checkTypedMerge('person', 'Ana Paz', ['Paz'])
    expect(await check()).toBe(false)
    expect((await loadAliasKinds(saved)).get('a')).toEqual(new Set(['person', 'place']))
    sqlite.exec(`
      INSERT INTO processing_asset_revisions(asset_id,source_revision,invalidated_at)
      VALUES ('edited',1,1);
      INSERT INTO alias_evidence_revisions
      SELECT stream,evidence_id,change_id FROM alias_evidence_status
      WHERE evidence_id IN (SELECT id FROM entities WHERE value='New')
         OR evidence_id IN (SELECT id FROM triples WHERE object='Lima');
    `)

    expect(await readDistinctValues(['person'])).toEqual([
      { value: 'Ana Paz', mentions: 1 },
      { value: 'Luis Paz', mentions: 1 },
      { value: 'New', mentions: 1 },
    ])
    expect(await readDistinctValues(['place'])).toEqual([
      { value: 'Lima', mentions: 1 },
      { value: 'Rosario', mentions: 1 },
      { value: 'Salta', mentions: 1 },
    ])
    const repo = (state.store as { entities: EntityRepo }).entities
    expect(await repo.listDistinctValues({ types: ['person'] })).toEqual([
      { value: 'Ana Paz', mentions: 2 },
      { value: 'Luis Paz', mentions: 2 },
      { value: 'New', mentions: 1 },
      { value: 'Old', mentions: 1 },
    ])
    expect(await check()).toBe(true)
    expect((await loadAliasKinds(saved)).get('a')).toEqual(new Set(['person']))
    expect(await loadDistinctTriples()).toEqual([
      { subject: 'Ana Paz', predicate: 'visits', object: 'Lima' },
    ])
    mention('custom-only', 'custom', 'Luis Paz')
    expect(await loadAliasMentions()).not.toContainEqual(
      expect.objectContaining({ entityType: 'custom' })
    )
    alias('Paz', 'Ana Paz')
    const standalone = await loadMatchContext()
    const mentions = shareRead(loadAliasMentions)
    const [context, revisions] = await Promise.all([
      loadMatchContext({ mentions }),
      loadAliasRevisions(mentions),
    ])
    expect(context).toEqual(standalone)
    expect(revisions.classify(saved[0]!)).toBe('review')
    expect(revisions.classify({ alias: 'Luis Paz', canonical: 'Luis' })).toBe('conflict')
    expect(context.get('luis paz')).toMatchObject({ documents: ['keep'], places: [] })
    expect(context.get('ana paz')).toEqual({
      name: 'Ana Paz',
      documents: ['doc'],
      places: ['lima', 'salta'],
      relations: [JSON.stringify(['subject', 'visits', 'lima'])],
    })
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
