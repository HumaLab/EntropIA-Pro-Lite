/**
 * Explainable score for "could these two names be the same person?" (T2 of
 * `odd/tasks/entity-disambiguation.md`, S4–S7). Pure and local: it only rates a
 * pair, and the owner still approves every association.
 *
 * The score is a weighted sum: each factor gives its value times its share of
 * the total weight, so a name similarity of 0.80 with weight 60 of 100 gives 48
 * points. Contrary context subtracts and missing evidence gives nothing. A pair
 * known only by name can therefore reach 60 at most by default, and `coverage`
 * tells that apart from a poor match.
 */

import { stripHonorific } from './entity-alias-suggestions'
import { foldText } from './text-fold'

export interface MatchProfile {
  name: string
  /** Ids of the documents that mention the name; compared exactly. */
  documents?: string[]
  /** Related entities of any type; compared without case or accents. */
  relations?: string[]
  places?: string[]
  /**
   * Years of proven activity. Pass it only from reliable dates, never from
   * ingestion or incidental ones: a large enough gap vetoes the pair.
   */
  activity?: { from: number; to: number }
}

export type MatchFactorName = 'name' | 'relations' | 'time' | 'places' | 'documents'

export interface MatchSettings {
  /** Relative importance, 0–100 each; the name must weigh something. */
  weights: Record<MatchFactorName, number>
  /** Lowest score (0–100) worth suggesting. */
  minScore: number
  /** Activity further apart than this many years cannot be one person. */
  maxActivityGapYears: number
}

export interface MatchFactor {
  factor: MatchFactorName
  weight: number
  /** 0…1 for the name, -1…1 for context; null when the evidence is missing. */
  value: number | null
  /** Points added to (or taken from) the score, which is their sum, never below 0. */
  contribution: number
}

export interface MatchScore {
  /** 0–100, unrounded. */
  score: number
  /** The score reaches the configured minimum and the names do not contradict. */
  suggested: boolean
  /** 0–1: share of the total weight that had evidence to judge. */
  coverage: number
  /** The names point to different people, so shared context adds nothing. */
  contradictory: boolean
  /** Set when a blocking restriction forced the score to zero. */
  veto: { reason: 'chronology'; gapYears: number } | null
  /** Always the five factors, in the same order. */
  factors: MatchFactor[]
}

const FACTORS: readonly MatchFactorName[] = ['name', 'relations', 'time', 'places', 'documents']

export const DEFAULT_MATCH_SETTINGS: MatchSettings = {
  weights: { name: 60, relations: 18, time: 10, places: 8, documents: 4 },
  // Low enough for a misspelled bare surname («Crosito» for «Juan Crossitto»)
  // with no context, which scores 35 of the 60 points a name can give.
  minScore: 33,
  // Roughly one adult life between the two nearest known years.
  maxActivityGapYears: 60,
}

const INITIAL_MATCH = 0.8
const BARE_SURNAME = 0.75
const NO_SURNAME_EVIDENCE = 0.4
const CONTRADICTION = 0.35
const JOINED_SPELLING = 0.95

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null && !Array.isArray(value)
}

function inRange(value: unknown, max: number): value is number {
  return typeof value === 'number' && value >= 0 && value <= max
}

/** Guard for settings read back from storage or typed by the owner. */
export function isMatchSettings(value: unknown): value is MatchSettings {
  if (!isRecord(value) || !isRecord(value.weights)) return false
  const weights = value.weights
  return (
    FACTORS.every((factor) => inRange(weights[factor], 100)) &&
    weights.name !== 0 &&
    inRange(value.minScore, 100) &&
    inRange(value.maxActivityGapYears, 1000)
  )
}

// Titles `stripHonorific` does not know.
const TITLES = new Set(
  (
    'senor senora senorita cap capt capitan captain cnel coronel gral general tte teniente ' +
    'ing ingeniero lic licenciado prof profesor profesora rev pbro fray'
  ).split(' ')
)
const PARTICLES = new Set('de del la las los da das do dos di van von'.split(' '))
const FEMALE_TITLE = /^(sra|srta|senora|senorita|dona|dna|dra|mme|mdme|madame|mrs|ms|profesora)$/
const MALE_TITLE = /^(sr|senor|don|dr|mr|profesor)$/

interface NameParts {
  tokens: string[]
  joined: string
  /** The words as one text: a fixed order for any two names. */
  order: string
  gender: 'f' | 'm' | null
}

function titleKey(word: string): string {
  return foldText(word).replace(/\.+$/, '')
}

function parseName(raw: string): NameParts {
  // «Crossitto, Juan» → «Juan Crossitto».
  const text = raw
    .trim()
    .replace(/^([^,]+),([^,]+)$/, '$2 $1')
    .trim()
  let bare = text
  for (;;) {
    const words = stripHonorific(bare).split(' ')
    const next = (
      words.length > 1 && TITLES.has(titleKey(words[0]!)) ? words.slice(1) : words
    ).join(' ')
    if (next === bare) break
    bare = next
  }

  const all: string[] = []
  const kept: string[] = []
  for (const word of bare.replace(/['’`]/g, '').split(/[^\p{L}\p{M}\p{N}]+/u)) {
    if (!word) continue
    const token = foldText(word)
    all.push(token)
    // A lone lowercase «y»/«e» joins surnames; in capitals it is an initial.
    if (!PARTICLES.has(token) && word !== 'y' && word !== 'e') kept.push(token)
  }

  const title = titleKey(text.split(/\s+/)[0]!)
  const titled = bare !== text
  const tokens = kept.length > 0 ? kept : all
  return {
    tokens,
    order: tokens.join(' '),
    joined: all.join(''),
    gender:
      titled && FEMALE_TITLE.test(title) ? 'f' : titled && MALE_TITLE.test(title) ? 'm' : null,
  }
}

/** Edit distance where swapping two neighbouring letters counts as one typo. */
function editDistance(a: string, b: string): number {
  const rows = [Array.from({ length: b.length + 1 }, (_, j) => j)]
  for (let i = 1; i <= a.length; i++) {
    const row = [i]
    for (let j = 1; j <= b.length; j++) {
      const cost = a[i - 1] === b[j - 1] ? 0 : 1
      let best = Math.min(rows[i - 1]![j]! + 1, row[j - 1]! + 1, rows[i - 1]![j - 1]! + cost)
      if (i > 1 && j > 1 && a[i - 1] === b[j - 2] && a[i - 2] === b[j - 1]) {
        best = Math.min(best, rows[i - 2]![j - 2]! + 1)
      }
      row.push(best)
    }
    rows.push(row)
  }
  return rows[a.length]![b.length]!
}

/** «Mario»/«Maria», «Luis»/«Luisa»: one letter apart, but not a typo. */
function differInGender(a: string, b: string): boolean {
  return (
    a === `${b}a` ||
    b === `${a}a` ||
    (a.slice(0, -1) === b.slice(0, -1) && /^(ao|oa)$/.test(a.slice(-1) + b.slice(-1)))
  )
}

function tokenSimilarity(a: string, b: string, given: boolean): number {
  if (a === b) return 1
  if (a.length === 1 || b.length === 1) return a[0] === b[0] ? INITIAL_MATCH : 0
  if (given && differInGender(a, b)) return 0
  const shortest = Math.min(a.length, b.length)
  const typos = shortest < 4 ? 0 : shortest < 7 ? 1 : 2
  // Different words need a typo, and at least one per letter of difference.
  if (typos === 0 || Math.abs(a.length - b.length) > typos) return 0
  const distance = editDistance(a, b)
  return distance <= typos ? 1 - distance / Math.max(a.length, b.length) : 0
}

interface Alignment {
  total: number
  matched: number
  /** Some matched word, written in full, can be a surname. */
  surname: boolean
}

/** Best pairing of the words of two names that keeps their order. */
function align(a: string[], b: string[]): Alignment {
  const none: Alignment = { total: 0, matched: 0, surname: false }
  let previous = Array.from({ length: b.length + 1 }, () => none)
  a.forEach((left, i) => {
    const row = [none]
    b.forEach((right, j) => {
      const givenA = i === 0 && a.length > 1
      const givenB = j === 0 && b.length > 1
      let best = previous[j + 1]!.total >= row[j]!.total ? previous[j + 1]! : row[j]!
      const similarity = tokenSimilarity(left, right, givenA || givenB)
      const before = previous[j]!
      if (similarity > 0 && before.total + similarity > best.total) {
        best = {
          total: before.total + similarity,
          matched: before.matched + 1,
          surname: before.surname || (left.length > 1 && right.length > 1 && !givenA && !givenB),
        }
      }
      row.push(best)
    })
    previous = row
  })
  return previous[b.length]!
}

function compareNames(
  first: NameParts,
  second: NameParts
): { value: number; contradictory: boolean } {
  // A fixed order keeps the result independent of which name comes first.
  const [a, b] = second.order < first.order ? [second, first] : [first, second]
  if (a.tokens.length === 0 || b.tokens.length === 0) return { value: 0, contradictory: false }

  const opposedTitles = a.gender !== null && b.gender !== null && a.gender !== b.gender
  // «Mac Donald» / «MacDonald»; too short to tell apart from bare initials.
  if (a.joined === b.joined && a.joined.length > 4 && a.tokens.length !== b.tokens.length) {
    return {
      value: JOINED_SPELLING * (opposedTitles ? CONTRADICTION : 1),
      contradictory: opposedTitles,
    }
  }

  const { total, matched, surname } = align(a.tokens, b.tokens)
  const shortest = Math.min(a.tokens.length, b.tokens.length)
  const longest = Math.max(a.tokens.length, b.tokens.length)
  // Words left over on both sides disagree; on one side they are only omitted.
  if (matched < shortest || opposedTitles) {
    return { value: (total / shortest) * CONTRADICTION, contradictory: true }
  }
  let value = total / matched
  if (!surname) value *= NO_SURNAME_EVIDENCE
  else if (shortest === 1 && longest > 1) value *= BARE_SURNAME
  else value *= Math.max(0.8, 1 - 0.05 * (longest - shortest))
  return { value, contradictory: false }
}

function evidence(values: string[] | undefined, normalize: (value: string) => string) {
  return new Set((values ?? []).map((value) => normalize(value.trim())).filter(Boolean))
}

/**
 * Shared part of the shorter list. Nothing in common counts against the pair
 * only when `disjoint` allows it, and more so the more there was to compare.
 */
function overlap(a: Set<string>, b: Set<string>, disjoint: 'negative' | 'neutral'): number | null {
  const shortest = Math.min(a.size, b.size)
  if (shortest === 0) return null
  const shared = [...a].filter((value) => b.has(value)).length
  if (shared > 0) return shared / shortest
  return disjoint === 'negative' ? -Math.min(1, shortest / 3) : 0
}

/** Years between the nearest ends of both intervals; null when unknown. */
function activityGap(a: MatchProfile['activity'], b: MatchProfile['activity']): number | null {
  for (const activity of [a, b]) {
    if (!activity || !Number.isFinite(activity.from) || !Number.isFinite(activity.to)) return null
    if (activity.from > activity.to) return null
  }
  return Math.max(0, a!.from - b!.to, b!.from - a!.to)
}

/** A profile already parsed, to rate it against many others. */
export interface PreparedProfile {
  name: NameParts
  relations: Set<string>
  places: Set<string>
  documents: Set<string>
  activity: MatchProfile['activity']
}

export function prepareRelations(relations: string[] | undefined): Set<string> {
  return evidence(relations, foldText)
}

export function prepareProfile(profile: MatchProfile): PreparedProfile {
  return {
    name: parseName(profile.name),
    relations: prepareRelations(profile.relations),
    places: evidence(profile.places, foldText),
    documents: evidence(profile.documents, (value) => value),
    activity: profile.activity,
  }
}

/**
 * Rates how likely two profiles name the same person. Symmetric. Throws a
 * `RangeError` on invalid settings: check stored ones with `isMatchSettings`.
 */
export function scoreMatch(
  a: MatchProfile,
  b: MatchProfile,
  settings: MatchSettings = DEFAULT_MATCH_SETTINGS
): MatchScore {
  return scorePrepared(prepareProfile(a), prepareProfile(b), settings)
}

/** `scoreMatch` for profiles prepared beforehand. */
export function scorePrepared(
  a: PreparedProfile,
  b: PreparedProfile,
  settings: MatchSettings
): MatchScore {
  if (!isMatchSettings(settings)) throw new RangeError('Invalid match settings')
  const { weights, minScore, maxActivityGapYears } = settings

  const name = compareNames(a.name, b.name)
  const gapYears = activityGap(a.activity, b.activity)
  const vetoed = gapYears !== null && gapYears > maxActivityGapYears
  const values: Record<MatchFactorName, number | null> = {
    name: name.value,
    relations: overlap(a.relations, b.relations, 'negative'),
    // From 1 (same years) down to -1 at the limit, where the veto takes over.
    time:
      gapYears === null
        ? null
        : vetoed
          ? -1
          : 1 - (2 * gapYears) / Math.max(1, maxActivityGapYears),
    places: overlap(a.places, b.places, 'negative'),
    // One person is often named differently in separate documents.
    documents: overlap(a.documents, b.documents, 'neutral'),
  }

  const totalWeight = FACTORS.reduce((sum, factor) => sum + weights[factor], 0)
  // Context supports a plausible name; it never rescues a contradictory one.
  const plausible = name.value > 0 && !name.contradictory
  const factors = FACTORS.map((factor): MatchFactor => {
    const value = values[factor]
    const weight = weights[factor]
    const counts = !vetoed && value && (factor === 'name' || value < 0 || plausible)
    return {
      factor,
      weight,
      value,
      contribution: counts ? (100 * weight * value) / totalWeight : 0,
    }
  })

  const sum = factors.reduce((total, { contribution }) => total + contribution, 0)
  const score = Math.min(100, Math.max(0, sum))
  const covered = factors.reduce(
    (total, { value, weight }) => total + (value === null ? 0 : weight),
    0
  )
  return {
    score,
    suggested: plausible && score > 0 && score >= minScore,
    coverage: covered / totalWeight,
    contradictory: name.contradictory,
    veto: vetoed ? { reason: 'chronology', gapYears } : null,
    factors,
  }
}
