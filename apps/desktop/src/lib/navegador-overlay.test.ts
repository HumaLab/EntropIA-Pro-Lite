import { describe, expect, it } from 'vitest'
import { overlayCovers } from './navegador-overlay'

describe('overlayCovers', () => {
  it('ignores passive and hidden children only', () => {
    const root = document.createElement('div')
    expect(overlayCovers(root)).toBe(false)
    const bubble = document.createElement('button')
    bubble.setAttribute('data-overlay-passive', '')
    const panel = document.createElement('div')
    panel.hidden = true
    root.append(bubble, panel)
    expect(overlayCovers(root)).toBe(false)
    panel.hidden = false
    expect(overlayCovers(root)).toBe(true)
    expect(overlayCovers(null)).toBe(false)
  })
})
