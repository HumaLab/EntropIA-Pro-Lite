import { describe, expect, it } from 'vitest'
import { avoidObstacle, overlayCovers } from './navegador-overlay'

const page = { left: 0, top: 100, width: 1000, height: 600 }

describe('avoidObstacle', () => {
  it('leaves the page alone when the obstacle is outside it', () => {
    expect(avoidObstacle(page, { left: 1100, top: 100, width: 56, height: 56 })).toEqual(page)
    expect(avoidObstacle(page, { left: 400, top: 720, width: 56, height: 56 })).toEqual(page)
  })

  it('keeps the largest part of the page beside the obstacle, with a gap', () => {
    // At the bottom centre (the bubble's default): the page ends above it.
    expect(avoidObstacle(page, { left: 472, top: 670, width: 56, height: 56 }, 8)).toEqual({
      left: 0,
      top: 100,
      width: 1000,
      height: 562,
    })
    // On the right edge, halfway down: the page ends left of it.
    expect(avoidObstacle(page, { left: 960, top: 380, width: 56, height: 56 }, 8)).toEqual({
      left: 0,
      top: 100,
      width: 952,
      height: 600,
    })
    // At the top left corner: whichever side keeps more (here, right of it).
    expect(avoidObstacle(page, { left: 0, top: 90, width: 56, height: 56 }, 8)).toEqual({
      left: 64,
      top: 100,
      width: 936,
      height: 600,
    })
  })
})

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
