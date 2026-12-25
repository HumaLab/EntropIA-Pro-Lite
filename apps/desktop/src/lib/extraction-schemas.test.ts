import { describe, expect, it, vi } from 'vitest'
import { invoke } from '@tauri-apps/api/core'
import {
  blankFieldDraft,
  createTrialSample,
  deleteTrialSample,
  editExtractionRecord,
  restoreExtractionRecord,
  fetchAllRecords,
  issuesText,
  listTrialSamples,
  newFieldKey,
  recordCell,
  recordIssues,
  recordsCsv,
  recordsJson,
  recordsJsonl,
  revalidateRecords,
  runTrialAsset,
  stripFieldKeys,
  toFieldDrafts,
  validOutputExample,
  validSchemaFields,
  type ExtractionRecordRow,
  type ExtractionRecord,
  type ExtractionSchema,
  type SchemaField,
} from './extraction-schemas'

describe('nested groups', () => {
  const leaf: SchemaField = { name: 'name', description: '', repeatable: false }
  const single: SchemaField = { ...leaf, type: 'group', name: 'unit', children: [leaf] }
  const group: SchemaField = {
    ...single,
    name: 'items',
    repeatable: true,
    required: true,
    children: [leaf, single],
  }

  it('clones the whole tree with fresh keys and strips them before saving', () => {
    const draft = toFieldDrafts([group])
    const copy = toFieldDrafts(draft)
    const child = copy[0]!.children![1]!.children![0]!
    expect(child.key).not.toBe(draft[0]!.children![1]!.children![0]!.key)
    child.name = 'changed'
    expect(stripFieldKeys(draft)).toStrictEqual([group])
  })

  it('checks sibling names and allows five group levels plus leaves', () => {
    expect(validSchemaFields([{ ...leaf, name: '_ISSUES' }])).toBe(true)
    let field = leaf
    for (let i = 0; i < 5; i++) field = { ...single, children: [field] }
    expect(validSchemaFields([field])).toBe(true)
    for (const children of [
      [field],
      [],
      [leaf, { ...leaf, name: ' name ' }],
      [leaf, { ...leaf, name: 'Name' }],
      [{ ...leaf, name: ' _issues ' }],
      [{ ...leaf, name: '_issues' }],
      [{ ...leaf, name: ' ' }],
    ]) {
      expect(validSchemaFields([{ ...single, children }])).toBe(false)
    }
  })

  it('checks exact nested keys, cardinality and nonempty required occurrences', () => {
    const valid = (items: unknown) => validOutputExample(JSON.stringify([{ items }]), [group])
    expect(
      valid([
        { name: null, unit: null },
        { name: null, unit: { name: 'kg' } },
      ])
    ).toBe(true)
    for (const items of [
      [],
      null,
      {},
      ['kg'],
      [null],
      [{ name: ' ', unit: { name: null } }],
      [{ name: 'a' }],
      [{ name: 'a', unit: [] }],
      [{ name: 'a', unit: { name: 'kg', extra: 'x' } }],
    ]) {
      expect(valid(items)).toBe(false)
    }
    expect(validOutputExample('[{"unit":null}]', [single])).toBe(true)
    expect(validOutputExample('[{"unit":null}]', [{ ...single, required: true }])).toBe(false)
  })
})

describe('recordsCsv', () => {
  it('writes one row per record, joins lists and escapes quotes', () => {
    const schema: ExtractionSchema = {
      id: 's1',
      name: 'Barcos',
      model: '',
      fields: [
        { name: 'barco', description: '', repeatable: false },
        { name: 'carga', description: '', repeatable: true },
      ],
    }
    const csv = recordsCsv(
      schema,
      [
        {
          item_id: 'i1',
          item_title: 'Parte "del puerto"',
          asset_id: 'a1',
          record: { barco: 'La Esperanza', carga: ['cueros', 'sebo'] },
        },
        { item_id: 'i1', item_title: 'Parte', asset_id: 'a1', record: { barco: null, carga: [] } },
      ],
      'Documento'
    )
    expect(csv).toBe(
      '﻿"Documento","barco","carga"\r\n' +
        '"Parte ""del puerto""","La Esperanza","cueros; sebo"\r\n' +
        '"Parte","",""\r\n'
    )
  })

  it('neutralizes cells that open with a formula trigger (OWASP CSV injection)', () => {
    const schema: ExtractionSchema = {
      id: 's2',
      name: 'Peligro',
      model: '',
      fields: [
        { name: '=cmd', description: '', repeatable: false },
        { name: 'normal', description: '', repeatable: false },
      ],
    }
    const csv = recordsCsv(
      schema,
      [
        {
          item_id: 'i1',
          item_title: '=HYPERLINK("x")',
          asset_id: 'a1',
          record: { '=cmd': '+2+2', normal: 'hola' },
        },
        {
          item_id: 'i2',
          item_title: '@mention',
          asset_id: 'a2',
          record: { '=cmd': '-12', normal: '' },
        },
        {
          item_id: 'i3',
          item_title: '\tindented',
          asset_id: 'a3',
          record: { '=cmd': '\rret', normal: ' = spaced' },
        },
      ],
      '=Doc'
    )
    // A leading `'`, the spreadsheet text marker, keeps `=`, `+`, `-`, `@`,
    // TAB and CR from running as a formula. Plain `-12` takes the prefix too.
    expect(csv).toBe(
      '﻿' +
        `"'=Doc","'=cmd","normal"\r\n` +
        `"'=HYPERLINK(""x"")","'+2+2","hola"\r\n` +
        `"'@mention","'-12",""\r\n` +
        `"'\tindented","'\rret"," = spaced"\r\n`
    )
  })
})

describe('recordIssues', () => {
  it('reads the _issues entries and ignores anything else', () => {
    const record = {
      barco: 'X',
      _issues: [{ field: 'carga', code: 'missing_required' }],
      _other: 'ignored',
    } as unknown as ExtractionRecord
    expect(recordIssues(record)).toEqual([{ field: 'carga', code: 'missing_required' }])
    expect(recordCell(record, 'barco')).toBe('X')
    // Underscore keys are never data columns: they read as empty.
    expect(recordCell(record, '_issues')).toBeNull()
    expect(recordCell(record, '_other')).toBeNull()
  })

  it('reads an empty list when the record carries no issues', () => {
    expect(recordIssues({ barco: 'X' })).toEqual([])
  })
})

describe('issuesText', () => {
  it('joins field:code pairs the way the CSV cell shows them', () => {
    expect(
      issuesText({
        _issues: [
          { field: 'carga', code: 'invalid_number' },
          { field: 'fecha', code: 'missing_required' },
        ],
      })
    ).toBe('carga:invalid_number; fecha:missing_required')
    expect(issuesText({ barco: 'X' })).toBe('')
  })
})

describe('recordsCsv with validation issues', () => {
  const schema: ExtractionSchema = {
    id: 's1',
    name: 'Barcos',
    model: '',
    fields: [
      { name: 'barco', description: '', repeatable: false, type: 'text' },
      { name: 'carga', description: '', repeatable: true, type: 'number' },
    ],
  }

  it('appends one trailing issues column only when a record has issues', () => {
    const csv = recordsCsv(
      schema,
      [
        {
          item_id: 'i1',
          item_title: 'Parte',
          asset_id: 'a1',
          record: {
            barco: 'La Esperanza',
            carga: ['cueros', 'mal'],
            _issues: [{ field: 'carga', code: 'invalid_number' }],
          },
        },
        { item_id: 'i2', item_title: 'Otra', asset_id: 'a2', record: { barco: 'Y', carga: [] } },
      ],
      'Documento',
      'Problemas'
    )
    expect(csv).toBe(
      '﻿"Documento","barco","carga","Problemas"\r\n' +
        '"Parte","La Esperanza","cueros; mal","carga:invalid_number"\r\n' +
        '"Otra","Y","",""\r\n'
    )
  })

  it('adds no issues column when every record is clean', () => {
    const csv = recordsCsv(
      schema,
      [{ item_id: 'i1', item_title: 'Parte', asset_id: 'a1', record: { barco: 'X', carga: [] } }],
      'Documento',
      'Problemas'
    )
    expect(csv).toBe('﻿"Documento","barco","carga"\r\n"Parte","X",""\r\n')
  })
})

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }))

const invokeMock = vi.mocked(invoke)

function rows(): ExtractionRecordRow[] {
  return [
    {
      item_id: 'i1',
      item_title: 'Parte',
      asset_id: 'a1',
      record: {
        barco: 'La Esperanza',
        carga: ['cueros', 'mal'],
        _issues: [{ field: 'carga', code: 'invalid_number' }],
      },
      version_no: 2,
      run_created_at: 1000,
    },
    {
      item_id: 'i2',
      item_title: 'Otra',
      asset_id: 'a2',
      record: { barco: 'Y', carga: [] },
      version_no: null,
      run_created_at: null,
    },
  ]
}

describe('recordsJson', () => {
  it('writes a pretty array keeping _issues as-is and naming the version', () => {
    expect(recordsJson(rows())).toBe(
      JSON.stringify(
        [
          {
            document: 'Parte',
            version_no: 2,
            record: {
              barco: 'La Esperanza',
              carga: ['cueros', 'mal'],
              _issues: [{ field: 'carga', code: 'invalid_number' }],
            },
          },
          { document: 'Otra', version_no: null, record: { barco: 'Y', carga: [] } },
        ],
        null,
        2
      )
    )
  })
})

describe('recordsJsonl', () => {
  it('writes one compact object per line with a trailing newline', () => {
    const lines = recordsJsonl(rows()).split('\n')
    expect(lines).toHaveLength(3)
    expect(lines[2]).toBe('')
    expect(JSON.parse(lines[0]!)).toEqual({
      document: 'Parte',
      version_no: 2,
      record: {
        barco: 'La Esperanza',
        carga: ['cueros', 'mal'],
        _issues: [{ field: 'carga', code: 'invalid_number' }],
      },
    })
    expect(JSON.parse(lines[1]!)).toEqual({
      document: 'Otra',
      version_no: null,
      record: { barco: 'Y', carga: [] },
    })
  })

  it('writes an empty string when there are no rows', () => {
    expect(recordsJsonl([])).toBe('')
  })
})

describe('fetchAllRecords', () => {
  it('pages through the backend until a short page arrives', async () => {
    const full = Array.from({ length: 200 }, (_, index) => ({
      ...rows()[0],
      item_id: `i-full-${index}`,
    }))
    const last = [rows()[1]]
    invokeMock.mockResolvedValueOnce({ records: full, total: 201 })
    invokeMock.mockResolvedValueOnce({ records: last, total: 201 })

    const all = await fetchAllRecords('s1', { issues_only: true })

    expect(all).toEqual([...full, ...last])
    expect(invokeMock).toHaveBeenCalledTimes(2)
    expect(invokeMock).toHaveBeenNthCalledWith(1, 'extraction_records_page', {
      schemaId: 's1',
      offset: 0,
      limit: 200,
      filter: { issues_only: true },
    })
    expect(invokeMock).toHaveBeenNthCalledWith(2, 'extraction_records_page', {
      schemaId: 's1',
      offset: 200,
      limit: 200,
      filter: { issues_only: true },
    })
  })
})

describe('protected corrections', () => {
  const expected = {
    items: [{ name: 'A' }],
    _issues: [{ field: 'items[0].name', code: 'not_allowed' }],
  }

  it('submits the original snapshot separately from corrected children', async () => {
    const record = { items: [{ name: 'B' }, { name: 'C' }] }
    invokeMock.mockResolvedValueOnce(undefined)
    await editExtractionRecord('row', expected, record)
    expect(invokeMock).toHaveBeenLastCalledWith('extraction_record_edit', {
      recordId: 'row',
      expected,
      record,
    })
  })

  it('restores only the selected snapshot', async () => {
    invokeMock.mockResolvedValueOnce(undefined)
    await restoreExtractionRecord('row', expected)
    expect(invokeMock).toHaveBeenLastCalledWith('extraction_record_restore', {
      recordId: 'row',
      expected,
    })
  })
})

describe('revalidateRecords', () => {
  it('calls the revalidate command with the schema id and returns the counts', async () => {
    invokeMock.mockResolvedValueOnce({ checked: 3, with_issues: 1 })

    await expect(revalidateRecords('s1')).resolves.toEqual({ checked: 3, with_issues: 1 })
    expect(invokeMock).toHaveBeenCalledWith('extraction_records_revalidate', { schemaId: 's1' })
  })
})

describe('schema field drafts (client keys)', () => {
  function fields(): SchemaField[] {
    return [
      { name: 'a', description: 'first', repeatable: false, type: 'text' },
      { name: 'b', description: 'second', repeatable: true, type: 'number' },
    ]
  }

  it('hands out a fresh key on every call', () => {
    expect(newFieldKey()).not.toBe(newFieldKey())
  })

  it('attaches a stable key per field, keeping every attribute', () => {
    const drafts = toFieldDrafts(fields())
    expect(drafts).toHaveLength(2)
    expect(drafts[0]).toMatchObject({ name: 'a', description: 'first', type: 'text' })
    expect(typeof drafts[0]!.key).toBe('string')
    expect(drafts[0]!.key).not.toBe(drafts[1]!.key)
  })

  it('builds an empty draft with the editor defaults', () => {
    const draft = blankFieldDraft()
    expect(draft).toMatchObject({
      name: '',
      description: '',
      repeatable: false,
      type: 'text',
      required: false,
      allowed_values: [],
    })
    expect(typeof draft.key).toBe('string')
    expect(draft.key).not.toBe(blankFieldDraft().key)
  })

  it('strips the client keys, keeping the order and the shape', () => {
    const stripped = stripFieldKeys(toFieldDrafts(fields()))
    expect(stripped).toEqual(fields())
    for (const field of stripped) {
      expect(Object.keys(field)).not.toContain('key')
    }
  })
})

describe('schema trials', () => {
  it('sends each command with its camelCase arguments', async () => {
    const mock = vi.mocked(invoke)
    mock.mockClear()
    await createTrialSample('s1', ['c1', 'c2'], 5)
    await listTrialSamples('s1')
    await runTrialAsset('t1', 'a1', 2)
    await deleteTrialSample('t1')
    expect(mock.mock.calls).toEqual([
      ['extraction_trial_sample_create', { schemaId: 's1', collectionIds: ['c1', 'c2'], size: 5 }],
      ['extraction_trial_samples_list', { schemaId: 's1' }],
      ['extraction_trial_run_asset', { sampleId: 't1', assetId: 'a1', runNo: 2 }],
      ['extraction_trial_sample_delete', { sampleId: 't1' }],
    ])
  })
})
