import { invoke } from '@tauri-apps/api/core'

/**
 * Extraction with a user-defined schema (T-51): the user names the fields
 * once and a batch fills one record per case the text describes. The schema
 * runs as a batch operation `schema:<id>`; its records are read back here.
 */

export type SchemaFieldType = 'text' | 'number' | 'date' | 'boolean'

export interface SchemaField {
  name: string
  description: string
  /** One ship, many cargoes: the field holds a list. */
  repeatable: boolean
  /** Validation and prompt hint; absent (legacy schemas) means 'text'. */
  type?: SchemaFieldType
  /** Empty values are flagged `missing_required` instead of passing silent. */
  required?: boolean
  /** Canonical values; absent or empty means any. Matched case- and
      accent-insensitively by the backend, stored in canonical form. */
  allowed_values?: string[]
}

export interface ExtractionSchema {
  /** Empty for a schema not saved yet. */
  id: string
  name: string
  fields: SchemaField[]
  /** OpenRouter model for this schema (T-26); '' uses the general one. */
  model: string
}

export interface FieldIssue {
  field: string
  code: string
}

/** A stored record: declared fields plus, when validation flagged
    something, `_issues`. Keys starting with `_` are never data columns. */
export type ExtractionRecord = Record<string, string | string[] | null | FieldIssue[]>

export interface ExtractionRecordRow {
  item_id: string
  item_title: string
  asset_id: string
  record: ExtractionRecord
}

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
  const value = record[name]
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
