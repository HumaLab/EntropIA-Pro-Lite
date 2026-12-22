import { beforeEach, expect, it, vi } from 'vitest'
import { prefetchGraphAliases, takeGraphAliases } from './graph-alias-prefetch'

const { list, getStore } = vi.hoisted(() => ({ list: vi.fn(), getStore: vi.fn() }))
vi.mock('./db', () => ({ getStore }))

beforeEach(() => {
  vi.resetAllMocks()
  getStore.mockReturnValue({ entityAliases: { list } })
})

const rows = [{ aliasKey: 'alias', canonical: 'Autora' }]

it('hands the early list over once, and only to its own collection', async () => {
  list.mockResolvedValue(rows)
  await prefetchGraphAliases('sources')
  expect(takeGraphAliases('other')).toBeUndefined()
  expect(await takeGraphAliases('sources')).toBe(rows)
  expect(takeGraphAliases('sources')).toBeUndefined()
  expect(list).toHaveBeenCalledTimes(1)
})

it('reads the list again on every opening', async () => {
  list.mockResolvedValueOnce(rows).mockResolvedValueOnce([])
  await prefetchGraphAliases('sources')
  await prefetchGraphAliases('sources')
  expect(await takeGraphAliases('sources')).toEqual([])
})

it('never rejects: a failed read or a missing store gives no list', async () => {
  list.mockRejectedValueOnce(new Error('offline'))
  await prefetchGraphAliases('sources')
  expect(await takeGraphAliases('sources')).toBeNull()
  getStore.mockImplementationOnce(() => {
    throw new Error('no store')
  })
  await prefetchGraphAliases('sources')
  expect(await takeGraphAliases('sources')).toBeNull()
})
