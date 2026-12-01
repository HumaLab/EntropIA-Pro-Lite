/**
 * Whether something in the shell's overlay root draws over the page area, so
 * the Navegador's native webview (which draws above every HTML element) must
 * hide. Every child counts, except:
 *
 * - one marked `data-overlay-passive`: it lives in the root for good and is
 *   small (the help bubble's button); the page leaves room for it instead;
 * - one that is `hidden` (the help panel while it is closed).
 *
 * Counting every child, as the view once did, made the bubble's permanent
 * presence read as "a dialog is open": the page then stopped following the
 * window and never hid for a real dialog.
 */
export function overlayCovers(root: Element | null | undefined): boolean {
  if (!root) return false
  return Array.from(root.children).some(
    (child) =>
      !child.hasAttribute('data-overlay-passive') && !(child instanceof HTMLElement && child.hidden)
  )
}

export interface Box {
  left: number
  top: number
  width: number
  height: number
}

/**
 * The part of `page` that keeps clear of `obstacle` (plus `gap`): the largest
 * of the four rectangles beside it. Nothing HTML can draw over the native
 * page, so the page makes room for the help bubble instead of covering it.
 */
export function avoidObstacle(page: Box, obstacle: Box, gap = 8): Box {
  const right = page.left + page.width
  const bottom = page.top + page.height
  const oLeft = obstacle.left - gap
  const oTop = obstacle.top - gap
  const oRight = obstacle.left + obstacle.width + gap
  const oBottom = obstacle.top + obstacle.height + gap
  const overlaps = oLeft < right && oRight > page.left && oTop < bottom && oBottom > page.top
  if (!overlaps) return page

  const candidates: Box[] = [
    { left: page.left, top: page.top, width: page.width, height: oTop - page.top },
    { left: page.left, top: oBottom, width: page.width, height: bottom - oBottom },
    { left: page.left, top: page.top, width: oLeft - page.left, height: page.height },
    { left: oRight, top: page.top, width: right - oRight, height: page.height },
  ]
  let best = candidates[0] as Box
  for (const candidate of candidates) {
    if (
      Math.max(0, candidate.width) * Math.max(0, candidate.height) >
      Math.max(0, best.width) * Math.max(0, best.height)
    ) {
      best = candidate
    }
  }
  return best
}
