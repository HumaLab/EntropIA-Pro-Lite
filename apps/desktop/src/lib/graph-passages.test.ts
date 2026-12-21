import { beforeEach, expect, it, vi } from 'vitest'
import { readGraphPassages } from './graph-passages'

const { invoke, readRows } = vi.hoisted(() => ({ invoke: vi.fn(), readRows: vi.fn() }))
vi.mock('@tauri-apps/api/core', () => ({ invoke }))
vi.mock('./db', () => ({ getStore: () => ({ triples: { findGraphPassages: readRows } }) }))

beforeEach(() => {
  vi.clearAllMocks()
})

const first = 'a'.repeat(64)
const next = 'b'.repeat(64)
const rows = (text: string) => ({
  items: [{ id: 'doc', title: 'Document' }],
  entities: [],
  triples: [{ id: 't', itemId: 'doc', assetId: null, subject: 'José', predicate: 'visita',
    object: 'Lima', evidenceText: text, evidenceStart: 0, evidenceEnd: 4 }],
})
const reply = (revision: string, data?: ReturnType<typeof rows>) =>
  new TextEncoder().encode(JSON.stringify({ revision, rows: data })).buffer

it('reuses only revalidated rows and replaces evidence even for unchanged topology', async () => {
  invoke.mockResolvedValueOnce(reply(first, rows('old')))
    .mockResolvedValueOnce(reply(first))
    .mockResolvedValueOnce(reply(next, rows('edit')))
    .mockResolvedValueOnce(reply(next))
  const old = await readGraphPassages('one')
  expect(old).toEqual(rows('old'))
  expect(await readGraphPassages('one')).toBe(old)
  const edited = await readGraphPassages('one')
  expect(edited).toEqual(rows('edit'))
  expect(await readGraphPassages('one')).toBe(edited)
  expect(invoke.mock.calls).toEqual([null, first, first, next].map((known) => [
    'db_graph_passages', { collectionId: 'one', known },
  ]))
})

it('never serves unconfirmed passages on a failed read, revision mismatch or collection miss', async () => {
  invoke.mockResolvedValueOnce(reply(first, rows('old')))
    .mockRejectedValueOnce(new Error('read failed'))
    .mockResolvedValueOnce(reply(next))
    .mockResolvedValueOnce(reply(first))
  await readGraphPassages('two')
  await expect(readGraphPassages('two')).rejects.toThrow('read failed')
  await expect(readGraphPassages('two')).rejects.toThrow('Unverified graph snapshot')
  await expect(readGraphPassages('three')).rejects.toThrow('Unverified graph snapshot')
  expect(readRows).not.toHaveBeenCalled()
})

it('reads fresh individual rows when a projection exceeds the SQLite value limit', async () => {
  invoke.mockResolvedValueOnce(reply(first, rows('old'))).mockRejectedValueOnce('string or blob too big')
  readRows.mockResolvedValueOnce(rows('edit'))
  await readGraphPassages('large')
  expect(await readGraphPassages('large')).toEqual(rows('edit'))
  expect(readRows).toHaveBeenCalledExactlyOnceWith('large')
})
