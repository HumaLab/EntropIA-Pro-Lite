import { listen, type UnlistenFn } from '@tauri-apps/api/event'
import type { View } from './navigation'

export const UI_OPEN_REQUEST_EVENT = 'help://ui-open'

export interface UiOpenRequest {
  view: string
  collectionId?: string
  collectionName?: string
  itemId?: string
  itemTitle?: string
  assetId?: string
  page?: number
}

const ROOT_VIEWS = new Set<View['name']>([
  'home',
  'collections',
  'rag-chat',
  'research',
  'laboratory',
  'writing',
  'biblioteca',
  'db-browser',
  'settings',
  'navegador',
])

export interface HelpUiOpenWorkspace {
  navigateActive(view: View): void
}

export interface HelpUiOpenDeps {
  listenFn?: typeof listen
}

export function toNavigationView(request: UiOpenRequest): View | null {
  if (!request || typeof request.view !== 'string') return null

  if (request.view === 'item') {
    if (!request.collectionId || !request.itemId) return null
    return {
      name: 'item',
      collectionId: request.collectionId,
      collectionName: request.collectionName ?? request.collectionId,
      itemId: request.itemId,
      itemTitle: request.itemTitle ?? request.itemId,
      assetId: request.assetId ?? null,
      pageNumber: request.page ?? null,
    }
  }

  if (request.view === 'collection') {
    if (!request.collectionId) return null
    return {
      name: 'collection',
      id: request.collectionId,
      collectionName: request.collectionName ?? request.collectionId,
    }
  }

  if (ROOT_VIEWS.has(request.view as View['name'])) {
    return { name: request.view } as View
  }

  return null
}

/**
 * Listen for validated `help://ui-open` events emitted by `ui_open_item` in
 * the help backend and navigate the active workspace pane synchronously.
 */
export function installHelpUiOpen(
  workspace: HelpUiOpenWorkspace,
  deps: HelpUiOpenDeps = {}
): () => void {
  const listenFn = deps.listenFn ?? listen
  let stopped = false
  let unlisten: UnlistenFn | null = null

  void listenFn<UiOpenRequest>(UI_OPEN_REQUEST_EVENT, (event) => {
    if (stopped) return
    const target = toNavigationView(event.payload)
    if (target) {
      workspace.navigateActive(target)
    }
  }).then((stop) => {
    if (stopped) stop()
    else unlisten = stop
  })

  return () => {
    stopped = true
    unlisten?.()
  }
}
