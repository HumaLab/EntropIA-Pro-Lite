import { afterEach, describe, expect, it, vi } from 'vitest'
import { floatingPopup, placeFloatingPopup } from '../floating-popup'

const VIEWPORT = { width: 800, height: 600 }
const ANCHOR = { top: 100, left: 50, width: 180, height: 32 }

function rect(rectangle: { top: number; left: number; width: number; height: number }): DOMRect {
  return {
    ...rectangle,
    right: rectangle.left + rectangle.width,
    bottom: rectangle.top + rectangle.height,
    x: rectangle.left,
    y: rectangle.top,
    toJSON() {},
  } as DOMRect
}

afterEach(() => {
  document.querySelectorAll('[data-floating-popup-test]').forEach((node) => node.remove())
  vi.restoreAllMocks()
})

describe('placeFloatingPopup', () => {
  it('opens below by default and grows from the trigger to the content width', () => {
    expect(
      placeFloatingPopup({
        anchor: ANCHOR,
        popup: { width: 400, height: 100 },
        viewport: VIEWPORT,
      })
    ).toEqual({ top: 136, left: 50, width: 400, maxHeight: 456, placement: 'below' })
  })

  it('flips above when the popup fits above but not below', () => {
    expect(
      placeFloatingPopup({
        anchor: { ...ANCHOR, top: 420 },
        popup: { width: 220, height: 300 },
        viewport: VIEWPORT,
      })
    ).toEqual({ top: 116, left: 50, width: 220, maxHeight: 408, placement: 'above' })
  })

  it('caps height to the available room when neither direction has enough space', () => {
    expect(
      placeFloatingPopup({
        anchor: ANCHOR,
        popup: { width: 220, height: 900 },
        viewport: { width: 800, height: 300 },
      })
    ).toEqual({ top: 136, left: 50, width: 220, maxHeight: 156, placement: 'below' })
  })

  it('clamps content width to the viewport and keeps the popup inside both margins', () => {
    expect(
      placeFloatingPopup({
        anchor: { ...ANCHOR, left: 350 },
        popup: { width: 900, height: 80 },
        viewport: { width: 400, height: 600 },
      })
    ).toEqual({ top: 136, left: 8, width: 384, maxHeight: 456, placement: 'below' })
  })
})

describe('floatingPopup action', () => {
  it('portals the popup and recomputes fixed geometry on scroll and resize', () => {
    const originalWidth = Object.getOwnPropertyDescriptor(window, 'innerWidth')
    const originalHeight = Object.getOwnPropertyDescriptor(window, 'innerHeight')
    const host = document.createElement('div')
    host.dataset.floatingPopupTest = ''
    const anchor = document.createElement('button')
    const popup = document.createElement('div')
    popup.dataset.floatingPopupTest = ''
    host.append(anchor, popup)
    document.body.append(host)

    let anchorRect = { ...ANCHOR, top: 100, left: 40 }
    vi.spyOn(anchor, 'getBoundingClientRect').mockImplementation(() => rect(anchorRect))
    vi.spyOn(popup, 'getBoundingClientRect').mockImplementation(() =>
      rect({ top: 0, left: 0, width: 700, height: 300 })
    )
    let action: ReturnType<typeof floatingPopup> | undefined

    try {
      Object.defineProperty(window, 'innerWidth', { configurable: true, value: 800 })
      Object.defineProperty(window, 'innerHeight', { configurable: true, value: 600 })

      action = floatingPopup(popup, { anchor })
      expect(host.contains(popup)).toBe(false)
      expect(popup.style.position).toBe('fixed')
      expect(popup.style.left).toBe('40px')
      expect(popup.style.width).toBe('560px')
      expect(popup.style.top).toBe('136px')

      anchorRect = { ...anchorRect, top: 400, left: 200 }
      window.dispatchEvent(new Event('scroll'))
      expect(popup.style.top).toBe('96px')
      expect(popup.style.left).toBe('200px')

      Object.defineProperty(window, 'innerWidth', { configurable: true, value: 300 })
      Object.defineProperty(window, 'innerHeight', { configurable: true, value: 450 })
      window.dispatchEvent(new Event('resize'))
      expect(popup.style.width).toBe('284px')
      expect(popup.style.maxHeight).toBe('388px')
    } finally {
      action?.destroy()
      host.remove()
      if (originalWidth) Object.defineProperty(window, 'innerWidth', originalWidth)
      else Reflect.deleteProperty(window, 'innerWidth')
      if (originalHeight) Object.defineProperty(window, 'innerHeight', originalHeight)
      else Reflect.deleteProperty(window, 'innerHeight')
    }
  })
})
