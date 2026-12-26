import { beforeEach, describe, expect, it, vi } from 'vitest'

const { stored, distinctMock } = vi.hoisted(() => ({
  /** The archive's `app_settings` rows. */
  stored: new Map<string, string>(),
  distinctMock: vi.fn(),
}))

vi.mock('./settings', () => ({
  settingsGet: async (key: string) => stored.get(key) ?? null,
  settingsSet: async (key: string, value: string) => void stored.set(key, value),
}))
vi.mock('./db', () => ({
  getStore: () => ({ entities: { listDistinctValues: distinctMock } }),
}))

import {
  addAuthority,
  emptyAuthorityState,
  excludePair,
  loadAuthorityState,
  updateAuthorityState,
} from './entity-authorities'
import {
  checkTypedMerge,
  loadTypedState,
  loadTypedValues,
  updateTypedState,
} from './entity-typed-store'

/** What the archive holds, by stored entity type. */
let archive: Record<string, string[]>

beforeEach(() => {
  stored.clear()
  archive = {}
  distinctMock.mockReset()
  distinctMock.mockImplementation(async ({ types }: { types: string[] }) =>
    types.flatMap((type) => (archive[type] ?? []).map((value) => ({ value, mentions: 1 })))
  )
})

describe('typed reference names and exclusions', () => {
  it('keeps every kind apart, and people where they were', async () => {
    const people = await updateAuthorityState((state) => addAuthority(state, { name: 'Ana Ruiz' }))
    const kinds = ['place', 'organization', 'date', 'year', 'month', 'day', 'time'] as const
    for (const kind of kinds) {
      await updateTypedState(kind, (state) =>
        excludePair(addAuthority(state, { name: `Ref ${kind}` }), kind, 'otro')
      )
    }

    for (const kind of kinds) {
      const state = await loadTypedState(kind)
      expect(state.authorities.map(({ name }) => name)).toEqual([`Ref ${kind}`])
      expect(state.exclusions).toEqual([{ a: kind, b: 'otro' }])
    }
    expect(await loadAuthorityState()).toEqual(people)
    expect(JSON.parse(stored.get('entity_authorities')!)).toEqual(people)
    expect(stored.size).toBe(kinds.length + 1)
  })

  it('never replaces unreadable data of a kind, and leaves the others usable', async () => {
    await updateTypedState('place', (state) => addAuthority(state, { name: 'Rosario' }))
    const [key] = [...stored.keys()]
    stored.set(key!, '{')

    await expect(loadTypedState('place')).rejects.toMatchObject({ code: 'corrupt_data' })
    await expect(
      updateTypedState('place', (state) => addAuthority(state, { name: 'Lima' }))
    ).rejects.toMatchObject({ code: 'corrupt_data' })
    expect(stored.get(key!)).toBe('{')
    expect(await loadTypedState('date')).toEqual(emptyAuthorityState())
  })
})

describe('loadTypedValues', () => {
  it.each([
    ['place', ['place']],
    ['organization', ['organization', 'institution']],
    ['date', ['date']],
    ['year', ['date']],
    ['month', ['date']],
    ['day', ['date']],
    ['time', ['date']],
  ] as const)('reads the values of %s in one query', async (kind, types) => {
    const values = [{ value: 'Rosario', mentions: 3 }]
    distinctMock.mockResolvedValue(values)

    expect(await loadTypedValues(kind)).toEqual(values)
    expect(distinctMock).toHaveBeenCalledExactlyOnceWith({ types }, 'alias')
  })
})

describe('checkTypedMerge', () => {
  it('is safe only while no variant is used by another type', async () => {
    archive = { person: ['San Martín', 'J. Pérez'], place: ['Gral. San Martín', 'San Martín'] }
    expect(await checkTypedMerge('person', 'Juan Pérez', ['J. Pérez'])).toBe(true)
    expect(await checkTypedMerge('person', 'J. Pérez', ['San Martín'])).toBe(false)
    expect(await checkTypedMerge('place', 'Gral. San Martín', ['Otro', 'San Martín'])).toBe(false)
  })

  it('leads to a name other types use only when its own type has it too', async () => {
    archive = { person: ['San Martín', 'J. Pérez'], place: ['Gral. San Martín', 'San Martín'] }
    expect(await checkTypedMerge('place', 'San Martín', ['Gral. San Martín'])).toBe(true)
    expect(await checkTypedMerge('person', 'San Martín', ['Gral. San Martín'])).toBe(false)
    expect(await checkTypedMerge('place', 'J. Pérez', ['Otro'])).toBe(false)
  })

  it.each(['person', 'organization', 'institution', 'date', 'misc', 'custom'])(
    'counts a name stored as %s against a place',
    async (type) => {
      archive = { place: ['Rosario', 'Rosario S.F.'], [type]: ['ROSARIO'] }
      expect(await checkTypedMerge('place', 'Rosario S.F.', ['Rosario'])).toBe(false)
      archive.place = ['Rosario S.F.']
      expect(await checkTypedMerge('place', 'Rosario', ['Rosario S.F.'])).toBe(false)
    }
  )

  it('treats organizations and institutions as one kind', async () => {
    archive = { organization: ['Banco Nación'], institution: ['Banco Nación', 'Bco. Nación'] }
    expect(await checkTypedMerge('organization', 'Banco Nación', ['Bco. Nación'])).toBe(true)
  })

  it('reads the archive again each time, with no query per name', async () => {
    const names = Array.from({ length: 50 }, (_, index) => `Lugar ${index}`)
    archive = { place: names }
    expect(await checkTypedMerge('place', 'Lugar', names)).toBe(true)
    const queries = distinctMock.mock.calls.length
    expect(queries).toBeLessThan(10)

    archive.person = ['Lugar 7']
    expect(await checkTypedMerge('place', 'Lugar', names)).toBe(false)
    expect(distinctMock).toHaveBeenCalledTimes(queries * 2)
  })

  it('fails instead of calling a merge safe when the archive cannot be read', async () => {
    distinctMock.mockRejectedValue(new Error('db locked'))
    await expect(checkTypedMerge('place', 'Rosario', ['Rosario S.F.'])).rejects.toThrow('db locked')
  })
})
