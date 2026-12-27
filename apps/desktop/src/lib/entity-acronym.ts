/**
 * Which organizations to propose as the full name of an acronym: «CGT» and
 * «Confederación General del Trabajo» (T1 of
 * `odd/tasks/organization-initials.md`, S1). Pure and local, and it only
 * proposes: nothing is merged without approval.
 *
 * Initials alone never make a proposal. {@link acronymPairs} finds the names
 * whose initials fit, through an index and not by comparing every pair, and
 * {@link scoreAcronymPairs} keeps those that share a document or a related
 * entity. The score orders and explains them; it is not a probability.
 */
import { entityNameWritingScore, normalizeEntityAliasKey } from '@entropia/store'
import type { EntityAliasSuggestion } from './entity-alias-suggestions'
import {
  createExclusionLookup,
  type AuthorityActivity,
  type AuthorityState,
} from './entity-authorities'
import { foldText } from './text-fold'

export interface AcronymInput {
  /**
   * Organization names as they are written, not one per name: «Uia» is an
   * acronym only because «UIA» is there too.
   */
  values: readonly { value: string; mentions: number }[]
  aliases: readonly { alias: string; canonical: string }[]
  /** The reference names and rejected pairs of organizations only. */
  state: AuthorityState
}

/** An acronym and a full name with exactly its initials, still without evidence. */
export interface AcronymPair extends EntityAliasSuggestion {
  /** The same while the acronym and the words of the full name are the same. */
  key: string
  /** The letters alone: «CGT». */
  acronym: string
  /** The full name, whichever of the two is canonical. */
  expansion: string
  /** The names of the acronym among `canonical` and `variants`; the rest are full names. */
  shortForms: string[]
  /** Every written form that counts as evidence of each side. */
  spellings: { acronym: string[]; expansion: string[] }
  /** The periods the owner gave to both sides meet; null when one is unknown. */
  periodsMeet: true | null
  /** Both are reference names of the owner: merging makes one an alias of the other. */
  bothReferences: boolean
  /** Other expansions already linked to the acronym, in either direction. */
  accepted: string[]
}

/** What the two sides of a pair have in common in the archive. */
export interface OrganizationEvidence {
  /** Documents that mention both. */
  documents: number
  /** Different entities related to both. */
  neighbors: number
}

export type AcronymFactor = 'initials' | 'documents' | 'relations' | 'chronology' | 'competition'

export interface AcronymExplanation {
  factor: AcronymFactor
  /** What it adds to the score, or takes from it. */
  points: number
  max: number
  /** Letters, documents, entities, periods or rivals behind it; null when unknown. */
  count: number | null
}

export interface AcronymCandidate extends EntityAliasSuggestion {
  key: string
  acronym: string
  expansion: string
  /** The names of the acronym among `canonical` and `variants`; the rest are full names. */
  shortForms: string[]
  /** 0–100, the sum of the explanations. */
  score: number
  explanations: AcronymExplanation[]
  /** The acronym may stand for something else, see `competing`. */
  ambiguous: boolean
  /** The other full names with evidence, or already accepted, for the acronym. */
  competing: string[]
  bothReferences: boolean
}

// --- Reading names -----------------------------------------------------------

/** Words that join others in Spanish, English, Portuguese and French. */
const CONNECTORS = new Set(
  (
    'de del la las lo los el al a e y o u en con por para ' +
    'of the and for in on at to ' +
    'do da dos das em no na nos nas ao aos os as ' +
    'du des le les et au aux pour par sur'
  ).split(' ')
)

/** Short words an archive in capitals is full of; with periods they are acronyms. */
const COMMON_WORDS = new Set([
  ...CONNECTORS,
  ...(
    'sal sol mar paz san uno una dos tres rey luz pan fin vez dia ano mes que sin son mas muy ' +
    'hoy ayer casa ley oro rio sur este oeste norte plan club ' +
    'not all new one two day war man sea sun ' +
    'sao rua lei cia mai est sud nord roi mer loi vie'
  ).split(' '),
])

const INITIALS = /^[A-Z]{2,10}$/

/** The letters of an acronym: «CGT», «C.G.T», «C. G. T.»; null for any other name. */
function readAcronym(name: string): string | null {
  if (!/^\p{L}[\p{L}.\s]*$/u.test(name)) return null
  const parts = name.split(/[.\s]+/).filter(Boolean)
  const letters = foldText(parts.join('')).toUpperCase()
  if (!INITIALS.test(letters)) return null
  const capitals = name === name.toUpperCase()
  const periods = name.includes('.')
  let reads: boolean
  if (parts.length === 1) {
    // Without vowels it is no word, however it is written.
    reads = !COMMON_WORDS.has(letters.toLowerCase()) && (capitals || !/[AEIOUY]/.test(letters))
  } else if (parts.every((part) => part.length === 1)) {
    reads = capitals || periods
  } else {
    // «CG.T»: a lost period.
    reads = capitals && periods && parts.every((part) => part.length <= 2)
  }
  return reads ? letters : null
}

/** The words that count in a full name and their initials; null when it is not one. */
function readExpansion(name: string): { words: string; letters: string } | null {
  // Leftovers of an OCR table, and abbreviated names: «Conf. Gral. del Trabajo».
  if (/[<>]|&#?\w+;/.test(name) || /\p{L}\.\s*[\p{L}\p{N}]/u.test(name)) return null
  // «CGT Azopardo» holds an acronym of its own.
  if (name !== name.toUpperCase() && /(?<!\p{L})\p{Lu}{2,}(?!\p{L})/u.test(name)) return null
  const words = foldText(name)
    .replace(/(?<!\p{L})(?:l|d|dell|nell|qu)['’`´]/gu, ' ')
    .replace(/['’`´]/g, '')
    .split(/[^\p{L}\p{N}]+/u)
    .filter((word) => word && !CONNECTORS.has(word))
  if (words.length < 2 || words.some((word) => word.length < 2)) return null
  const letters = words
    .map((word) => word[0]!)
    .join('')
    .toUpperCase()
  return INITIALS.test(letters) ? { words: words.join(' '), letters } : null
}

// --- Names -------------------------------------------------------------------

interface Name {
  key: string
  display: string
  mentions: number
  /** As written in the archive; the name itself when it is not there. */
  raw: string[]
}

/** One key per name, the one aliases use; composed and decomposed accents are the same. */
function keyOf(name: string): string {
  return normalizeEntityAliasKey(name.normalize('NFC'))
}

function tidy(name: string): string {
  return name.normalize('NFC').trim().replace(/\s+/g, ' ')
}

function compareText(a: string, b: string): number {
  return a < b ? -1 : a > b ? 1 : 0
}

/** Best written first, then most mentioned. */
function byQuality(
  a: { display: string; mentions: number },
  b: { display: string; mentions: number }
): number {
  return (
    entityNameWritingScore(b.display) - entityNameWritingScore(a.display) ||
    b.mentions - a.mentions ||
    b.display.length - a.display.length ||
    compareText(a.display, b.display)
  )
}

function push<K, V>(map: Map<K, V[]>, key: K, value: V): void {
  const known = map.get(key)
  if (known) known.push(value)
  else map.set(key, [value])
}

/** One entry per name, and the letters of those that are acronyms. */
function readNames(values: AcronymInput['values']) {
  const spellings = new Map<string, { display: string; mentions: number; raw: string }[]>()
  for (const { value, mentions } of values) {
    const key = keyOf(value)
    if (key) push(spellings, key, { display: tidy(value), mentions, raw: value })
  }
  const names = new Map<string, Name>()
  const acronyms = new Map<string, string>()
  for (const [key, written] of spellings) {
    const asAcronym = written.filter(({ display }) => readAcronym(display))
    // «UIA» and not «Uia», though mixed case is better for any other name.
    const best =
      asAcronym.length > 0
        ? asAcronym.sort((a, b) => b.mentions - a.mentions || compareText(a.display, b.display))[0]!
        : written.sort(byQuality)[0]!
    if (asAcronym.length > 0) acronyms.set(key, readAcronym(best.display)!)
    names.set(key, {
      key,
      display: best.display,
      mentions: written.reduce((sum, { mentions }) => sum + mentions, 0),
      raw: written.map(({ raw }) => raw),
    })
  }
  return { names, acronyms }
}

// --- Pairs -------------------------------------------------------------------

/** Every acronym with each full name that has its initials and can be merged with it. */
export function acronymPairs({ values, aliases, state }: AcronymInput): AcronymPair[] {
  const { names, acronyms } = readNames(values)

  /** A name the owner uses, though no document has it. */
  function addName(text: string): Name {
    const key = keyOf(text)
    let name = names.get(key)
    if (!name) {
      name = { key, display: tidy(text), mentions: 0, raw: [text] }
      names.set(key, name)
      const letters = readAcronym(name.display)
      if (letters) acronyms.set(key, letters)
    }
    return name
  }

  const targets = new Map<string, string>()
  const aliasesOf = new Map<string, string[]>()
  for (const { alias, canonical } of aliases) {
    const key = keyOf(alias)
    const canonicalKey = keyOf(canonical)
    // Aliases have no type: one that no organization has is about something else.
    if (!names.has(key) && !names.has(canonicalKey)) continue
    targets.set(key, canonicalKey)
    push(aliasesOf, canonicalKey, alias)
  }
  for (const { canonical } of aliases) if (aliasesOf.has(keyOf(canonical))) addName(canonical)

  const references = new Map<string, (AuthorityActivity | undefined)[]>()
  for (const { name, activity } of state.authorities) {
    push(references, addName(name).key, activity)
  }

  const byLetters = new Map<string, Name[]>()
  for (const [key, letters] of acronyms) push(byLetters, letters, names.get(key)!)
  const expansions = new Map<string, { letters: string; words: string; names: Name[] }>()
  for (const name of names.values()) {
    if (acronyms.has(name.key)) continue
    const read = readExpansion(name.display)
    if (!read || !byLetters.has(read.letters)) continue
    const known = expansions.get(read.words)
    if (known) known.names.push(name)
    else expansions.set(read.words, { ...read, names: [name] })
  }

  const isExcluded = createExclusionLookup(state)
  const rejected = new Set(state.exclusions.flatMap(({ a, b }) => [keyOf(a), keyOf(b)]))

  function sideOf(all: readonly Name[]) {
    const open = all.filter(({ key }) => !targets.has(key)).sort(byQuality)
    return {
      all,
      open,
      used: open.filter(({ key }) => aliasesOf.has(key)),
      references: open.filter(({ key }) => references.has(key)),
    }
  }

  /** Each name with what is already an alias of it. */
  const withAliases = (list: readonly Name[]): Name[] =>
    list.flatMap((name) => [name, ...(aliasesOf.get(name.key) ?? []).map(addName)])

  /** The one period the owner gave to these names, if it is only one. */
  function periodOf(list: readonly Name[]): AuthorityActivity | null {
    const known = list
      .flatMap(({ key }) => references.get(key) ?? [])
      .filter((p) => p !== undefined)
    return known.length === 1 ? known[0]! : null
  }

  /** Names that already stand for a full name of the same letters. */
  const led = new Set<string>()

  function pairOf(
    letters: string,
    words: string,
    acronymNames: readonly Name[],
    expansionNames: readonly Name[]
  ): AcronymPair | null {
    const short = sideOf(acronymNames)
    const full = sideOf(expansionNames)
    if (full.open.length === 0) {
      // The full name became an alias: what it leads to stands for it.
      const leads = new Set(full.all.map(({ key }) => targets.get(key)!))
      const [lead] = leads
      if (leads.size > 1 || targets.has(lead!)) return null
      const name = names.get(lead!)!
      // Two full names of one organization make one proposal, not two rivals.
      const own = readExpansion(name.display)
      const once = `${letters}\n${name.key}`
      if (short.all.includes(name) || own?.letters === letters || led.has(once)) return null
      led.add(once)
      full.open.push(name)
      full.used.push(name)
      if (references.has(name.key)) full.references.push(name)
    }

    for (const side of [short, full]) {
      // Homonyms, or two names the owner keeps apart: nothing says which one it is.
      const count = side.references.flatMap(({ key }) => references.get(key)!).length
      if (count > 1 || side.used.length > 1) return null
    }
    const bothReferences = short.references.length > 0 && full.references.length > 0
    const canonical =
      full.references[0] ?? short.references[0] ?? full.used[0] ?? short.used[0] ?? full.open[0]!
    const [own, other] = full.open.includes(canonical) ? [full, short] : [short, full]
    // The other canonical name cannot become an alias: resolution is single-hop.
    if (other.used.length > 0) return null

    // Rejected names cannot meet through the canonical either, now or before.
    const together = withAliases([canonical]).filter(({ key }) => rejected.has(key))
    const kept = [...own.open, ...other.open].filter((name) => {
      if (name === canonical || aliasesOf.has(name.key)) return false
      if (!rejected.has(name.key)) return true
      if (together.some((against) => isExcluded(name.display, against.display))) return false
      together.push(name)
      return true
    })
    if (!kept.some((name) => other.open.includes(name))) return null

    const evidenceOf = (side: typeof own) =>
      withAliases(side.open.filter((name) => name === canonical || kept.includes(name)))
    const shortEvidence = evidenceOf(short)
    const fullEvidence = evidenceOf(full)
    const [a, b] = [periodOf(shortEvidence), periodOf(fullEvidence)]
    const periodsMeet = a && b ? a.from <= b.to && b.from <= a.to : null
    // Two reference names are two entities unless their periods support otherwise.
    if (periodsMeet === false || (bothReferences && !periodsMeet)) return null

    const variants = kept.sort((x, y) => compareText(x.key, y.key))
    const fullKeys = new Set(full.all.map(({ key }) => key))
    const accepted = new Set(
      short.all.flatMap(({ key }) => {
        const target = targets.get(key)
        return target === undefined || target === canonical.key || fullKeys.has(target)
          ? []
          : [target]
      })
    )
    // A saved expansion can itself be the alias of the short form.
    for (const { key, display } of shortEvidence) {
      const expansion = readExpansion(display)
      if (expansion?.letters === letters && expansion.words !== words) accepted.add(key)
    }
    for (const { key } of short.all) accepted.delete(key)
    return {
      key: `${letters}\n${words}`,
      acronym: letters,
      expansion: full.open[0]!.display,
      shortForms: [canonical, ...variants]
        .filter((name) => short.open.includes(name))
        .map(({ display }) => display),
      canonical: canonical.display,
      mentions: canonical.mentions,
      variants: variants.map(({ display }) => display),
      totalMentions: variants.reduce((sum, { mentions }) => sum + mentions, canonical.mentions),
      spellings: {
        acronym: [...new Set(shortEvidence.flatMap(({ raw }) => raw))],
        expansion: [...new Set(fullEvidence.flatMap(({ raw }) => raw))],
      },
      periodsMeet,
      bothReferences,
      accepted: [...accepted].map((key) => names.get(key)!.display),
    }
  }

  return [...expansions.values()]
    .sort((a, b) => compareText(a.words, b.words))
    .flatMap(
      ({ letters, words, names: full }) =>
        pairOf(letters, words, byLetters.get(letters)!, full) ?? []
    )
}

// --- Score -------------------------------------------------------------------

/** Longer acronyms coincide less by chance. */
function initialsPoints(length: number): number {
  return length === 2 ? 20 : length === 3 ? 30 : 40
}

/** Half of what is left for each one more: the first says the most. */
function gain(count: number, max: number): number {
  return Math.round(max * (1 - 2 ** -count))
}

const COMPETITION = -15

/**
 * The pairs with evidence, best first. Several full names for one acronym stay
 * as separate, flagged proposals. A pair without an entry has no evidence.
 */
export function scoreAcronymPairs(
  pairs: readonly AcronymPair[],
  context: ReadonlyMap<string, OrganizationEvidence>
): AcronymCandidate[] {
  const supported = new Map<string, { pair: AcronymPair; evidence: OrganizationEvidence }[]>()
  for (const pair of pairs) {
    const evidence = context.get(pair.key)
    if (evidence && evidence.documents + evidence.neighbors > 0) {
      push(supported, pair.acronym, { pair, evidence })
    }
  }

  const candidates = [...supported.values()].flatMap((group) =>
    group.map(({ pair, evidence }): AcronymCandidate => {
      const { key, acronym, expansion, shortForms, canonical, mentions, variants, totalMentions } =
        pair
      const rivals = group.filter((other) => other.pair !== pair).map((other) => other.pair)
      const competing = [...new Set([...rivals.map((rival) => rival.expansion), ...pair.accepted])]
      const explanations: AcronymExplanation[] = [
        {
          factor: 'initials',
          points: initialsPoints(acronym.length),
          max: 40,
          count: acronym.length,
        },
        {
          factor: 'documents',
          points: gain(evidence.documents, 30),
          max: 30,
          count: evidence.documents,
        },
        {
          factor: 'relations',
          points: gain(evidence.neighbors, 20),
          max: 20,
          count: evidence.neighbors,
        },
        {
          factor: 'chronology',
          points: pair.periodsMeet ? 10 : 0,
          max: 10,
          count: pair.periodsMeet ? 1 : null,
        },
      ]
      if (competing.length > 0) {
        explanations.push({
          factor: 'competition',
          points: COMPETITION,
          max: 0,
          count: competing.length,
        })
      }
      return {
        key,
        acronym,
        expansion,
        shortForms,
        canonical,
        mentions,
        variants,
        totalMentions,
        score: explanations.reduce((sum, { points }) => sum + points, 0),
        explanations,
        ambiguous: competing.length > 0,
        competing,
        bothReferences: pair.bothReferences,
      }
    })
  )
  return candidates.sort(
    (a, b) => b.score - a.score || b.totalMentions - a.totalMentions || compareText(a.key, b.key)
  )
}
