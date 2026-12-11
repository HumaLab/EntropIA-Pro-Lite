import { describe, expect, it } from 'vitest'
import { recordsCsv, type ExtractionSchema } from './extraction-schemas'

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
