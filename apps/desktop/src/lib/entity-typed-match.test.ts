import { describe, expect, it } from 'vitest'
import { emptyAuthorityState, excludePair, type AuthorityState } from './entity-authorities'
import type { GeoEntry } from './entity-geo'
import { parseTemporal } from './entity-temporal'
import { typedCollision, typedSuggestions, type TypedKind } from './entity-typed-match'

const GEO: GeoEntry[] = [
  { id: 'ar', name: 'Argentina', country: 'AR', kind: 'country', variants: ['Argentine Republic'] },
  { id: 'us', name: 'Estados Unidos', country: 'US', kind: 'country', variants: ['EE.UU.', 'USA'] },
  { id: 'ca', name: 'Canadá', country: 'CA', kind: 'country', variants: [] },
  { id: 'es', name: 'España', country: 'ES', kind: 'country', variants: ['Spain'] },
  { id: 'mx', name: 'México', country: 'MX', kind: 'country', variants: [] },
  { id: 'cdmx', name: 'México', country: 'MX', kind: 'capital', variants: ['Ciudad de México'] },
  {
    id: 'bue',
    name: 'Buenos Aires',
    country: 'AR',
    kind: 'capital',
    variants: ['Bs. As.', 'CABA'],
  },
  { id: 'cor-ar', name: 'Córdoba', country: 'AR', kind: 'city', variants: [] },
  { id: 'cor-es', name: 'Córdoba', country: 'ES', kind: 'city', variants: [] },
  { id: 'tuc', name: 'San Miguel de Tucumán', country: 'AR', kind: 'city', variants: ['Tucumán'] },
]

interface Options {
  aliases?: { alias: string; canonical: string }[]
  state?: AuthorityState
  geo?: readonly GeoEntry[]
}

/** Each name has one mention unless given as `[name, mentions]`. */
function suggest(kind: TypedKind, names: (string | [string, number])[], options: Options = {}) {
  return typedSuggestions({
    kind,
    values: names.map((name) =>
      typeof name === 'string'
        ? { value: name, mentions: 1 }
        : { value: name[0], mentions: name[1] }
    ),
    aliases: options.aliases ?? [],
    state: options.state ?? emptyAuthorityState(),
    geo: options.geo,
  })
}

/** Only who goes with whom: «canonical ← variant | variant». */
function groups(...args: Parameters<typeof suggest>): string[] {
  return suggest(...args).map(({ canonical, variants }) => `${canonical} ← ${variants.join(' | ')}`)
}

function references(...names: string[]): AuthorityState {
  return {
    ...emptyAuthorityState(),
    authorities: names.map((name, index) => ({ id: `ref-${index}`, name })),
  }
}

describe('typedSuggestions: organizations', () => {
  it('joins spellings that differ in accents, case and punctuation, and counts them', () => {
    expect(
      suggest('organization', [
        ['Unión Cívica Radical', 5],
        ['UNION CIVICA RADICAL', 2],
        ['Union Civica Radical.', 1],
      ])
    ).toEqual([
      {
        canonical: 'Unión Cívica Radical',
        mentions: 5,
        variants: ['UNION CIVICA RADICAL', 'Union Civica Radical.'],
        totalMentions: 8,
      },
    ])
  })

  it.each([
    ['Y.P.F.', 'YPF'],
    ['Y. P. F.', 'YPF'],
    ['Gath & Chaves', 'Gath y Chaves'],
    ['Bunge y Cía.', 'Bunge y Compañía'],
    ['Cía. Sansinena', 'Compañía Sansinena'],
    ['Loma Negra S.A.', 'Loma Negra SA'],
    ['Loma Negra S. A.', 'Loma Negra Sociedad Anónima'],
    ['Loma Negra S.R.L.', 'Loma Negra Sociedad de Responsabilidad Limitada'],
    ['Loma Negra S.A.', 'Loma Negra'],
  ])('joins «%s» and «%s»', (a, b) => {
    expect(suggest('organization', [a, b])).toHaveLength(1)
  })

  it.each([
    ['YPF', 'Yacimientos Petrolíferos Fiscales'],
    ['Banco de la Nación', 'Banco de la Nación Argentina'],
    ['Loma Negra S.A.', 'Loma Negra S.R.L.'],
    ['S.A.', 'S.R.L.'],
  ])('keeps «%s» and «%s» apart', (a, b) => {
    expect(suggest('organization', [a, b])).toEqual([])
  })

  it('leaves the bare name alone when two companies carry it', () => {
    expect(
      groups('organization', ['Loma Negra', 'Loma Negra S.A.', 'Loma Negra SA', 'Loma Negra SRL'])
    ).toEqual(['Loma Negra S.A. ← Loma Negra SA'])
  })

  it('sorts by total mentions, then by name', () => {
    expect(
      groups('organization', ['Zeta S.A.', 'Zeta SA', 'Alfa S.A.', 'Alfa SA', ['Y.P.F.', 9], 'YPF'])
    ).toEqual(['Y.P.F. ← YPF', 'Alfa S.A. ← Alfa SA', 'Zeta S.A. ← Zeta SA'])
  })
})

describe('typedSuggestions: places', () => {
  it('proposes the geographic name even for a single variant', () => {
    expect(suggest('place', [['EEUU', 3]], { geo: GEO })).toEqual([
      { canonical: 'Estados Unidos', mentions: 0, variants: ['EEUU'], totalMentions: 3 },
    ])
  })

  it('joins accents and known variants', () => {
    expect(
      groups('place', ['Tucuman', 'San Miguel de Tucumán', 'Espana', 'Bs As'], { geo: GEO })
    ).toEqual(['San Miguel de Tucumán ← Tucuman', 'Buenos Aires ← Bs As', 'España ← Espana'])
  })

  it('joins spellings of places that no list knows', () => {
    expect(groups('place', ['Estancia La Unión', 'Estancia La Union'], { geo: GEO })).toEqual([
      'Estancia La Unión ← Estancia La Union',
    ])
  })

  it('never settles which homonym a name is', () => {
    expect(suggest('place', ['Cordoba', 'Córdoba'], { geo: GEO })).toEqual([])
  })

  it('names a certain capital even if a town is called the same, but never settles that name', () => {
    const town: GeoEntry = { ...GEO[7]!, id: 'town', name: 'Buenos Aires' }
    const twin: GeoEntry = { ...GEO[7]!, id: 'twin', variants: ['Córdoba la Docta'] }
    const geo = [...GEO, town, twin]
    expect(suggest('place', ['Bs As', ['BUENOS  AIRES', 7]], { geo })).toEqual([
      { canonical: 'Buenos Aires', mentions: 7, variants: ['Bs As'], totalMentions: 8 },
    ])
    expect(suggest('place', ['Buenos Aíres'], { geo })).toEqual([])
    expect(suggest('place', ['Córdoba la Docta'], { geo })).toEqual([])
  })

  it('does not route CABA to two local Buenos Aires authorities through the capital', () => {
    const geo = [...GEO, { ...GEO[7]!, id: 'town', name: 'Buenos Aires' }]
    const state = references('Buenos Aires', 'Buenos Aires')
    expect(groups('place', ['CABA'], { geo })).toEqual(['Buenos Aires ← CABA'])
    expect(suggest('place', ['CABA'], { geo, state })).toEqual([])
  })

  it('accepts a homonym the owner has as the only local reference', () => {
    expect(groups('place', ['Cordoba'], { geo: GEO, state: references('Córdoba') })).toEqual([
      'Córdoba ← Cordoba',
    ])
  })

  it('never joins a country with its capital, not even through a shared name', () => {
    expect(
      suggest('place', ['Argentina', 'Buenos Aires', 'Ciudad de México', 'México'], { geo: GEO })
    ).toEqual([])
  })

  it('does not take ñ for n', () => {
    expect(suggest('place', ['Cañada'], { geo: GEO })).toEqual([])
    expect(suggest('place', ['Cañada', 'Canada'])).toEqual([])
  })

  it('prefers a local reference over the geographic name', () => {
    expect(groups('place', ['EE.UU.', 'USA'], { geo: GEO, state: references('EEUU') })).toEqual([
      'EEUU ← EE.UU. | USA',
    ])
  })

  it('proposes nothing between two local references that read the same', () => {
    const state = references('San José', 'San José')
    expect(suggest('place', ['San Jose', 'San José'], { state })).toEqual([])
  })
})

describe('typedSuggestions: dates and times', () => {
  const samples: [TypedKind, string][] = [
    ['date', '12/05/1946'],
    ['year', 'año 1946'],
    ['month', 'sept.'],
    ['day', 'Miercoles'],
    ['time', '15.30 hs'],
  ]

  it.each(samples)('proposes the detected %s of «%s» by itself', (kind, value) => {
    const canonical = parseTemporal(value)!.canonical
    expect(suggest(kind, [[value, 2]])).toEqual([
      { canonical, mentions: 0, variants: [value], totalMentions: 2 },
    ])
  })

  it('joins equivalent spellings and counts the canonical one', () => {
    expect(suggest('date', ['12/05/1946', '1946-05-12', ['12 de Mayo de 1946', 4]])).toEqual([
      {
        canonical: '12 de mayo de 1946',
        mentions: 4,
        variants: ['12/05/1946', '1946-05-12'],
        totalMentions: 6,
      },
    ])
  })

  it('does not join a day with its month or year', () => {
    expect(suggest('date', ['12 de mayo de 1946', 'mayo de 1946', '12 de mayo'])).toEqual([])
  })

  it('only looks at values of its own precision', () => {
    const values = samples.map(([, value]) => value)
    for (const [kind, value] of samples) {
      expect(suggest(kind, values).flatMap(({ variants }) => variants)).toEqual([value])
    }
  })

  it('keeps the form the owner already merges into', () => {
    const aliases = [{ alias: 'algo', canonical: '12/05/1946' }]
    expect(groups('date', ['12/05/1946', '12 de mayo de 1946'], { aliases })).toEqual([
      '12/05/1946 ← 12 de mayo de 1946',
    ])
  })

  it('ignores what is not a date', () => {
    expect(suggest('date', ['ayer', '', 'Juan Pérez'])).toEqual([])
  })
})

describe('typedSuggestions: what the owner decided', () => {
  it('counts one name once, however it is repeated', () => {
    expect(suggest('organization', [['YPF', 2], [' ypf ', 1], 'Y.P.F.'])).toEqual([
      { canonical: 'YPF', mentions: 3, variants: ['Y.P.F.'], totalMentions: 4 },
    ])
    expect(suggest('organization', ['YPF', 'ypf', ' YPF '])).toEqual([])
  })

  it('keeps decomposed spellings visible until their own alias is saved', () => {
    const variant = 'Espan\u0303a'
    const aliases = [{ alias: 'España', canonical: 'Reino de España' }]
    expect(suggest('place', ['España', [variant, 2]], { geo: GEO })).toEqual([
      { canonical: 'España', mentions: 1, variants: [variant], totalMentions: 3 },
    ])
    expect(groups('place', ['España', variant], { aliases, state: references('ESPAÑA.') })).toEqual(
      [`ESPAÑA. ← ${variant}`]
    )
  })

  it('still honors exclusions stored with composed accents', () => {
    const state = excludePair(emptyAuthorityState(), 'España.', 'España')
    expect(suggest('place', ['Espan\u0303a.'], { geo: GEO, state })).toEqual([])
  })

  it('skips names that already are aliases', () => {
    const aliases = [{ alias: 'ypf', canonical: 'Y.P.F.' }]
    expect(suggest('organization', ['Y.P.F.', 'YPF'], { aliases })).toEqual([])
  })

  it('never turns the target of an alias into an alias', () => {
    const aliases = [{ alias: 'petrolera', canonical: 'YPF' }]
    expect(groups('organization', [['Y.P.F.', 9], 'YPF'], { aliases })).toEqual(['YPF ← Y.P.F.'])
  })

  it('does not propose a rejected pair, in either direction', () => {
    const state = excludePair(emptyAuthorityState(), 'ypf', 'Y.P.F.')
    expect(suggest('organization', ['Y.P.F.', 'YPF'], { state })).toEqual([])
  })

  it('does not join two rejected names through a third one', () => {
    const state = excludePair(references('YPF'), 'Y.P.F.', 'Y. P. F.')
    const [group] = suggest('organization', ['YPF', 'Y.P.F.', 'Y. P. F.'], { state })
    expect(group!.canonical).toBe('YPF')
    expect(group!.variants).toHaveLength(1)
    const aliases = [{ alias: 'Y.P.F.', canonical: 'YPF' }]
    expect(suggest('organization', ['YPF', 'Y. P. F.'], { state, aliases })).toEqual([])
  })

  it.each(['<td>YPF', 'YPF</td', 'td>YPF', '&lt;td&gt;YPF', '&amp;lt;YPF', 'colspan="2" YPF'])(
    'leaves out table leftovers such as «%s»',
    (noise) => {
      const proposed = suggest('organization', ['Y.P.F.', 'YPF', noise]).flatMap(
        ({ canonical, variants }) => [canonical, ...variants]
      )
      expect(proposed).toContain('YPF')
      expect(proposed).not.toContain(noise)
      expect(suggest('organization', [noise, `${noise}.`])).toEqual([])
    }
  )

  it('handles thousands of names without comparing every pair', () => {
    const many = Array.from({ length: 20_000 }, (_, i) => [`Club ${i} S.A.`, `Club ${i} SA`]).flat()
    expect(suggest('organization', many)).toHaveLength(20_000)
  })
})

describe('typedCollision', () => {
  const all = [
    { value: 'San Martín', type: 'person' },
    { value: 'San  martín', type: 'place' },
    { value: 'Mayo', type: 'date' },
    { value: 'Aduana', type: 'institution' },
    { value: 'Correo', type: 'organization' },
    { value: 'Perón', type: 'person' },
  ]

  it.each<[string, TypedKind | 'person', boolean]>([
    ['San Martín', 'person', true],
    ['san martín', 'place', true],
    ['Perón', 'person', false],
    ['Perón', 'place', true],
    ['Mayo', 'date', false],
    ['Mayo', 'year', false],
    ['Mayo', 'month', false],
    ['Mayo', 'day', false],
    ['Mayo', 'time', false],
    ['Mayo', 'person', true],
    ['Aduana', 'organization', false],
    ['Correo', 'organization', false],
    ['Aduana', 'place', true],
    ['Nadie', 'place', false],
  ])('«%s» as a variant of %s: %s', (name, kind, expected) => {
    expect(typedCollision(name, kind, 'variant', all)).toBe(expected)
  })

  it.each<[string, TypedKind | 'person', boolean]>([
    ['San Martín', 'person', false],
    ['san martín', 'place', false],
    ['San Martín', 'organization', true],
    ['Perón', 'place', true],
    ['Mayo', 'year', false],
    ['Mayo', 'person', true],
    ['Aduana', 'organization', false],
    ['Aduana', 'place', true],
    ['Nadie', 'place', false],
  ])('«%s» as the canonical name of %s: %s', (name, kind, expected) => {
    expect(typedCollision(name, kind, 'canonical', all)).toBe(expected)
  })
})
