import type { EntityAlias } from '@entropia/store'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { createTypedSuggestions } from './entity-typed-suggestions.svelte'

const mocks = vi.hoisted(() => ({
  distinct: vi.fn(),
  upsert: vi.fn(),
  settingsGet: vi.fn(),
  settingsSet: vi.fn(),
}))

vi.mock('./entity-geo', () => ({ geoEntries: () => [] }))
vi.mock('./settings', async (importOriginal) => ({
  ...(await importOriginal<typeof import('./settings')>()),
  settingsGet: mocks.settingsGet,
  settingsSet: mocks.settingsSet,
}))
vi.mock('./db', () => ({
  getStore: () => ({
    entityAliases: { list: async () => [], upsert: mocks.upsert },
    entities: { listDistinctValues: mocks.distinct },
  }),
}))

const COMPANIES = [
  { value: 'Y.P.F.', mentions: 2 },
  { value: 'YPF', mentions: 1 },
]

let aliases: EntityAlias[] | null
let busy: boolean

const create = () =>
  createTypedSuggestions({
    aliases: () => aliases,
    busy: () => busy,
    reloadAliases: async () => undefined,
    report: () => undefined,
  })

beforeEach(() => {
  vi.clearAllMocks()
  aliases = []
  busy = false
  mocks.settingsGet.mockResolvedValue(null)
  mocks.distinct.mockImplementation(async ({ types }: { types: string[] }) =>
    types.includes('organization') ? COMPANIES : []
  )
})

describe('createTypedSuggestions', () => {
  it('suggests nothing until the aliases were read', async () => {
    aliases = null
    const typed = create()
    await typed.load()
    expect(typed.rows('organization')).toEqual([])
  })

  it('is pending until a kind was read or failed, each on its own', async () => {
    mocks.distinct.mockImplementation(async ({ types }: { types: string[] }) => {
      if (types.includes('place')) throw new Error('db locked')
      return COMPANIES
    })
    const typed = create()
    expect(typed.isPending('organization')).toBe(true)
    await typed.load()
    expect(typed.isPending('organization')).toBe(false)
    expect(typed.isPending('place')).toBe(false)
    expect(typed.failures('place')).toEqual(['db locked'])
    expect(typed.failures('organization')).toEqual([])
    expect(typed.rows('organization')).toMatchObject([
      { kind: 'organization', canonical: 'Y.P.F.', variants: 1, mentions: 3, toReview: 0 },
    ])
  })

  it('ignores names that arrive after a newer read of the same type', async () => {
    const answers: ((values: typeof COMPANIES) => void)[] = []
    mocks.distinct.mockImplementation(() => new Promise((resolve) => answers.push(resolve)))
    const typed = create()
    const older = typed.load(['organization'])
    const newer = typed.load(['organization'])
    answers[1]!(COMPANIES)
    await newer
    answers[0]!([])
    await older
    expect(typed.rows('organization')).toHaveLength(1)
  })

  it('writes nothing while another change is being saved', async () => {
    const typed = create()
    await typed.load()
    const [group] = typed.rows('organization')
    busy = true
    await typed.accept(group!, 'Y.P.F.', ['YPF'])
    await typed.discardGroup(group!)
    await typed.discardName(group!, 'YPF')
    expect(mocks.upsert).not.toHaveBeenCalled()
    expect(mocks.settingsSet).not.toHaveBeenCalled()
  })
})
