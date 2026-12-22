import { strToU8, zipSync } from 'fflate'
import {
  cellText,
  issuesText,
  scalarCell,
  type ExtractionRecord,
  type ExtractionRecordRow,
  type ExtractionSchema,
  type SchemaField,
} from './extraction-schemas'

function isRecord(value: unknown): value is ExtractionRecord {
  return value !== null && typeof value === 'object' && !Array.isArray(value)
}

function children(value: unknown): ExtractionRecord[] {
  if (isRecord(value)) return [value]
  return Array.isArray(value) ? value.filter(isRecord) : []
}

/** Check the complete filtered rows too: a previous version may have had groups. */
export function needsRelationalExport(
  schema: ExtractionSchema,
  rows: ExtractionRecordRow[]
): boolean {
  return (
    schema.fields.some((field) => field.type === 'group') ||
    rows.some(({ record }) =>
      Object.entries(record).some(
        ([name, value]) => name !== '_issues' && children(value).length > 0
      )
    )
  )
}

interface Table {
  filename: string
  path: string
  columns: Set<string>
  emptyKeys: Set<string>
  rows: { metadata: string[]; record: ExtractionRecord; issues: string }[]
}

// recordsCsv's private quoting policy, also guarding whitespace before formulas.
function csvLine(cells: string[]): string {
  return cells
    .map((text) => {
      const safe = /^(?:[\t\r\n]|\s*[=+\-@])/.test(text) ? `'${text}` : text
      return `"${safe.replaceAll('"', '""')}"`
    })
    .join(',')
}

function csv(table: Table): Uint8Array {
  const columns = [...table.columns]
  const withIssues = table.rows.some((row) => row.issues)
  const header = csvLine([
    'row_id',
    'parent_id',
    'ordinal',
    'document',
    'version_no',
    ...(table.path ? ['group_path'] : []),
    ...columns.map((name) => `field:${name}`),
    ...(withIssues ? ['issues'] : []),
  ])
  const lines = table.rows.map(({ metadata, record, issues }) =>
    csvLine([
      ...metadata,
      ...(table.path ? [table.path] : []),
      ...columns.map((name) => cellText(scalarCell(record[name]))),
      ...(withIssues ? [issues] : []),
    ])
  )
  return strToU8('\uFEFF' + [header, ...lines].join('\r\n') + '\r\n')
}

/** One table per group path. IDs are unique within this ZIP, ordinals start at one. */
export function recordsRelationalZip(
  schema: ExtractionSchema,
  rows: ExtractionRecordRow[]
): Uint8Array {
  const tables = new Map<string, Table>()
  function tableFor(path: string): Table {
    const existing = tables.get(path)
    if (existing) return existing
    // The numeric prefix keeps even truncated or identical slugs distinct on disk.
    const slug = path
      .slice(1)
      .replace(/~[01]/g, '-')
      .replace(/[^a-zA-Z0-9_-]+/g, '-')
      .slice(0, 100)
    const filename = path ? `${tables.size}-${slug}.csv` : 'records.csv'
    const table: Table = { filename, path, columns: new Set(), emptyKeys: new Set(), rows: [] }
    tables.set(path, table)
    return table
  }

  function childPath(parent: Table, name: string): string {
    // JSON Pointer keeps literal slashes and tildes in field names unambiguous.
    return `${parent.path}/${name.replaceAll('~', '~0').replaceAll('/', '~1')}`
  }

  function declare(table: Table, fields: SchemaField[]) {
    for (const field of fields) {
      if (field.type === 'group')
        declare(tableFor(childPath(table, field.name)), field.children ?? [])
      else table.columns.add(field.name)
    }
  }

  let nextId = 0
  function append(
    table: Table,
    record: ExtractionRecord,
    source: ExtractionRecordRow,
    parent: string,
    ordinal: number
  ) {
    const id = String(++nextId)
    const metadata = [
      id,
      parent,
      String(ordinal),
      source.item_title,
      String(source.version_no ?? ''),
    ]
    table.rows.push({ metadata, record, issues: issuesText(record) })
    // Traverse the stored shape, not only today's schema. A former scalar may
    // share its name with a current group (or vice versa) across versions.
    for (const [name, value] of Object.entries(record)) {
      if (name === '_issues') continue
      const nested = children(value)
      if (nested.length) {
        const child = tableFor(childPath(table, name))
        nested.forEach((item, index) => append(child, item, source, id, index + 1))
      } else if (typeof value === 'string' || (Array.isArray(value) && value.length)) {
        table.columns.add(name)
      } else {
        table.emptyKeys.add(name)
      }
    }
  }

  const root = tableFor('')
  declare(root, schema.fields)
  rows.forEach((row, index) => append(root, row.record, row, '', index + 1))
  const files: Record<string, Uint8Array> = {}
  for (const table of tables.values()) {
    // Null and [] alone cannot identify a historical group. Retain the key
    // unless a declaration or another row established a child table for it.
    for (const name of table.emptyKeys) {
      if (!tables.has(childPath(table, name))) table.columns.add(name)
    }
    files[table.filename] = csv(table)
  }
  return zipSync(files)
}
