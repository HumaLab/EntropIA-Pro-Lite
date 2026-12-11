import { describe, expect, it, beforeEach } from 'vitest'
import { clearPaletteRecents, loadPaletteRecents, recordPaletteRecent } from './recents'

describe('palette recents', () => {
  beforeEach(() => {
    localStorage.clear()
  })

  it('starts empty', () => {
    expect(loadPaletteRecents()).toEqual([])
  })

  it('records action ids most-recent-first without duplicates', () => {
    recordPaletteRecent('a')
    recordPaletteRecent('b')
    recordPaletteRecent('a')
    expect(loadPaletteRecents()).toEqual(['a', 'b'])
  })

  it('caps the list at eight', () => {
    for (let index = 0; index < 12; index += 1) recordPaletteRecent(`action-${index}`)
    const recents = loadPaletteRecents()
    expect(recents).toHaveLength(8)
    expect(recents[0]).toBe('action-11')
  })

  it('ignores blank ids and corrupt storage', () => {
    recordPaletteRecent('   ')
    expect(loadPaletteRecents()).toEqual([])
    localStorage.setItem('entropia:palette:recents', 'not-json[')
    expect(loadPaletteRecents()).toEqual([])
    localStorage.setItem('entropia:palette:recents', JSON.stringify({ not: 'a-list' }))
    expect(loadPaletteRecents()).toEqual([])
  })

  it('clears the list', () => {
    recordPaletteRecent('a')
    clearPaletteRecents()
    expect(loadPaletteRecents()).toEqual([])
  })
})
