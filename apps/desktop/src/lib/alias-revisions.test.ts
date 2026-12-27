// @vitest-environment node
import { readFileSync } from 'node:fs'
import { DatabaseSync } from 'node:sqlite'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { loadAliasRevisions } from './alias-revisions'

let db: DatabaseSync
vi.mock('./tauri-db-client', () => ({
  createTauriDbClient: () => ({ select: async (sql: string) => db.prepare(sql).all() }),
}))

beforeEach(() => {
  db = new DatabaseSync(':memory:')
  for (const path of ['tests/fixtures/schema_full.sql', 'src/alias_revisions/schema.sql']) {
    db.exec(readFileSync(new URL(`../../src-tauri/${path}`, import.meta.url), 'utf8'))
  }
  db.exec(`
    INSERT INTO collections(id,name,created_at,updated_at) VALUES ('c','C',0,0);
    INSERT INTO items(id,title,collection_id,created_at,updated_at) VALUES ('doc','Book','c',0,0);
    INSERT INTO assets(id,item_id,path,type,page_number,created_at) VALUES
      ('a','doc','','image',1,0), ('b','doc','','image',2,0);
  `)
})
afterEach(() => db.close())

function mention(id: string, name: string, type: string, source: string | null = null) {
  db.prepare(
    `INSERT INTO entities(id,item_id,asset_id,entity_type,value,source,created_at)
              VALUES (?,'doc','a',?,?,?,0)`
  ).run(id, type, name, source)
}

const alias = { alias: 'JOSÉ', canonical: 'José García' }
const edit = `INSERT INTO processing_asset_revisions(asset_id,source_revision,invalidated_at,invalidation_reason)
              VALUES ('a',1,100,'edit')`

it('keeps unverified names usable, excluding tombstones and absent variants', async () => {
  mention('1', alias.canonical, 'person', 'manual')
  mention('2', alias.alias, 'place', 'manual_deleted')
  const manual = await loadAliasRevisions()
  expect(manual.unverified).toBe(false)
  expect(manual.classify(alias)).toBe('noMentions')
  mention('3', 'Jose\u0301', 'person')
  const legacy = await loadAliasRevisions()
  expect(legacy.unverified).toBe(true)
  expect(legacy.changes).toEqual([])
  expect(legacy.classify(alias)).toBe('active')
})

it('flags stale evidence on either side even with a current variant, until certified', async () => {
  mention('1', alias.alias, 'person')
  mention('2', alias.canonical, 'person')
  db.exec(edit)
  const stale = await loadAliasRevisions()
  expect(stale.unverified).toBe(false)
  expect(stale.classify(alias)).toBe('review')
  db.exec("INSERT INTO alias_evidence_revisions VALUES ('entities','1',1)")
  expect((await loadAliasRevisions()).classify(alias)).toBe('review')
  db.exec("INSERT INTO alias_evidence_revisions VALUES ('entities','2',1)")
  expect((await loadAliasRevisions()).classify(alias)).toBe('active')
})

it('allows shared canonical names but not shared variants or exclusively foreign targets', async () => {
  mention('1', alias.alias, 'institution')
  mention('2', alias.canonical, 'place')
  expect((await loadAliasRevisions()).classify(alias)).toBe('conflict')
  mention('3', alias.canonical, 'organization')
  expect((await loadAliasRevisions()).classify(alias)).toBe('active')
  mention('4', alias.alias, 'person')
  expect((await loadAliasRevisions()).classify(alias)).toBe('conflict')
})

it('keeps history but offers only the latest selected scope per stream, including empty runs', async () => {
  mention('1', alias.alias, 'person')
  db.exec(`
    ${edit};
    INSERT INTO alias_revision_completions(item_id,asset_id,change_id,stream) VALUES
      ('doc',NULL,1,'triples'), ('doc',NULL,1,'entities');
    UPDATE processing_asset_revisions SET source_revision=2 WHERE asset_id='a';
    INSERT INTO processing_asset_revisions(asset_id,source_revision,invalidated_at) VALUES ('b',1,100);
    INSERT INTO alias_revision_completions(item_id,asset_id,change_id,stream) VALUES
      ('doc','b',3,'entities'), ('doc','b',3,'entities');
  `)
  const { changes } = await loadAliasRevisions()
  expect(changes).toEqual([
    {
      changeId: 3,
      itemId: 'doc',
      assetId: 'b',
      page: 2,
      title: 'Book',
      changedAt: 100,
      reason: null,
      completed: ['entities'],
      pending: [{ itemId: 'doc', assetId: null, changeId: 3, stream: 'triples' }],
    },
    {
      changeId: 2,
      itemId: 'doc',
      assetId: 'a',
      page: 1,
      title: 'Book',
      changedAt: 100,
      reason: 'edit',
      completed: [],
      pending: [{ itemId: 'doc', assetId: 'a', changeId: 2, stream: 'entities' }],
    },
    {
      changeId: 1,
      itemId: 'doc',
      assetId: 'a',
      page: 1,
      title: 'Book',
      changedAt: 100,
      reason: 'edit',
      completed: ['entities', 'triples'],
      pending: [],
    },
  ])
})

it('keeps deleted page history without offering a missing scope; legacy triples count too', async () => {
  db.exec(`INSERT INTO triples(id,item_id,asset_id,subject,predicate,object,created_at)
           VALUES ('t','doc','b','S','P','O',0)`)
  expect((await loadAliasRevisions()).unverified).toBe(true)
  db.exec(`${edit}; DELETE FROM assets WHERE id='a'`)
  expect((await loadAliasRevisions()).changes).toMatchObject([
    { assetId: 'a', page: null, pending: [] },
  ])
})
