/**
 * Reference list of countries, capitals and cities, for suggesting canonical
 * place names. Bundled and offline; import this module lazily, the data is large.
 *
 * Data: GeoNames (https://www.geonames.org), CC BY 4.0. Regenerate it with
 * `scripts/generate-entity-geo.py`, never by hand.
 */
import data from './entity-geo-data.json'

export interface GeoEntry {
  /** `geonames:<geonameid>`, or `capital:<ISO2>` for a capital GeoNames' cities file lacks. */
  id: string
  /** Spanish label when there is one, else the GeoNames name. Not unique: homonyms stay apart. */
  name: string
  /** ISO 3166-1 alpha-2, plus GeoNames' XK and the dissolved AN and CS. */
  country: string
  kind: 'country' | 'capital' | 'city'
  /**
   * The source name when `name` is a Spanish label, then a few other names.
   * Accent-free spellings are not listed: compare ignoring accents.
   */
  variants: string[]
}

const KINDS: Record<string, GeoEntry['kind']> = { p: 'country', c: 'capital', l: 'city' }

let entries: readonly GeoEntry[] | undefined

function decode(row: string): GeoEntry {
  const [id = '', kind = '', country = '', name = '', ...variants] = row.split('|')
  return {
    id: id.includes(':') ? id : `geonames:${id}`,
    name,
    country,
    kind: KINDS[kind] ?? 'city',
    variants,
  }
}

/** Every entry: countries first, then capitals, then cities. Decoded once and shared. */
export function geoEntries(): readonly GeoEntry[] {
  return (entries ??= data.entries.map(decode))
}
