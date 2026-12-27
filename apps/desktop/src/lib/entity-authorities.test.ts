import { beforeEach, describe, expect, it, vi } from 'vitest'

vi.mock('./settings', () => ({ settingsGet: vi.fn(), settingsSet: vi.fn() }))

import {
  addAuthority,
  createExclusionLookup,
  emptyAuthorityState,
  ENTITY_AUTHORITIES_SETTING,
  excludeGroup,
  excludePair,
  findAuthoritiesByName,
  findHomonyms,
  importAuthorities,
  loadAuthorityState,
  parseAuthorityList,
  removeAuthority,
  restoreGroup,
  restorePair,
  updateAuthority,
  updateAuthorityState,
  type AuthorityState,
} from './entity-authorities'
import { settingsGet, settingsSet } from './settings'

const mockGet = vi.mocked(settingsGet)
const mockSet = vi.mocked(settingsSet)

function thrownBy(run: () => unknown): unknown {
  try {
    run()
  } catch (error) {
    return error
  }
  return null
}

describe('parseAuthorityList', () => {
  it('reads one canonical name per line from a pasted list', () => {
    expect(parseAuthorityList('\uFEFFCarmela Cuevas\r\n\r\n  Juan   Crossetto \n')).toEqual({
      entries: [
        { line: 1, name: 'Carmela Cuevas' },
        { line: 3, name: 'Juan Crossetto' },
      ],
      errors: [],
      ignoredColumns: [],
    })
  })

  it('reads quoted commas, escaped quotes and optional years without a header', () => {
    const { entries, errors } = parseAuthorityList(
      '"Cuevas, Carmela",1850,1870\n"Juan ""Pepe"" Dodero"\nAna Ruiz,,'
    )
    expect(errors).toEqual([])
    expect(entries).toEqual([
      { line: 1, name: 'Cuevas, Carmela', activity: { from: 1850, to: 1870 } },
      { line: 2, name: 'Juan "Pepe" Dodero' },
      { line: 3, name: 'Ana Ruiz' },
    ])
  })

  it.each([',', ';', '\t'])('maps header columns separated by %j', (delimiter) => {
    const text = [
      ['ID', 'Canónico', 'Desde', 'Hasta', 'Relaciones', 'Lugares', 'Nacimiento'],
      ['a-1', 'Ana Ruiz', '1900', '1920', 'Juan Ruiz|Eva Paz', 'Rosario', '1880'],
    ]
      .map((row) => row.join(delimiter))
      .join('\n')
    expect(parseAuthorityList(text)).toEqual({
      entries: [
        {
          line: 2,
          id: 'a-1',
          name: 'Ana Ruiz',
          activity: { from: 1900, to: 1920 },
          relations: ['Juan Ruiz', 'Eva Paz'],
          places: ['Rosario'],
        },
      ],
      errors: [],
      ignoredColumns: ['Nacimiento'],
    })
  })

  it('keeps commas and quotes literal when the list is plain text', () => {
    expect(parseAuthorityList('Cuevas, Carmela\n"Pepe" Ruiz', 'txt').entries).toEqual([
      { line: 1, name: 'Cuevas, Carmela' },
      { line: 2, name: '"Pepe" Ruiz' },
    ])
  })

  it.each([
    ['Cuevas, Carmela', 'invalid_activity'],
    ['Ana,1850', 'invalid_activity'],
    ['Ana,1870,1850', 'invalid_activity'],
    ['Ana,1850.5,1900', 'invalid_activity'],
    ['Ana,1850,1870,x', 'unexpected_columns'],
    [',1850,1870', 'missing_name'],
    ['"Ana"x,1850,1870', 'malformed_quote'],
    ['"Ana,1850,1870', 'malformed_quote'],
  ])('reports %j as %s and still reads the valid lines', (line, code) => {
    expect(parseAuthorityList(`Eva Paz\n${line}`)).toEqual({
      entries: [{ line: 1, name: 'Eva Paz' }],
      errors: [{ line: 2, code }],
      ignoredColumns: [],
    })
  })

  it('reads quoted line breaks and keeps later line numbers right', () => {
    expect(parseAuthorityList('"Ana\nRuiz",1850,1870\nEva,x,y')).toEqual({
      entries: [{ line: 1, name: 'Ana Ruiz', activity: { from: 1850, to: 1870 } }],
      errors: [{ line: 3, code: 'invalid_activity' }],
      ignoredColumns: [],
    })
  })

  it('rejects a header that names the same column twice', () => {
    expect(parseAuthorityList('nombre,name\nAna,Eva')).toEqual({
      entries: [],
      errors: [{ line: 1, code: 'duplicate_column' }],
      ignoredColumns: [],
    })
  })
})

describe('catalogue', () => {
  const ana = { id: 'a-1', name: 'Ana Ruiz', activity: { from: 1850, to: 1870 } }
  const withAna: AuthorityState = { ...emptyAuthorityState(), authorities: [ana] }

  it('gives new names a stable id and does not mutate the input', () => {
    const before = emptyAuthorityState()
    const { state, added } = importAuthorities(before, [{ name: ' Ana  Ruiz ' }])
    expect(added).toEqual([{ id: expect.stringMatching(/\S+/), name: 'Ana Ruiz' }])
    expect(state.authorities).toEqual(added)
    expect(before).toEqual(emptyAuthorityState())

    const again = importAuthorities(state, [{ name: 'ANA RUIZ' }])
    expect(again.state).toBe(state)
    expect(again.unchanged).toEqual(added)
  })

  it('imports the same name with disjoint activity as a separate homonym', () => {
    const later = { id: 'a-2', name: 'Ana Ruiz', activity: { from: 1990, to: 2002 } }
    const { state, added, homonyms } = importAuthorities(withAna, [later])
    expect(added).toEqual([later])
    expect(homonyms).toEqual([later])
    expect(findAuthoritiesByName(state, 'ana  ruiz')).toEqual([ana, later])
    expect(findHomonyms(state)).toEqual([[ana, later]])

    const { id: _id, ...draft } = later
    const generated = importAuthorities(withAna, [draft])
    expect(generated.homonyms).toEqual([{ ...draft, id: expect.any(String) }])
    expect(generated.homonyms[0]!.id).not.toBe('a-1')
  })

  it('reports conflicts instead of overwriting or guessing', () => {
    const changed = { id: 'a-1', name: 'Ana Ruiz de Paz' }
    const unclear = { name: 'Ana Ruiz' }
    const blank = { name: '  ' }
    const backwards = { name: 'Eva', activity: { from: 2, to: 1 } }
    const result = importAuthorities(withAna, [changed, unclear, blank, backwards])
    expect(result.state).toBe(withAna)
    expect(result.added).toEqual([])
    expect(result.conflicts).toEqual([
      { entry: changed, code: 'duplicate_id', existing: [ana] },
      { entry: unclear, code: 'ambiguous_name', existing: [ana] },
      { entry: blank, code: 'missing_name', existing: [] },
      { entry: backwards, code: 'invalid_activity', existing: [] },
    ])
  })

  it('adds a homonym by hand only when it is confirmed', () => {
    expect(thrownBy(() => addAuthority(withAna, { name: 'ana ruiz' }))).toMatchObject({
      code: 'ambiguous_name',
    })
    const state = addAuthority(withAna, { name: 'ana ruiz' }, { allowHomonym: true })
    expect(findHomonyms(state)).toHaveLength(1)
    expect(
      thrownBy(() => addAuthority(withAna, { id: 'a-1', name: 'Eva' }, { allowHomonym: true }))
    ).toMatchObject({ code: 'duplicate_id' })
  })

  it('edits and removes by id, refusing unknown ids', () => {
    const renamed = { id: 'a-1', name: 'Ana Ruiz de Paz' }
    expect(updateAuthority(withAna, renamed).authorities).toEqual([renamed])
    expect(removeAuthority(withAna, 'a-1').authorities).toEqual([])
    const unknown = { code: 'unknown_id' }
    expect(thrownBy(() => updateAuthority(withAna, { id: 'x', name: 'X' }))).toMatchObject(unknown)
    expect(thrownBy(() => removeAuthority(withAna, 'x'))).toMatchObject(unknown)

    const withEva = addAuthority(withAna, { id: 'e-1', name: 'Eva' })
    const clash = { id: 'e-1', name: 'Ana Ruiz' }
    expect(thrownBy(() => updateAuthority(withEva, clash))).toMatchObject({
      code: 'ambiguous_name',
    })
    const allowed = updateAuthority(withEva, clash, { allowHomonym: true })
    expect(findHomonyms(allowed)).toEqual([[ana, clash]])
  })
})

describe('exclusions', () => {
  it('excludes only that association, in both directions, until it is restored', () => {
    const state = excludePair(emptyAuthorityState(), 'Ana Ruiz', 'A. Ruiz')
    const excluded = createExclusionLookup(state)
    expect(excluded('  a.  RUIZ', 'ANA RUIZ')).toBe(true)
    expect(excluded('Ana Ruiz', 'A. Ruiz')).toBe(true)
    expect(excluded('A. Ruiz', 'Alba Ruiz')).toBe(false)
    expect(excluded('Ana Ruiz', 'Ana Ruiz')).toBe(false)
    expect(excludePair(state, 'A. RUIZ', 'ana ruiz')).toBe(state)

    const restored = restorePair(state, 'A. Ruiz', 'Ana Ruiz')
    expect(restored).toEqual(emptyAuthorityState())
  })

  it('excludes every pair of a group and restores it without losing other exclusions', () => {
    const single = excludePair(emptyAuthorityState(), 'Ana Ruiz', 'A. Ruiz')
    const { state, groupId } = excludeGroup(single, ['Ana Ruiz', 'A. Ruiz', 'Ruiz', 'RUIZ'])
    const excluded = createExclusionLookup(state)
    expect(excluded('Ana Ruiz', 'A. Ruiz')).toBe(true)
    expect(excluded('Ruiz', 'Ana Ruiz')).toBe(true)
    expect(excluded('A. Ruiz', 'Ruiz')).toBe(true)
    expect(excluded('Ruiz', 'Eva Ruiz')).toBe(false)
    expect(excludeGroup(state, ['Ruiz', 'A. Ruiz', 'Ana Ruiz'])).toEqual({ state, groupId })

    expect(restoreGroup(state, groupId)).toEqual(single)

    const onePair = createExclusionLookup(restorePair(state, 'Ana Ruiz', 'A. Ruiz'))
    expect(onePair('Ana Ruiz', 'A. Ruiz')).toBe(false)
    expect(onePair('Ruiz', 'A. Ruiz')).toBe(true)
  })

  it('refuses a pair or group without two different names', () => {
    const code = { code: 'invalid_pair' }
    const state = emptyAuthorityState()
    expect(thrownBy(() => excludePair(state, 'Ana', ' ANA '))).toMatchObject(code)
    expect(thrownBy(() => excludePair(state, 'Ana', ' '))).toMatchObject(code)
    expect(thrownBy(() => excludeGroup(state, ['Ana', 'ana', '']))).toMatchObject(code)
  })
})

describe('archive-local storage', () => {
  let stored: string | null

  beforeEach(() => {
    vi.resetAllMocks()
    stored = null
    mockGet.mockImplementation(async () => stored)
    mockSet.mockImplementation(async (_key, value) => {
      stored = value
    })
  })

  it('starts empty and reads back what was saved', async () => {
    expect(await loadAuthorityState()).toEqual(emptyAuthorityState())
    const saved = await updateAuthorityState((state) =>
      excludePair(addAuthority(state, { name: 'Ana Ruiz', places: ['Rosario'] }), 'Ana', 'Eva')
    )
    expect(mockSet).toHaveBeenCalledExactlyOnceWith(ENTITY_AUTHORITIES_SETTING, stored)
    expect(await loadAuthorityState()).toEqual(saved)
  })

  it('applies overlapping updates one after another, without losing any', async () => {
    await Promise.all(
      ['Ana', 'Eva', 'Juan'].map((name) =>
        updateAuthorityState((state) => addAuthority(state, { name }))
      )
    )
    const { authorities } = await loadAuthorityState()
    expect(authorities.map(({ name }) => name)).toEqual(['Ana', 'Eva', 'Juan'])
  })

  it.each([
    ['', 'corrupt_data'],
    ['{', 'corrupt_data'],
    ['[]', 'corrupt_data'],
    ['{"version":2,"authorities":[],"exclusions":[]}', 'unsupported_version'],
    ['{"version":1,"authorities":[]}', 'corrupt_data'],
    ['{"version":1,"authorities":[{"id":"","name":"Ana"}],"exclusions":[]}', 'corrupt_data'],
    [
      '{"version":1,"authorities":[{"id":"1","name":"Ana"},{"id":"1","name":"Eva"}],"exclusions":[]}',
      'corrupt_data',
    ],
    [
      '{"version":1,"authorities":[{"id":"1","name":"Ana","activity":{"from":"1850","to":1860}}],"exclusions":[]}',
      'corrupt_data',
    ],
    [
      '{"version":1,"authorities":[{"id":"1","name":"Ana","places":[3]}],"exclusions":[]}',
      'corrupt_data',
    ],
    ['{"version":1,"authorities":[],"exclusions":[{"a":"Ana","b":"ana"}]}', 'corrupt_data'],
  ])('refuses to load or overwrite %j', async (raw, code) => {
    stored = raw
    await expect(loadAuthorityState()).rejects.toMatchObject({ code })
    await expect(
      updateAuthorityState((state) => addAuthority(state, { name: 'Ana' }))
    ).rejects.toMatchObject({ code })
    expect(stored).toBe(raw)
    expect(mockSet).not.toHaveBeenCalled()
  })

  it('writes nothing after a failed read or a rejected change, and recovers', async () => {
    mockGet.mockRejectedValueOnce(new Error('db locked'))
    const add = (state: AuthorityState) => addAuthority(state, { name: 'Ana' })
    await expect(updateAuthorityState(add)).rejects.toThrow('db locked')
    await expect(
      updateAuthorityState((state) => addAuthority(state, { name: ' ' }))
    ).rejects.toMatchObject({ code: 'missing_name' })
    await updateAuthorityState((state) => state)
    expect(mockSet).not.toHaveBeenCalled()

    expect((await updateAuthorityState(add)).authorities).toHaveLength(1)
  })
})
