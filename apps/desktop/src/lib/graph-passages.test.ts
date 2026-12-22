import { beforeEach, expect, it, vi } from 'vitest'
import { analysisSlot } from './analysis-cache'
import { prefetchGraphPassages, readGraphPassages } from './graph-passages'

const { invoke, readRows } = vi.hoisted(() => ({ invoke: vi.fn(), readRows: vi.fn() }))
vi.mock('@tauri-apps/api/core', () => ({ invoke }))
vi.mock('./db', () => ({ getStore: () => ({ triples: { findGraphPassages: readRows } }) }))

beforeEach(() => {
  vi.resetAllMocks()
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

it('joins an early read but requires a fresh revision before releasing evidence', async () => {
  let finish!: (value: ArrayBuffer) => void
  invoke.mockReturnValueOnce(new Promise<ArrayBuffer>((resolve) => { finish = resolve }))
    .mockResolvedValueOnce(reply(next, rows('edited during prefetch')))
    .mockResolvedValueOnce(reply(next))
  void prefetchGraphPassages('opening')
  void prefetchGraphPassages('opening')
  const clicked = readGraphPassages('opening')
  expect(invoke).toHaveBeenCalledTimes(1)
  finish(reply(first, rows('old')))
  const current = await clicked
  expect(current).toEqual(rows('edited during prefetch'))
  await prefetchGraphPassages('opening')
  expect(await readGraphPassages('opening')).toBe(current)
  expect(invoke.mock.calls).toEqual([null, first, next].map((known) => [
    'db_graph_passages', { collectionId: 'opening', known },
  ]))
})

it('revalidates a completed prefetch and never uses it if confirmation fails', async () => {
  invoke.mockResolvedValueOnce(reply(first, rows('ready')))
    .mockRejectedValueOnce(new Error('offline'))
    .mockResolvedValueOnce(reply(first))
    .mockResolvedValueOnce(reply(first))
  await prefetchGraphPassages('ready')
  await expect(readGraphPassages('ready')).rejects.toThrow('offline')
  const confirmed = await readGraphPassages('ready')
  expect(confirmed).toEqual(rows('ready'))
  expect(await readGraphPassages('ready')).toBe(confirmed)
  expect(invoke.mock.calls.map(([, args]) => args.known)).toEqual([null, first, first, first])
})

it('leaves the normal read and its fallback available after a failed prefetch', async () => {
  invoke.mockRejectedValueOnce('string or blob too big').mockResolvedValueOnce(reply(next, rows('live')))
  await prefetchGraphPassages('failed')
  expect(readRows).not.toHaveBeenCalled()
  expect(await readGraphPassages('failed')).toEqual(rows('live'))
  expect(invoke.mock.calls.map(([, args]) => args.known)).toEqual([null, null])
})

it('never evicts active analysis to fit a speculative payload', async () => {
  const active = analysisSlot<string>()
  active.set('budget', 'cloud', 64 * 1024 * 1024)
  invoke.mockResolvedValueOnce(reply(first, rows('early'))).mockResolvedValueOnce(reply(next, rows('fresh')))
  await prefetchGraphPassages('budget')
  expect(active.get('budget')).toBe('cloud')
  expect(await readGraphPassages('budget')).toEqual(rows('fresh'))
  expect(invoke.mock.calls.map(([, args]) => args.known)).toEqual([null, null])
})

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
