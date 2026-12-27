import { describe, expect, it } from 'vitest'
import {
  acronymPairs,
  scoreAcronymPairs,
  type AcronymInput,
  type OrganizationEvidence,
} from './entity-acronym'
import {
  addAuthority,
  emptyAuthorityState,
  excludeGroup,
  excludePair,
  type AuthorityActivity,
  type AuthorityState,
} from './entity-authorities'

const CGT = 'Confederación General del Trabajo'
const TOBACCO = 'Compañía General de Tabacos'

function input(
  names: readonly string[],
  aliases: AcronymInput['aliases'] = [],
  state: AuthorityState = emptyAuthorityState()
): AcronymInput {
  return { values: names.map((value) => ({ value, mentions: 1 })), aliases, state }
}

/** Every pair scored as if all of them had this evidence. */
function candidates(
  source: AcronymInput,
  evidence: OrganizationEvidence = { documents: 1, neighbors: 0 }
) {
  const pairs = acronymPairs(source)
  return scoreAcronymPairs(pairs, new Map(pairs.map(({ key }) => [key, evidence])))
}

const matches = (acronym: string, expansion: string) =>
  acronymPairs(input([acronym, expansion])).length === 1

describe('reading initials', () => {
  it.each([
    ['CGT', CGT],
    ['UNAM', 'Universidad Nacional Autónoma de México'],
    ['ILO', 'International Labour Organization'],
    ['TUC', 'The Trades Union of the Congress'],
    ['CUT', 'Central Única dos Trabalhadores'],
    ['OUA', "Organisation de l'Unité Africaine"],
    ['CGT', 'Confédération générale du travail'],
    ['OEA', 'Organização dos Estados Americanos'],
    ['FCE', 'Fondo de Cultura Económica'],
  ])('%s are the initials of %s, whatever joins its words', (acronym, expansion) => {
    expect(matches(acronym, expansion)).toBe(true)
  })

  it.each([
    'CGT',
    'CGT.',
    'C.G.T',
    'C.G.T.',
    'C. G. T',
    'C. G.T.',
    'C G T',
    'c.g.t.',
    'CG.T',
    'cgt',
  ])('reads «%s» as an acronym', (acronym) => expect(matches(acronym, CGT)).toBe(true))

  it.each([
    ['SAL', 'Sociedad Argentina de Letras'],
    ['LOS', 'Liga Obrera Socialista'],
    ['Paz', 'Partido Agrario Zonal'],
    ['uia', 'Unión Industrial Argentina'],
    ['a b c', 'Asociación Bancaria Central'],
  ])('does not take the common word or plain text «%s» for an acronym', (word, expansion) => {
    expect(matches(word, expansion)).toBe(false)
  })

  it('takes a common word that is written with periods', () => {
    expect(matches('S.A.L.', 'Sociedad Argentina de Letras')).toBe(true)
  })

  it('knows an acronym by any of its spellings, and shows the one in capitals', () => {
    const [found] = candidates(input(['Uia', 'UIA', 'Unión Industrial Argentina']))
    expect(found).toMatchObject({ canonical: 'Unión Industrial Argentina', variants: ['UIA'] })
  })

  it.each([
    ['CGT', 'Confederación General del Trabajo Regional Córdoba'],
    ['CGT', 'Regional Córdoba de la Confederación General del Trabajo'],
    ['CGT Regional Córdoba', CGT],
    ['C.G.T. Regional Mar del Plata', CGT],
    ['CGT', 'Confederación General Económica'],
    ['CGT', 'Conf. Gral. del Trabajo'],
    ['CA', 'CGT Azopardo'],
    ['CGT', 'Confederación <td>General del Trabajo'],
    ['T', 'Trabajo'],
  ])('does not join «%s» with «%s»', (acronym, expansion) => {
    expect(matches(acronym, expansion)).toBe(false)
  })

  it('joins a regional body only with its own whole initials', () => {
    const regional = 'Confederación General del Trabajo Regional Córdoba'
    const found = acronymPairs(input(['CGT', 'CGTRC', CGT, regional]))
    expect(found.map(({ acronym, expansion }) => [acronym, expansion]).sort()).toEqual([
      ['CGT', CGT],
      ['CGTRC', regional],
    ])
  })
})

describe('candidates', () => {
  it('gathers every spelling of the acronym and of the full name', () => {
    const found = candidates({
      ...input([]),
      values: [
        { value: 'CGT', mentions: 9 },
        { value: 'C.G.T', mentions: 3 },
        { value: 'C. G. T.', mentions: 2 },
        { value: CGT, mentions: 5 },
        { value: 'CONFEDERACION GENERAL DEL TRABAJO', mentions: 1 },
      ],
    })
    expect(found).toHaveLength(1)
    expect(found[0]).toMatchObject({
      acronym: 'CGT',
      expansion: CGT,
      canonical: CGT,
      mentions: 5,
      variants: ['C. G. T.', 'C.G.T', 'CGT', 'CONFEDERACION GENERAL DEL TRABAJO'],
      totalMentions: 20,
      ambiguous: false,
      competing: [],
      bothReferences: false,
    })
  })

  it('proposes nothing without a shared document or related entity', () => {
    const pairs = acronymPairs(input(['CGT', CGT]))
    expect(scoreAcronymPairs(pairs, new Map())).toEqual([])
    expect(candidates(input(['CGT', CGT]), { documents: 0, neighbors: 0 })).toEqual([])
    expect(candidates(input(['CGT', CGT]), { documents: 0, neighbors: 1 })).toHaveLength(1)
  })

  it('explains a score that is the sum of its parts and never passes 100', () => {
    const [weak] = candidates(input(['CGT', CGT]), { documents: 1, neighbors: 0 })
    expect(weak!.explanations).toEqual([
      { factor: 'initials', points: 30, max: 40, count: 3 },
      { factor: 'documents', points: 15, max: 30, count: 1 },
      { factor: 'relations', points: 0, max: 20, count: 0 },
      { factor: 'chronology', points: 0, max: 10, count: null },
    ])
    expect(weak!.score).toBe(45)

    const [strong] = candidates(input(['UNAM', 'Universidad Nacional Autónoma de México']), {
      documents: 5000,
      neighbors: 5000,
    })
    expect(strong!.score).toBe(90)
  })

  it('offers competing full names apart, flagged and with fewer points', () => {
    const found = candidates(input(['CGT', CGT, TOBACCO]))
    expect(found.map(({ canonical, competing }) => [canonical, competing])).toEqual([
      [TOBACCO, [CGT]],
      [CGT, [TOBACCO]],
    ])
    for (const { ambiguous, explanations, score } of found) {
      expect(ambiguous).toBe(true)
      expect(explanations.at(-1)).toEqual({ factor: 'competition', points: -15, max: 0, count: 1 })
      expect(score).toBe(30)
    }
    expect(new Set(found.map(({ key }) => key)).size).toBe(2)
  })

  it('does not call it ambiguous when the other full name has no evidence', () => {
    const pairs = acronymPairs(input(['CGT', CGT, TOBACCO]))
    const { key } = pairs.find(({ expansion }) => expansion === CGT)!
    const found = scoreAcronymPairs(pairs, new Map([[key, { documents: 2, neighbors: 0 }]]))
    expect(found).toMatchObject([{ canonical: CGT, ambiguous: false }])
  })

  it('keeps its key when spellings, mentions or the canonical name change', () => {
    const [before] = candidates(input(['CGT', CGT]))
    const [after] = candidates(
      input(
        ['C.G.T.', 'CONFEDERACION GENERAL DEL TRABAJO', 'CGT', CGT],
        [{ alias: 'C.G.T', canonical: 'CGT' }]
      )
    )
    const { key } = before!
    expect(after).toMatchObject({ canonical: 'CGT', key })
  })
})

describe('what the owner already decided', () => {
  it('does not suggest an accepted pair again, in either direction', () => {
    expect(acronymPairs(input(['CGT', CGT], [{ alias: 'CGT', canonical: CGT }]))).toEqual([])
    expect(acronymPairs(input(['CGT', CGT], [{ alias: CGT, canonical: 'CGT' }]))).toEqual([])
  })

  it('still offers a new spelling of an accepted acronym', () => {
    const [found] = candidates(input(['CGT', 'C.G.T', CGT], [{ alias: 'CGT', canonical: CGT }]))
    expect(found).toMatchObject({ canonical: CGT, variants: ['C.G.T'], ambiguous: false })
  })

  it('leads to the acronym when it is already a canonical name, so no chain is made', () => {
    const [found] = candidates(input(['CGT', 'C.G.T', CGT], [{ alias: 'C.G.T', canonical: 'CGT' }]))
    expect(found).toMatchObject({ canonical: 'CGT', variants: [CGT] })
  })

  it('leads to the name the full name is already an alias of', () => {
    const central = 'CGT de la República Argentina'
    const [found] = candidates(input(['CGT', CGT, central], [{ alias: CGT, canonical: central }]))
    expect(found).toMatchObject({ canonical: central, variants: ['CGT'] })
  })

  it('makes one proposal of two full names that are already one organization', () => {
    const old = 'Central General de Trabajadores'
    const outside = 'La Central Obrera'
    for (const canonical of [CGT, outside]) {
      const aliases = [CGT, old]
        .filter((name) => name !== canonical)
        .map((alias) => ({ alias, canonical }))
      expect(candidates(input(['CGT', CGT, old, outside], aliases))).toMatchObject([
        { canonical, variants: ['CGT'], ambiguous: false },
      ])
    }
  })

  it('leaves two canonical names apart', () => {
    const aliases = [
      { alias: 'C.G.T', canonical: 'CGT' },
      { alias: 'Confed. del Trabajo', canonical: CGT },
    ]
    expect(acronymPairs(input(['CGT', 'C.G.T', 'C. G. T.', CGT], aliases))).toEqual([])
  })

  it('counts a canonical name the archive never mentions', () => {
    const aliases = [{ alias: 'La Central', canonical: 'C.G.T' }]
    const [found] = candidates(input(['La Central', CGT], aliases))
    expect(found).toMatchObject({ canonical: 'C.G.T', mentions: 0, variants: [CGT] })
  })

  it('takes no name from the aliases of other types of entity', () => {
    const aliases = [{ alias: 'Carlitos', canonical: 'Carlos Gómez Torres' }]
    expect(acronymPairs(input(['CGT'], aliases))).toEqual([])
  })

  it('warns and subtracts 15 points for a full name already merged into the acronym', () => {
    const found = candidates(input(['CGT', TOBACCO], [{ alias: CGT, canonical: 'CGT' }]))
    expect(found).toMatchObject([
      { canonical: 'CGT', variants: [TOBACCO], ambiguous: true, competing: [CGT], score: 30 },
    ])
    expect(found[0]!.explanations).toContainEqual({
      factor: 'competition',
      points: -15,
      max: 0,
      count: 1,
    })
  })

  it('flags an acronym that already stands for another full name', () => {
    const pairs = acronymPairs(input(['CGT', 'C.G.T', CGT], [{ alias: 'CGT', canonical: TOBACCO }]))
    const { key } = pairs.find(({ expansion }) => expansion === CGT)!
    // Only this one has evidence; the other was accepted by the owner.
    const found = scoreAcronymPairs(pairs, new Map([[key, { documents: 1, neighbors: 0 }]]))
    expect(found).toMatchObject([
      { canonical: CGT, variants: ['C.G.T'], ambiguous: true, competing: [TOBACCO] },
    ])
  })

  it('leaves out rejected names, also through an accepted alias', () => {
    const one = excludePair(emptyAuthorityState(), CGT, 'cgt')
    expect(candidates(input(['CGT', 'C.G.T', CGT], [], one))).toMatchObject([
      { canonical: CGT, variants: ['C.G.T'] },
    ])
    const all = excludeGroup(emptyAuthorityState(), ['CGT', 'C.G.T', CGT]).state
    expect(acronymPairs(input(['CGT', 'C.G.T', CGT], [], all))).toEqual([])

    const alias = { alias: 'Conf. del Trabajo', canonical: CGT }
    const through = excludePair(emptyAuthorityState(), 'Conf. del Trabajo', 'CGT')
    expect(acronymPairs(input(['CGT', CGT], [alias], through))).toEqual([])
  })

  it.each([
    ['the full name', [], CGT],
    ['the acronym', [{ alias: 'La Central', canonical: 'CGT' }], 'CGT'],
  ])('tells the short forms apart when %s is canonical, enough to discard it', (_, aliases, to) => {
    const upper = 'CONFEDERACION GENERAL DEL TRABAJO'
    const names = ['CGT', 'C.G.T', CGT, upper, 'La Central']
    const [found] = candidates(input(names, aliases))
    const { canonical, variants, shortForms } = found!
    expect(canonical).toBe(to)
    expect([...shortForms].sort()).toEqual(['C.G.T', 'CGT'])

    const fullForms = [canonical, ...variants].filter((name) => !shortForms.includes(name))
    expect(fullForms.sort()).toEqual([upper, CGT])
    const discarded = shortForms
      .flatMap((short) => fullForms.map((full) => [short, full] as const))
      .reduce((state, [short, full]) => excludePair(state, short, full), emptyAuthorityState())
    expect(acronymPairs(input(names, aliases, discarded))).toEqual([])
  })

  it('uses the reference name, even one the archive never mentions', () => {
    const own = addAuthority(emptyAuthorityState(), { name: 'CGT' })
    expect(candidates(input(['CGT', CGT], [], own))).toMatchObject([
      { canonical: 'CGT', variants: [CGT] },
    ])
    const absent = addAuthority(emptyAuthorityState(), { name: CGT })
    expect(candidates(input(['CGT'], [], absent))).toMatchObject([
      { canonical: CGT, mentions: 0, variants: ['CGT'] },
    ])
  })

  it('leaves homonymous reference names apart', () => {
    const homonyms = addAuthority(
      addAuthority(emptyAuthorityState(), { name: CGT }),
      { name: CGT },
      { allowHomonym: true }
    )
    expect(acronymPairs(input(['CGT', CGT], [], homonyms))).toEqual([])
  })
})

describe('chronology', () => {
  const references = (acronym?: AuthorityActivity, expansion?: AuthorityActivity) =>
    input(
      ['CGT', CGT],
      [],
      addAuthority(addAuthority(emptyAuthorityState(), { name: 'CGT', activity: acronym }), {
        name: CGT,
        activity: expansion,
      })
    )

  it('is unknown, never guessed, when a period is missing', () => {
    const one = addAuthority(emptyAuthorityState(), {
      name: CGT,
      activity: { from: 1930, to: 1955 },
    })
    const [found] = candidates(input(['CGT', CGT, 'CGT 1968', '1930'], [], one))
    expect(found!.explanations).toContainEqual({
      factor: 'chronology',
      points: 0,
      max: 10,
      count: null,
    })
  })

  it('joins two reference names only when their known periods meet, and says so', () => {
    const [found] = candidates(references({ from: 1955, to: 1970 }, { from: 1930, to: 1955 }))
    expect(found).toMatchObject({ canonical: CGT, bothReferences: true, score: 55 })
    expect(found!.explanations).toContainEqual({
      factor: 'chronology',
      points: 10,
      max: 10,
      count: 1,
    })
  })

  it('rules out periods that do not meet, and reference names without them', () => {
    const period = { from: 1930, to: 1955 }
    expect(acronymPairs(references({ from: 1956, to: 1970 }, period))).toEqual([])
    expect(acronymPairs(references(undefined, period))).toEqual([])
    expect(acronymPairs(references())).toEqual([])
  })
})

it('indexes 10,000 names instead of comparing every pair', () => {
  const letters = 'ABCDEFGHIJKLMNOPRSTUV'
  const names: string[] = []
  for (let i = 0; names.length < 10_000; i++) {
    const [a, b, c] = [i, Math.floor(i / 21), Math.floor(i / 441)].map((n) => letters[n % 21]!)
    names.push(`${a}anora ${b}enora de ${c}inora`)
    if (i < 4000) names.push(`${a}${b}${c}`)
  }
  const started = performance.now()
  const pairs = acronymPairs(input([...names, 'CGT', CGT]))
  const elapsed = performance.now() - started
  console.info(`[acronymPairs] ${names.length} names, ${pairs.length} pairs, ${elapsed | 0} ms`)

  expect(pairs.some(({ expansion }) => expansion === CGT)).toBe(true)
  expect(pairs.length).toBeGreaterThan(1000)
  // One acronym at most per full name, so pairs never outgrow the names.
  expect(pairs.length).toBeLessThanOrEqual(names.length)
  expect(elapsed).toBeLessThan(5000)
})
