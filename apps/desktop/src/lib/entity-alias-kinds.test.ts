import { beforeEach, describe, expect, it, vi } from 'vitest'

const { distinctMock } = vi.hoisted(() => ({ distinctMock: vi.fn() }))

// Only the grouped read exists here: any write or other read would throw.
vi.mock('./db', () => ({
  getStore: () => ({ entities: { listDistinctValues: distinctMock } }),
}))

import { loadAliasKinds, type AliasKind } from './entity-alias-kinds'

/** What the archive holds, by stored entity type. */
let archive: Record<string, string[]>

beforeEach(() => {
  archive = {}
  distinctMock.mockReset()
  distinctMock.mockImplementation(async ({ types }: { types: string[] }) =>
    types.flatMap((type) => (archive[type] ?? []).map((value) => ({ value, mentions: 1 })))
  )
})

async function kindsOf(alias: string, canonical: string): Promise<AliasKind[]> {
  const kinds = await loadAliasKinds([{ id: 'a', alias, canonical }])
  expect([...kinds.keys()]).toEqual(['a'])
  return [...kinds.get('a')!].sort()
}

describe('loadAliasKinds', () => {
  it.each([
    ['person', 'person'],
    ['place', 'place'],
    ['organization', 'organization'],
    ['institution', 'organization'],
    ['misc', 'other'],
    ['custom', 'other'],
  ])('reads a name stored as %s as %s, from either side', async (type, kind) => {
    archive = { [type]: ['Belgrano'] }
    expect(await kindsOf('Belgrano', 'Otro nombre')).toEqual([kind])
    expect(await kindsOf('Otro nombre', 'Belgrano')).toEqual([kind])
  })

  it.each([
    ['25/5/1810', 'date'],
    ['Año 1810', 'year'],
    ['Mayo', 'month'],
    ['Lunes', 'day'],
    ['14:30', 'time'],
    ['03/04', 'date'],
    ['tiempos de la colonia', 'date'],
  ])('reads the stored date «%s» as %s', async (value, kind) => {
    archive = { date: [value] }
    expect(await kindsOf(value, 'Otro nombre')).toEqual([kind])
  })

  it('unites the kinds of both names', async () => {
    archive = { person: ['San Martín'], place: ['San Martín'], institution: ['Gral. San Martín'] }
    expect(await kindsOf('Gral. San Martín', 'San Martín')).toEqual([
      'organization',
      'person',
      'place',
    ])
  })

  it('is «other» only when no name has a kind of its own', async () => {
    archive = { person: ['Belgrano'], misc: ['Belgrano', 'M. Belgrano'] }
    expect(await kindsOf('M. Belgrano', 'Belgrano')).toEqual(['person'])
    expect(await kindsOf('Nadie', 'Ninguno')).toEqual(['other'])
    // It reads like a year, but nothing stores it as a date.
    expect(await kindsOf('1810', 'Ninguno')).toEqual(['other'])
  })

  it('compares names as aliases do: case, spaces and composed accents', async () => {
    archive = { person: ['  NÉSTOR   Ramírez '.normalize('NFD')] }
    expect(await kindsOf('néstor ramírez', 'Otro nombre')).toEqual(['person'])
  })

  it('reads each stored type at most once, however many aliases there are', async () => {
    const rows = Array.from({ length: 50 }, (_, index) => ({
      id: `id-${index}`,
      alias: `Lugar ${index}`,
      canonical: 'Rosario',
    }))
    archive = { place: ['Lugar 7', 'Rosario'], person: ['Lugar 7'] }

    const kinds = await loadAliasKinds(rows)

    expect(kinds.size).toBe(50)
    expect(kinds.get('id-7')).toEqual(new Set(['person', 'place']))
    expect(kinds.get('id-8')).toEqual(new Set(['place']))
    const read = distinctMock.mock.calls.flatMap(([{ types }]) => types as string[])
    expect(read).toEqual(expect.arrayContaining(['person', 'place', 'organization', 'date']))
    expect(new Set(read).size).toBe(read.length)
  })

  it('answers an empty list with an empty map', async () => {
    expect(await loadAliasKinds([])).toEqual(new Map())
  })

  it('rejects when any type cannot be read, instead of calling it «other»', async () => {
    distinctMock.mockImplementation(async ({ types }: { types: string[] }) => {
      if (types.includes('date')) throw new Error('db locked')
      return []
    })
    await expect(kindsOf('Belgrano', 'Otro nombre')).rejects.toThrow('db locked')
  })
})
