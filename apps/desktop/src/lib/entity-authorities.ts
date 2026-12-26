/**
 * Device-local reference names and exclusions for entity disambiguation
 * (T3 of `odd/tasks/entity-disambiguation.md`, S1/S3/S8).
 *
 * Everything lives in `app_settings` of the open archive, which device sync does
 * not carry: one row for people and one per other kind of entity. The helpers
 * are pure and return the same object when nothing changes; only
 * {@link updateAuthorityState} writes, and always over a state it has just read
 * and validated, so unreadable data is never replaced.
 */
import { normalizeEntityAliasKey } from '@entropia/store'
import { settingsGet, settingsSet } from './settings'

/** Years in which the entity is reliably known to be active; never birth or upload dates. */
export interface AuthorityActivity {
  from: number
  to: number
}

export interface Authority {
  /** Stable identity: two homonyms share a name, never an id. */
  id: string
  name: string
  activity?: AuthorityActivity
  relations?: string[]
  places?: string[]
}

/** An authority still to be added; without an id one is generated. */
export type AuthorityDraft = Omit<Authority, 'id'> & { id?: string }

/** "These two names are not the same entity", whichever of them is canonical. */
export interface PairExclusion {
  a: string
  b: string
  /** Set when the pair was excluded as part of a whole group. */
  groupId?: string
}

export interface AuthorityState {
  version: 1
  authorities: Authority[]
  exclusions: PairExclusion[]
}

export type AuthorityErrorCode =
  | 'missing_name'
  | 'invalid_activity'
  | 'invalid_details'
  | 'duplicate_id'
  /** The name exists and nothing proves whether this is the same entity. */
  | 'ambiguous_name'
  | 'unknown_id'
  | 'invalid_pair'
  | 'corrupt_data'
  | 'unsupported_version'

/** Carries a code for the interface to translate; nothing was changed or saved. */
export class AuthorityError extends Error {
  constructor(readonly code: AuthorityErrorCode) {
    super(`entity authorities: ${code}`)
    this.name = 'AuthorityError'
  }
}

export const ENTITY_AUTHORITIES_SETTING = 'entity_authorities'

export function emptyAuthorityState(): AuthorityState {
  return { version: 1, authorities: [], exclusions: [] }
}

function cleanText(value: string): string {
  return value.normalize('NFC').trim().replace(/\s+/g, ' ')
}

/** The archive's own alias key, so exclusions match the values it compares. */
function nameKey(value: string): string {
  return normalizeEntityAliasKey(value.normalize('NFC'))
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return value !== null && typeof value === 'object' && !Array.isArray(value)
}

function isYear(value: unknown): value is number {
  return typeof value === 'number' && Number.isInteger(value) && value >= 1 && value <= 9999
}

// --- Catalogue -------------------------------------------------------------

function cleanList(value: unknown): string[] | undefined {
  if (value === undefined) return undefined
  if (!Array.isArray(value) || value.some((entry) => typeof entry !== 'string')) {
    throw new AuthorityError('invalid_details')
  }
  const byKey = new Map<string, string>()
  for (const entry of (value as string[]).map(cleanText)) {
    if (entry && !byKey.has(nameKey(entry))) byKey.set(nameKey(entry), entry)
  }
  return byKey.size > 0 ? [...byKey.values()] : undefined
}

/** Validates and tidies everything but the id; throws rather than repairing. */
function cleanDetails(value: Record<string, unknown>): Omit<Authority, 'id'> {
  const name = typeof value.name === 'string' ? cleanText(value.name) : ''
  if (!name) throw new AuthorityError('missing_name')
  const result: Omit<Authority, 'id'> = { name }
  if (value.activity !== undefined) {
    const { from, to } = isRecord(value.activity) ? value.activity : {}
    if (!isYear(from) || !isYear(to) || from > to) throw new AuthorityError('invalid_activity')
    result.activity = { from, to }
  }
  const relations = cleanList(value.relations)
  if (relations) result.relations = relations
  const places = cleanList(value.places)
  if (places) result.places = places
  return result
}

function cleanAuthority(draft: AuthorityDraft): Authority {
  return { id: draft.id?.trim() || crypto.randomUUID(), ...cleanDetails({ ...draft }) }
}

function sameDetails(a: Authority, b: Authority): boolean {
  const details = ({ activity, relations, places }: Authority) =>
    JSON.stringify([
      activity ? [activity.from, activity.to] : null,
      (relations ?? []).map(nameKey).sort(),
      (places ?? []).map(nameKey).sort(),
    ])
  return details(a) === details(b)
}

function disjointActivity(a: Authority, b: Authority): boolean {
  if (!a.activity || !b.activity) return false
  return a.activity.to < b.activity.from || b.activity.to < a.activity.from
}

/** Every authority with this name; more than one means the name is ambiguous. */
export function findAuthoritiesByName(state: AuthorityState, name: string): Authority[] {
  const key = nameKey(name)
  return state.authorities.filter((authority) => nameKey(authority.name) === key)
}

/** The groups of different authorities that share one name. */
export function findHomonyms(state: AuthorityState): Authority[][] {
  const byName = new Map<string, Authority[]>()
  for (const authority of state.authorities) {
    const key = nameKey(authority.name)
    byName.set(key, [...(byName.get(key) ?? []), authority])
  }
  return [...byName.values()].filter((group) => group.length > 1)
}

/** Adds one authority; a name already present needs `allowHomonym`. */
export function addAuthority(
  state: AuthorityState,
  draft: AuthorityDraft,
  options: { allowHomonym?: boolean } = {}
): AuthorityState {
  const authority = cleanAuthority(draft)
  if (state.authorities.some(({ id }) => id === authority.id)) {
    throw new AuthorityError('duplicate_id')
  }
  if (!options.allowHomonym && findAuthoritiesByName(state, authority.name).length > 0) {
    throw new AuthorityError('ambiguous_name')
  }
  return { ...state, authorities: [...state.authorities, authority] }
}

/** Replaces the authority with the same id; taking another's name needs `allowHomonym`. */
export function updateAuthority(
  state: AuthorityState,
  authority: Authority,
  options: { allowHomonym?: boolean } = {}
): AuthorityState {
  const current = state.authorities.find(({ id }) => id === authority.id)
  if (!current) throw new AuthorityError('unknown_id')
  const next = cleanAuthority(authority)
  if (
    !options.allowHomonym &&
    nameKey(next.name) !== nameKey(current.name) &&
    findAuthoritiesByName(state, next.name).length > 0
  ) {
    throw new AuthorityError('ambiguous_name')
  }
  return {
    ...state,
    authorities: state.authorities.map((entry) => (entry === current ? next : entry)),
  }
}

export function removeAuthority(state: AuthorityState, id: string): AuthorityState {
  const authorities = state.authorities.filter((authority) => authority.id !== id)
  if (authorities.length === state.authorities.length) throw new AuthorityError('unknown_id')
  return { ...state, authorities }
}

export interface AuthorityImportConflict<T extends AuthorityDraft = AuthorityDraft> {
  entry: T
  code: AuthorityErrorCode
  /** What the catalogue already holds under that id or name. */
  existing: Authority[]
}

export interface AuthorityImportResult<T extends AuthorityDraft = AuthorityDraft> {
  state: AuthorityState
  added: Authority[]
  /** The added ones whose name another authority already had. */
  homonyms: Authority[]
  /** Existing authorities an entry repeated exactly. */
  unchanged: Authority[]
  /** Entries left out; the catalogue keeps what it had. */
  conflicts: AuthorityImportConflict<T>[]
}

/**
 * Adds a list without ever changing an existing authority. A repeated name is
 * a homonym only when the entry brings its own id or its activity cannot
 * overlap the existing one; otherwise it is reported for the owner to decide.
 */
export function importAuthorities<T extends AuthorityDraft>(
  state: AuthorityState,
  entries: readonly T[]
): AuthorityImportResult<T> {
  const result: AuthorityImportResult<T> = {
    state,
    added: [],
    homonyms: [],
    unchanged: [],
    conflicts: [],
  }
  const byId = new Map(state.authorities.map((authority) => [authority.id, authority]))
  const byName = new Map<string, Authority[]>()
  for (const authority of state.authorities) {
    const key = nameKey(authority.name)
    byName.set(key, [...(byName.get(key) ?? []), authority])
  }

  for (const entry of entries) {
    let authority: Authority
    try {
      authority = cleanAuthority(entry)
    } catch (error) {
      if (!(error instanceof AuthorityError)) throw error
      result.conflicts.push({ entry, code: error.code, existing: [] })
      continue
    }

    const sameId = byId.get(authority.id)
    if (sameId) {
      if (sameId.name === authority.name && sameDetails(sameId, authority)) {
        result.unchanged.push(sameId)
      } else {
        result.conflicts.push({ entry, code: 'duplicate_id', existing: [sameId] })
      }
      continue
    }

    const key = nameKey(authority.name)
    const sameName = byName.get(key) ?? []
    if (!entry.id?.trim() && sameName.length > 0) {
      const repeated = sameName.find((existing) => sameDetails(existing, authority))
      if (repeated) {
        result.unchanged.push(repeated)
        continue
      }
      if (!sameName.every((existing) => disjointActivity(existing, authority))) {
        result.conflicts.push({ entry, code: 'ambiguous_name', existing: sameName })
        continue
      }
    }

    byId.set(authority.id, authority)
    byName.set(key, [...sameName, authority])
    result.added.push(authority)
    if (sameName.length > 0) result.homonyms.push(authority)
  }

  if (result.added.length > 0) {
    result.state = { ...state, authorities: [...state.authorities, ...result.added] }
  }
  return result
}

// --- Exclusions ------------------------------------------------------------

/** One key for both directions, or null when the names are not two. */
function pairKey(a: string, b: string): string | null {
  const [first, second] = [nameKey(a), nameKey(b)].sort() as [string, string]
  // A normalized name never holds a line break, so it separates them safely.
  return first && first !== second ? `${first}\n${second}` : null
}

function requirePairKey(a: string, b: string): string {
  const key = pairKey(a, b)
  if (!key) throw new AuthorityError('invalid_pair')
  return key
}

/** Snapshot check for candidate generation: was this very association excluded? */
export function createExclusionLookup(state: AuthorityState): (a: string, b: string) => boolean {
  const keys = new Set(state.exclusions.map(({ a, b }) => pairKey(a, b)))
  return (a, b) => {
    const key = pairKey(a, b)
    return key !== null && keys.has(key)
  }
}

export function excludePair(state: AuthorityState, a: string, b: string): AuthorityState {
  const key = requirePairKey(a, b)
  if (state.exclusions.some((pair) => !pair.groupId && pairKey(pair.a, pair.b) === key)) {
    return state
  }
  return { ...state, exclusions: [...state.exclusions, { a: cleanText(a), b: cleanText(b) }] }
}

/**
 * Excludes every pair among the names (canonical and variants), so the group
 * cannot come back under another canonical. The id restores it as a whole.
 */
export function excludeGroup(
  state: AuthorityState,
  names: readonly string[]
): { state: AuthorityState; groupId: string } {
  const byKey = new Map<string, string>()
  for (const name of names.map(cleanText)) {
    if (name && !byKey.has(nameKey(name))) byKey.set(nameKey(name), name)
  }
  const members = [...byKey.values()]
  if (members.length < 2) throw new AuthorityError('invalid_pair')
  const pairs = members.flatMap((a, index) => members.slice(index + 1).map((b) => ({ a, b })))

  const wanted = new Set(pairs.map(({ a, b }) => pairKey(a, b)))
  const groups = new Map<string, (string | null)[]>()
  for (const { a, b, groupId } of state.exclusions) {
    if (groupId) groups.set(groupId, [...(groups.get(groupId) ?? []), pairKey(a, b)])
  }
  for (const [groupId, keys] of groups) {
    if (keys.length === wanted.size && keys.every((key) => wanted.has(key))) {
      return { state, groupId }
    }
  }

  const groupId = crypto.randomUUID()
  const added = pairs.map((pair) => ({ ...pair, groupId }))
  return { state: { ...state, exclusions: [...state.exclusions, ...added] }, groupId }
}

function keepExclusions(
  state: AuthorityState,
  keep: (pair: PairExclusion) => boolean
): AuthorityState {
  const exclusions = state.exclusions.filter(keep)
  return exclusions.length === state.exclusions.length ? state : { ...state, exclusions }
}

/** Lets this association be suggested again, however it was excluded. */
export function restorePair(state: AuthorityState, a: string, b: string): AuthorityState {
  const key = requirePairKey(a, b)
  return keepExclusions(state, (pair) => pairKey(pair.a, pair.b) !== key)
}

/** Undoes one group exclusion; pairs excluded separately stay excluded. */
export function restoreGroup(state: AuthorityState, groupId: string): AuthorityState {
  return keepExclusions(state, (pair) => pair.groupId !== groupId)
}

// --- Pasted and imported lists ---------------------------------------------

export type AuthorityListErrorCode =
  | 'missing_name'
  | 'invalid_activity'
  | 'unexpected_columns'
  | 'malformed_quote'
  | 'duplicate_column'

export type AuthorityListEntry = AuthorityDraft & { line: number }

export interface AuthorityList {
  entries: AuthorityListEntry[]
  /** Lines left out, numbered from 1. */
  errors: { line: number; code: AuthorityListErrorCode }[]
  /** Header columns that were not understood, as written. */
  ignoredColumns: string[]
}

type Column = 'id' | 'name' | 'from' | 'to' | 'relations' | 'places'

const COLUMN_NAMES: Record<Column, readonly string[]> = {
  id: ['id'],
  name: [
    'name',
    'canonical',
    'nombre',
    'canonico',
    'canónico',
    'nombre canonico',
    'nombre canónico',
  ],
  from: ['from', 'activity_from', 'desde', 'actividad desde'],
  to: ['to', 'activity_to', 'hasta', 'actividad hasta'],
  relations: ['relations', 'relaciones'],
  places: ['places', 'lugares'],
}

const DEFAULT_COLUMNS: readonly Column[] = ['name', 'from', 'to']

function columnOf(header: string): Column | null {
  const key = nameKey(header)
  const found = Object.entries(COLUMN_NAMES).find(([, names]) => names.includes(key))
  return found ? (found[0] as Column) : null
}

interface ListRecord {
  line: number
  cells: string[]
  malformed: boolean
}

/** RFC 4180 records; a quote is only special at the start of a cell. */
function readRecords(text: string, delimiter: string): ListRecord[] {
  const records: ListRecord[] = []
  let line = 1
  let index = 0
  while (index < text.length) {
    const record: ListRecord = { line, cells: [], malformed: false }
    let ended = false
    while (!ended) {
      let cell = ''
      const quoted = /^[^\S\n\t]*"/.exec(text.slice(index, index + 32))
      if (quoted) {
        index += quoted[0].length
        for (;;) {
          const close = text.indexOf('"', index)
          if (close === -1) {
            record.malformed = true
            index = text.length
            break
          }
          cell += text.slice(index, close)
          index = close + 1
          if (text[index] !== '"') break
          cell += '"'
          index += 1
        }
        line += cell.split('\n').length - 1
      }
      const start = index
      while (index < text.length && text[index] !== '\n' && text[index] !== delimiter) index += 1
      const rest = text.slice(start, index)
      if (quoted && rest.trim()) record.malformed = true
      record.cells.push(cleanText(cell + rest))
      ended = text[index] !== delimiter
      index += 1
    }
    line += 1
    records.push(record)
  }
  return records
}

function readTable(text: string): { records: ListRecord[]; header: string[] | null } {
  const tables = ['\t', ';', ','].map((delimiter) =>
    readRecords(text, delimiter).filter(({ cells, malformed }) => malformed || cells.some(Boolean))
  )
  for (const records of tables) {
    const first = records[0]
    if (first && !first.malformed && first.cells.some((cell) => columnOf(cell) === 'name')) {
      return { records, header: first.cells }
    }
  }
  const split = tables.find((records) => records.some(({ cells }) => cells.length > 1))
  return { records: split ?? tables[2]!, header: null }
}

/**
 * Reads a pasted or imported list. `txt` takes each line as one name; `auto`
 * also understands comma, semicolon or tab separated columns: `name, from, to`
 * without a header, or any order with one (relations and places split by `|`).
 * A line that cannot be read with certainty is reported, never guessed.
 */
export function parseAuthorityList(text: string, format: 'auto' | 'txt' = 'auto'): AuthorityList {
  const source = text.replace(/^\uFEFF/, '').replace(/\r\n?/g, '\n')
  const list: AuthorityList = { entries: [], errors: [], ignoredColumns: [] }
  if (format === 'txt') {
    source.split('\n').forEach((raw, index) => {
      const name = cleanText(raw)
      if (name) list.entries.push({ line: index + 1, name })
    })
    return list
  }

  const { records, header } = readTable(source)
  const columns = header ? header.map(columnOf) : DEFAULT_COLUMNS
  if (header) {
    list.ignoredColumns = header.filter((cell) => cell && !columnOf(cell))
    const known = columns.filter(Boolean)
    if (new Set(known).size < known.length) {
      list.errors.push({ line: records[0]!.line, code: 'duplicate_column' })
      return list
    }
  }

  for (const { line, cells, malformed } of header ? records.slice(1) : records) {
    const cell = (column: Column) => cells[columns.indexOf(column)] ?? ''
    const fail = (code: AuthorityListErrorCode) => list.errors.push({ line, code })
    if (malformed) {
      fail('malformed_quote')
      continue
    }
    if (cells.slice(columns.length).some(Boolean)) {
      fail('unexpected_columns')
      continue
    }
    if (!cell('name')) {
      fail('missing_name')
      continue
    }
    const entry: AuthorityListEntry = { line, name: cell('name') }
    if (cell('id')) entry.id = cell('id')
    if (cell('from') || cell('to')) {
      const years = [cell('from'), cell('to')]
      const [from, to] = years.map(Number) as [number, number]
      if (!years.every((year) => /^\d{1,4}$/.test(year)) || !isYear(from) || from > to) {
        fail('invalid_activity')
        continue
      }
      entry.activity = { from, to }
    }
    for (const column of ['relations', 'places'] as const) {
      const values = cleanList(cell(column).split('|'))
      if (values) entry[column] = values
    }
    list.entries.push(entry)
  }
  return list
}

// --- Archive-local storage -------------------------------------------------

function parseState(raw: string | null): AuthorityState {
  if (raw === null) return emptyAuthorityState()
  try {
    const value: unknown = JSON.parse(raw)
    if (isRecord(value) && typeof value.version === 'number' && value.version > 1) {
      throw new AuthorityError('unsupported_version')
    }
    if (
      !isRecord(value) ||
      value.version !== 1 ||
      !Array.isArray(value.authorities) ||
      !Array.isArray(value.exclusions)
    ) {
      throw new AuthorityError('corrupt_data')
    }
    const authorities = value.authorities.map((entry: unknown): Authority => {
      if (!isRecord(entry) || typeof entry.id !== 'string' || !entry.id.trim()) {
        throw new AuthorityError('corrupt_data')
      }
      return { id: entry.id, ...cleanDetails(entry) }
    })
    if (new Set(authorities.map(({ id }) => id)).size < authorities.length) {
      throw new AuthorityError('corrupt_data')
    }
    const exclusions = value.exclusions.map((entry: unknown): PairExclusion => {
      const { a, b, groupId } = isRecord(entry) ? entry : {}
      if (typeof a !== 'string' || typeof b !== 'string' || !pairKey(a, b)) {
        throw new AuthorityError('corrupt_data')
      }
      if (groupId === undefined) return { a, b }
      if (typeof groupId !== 'string' || !groupId) throw new AuthorityError('corrupt_data')
      return { a, b, groupId }
    })
    return { version: 1, authorities, exclusions }
  } catch (error) {
    if (error instanceof AuthorityError && error.code === 'unsupported_version') throw error
    throw new AuthorityError('corrupt_data')
  }
}

/** Each scope is a separate row; without one it is the row of people. */
function settingKey(scope?: string): string {
  return scope ? `${ENTITY_AUTHORITIES_SETTING}_${scope}` : ENTITY_AUTHORITIES_SETTING
}

/**
 * Reads the open archive's state. Rejects when the read fails or the data is
 * unreadable, so a caller never mistakes lost exclusions for an empty list.
 */
export async function loadAuthorityState(scope?: string): Promise<AuthorityState> {
  return parseState(await settingsGet(settingKey(scope)))
}

let lastUpdate: Promise<unknown> = Promise.resolve()

/**
 * Applies one change over the stored state and saves it. Changes run one at a
 * time, and nothing is written when the read, the change or validation fails.
 */
export function updateAuthorityState(
  change: (state: AuthorityState) => AuthorityState,
  scope?: string
): Promise<AuthorityState> {
  const update = lastUpdate.then(async () => {
    const current = await loadAuthorityState(scope)
    const next = change(current)
    if (next === current) return current
    const raw = JSON.stringify(next)
    const saved = parseState(raw)
    await settingsSet(settingKey(scope), raw)
    return saved
  })
  lastUpdate = update.catch(() => undefined)
  return update
}
