import { describe, expect, it } from 'vitest'
import data from './entity-geo-data.json'
import { geoEntries, type GeoEntry } from './entity-geo'

const byName = (name: string, kind?: GeoEntry['kind']) =>
  geoEntries().filter((entry) => entry.name === name && (!kind || entry.kind === kind))

describe('geoEntries', () => {
  it('returns well-formed entries with unique ids and no repeated names', () => {
    const entries = geoEntries()
    const malformed = entries.filter(
      ({ id, name, country, kind, variants }) =>
        !/^(geonames:\d+|capital:[A-Z]{2})$/.test(id) ||
        !/^[A-Z]{2}$/.test(country) ||
        !['country', 'capital', 'city'].includes(kind) ||
        [name, ...variants].some((text) => !text || text !== text.trim() || text.includes('|')) ||
        new Set([name, ...variants]).size !== variants.length + 1
    )
    expect(malformed).toEqual([])
    expect(new Set(entries.map((entry) => entry.id)).size).toBe(entries.length)
  })

  it('decodes the bundled data once', () => {
    expect(geoEntries()).toBe(geoEntries())
  })

  it('names countries in Spanish and keeps the source name as a variant', () => {
    expect(byName('Alemania')).toEqual([
      {
        id: 'geonames:2921044',
        name: 'Alemania',
        country: 'DE',
        kind: 'country',
        variants: expect.arrayContaining(['Germany']),
      },
    ])
    expect(byName('Estados Unidos', 'country')[0]?.variants).toContain('EE. UU.')
    // Intl resolves these dissolved ISO codes to a successor state.
    expect(byName('Serbia y Montenegro')[0]?.country).toBe('CS')
    expect(byName('Antillas Neerlandesas')[0]?.country).toBe('AN')
    expect(byName('Serbia')).toHaveLength(1)
  })

  it('has one country entry per ISO code and a capital wherever the source names one', () => {
    const countries = geoEntries().filter((entry) => entry.kind === 'country')
    const capitals = new Set(
      geoEntries()
        .filter((entry) => entry.kind === 'capital')
        .map((entry) => entry.country)
    )
    expect(countries).toHaveLength(252)
    expect(new Set(countries.map((entry) => entry.country)).size).toBe(252)
    // No capital in GeoNames, or (AN, CS) dissolved: theirs is listed under CW and RS.
    expect(
      countries
        .map((entry) => entry.country)
        .filter((country) => !capitals.has(country))
        .sort()
    ).toEqual(['AN', 'AQ', 'BV', 'CS', 'HM', 'TK', 'UM'])
  })

  it('names capitals in Spanish, including one the cities file does not have', () => {
    expect(byName('Londres', 'capital')).toMatchObject([{ country: 'GB', variants: ['London'] }])
    expect(byName('Pekín', 'capital')).toMatchObject([{ country: 'CN' }])
    expect(byName('Astaná', 'capital')[0]?.variants).toContain('Nur-Sultan')
    expect(byName('Diego García')).toMatchObject([{ id: 'capital:IO', kind: 'capital' }])
  })

  it('includes large cities and Argentine localities of any size', () => {
    expect(byName('Múnich', 'city')).toMatchObject([
      { country: 'DE', variants: ['Munich', 'München'] },
    ])
    expect(byName('Tres Capones', 'city')).toMatchObject([{ country: 'AR' }])
    expect(byName('Buenos Aires', 'capital')).toMatchObject([{ country: 'AR' }])
    expect(byName('Buenos Aires', 'capital')[0]?.variants).toContain('Capital Federal')
  })

  it('keeps homonyms as separate entries', () => {
    expect(new Set(byName('Córdoba').map((entry) => entry.country))).toEqual(
      new Set(['AR', 'ES', 'MX'])
    )
    expect(byName('San José').filter((entry) => entry.country === 'AR').length).toBeGreaterThan(1)
    expect(byName('Singapur').map((entry) => entry.kind)).toEqual(['country', 'capital'])
  })

  it('carries the attribution and version of the source', () => {
    expect(data.meta).toMatchObject({
      source: 'GeoNames',
      license: 'CC-BY-4.0',
      licenseUrl: 'https://creativecommons.org/licenses/by/4.0/',
      snapshot: '2026-12-26',
    })
    expect(data.meta.attribution).toContain('https://www.geonames.org')
  })
})
