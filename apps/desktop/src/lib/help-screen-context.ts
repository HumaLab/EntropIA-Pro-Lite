import type { HelpScreenContext } from './help'
import type { View } from './navigation'

/**
 * Build a metadata-only snapshot of what the user currently has open in the
 * active pane (Spec S6 / Card T-41). Never includes document text, selected
 * text, notes, or private excerpts.
 */
export function captureScreenContext(view: View, selectionLength?: number): HelpScreenContext {
  const ctx: HelpScreenContext = { view: view.name }

  if (view.name === 'collection') {
    ctx.collectionId = view.id
    if (view.collectionName) ctx.collectionName = view.collectionName
  } else if (view.name === 'item') {
    ctx.collectionId = view.collectionId
    if (view.collectionName) ctx.collectionName = view.collectionName
    ctx.itemId = view.itemId
    if (view.itemTitle) ctx.itemTitle = view.itemTitle
    if (view.assetId) ctx.assetId = view.assetId
    if (typeof view.pageNumber === 'number' && view.pageNumber >= 1) {
      ctx.pageNumber = view.pageNumber
    }
  }

  const len =
    typeof selectionLength === 'number'
      ? selectionLength
      : typeof window !== 'undefined'
        ? (window.getSelection()?.toString() ?? '').trim().length
        : 0
  if (len > 0) {
    ctx.selectionLength = len
  }

  return ctx
}
