// @vitest-environment node
import { DatabaseSync } from 'node:sqlite'
import { readFileSync } from 'node:fs'
import { fileURLToPath } from 'node:url'
import { dirname, resolve } from 'node:path'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import type { DbClient } from '@entropia/store'
import { emptyAuthorityState } from './entity-authorities'
import {
  loadOrganizationAcronyms,
  loadOrganizationContext,
  loadOrganizationSpellings,
} from './entity-organization-context'

const { state } = vi.hoisted(() => ({ state: { client: null as unknown } }))
vi.mock('./tauri-db-client', () => ({ createTauriDbClient: () => state.client }))

const CGT = 'Confederación General del Trabajo'
const TOBACCO = 'Compañía General de Tabacos'
const schema = readFileSync(
  resolve(
    dirname(fileURLToPath(import.meta.url)),
    '../../src-tauri/tests/fixtures/schema_full.sql'
  ),
  'utf8'
)

let sqlite: DatabaseSync
let statements: string[]
/** Rows of each statement: what would cross to the webview. */
let rowsRead: number[]
let elapsed: number[]
let nextId: number
let aliases: { alias: string; canonical: string }[]

beforeEach(() => {
  sqlite = new DatabaseSync(':memory:')
  sqlite.exec(schema)
  sqlite.exec(
    readFileSync(new URL('../../src-tauri/src/alias_revisions/schema.sql', import.meta.url), 'utf8')
  )
  sqlite.exec("INSERT INTO collections (id, name, created_at, updated_at) VALUES ('c', 'C', 0, 0)")
  statements = []
  rowsRead = []
  elapsed = []
  nextId = 0
  aliases = []
  state.client = {
    select: async (sql: string, params: unknown[] = []) => {
      statements.push(sql)
      const started = performance.now()
      const rows = sqlite.prepare(sql).all(...(params as string[]))
      elapsed.push(Math.round(performance.now() - started))
      rowsRead.push(rows.length)
      return rows
    },
  } as unknown as DbClient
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
  value: string,
  type = 'organization',
  source: string | null = null
) {
  item(itemId)
  sqlite
    .prepare(
      'INSERT INTO entities (id, item_id, entity_type, value, source, created_at) VALUES (?, ?, ?, ?, ?, 0)'
    )
    .run(`e${nextId++}`, itemId, type, value, source)
}

function triple(subject: string, predicate: string, object: string) {
  item('relations')
  sqlite
    .prepare(
      "INSERT INTO triples (id, item_id, subject, predicate, object, created_at) VALUES (?, 'relations', ?, ?, ?, 0)"
    )
    .run(`t${nextId++}`, subject, predicate, object)
}

function alias(name: string, canonical: string) {
  const id = name.toLowerCase()
  aliases.push({ alias: name, canonical })
  sqlite
    .prepare(
      'INSERT INTO entity_aliases (id, alias_key, alias, canonical, created_at, updated_at) VALUES (?, ?, ?, ?, 0, 0)'
    )
    .run(`alias:${id}`, id, name, canonical)
}

const load = () => loadOrganizationAcronyms({ aliases, state: emptyAuthorityState() })
const counts = async () =>
  (await load()).map(({ expansion, explanations }) => ({
    expansion,
    documents: explanations.find(({ factor }) => factor === 'documents')!.count,
    neighbors: explanations.find(({ factor }) => factor === 'relations')!.count,
  }))

describe('shared documents', () => {
  it('suggests CGT and every spelling of it for its full name', async () => {
    mention('doc-1', 'CGT')
    mention('doc-1', 'CGT')
    mention('doc-1', CGT)
    mention('doc-2', 'C.G.T', 'institution')
    mention('doc-2', CGT.toUpperCase())
    mention('doc-3', 'CGT')
    expect(await load()).toMatchObject([
      { canonical: CGT, variants: ['C.G.T', 'CGT'], mentions: 2, totalMentions: 6 },
    ])
    expect(await counts()).toEqual([{ expansion: CGT, documents: 2, neighbors: 0 }])
  })

  it('drops stale spellings, shared documents and neighbors on a fresh read', async () => {
    mention('keep', 'CGT')
    mention('keep', CGT)
    mention('old', 'C.G.T', 'institution')
    mention('old', 'CGT')
    mention('old', CGT)
    triple('CGT', 'visits', 'Lima')
    triple(CGT, 'visits', 'Lima')
    expect(await counts()).toEqual([{ expansion: CGT, documents: 2, neighbors: 1 }])
    sqlite.exec(`
      INSERT INTO alias_revision_changes(item_id,asset_id,source_revision,changed_at)
      VALUES ('old','a',1,1), ('relations','b',1,1);
    `)
    expect(await counts()).toEqual([{ expansion: CGT, documents: 1, neighbors: 0 }])
    expect(await load()).toMatchObject([{ variants: ['CGT'], totalMentions: 2 }])
  })

  it('proposes nothing from the initials alone', async () => {
    mention('doc-1', 'CGT')
    mention('doc-2', CGT)
    expect(await load()).toEqual([])
  })

  it('ignores deleted mentions and other types of entity', async () => {
    mention('doc-1', 'CGT')
    mention('doc-1', CGT, 'organization', 'manual_deleted')
    mention('doc-1', CGT, 'misc')
    mention('doc-2', CGT)
    expect(await load()).toEqual([])
  })

  it('counts the documents of accepted aliases', async () => {
    alias('La Confederación', CGT)
    mention('doc-1', 'CGT')
    mention('doc-1', 'La Confederación')
    mention('doc-2', CGT)
    expect(await counts()).toEqual([{ expansion: CGT, documents: 1, neighbors: 0 }])
  })

  it('gives each competing full name its own evidence', async () => {
    mention('doc-1', 'CGT')
    mention('doc-1', CGT)
    mention('doc-2', 'CGT')
    mention('doc-2', TOBACCO)
    mention('doc-3', 'CGT')
    mention('doc-3', CGT)
    expect(await counts()).toEqual([
      { expansion: CGT, documents: 2, neighbors: 0 },
      { expansion: TOBACCO, documents: 1, neighbors: 0 },
    ])
    expect((await load()).every(({ ambiguous }) => ambiguous)).toBe(true)
  })
})

describe('shared relations', () => {
  beforeEach(() => {
    mention('doc-1', 'CGT')
    mention('doc-2', CGT)
  })

  it('counts each related entity once, in either direction and whatever its spelling', async () => {
    triple('CGT', 'apoyó a', 'Juan Perón')
    triple('JUAN  PERÓN', 'habló ante', 'CONFEDERACIÓN GENERAL DEL TRABAJO')
    triple('CGT', 'criticó a', 'Juan Peron')
    triple('CGT', 'sede en', 'Azopardo')
    expect(await counts()).toEqual([{ expansion: CGT, documents: 0, neighbors: 1 }])
  })

  it('compares related entities by their accepted canonical name', async () => {
    alias('Gral. Perón', 'Juan Domingo Perón')
    triple('CGT', 'apoyó a', 'Gral. Perón')
    triple(CGT, 'apoyó a', 'Juan Domingo Perón')
    expect(await counts()).toEqual([{ expansion: CGT, documents: 0, neighbors: 1 }])
  })

  it('does not count the names themselves, numbers or blanks', async () => {
    triple('CGT', 'es', CGT)
    triple(CGT, 'es', 'CGT')
    triple('CGT', 'es', 'CGT')
    triple('CGT', 'fundada en', '1930')
    triple(CGT, 'fundada en', '1930')
    triple('CGT', 'es', ' ')
    triple(CGT, 'es', ' ')
    expect(await load()).toEqual([])
  })
})

it('only reads, with no evidence query when there is nothing to check', async () => {
  mention('doc-1', 'Aduana')
  expect(await load()).toEqual([])
  expect(statements).toHaveLength(1)
  const loadTriples = vi.fn()
  expect(await loadOrganizationContext([], { aliases, loadTriples })).toEqual(new Map())
  expect(loadTriples).not.toHaveBeenCalled()
  expect(statements).toHaveLength(1)
})

it('reuses relations that were already read instead of reading them again', async () => {
  mention('doc-1', 'CGT')
  mention('doc-2', CGT)
  const loadTriples = vi.fn(async () => [
    { subject: 'CGT', predicate: 'apoyó a', object: 'Juan Perón' },
    { subject: CGT, predicate: 'apoyó a', object: 'JUAN PERON' },
  ])
  const found = await loadOrganizationAcronyms({
    aliases,
    state: emptyAuthorityState(),
    loadTriples,
  })
  expect(found).toMatchObject([{ canonical: CGT, variants: ['CGT'] }])
  expect(loadTriples).toHaveBeenCalledOnce()
  expect(statements).toHaveLength(2)
  expect(statements.join()).not.toContain('triples')

  loadTriples.mockRejectedValue(new Error('db locked'))
  await expect(
    loadOrganizationAcronyms({ aliases, state: emptyAuthorityState(), loadTriples })
  ).rejects.toThrow('db locked')
})

it('counts a shared spelling once and ignores stale page claims', async () => {
  mention('doc', 'CGT')
  mention('doc', 'CGT')
  sqlite.exec(`
    INSERT INTO assets(id,item_id,path,type,created_at) VALUES ('p','doc','','image',0);
    INSERT INTO extractions(id,asset_id,text_content,method,created_at)
      VALUES ('x','p','CGT','ocr',0);
    UPDATE entities SET end_offset=3;
    UPDATE entities SET asset_id='p' WHERE id='e1';
    INSERT INTO alias_evidence_revisions
      SELECT stream,evidence_id,change_id FROM alias_evidence_status;
  `)
  expect(await loadOrganizationSpellings()).toEqual([{ value: 'CGT', mentions: 1 }])
  sqlite.exec(`
    UPDATE extractions SET text_content='CGT.' WHERE asset_id='p';
    INSERT OR REPLACE INTO alias_evidence_revisions
      SELECT stream,evidence_id,change_id FROM alias_evidence_status WHERE asset_id IS NULL;
  `)
  expect(await loadOrganizationSpellings()).toEqual([{ value: 'CGT', mentions: 1 }])
})

it('rejects when the archive cannot be read', async () => {
  mention('doc-1', 'CGT')
  mention('doc-1', CGT)
  sqlite.exec('DROP TABLE triples')
  await expect(load()).rejects.toThrow('triples')
})

it('needs three queries for 10,000 names and 100,000 relations', async () => {
  const letters = 'ABCDEFGHIJKLMNOPRSTUV'
  const initials = (i: number) =>
    [i, Math.floor(i / 21), Math.floor(i / 441)].map((n) => letters[n % 21]!)
  const fullName = (i: number) =>
    initials(i)
      .map((letter) => `${letter}ónora`)
      .join(' ')
  sqlite.exec('BEGIN')
  for (let i = 0; i < 5000; i++) {
    mention(`doc-${i % 500}`, initials(i).join(''))
    mention(`doc-${(i + (i % 2)) % 500}`, fullName(i))
  }
  for (let i = 0; i < 100_000; i++) {
    const name = i % 2 ? initials(i % 7001).join('') : fullName(i % 7001)
    triple(name, 'se reunió con', `Persona Número ${(i % 7001) + 7001 * (i % 3)}`)
  }
  sqlite.exec('COMMIT')
  mention('doc-1', 'CGT')
  mention('doc-1', CGT)

  const started = performance.now()
  const found = await load()
  const total = Math.round(performance.now() - started)
  console.info(
    `[organization acronyms] ${found.length} found, rows ${rowsRead.join('+')}, queries ${elapsed.join('+')} ms, all ${total} ms`
  )

  expect(found.some(({ expansion }) => expansion === CGT)).toBe(true)
  expect(statements).toHaveLength(3)
  expect(statements.every((sql) => /^\s*(select|with)\b/i.test(sql))).toBe(true)
  // Documents are counted by the database: a row per pair, not per mention.
  expect(rowsRead[1]).toBeLessThanOrEqual(5001)
  const related = found.filter(({ explanations }) =>
    explanations.some(({ factor, count }) => factor === 'relations' && count)
  )
  expect(related).toHaveLength(4984)
  expect(total).toBeLessThan(5000)
}, 60_000)
