import { describe, it, expect, beforeEach } from 'vitest'
import { NavigationStore, rightPanelOnArrival, type View } from './navigation'
import { locale, t } from './i18n'

describe('NavigationStore', () => {
  let nav: NavigationStore

  beforeEach(() => {
    nav = new NavigationStore()
    locale.set('es')
  })

  it('starts at home view', () => {
    expect(nav.current).toEqual({ name: 'home' })
  })

  it('canGoBack is false at root', () => {
    expect(nav.canGoBack).toBe(false)
  })

  it('navigate adds view to history and updates current', () => {
    const view: View = { name: 'collection', id: 'c1', collectionName: 'My Collection' }
    nav.navigate(view)
    expect(nav.current).toEqual(view)
    expect(nav.canGoBack).toBe(true)
  })

  it('navigate to item view shows item as current', () => {
    const collectionView: View = { name: 'collection', id: 'c1', collectionName: 'Coll A' }
    const itemView: View = {
      name: 'item',
      collectionId: 'c1',
      collectionName: 'Coll A',
      itemId: 'i1',
      itemTitle: 'Document 1',
    }
    nav.navigate(collectionView)
    nav.navigate(itemView)
    expect(nav.current).toEqual(itemView)
  })

  it('back removes last view and updates current', () => {
    nav.navigate({ name: 'collection', id: 'c1', collectionName: 'Test' })
    nav.back()
    expect(nav.current).toEqual({ name: 'home' })
    expect(nav.canGoBack).toBe(false)
  })

  it('back is no-op at root', () => {
    nav.back()
    expect(nav.current).toEqual({ name: 'home' })
    expect(nav.canGoBack).toBe(false)
  })

  it('back traverses full history correctly', () => {
    nav.navigate({ name: 'collection', id: 'c1', collectionName: 'A' })
    nav.navigate({
      name: 'item',
      collectionId: 'c1',
      collectionName: 'A',
      itemId: 'i1',
      itemTitle: 'Doc',
    })
    nav.back()
    expect(nav.current).toEqual({ name: 'collection', id: 'c1', collectionName: 'A' })
    nav.back()
    expect(nav.current).toEqual({ name: 'home' })
  })

  it('breadcrumb builds from the current view parent chain', () => {
    expect(nav.breadcrumb).toEqual([])

    nav.navigate({ name: 'collection', id: 'c1', collectionName: 'Photos' })
    expect(nav.breadcrumb).toEqual(['Colecciones', 'Photos'])

    nav.navigate({
      name: 'item',
      collectionId: 'c1',
      collectionName: 'Photos',
      itemId: 'i1',
      itemTitle: 'Sunset.jpg',
    })
    expect(nav.breadcrumb).toEqual(['Colecciones', 'Photos'])
  })

  it('breadcrumb shows the selected asset without the redundant item level', () => {
    nav.navigate({
      name: 'item',
      collectionId: 'c1',
      collectionName: 'Resoluciones SOIP',
      itemId: 'i1',
      itemTitle: '114',
      assetId: 'asset-2',
      assetLabel: '114_page_2.png',
    })

    expect(nav.breadcrumb).toEqual(['Colecciones', 'Resoluciones SOIP', '114_page_2.png'])
  })

  it('uses the selected asset as the leaf when its label matches the item title', () => {
    nav.navigate({
      name: 'item',
      collectionId: 'c1',
      collectionName: 'Photos',
      itemId: 'i1',
      itemTitle: 'Sunset.jpg',
      assetId: 'asset-1',
      assetLabel: 'Sunset.jpg',
    })

    expect(nav.breadcrumb).toEqual(['Colecciones', 'Photos', 'Sunset.jpg'])
  })

  it('does not repeat breadcrumb levels when history contains repeated parent nodes', () => {
    const collectionView: View = { name: 'collection', id: 'c1', collectionName: 'Photos' }
    const itemView: View = {
      name: 'item',
      collectionId: 'c1',
      collectionName: 'Photos',
      itemId: 'i1',
      itemTitle: 'Sunset.jpg',
    }

    nav.navigate(collectionView)
    nav.navigate(itemView)
    nav.navigate(collectionView)
    nav.navigate(itemView)

    expect(nav.breadcrumb).toEqual(['Colecciones', 'Photos'])

    nav.back()

    expect(nav.breadcrumb).toEqual(['Colecciones', 'Photos'])
  })

  it('breadcrumb updates after back', () => {
    nav.navigate({ name: 'collection', id: 'c1', collectionName: 'Docs' })
    nav.navigate({
      name: 'item',
      collectionId: 'c1',
      collectionName: 'Docs',
      itemId: 'i1',
      itemTitle: 'Report',
    })
    nav.back()
    expect(nav.breadcrumb).toEqual(['Colecciones', 'Docs'])
  })

  it('navigates to settings view', () => {
    nav.navigate({ name: 'settings' })
    expect(nav.current).toEqual({ name: 'settings' })
    expect(nav.canGoBack).toBe(true)
  })

  // D9 (S13): there is no help root view anymore — the help chat lives in
  // the floating bubble, so `help` is not a navigable View at all (the
  // exhaustive switches in tab-meta.ts and the route loader prove it at
  // type level; these tests pin the breadcrumb roots that remain).
  it('navigates to db browser view', () => {
    nav.navigate({ name: 'db-browser' })
    expect(nav.current).toEqual({ name: 'db-browser' })
    expect(nav.canGoBack).toBe(true)
  })

  it('db browser breadcrumb is its own root: Base de datos', () => {
    nav.navigate({ name: 'db-browser' })
    expect(nav.breadcrumb).toEqual(['Base de datos'])
  })

  it('navigates to the navegador and shows it in the breadcrumb', () => {
    nav.navigate({ name: 'navegador' })
    expect(nav.current).toEqual({ name: 'navegador' })
    expect(nav.breadcrumb).toEqual(['Navegador'])
  })

  it('navigates to rag chat view', () => {
    nav.navigate({ name: 'rag-chat' })
    expect(nav.current).toEqual({ name: 'rag-chat' })
    expect(nav.canGoBack).toBe(true)
  })

  it('rag chat breadcrumb is its own root: Chat', () => {
    nav.navigate({ name: 'rag-chat' })
    expect(nav.breadcrumb).toEqual(['Chat'])
  })

  it('openRootSection rebuilds canonical breadcrumb for rag chat', () => {
    nav.navigate({ name: 'collection', id: 'c1', collectionName: 'Archivo' })

    nav.openRootSection({ name: 'rag-chat' })

    expect(nav.current).toEqual({ name: 'rag-chat' })
    expect(nav.breadcrumb).toEqual(['Chat'])
    expect(nav.canGoBack).toBe(true)
  })

  it('each section is its own breadcrumb root, a sibling of Colecciones', () => {
    nav.navigate({ name: 'db-browser' })
    expect(nav.breadcrumb).toEqual(['Base de datos'])

    nav.navigate({ name: 'rag-chat' })
    expect(nav.breadcrumb).toEqual(['Chat'])

    nav.navigate({ name: 'research' })
    expect(nav.breadcrumb).toEqual(['Investigación'])

    nav.navigate({ name: 'writing' })
    expect(nav.breadcrumb).toEqual(['Escritura'])

    nav.navigate({ name: 'biblioteca' })
    expect(nav.breadcrumb).toEqual(['Biblioteca'])

    nav.navigate({ name: 'settings' })
    expect(nav.breadcrumb).toEqual(['Configuración'])

    nav.navigate({ name: 'navegador' })
    expect(nav.breadcrumb).toEqual(['Navegador'])
  })

  it('investigation breadcrumbs under Investigación, never under Colecciones', () => {
    nav.navigate({ name: 'research' })
    nav.navigate({ name: 'investigation', jobId: 'j1', title: 'Pregunta larga' })

    expect(nav.breadcrumb).toEqual(['Investigación', 'Pregunta larga'])
  })

  it('a writing document breadcrumbs under Escritura, never under Colecciones', () => {
    nav.navigate({ name: 'writing', documentId: 'w1', documentTitle: 'Manuscrito' })
    expect(nav.breadcrumb).toEqual(['Escritura', 'Manuscrito'])

    nav.navigate({ name: 'writing' })
    expect(nav.breadcrumb).toEqual(['Escritura'])
  })

  it('settings breadcrumb is its own root: Configuración', () => {
    nav.navigate({ name: 'settings' })
    expect(nav.breadcrumb).toEqual(['Configuración'])
  })

  it('can go back from settings to home', () => {
    nav.navigate({ name: 'settings' })
    nav.back()
    expect(nav.current).toEqual({ name: 'home' })
    expect(nav.canGoBack).toBe(false)
  })

  it('replaces occurrence targets without growing history and preserves citation navigation', () => {
    const collection: View = { name: 'collection', id: 'c1', collectionName: 'Test' }
    const target = {
      kind: 'entity' as const,
      value: 'José',
      collectionId: 'c1',
      collectionName: 'Test',
      itemId: 'i1',
      itemTitle: 'One',
      assetId: 'a1',
    }
    const second = { ...target, itemId: 'i2', assetId: 'a2' }
    const session = { kind: 'entity' as const, targets: [target, second], index: 0 }
    nav.navigate(collection)
    nav.navigate({ name: 'item', ...target, occurrenceSession: session })
    let depth = 0
    const unsubscribe = nav.subscribe(({ history }) => {
      depth = history.length
    })
    nav.replace({ name: 'item', ...second, occurrenceSession: { ...session, index: 1 } })
    expect(depth).toBe(3)
    expect(nav.current).toMatchObject({ itemId: 'i2', occurrenceSession: { index: 1 } })
    nav.back()
    expect(nav.current).toEqual(collection)
    const citation: View = {
      name: 'item',
      ...target,
      citationRange: { start: 0, end: 4, text: 'José' },
    }
    nav.navigate(citation)
    expect(nav.current).toEqual(citation)
    nav.back()
    expect(nav.current).toEqual(collection)
    unsubscribe()
  })

  it('replace works with settings view', () => {
    nav.navigate({ name: 'collection', id: 'c1', collectionName: 'Test' })
    nav.replace({ name: 'settings' })
    expect(nav.current).toEqual({ name: 'settings' })
    expect(nav.breadcrumb).toEqual(['Configuración'])
  })

  it('openRootSection rebuilds canonical breadcrumb for settings', () => {
    nav.navigate({ name: 'collection', id: 'c1', collectionName: 'Archivo' })
    nav.navigate({
      name: 'item',
      collectionId: 'c1',
      collectionName: 'Archivo',
      itemId: 'i1',
      itemTitle: 'Acta',
    })

    nav.openRootSection({ name: 'settings' })

    expect(nav.current).toEqual({ name: 'settings' })
    expect(nav.breadcrumb).toEqual(['Configuración'])
    expect(nav.canGoBack).toBe(true)
  })

  it('openRootSection pushes each distinct section so Back unwinds one at a time', () => {
    nav.openRootSection({ name: 'settings' })
    nav.openRootSection({ name: 'db-browser' })
    nav.openRootSection({ name: 'settings' })

    expect(nav.current).toEqual({ name: 'settings' })
    expect(nav.breadcrumb).toEqual(['Configuración'])

    nav.back()
    expect(nav.current).toEqual({ name: 'db-browser' })
    nav.back()
    expect(nav.current).toEqual({ name: 'settings' })
    nav.back()
    expect(nav.current).toEqual({ name: 'home' })
    expect(nav.canGoBack).toBe(false)
  })

  it.each([
    ['research', { name: 'research' } as const],
    ['rag-chat', { name: 'rag-chat' } as const],
    ['settings', { name: 'settings' } as const],
    ['writing', { name: 'writing' } as const],
  ])('back from %s opened from an item returns to that item', (_name, section) => {
    const item: View = {
      name: 'item',
      collectionId: 'c1',
      collectionName: 'Archivo',
      itemId: 'i1',
      itemTitle: 'Acta',
      assetId: 'a1',
      assetLabel: 'acta.png',
    }
    nav.navigate({ name: 'collection', id: 'c1', collectionName: 'Archivo' })
    nav.navigate(item)

    nav.openRootSection(section)
    nav.back()

    expect(nav.current).toEqual(item)
  })

  it('collections hierarchy still works after returning from a root section', () => {
    const collection: View = { name: 'collection', id: 'c1', collectionName: 'Archivo' }
    const item: View = {
      name: 'item',
      collectionId: 'c1',
      collectionName: 'Archivo',
      itemId: 'i1',
      itemTitle: 'Acta',
      assetId: 'a1',
      assetLabel: 'acta.png',
    }
    nav.navigate(collection)
    nav.navigate(item)

    nav.openRootSection({ name: 'research' })
    nav.back()
    expect(nav.current).toEqual(item)

    nav.back()
    expect(nav.current).toEqual(collection)

    nav.back()
    expect(nav.current).toEqual({ name: 'home' })
    expect(nav.canGoBack).toBe(false)
  })

  it('back from a root section opened at home returns to home', () => {
    nav.openRootSection({ name: 'research' })
    nav.back()

    expect(nav.current).toEqual({ name: 'home' })
    expect(nav.canGoBack).toBe(false)
  })

  it('back from a root section opened from a collection returns to that collection', () => {
    const collection: View = { name: 'collection', id: 'c1', collectionName: 'Archivo' }
    nav.navigate(collection)

    nav.openRootSection({ name: 'settings' })
    nav.back()

    expect(nav.current).toEqual(collection)
  })

  it('switching root sections from an item stacks, and Back unwinds through each one', () => {
    const item: View = {
      name: 'item',
      collectionId: 'c1',
      collectionName: 'Archivo',
      itemId: 'i1',
      itemTitle: 'Acta',
      assetId: 'a1',
      assetLabel: 'acta.png',
    }
    nav.navigate({ name: 'collection', id: 'c1', collectionName: 'Archivo' })
    nav.navigate(item)

    nav.openRootSection({ name: 'research' })
    nav.navigate({ name: 'investigation', jobId: 'j1', title: 'Pregunta' })
    nav.openRootSection({ name: 'rag-chat' })
    nav.openRootSection({ name: 'settings' })
    nav.openRootSection({ name: 'writing' })

    nav.back()
    expect(nav.current).toEqual({ name: 'settings' })
    nav.back()
    expect(nav.current).toEqual({ name: 'rag-chat' })
    nav.back()
    expect(nav.current).toEqual({ name: 'investigation', jobId: 'j1', title: 'Pregunta' })
    nav.back()
    expect(nav.current).toEqual({ name: 'research' })
    nav.back()

    expect(nav.current).toEqual(item)
  })

  it('resetToPath rebuilds canonical history for cross-collection item navigation', () => {
    nav.navigate({ name: 'collection', id: 'c1', collectionName: 'Origen' })
    nav.navigate({
      name: 'item',
      collectionId: 'c1',
      collectionName: 'Origen',
      itemId: 'i1',
      itemTitle: 'Documento origen',
    })

    nav.resetToPath([
      { name: 'collections' },
      { name: 'collection', id: 'c2', collectionName: 'Destino' },
      {
        name: 'item',
        collectionId: 'c2',
        collectionName: 'Destino',
        itemId: 'i2',
        itemTitle: 'Documento destino',
      },
    ])

    expect(nav.breadcrumb).toEqual(['Colecciones', 'Destino'])

    nav.back()

    expect(nav.current).toEqual({ name: 'collection', id: 'c2', collectionName: 'Destino' })
    expect(nav.breadcrumb).toEqual(['Colecciones', 'Destino'])
  })

  it('emits localized breadcrumbs again when locale changes', () => {
    nav.navigate({ name: 'collections' })
    const snapshots: string[][] = []
    const unsubscribe = nav.subscribe((snapshot) => {
      snapshots.push(snapshot.breadcrumb)
    })

    locale.set('en')

    expect(snapshots.at(-1)).toEqual(['Collections'])
    unsubscribe()
  })

  it('stops following the locale once disposed', () => {
    nav.navigate({ name: 'collections' })
    const snapshots: string[][] = []
    const unsubscribe = nav.subscribe((snapshot) => {
      snapshots.push(snapshot.breadcrumb)
    })
    const before = snapshots.length

    nav.dispose()
    locale.set('en')

    expect(snapshots).toHaveLength(before)
    unsubscribe()
  })

  it('home has no breadcrumb: the page is the start, not a place in a path', () => {
    expect(nav.current).toEqual({ name: 'home' })
    expect(nav.breadcrumb).toEqual([])
  })

  it('navigating to collections from home works and back returns to home', () => {
    nav.navigate({ name: 'collections' })
    expect(nav.current).toEqual({ name: 'collections' })
    expect(nav.breadcrumb).toEqual(['Colecciones'])
    expect(nav.canGoBack).toBe(true)

    nav.back()
    expect(nav.current).toEqual({ name: 'home' })
    expect(nav.canGoBack).toBe(false)
  })

  it('openRootSection from home pushes each section so Back returns through settings first', () => {
    nav.openRootSection({ name: 'settings' })
    nav.openRootSection({ name: 'rag-chat' })

    expect(nav.current).toEqual({ name: 'rag-chat' })

    nav.back()
    expect(nav.current).toEqual({ name: 'settings' })

    nav.back()
    expect(nav.current).toEqual({ name: 'home' })
    expect(nav.canGoBack).toBe(false)
  })

  it('navigate is a no-op when the view equals the current one', () => {
    nav.navigate({ name: 'collections' })
    expect(nav.current).toEqual({ name: 'collections' })

    nav.navigate({ name: 'collections' })
    expect(nav.canGoBack).toBe(true)

    nav.back()
    expect(nav.current).toEqual({ name: 'home' })
    expect(nav.canGoBack).toBe(false)
  })

  it('tapping the current section icon twice adds nothing', () => {
    nav.openRootSection({ name: 'rag-chat' })
    nav.openRootSection({ name: 'rag-chat' })

    expect(nav.current).toEqual({ name: 'rag-chat' })

    nav.back()
    expect(nav.current).toEqual({ name: 'home' })
    expect(nav.canGoBack).toBe(false)
  })

  it('Inicio -> Chat -> Investigacion -> Escritura, Back x3 unwinds one screen at a time', () => {
    nav.navigate({ name: 'rag-chat' })
    nav.navigate({ name: 'research' })
    nav.navigate({ name: 'writing' })

    expect(nav.current).toEqual({ name: 'writing' })

    nav.back()
    expect(nav.current).toEqual({ name: 'research' })

    nav.back()
    expect(nav.current).toEqual({ name: 'rag-chat' })

    nav.back()
    expect(nav.current).toEqual({ name: 'home' })
    expect(nav.canGoBack).toBe(false)
  })

  it('Inicio -> Colecciones -> collection A -> document 1 -> Chat, then Back all the way home', () => {
    const collectionA: View = { name: 'collection', id: 'a', collectionName: 'A' }
    const document1: View = {
      name: 'item',
      collectionId: 'a',
      collectionName: 'A',
      itemId: 'doc-1',
      itemTitle: 'Documento 1',
    }

    nav.navigate({ name: 'collections' })
    nav.navigate(collectionA)
    nav.navigate(document1)
    nav.openRootSection({ name: 'rag-chat' })

    nav.back()
    expect(nav.current).toEqual(document1)

    nav.back()
    expect(nav.current).toEqual(collectionA)

    nav.back()
    expect(nav.current).toEqual({ name: 'collections' })

    nav.back()
    expect(nav.current).toEqual({ name: 'home' })
    expect(nav.canGoBack).toBe(false)
  })

  it('paging through sibling documents (next, next, back, back) unwinds one document at a time', () => {
    const doc1: View = {
      name: 'item',
      collectionId: 'c1',
      collectionName: 'Archivo',
      itemId: 'doc-1',
      itemTitle: 'Documento 1',
    }
    const doc2: View = { ...doc1, itemId: 'doc-2', itemTitle: 'Documento 2' }
    const doc3: View = { ...doc1, itemId: 'doc-3', itemTitle: 'Documento 3' }

    nav.navigate(doc1)
    // The prev/next arrows push a different document (TopBar.svelte
    // navigateToSibling): a different item is a different screen.
    nav.navigate(doc2)
    nav.navigate(doc3)

    nav.back()
    expect(nav.current).toEqual(doc2)

    nav.back()
    expect(nav.current).toEqual(doc1)
  })

  it('paging to a different asset of the same document does not add a Back stop', () => {
    const page1: View = {
      name: 'item',
      collectionId: 'c1',
      collectionName: 'Archivo',
      itemId: 'doc-1',
      itemTitle: 'Documento 1',
      assetId: 'asset-1',
      assetLabel: 'page 1',
    }
    const page2: View = { ...page1, assetId: 'asset-2', assetLabel: 'page 2' }

    nav.navigate({ name: 'collection', id: 'c1', collectionName: 'Archivo' })
    nav.navigate(page1)
    // Same document, only the selected asset changes: ItemView's own effect
    // uses `replace`, never `navigate`, for this.
    nav.replace(page2)

    expect(nav.current).toEqual(page2)

    nav.back()
    expect(nav.current).toEqual({ name: 'collection', id: 'c1', collectionName: 'Archivo' })
  })

  it('a breadcrumb click from a document to its collection pushes: Back returns to the document', () => {
    const item: View = {
      name: 'item',
      collectionId: 'c1',
      collectionName: 'Archivo',
      itemId: 'i1',
      itemTitle: 'Acta',
    }
    const collectionView: View = { name: 'collection', id: 'c1', collectionName: 'Archivo' }

    nav.navigate(collectionView)
    nav.navigate(item)
    // TopBar's navigateToBreadcrumb now pushes the crumb's own view.
    nav.navigate(collectionView)

    expect(nav.current).toEqual(collectionView)

    nav.back()
    expect(nav.current).toEqual(item)
  })

  it('Escritura list -> open a document -> Back returns to the list', () => {
    const list: View = { name: 'writing', documentId: null, documentTitle: null }
    const doc: View = { name: 'writing', documentId: 'w1', documentTitle: 'Manuscrito' }

    nav.navigate(list)
    nav.navigate(doc)

    nav.back()
    expect(nav.current).toEqual(list)
  })

  it('deleting the open writing document replaces it: Back never lands on the deleted one', () => {
    const list: View = { name: 'writing', documentId: null, documentTitle: null }
    const doc: View = { name: 'writing', documentId: 'w1', documentTitle: 'Manuscrito' }

    nav.navigate(list)
    nav.navigate(doc)
    // The document no longer exists once deleted, so there is nowhere to
    // return to but the list: replace, not push.
    nav.replace(list)

    expect(nav.current).toEqual(list)

    // Back never resurrects the deleted document — it unwinds to the list
    // that was already there before it was opened.
    nav.back()
    expect(nav.current).toEqual(list)
    nav.back()
    expect(nav.current).toEqual({ name: 'home' })
  })

  it('deleting the current asset replaces it: Back never lands on the deleted asset', () => {
    const collectionView: View = { name: 'collection', id: 'c1', collectionName: 'Archivo' }
    const withDeletedAsset: View = {
      name: 'item',
      collectionId: 'c1',
      collectionName: 'Archivo',
      itemId: 'i1',
      itemTitle: 'Acta',
      assetId: 'asset-doomed',
      assetLabel: 'page 1',
    }
    const withNextAsset: View = { ...withDeletedAsset, assetId: 'asset-2', assetLabel: 'page 2' }

    nav.navigate(collectionView)
    nav.navigate(withDeletedAsset)
    nav.replace(withNextAsset)

    expect(nav.current).toEqual(withNextAsset)

    nav.back()
    expect(nav.current).toEqual(collectionView)
  })

  it('opening Settings from the batch/sync status indicator pushes: Back returns to the previous screen', () => {
    nav.navigate({ name: 'rag-chat' })
    nav.openRootSection({ name: 'settings' })

    expect(nav.current).toEqual({ name: 'settings' })

    nav.back()
    expect(nav.current).toEqual({ name: 'rag-chat' })
  })

  describe('forget', () => {
    it('removes every matching entry anywhere in history, not only the current one', () => {
      const collectionA: View = { name: 'collection', id: 'a', collectionName: 'A' }
      const docInA: View = {
        name: 'item',
        collectionId: 'a',
        collectionName: 'A',
        itemId: 'doc-1',
        itemTitle: 'Doc 1',
      }
      const collectionB: View = { name: 'collection', id: 'b', collectionName: 'B' }

      nav.navigate(collectionA)
      nav.navigate(docInA)
      nav.navigate(collectionB)

      nav.forget((view) => view.name === 'collection' && view.id === 'a')

      nav.back()
      expect(nav.current).toEqual(docInA)
      nav.back()
      expect(nav.current).toEqual({ name: 'home' })
    })

    it('collapses consecutive duplicates left behind by removal', () => {
      const collectionA: View = { name: 'collection', id: 'a', collectionName: 'A' }
      const docInA: View = {
        name: 'item',
        collectionId: 'a',
        collectionName: 'A',
        itemId: 'doc-1',
        itemTitle: 'Doc 1',
      }

      // home -> A -> doc -> A(again, a distinct push since current was doc)
      nav.navigate(collectionA)
      nav.navigate(docInA)
      nav.navigate(collectionA)

      nav.forget((view) => view.name === 'item' && view.itemId === 'doc-1')

      // The two now-adjacent A entries collapse into one: only one Back stop.
      expect(nav.current).toEqual(collectionA)
      nav.back()
      expect(nav.current).toEqual({ name: 'home' })
      expect(nav.canGoBack).toBe(false)
    })

    it('never leaves history empty: the root home survives even a match-everything predicate', () => {
      nav.navigate({ name: 'collections' })
      nav.navigate({ name: 'settings' })

      nav.forget(() => true)

      expect(nav.current).toEqual({ name: 'home' })
      expect(nav.canGoBack).toBe(false)
    })

    it('lands on the new top of history when the current view is removed', () => {
      const doc1: View = {
        name: 'item',
        collectionId: 'c1',
        collectionName: 'Archivo',
        itemId: 'doc-1',
        itemTitle: 'Documento 1',
      }
      const doc2: View = { ...doc1, itemId: 'doc-2', itemTitle: 'Documento 2' }

      nav.navigate(doc1)
      nav.navigate(doc2)

      nav.forget((view) => view.name === 'item' && view.itemId === 'doc-2')

      expect(nav.current).toEqual(doc1)
      expect(nav.canGoBack).toBe(true)

      nav.back()
      expect(nav.current).toEqual({ name: 'home' })
    })

    it('emits exactly once per prune', () => {
      nav.navigate({ name: 'collection', id: 'a', collectionName: 'A' })
      nav.navigate({ name: 'collection', id: 'b', collectionName: 'B' })

      let emits = 0
      const unsubscribe = nav.subscribe(() => {
        emits++
      })
      emits = 0 // subscribe itself runs once synchronously; only count what follows

      nav.forget((view) => view.name === 'collection' && view.id === 'a')

      expect(emits).toBe(1)
      unsubscribe()
    })

    it('is a no-op (no emit) when nothing matches', () => {
      nav.navigate({ name: 'collection', id: 'a', collectionName: 'A' })

      let emits = 0
      const unsubscribe = nav.subscribe(() => {
        emits++
      })
      emits = 0

      nav.forget((view) => view.name === 'collection' && view.id === 'zzz')

      expect(emits).toBe(0)
      unsubscribe()
    })
  })

  describe('typed forget helpers', () => {
    it('forgetCollection removes the collection view and every one of its documents', () => {
      const collectionA: View = { name: 'collection', id: 'a', collectionName: 'A' }
      const docInA: View = {
        name: 'item',
        collectionId: 'a',
        collectionName: 'A',
        itemId: 'doc-1',
        itemTitle: 'Doc 1',
      }
      const collections: View = { name: 'collections' }

      nav.navigate(collections)
      nav.navigate(collectionA)
      nav.navigate(docInA)
      nav.navigate(collections)

      nav.forgetCollection('a')

      // Back never reaches the deleted collection or its document.
      nav.back()
      expect(nav.current).toEqual({ name: 'home' })
    })

    it('forgetItem removes item entries for that document whatever the asset', () => {
      const page1: View = {
        name: 'item',
        collectionId: 'c1',
        collectionName: 'Archivo',
        itemId: 'doc-1',
        itemTitle: 'Documento 1',
        assetId: 'asset-1',
        assetLabel: 'page 1',
      }
      const page2: View = { ...page1, assetId: 'asset-2', assetLabel: 'page 2' }
      const doc2: View = {
        name: 'item',
        collectionId: 'c1',
        collectionName: 'Archivo',
        itemId: 'doc-2',
        itemTitle: 'Documento 2',
      }

      nav.navigate(page1)
      nav.navigate(page2)
      nav.navigate(doc2)

      nav.forgetItem('doc-1')

      nav.back()
      expect(nav.current).toEqual({ name: 'home' })
    })

    it('forgetAsset removes only entries for that specific page, keeping other pages of the item', () => {
      const page1: View = {
        name: 'item',
        collectionId: 'c1',
        collectionName: 'Archivo',
        itemId: 'doc-1',
        itemTitle: 'Documento 1',
        assetId: 'asset-1',
        assetLabel: 'page 1',
      }
      const page2: View = { ...page1, assetId: 'asset-2', assetLabel: 'page 2' }
      const page3: View = { ...page1, assetId: 'asset-3', assetLabel: 'page 3' }

      nav.navigate(page1)
      nav.navigate(page2)
      nav.navigate(page3)

      nav.forgetAsset('asset-2')

      nav.back()
      expect(nav.current).toEqual(page1)
    })

    it('forgetWriting removes entries for that document: Back skips it', () => {
      const writingX: View = { name: 'writing', documentId: 'w-x', documentTitle: 'X' }
      const writingY: View = { name: 'writing', documentId: 'w-y', documentTitle: 'Y' }

      nav.navigate(writingX)
      nav.navigate(writingY)

      nav.forgetWriting('w-x')

      nav.back()
      expect(nav.current).toEqual({ name: 'home' })
    })

    it('forgetResearch removes entries for that job', () => {
      const jobA: View = { name: 'investigation', jobId: 'job-a', title: 'A' }
      const jobB: View = { name: 'investigation', jobId: 'job-b', title: 'B' }

      nav.navigate(jobA)
      nav.navigate(jobB)

      nav.forgetResearch('job-a')

      nav.back()
      expect(nav.current).toEqual({ name: 'home' })
    })
  })

  it('caps history growth but always keeps the root', () => {
    for (let i = 0; i < 250; i++) {
      nav.navigate({ name: 'investigation', jobId: `job-${i}`, title: `Job ${i}` })
    }

    let historyLength = 0
    const unsubscribe = nav.subscribe((snapshot) => {
      historyLength = snapshot.history.length
    })
    unsubscribe()

    expect(historyLength).toBeLessThanOrEqual(200)
    expect(nav.current).toEqual({ name: 'investigation', jobId: 'job-249', title: 'Job 249' })

    // Popping all the way back still terminates at home: the cap never drops it.
    while (nav.canGoBack) nav.back()
    expect(nav.current).toEqual({ name: 'home' })
  })
})

describe('NavigationStore — Biblioteca', () => {
  let nav: NavigationStore

  beforeEach(() => {
    nav = new NavigationStore()
    locale.set('es')
  })

  it('opens biblioteca as its own breadcrumb root', () => {
    nav.openRootSection({ name: 'biblioteca' })

    expect(nav.current).toEqual({ name: 'biblioteca' })
    expect(nav.breadcrumb).toEqual(['Biblioteca'])
  })

  it('breadcrumbs a bibliography work under Biblioteca and keeps its title', () => {
    nav.navigate({ name: 'biblioteca' })
    nav.navigate({
      name: 'bibliography-work',
      libraryRowId: 'lib-row-1',
      itemId: 'item-1',
      itemKey: 'AAAA1111',
      title: 'El oficio de historiador',
    })

    expect(nav.breadcrumb).toEqual(['Biblioteca', 'El oficio de historiador'])

    nav.back()
    expect(nav.current).toEqual({ name: 'biblioteca' })
  })

  it('pushing the same work view twice is a no-op', () => {
    const work: View = {
      name: 'bibliography-work',
      libraryRowId: 'lib-row-1',
      itemId: 'item-1',
      itemKey: 'AAAA1111',
      title: 'Obra',
    }
    nav.navigate(work)
    nav.navigate(work)

    expect(nav.canGoBack).toBe(true)
    nav.back()
    expect(nav.current).toEqual({ name: 'home' })
  })
})

describe('NavigationStore — Laboratorio', () => {
  it('opens as its own breadcrumb root, whatever its tab', () => {
    locale.set('es')
    const nav = new NavigationStore()

    nav.openRootSection({ name: 'laboratory' })
    expect(nav.breadcrumb).toEqual([t('nav.laboratory')])

    nav.replace({ name: 'laboratory', tab: 'aliases' })
    expect(nav.breadcrumb).toEqual([t('nav.laboratory')])
    nav.back()
    expect(nav.current).toEqual({ name: 'home' })
  })

  it('treats no tab and Lotes as the same screen', () => {
    const nav = new NavigationStore()
    nav.navigate({ name: 'laboratory' })
    nav.navigate({ name: 'laboratory', tab: 'batch' })
    nav.back()
    expect(nav.current).toEqual({ name: 'home' })
  })

  it('keeps Alias and Lotes as two stops for Back', () => {
    const nav = new NavigationStore()
    nav.navigate({ name: 'laboratory', tab: 'aliases' })
    nav.navigate({ name: 'laboratory', tab: 'batch' })
    nav.back()
    expect(nav.current).toEqual({ name: 'laboratory', tab: 'aliases' })
  })

  it('leaves no duplicate stop when a tab click lands on the tab below it', () => {
    const nav = new NavigationStore()
    nav.navigate({ name: 'laboratory' })
    nav.navigate({ name: 'laboratory', tab: 'aliases' })
    nav.replace({ name: 'laboratory', tab: 'batch' })
    expect(nav.current).toEqual({ name: 'laboratory', tab: 'batch' })
    nav.back()
    expect(nav.current).toEqual({ name: 'home' })
  })

  it('leaves no duplicate stop in the reverse case, from Lotes over Alias', () => {
    const nav = new NavigationStore()
    nav.navigate({ name: 'laboratory', tab: 'aliases' })
    nav.navigate({ name: 'laboratory', tab: 'batch' })
    nav.replace({ name: 'laboratory', tab: 'aliases' })
    expect(nav.current).toEqual({ name: 'laboratory', tab: 'aliases' })
    nav.back()
    expect(nav.current).toEqual({ name: 'home' })
  })

  it('still keeps the entry below when another view is replaced by its equal', () => {
    const nav = new NavigationStore()
    nav.navigate({ name: 'research' })
    nav.navigate({ name: 'settings' })
    nav.replace({ name: 'research' })
    nav.back()
    expect(nav.current).toEqual({ name: 'research' })
  })
})

describe('NavigationStore — leave guard', () => {
  let nav: NavigationStore

  beforeEach(() => {
    nav = new NavigationStore()
    locale.set('es')
    nav.navigate({ name: 'settings' } as View)
  })

  it('holds a navigation the guard intercepts and runs it when the guard proceeds', () => {
    let proceed: (() => void) | null = null
    nav.setLeaveGuard((go) => {
      proceed = go
      return true
    })

    nav.navigate({ name: 'rag-chat' } as View)
    expect(nav.current).toEqual({ name: 'settings' })

    nav.setLeaveGuard(null)
    proceed!()
    expect(nav.current).toEqual({ name: 'rag-chat' })
  })

  it('guards back and replace as well', () => {
    nav.setLeaveGuard(() => true)

    nav.back()
    nav.replace({ name: 'home' })
    nav.openRootSection({ name: 'research' } as never)

    expect(nav.current).toEqual({ name: 'settings' })
  })

  it('lets every navigation through when the guard declines or is removed', () => {
    nav.setLeaveGuard(() => false)
    nav.navigate({ name: 'rag-chat' } as View)
    expect(nav.current).toEqual({ name: 'rag-chat' })

    nav.setLeaveGuard(null)
    nav.back()
    expect(nav.current).toEqual({ name: 'settings' })
  })
})

describe('rightPanelOnArrival', () => {
  const item = (extra: Partial<Extract<View, { name: 'item' }>> = {}): View => ({
    name: 'item',
    collectionId: 'c1',
    collectionName: '',
    itemId: 'i1',
    itemTitle: 'Acta',
    ...extra,
  })

  it('opens the Layout tab of the asset the view was opened on', () => {
    expect(rightPanelOnArrival(item({ assetId: 'a1', panel: 'layout' }), 'a1')).toBe('layout')
  })

  it('opens Notes for any other asset, for a view without a panel, and for other views', () => {
    expect(rightPanelOnArrival(item({ assetId: 'a1', panel: 'layout' }), 'a2')).toBe('notes')
    expect(rightPanelOnArrival(item({ assetId: 'a1' }), 'a1')).toBe('notes')
    expect(rightPanelOnArrival({ name: 'home' }, 'a1')).toBe('notes')
  })

  it('keeps the open tab when moving to another page of the same document', () => {
    expect(rightPanelOnArrival(item({ assetId: 'a1' }), 'a2', 'text')).toBe('text')
    expect(rightPanelOnArrival(item({ assetId: 'a1' }), 'a2', 'metadata')).toBe('metadata')
  })

  it('still opens Layout when the view asked for it, over the kept tab', () => {
    expect(rightPanelOnArrival(item({ assetId: 'a2', panel: 'layout' }), 'a2', 'text')).toBe(
      'layout'
    )
  })
})
