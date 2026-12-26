/**
 * Which archive places, organizations, dates and times to propose as variants
 * of which canonical name (T3 of `odd/tasks/typed-entity-suggestions.md`,
 * S1/S3/S4). People have their own scored matcher in `entity-match-candidates`.
 *
 * Pure and local, and it only proposes: nothing is merged without approval.
 * Every name gets one key and only names with the same key are joined, so the
 * cost follows the number of names and not the number of pairs.
 */
import { entityNameWritingScore, normalizeEntityAliasKey } from '@entropia/store'
import type { EntityAliasSuggestion } from './entity-alias-suggestions'
import { createExclusionLookup, type AuthorityState } from './entity-authorities'
// Only the type: the reference data stays out of the main bundle.
import type { GeoEntry } from './entity-geo'
import { parseTemporal } from './entity-temporal'
import { foldText } from './text-fold'

export type TypedKind = 'place' | 'organization' | 'date' | 'year' | 'month' | 'day' | 'time'

export interface TypedSuggestionInput {
  kind: TypedKind
  values: readonly { value: string; mentions: number }[]
  aliases: readonly { alias: string; canonical: string }[]
  /** The reference names and rejected pairs of this kind only. */
  state: AuthorityState
  /** Without it, homonymous places cannot be told apart. Indexed once per array. */
  geo?: readonly GeoEntry[]
}

interface Name {
  key: string
  display: string
  mentions: number
}

/** The names that are written differently but read the same. */
interface Group {
  names: Name[]
  /** The owner's reference names among them. */
  references: string[]
  /** The canonical name the kind itself brings: a geographic name, an ISO date. */
  standard?: string
}

/** What a name reads as, or null when nothing certain can be said. */
type Identify = (name: string) => { id: string; standard?: string } | null

/** One key per name, the one aliases use; composed and decomposed accents are the same. */
function keyOf(name: string): string {
  return normalizeEntityAliasKey(name.normalize('NFC'))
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

/** Tags, whole or cut short, plain or (repeatedly) encoded: leftovers of an OCR table. */
const MARKUP = /[<>]|&(?:amp;)*(?:lt|gt|#0*6[02]|#x0*3[ce])(?![\p{L}\p{N}])|\b(?:col|row)span\s*=/iu

// --- Reading keys ------------------------------------------------------------

/** Words of a folded name; «S.A.», «EE.UU.» and «Y. P. F.» become one word each. */
function wordsOf(folded: string): string[] {
  return folded
    .replace(/['’`´]/g, '')
    .replace(/(?<![\p{L}\p{N}])\p{L}\.(?:\s+\p{L}\.)+/gu, (run) => `${run.replace(/[.\s]/g, '')} `)
    .replace(/(?<![\p{L}\p{N}])\p{L}{1,2}(?:\.\p{L}{1,2})+(?![\p{L}\p{N}])/gu, (run) =>
      run.replace(/\./g, '')
    )
    .replace(/&/g, ' y ')
    .split(/[^\p{L}\p{N}]+/u)
    .filter(Boolean)
}

/** ñ is a letter, not an accent: «Cañada» is not «Canadá». */
function placeKey(name: string): string {
  const folded = name.normalize('NFC').toLowerCase().split('ñ').map(foldText).join('ñ')
  return wordsOf(folded).join(' ')
}

/** Legal forms, each with its spellings; different forms are different companies. */
const LEGAL_FORMS: readonly [string, RegExp][] = [
  ['sa', / (?:sa|s a|sociedad anonima)$/],
  ['srl', / (?:srl|s r l|sociedad de responsabilidad limitada)$/],
  ['ltda', / (?:ltda|ltd|limitada|limited)$/],
]

function readOrganization(name: string): { base: string; form: string } {
  const words = wordsOf(foldText(name))
  const base = words
    // «Cía.» only where it means «Compañía», so the CIA keeps its name.
    .map((word, i) =>
      word === 'cia' && (i === 0 ? words.length > 1 : words[i - 1] === 'y') ? 'compania' : word
    )
    .join(' ')
  for (const [form, pattern] of LEGAL_FORMS) {
    if (pattern.test(base)) return { base: base.replace(pattern, ''), form }
  }
  return { base, form: '' }
}

function organizationIdentity(names: readonly string[]): Identify {
  const forms = new Map<string, Set<string>>()
  for (const { base, form } of names.map(readOrganization)) {
    if (form) forms.set(base, (forms.get(base) ?? new Set()).add(form))
  }
  return (name) => {
    const { base, form } = readOrganization(name)
    if (!base) return null
    // «Loma Negra» is its S.A. unless there is a S.R.L. too.
    return { id: (forms.get(base)?.size ?? 0) > 1 ? `${base}\n${form}` : base }
  }
}

type GeoIndex = Map<string, Map<string, GeoEntry>>

const geoIndexes = new WeakMap<readonly GeoEntry[], { exact: GeoIndex; plain: GeoIndex }>()

function geoIndexOf(geo: readonly GeoEntry[]): { exact: GeoIndex; plain: GeoIndex } {
  let index = geoIndexes.get(geo)
  if (!index) {
    index = { exact: new Map(), plain: new Map() }
    const add = (map: GeoIndex, key: string, entry: GeoEntry) => {
      const known = map.get(key)
      if (known) known.set(entry.id, entry)
      else map.set(key, new Map([[entry.id, entry]]))
    }
    for (const entry of geo) {
      for (const name of [entry.name, ...entry.variants]) {
        const key = placeKey(name)
        if (!key) continue
        add(index.exact, key, entry)
        // «Espana» is a misspelt «España», though «Cañada» is no «Canada».
        if (key.includes('ñ')) add(index.plain, key.replace(/ñ/g, 'n'), entry)
      }
    }
    geoIndexes.set(geo, index)
  }
  return index
}

function placeIdentity(geo: readonly GeoEntry[], references: readonly string[]): Identify {
  const { exact, plain } = geoIndexOf(geo)
  const catalogued = new Set(references.map(placeKey))
  const entriesOf = (key: string) => [...(exact.get(key) ?? plain.get(key) ?? new Map()).values()]
  return (name) => {
    const key = placeKey(name)
    if (!key) return null
    const [entry, ...homonyms]: GeoEntry[] = entriesOf(key)
    if (!entry) return { id: `name:${key}` }
    // Several places share the name: only the owner's own reference settles it.
    if (homonyms.length > 0) return catalogued.has(key) ? { id: `name:${key}` } : null
    // «Ciudad de México» cannot become «México», the country as well; but «Capital
    // Federal» is «Buenos Aires» although some town has that name too.
    const others = entriesOf(placeKey(entry.name)).filter(({ id }) => id !== entry.id)
    const certain =
      others.length === 0 || (entry.kind !== 'city' && others.every(({ kind }) => kind === 'city'))
    return { id: `geo:${entry.id}`, standard: certain ? entry.name : undefined }
  }
}

function temporalIdentity(kind: TypedKind): Identify {
  return (name) => {
    const parsed = parseTemporal(name)
    return parsed?.kind === kind ? { id: parsed.canonical, standard: parsed.canonical } : null
  }
}

// --- Suggestions ---------------------------------------------------------------

/** One entry per name, under its best written spelling. */
function mergeSpellings(values: TypedSuggestionInput['values']): Name[] {
  const spellings = new Map<string, Map<string, number>>()
  for (const { value, mentions } of values) {
    const key = keyOf(value)
    if (!key || MARKUP.test(value)) continue
    const counts = spellings.get(key) ?? new Map<string, number>()
    counts.set(value, (counts.get(value) ?? 0) + mentions)
    spellings.set(key, counts)
  }
  return [...spellings].map(([key, counts]) => {
    const [best] = [...counts].map(([display, mentions]) => ({ display, mentions })).sort(byQuality)
    const mentions = [...counts.values()].reduce((sum, count) => sum + count, 0)
    return { key, display: best!.display.trim().replace(/\s+/g, ' '), mentions }
  })
}

/**
 * Groups of names that read the same, most mentioned first. The canonical is
 * the owner's reference, else the name already used as canonical, else the
 * standard one, else the best written; it may have no mentions of its own.
 */
export function typedSuggestions(input: TypedSuggestionInput): EntityAliasSuggestion[] {
  const { kind, state } = input
  const names = mergeSpellings(input.values)
  const mentionsByKey = new Map(names.map(({ key, mentions }) => [key, mentions]))
  const references = state.authorities.map(({ name }) => name)
  const temporal = kind !== 'place' && kind !== 'organization'

  let identify: Identify
  if (temporal) identify = temporalIdentity(kind)
  else if (kind === 'place') identify = placeIdentity(input.geo ?? [], references)
  else identify = organizationIdentity([...names.map(({ display }) => display), ...references])

  const groups = new Map<string, Group>()
  function groupOf(name: string): Group | null {
    const identity = identify(name)
    if (!identity) return null
    let group = groups.get(identity.id)
    if (!group) {
      group = { names: [], references: [], standard: identity.standard }
      groups.set(identity.id, group)
    }
    return group
  }
  for (const name of names) groupOf(name.display)?.names.push(name)
  for (const reference of references) groupOf(reference)?.references.push(reference)

  const aliasKeys = new Set(input.aliases.map(({ alias }) => keyOf(alias)))
  const aliasesByCanonical = new Map<string, string[]>()
  for (const { alias, canonical } of input.aliases) {
    const key = keyOf(canonical)
    const known = aliasesByCanonical.get(key)
    if (known) known.push(alias)
    else aliasesByCanonical.set(key, [alias])
  }
  const isExcluded = createExclusionLookup(state)
  const rejected = new Set(state.exclusions.flatMap(({ a, b }) => [keyOf(a), keyOf(b)]))

  function canonicalOf(group: Group, open: Name[]): string | null {
    if (group.references.length === 1) return group.references[0]!
    // Two references that read the same are two entities; two dates never are.
    if (group.references.length > 1 && !temporal) return null
    const used = open.find(({ key }) => aliasesByCanonical.has(key))
    return used?.display ?? group.standard ?? open[0]?.display ?? null
  }

  const suggestions: EntityAliasSuggestion[] = []
  for (const group of groups.values()) {
    const open = group.names.filter(({ key }) => !aliasKeys.has(key)).sort(byQuality)
    const canonical = canonicalOf(group, open)
    if (canonical === null) continue
    const canonicalKey = keyOf(canonical)
    if (aliasKeys.has(canonicalKey)) continue

    // Rejected names cannot meet through the canonical either, now or before.
    const together = [canonical, ...(aliasesByCanonical.get(canonicalKey) ?? [])].filter((name) =>
      rejected.has(keyOf(name))
    )
    const variants: Name[] = []
    for (const name of open) {
      if (name.key === canonicalKey || aliasesByCanonical.has(name.key)) continue
      if (rejected.has(name.key)) {
        if (together.some((other) => isExcluded(name.display, other))) continue
        together.push(name.display)
      }
      variants.push(name)
    }
    if (variants.length === 0) continue

    const mentions = mentionsByKey.get(canonicalKey) ?? 0
    suggestions.push({
      canonical,
      mentions,
      variants: variants.sort((a, b) => compareText(a.key, b.key)).map(({ display }) => display),
      totalMentions: variants.reduce((sum, name) => sum + name.mentions, mentions),
    })
  }
  return suggestions.sort(
    (a, b) =>
      b.totalMentions - a.totalMentions || compareText(keyOf(a.canonical), keyOf(b.canonical))
  )
}

// --- Collisions ------------------------------------------------------------------

/** The type names are stored under: one for all dates and times, one for organizations. */
function storedType(type: string): string {
  if (type === 'institution') return 'organization'
  return ['year', 'month', 'day', 'time'].includes(type) ? 'date' : type
}

const typesByName = new WeakMap<
  readonly { value: string; type: string }[],
  Map<string, Set<string>>
>()

/** The two sides of a merge: the name that becomes an alias, and the one it leads to. */
export type MergeRole = 'variant' | 'canonical'

/**
 * Whether another type of entity stands in the way of merging this name. An
 * alias applies to every type but renames only the variant, so a variant no
 * other type can have. A canonical name stays as it is: other types may share
 * it, unless it is only theirs and the merge would lead to another entity.
 * `all` is indexed once per array: pass a new one when the archive changes.
 */
export function typedCollision(
  name: string,
  kind: TypedKind | 'person',
  role: MergeRole,
  all: readonly { value: string; type: string }[]
): boolean {
  let index = typesByName.get(all)
  if (!index) {
    index = new Map()
    for (const { value, type } of all) {
      const key = keyOf(value)
      index.set(key, (index.get(key) ?? new Set()).add(storedType(type)))
    }
    typesByName.set(all, index)
  }
  const own = storedType(kind)
  const types = index.get(keyOf(name)) ?? new Set<string>()
  if (role === 'canonical' && types.has(own)) return false
  return [...types].some((type) => type !== own)
}
