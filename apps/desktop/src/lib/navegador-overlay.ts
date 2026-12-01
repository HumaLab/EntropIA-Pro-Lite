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
