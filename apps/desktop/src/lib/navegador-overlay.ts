/** A child with no box of its own (its content is fixed) counts as overlapping. */
function overlaps(child: Element, page: Element): boolean {
  const a = child.getBoundingClientRect()
  const b = page.getBoundingClientRect()
  if (a.width === 0 || a.height === 0) return true
  return a.left < b.right && b.left < a.right && a.top < b.bottom && b.top < a.bottom
}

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
 *
 * With `page`, only what overlaps it counts: a page in a small window stays
 * visible next to the open help chat.
 */
export function overlayCovers(root: Element | null | undefined, page?: Element | null): boolean {
  if (!root) return false
  return Array.from(root.children).some(
    (child) =>
      !child.hasAttribute('data-overlay-passive') &&
      !(child instanceof HTMLElement && child.hidden) &&
      (!page || overlaps(child, page))
  )
}
