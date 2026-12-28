import { describe, expect, it, vi } from 'vitest'
import { installHelpUiOpen, toNavigationView, UI_OPEN_REQUEST_EVENT } from './help-ui-open'
import type { View } from './navigation'

describe('help-ui-open', () => {
  it('translates item, collection and root view requests cleanly', () => {
    expect(
      toNavigationView({
        view: 'item',
        collectionId: 'col_1',
        collectionName: 'Alfa',
        itemId: 'ite_1',
        itemTitle: 'Carta',
        assetId: 'ast_2',
        page: 2,
      })
    ).toEqual({
      name: 'item',
      collectionId: 'col_1',
      collectionName: 'Alfa',
      itemId: 'ite_1',
      itemTitle: 'Carta',
      assetId: 'ast_2',
      pageNumber: 2,
    })

    expect(
      toNavigationView({
        view: 'collection',
        collectionId: 'col_1',
        collectionName: 'Alfa',
      })
    ).toEqual({
      name: 'collection',
      id: 'col_1',
      collectionName: 'Alfa',
    })

    expect(toNavigationView({ view: 'research' })).toEqual({ name: 'research' })
    expect(toNavigationView({ view: 'laboratory' })).toEqual({ name: 'laboratory' })
    expect(toNavigationView({ view: 'unknown-view' })).toBeNull()
    expect(toNavigationView({ view: 'item', collectionId: 'col_1' })).toBeNull()
  })

  it('navigates the active pane on help://ui-open and unregisters on cleanup', async () => {
    const handlers: Array<(event: { payload: unknown }) => void> = []
    const unlisten = vi.fn()
    const listenFn = vi.fn(async (eventName: string, cb: (event: { payload: unknown }) => void) => {
      expect(eventName).toBe(UI_OPEN_REQUEST_EVENT)
      handlers.push(cb)
      return unlisten
    })
    const navigated: View[] = []
    const stop = installHelpUiOpen(
      { navigateActive: (view) => navigated.push(view) },
      { listenFn: listenFn as never }
    )
    await Promise.resolve()

    handlers[0]?.({
      payload: {
        view: 'item',
        collectionId: 'col_1',
        collectionName: 'Alfa',
        itemId: 'ite_1',
        itemTitle: 'Carta',
        assetId: 'ast_1',
        page: 1,
      },
    })
    expect(navigated).toHaveLength(1)
    expect(navigated[0]).toMatchObject({
      name: 'item',
      itemId: 'ite_1',
      assetId: 'ast_1',
      pageNumber: 1,
    })

    stop()
    expect(unlisten).toHaveBeenCalledTimes(1)
  })
})
