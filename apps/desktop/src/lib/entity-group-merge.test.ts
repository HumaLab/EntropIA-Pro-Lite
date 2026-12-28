import { beforeEach, describe, expect, it, vi } from 'vitest'
import { emptyAuthorityState, type AuthorityState } from './entity-authorities'
import type { GeoEntry } from './entity-geo'
import { loadMergeSnapshot, matchesGroup, planMerge, type MergeKind } from './entity-group-merge'
import { locale, t } from './i18n'

const mocks = vi.hoisted(() => ({ list: vi.fn(), distinct: vi.fn(), geo: vi.fn(), get: vi.fn() }))

vi.mock('./entity-geo', () => ({ geoEntries: mocks.geo }))
vi.mock('./settings', async (importOriginal) => ({
  ...(await importOriginal<typeof import('./settings')>()),
  settingsGet: mocks.get,
}))
vi.mock('./db', () => ({
  getStore: () => ({
    entityAliases: { list: mocks.list },
    entities: { listDistinctValues: mocks.distinct },
  }),
}))

const geo = (
  id: string,
  name: string,
  variants: string[] = [],
  kind: GeoEntry['kind'] = 'city'
): GeoEntry => ({ id, name, country: 'AR', kind, variants })

let archive: Record<string, string[]>
let state: AuthorityState
let rows: { alias: string; aliasKey: string; canonical: string }[]

beforeEach(() => {
  locale.set('es')
  state = emptyAuthorityState()
  rows = []
  archive = {}
  mocks.geo.mockReturnValue([
    geo('mdp', 'Mar del Plata', ['MDP']),
    geo('bol', 'Bolívar'),
    geo('cba1', 'Córdoba'),
    geo('cba2', 'Córdoba'),
  ])
  mocks.list.mockImplementation(async () => rows)
  mocks.get.mockImplementation(async () => JSON.stringify(state))
  mocks.distinct.mockImplementation(async ({ types }: { types: string[] }) =>
    types.flatMap((type) => (archive[type] ?? []).map((value) => ({ value, mentions: 1 })))
  )
})

async function plan(kind: MergeKind, selected: string[], canonical: string) {
  const keys = new Set(selected.map((name) => name.toLowerCase()))
  const result = planMerge(await loadMergeSnapshot(kind), keys, canonical)!
  return {
    eligible: result.eligible,
    pending: result.pending.map(({ name, problem }) => [name, problem]),
    canonicalProblem: result.canonicalProblem,
    bridges: result.bridges,
  }
}

const CONFLICT = t('entityGroupMerge.conflict')
const REFERENCE = t('entityGroupMerge.reference')
const EXCLUDED = t('entityGroupMerge.excluded')

describe('Merging places', () => {
  it('joins an unknown spelling to a place, never two different places', async () => {
    archive.place = ['Mar del Plata', 'Mar del Platta', 'Bolívar']
    expect(await plan('place', archive.place, 'Mar del Plata')).toEqual({
      eligible: ['Mar del Platta'],
      pending: [['Bolívar', CONFLICT]],
      canonicalProblem: null,
      bridges: true,
    })
  })

  it('does not join two places through a name that is neither', async () => {
    archive.place = ['La costa', 'Mar del Plata', 'Bolívar']
    expect(await plan('place', archive.place, 'La costa')).toMatchObject({
      eligible: [],
      pending: [
        ['Bolívar', CONFLICT],
        ['Mar del Plata', CONFLICT],
      ],
    })
    // Nor when one of them was merged there before.
    archive.place = ['La costa', 'Mar del Plata']
    rows = [{ alias: 'Bolívar', aliasKey: 'bolívar', canonical: 'La costa' }]
    expect(await plan('place', archive.place, 'La costa')).toMatchObject({ eligible: [] })
  })

  it('leaves alone a name several places share, unless it is a reference name', async () => {
    archive.place = ['Córdoba', 'Cordova', 'Mar del Plata']
    expect(await plan('place', ['Córdoba', 'Cordova'], 'Cordova')).toMatchObject({
      eligible: [],
      pending: [['Córdoba', CONFLICT]],
    })
    expect(await plan('place', ['Córdoba', 'Cordova'], 'Córdoba')).toMatchObject({
      canonicalProblem: CONFLICT,
      eligible: [],
      bridges: false,
    })
    state = { ...state, authorities: [{ id: 'a', name: 'Córdoba' }] }
    expect(await plan('place', archive.place, 'Córdoba')).toMatchObject({
      canonicalProblem: null,
      eligible: ['Cordova'],
      pending: [['Mar del Plata', CONFLICT]],
    })
  })

  it('cannot check places without the geographic names', async () => {
    mocks.geo.mockImplementation(() => {
      throw new Error('no data')
    })
    await expect(loadMergeSnapshot('place')).rejects.toThrow('no data')
  })
})

describe('Merging organizations', () => {
  it('never joins two reference names, nor a spelling of another one', async () => {
    archive.organization = ['CGT', 'C.G.T.', 'Confederación']
    state = {
      ...state,
      authorities: [
        { id: 'a', name: 'CGT' },
        { id: 'b', name: 'Confederación' },
      ],
    }
    expect(await plan('organization', ['CGT', 'Confederación'], 'Confederación')).toMatchObject({
      eligible: [],
      pending: [
        ['C.G.T.', REFERENCE],
        ['CGT', REFERENCE],
      ],
    })
  })

  it('does not merge two discarded names through the canonical one', async () => {
    archive.organization = ['CGT', 'Central', 'Confederación', 'Federación']
    state = { ...state, exclusions: [{ a: 'CGT', b: 'Central' }] }
    const all = archive.organization
    expect(await plan('organization', all, 'Confederación')).toMatchObject({
      eligible: ['Federación'],
      pending: [
        ['Central', EXCLUDED],
        ['CGT', EXCLUDED],
      ],
    })
    archive.organization = ['CGT', 'Confederación', 'Federación']
    rows = [{ alias: 'Central', aliasKey: 'central', canonical: 'Confederación' }]
    expect(await plan('organization', all, 'Confederación')).toMatchObject({
      eligible: ['Federación'],
      pending: [['CGT', EXCLUDED]],
    })
  })

  it('has no plan once the canonical name is not among the chosen ones', async () => {
    archive.organization = ['CGT', 'Confederación']
    const snapshot = await loadMergeSnapshot('organization')
    expect(planMerge(snapshot, new Set(['cgt']), 'Confederación')).toBeNull()
  })
})

describe('matchesGroup', () => {
  it.each([
    ['CGT', 'C.G.T', true],
    ['cgt', 'C. G. T.', true],
    ['C.G.T.', 'cgt regional', true],
    ['confederacion', 'Confederación General', true],
    ['CGT Regional', 'C.G.T.REGIONAL MAR DEL PLATA', true],
    ['', 'anything', true],
    ['CGT', 'ABC G.T.', false],
    ['CGT', 'Confederación General del Trabajo', false],
  ])('%s in %s: %s', (query, name, expected) => {
    expect(matchesGroup({ names: ['Otra', name] }, query)).toBe(expected)
  })
})
