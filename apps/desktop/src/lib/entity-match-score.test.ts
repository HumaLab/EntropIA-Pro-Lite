import { describe, expect, it } from 'vitest'
import {
  DEFAULT_MATCH_SETTINGS,
  isMatchSettings,
  scoreMatch,
  type MatchProfile,
  type MatchSettings,
} from './entity-match-score'

const names = (a: string, b: string) => scoreMatch({ name: a }, { name: b })

function factorOf(result: ReturnType<typeof scoreMatch>, name: string) {
  return result.factors.find(({ factor }) => factor === name)!
}

describe('name similarity', () => {
  it.each([
    ['Crossitto', 'Crosito'],
    ['Crossitto', 'Crossito'],
    ['Crossitto', 'Corssitto'],
    ['Juan Crossitto', 'Juan Crosito'],
    ['Juan Crossitto', 'Crossitto'],
    ['Juan Crossitto', 'Crosito'],
    ['Juan Crossitto', 'J. Crosito'],
    ['Juan Cruz', 'Crus'],
    ['Juan Crossitto', 'Cap. Crossitto'],
    ['Juan Crossitto', 'Sr. J. Crossitto'],
    ['Juan Crossitto', 'CROSSITTO, Juan'],
    ['Juan Pérez García', 'Juan Pérez'],
    ['Juan Pérez García', 'J. Perez-Garcia'],
    ['Juan Carlos Pérez', 'Carlos Pérez'],
    ['Juan Carlos Pérez', 'J. C. Pérez'],
    ['Esteban Ruiz', 'E. Ruiz'],
    ['María de la Cruz', 'María Cruz'],
    ['Luis Mac Donald', 'Luis MacDonald'],
  ])('suggests the isolated variants %s / %s', (a, b) => {
    const result = names(a, b)
    expect(result.contradictory).toBe(false)
    expect(result.score).toBeGreaterThanOrEqual(DEFAULT_MATCH_SETTINGS.minScore)
    expect(result.suggested).toBe(true)
  })

  it.each([
    ['Carmela Cuevas', 'Juan Cuevas'],
    ['C. Cuevas', 'Juan Cuevas'],
    ['Juan Carlos Pérez', 'Juan Alberto Pérez'],
    ['Juan Pérez García', 'Juan Pérez López'],
    ['Juan Pérez', 'Juan García'],
    ['Mario Rossi', 'Maria Rossi'],
    ['Luis Rossi', 'Luisa Rossi'],
    ['Sr. Rossi', 'Sra. Rossi'],
  ])('penalizes the contradictory names %s / %s even with full context', (a, b) => {
    const context = {
      documents: ['d1'],
      relations: ['Ana'],
      places: ['Rosario'],
      activity: { from: 1900, to: 1910 },
    }
    const result = scoreMatch({ name: a, ...context }, { name: b, ...context })
    expect(result.contradictory).toBe(true)
    expect(result.suggested).toBe(false)
    expect(result.score).toBeCloseTo(names(a, b).score)
    expect(factorOf(result, 'documents').contribution).toBe(0)
  })

  it.each([
    ['Juan', 'Juan Crossitto'],
    ['J. C.', 'Juan Crossitto'],
    ['Juan C.', 'Juan Crossitto'],
    ['Crossitto', 'García'],
    ['Martín', 'Martínez'],
    ['', 'Crossitto'],
    ['', ''],
  ])('does not suggest %j / %j on the name alone', (a, b) => {
    expect(names(a, b).suggested).toBe(false)
  })

  it('ranks exact over typo over bare surname, ignoring case and accents', () => {
    const exact = names('Néstor Ramírez', 'NESTOR RAMIREZ').score
    const typo = names('Néstor Ramírez', 'Néstor Ramires').score
    const bare = names('Néstor Ramírez', 'Ramírez').score
    expect(exact).toBeCloseTo(60)
    expect(typo).toBeLessThan(exact)
    expect(bare).toBeLessThan(typo)
  })
})

describe('context', () => {
  const a: MatchProfile = { name: 'Juan Crossitto' }
  const b: MatchProfile = { name: 'J. Crosito' }
  const base = scoreMatch(a, b).score

  it('treats missing evidence as neutral and reports it as uncovered', () => {
    const result = scoreMatch({ ...a, relations: ['Ana'], documents: [] }, { ...b, places: [' '] })
    expect(result.score).toBe(base)
    expect(result.coverage).toBeCloseTo(0.6)
    expect(result.factors.map(({ factor, value }) => [factor, value === null])).toEqual([
      ['name', false],
      ['relations', true],
      ['time', true],
      ['places', true],
      ['documents', true],
    ])
  })

  it.each(['relations', 'places', 'documents'] as const)('shared %s raise the score', (name) => {
    const result = scoreMatch({ ...a, [name]: ['x', 'y'] }, { ...b, [name]: ['x', 'z'] })
    expect(result.score).toBeGreaterThan(base)
    expect(factorOf(result, name).contribution).toBeGreaterThan(0)
  })

  it.each(['relations', 'places'] as const)('disjoint %s lower the score', (name) => {
    const result = scoreMatch({ ...a, [name]: ['x'] }, { ...b, [name]: ['z'] })
    expect(result.score).toBeLessThan(base)
    expect(factorOf(result, name).contribution).toBeLessThan(0)
  })

  it('does not hold separate documents against a pair', () => {
    const result = scoreMatch({ ...a, documents: ['x'] }, { ...b, documents: ['z'] })
    expect(result.score).toBe(base)
    expect(factorOf(result, 'documents').value).toBe(0)
  })

  it('compares relations and places without case or accents, document ids exactly', () => {
    const result = scoreMatch(
      { ...a, relations: ['ANA RÍOS'], places: ['Córdoba'], documents: ['aB'] },
      { ...b, relations: ['Ana Rios'], places: ['cordoba '], documents: ['Ab'] }
    )
    expect(factorOf(result, 'relations').value).toBe(1)
    expect(factorOf(result, 'places').value).toBe(1)
    expect(factorOf(result, 'documents').value).toBe(0)
  })

  it('adds 100 × weight / total weight × value for each known factor', () => {
    // «J.» 0.8 and «Crossitto» 1 average 0.9, so the name gives 54 of its 60.
    const left = { name: 'Juan Crossitto', relations: ['x', 'y'], documents: ['d'] }
    const right = { name: 'J. Crossitto', relations: ['x', 'z'], documents: ['d'] }
    const result = scoreMatch(left, right)
    expect(factorOf(result, 'name').contribution).toBeCloseTo(54)
    expect(factorOf(result, 'relations').contribution).toBeCloseTo(9)
    expect(factorOf(result, 'documents').contribution).toBeCloseTo(4)
    expect(factorOf(result, 'time').contribution).toBe(0)
    expect(factorOf(result, 'places').contribution).toBe(0)
    expect(result.score).toBeCloseTo(67)
  })

  it('gives the same contextual gain whatever the name score', () => {
    const gain = (name: string) =>
      scoreMatch({ ...a, relations: ['x'] }, { name, relations: ['x'] }).score -
      scoreMatch(a, { name }).score
    expect(gain('Juan Crossitto')).toBeCloseTo(18)
    expect(gain('Crosito')).toBeCloseTo(18)
  })

  it('reaches 100 only with every factor at its best', () => {
    const full = {
      ...a,
      relations: ['x'],
      places: ['p'],
      documents: ['d'],
      activity: { from: 1900, to: 1910 },
    }
    expect(scoreMatch(full, full).score).toBeCloseTo(100)
    expect(scoreMatch(full, full).coverage).toBe(1)
  })

  it('never goes below zero, nor lets context stand in for a missing name', () => {
    const far = { relations: ['x', 'y', 'z'], places: ['p', 'q', 'r'] }
    const other = { relations: ['1', '2', '3'], places: ['4', '5', '6'] }
    expect(scoreMatch({ name: 'Juan', ...far }, { name: 'Juan Rossi', ...other }).score).toBe(0)
    expect(scoreMatch({ name: '', ...far }, { name: 'Rossi', ...far }).score).toBe(0)
  })

  it('explains the score: contributions add up, order does not matter', () => {
    const left = { ...a, relations: ['x'], places: ['p'], activity: { from: 1900, to: 1905 } }
    const right = { ...b, relations: ['x'], places: ['q'], activity: { from: 1910, to: 1912 } }
    const result = scoreMatch(left, right)
    const sum = result.factors.reduce((total, { contribution }) => total + contribution, 0)
    expect(sum).toBeCloseTo(result.score)
    expect(result.coverage).toBeCloseTo(0.96)
    expect(scoreMatch(right, left)).toEqual(result)
  })
})

describe('chronology', () => {
  const at = (from: number, to = from): MatchProfile => ({
    name: 'Juan Crossitto',
    documents: ['d'],
    activity: { from, to },
  })

  it('vetoes 1850 against 2002 with a final score of zero', () => {
    const result = scoreMatch(at(1850), at(2002))
    expect(result.score).toBe(0)
    expect(result.suggested).toBe(false)
    expect(result.veto).toEqual({ reason: 'chronology', gapYears: 152 })
    expect(result.factors.map(({ contribution }) => contribution)).toEqual([0, 0, 0, 0, 0])
    expect(factorOf(result, 'name').value).toBe(1)
  })

  it('measures the shortest distance between intervals and vetoes only beyond the limit', () => {
    const limit = DEFAULT_MATCH_SETTINGS.maxActivityGapYears
    expect(scoreMatch(at(1800, 1850), at(1850 + limit, 2002)).veto).toBeNull()
    expect(scoreMatch(at(1800, 1850), at(1851 + limit, 2002)).veto).not.toBeNull()
    expect(factorOf(scoreMatch(at(1800, 1900), at(1850, 2002)), 'time').value).toBe(1)
  })

  it('uses the configured limit, even when time has no weight', () => {
    const settings: MatchSettings = {
      ...DEFAULT_MATCH_SETTINGS,
      weights: { ...DEFAULT_MATCH_SETTINGS.weights, time: 0 },
      maxActivityGapYears: 0,
    }
    expect(scoreMatch(at(1900), at(1900), settings).veto).toBeNull()
    expect(scoreMatch(at(1900), at(1901), settings).score).toBe(0)
  })

  it('rewards proximity and counts a distant, still possible gap against the pair', () => {
    const short = { ...at(1900), name: 'J. Crosito' }
    expect(factorOf(scoreMatch(short, at(1905)), 'time').contribution).toBeGreaterThan(0)
    expect(factorOf(scoreMatch(short, at(1955)), 'time').contribution).toBeLessThan(0)
  })

  it.each([undefined, { from: NaN, to: 1850 }, { from: 1860, to: 1850 }])(
    'keeps unknown or invalid activity neutral: %j',
    (activity) => {
      const result = scoreMatch({ name: 'Crossitto', activity }, at(2002))
      expect(result.veto).toBeNull()
      expect(factorOf(result, 'time').value).toBeNull()
    }
  )
})

describe('settings', () => {
  const { weights } = DEFAULT_MATCH_SETTINGS

  it('starts from the agreed weights', () => {
    expect(weights).toEqual({ name: 60, relations: 18, time: 10, places: 8, documents: 4 })
    expect(isMatchSettings(DEFAULT_MATCH_SETTINGS)).toBe(true)
    expect(isMatchSettings(JSON.parse(JSON.stringify(DEFAULT_MATCH_SETTINGS)))).toBe(true)
  })

  it.each([
    null,
    'x',
    {},
    { ...DEFAULT_MATCH_SETTINGS, weights: null },
    { ...DEFAULT_MATCH_SETTINGS, weights: { name: 60 } },
    { ...DEFAULT_MATCH_SETTINGS, weights: { ...weights, name: 0 } },
    { ...DEFAULT_MATCH_SETTINGS, weights: { ...weights, time: -1 } },
    { ...DEFAULT_MATCH_SETTINGS, weights: { ...weights, time: 101 } },
    { ...DEFAULT_MATCH_SETTINGS, weights: { ...weights, time: '10' } },
    { ...DEFAULT_MATCH_SETTINGS, minScore: 101 },
    { ...DEFAULT_MATCH_SETTINGS, minScore: NaN },
    { ...DEFAULT_MATCH_SETTINGS, maxActivityGapYears: -1 },
    { ...DEFAULT_MATCH_SETTINGS, maxActivityGapYears: Infinity },
  ])('rejects invalid settings %#', (value) => {
    expect(isMatchSettings(value)).toBe(false)
    expect(() =>
      scoreMatch({ name: 'a' }, { name: 'a' }, value as unknown as MatchSettings)
    ).toThrow(RangeError)
  })

  it('normalizes the weights by their total', () => {
    const settings: MatchSettings = {
      ...DEFAULT_MATCH_SETTINGS,
      weights: { name: 30, relations: 10, time: 0, places: 0, documents: 0 },
    }
    const pair = { name: 'Crossitto', relations: ['x'] }
    const result = scoreMatch(pair, pair, settings)
    expect(factorOf(result, 'name').contribution).toBeCloseTo(75)
    expect(factorOf(result, 'relations').contribution).toBeCloseTo(25)
  })

  it('never suggests a contradictory name, whatever the weights', () => {
    const settings: MatchSettings = {
      ...DEFAULT_MATCH_SETTINGS,
      weights: { name: 100, relations: 0, time: 0, places: 0, documents: 0 },
    }
    const result = scoreMatch({ name: 'Sr. Rossi' }, { name: 'Sra. Rossi' }, settings)
    expect(result.score).toBeCloseTo(35)
    expect(result.suggested).toBe(false)
  })

  it('applies custom weights and threshold', () => {
    const a = { name: 'Juan Crossitto', documents: ['d'] }
    const b = { name: 'Crossitto', documents: ['d'] }
    const heavier = { ...DEFAULT_MATCH_SETTINGS, weights: { ...weights, documents: 40 } }
    expect(scoreMatch(a, b, heavier).score).toBeGreaterThan(scoreMatch(a, b).score)
    expect(scoreMatch(a, b, { ...DEFAULT_MATCH_SETTINGS, minScore: 99 }).suggested).toBe(false)
  })

  it('never suggests a zero score, even with a zero threshold', () => {
    const settings = { ...DEFAULT_MATCH_SETTINGS, minScore: 0 }
    expect(scoreMatch({ name: 'Crossitto' }, { name: 'García' }, settings).suggested).toBe(false)
  })
})
