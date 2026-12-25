import { beforeEach, expect, it, vi } from 'vitest'
import { readGraphTopology } from './graph-topology'

const { invoke } = vi.hoisted(() => ({ invoke: vi.fn() }))
vi.mock('@tauri-apps/api/core', () => ({ invoke }))

beforeEach(() => {
  vi.resetAllMocks()
})

const bytes = (text: string) => new TextEncoder().encode(text).buffer

it('reads the ordered endpoints of one collection, repeats included', async () => {
  invoke.mockResolvedValue(
    bytes(
      JSON.stringify([
        ['José', 'visita', 'Lima'],
        ['Lima', 'p', 'José'],
        ['José', 'visita', 'Lima'],
      ])
    )
  )
  expect(await readGraphTopology('sources')).toEqual([
    { subject: 'José', predicate: 'visita', object: 'Lima' },
    { subject: 'Lima', predicate: 'p', object: 'José' },
    { subject: 'José', predicate: 'visita', object: 'Lima' },
  ])
  expect(invoke.mock.calls).toEqual([['db_graph_topology', { collectionId: 'sources' }]])
})

it('accepts a collection without relations', async () => {
  invoke.mockResolvedValue(bytes('[]'))
  expect(await readGraphTopology('empty')).toEqual([])
})

it.each([
  'null',
  '{}',
  '["abc"]',
  '[["a","b"]]',
  '[["a","b","c","d"]]',
  '[["a",null,"c"]]',
  '[["a","b","c"],["a","b",3]]',
])('rejects the shape %s', async (text) => {
  invoke.mockResolvedValue(bytes(text))
  await expect(readGraphTopology('sources')).rejects.toThrow('Unexpected graph topology')
})

it('rejects invalid UTF-8 and passes on a failed read', async () => {
  invoke.mockResolvedValueOnce(new Uint8Array([0x5b, 0xff, 0x5d]).buffer)
  await expect(readGraphTopology('sources')).rejects.toThrow()
  invoke.mockRejectedValueOnce(new Error('offline'))
  await expect(readGraphTopology('sources')).rejects.toThrow('offline')
})
