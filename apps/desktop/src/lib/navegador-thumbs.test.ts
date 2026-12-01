import { describe, expect, it } from 'vitest'
import { thumbnailSite, tileSite } from './navegador-thumbs'

const shortcuts = [
  { id: 'a', title: 'Europeana', url: 'https://www.europeana.eu/es/collections' },
  { id: 'b', title: 'Archive', url: 'https://archive.org/' },
]

describe('thumbnailSite', () => {
  it('names the tile a loaded page belongs to, by host without www', () => {
    expect(thumbnailSite('https://europeana.eu/en/item/1', shortcuts)).toBe('europeana.eu')
    expect(thumbnailSite('https://www.archive.org/details/x', shortcuts)).toBe('archive.org')
  })

  it('is null for a page no tile points to, or no page', () => {
    expect(thumbnailSite('https://example.com/', shortcuts)).toBeNull()
    expect(thumbnailSite('about:blank', shortcuts)).toBeNull()
    expect(thumbnailSite(null, shortcuts)).toBeNull()
  })
})

describe('tileSite', () => {
  it('is the key the backend stores a tile picture under', () => {
    expect(tileSite('https://www.europeana.eu/es/collections')).toBe('europeana.eu')
    expect(tileSite('https://Scholar.Google.com/')).toBe('scholar.google.com')
    expect(tileSite('nope')).toBeNull()
  })
})
