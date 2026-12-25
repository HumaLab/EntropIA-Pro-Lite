import { invoke } from '@tauri-apps/api/core'

/**
 * Extraction with a user-defined schema (T-51): the user names the fields
 * once and a batch fills one record per case the text describes. The schema
 * runs as a batch operation `schema:<id>`; its records are read back here.
 */

export type SchemaFieldType = 'text' | 'number' | 'date' | 'boolean' | 'group'

export const MAX_GROUP_DEPTH = 5

export interface SchemaField {
  name: string
  description: string
  /** One ship, many cargoes: the field holds a list. */
  repeatable: boolean
  /** Validation and prompt hint; absent (legacy schemas) means 'text'. */
  type?: SchemaFieldType
  children?: SchemaField[]
  /** Empty values are flagged `missing_required` instead of passing silent. */
  required?: boolean
  /** Canonical values; absent or empty means any. Matched case- and
      accent-insensitively by the backend, stored in canonical form. */
  allowed_values?: string[]
}

/**
 * A schema field being edited, with a client-only stable key. The key lets
 * field state (drafts, focus, DnD) follow the field instead of its array
 * index, so moving/inserting/duplicating/deleting never mixes fields up.
 * Never sent to the backend: strip it before saving (see stripFieldKeys).
 */
export interface SchemaFieldDraft extends SchemaField {
  key: string
  children?: SchemaFieldDraft[]
  allowedText?: string
}

let fieldKeySeed = 0

/** A fresh client-only key for one draft field (unique per session). */
export function newFieldKey(): string {
  fieldKeySeed += 1
  return `field-${fieldKeySeed}`
}

/** Attach fresh client keys to a field list when an edit session starts. */
export function toFieldDrafts(fields: SchemaField[]): SchemaFieldDraft[] {
  return fields.map(({ children, ...field }) => ({
    ...field,
    key: newFieldKey(),
    ...(field.allowed_values && { allowed_values: [...field.allowed_values] }),
    ...(children && { children: toFieldDrafts(children) }),
  }))
}

/** An empty draft field for insert-below and append. */
export function blankFieldDraft(): SchemaFieldDraft {
  return {
    name: '',
    description: '',
    repeatable: false,
    type: 'text',
    required: false,
    allowed_values: [],
    key: newFieldKey(),
  }
}

/**
 * Drop the client-only keys before saving, so `fields_json` keeps exactly
 * its old shape (and the reorder still lands as a new schema version,
 * which is intended: order already feeds the prompt, the CSV and the hash).
 */
export function stripFieldKeys(fields: SchemaFieldDraft[]): SchemaField[] {
  return fields.map(({ key: _key, allowedText: _text, children, ...field }) => ({
    ...field,
    ...(children && { children: stripFieldKeys(children) }),
  }))
}

export function validSchemaFields(fields: SchemaField[], depth = 0): boolean {
  const names = new Set<string>()
  return fields.every((field) => {
    const name = field.name.trim()
    if (!name || name === '_issues' || names.has(name.toLowerCase())) return false
    names.add(name.toLowerCase())
    if (field.type !== 'group') return !field.children?.length
    return (
      depth < MAX_GROUP_DEPTH &&
      !!field.children?.length &&
      validSchemaFields(field.children, depth + 1)
    )
  })
}

function hasContent(value: unknown): boolean {
  if (typeof value === 'string') return !!value.trim()
  return !!value && typeof value === 'object' && Object.values(value).some(hasContent)
}

function matchesRecord(record: unknown, fields: SchemaField[]): boolean {
  if (!record || typeof record !== 'object' || Array.isArray(record)) return false
  if (Object.keys(record).length !== fields.length) return false
  return fields.every((field) => {
    const name = field.name.trim()
    if (!Object.hasOwn(record, name)) return false
    const value = (record as Record<string, unknown>)[name]
    const matches = (item: unknown) =>
      field.type === 'group' ? matchesRecord(item, field.children ?? []) : typeof item === 'string'
    const valid = field.repeatable
      ? Array.isArray(value) && value.every(matches)
      : value === null || matches(value)
    return valid && (field.type !== 'group' || !field.required || hasContent(value))
  })
}

/** Examples use exact names at every level, with string leaves even for typed fields. */
export function validOutputExample(json: string, fields: SchemaField[]): boolean {
  let records: unknown
  try {
    records = JSON.parse(json)
  } catch {
    return false
  }
  return (
    Array.isArray(records) &&
    validSchemaFields(fields) &&
    records.every((record) => matchesRecord(record, fields))
  )
}

export interface ExtractionSchema {
  /** Empty for a schema not saved yet. */
  id: string
  name: string
  fields: SchemaField[]
  clarifications?: string
  output_example_json?: string
  /** OpenRouter model for this schema (T-26); '' uses the general one. */
  model: string
}

export interface FieldIssue {
  field: string
  code: string
}

/** A stored record: declared fields plus, when validation flagged
    something, `_issues`. Keys starting with `_` are never data columns. */
export interface ExtractionRecord {
  [name: string]: string | string[] | null | FieldIssue[] | ExtractionRecord | ExtractionRecord[]
}

export interface ExtractionRecordRow {
  id?: string
  edited?: boolean
  item_id: string
  item_title: string
  asset_id: string
  record: ExtractionRecord
  /** The content version the run executed; null for pre-0067 rows. */
  version_no?: number | null
  /** When the producing run executed; null when unknown. */
  run_created_at?: number | null
}

/** Filters for the paged results explorer; `version` carries a version id
    or `'legacy'` for the pre-0067 rows whose provenance is unknown. */
export interface RecordsFilter {
  issues_only?: boolean
  version?: string
  query?: string
}

export interface RecordsPage {
  records: ExtractionRecordRow[]
  total: number
}

export interface SchemaVersionRow {
  fields?: SchemaField[]
  id: string
  version_no: number
  created_at: number
  record_count: number
}

/** The stable version id for rows whose version is unknown. */
export const LEGACY_VERSION = 'legacy'

/** Page size of the results explorer table. */
export const RESULTS_PAGE_SIZE = 50

export function listSchemas(): Promise<ExtractionSchema[]> {
  return invoke<ExtractionSchema[]>('extraction_schemas_list')
}

export function saveSchema(schema: ExtractionSchema): Promise<ExtractionSchema> {
  return invoke<ExtractionSchema>('extraction_schema_save', { schema })
}

export function deleteSchema(schemaId: string): Promise<void> {
  return invoke('extraction_schema_delete', { schemaId })
}

export function listRecords(schemaId: string): Promise<ExtractionRecordRow[]> {
  return invoke<ExtractionRecordRow[]>('extraction_records_list', { schemaId })
}

export function editExtractionRecord(
  recordId: string,
  expected: ExtractionRecord,
  record: ExtractionRecord
): Promise<void> {
  return invoke('extraction_record_edit', { recordId, expected, record })
}

export function restoreExtractionRecord(
  recordId: string,
  expected: ExtractionRecord
): Promise<void> {
  return invoke('extraction_record_restore', { recordId, expected })
}

export function pageRecords(
  schemaId: string,
  offset: number,
  limit: number,
  filter: RecordsFilter
): Promise<RecordsPage> {
  return invoke<RecordsPage>('extraction_records_page', { schemaId, offset, limit, filter })
}

export function listVersions(schemaId: string): Promise<SchemaVersionRow[]> {
  return invoke<SchemaVersionRow[]>('extraction_schema_versions_list', { schemaId })
}

/** Counts from a revalidation pass: rows re-checked and rows carrying issues now. */
export interface RevalidateSummary {
  checked: number
  with_issues: number
}

/**
 * Re-checks every stored record of a schema against its current rules, in
 * the backend, without calling any model. Values are never rewritten, only
 * `_issues` is recomputed.
 */
export function revalidateRecords(schemaId: string): Promise<RevalidateSummary> {
  return invoke<RevalidateSummary>('extraction_records_revalidate', { schemaId })
}

/**
 * Every record matching the filters, oldest page first: the backend pages
 * at most 200 rows, so exports loop until a short page arrives. Filtered
 * server-side, so exports respect exactly what the table shows.
 */
export async function fetchAllRecords(
  schemaId: string,
  filter: RecordsFilter
): Promise<ExtractionRecordRow[]> {
  const all: ExtractionRecordRow[] = []
  for (;;) {
    const page = await pageRecords(schemaId, all.length, 200, filter)
    all.push(...page.records)
    if (page.records.length < 200) break
  }
  return all
}

/** Largest random sample a trial takes; the backend enforces the same limit. */
export const MAX_TRIAL_SIZE = 10

export interface TrialParams {
  max_tokens: number | null
  temperature: number | null
  top_p: number | null
  reasoning: string | null
}

/** One asset of a sample in one run: `records` or `error`, never both. */
export interface TrialResult {
  asset_id: string
  run_no: number
  schema_version_no: number | null
  provider: string | null
  model_id: string | null
  params: TrialParams | null
  /** `[]` means the model found no case. */
  records: ExtractionRecord[] | null
  error: string | null
  created_at: number
}

/** A random sample of assets a schema is tried on before the full batch.
    Its results never mix with the records the batch stores. */
export interface TrialSample {
  id: string
  schema_id: string
  created_at: number
  assets: {
    asset_id: string
    item_id: string
    item_title: string
    /** 1-based page inside its PDF; null for a loose file. */
    page_number?: number | null
  }[]
  results: TrialResult[]
}

/** Draws `size` random assets with text; fewer when there are not enough. */
export function createTrialSample(
  schemaId: string,
  collectionIds: string[],
  size: number
): Promise<TrialSample> {
  return invoke<TrialSample>('extraction_trial_sample_create', { schemaId, collectionIds, size })
}

/** Samples of a schema, newest first. */
export function listTrialSamples(schemaId: string): Promise<TrialSample[]> {
  return invoke<TrialSample[]>('extraction_trial_samples_list', { schemaId })
}

/** Runs one asset with the saved schema and the current settings. A model
    failure resolves with `error` set; only a rejected request throws. */
export function runTrialAsset(
  sampleId: string,
  assetId: string,
  runNo: number
): Promise<TrialResult> {
  return invoke<TrialResult>('extraction_trial_run_asset', { sampleId, assetId, runNo })
}

export function deleteTrialSample(sampleId: string): Promise<void> {
  return invoke('extraction_trial_sample_delete', { sampleId })
}

/** The batch operation that runs `schemaId`. */
export function schemaOperation(schemaId: string): string {
  return `schema:${schemaId}`
}

/** A list cell joins its values with "; ", the way a spreadsheet reads them. */
export function cellText(value: string | string[] | null | undefined): string {
  if (Array.isArray(value)) return value.join('; ')
  return value ?? ''
}

/** The validation findings of a record (`_issues`), or an empty list when
    the backend found nothing. Any other `_`-prefixed key is ignored. */
export function recordIssues(record: ExtractionRecord): FieldIssue[] {
  const issues = record._issues
  if (!Array.isArray(issues)) return []
  if (!issues.every((entry) => typeof entry === 'object' && entry !== null)) return []
  return issues as FieldIssue[]
}

/** The value of a declared field for display; `_`-prefixed keys and
    unexpected shapes read as empty (they are never data columns). */
export function recordCell(record: ExtractionRecord, name: string): string | string[] | null {
  if (name.startsWith('_')) return null
  return scalarCell(record[name])
}

export function scalarCell(value: ExtractionRecord[string] | undefined): string | string[] | null {
  if (typeof value === 'string' || value === null || value === undefined) return value ?? null
  if (Array.isArray(value) && value.every((item) => typeof item === 'string')) return value
  return null
}

/** `field:code` pairs for one record, joined the way the CSV cell shows them. */
export function issuesText(record: ExtractionRecord): string {
  return recordIssues(record)
    .map((issue) => `${issue.field}:${issue.code}`)
    .join('; ')
}

/**
 * One export entry per record: the document title, the content version (or
 * null for legacy rows) and the record whole, `_issues` included — in
 * JSON/JSONL `_issues` is data, not a display annotation.
 */
export interface RecordsExportEntry {
  document: string
  version_no: number | null
  record: ExtractionRecord
}

export function exportEntries(rows: ExtractionRecordRow[]): RecordsExportEntry[] {
  return rows.map((row) => ({
    document: row.item_title,
    version_no: row.version_no ?? null,
    record: row.record,
  }))
}

/** Pretty array: one entry per record, readable in an editor. */
export function recordsJson(rows: ExtractionRecordRow[]): string {
  return JSON.stringify(exportEntries(rows), null, 2)
}

/** One compact object per line, with a trailing newline; empty when there
    is nothing to write. */
export function recordsJsonl(rows: ExtractionRecordRow[]): string {
  if (rows.length === 0) return ''
  return (
    exportEntries(rows)
      .map((entry) => JSON.stringify(entry))
      .join('\n') + '\n'
  )
}

/**
 * One row per record, the document title first. Quoted per RFC 4180 and
 * opened with a BOM so a spreadsheet reads the accents.
 *
 * Cells that open with `=`, `+`, `-`, `@`, TAB or CR get a leading `'`
 * (the spreadsheet text marker) before quoting, so they cannot run as a
 * formula (OWASP CSV injection). Plain negative numbers like `-12` take
 * the prefix too: telling them apart from `-2+2` is not worth the risk.
 */
export function recordsCsv(
  schema: ExtractionSchema,
  rows: ExtractionRecordRow[],
  documentHeading: string,
  issuesHeading = 'issues'
): string {
  const neutralize = (text: string) => (/^[=+\-@\t\r]/.test(text) ? `'${text}` : text)
  const quote = (text: string) => `"${neutralize(text).replaceAll('"', '""')}"`
  // `_issues` is metadata, never a data column; it collapses into one
  // trailing column listing `field:code` pairs, only when needed.
  const withIssues = rows.some((row) => recordIssues(row.record).length > 0)
  const header = [
    documentHeading,
    ...schema.fields.map((field) => field.name),
    ...(withIssues ? [issuesHeading] : []),
  ]
  const lines = rows.map((row) =>
    [
      row.item_title,
      ...schema.fields.map((field) => cellText(recordCell(row.record, field.name))),
      ...(withIssues ? [issuesText(row.record)] : []),
    ]
      .map(quote)
      .join(',')
  )
  return '﻿' + [header.map(quote).join(','), ...lines].join('\r\n') + '\r\n'
}
