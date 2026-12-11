import { describe, expect, it } from 'vitest'
import {
  issuesText,
  recordCell,
  recordIssues,
  recordsCsv,
  type ExtractionRecord,
  type ExtractionSchema,
} from './extraction-schemas'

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
