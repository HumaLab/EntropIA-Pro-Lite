/**
 * Shared PDF-fit helpers for {@link ../DocumentViewer.svelte}.
 *
 * The viewer fits a PDF page inside the scroll container's content box
 * (clientWidth/clientHeight minus padding — the same box `measureContainer`
 * uses, so observation and fit can never disagree). When the box is not
 * measurable (0×0, detached, `display:none`) every helper returns `null`:
 * the caller keeps the previous bitmap untouched and rasterizes nothing.
 * A natural-size fallback (scale 1) is never returned for that case — a
 * 612×792 pt page at scale 1 inside a tiny pane reads as ~3× enlarged and
 * cropped, which is the maximize/restore flash this guards against.
 */

/** Content-box size in CSS px, or `null` when it cannot be measured. */
export interface PdfContentBox {
  width: number
  height: number
}

/** Deadband for "the measured size changed": sub-pixel jitter never refits. */
export const PDF_FIT_DEADBAND_PX = 1

function readCssPx(value: string): number {
  const parsed = Number.parseFloat(value)
  return Number.isFinite(parsed) ? parsed : 0
}

/**
 * Content box of the PDF scroller: `clientWidth`/`clientHeight` (which
 * already exclude scrollbars and borders, unlike `getBoundingClientRect`)
 * minus padding. Returns `null` when the element is missing, detached or
 * hidden (`display:none` reports 0×0).
 */
export function measurePdfContentBox(
  element: HTMLElement | null | undefined
): PdfContentBox | null {
  if (!element || !element.isConnected) return null
  if (typeof element.clientWidth !== 'number' || typeof element.clientHeight !== 'number') {
    return null
  }
  let style: CSSStyleDeclaration
  try {
    style = getComputedStyle(element)
  } catch {
    // getComputedStyle can throw on a detached node in some environments.
    return null
  }
  const padX = readCssPx(style.paddingLeft) + readCssPx(style.paddingRight)
  const padY = readCssPx(style.paddingTop) + readCssPx(style.paddingBottom)
  const width = Math.max(0, Number((element.clientWidth - padX).toFixed(2)))
  const height = Math.max(0, Number((element.clientHeight - padY).toFixed(2)))
  if (width <= 0 || height <= 0) return null
  return { width, height }
}

export type PdfFitMode = 'page' | 'width'

/**
 * Scale that fits a `pageW × pageH` (PDF points) page inside a measured
 * `boxW × boxH` (CSS px) content box, before the manual zoom multiplier.
 * Returns `null` when either box is not measurable — never a scale-1
 * fallback that would draw a natural-size page into a tiny pane.
 */
export function pdfFitScaleForBox(
  pageW: number,
  pageH: number,
  boxW: number,
  boxH: number,
  options: { pdfFit: PdfFitMode; gutter: number; maxScale: number }
): number | null {
  if (pageW <= 0 || pageH <= 0 || boxW <= 0 || boxH <= 0) return null
  if (options.pdfFit === 'width') {
    // Room for the toolbar column on the right, mirrored on the left so the
    // page stays centered.
    const readable = Math.max(1, boxW - 2 * options.gutter)
    return Math.min(readable / pageW, options.maxScale)
  }
  return Math.min(boxW / pageW, boxH / pageH)
}

/**
 * True when two measured content boxes are equal within `deadband` px
 * (defaults to {@link PDF_FIT_DEADBAND_PX}). Two `null` boxes are equal;
 * a `null` box never equals a measured one.
 */
export function isPdfContentSizeEqual(
  a: PdfContentBox | null,
  b: PdfContentBox | null,
  deadband: number = PDF_FIT_DEADBAND_PX
): boolean {
  if (a === null || b === null) return a === null && b === null
  return Math.abs(a.width - b.width) <= deadband && Math.abs(a.height - b.height) <= deadband
}
