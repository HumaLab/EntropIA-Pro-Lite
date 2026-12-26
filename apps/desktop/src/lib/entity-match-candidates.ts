/**
 * Which archive names to propose as variants of which canonical name (T5 of
 * `odd/tasks/entity-disambiguation.md`, S3–S5/S8). Pure and local: it joins the
 * owner's catalogue, the archive's evidence and the exclusions, and only
 * proposes; nothing is merged without approval.
 *
 * A canonical name is a catalogued one or, failing that, a full name of the
 * archive. Names are only compared when they share a surname, give or take a
 * typo, so the cost does not grow with every possible pair.
 */
import { entityNameWritingScore, normalizeEntityAliasKey } from '@entropia/store'
import {
  stripHonorific,
  type AliasSuggestionAlias,
  type AliasSuggestionValue,
  type EntityAliasSuggestion,
} from './entity-alias-suggestions'
import { createExclusionLookup, type Authority, type AuthorityState } from './entity-authorities'
import type { MatchContextProfile } from './entity-match-context'
import {
  prepareProfile,
  prepareRelations,
  scoreMatch,
  scorePrepared,
  type MatchScore,
  type MatchSettings,
  type PreparedProfile,
} from './entity-match-score'
import { foldText } from './text-fold'

export interface EntityMatchInput {
  /** Distinct person names of the archive. */
  values: readonly AliasSuggestionValue[]
  aliases: readonly AliasSuggestionAlias[]
  /** Evidence per name, or null when it could not be read. */
  context: ReadonlyMap<string, MatchContextProfile> | null
  authorities: AuthorityState
  settings: MatchSettings
}

export interface EntityMatcher {
  /** Most mentioned first; every name is a variant of one group at most. */
  groups: EntityAliasSuggestion[]
  mentionsOf(name: string): number
  /** Works for any two names, also typed ones. Homonyms count as the best fit. */
  rate(a: string, b: string): MatchScore
  isExcluded(a: string, b: string): boolean
  /** The different catalogued people with this name, or none when it is one. */
  homonyms(name: string): Authority[]
  /**
   * Whether two variants of one canonical cannot be merged together: `blocked`
   * by an exclusion or their periods, or `different` because the names disagree.
   */
  conflict(a: string, b: string): 'blocked' | 'different' | null
  /** Other people `name` fits about as well as `canonical`. */
  rivals(name: string, canonical: string): string[]
}

/** A rival closer than this share of the score makes a variant ambiguous. */
const RIVAL_RATIO = 0.9

const PARTICLES = new Set('de del la las los da das do dos di van von y e'.split(' '))

/**
 * One key per name; accents written as one or two characters are the same. Each
 * matcher remembers its own: the same names are compared again and again.
 */
function createKeyOf(): (name: string) => string {
  const known = new Map<string, string>()
  return (name) => {
    let key = known.get(name)
    if (key === undefined) {
      key = normalizeEntityAliasKey(name.normalize('NFC'))
      known.set(name, key)
    }
    return key
  }
}

function compareText(a: string, b: string): number {
  return a < b ? -1 : a > b ? 1 : 0
}

const TABLE_MARKUP = [
  // A tag, even cut short: «<td>», «</tr», «<TD class=…». «<Col. Pérez>» is a colonel.
  /<\s*\/?\s*(?:table|thead|tbody|tfoot|tr|td|th|caption|colgroup)(?![\p{L}\p{N}])/iu,
  /<\s*\/?\s*col(?:\s*\/?>|\s+(?:span|style|class|width)\s*=)/i,
  /<(?:\/t?|t)$/i,
  // The end of a tag whose start was cut off: «td>…», «/tr>…», «d>…».
  /^\/?(?:(?:table|thead|tbody|tfoot|tr|td|th|caption|colgroup)(?:\s[^<>]*)?|[rdh])>/i,
  /(?:^|[\s"'])(?:col|row)span\s*=/i,
]

/**
 * Whether an extracted name carries leftovers of an OCR table, written as tags or
 * as (repeatedly) encoded ones. Only looks: the stored name is never changed.
 */
function hasTableMarkup(name: string): boolean {
  let text = name.trim()
  for (let before = ''; before !== text;) {
    before = text
    text = text.replace(/&(?:amp|#0*38|#x0*26);/gi, '&')
  }
  text = text
    .replace(/&(?:lt|#0*60|#x0*3c);?|^(?:amp;)*lt;/gi, '<')
    .replace(/&(?:gt|#0*62|#x0*3e);?/gi, '>')
  return TABLE_MARKUP.some((pattern) => pattern.test(text))
}

const titles = new Map<string, boolean>()
/** Asks the score itself, so both agree on what is a title («Cap. Crossitto»). */
function isTitle(word: string): boolean {
  let known = titles.get(word)
  if (known === undefined) {
    const same = scoreMatch({ name: 'Crossitto' }, { name: 'Crossitto' }).score
    known = scoreMatch({ name: `${word} Crossitto` }, { name: 'Crossitto' }).score === same
    titles.set(word, known)
  }
  return known
}

interface NameWords {
  /** Without titles nor particles. */
  words: string[]
  joined: string
}

/** «Crossitto, Juan» → «Juan Crossitto». */
function inOrder(name: string): string {
  return name
    .trim()
    .replace(/^([^,]+),([^,]+)$/, '$2 $1')
    .trim()
}

function wordsOf(name: string): NameWords {
  const all = foldText(inOrder(name))
    .replace(/['’`]/g, '')
    .split(/[^\p{L}\p{N}]+/u)
    .filter(Boolean)
  while (all.length > 1 && !PARTICLES.has(all[0]!) && isTitle(all[0]!)) all.shift()
  const words = all.filter((word) => !PARTICLES.has(word))
  return { words: words.length > 0 ? words : all, joined: all.join('') }
}

/** The words that can be a surname, plus the whole name joined. */
function surnameWords({ words, joined }: NameWords): Set<string> {
  const surnames = words.length > 1 ? words.slice(1) : words
  return new Set([...surnames.filter((word) => word.length > 1), joined])
}

/** The typos the score forgives in a word of this length. */
function typosIn(length: number): number {
  return length < 4 ? 0 : length < 7 ? 1 : 2
}

/** One bit per letter present (a few share one). */
function letterBits(word: string): number {
  let bits = 0
  for (let i = 0; i < word.length; i++) bits |= 1 << (word.charCodeAt(i) % 32)
  return bits
}

/** False only when the score cannot match both words: far cheaper than asking it. */
function mayMatch(a: string, b: string): boolean {
  if (a.length === 1 || b.length === 1) return a[0] === b[0]
  const typos = typosIn(Math.min(a.length, b.length))
  if (Math.abs(a.length - b.length) > typos) return false
  let different = letterBits(a) ^ letterBits(b)
  let count = 0
  // Each typo changes two letters at most.
  for (; different !== 0 && count <= typos * 2; count++) different &= different - 1
  return count <= typos * 2
}

/** Two longer names need a second word in common besides the surname. */
function mayBeSamePerson(a: NameWords, b: NameWords): boolean {
  if (a.words.length < 2 || b.words.length < 2 || a.joined === b.joined) return true
  return a.words.filter((word) => b.words.some((other) => mayMatch(word, other))).length > 1
}

/** The text without each one of its letters, from the given one on. */
function withoutOneLetter(text: string, from = 0): string[] {
  const shorter: string[] = []
  const letters = [...text].length
  for (let i = from; i < letters; i++) shorter.push(text.slice(0, i) + text.slice(i + 1))
  return shorter
}

/** The word and what is left after dropping as many letters as typos allowed. */
function typoKeys(word: string): Set<string> {
  const typos = typosIn(word.length)
  const one = typos > 0 ? withoutOneLetter(word) : []
  const keys = new Set([word, ...one])
  if (typos > 1) {
    one.forEach((text, dropped) => {
      // Dropping an earlier letter second gives a text already seen.
      for (const shorter of withoutOneLetter(text, dropped)) keys.add(shorter)
    })
  }
  return keys
}

interface Evidence {
  profile: PreparedProfile
  /** Names of the related entities, comparable with catalogued relations. */
  related: string[]
  /** The profile with those names as its relations, once a comparison needs it. */
  relatedProfile?: PreparedProfile
  catalogued: boolean
}

interface Name {
  key: string
  display: string
  mentions: number
  authority: boolean
  words: number
  /** A first name and a surname, not a bare surname nor an initial. */
  full: boolean
  /** Position among the names that can be canonical; the first one is preferred. */
  rank: number
}

/** The other entity of an archive relation signature (role, predicate, other). */
function relatedName(signature: string): string[] {
  try {
    const parts: unknown = JSON.parse(signature)
    return Array.isArray(parts) && typeof parts[2] === 'string' ? [parts[2]] : []
  } catch {
    return []
  }
}

export function createEntityMatcher(input: EntityMatchInput): EntityMatcher {
  const { settings } = input
  const keyOf = createKeyOf()
  const isExcluded = createExclusionLookup(input.authorities)
  const canonicalByAlias = new Map(
    input.aliases.map(({ aliasKey, canonical }) => [keyOf(aliasKey), keyOf(canonical)])
  )
  const usedAsCanonical = new Set(canonicalByAlias.values())
  const contextByKey = new Map(
    [...(input.context ?? [])].map(([key, profile]) => [keyOf(key), profile])
  )
  const authoritiesByKey = new Map<string, Authority[]>()
  for (const authority of input.authorities.authorities) {
    const key = keyOf(authority.name)
    authoritiesByKey.set(key, [...(authoritiesByKey.get(key) ?? []), authority])
  }

  // --- Names ---------------------------------------------------------------

  const names = new Map<string, Name>()
  function addName(display: string, mentions: number, authority: boolean): void {
    const key = keyOf(display)
    const words = stripHonorific(display).split(' ')
    names.set(key, {
      key,
      display,
      mentions,
      authority,
      words: words.length,
      full: words.length > 1 && !/^\p{L}\p{M}*\.?$/u.test(words[0]!),
      rank: 0,
    })
  }

  const spellings = new Map<string, Map<string, number>>()
  for (const { value, mentions } of input.values) {
    const key = keyOf(value)
    if (!key) continue
    const counts = spellings.get(key) ?? new Map<string, number>()
    counts.set(value, (counts.get(value) ?? 0) + mentions)
    spellings.set(key, counts)
  }
  for (const [key, counts] of spellings) {
    const [best] = [...counts].sort(
      ([a, countA], [b, countB]) =>
        entityNameWritingScore(b) - entityNameWritingScore(a) ||
        countB - countA ||
        b.length - a.length ||
        compareText(a, b)
    )
    const mentions = [...counts.values()].reduce((sum, count) => sum + count, 0)
    const authority = authoritiesByKey.get(key)?.[0]
    addName(authority?.name ?? best![0], mentions, authority !== undefined)
  }
  for (const [key, [authority]] of authoritiesByKey) {
    if (!names.has(key)) addName(authority!.name, 0, true)
  }

  // --- Names worth comparing -------------------------------------------------

  /** Text of a table is nobody's name: it keeps its mentions but is never proposed. */
  const comparable = [...names.values()].filter(({ display }) => !hasTableMarkup(display))

  const wordsByKey = new Map<string, NameWords>()
  const keysByWord = new Map<string, string[]>()
  const wordsByTypoKey = new Map<string, string[]>()
  /** The lists of `wordsByTypoKey` each archive word is in, until they are joined. */
  const nearLists = new Map<string, string[][]>()
  for (const { key, display } of comparable) {
    const nameWords = wordsOf(display)
    wordsByKey.set(key, nameWords)
    for (const word of surnameWords(nameWords)) {
      const known = keysByWord.get(word)
      if (known) {
        known.push(key)
        continue
      }
      keysByWord.set(word, [key])
      const lists: string[][] = []
      for (const typoKey of typoKeys(word)) {
        let near = wordsByTypoKey.get(typoKey)
        if (near) near.push(word)
        // Most lists keep one word: pushing it to an empty one reserves far more.
        else wordsByTypoKey.set(typoKey, (near = [word]))
        lists.push(near)
      }
      nearLists.set(word, lists)
    }
  }

  const nearCache = new Map<string, Set<string>>()
  function nearWords(word: string): Set<string> {
    let near = nearCache.get(word)
    if (!near) {
      const lists =
        nearLists.get(word) ?? [...typoKeys(word)].map((key) => wordsByTypoKey.get(key) ?? [])
      near = new Set(lists.flat())
      nearCache.set(word, near)
      nearLists.delete(word)
    }
    return near
  }

  const partnerCache = new Map<string, Set<string>>()
  function partnersOf(name: string): Set<string> {
    const key = keyOf(name)
    let partners = partnerCache.get(key)
    if (!partners) {
      partners = new Set()
      const nameWords = wordsByKey.get(key) ?? wordsOf(name)
      for (const word of surnameWords(nameWords)) {
        for (const near of nearWords(word)) {
          for (const partner of keysByWord.get(near)!) {
            if (mayBeSamePerson(nameWords, wordsByKey.get(partner)!)) partners.add(partner)
          }
        }
      }
      partners.delete(key)
      partnerCache.set(key, partners)
    }
    return partners
  }

  // --- Scores ----------------------------------------------------------------

  const evidenceCache = new Map<string, Evidence[]>()
  /** One entry per catalogued person with that name, or one for the archive's. */
  function evidenceOf(name: string): Evidence[] {
    const key = keyOf(name)
    let entries = evidenceCache.get(key)
    if (!entries) {
      const archive = contextByKey.get(key)
      const { documents = [], relations = [], places = [] } = archive ?? {}
      const related = relations.flatMap(relatedName).map(keyOf)
      const canonicalKeys = (list: string[] | undefined) =>
        (list ?? []).map((entry) => canonicalByAlias.get(keyOf(entry)) ?? keyOf(entry))
      const authorities: (Authority | null)[] = authoritiesByKey.get(key) ?? [null]
      entries = authorities.map((authority) => ({
        profile: prepareProfile({
          name,
          documents,
          relations,
          places: [...places, ...canonicalKeys(authority?.places)],
          activity: authority?.activity,
        }),
        related: [...related, ...canonicalKeys(authority?.relations)],
        catalogued: Boolean(authority?.relations),
      }))
      evidenceCache.set(key, entries)
    }
    return entries
  }

  function relatedProfileOf(entry: Evidence): PreparedProfile {
    entry.relatedProfile ??= { ...entry.profile, relations: prepareRelations(entry.related) }
    return entry.relatedProfile
  }

  function rateEvidence(a: Evidence, b: Evidence): MatchScore {
    // The catalogue lists who is related, not how: compare only names then.
    if (!a.catalogued && !b.catalogued) return scorePrepared(a.profile, b.profile, settings)
    return scorePrepared(relatedProfileOf(a), relatedProfileOf(b), settings)
  }

  const scoreCache = new Map<string, MatchScore>()
  function rate(a: string, b: string): MatchScore {
    const cacheKey = [keyOf(a), keyOf(b)].sort(compareText).join('\n')
    let best = scoreCache.get(cacheKey)
    if (!best) {
      for (const left of evidenceOf(a)) {
        for (const right of evidenceOf(b)) {
          const result = rateEvidence(left, right)
          if (!best || (best.veto && !result.veto) || result.score > best.score) best = result
        }
      }
      scoreCache.set(cacheKey, best!)
    }
    return best!
  }

  /** The score of a pair worth proposing, or 0. */
  function fit(a: string, b: string): number {
    if (isExcluded(a, b)) return 0
    const result = rate(a, b)
    return result.suggested && !result.contradictory ? result.score : 0
  }

  // --- Ambiguity ---------------------------------------------------------------

  const rivalCache = new Map<string, Name[]>()
  function rivalNames(name: string, canonical: string): Name[] {
    const cacheKey = `${keyOf(name)}\n${keyOf(canonical)}`
    const rivals = rivalCache.get(cacheKey) ?? findRivals(name, canonical)
    rivalCache.set(cacheKey, rivals)
    return rivals
  }

  function findRivals(name: string, canonical: string): Name[] {
    const canonicalKey = keyOf(canonical)
    const limit = rate(name, canonical).score * RIVAL_RATIO
    return [...partnersOf(name)]
      .map((key) => names.get(key)!)
      .filter(
        ({ key, display, authority, full }) =>
          key !== canonicalKey &&
          (authority || full) &&
          !canonicalByAlias.has(key) &&
          fit(name, display) > limit &&
          // Another form of the same person is no rival.
          fit(display, canonical) === 0
      )
  }

  const conflictCache = new Map<string, 'blocked' | 'different' | null>()
  function conflict(a: string, b: string): 'blocked' | 'different' | null {
    const cacheKey = [keyOf(a), keyOf(b)].sort(compareText).join('\n')
    let found = conflictCache.get(cacheKey)
    if (found === undefined) {
      // Both already match one surname: compare the rest under the same one, so
      // two misspellings of it do not pass for two people.
      const [left, right] = [a, b].map((name) => ({
        name: inOrder(name).replace(/\S+$/, 'Crossitto'),
      }))
      found = null
      if (isExcluded(a, b) || rate(a, b).veto) found = 'blocked'
      else if (scoreMatch(left!, right!).contradictory) found = 'different'
      conflictCache.set(cacheKey, found)
    }
    return found
  }

  // --- Groups ------------------------------------------------------------------

  function buildGroups(): EntityAliasSuggestion[] {
    const candidates = comparable
      .filter(({ key }) => !canonicalByAlias.has(key))
      // Fullest first, then best written: the order canonicals are chosen in.
      .sort(
        (a, b) =>
          Number(b.authority) - Number(a.authority) ||
          Number(b.full) - Number(a.full) ||
          b.words - a.words ||
          entityNameWritingScore(b.display) - entityNameWritingScore(a.display) ||
          b.mentions - a.mentions ||
          compareText(a.key, b.key)
      )
    candidates.forEach((name, index) => (name.rank = index))
    const members = new Map<string, Name[]>()
    for (const name of candidates) {
      const head = usedAsCanonical.has(name.key) ? null : headFor(name, members)
      if (head) members.get(head.key)!.push(name)
      else if (name.authority || name.full) members.set(name.key, [])
    }

    return [...members]
      .filter(([, variants]) => variants.length > 0)
      .map(([key, variants]) => {
        const { display, mentions } = names.get(key)!
        return {
          canonical: display,
          mentions,
          variants: variants
            .sort((a, b) => compareText(a.key, b.key))
            .map((variant) => variant.display),
          totalMentions: variants.reduce((sum, variant) => sum + variant.mentions, mentions),
        }
      })
      .sort(
        (a, b) =>
          b.totalMentions - a.totalMentions || compareText(keyOf(a.canonical), keyOf(b.canonical))
      )
  }

  /**
   * The best canonical chosen so far. A tie between different people is only
   * worth showing when the owner catalogued one of them.
   */
  function headFor(name: Name, members: ReadonlyMap<string, unknown>): Name | null {
    let head: Name | null = null
    let best = 0
    for (const key of members.size > 0 ? partnersOf(name.display) : []) {
      if (!members.has(key)) continue
      const candidate = names.get(key)!
      const score = fit(name.display, candidate.display)
      if (score > best || (head && score === best && candidate.rank < head.rank)) {
        head = candidate
        best = score
      }
    }
    if (!head || head.authority) return head
    const rivals = rivalNames(name.display, head.display)
    return rivals.length === 0 || rivals.some(({ authority }) => authority) ? head : null
  }

  return {
    groups: buildGroups(),
    mentionsOf: (name) => names.get(keyOf(name))?.mentions ?? 0,
    rate,
    isExcluded,
    conflict,
    homonyms: (name) => {
      const found = authoritiesByKey.get(keyOf(name)) ?? []
      return found.length > 1 ? found : []
    },
    rivals: (name, canonical) =>
      rivalNames(name, canonical)
        .map(({ display }) => display)
        .sort(compareText),
  }
}
