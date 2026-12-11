/**
 * Pointer-based vertical list reordering (schema field cards).
 *
 * Tauri v2 windows default to `dragDropEnabled: true` — neither
 * `tauri.conf.json` nor `tauri.lite.conf.json` sets it — and on Windows
 * WebView2 that default means HTML5 DnD (`dragstart`/`dragover`/`drop`)
 * never fires inside the webview: the drag is hijacked for the OS file
 * drop the app relies on elsewhere (CollectionView's `onDragDropEvent`).
 * Disabling it is not an option, so reorder drags use pointer events on
 * the handle instead (`pointerdown` + `setPointerCapture`, `pointermove`
 * to track the slot, `pointerup` to commit; `Escape`/`pointercancel`
 * aborts). The gesture math lives here, framework-free, so it is unit
 * testable and reusable by any other vertical list that needs it.
 */

/**
 * The insertion slot for a vertical pointer position: the first card whose
 * midpoint sits below the pointer, or the end of the list when the pointer
 * is past every midpoint. Slots run 0..midpoints.length.
 */
export function slotFromPointerY(midpoints: number[], clientY: number): number {
  const slot = midpoints.findIndex((mid) => clientY < mid)
  return slot < 0 ? midpoints.length : slot
}

export interface LandingSlotParams {
  /** Current index of the dragged item. */
  from: number
  /** Raw insertion slot from {@link slotFromPointerY}, 0..count. */
  rawSlot: number
  /** How many items the list holds (dragged one included). */
  count: number
}

/**
 * Where the dragged item lands once removed from `from`: a raw slot past
 * it shifts down by one because the removal closes the gap. Returns null
 * when the slot is the item's own — dropping there must not reorder,
 * announce, or steal focus.
 */
export function landingSlot({ from, rawSlot, count }: LandingSlotParams): number | null {
  if (count <= 0) return null
  const clamped = Math.min(Math.max(rawSlot, 0), count)
  const landed = clamped > from ? clamped - 1 : clamped
  return landed === from ? null : landed
}
