import { unzipSync } from 'fflate'
import { describe, expect, it } from 'vitest'
import {
  recordsJson,
  recordsJsonl,
  type ExtractionSchema,
  type ExtractionRecordRow,
  type SchemaField,
} from './extraction-schemas'
import { recordsRelationalZip, needsRelationalExport } from './schema-relational-export'

function field(name: string, children?: SchemaField[], repeatable = true): SchemaField {
  const base = { name, description: '', repeatable }
  return children ? { ...base, type: 'group', children } : base
}

function schema(...fields: SchemaField[]): ExtractionSchema {
  return { id: 's', name: 'Schema', model: '', fields }
}

function row(
  record: ExtractionRecordRow['record'],
  version_no: number | null = 2
): ExtractionRecordRow {
  return { item_id: 'doc', item_title: '=title', asset_id: 'asset', record, version_no }
}

function archive(definition: ExtractionSchema, rows: ExtractionRecordRow[]) {
  const files = unzipSync(recordsRelationalZip(definition, rows))
  const decoder = new TextDecoder('utf-8', { ignoreBOM: true })
  return Object.fromEntries(
    Object.entries(files).map(([name, bytes]) => [name, decoder.decode(bytes)])
  )
}

const definition = schema(
  field('items', [field('name'), field('detail', [field('unit')], false)]),
  field('people', [field('name')])
)
const rows = [
  row({
    items: [
      { name: 'tea', detail: { unit: 'kg' } },
      { name: 'oil', detail: null },
    ],
    people: [{ name: 'A' }, { name: 'B' }],
  }),
  row({ items: [{ name: 'ore', detail: { unit: 't' } }], people: [] }, null),
]

describe('relational record export', () => {
  it('keeps underscore-prefixed groups and leaves in current and historical records', () => {
    const records = [row({ _cargo: [{ _name: 'tea' }] })]
    expect(needsRelationalExport(schema(), records)).toBe(true)
    for (const definition of [schema(field('_cargo', [field('_name')])), schema()]) {
      expect(archive(definition, records)['1-_cargo.csv']?.split('\r\n')[1]).toBe(
        `"2","1","1","'=title","2","/_cargo","tea"`
      )
    }
  })

  it('joins each occurrence to its immediate parent without multiplying siblings', () => {
    const files = archive(definition, rows)
    expect(Object.keys(files)).toEqual([
      'records.csv',
      '1-items.csv',
      '2-items-detail.csv',
      '3-people.csv',
    ])
    expect(files['records.csv']).toBe(
      '\uFEFF"row_id","parent_id","ordinal","document","version_no"\r\n' +
        `"1","","1","'=title","2"\r\n"7","","2","'=title",""\r\n`
    )
    expect(files['1-items.csv']).toBe(
      '\uFEFF"row_id","parent_id","ordinal","document","version_no","group_path","field:name"\r\n' +
        `"2","1","1","'=title","2","/items","tea"\r\n` +
        `"4","1","2","'=title","2","/items","oil"\r\n` +
        `"8","7","1","'=title","","/items","ore"\r\n`
    )
    expect(files['2-items-detail.csv']?.split('\r\n').slice(1)).toEqual([
      `"3","2","1","'=title","2","/items/detail","kg"`,
      `"9","8","1","'=title","","/items/detail","t"`,
      '',
    ])
    expect(files['3-people.csv']?.split('\r\n').slice(1)).toEqual([
      `"5","1","1","'=title","2","/people","A"`,
      `"6","1","2","'=title","2","/people","B"`,
      '',
    ])
  })

  it('retains historical shapes, protects cells and disambiguates unsafe paths and metadata names', () => {
    const historical = [
      row({
        'a/b': [{ row_id: '+1', text: '"x",y' }],
        'a-b': { old: ['@x', 'y'], absent: null },
        _issues: [{ field: 'x', code: 'bad' }],
      }),
      row({ 'a/b': '-legacy' }),
    ]
    expect(needsRelationalExport(schema(), historical)).toBe(true)
    const files = archive(schema(), historical)
    expect(Object.keys(files)).toEqual(['records.csv', '1-a-b.csv', '2-a-b.csv'])
    expect(files['records.csv']).toContain(`"'-legacy"`)
    expect(files['records.csv']).toContain('"x:bad"')
    expect(files['1-a-b.csv']).toContain('"field:row_id","field:text"')
    expect(files['1-a-b.csv']).toContain(`"/a~1b","'+1","""x"",y"`)
    expect(files['2-a-b.csv']).toContain('"field:absent"')
    expect(files['2-a-b.csv']).toContain(`"/a-b","'@x; y",""`)
  })

  it('exports declared empty groups but keeps scalar lists and issues on flat CSV', () => {
    expect(needsRelationalExport(definition, [])).toBe(true)
    expect(archive(definition, [])['2-items-detail.csv']).toContain('"field:unit"')
    expect(
      needsRelationalExport(schema(field('names')), [
        row({ names: ['a'], _issues: [{ field: 'x', code: 'bad' }] }),
      ])
    ).toBe(false)
  })

  it('preserves child objects and arrays in JSON and JSONL', () => {
    const entries = rows.map(({ record, version_no }) => ({
      document: '=title',
      version_no,
      record,
    }))
    expect(JSON.parse(recordsJson(rows))).toEqual(entries)
    expect(
      recordsJsonl(rows)
        .trim()
        .split('\n')
        .map((line) => JSON.parse(line))
    ).toEqual(entries)
  })
})
