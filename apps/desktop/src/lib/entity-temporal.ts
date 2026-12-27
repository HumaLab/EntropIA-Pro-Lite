/**
 * Deterministic parser for temporal entity names (Spanish, plus the direct English forms).
 *
 * `canonical` is a readable Spanish label that reparses to itself, and values with different
 * precision never share one: "mayo de 1810" is not "25 de mayo de 1810", nor is "14 h" "14:00".
 * Numeric dates are day-first. Anything that keeps two plausible readings returns null.
 */
export type TemporalKind = 'date' | 'year' | 'month' | 'day' | 'time'

export interface ParsedTemporal {
  kind: TemporalKind
  canonical: string
}

/** Each row is one month: canonical name first, then its accent-free aliases. */
const MONTHS = [
  ['enero', 'ene', 'january', 'jan'],
  ['febrero', 'feb', 'february'],
  ['marzo', 'mar', 'march'],
  ['abril', 'abr', 'april', 'apr'],
  ['mayo', 'may'],
  ['junio', 'jun', 'june'],
  ['julio', 'jul', 'july'],
  ['agosto', 'ago', 'august', 'aug'],
  ['septiembre', 'setiembre', 'sep', 'sept', 'set', 'september'],
  ['octubre', 'oct', 'october'],
  ['noviembre', 'nov', 'november'],
  ['diciembre', 'dic', 'december', 'dec'],
]

/** Sunday first, matching `Date.getUTCDay()`. */
const WEEKDAYS = [
  ['domingo', 'dom', 'sunday', 'sun'],
  ['lunes', 'lun', 'monday', 'mon'],
  ['martes', 'mar', 'tuesday', 'tue', 'tues'],
  ['miércoles', 'mie', 'mier', 'wednesday', 'wed'],
  ['jueves', 'jue', 'thursday', 'thu', 'thur', 'thurs'],
  ['viernes', 'vie', 'friday', 'fri'],
  ['sábado', 'sab', 'saturday', 'sat'],
]

const DAY_WORDS = [
  ...['primero', 'dos', 'tres', 'cuatro', 'cinco', 'seis', 'siete', 'ocho', 'nueve', 'diez'],
  ...['once', 'doce', 'trece', 'catorce', 'quince', 'dieciseis', 'diecisiete', 'dieciocho'],
  ...['diecinueve', 'veinte', 'veintiuno', 'veintidos', 'veintitres', 'veinticuatro'],
  ...['veinticinco', 'veintiseis', 'veintisiete', 'veintiocho', 'veintinueve', 'treinta'],
  'treinta y uno',
]

const DAYS_IN_MONTH = [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31]

const DAY = String.raw`(\d{1,2}(?:(?:\.?[º°]|ero|er|ro|do|st|nd|rd|th)\.?)?|${DAY_WORDS.join('|')})`
const NAME = String.raw`([a-z]+)\.?`
const YEAR = String.raw`([12]\d{3})`
/** What may stand between a textual month and its year: "de", "del año", a comma or a space. */
const BEFORE_YEAR = String.raw`,?\s(?:(?:de|del|of)\s)?(?:ano\s)?`

const ISO_DATE = new RegExp(String.raw`^${YEAR}([-/])(\d{1,2})\2(\d{1,2})$`)
const NUMERIC_DATE = new RegExp(String.raw`^(\d{1,2})([-/.])(\d{1,2})\2${YEAR}$`)
const DAY_MONTH = new RegExp(
  String.raw`^(?:dia\s)?${DAY}(?:\s(?:(?:de|of)\s)?|[-/])${NAME}(?:(?:${BEFORE_YEAR}|[-/])${YEAR})?$`
)
const MONTH_DAY = new RegExp(String.raw`^${NAME}\s${DAY}(?:(?:,|${BEFORE_YEAR})\s?${YEAR})?$`)
const MONTH_YEAR = new RegExp(String.raw`^${NAME}(?:${BEFORE_YEAR}|[-/])${YEAR}$`)
const CALENDAR_DAY = new RegExp(String.raw`^(?:dia|day)\s${DAY}$`)
const TIME =
  /^(a las? |las? |at )?(\d{1,2})(?:([:.])(\d{2})(?:\3(\d{2}))?)?(?:\s?(h|hs|hrs|horas?)\.?|\s?([ap])\.?\s?m\.?|\s(?:de la|del) (madrugada|manana|mediodia|tarde|noche))?$/
const TIME_AROUND_H = /^(?:a las? |las? )?(\d{1,2})\s?h\s?(\d{2})$/

function normalize(value: string): string {
  return value
    .toLowerCase()
    .normalize('NFD')
    .replace(/[\u0300-\u036f]/g, '')
    .replace(/\s+/g, ' ')
    .trim()
    .replace(/[.,;]+$/, '')
}

/** Index of the row that contains `name`, or -1. */
function indexOfName(rows: string[][], name: string): number {
  return rows.findIndex((row) => row.some((alias) => normalize(alias) === name))
}

function dayNumber(token: string): number {
  const word = DAY_WORDS.indexOf(token)
  return word >= 0 ? word + 1 : Number.parseInt(token, 10)
}

function isJulian(year: number, month: number, day: number): boolean {
  return year < 1582 || (year === 1582 && (month < 10 || (month === 10 && day <= 4)))
}

function daysInMonth(month: number, year: number | null): number {
  if (month !== 2) return DAYS_IN_MONTH[month - 1] ?? 0
  // Without a year, 29 February is possible. Before the 1582 reform every fourth year was leap.
  const leap =
    year === null ||
    (year % 4 === 0 && (isJulian(year, 2, 29) || year % 100 !== 0 || year % 400 === 0))
  return leap ? 29 : 28
}

/** A date with whatever parts are known, or null when the calendar rejects it. */
function date(day: number | null, month: number, year: number | null): ParsedTemporal | null {
  const name = MONTHS[month - 1]?.[0]
  if (!name) return null
  if (day !== null && (day < 1 || day > daysInMonth(month, year))) return null
  const parts = [day, name, year].filter((part) => part !== null)
  return { kind: 'date', canonical: parts.join(' de ') }
}

function parseNumericDate(text: string): ParsedTemporal | null {
  let match = ISO_DATE.exec(text)
  if (match) return date(Number(match[4]), Number(match[3]), Number(match[1]))
  match = NUMERIC_DATE.exec(text)
  if (match) return date(Number(match[1]), Number(match[3]), Number(match[4]))
  match = /^(\d{1,2})[-/]([12]\d{3})$/.exec(text)
  if (match) return date(null, Number(match[1]), Number(match[2]))
  match = /^([12]\d{3})-(\d{2})$/.exec(text)
  if (match) {
    // "1910-12" also abbreviates the range 1910–1912; "1810-05" cannot be a range.
    if (Number(match[2]) > Number(match[1]) % 100) return null
    return date(null, Number(match[2]), Number(match[1]))
  }
  match = /^(\d{1,2})\/(\d{1,2})$/.exec(text)
  // Up to 12, "03/04" may be a month and a short year as well as a day and a month.
  if (match && Number(match[1]) > 12) return date(Number(match[1]), Number(match[2]), null)
  return null
}

function parseTextualDate(text: string): ParsedTemporal | null {
  let match = DAY_MONTH.exec(text)
  if (match) {
    const month = indexOfName(MONTHS, match[2]!) + 1
    return date(dayNumber(match[1]!), month, match[3] ? Number(match[3]) : null)
  }
  match = MONTH_DAY.exec(text)
  if (match) {
    // "mar 3" without a year may be Tuesday the 3rd.
    if (match[1] === 'mar' && !match[3]) return null
    const month = indexOfName(MONTHS, match[1]!) + 1
    return date(dayNumber(match[2]!), month, match[3] ? Number(match[3]) : null)
  }
  match = MONTH_YEAR.exec(text)
  return match ? date(null, indexOfName(MONTHS, match[1]!) + 1, Number(match[2])) : null
}

/** A weekday is redundant only next to the full date it agrees with; otherwise it stays unresolved. */
function parseWeekdayDate(text: string): ParsedTemporal | null {
  const match = /^([a-z]+)\.?,?\s(.+)$/.exec(text)
  const weekday = match ? indexOfName(WEEKDAYS, match[1]!) : -1
  if (!match || weekday < 0) return null
  const parsed = parseNumericDate(match[2]!) ?? parseTextualDate(match[2]!)
  const [day, name, year] = parsed?.canonical.split(' de ') ?? []
  if (!parsed || !day || !name || !year) return null
  const y = Number(year)
  const month = indexOfName(MONTHS, name) + 1
  const d = Number(day)
  // Date uses Gregorian rules throughout. Convert Julian dates by counting the
  // omitted century leap days; this year's adjustment starts only in March.
  const centuries = Math.floor((month <= 2 ? y - 1 : y) / 100)
  const offset = isJulian(y, month, d) ? centuries - Math.floor(centuries / 4) - 2 : 0
  const calendar = new Date(Date.UTC(y, month - 1, d + offset))
  return calendar.getUTCDay() === weekday ? parsed : null
}

function parseNamed(text: string): ParsedTemporal | null {
  let match = /^(ano |year )?(\d{1,4})$/.exec(text)
  if (match) {
    const year = Number(match[2])
    if (year < 1 || year > 2999 || (!match[1] && year < 1000)) return null
    return { kind: 'year', canonical: year < 1000 ? `año ${year}` : String(year) }
  }
  match = CALENDAR_DAY.exec(text)
  if (match) {
    const day = dayNumber(match[1]!)
    return day >= 1 && day <= 31 ? { kind: 'day', canonical: `día ${day}` } : null
  }
  match = /^(mes de )?([a-z]+)$/.exec(text)
  if (!match) return null
  const month = MONTHS[indexOfName(MONTHS, match[2]!)]?.[0]
  const weekday = match[1] ? undefined : WEEKDAYS[indexOfName(WEEKDAYS, match[2]!)]?.[0]
  // "mar" abbreviates both marzo and martes.
  if (month && weekday) return null
  if (month) return { kind: 'month', canonical: month }
  return weekday ? { kind: 'day', canonical: weekday } : null
}

/** 24-hour value of a 12-hour clock reading, or null when the period cannot contain that hour. */
function hourInPeriod(hour: number, period: string): number | null {
  if (hour < 1 || hour > 12) return null
  switch (period) {
    case 'a':
      return hour % 12
    case 'p':
      return (hour % 12) + 12
    case 'madrugada':
      return hour === 12 || hour <= 6 ? hour % 12 : null
    case 'manana':
      return hour < 12 ? hour : null
    case 'mediodia':
      return hour === 12 || hour <= 2 ? (hour % 12) + 12 : null
    case 'tarde':
      return hour === 12 || hour <= 8 ? (hour % 12) + 12 : null
    default:
      return hour < 6 ? null : (hour + 12) % 24
  }
}

function time(hour: number | null, minute?: string, second?: string): ParsedTemporal | null {
  if (hour === null || hour > 23 || Number(minute ?? 0) > 59 || Number(second ?? 0) > 59) {
    return null
  }
  if (minute === undefined) return { kind: 'time', canonical: `${hour} h` }
  const parts = [String(hour).padStart(2, '0'), minute, ...(second ? [second] : [])]
  return { kind: 'time', canonical: parts.join(':') }
}

function parseTime(text: string): ParsedTemporal | null {
  if (/^(?:(?:al |el )?mediodia|(?:at )?noon)$/.test(text)) return time(12, '00')
  if (/^(?:(?:a |la )?medianoche|(?:at )?midnight)$/.test(text)) return time(0, '00')
  let match = TIME_AROUND_H.exec(text)
  if (match) return time(Number(match[1]), match[2])
  match = TIME.exec(text)
  if (!match) return null
  const [, prefix, digits, separator, minute, second, unit, meridiem, dayPart] = match
  const hour = Number(digits)
  const period = meridiem ?? dayPart
  if (period) return time(hourInPeriod(hour, period), minute, second)
  // Without a period, the number needs its own sign of being an hour: "14" and "14.30" have none,
  // and "3 horas" may be a duration.
  const isClock =
    separator === ':' ||
    (separator === '.' && (prefix || unit)) ||
    (unit && (prefix || !unit.startsWith('hora')))
  return isClock ? time(hour, minute, second) : null
}

export function parseTemporal(value: string): ParsedTemporal | null {
  const text = normalize(value)
  // "en 14 h" is a duration, so only dates may drop their leading preposition or article.
  const bare = text.replace(/^(?:(?:en|a|on|in)\s)?(?:(?:el|the)\s)?/, '')
  return (
    parseTime(text) ??
    parseNumericDate(bare) ??
    parseTextualDate(bare) ??
    parseWeekdayDate(bare) ??
    parseNamed(bare)
  )
}
