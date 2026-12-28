import { describe, expect, it, vi } from 'vitest'
import { suggestEntityAliases } from './entity-alias-suggestions'
import {
  emptyAuthorityState,
  excludeGroup,
  excludePair,
  restorePair,
  type Authority,
  type AuthorityState,
} from './entity-authorities'
import { createEntityMatcher, type EntityMatchInput } from './entity-match-candidates'
import type { MatchContextProfile } from './entity-match-context'
import { DEFAULT_MATCH_SETTINGS } from './entity-match-score'
import { foldText } from './text-fold'

vi.mock('./text-fold', { spy: true })

function matcher(names: (string | [string, number])[], rest: Partial<EntityMatchInput> = {}) {
  return createEntityMatcher({
    values: names.map((name) =>
      typeof name === 'string'
        ? { value: name, mentions: 1 }
        : { value: name[0], mentions: name[1] }
    ),
    aliases: [],
    context: null,
    authorities: emptyAuthorityState(),
    settings: DEFAULT_MATCH_SETTINGS,
    ...rest,
  })
}

function catalogue(...entries: (string | (Partial<Authority> & { name: string }))[]) {
  const authorities = entries.map((entry, index) => ({
    id: `id${index}`,
    ...(typeof entry === 'string' ? { name: entry } : entry),
  }))
  return { ...emptyAuthorityState(), authorities } satisfies AuthorityState
}

function context(entries: Record<string, Partial<MatchContextProfile>>) {
  return new Map(
    Object.entries(entries).map(([name, evidence]) => [
      name.toLowerCase(),
      { name, documents: [], relations: [], places: [], ...evidence },
    ])
  )
}

const groupsOf = (result: ReturnType<typeof matcher>) =>
  result.groups.map(({ canonical, variants }) => [canonical, ...variants])

const active = (name: string, from: number, to = from) => ({ name, activity: { from, to } })

describe('candidates from the archive', () => {
  it('keeps every suggestion of the previous rules', () => {
    const values = [
      ['Carmela Cuevas', 5],
      ['Mdme. Cuevas', 3],
      ['C. Cuevas', 2],
      ['Roberto H. Crocitto', 5],
      ['Roberto Crocitto', 4],
      ['Sr. Roberto Crocitto', 2],
      ['CROCITTO', 1],
      ['Crocitto', 3],
      ['Néstor Ramírez', 1],
      ['NESTOR RAMIREZ', 9],
      ['ex Dodero', 1],
      ['Alberto Dodero', 2],
    ] as [string, number][]
    const before = suggestEntityAliases({
      values: values.map(([value, mentions]) => ({ value, mentions })),
      aliases: [],
    })
    expect(before).toHaveLength(4)
    expect(matcher(values).groups).toEqual(before)
  })

  it('finds misspelled surnames, with or without a first name', () => {
    expect(groupsOf(matcher([['Juan Crossitto', 5], 'Juan Crositto', 'Crosito']))).toEqual([
      ['Juan Crossitto', 'Crosito', 'Juan Crositto'],
    ])
  })

  it('attaches a short form to neither of two different people', () => {
    expect(groupsOf(matcher(['Juan Crossitto', 'Pedro Crossitto', 'Crosito']))).toEqual([])
  })

  it('lets shared context decide between two people', () => {
    const shared = { relations: ['r1', 'r2'], places: ['rosario'], documents: ['d1'] }
    const result = matcher(['Juan Crossitto', 'Pedro Crossitto', 'Crossitto'], {
      context: context({ 'Juan Crossitto': shared, Crossitto: shared }),
    })
    expect(groupsOf(result)).toEqual([['Juan Crossitto', 'Crossitto']])
  })

  it('never proposes a name that already is an alias or a canonical name', () => {
    const aliases = [
      { aliasKey: 'crossitto', canonical: 'Pedro Pérez' },
      { aliasKey: 'otro', canonical: 'J. Crossitto' },
    ]
    const names = [
      ['Juan Crossitto', 2] as [string, number],
      'Crossitto',
      'J. Crossitto',
      'Juan Crositto',
    ]
    expect(groupsOf(matcher(names, { aliases }))).toEqual([['Juan Crossitto', 'Juan Crositto']])
  })

  it('applies the configured minimum', () => {
    const settings = { ...DEFAULT_MATCH_SETTINGS, minScore: 100 }
    expect(groupsOf(matcher(['Juan Crossitto', 'Crosito'], { settings }))).toEqual([])
  })

  it('never proposes contradictory names, however low the minimum', () => {
    const settings = { ...DEFAULT_MATCH_SETTINGS, minScore: 0 }
    expect(groupsOf(matcher(['Juan Crossitto', 'Pedro Crossitto'], { settings }))).toEqual([])
  })

  it('stays usable with thousands of names', () => {
    let seed = 7
    const next = (limit: number) => {
      seed = (seed * 48271) % 2147483647
      return seed % limit
    }
    const word = (syllables: number) =>
      Array.from({ length: syllables }, () => 'bcdfglmnprst'[next(12)]! + 'aeiou'[next(5)]!).join(
        ''
      )
    const given = Array.from({ length: 60 }, () => word(3))
    const surnames = Array.from({ length: 800 }, () => word(2 + next(3)))
    const names = Array.from({ length: 5000 }, () => `${given[next(60)]} ${surnames[next(800)]}`)
    const start = performance.now()
    matcher(names)
    // Usually well under a second; comparing every pair would take minutes.
    expect(performance.now() - start).toBeLessThan(10_000)
  }, 20_000)
})

describe('candidates from the catalogue', () => {
  it('compares titled and joined spellings', () => {
    const authorities = catalogue('Juan Mac Donald')
    expect(groupsOf(matcher(['Cap. Mac Donald', 'Juan MacDonald'], { authorities }))).toEqual([
      ['Juan Mac Donald', 'Cap. Mac Donald', 'Juan MacDonald'],
    ])
  })

  it('matches a name the archive does not have with its misspelled mentions', () => {
    const result = matcher([['Crosito', 3], ['Juan Crositto', 2], 'Ana Gómez'], {
      authorities: catalogue('Juan Crossitto'),
    })
    expect(result.groups).toEqual([
      {
        canonical: 'Juan Crossitto',
        mentions: 0,
        variants: ['Crosito', 'Juan Crositto'],
        totalMentions: 5,
      },
    ])
  })

  it('prefers the catalogue as canonical over a fuller archive name', () => {
    const authorities = catalogue('Roberto Crossitto')
    expect(groupsOf(matcher([['Roberto H. Crossitto', 9]], { authorities }))).toEqual([
      ['Roberto Crossitto', 'Roberto H. Crossitto'],
    ])
  })

  it('shows a name that fits two people once, naming the other one', () => {
    const authorities = catalogue('Juan Crossitto', 'Pedro Crossitto')
    const result = matcher(['Crossitto'], { authorities })
    expect(groupsOf(result)).toEqual([['Juan Crossitto', 'Crossitto']])
    expect(result.rivals('Crossitto', 'Juan Crossitto')).toEqual(['Pedro Crossitto'])

    // Rejecting one association leaves the other, now unambiguous.
    const next = matcher(['Crossitto'], {
      authorities: excludePair(authorities, 'Juan Crossitto', 'Crossitto'),
    })
    expect(groupsOf(next)).toEqual([['Pedro Crossitto', 'Crossitto']])
    expect(next.rivals('Crossitto', 'Pedro Crossitto')).toEqual([])
  })

  it('surfaces homonyms on either side', () => {
    const authorities = catalogue(active('Juan Crossitto', 1850), active('JUAN CROSSITTO', 2002))
    const result = matcher(['Crossitto'], { authorities })
    expect(groupsOf(result)).toEqual([['Juan Crossitto', 'Crossitto']])
    expect(result.homonyms('juan  crossitto').map(({ id }) => id)).toEqual(['id0', 'id1'])
    expect(result.homonyms('Crossitto')).toEqual([])
  })
})

describe('names with leftover table markup', () => {
  const contaminated = [
    'LE.5.321.348</td></tr><tr><td>Juan Crositto',
    'Organizacion</td><td></td></tr><tr><td>Juan Crositto',
    'Juan Crositto</td><td>29</td><td>4</td><td>54</td><td',
    'Juan Crositto<td',
    'Juan Crositto</t',
    'Juan Crositto</',
    'td>Juan Crositto',
    '/tr>Juan Crositto',
    'd>Juan Crositto',
    'colspan="2">Juan Crositto',
    '<TD>Juan Crositto',
    '<td class="x" colspan="2">Juan Crositto',
    '<col/>Juan Crositto',
    '&lt;td&gt;Juan Crositto',
    'lt;td&gt;Juan Crositto',
    'Juan Crositto&lt;/td',
    '&#60;td&#62;Juan Crositto',
    '&#x3C;td&#x3E;Juan Crositto',
    '&amp;lt;TD&amp;gt;Juan Crositto',
    '&amp;amp;lt;td&amp;amp;gt;Juan Crositto',
  ]

  it.each(contaminated)('never proposes %s as a variant or a rival', (name) => {
    const names: [string, number][] = [
      ['Juan Crossitto', 2],
      ['J. Crossitto', 1],
      [name, 9],
    ]
    const result = matcher(names)
    expect(result.groups).toEqual([
      { canonical: 'Juan Crossitto', mentions: 2, variants: ['J. Crossitto'], totalMentions: 3 },
    ])
    expect(result.rivals('J. Crossitto', 'Juan Crossitto')).toEqual([])
    // Only left out of the proposals: the archive still has it, untouched.
    expect(result.mentionsOf(name)).toBe(9)
    expect(names[2]).toEqual([name, 9])
  })

  it.each(contaminated)('never proposes %s as a canonical name', (name) => {
    expect(groupsOf(matcher([name, 'J. Crositto', 'Crositto']))).toEqual([])
    const authorities = catalogue(name)
    expect(groupsOf(matcher(['J. Crositto', 'Crositto'], { authorities }))).toEqual([])
    expect(authorities.authorities.map((authority) => authority.name)).toEqual([name])
  })

  it.each([
    'Juan Th. Crositto',
    'Juan Crositto <Col. Pérez>',
    'Juan <Tito> Crositto',
    'Juan Crositto & Table',
    'Juan Crositto &amp; Cía.',
    'Td Crositto',
  ])('keeps comparing %s', (name) => {
    expect(groupsOf(matcher([name], { authorities: catalogue(`${name}s`) }))).toEqual([
      [`${name}s`, name],
    ])
  })
})

describe('trusted years', () => {
  it('vetoes a pair whose two catalogued periods are incompatible', () => {
    const authorities = catalogue(active('Juan Crossitto', 1850), active('J. Crossitto', 2002))
    const result = matcher(['Juan Crossitto', 'J. Crossitto'], { authorities })
    expect(groupsOf(result)).toEqual([])
    expect(result.rate('J. Crossitto', 'Juan Crossitto')).toMatchObject({
      score: 0,
      veto: { reason: 'chronology', gapYears: 152 },
    })
  })

  it('uses close periods on both sides as evidence', () => {
    const near = catalogue(active('Juan Crossitto', 1850), active('J. Crossitto', 1852))
    const result = matcher(['J. Crossitto'], { authorities: near })
    expect(groupsOf(result)).toEqual([['Juan Crossitto', 'J. Crossitto']])
    const time = result
      .rate('J. Crossitto', 'Juan Crossitto')
      .factors.find(({ factor }) => factor === 'time')
    expect(time?.contribution).toBeGreaterThan(0)
  })

  it('compares with the homonym that fits, and vetoes only when none does', () => {
    const authorities = catalogue(
      active('Juan Crossitto', 1850),
      active('Juan Crossitto', 1990),
      active('J. Crossitto', 1991),
      active('Crossitto', 1700)
    )
    const result = matcher([], { authorities })
    expect(result.rate('J. Crossitto', 'Juan Crossitto').veto).toBeNull()
    expect(result.rate('Crossitto', 'Juan Crossitto').veto).not.toBeNull()
  })
})

describe('catalogued relations and places', () => {
  const factor = (result: ReturnType<typeof matcher>, name: string) =>
    result.rate('Crossitto', 'Juan Crossitto').factors.find((item) => item.factor === name)?.value

  it('compares catalogued relations with the people the archive relates', () => {
    const archive = context({
      Crossitto: {
        relations: [JSON.stringify(['subject', 'casado con', 'ana gómez'])],
        places: ['rosario'],
      },
    })
    const authorities = catalogue({
      name: 'Juan Crossitto',
      relations: ['Anita'],
      places: ['Rosario'],
    })
    const aliases = [{ aliasKey: 'anita', canonical: 'Ana Gómez' }]
    const result = matcher(['Crossitto'], { authorities, aliases, context: archive })
    expect(factor(result, 'relations')).toBeGreaterThan(0)
    expect(factor(result, 'places')).toBeGreaterThan(0)
  })

  it('keeps the kind of relation when both sides come from the archive', () => {
    const relation = (predicate: string) => [JSON.stringify(['subject', predicate, 'ana gómez'])]
    const result = matcher(['Crossitto', 'Juan Crossitto'], {
      context: context({
        Crossitto: { relations: relation('casado con') },
        'Juan Crossitto': { relations: relation('denuncia a') },
      }),
    })
    expect(factor(result, 'relations')).toBeLessThanOrEqual(0)
  })
})

describe('exclusions', () => {
  const names: [string, number][] = [
    ['Roberto H. Crocitto', 5],
    ['Roberto Crocitto', 4],
    ['Crocitto', 1],
  ]

  it('drops the association, not the name, and restores it', () => {
    const authorities = excludePair(catalogue(), 'crocitto', 'Roberto H. Crocitto')
    const result = matcher(names, { authorities })
    expect(result.isExcluded('Roberto H. Crocitto', 'CROCITTO')).toBe(true)
    expect(groupsOf(result)).toEqual([['Roberto H. Crocitto', 'Roberto Crocitto']])

    const restored = restorePair(authorities, 'Roberto H. Crocitto', 'Crocitto')
    expect(groupsOf(matcher(names, { authorities: restored }))).toEqual([
      ['Roberto H. Crocitto', 'Crocitto', 'Roberto Crocitto'],
    ])
    // The same name still matches somebody else.
    const other = { ...authorities, authorities: catalogue('Ana Crocitto').authorities }
    expect(groupsOf(matcher(['Crocitto'], { authorities: other }))).toEqual([
      ['Ana Crocitto', 'Crocitto'],
    ])
  })

  it('an excluded group does not return under another canonical', () => {
    const { state } = excludeGroup(
      catalogue(),
      names.map(([name]) => name)
    )
    expect(groupsOf(matcher(names, { authorities: state }))).toEqual([])
  })

  it('treats spellings that only differ in Unicode form as one name', () => {
    const decomposed = 'Néstor Ramírez'.normalize('NFD')
    const result = matcher([decomposed, 'Néstor Ramírez', 'N. Ramírez'])
    expect(groupsOf(result)).toEqual([['Néstor Ramírez', 'N. Ramírez']])
  })
})

describe('variants of one canonical that cannot be one person', () => {
  it('tells proven conflicts from names that only disagree', () => {
    const authorities = excludePair(
      catalogue(active('Juan Crossitto', 1850), active('J. Crossitto', 2002)),
      'Crossitto',
      'Cap. Crossitto'
    )
    const { conflict } = matcher([], { authorities })
    expect(conflict('J. Crossitto', 'Juan Crossitto')).toBe('blocked')
    expect(conflict('Cap. Crossitto', 'Crossitto')).toBe('blocked')
    expect(conflict('Pedro Crossitto', 'Juan Crossitto')).toBe('different')
    expect(conflict('Sr. Crossitto', 'Sra. Crossitto')).toBe('different')
    expect(conflict('Crossitto, Pedro', 'Juan Crossitto')).toBe('different')
    // Two misspellings may be further from each other than from the right name.
    expect(conflict('Juan Croscito', 'Juan Krossittto')).toBeNull()
    expect(conflict('Crossitto', 'Juan Crossitto')).toBeNull()
  })
})

describe('work per name', () => {
  it('reads the evidence of a name once, however many names it is compared with', () => {
    const givens = 'Ana Bruno Carla Diego Elena Fabio Gloria Hugo Irene Jorge'.split(' ')
    // The bare surname is compared with everyone.
    const names = [...givens.map((given) => `${given} Crossitto`), 'Crossitto']
    const evidence = Object.fromEntries(names.map((name) => [name, { places: [`en ${name}`] }]))
    for (const authorities of [
      emptyAuthorityState(),
      catalogue({ name: 'Ana Crossitto', relations: ['CGT'] }),
    ]) {
      vi.mocked(foldText).mockClear()
      const { rate } = matcher(names, { authorities, context: context(evidence) })
      for (const name of names) expect(rate('Crossitto', name).coverage).toBeGreaterThan(0.6)
      const folded = vi.mocked(foldText).mock.calls.map(([text]) => text)
      expect(folded.filter((text) => text.startsWith('en ')).sort()).toEqual(
        names.map((name) => `en ${name}`).sort()
      )
    }
  })

  it('forgives two typos wherever they fall, in either name', () => {
    const surname = 'Crossitto'
    for (let i = 1; i < surname.length; i++) {
      for (let j = i + 1; j < surname.length; j++) {
        const typed = `Juan ${surname.slice(0, i)}${surname.slice(i + 1, j)}${surname.slice(j + 1)}`
        const [group] = matcher([`Juan Carlos ${surname}`, typed]).groups
        expect(group?.variants, typed).toEqual([typed])
      }
    }
  })
})
