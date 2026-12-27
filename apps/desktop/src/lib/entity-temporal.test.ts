import { describe, expect, it } from 'vitest'
import { parseTemporal, type TemporalKind } from './entity-temporal'

/** Every variant must reach the canonical form, and the canonical form must reparse to itself. */
const GROUPS: [kind: TemporalKind, canonical: string, variants: string[]][] = [
  [
    'date',
    '25 de mayo de 1810',
    [
      '25 de mayo de 1810',
      '  25  DE Mayo del año 1810. ',
      'el día 25 de mayo de 1810',
      'viernes 25 de mayo de 1810',
      'Viernes, 25/05/1810',
      'veinticinco de mayo de 1810',
      '25 may. 1810',
      '25-may-1810',
      '25/5/1810',
      '25-05-1810',
      '25.05.1810',
      '1810-05-25',
      '1810/05/25',
      'mayo 25 de 1810',
      'May 25, 1810',
      '25th of May, 1810',
      'Friday, May 25th, 1810',
    ],
  ],
  ['date', '4 de octubre de 1582', ['jueves 4 de octubre de 1582']],
  ['date', '15 de octubre de 1582', ['viernes 15 de octubre de 1582']],
  ['date', '29 de febrero de 1500', ['sábado 29 de febrero de 1500']],
  ['date', '9 de julio de 1816', ['09/07/1816', '9 de julio de 1816']],
  ['date', '1 de mayo de 1890', ['1º de mayo de 1890', '1.° de mayo de 1890', '1ro. de mayo 1890']],
  ['date', '3 de marzo de 1901', ['3 mar 1901', 'Mar 3, 1901']],
  ['date', '31 de agosto de 1950', ['treinta y uno de agosto de 1950']],
  [
    'date',
    'mayo de 1810',
    ['Mayo 1810', 'mayo del año 1810', 'may. 1810', '05/1810', '5-1810', '1810-05', 'May, 1810'],
  ],
  ['date', '25 de mayo', ['25 mayo', '25/5', '25/05', 'el 25 de mayo', 'May 25', 'May 25th']],
  ['date', '1 de mayo', ['1º de mayo', 'primero de mayo', '1st of May']],
  ['date', '29 de febrero', ['29 de febrero', '29 feb']],
  ['year', '1810', ['1810', 'año 1810', 'en 1810', 'en el año 1810', 'year 1810', '1810.']],
  ['year', 'año 476', ['Año 476', 'el año 476']],
  ['month', 'mayo', ['Mayo', 'may.', 'MAY', 'mes de mayo', 'en mayo']],
  ['month', 'septiembre', ['septiembre', 'setiembre', 'sep', 'sept.', 'set.', 'September']],
  ['month', 'marzo', ['marzo', 'March', 'mes de marzo']],
  ['month', 'enero', ['ene', 'Jan.', 'January']],
  ['day', 'miércoles', ['Miércoles', 'miercoles', 'mié.', 'Wednesday', 'el miércoles']],
  ['day', 'sábado', ['SÁBADO', 'sáb', 'Saturday']],
  ['day', 'martes', ['martes', 'Tuesday']],
  ['day', 'día 25', ['día 25', 'Dia 25', 'el día 25', 'day 25', 'día veinticinco']],
  ['day', 'día 1', ['día 1º', 'día 1.º', 'día 1ro', 'día primero', 'día 01']],
  [
    'time',
    '14:30',
    [
      '14:30',
      '14:30 hs.',
      '14.30 hs',
      '14.30 horas',
      '14h30',
      '14 h 30',
      'a las 14.30',
      '2:30 p. m.',
      '2:30\u00a0p.\u202fm.',
      '2.30 PM',
      '2:30 de la tarde',
    ],
  ],
  ['time', '14:30:05', ['14:30:05', '2:30:05 pm']],
  ['time', '14 h', ['14 h', '14h', '14 hs.', '14 hrs', 'a las 14 horas', '2 pm', '2 de la tarde']],
  ['time', '14:00', ['14:00', '2:00 p.m.']],
  ['time', '2 h', ['02 h', '2 a. m.', '2 de la madrugada', '2 de la mañana']],
  ['time', '22 h', ['10 de la noche', 'las 10 de la noche']],
  ['time', '12:00', ['mediodía', 'al mediodía', 'noon', '12:00 pm', '12:00 del mediodía']],
  ['time', '00:00', ['medianoche', 'a medianoche', 'midnight', '0:00', '12:00 a.m.']],
  ['time', '0 h', ['12 de la noche', '12 am', '00 hs']],
  ['time', '00:30', ['12:30 am', '0:30']],
]

describe('parseTemporal', () => {
  it.each(GROUPS)('groups %s variants as "%s"', (kind, canonical, variants) => {
    for (const value of [...variants, canonical]) {
      expect(parseTemporal(value), value).toEqual({ kind, canonical })
    }
  })

  it.each([
    ['a two-digit year', ['03/04/05', '25/05/10', '1-2-34', '25 de mayo de 10', "mayo '45"]],
    ['month-first numbers', ['05/25/1810', '05/25']],
    ['a day/month that could be month/year', ['03/04', '12/10']],
    ['a year-month that could be a year range', ['1910-12', '1901-05']],
    ['bare numbers', ['2', '14', '25', '476', '14.30', '1430.5', '0', '18100525']],
    ['an hour without a unit or period', ['las 2', 'a las 14']],
    ['durations', ['3 horas', '14 h 30 min', 'en 14 h', '24 hs', '1.5 h']],
    ['"mar", which is both Tuesday and March', ['mar', 'mar.', 'mar 3']],
    ['bare ordinals', ['1º', 'primero', '3rd']],
    ['approximations and ranges', ['c. 1810', '1810?', 'fines de mayo', '1810-1820', '1914-18']],
    ['a weekday with an incomplete date', ['viernes 25', 'viernes 25 de mayo']],
    ['surrounding text', ['Batalla de mayo', 'mayo de 1810 en Salta', '14:30 y 15:00', '', '  ']],
  ])('leaves %s unresolved', (_reason, values) => {
    for (const value of values) expect(parseTemporal(value), value).toBeNull()
  })

  it.each([
    '31/04/1810',
    '31 de abril',
    '30 de febrero',
    '29/02/1900',
    '1810-13-01',
    '1810-02-30',
    '0/5/1810',
    '13/1810',
    '25/13',
    'día 0',
    'día 32',
    'lunes 4 de octubre de 1582',
    'lunes 25 de mayo de 1810',
    '25/05-1810',
    '24:00',
    '14:60',
    '14:30:60',
    '14:30 pm',
    '0:30 am',
    '1 de la noche',
    '12 de la mañana',
  ])('rejects the impossible or contradictory value %s', (value) => {
    expect(parseTemporal(value)).toBeNull()
  })

  it('validates leap days, using the Julian rule before the Gregorian reform', () => {
    expect(parseTemporal('29/02/2000')?.canonical).toBe('29 de febrero de 2000')
    expect(parseTemporal('29/02/1904')?.canonical).toBe('29 de febrero de 1904')
    expect(parseTemporal('29/02/1500')?.canonical).toBe('29 de febrero de 1500')
  })

  it('never merges different precisions or kinds', () => {
    const values = ['25 de mayo de 1810', 'mayo de 1810', '25 de mayo', '1810', 'mayo', 'día 25']
    const times = ['14 h', '14:00', '14:00:00', '2 h']
    const all = [...values, ...times].map((value) => parseTemporal(value)?.canonical)
    expect(all).not.toContain(undefined)
    expect(new Set(all).size).toBe(all.length)
  })
})
