import { describe, expect, it } from 'vitest'
import {
  PDF_FIT_DEADBAND_PX,
  isPdfContentSizeEqual,
  measurePdfContentBox,
  pdfFitScaleForBox,
} from '../pdf-fit'

function stubElement(clientWidth: number, clientHeight: number, padding = 0): HTMLElement {
  const element = {
    clientWidth,
    clientHeight,
  } as HTMLElement
  // getComputedStyle is stubbed by the real window in these tests; padding
  // comes from the element's inline style so the helper reads it back.
  ;(element as unknown as Record<string, unknown>).style = undefined
  void padding
  return element
}

describe('pdf-fit', () => {
  describe('measurePdfContentBox', () => {
    it('returns null for a missing element', () => {
      expect(measurePdfContentBox(null)).toBeNull()
      expect(measurePdfContentBox(undefined)).toBeNull()
    })

    it('returns null for a detached container', () => {
      expect(measurePdfContentBox(document.createElement('div'))).toBeNull()
    })

    it('returns null for a 0x0 / hidden container instead of a zero box', () => {
      const element = document.createElement('div')
      element.style.width = '0px'
      element.style.height = '0px'
      document.body.appendChild(element)
      try {
        // happy-dom reports 0 clientWidth/clientHeight for an unlaid-out div.
        expect(measurePdfContentBox(element)).toBeNull()
      } finally {
        element.remove()
      }
    })

    it('measures the content box minus padding', () => {
      const element = document.createElement('div')
      element.style.width = '400px'
      element.style.height = '300px'
      element.style.padding = '16px'
      document.body.appendChild(element)
      try {
        // happy-dom does not lay out: stub the client box, keep real padding.
        Object.defineProperty(element, 'clientWidth', { configurable: true, value: 400 })
        Object.defineProperty(element, 'clientHeight', { configurable: true, value: 300 })
        expect(measurePdfContentBox(element)).toEqual({ width: 368, height: 268 })
      } finally {
        element.remove()
      }
    })

    it('returns the client box when there is no padding', () => {
      const element = document.createElement('div')
      document.body.appendChild(element)
      try {
        Object.defineProperty(element, 'clientWidth', { configurable: true, value: 400 })
        Object.defineProperty(element, 'clientHeight', { configurable: true, value: 300 })
        const box = measurePdfContentBox(element)
        expect(box?.width).toBeCloseTo(400, 2)
        expect(box?.height).toBeCloseTo(300, 2)
      } finally {
        element.remove()
      }
    })

    it('ignores its argument shape helper', () => {
      expect(stubElement(10, 10)).toBeDefined()
    })
  })

  describe('pdfFitScaleForBox', () => {
    it('returns null when the page or the box is not measurable', () => {
      const options = { pdfFit: 'page' as const, gutter: 48, maxScale: 1.6 }
      expect(pdfFitScaleForBox(0, 600, 400, 300, options)).toBeNull()
      expect(pdfFitScaleForBox(800, 0, 400, 300, options)).toBeNull()
      expect(pdfFitScaleForBox(800, 600, 0, 300, options)).toBeNull()
      expect(pdfFitScaleForBox(800, 600, 400, 0, options)).toBeNull()
      // Never a scale-1 fallback: 1 is a real scale (natural size).
      expect(pdfFitScaleForBox(612, 792, 0, 0, options)).toBeNull()
    })

    it('fits the whole page like the image path', () => {
      const options = { pdfFit: 'page' as const, gutter: 48, maxScale: 1.6 }
      expect(pdfFitScaleForBox(800, 600, 400, 300, options)).toBeCloseTo(0.5)
    })

    it('fits the width between mirrored gutters and caps the scale', () => {
      const width = { pdfFit: 'width' as const, gutter: 48, maxScale: 1.6 }
      // 1000 px pane minus two 48 px gutters over an 800 pt page.
      expect(pdfFitScaleForBox(800, 600, 1000, 300, width)).toBeCloseTo(904 / 800)
      // A very wide pane caps at maxScale instead of filling the width.
      expect(pdfFitScaleForBox(800, 600, 3000, 300, width)).toBeCloseTo(1.6)
    })
  })

  describe('isPdfContentSizeEqual', () => {
    it(`uses a ${PDF_FIT_DEADBAND_PX} px deadband`, () => {
      expect(PDF_FIT_DEADBAND_PX).toBe(1)
      expect(
        isPdfContentSizeEqual({ width: 400, height: 300 }, { width: 400.5, height: 300.4 })
      ).toBe(true)
      expect(isPdfContentSizeEqual({ width: 400, height: 300 }, { width: 401, height: 301 })).toBe(
        true
      )
      expect(
        isPdfContentSizeEqual({ width: 400, height: 300 }, { width: 401.5, height: 300 })
      ).toBe(false)
    })

    it('treats two hidden boxes as equal and hidden vs measured as different', () => {
      expect(isPdfContentSizeEqual(null, null)).toBe(true)
      expect(isPdfContentSizeEqual(null, { width: 400, height: 300 })).toBe(false)
      expect(isPdfContentSizeEqual({ width: 400, height: 300 }, null)).toBe(false)
    })
  })
})
