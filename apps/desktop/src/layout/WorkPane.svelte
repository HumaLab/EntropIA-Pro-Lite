<script lang="ts">
  import { invoke } from '@tauri-apps/api/core'
  import { remove } from '@tauri-apps/plugin-fs'
  import { workspace } from '$lib/workspace'
  import { setPaneNavigation } from '$lib/pane-context'
  import { loadRouteView, type LazyViewName } from '$lib/route-loader'
  import { getStore } from '$lib/db'
  import { citationsForAsset, type AssetDependency } from '$lib/writing'
  import type { View } from '$lib/navigation'
  import {
    deleteAssetFile,
    deleteImageThumbnail,
    deletePdfThumbnail,
    isOutsideDataDir,
    resolveStoredAssetPath,
  } from '$lib/file-import'
  import { getAssetPathLabel } from '$lib/item-metadata'
  import {
    DOCUMENT_ASSET_DELETED_EVENT,
    DOCUMENT_EXPLORER_COLLECTION_CHANGED_EVENT,
    type DocumentAssetDeletedDetail,
    type DocumentExplorerCollectionChangedDetail,
  } from '$lib/document-explorer'
  import { collapseBreadcrumb } from '$lib/breadcrumb-overflow'
  import { registerPaneRect, unregisterPaneRect } from '$lib/pane-rects'
  import { locale, t } from '$lib/i18n'
  import { ActionIcon, Button, ConfirmDialog, IconButton } from '@entropia/ui'
  import type { Asset, Item } from '@entropia/store'
  import startupMark from '../assets/hlab-mark.png'
  import CollectionsView from '../views/CollectionsView.svelte'
  import HomeView from '../views/HomeView.svelte'

  let { paneId }: { paneId: string } = $props()

  // `paneId` is fixed for this instance's lifetime: AppShell keys each mounted
  // WorkPane by its tab id, so a tab switch remounts it.
  // svelte-ignore state_referenced_locally
  const nav = workspace.navigationFor(paneId)
  // One call per mounted WorkPane instance, at init — AppShell (Task 2.3)
  // keys each instance by its tab id, so a tab switch remounts WorkPane and
  // re-binds the context to the newly active tab.
  // svelte-ignore state_referenced_locally
  setPaneNavigation(nav, paneId)

  // A webview-wide Tauri drop event (`onDragDropEvent`, Task 3.5) needs each
  // mounted pane's own rect to attribute a drop to the pane the pointer was
  // actually over; this is the one place that rect is measured from.
  let rootEl: HTMLElement | undefined = $state()

  $effect(() => {
    if (!rootEl) return
    registerPaneRect(paneId, () => rootEl!.getBoundingClientRect())
    return () => unregisterPaneRect(paneId)
  })

  const currentLocale = locale
  type ItemNavigationView = Extract<View, { name: 'item' }>

  const currentView = $derived($nav.current as View)
  const currentViewName = $derived(($nav.current as { name: string }).name)

  // Deferred edge from Task 1.5 (progress.md ruling): workspace.navigateActive()
  // only guards Writing's single-tab rule when a pane arrives at `writing`
  // THROUGH the workspace. A pane's own NavigationStore can still reach
  // `writing` directly via Back/forward history, bypassing that guard.
  //
  // The owner is read from the workspace's own tracked `writingOwnerId`
  // (controller fix round 1, Task 3.3 review) — NOT "first tab in tab-list
  // order": tab-list order is index-of-creation, so a tab that reaches
  // `writing` via Back into old history after another tab is already
  // legitimately showing it would wrongly outrank that incumbent and cause
  // its live WritingView to unmount. `writingOwnerId` instead tracks who
  // arrived first, chronologically, and never steals from an incumbent.
  const wsSnapshot = $derived($workspace)
  const writingOwnerTabId = $derived(wsSnapshot.writingOwnerId)
  const writingHeldElsewhere = $derived(
    currentViewName === 'writing' && writingOwnerTabId !== null && writingOwnerTabId !== paneId
  )
  // The Navegador is one browser, so one tab: same guard as Writing.
  const navegadorOwnerTabId = $derived(wsSnapshot.navegadorOwnerId)
  const navegadorHeldElsewhere = $derived(
    currentViewName === 'navegador' &&
      navegadorOwnerTabId !== null &&
      navegadorOwnerTabId !== paneId
  )
  const currentItemId = $derived(currentView.name === 'item' ? currentView.itemId : null)
  const currentCollectionId = $derived(
    currentView.name === 'item'
      ? currentView.collectionId
      : currentView.name === 'collection'
        ? currentView.id
        : null
  )

  // ── Routed view (ported from App.svelte) ──
  let routeLoadRevision = $state(0)
  let routeLoad = $state.raw<
    | { status: 'loading' }
    // `name` is the view the module was loaded FOR. Svelte runs template
    // effects before this component's own `$effect`s, so on a navigation the
    // template sees the new `currentViewName` while `routeLoad` still holds
    // the previous view's module; the body only renders a module whose
    // `name` matches the current view, or it would mount the PREVIOUS view,
    // for one flush, with the new view's props (drop-dup fix).
    | { status: 'ready'; name: string; module: Awaited<ReturnType<typeof loadRouteView>> }
    | { status: 'error'; error: unknown }
  >({ status: 'loading' })

  $effect(() => {
    routeLoadRevision
    const name = currentViewName
    // Reset before the eager-view return too: Home and Collections never
    // load a module, so a `ready` module left from before them would still
    // match its name when the pane comes back to that view, mount for one
    // flush, and be remounted by this reset right after.
    //
    // Reset before the writing-elsewhere check below, not only in the
    // fall-through fetch path: otherwise a pane that leaves the notice
    // (the owner releases and this pane inherits ownership, still on
    // `writing`) would render one reactive tick with whatever `routeLoad`
    // was frozen at BEFORE it ever became held — e.g. a different routed
    // view's `{status: 'ready', module}` from before it last reached
    // `writing` — flashed through the generic RouteView branch under the
    // `writing` name, since that stale status still satisfies
    // `routeLoad.status === 'ready'` once `writingHeldElsewhere` flips
    // false and the template chain reaches past it.
    routeLoad = { status: 'loading' }
    if (name === 'collections' || name === 'home') return
    // The writing-elsewhere notice never mounts a routed view, so there is
    // nothing for this pane to lazily load while it's held. Re-tracked
    // automatically: `writingHeldElsewhere` flipping back to false (the
    // owner left, this pane becomes legitimate) re-runs this effect.
    if (name === 'writing' && writingHeldElsewhere) return
    let cancelled = false
    loadRouteView(name as LazyViewName).then(
      (module) => {
        // This pane's own flag — a sibling pane racing the same cached
        // import resolves independently and is never gated by it.
        if (!cancelled) routeLoad = { status: 'ready', name, module }
      },
      (error: unknown) => {
        if (!cancelled) routeLoad = { status: 'error', error }
      }
    )
    return () => {
      cancelled = true
    }
  })

  function retryRouteLoad() {
    routeLoadRevision += 1
  }

  // ── Sibling prev/next (Deviation 1) ──
  let previousItem = $state<Item | null>(null)
  let nextItem = $state<Item | null>(null)
  let siblingRequestId = 0
  let siblingView: ItemNavigationView | null = null

  async function loadSiblingItems() {
    const view = nav.current
    const last = siblingView
    siblingView = view.name === 'item' ? view : null
    // ItemView fills in the page breadcrumb after loading the assets. That
    // does not move the document in the collection's title/id ordering.
    if (
      view.name === 'item' &&
      last &&
      last.collectionId === view.collectionId &&
      last.itemId === view.itemId &&
      last.itemTitle === view.itemTitle &&
      (last.assetId !== view.assetId ||
        last.assetLabel !== view.assetLabel ||
        last.pageNumber !== view.pageNumber)
    ) {
      return
    }

    const requestId = ++siblingRequestId
    previousItem = null
    nextItem = null
    if (view.name !== 'item') return

    const store = getStore()
    const cursor = { title: view.itemTitle, id: view.itemId }
    try {
      const [previous, next] = await Promise.all([
        store.items.findPreviousCardSummary(view.collectionId, cursor),
        store.items.findNextCardSummary(view.collectionId, cursor),
      ])
      if (requestId !== siblingRequestId) return
      previousItem = previous
      nextItem = next
    } catch (error) {
      if (requestId !== siblingRequestId) return
      siblingView = null
      console.error('[WorkPane] Failed to load sibling documents', error)
    }
  }

  function buildItemView(item: Item) {
    const view = nav.current
    if (view.name !== 'item') return null
    return {
      name: 'item' as const,
      collectionId: view.collectionId,
      collectionName: view.collectionName,
      itemId: item.id,
      itemTitle: item.title,
    }
  }

  function navigateToSibling(item: Item | null) {
    const next = item ? buildItemView(item) : null
    if (next) nav.navigate(next)
  }

  $effect(() => {
    $nav.current
    void loadSiblingItems()
  })

  // ── Breadcrumb ──
  // Crumb indexes map onto the layout `breadcrumbForView` produces
  // (navigation.ts): the collections hierarchy keeps its Colecciones ->
  // collection -> document path, while every section is its own root — its
  // first crumb links to that section's root screen, and the last crumb is
  // always the current screen (never a link).
  function getBreadcrumbPath(index: number): [View, ...View[]] | null {
    const view = nav.current
    const collectionsView: View = { name: 'collections' }
    if (index === 0) {
      if (view.name === 'collections' || view.name === 'home') return null
      if (view.name === 'collection' || view.name === 'item') return [collectionsView]
      // A deeper stop inside a section makes its root crumb a link; a
      // single-crumb breadcrumb IS the current screen, so it stays inert.
      if (view.name === 'bibliography-work') return [{ name: 'biblioteca' }]
      if (view.name === 'investigation') return [{ name: 'research' }]
      if (view.name === 'writing' && view.documentTitle) return [{ name: 'writing' }]
      return null
    }
    if (view.name === 'item' && index === 1) {
      return [
        collectionsView,
        { name: 'collection', id: view.collectionId, collectionName: view.collectionName },
      ]
    }
    return null
  }

  function navigateToBreadcrumb(index: number) {
    const path = getBreadcrumbPath(index)
    if (path) nav.navigate(path[path.length - 1]!)
  }

  const breadcrumbEntries = $derived(collapseBreadcrumb($nav.breadcrumb, 4))

  // ── Asset delete ──
  let showDeleteAssetConfirm = $state(false)
  let deletingAsset = $state(false)
  let deleteAssetError = $state<string | null>(null)
  let deleteAssetCitations = $state<AssetDependency[]>([])
  let pendingDeleteAssetView = $state<ItemNavigationView | null>(null)
  const deleteAssetAria = $derived(
    $currentLocale ? t('topbar.deleteAssetAria') : 'Eliminar página activa'
  )

  function leafAssetsOf(assets: Asset[]) {
    const parentIds = new Set(
      assets.filter((asset) => asset.parentAssetId).map((asset) => asset.parentAssetId as string)
    )
    return assets.filter((asset) => !parentIds.has(asset.id))
  }

  function openDeleteAssetConfirm() {
    if (nav.current.name !== 'item' || !nav.current.assetId || !nav.current.assetLabel) return
    pendingDeleteAssetView = { ...nav.current }
    deleteAssetError = null
    deleteAssetCitations = []
    showDeleteAssetConfirm = true
    const assetId = nav.current.assetId
    void citationsForAsset(assetId).then((found) => {
      if (pendingDeleteAssetView?.assetId === assetId) deleteAssetCitations = found
    })
  }

  function closeDeleteAssetConfirm() {
    if (deletingAsset) return
    showDeleteAssetConfirm = false
    deleteAssetError = null
    deleteAssetCitations = []
    pendingDeleteAssetView = null
  }

  async function cleanupDeletedAssetFile(asset: Asset) {
    try {
      if (asset.type === 'image') {
        await invoke('delete_asset_files', { assetPath: asset.path })
        await deleteImageThumbnail(asset.id)
        return
      }
      await deleteAssetFile(asset.path)
      if (asset.type === 'pdf') {
        await deletePdfThumbnail(asset.id)
        if (!asset.parentAssetId && !isOutsideDataDir(asset.path)) {
          await remove(resolveStoredAssetPath(asset.path).replace(/\.pdf$/i, '.pages'), {
            recursive: true,
          })
        }
      }
    } catch (error) {
      console.warn('[WorkPane] Asset file cleanup warning:', error)
    }
  }

  async function handleDeleteAssetConfirm() {
    const view = pendingDeleteAssetView
    if (!view?.assetId) return

    deletingAsset = true
    deleteAssetError = null
    const store = getStore()
    const assetId = view.assetId
    let deletedIndex = 0

    try {
      const before = leafAssetsOf(await store.assets.findByItem(view.itemId))
      deletedIndex = Math.max(
        0,
        before.findIndex((asset: Asset) => asset.id === assetId)
      )
    } catch (error) {
      console.warn('[WorkPane] Failed to load assets before deletion:', error)
    }

    let deletedAsset: Asset
    try {
      deletedAsset = await store.assets.deleteWithCascade(assetId)
    } catch (error) {
      const message = error instanceof Error ? error.message : String(error)
      deleteAssetError = t('collection.error.deleteAsset', { message })
      deletingAsset = false
      return
    }

    let remainingAssets: Asset[] = []
    try {
      remainingAssets = leafAssetsOf(await store.assets.findByItem(view.itemId))
    } catch (error) {
      console.warn('[WorkPane] Failed to load assets after deletion:', error)
    }

    await cleanupDeletedAssetFile(deletedAsset)

    window.dispatchEvent(
      new CustomEvent<DocumentAssetDeletedDetail>(DOCUMENT_ASSET_DELETED_EVENT, {
        detail: { itemId: view.itemId, assetId },
      })
    )
    window.dispatchEvent(
      new CustomEvent<DocumentExplorerCollectionChangedDetail>(
        DOCUMENT_EXPLORER_COLLECTION_CHANGED_EVENT,
        { detail: { collectionId: view.collectionId, itemId: view.itemId } }
      )
    )

    const nextAsset = remainingAssets[Math.min(deletedIndex, remainingAssets.length - 1)] ?? null
    if (nextAsset) {
      const nextView = { ...view }
      delete nextView.citationRange
      delete nextView.citationSeconds
      nav.replace({
        ...nextView,
        assetId: nextAsset.id,
        assetLabel: getAssetPathLabel(nextAsset.path),
      })
    } else {
      nav.replace({
        name: 'collection',
        id: view.collectionId,
        collectionName: view.collectionName,
      })
    }

    // Cross-tab pruning finally happens for real here (Deviation 4 resolved):
    // any other tab still pointing at this asset is pruned too.
    workspace.forgetAsset(assetId)

    deletingAsset = false
    showDeleteAssetConfirm = false
    pendingDeleteAssetView = null
  }
</script>

<div class="work-pane" bind:this={rootEl}>
  <div class="location-strip" data-pane-id={paneId}>
    {#if $nav.canGoBack}
      <Button variant="ghost" size="sm" onclick={() => nav.back()}>
        {$currentLocale && t('topbar.back')}
      </Button>
    {/if}
    <nav class="breadcrumb" aria-label={$currentLocale && t('topbar.breadcrumb')}>
      {#each breadcrumbEntries as crumb, i (i)}
        {#if i > 0}<span class="sep">/</span>{/if}
        {#if crumb.collapsed}
          <span class="crumb crumb--ellipsis">{crumb.label}</span>
        {:else if getBreadcrumbPath(crumb.index)}
          <button
            type="button"
            class="crumb crumb--link"
            onclick={() => navigateToBreadcrumb(crumb.index)}
          >
            {crumb.label}
          </button>
        {:else}
          <span class="crumb crumb--current" aria-current="page">{crumb.label}</span>
        {/if}
      {/each}
    </nav>
    {#if currentView.name === 'item'}
      <span class="crumb-nav">
        <IconButton
          size="sm"
          variant="ghost"
          label={t('topbar.previousDocument')}
          disabled={!previousItem}
          onclick={() => navigateToSibling(previousItem)}
        >
          <ActionIcon name="chevron-left" size={16} />
        </IconButton>
        <IconButton
          size="sm"
          variant="ghost"
          label={t('topbar.nextDocument')}
          disabled={!nextItem}
          onclick={() => navigateToSibling(nextItem)}
        >
          <ActionIcon name="chevron-right" size={16} />
        </IconButton>
      </span>
    {/if}
    {#if currentView.name === 'item' && currentView.assetId && currentView.assetLabel}
      <span class="location-strip__delete">
        <IconButton
          size="sm"
          variant="ghost"
          label={deleteAssetAria}
          disabled={deletingAsset}
          onclick={openDeleteAssetConfirm}
        >
          <ActionIcon name="delete" size={16} />
        </IconButton>
      </span>
    {/if}
  </div>

  <div class="work-pane__body">
    {#if currentViewName === 'collections'}
      <CollectionsView />
    {:else if currentViewName === 'home'}
      <HomeView />
    {:else if writingHeldElsewhere}
      <div class="writing-elsewhere" role="status" aria-live="polite">
        <p>{t('workpane.writingElsewhereNotice')}</p>
        <Button
          variant="secondary"
          size="sm"
          onclick={() => workspace.activateTab(writingOwnerTabId!)}
        >
          {t('workpane.writingElsewhereAction')}
        </Button>
      </div>
    {:else if navegadorHeldElsewhere}
      <div class="writing-elsewhere" role="status" aria-live="polite">
        <p>{t('workpane.navegadorElsewhereNotice')}</p>
        <Button
          variant="secondary"
          size="sm"
          onclick={() => workspace.activateTab(navegadorOwnerTabId!)}
        >
          {t('workpane.writingElsewhereAction')}
        </Button>
      </div>
    {:else if routeLoad.status === 'loading' || (routeLoad.status === 'ready' && routeLoad.name !== currentViewName)}
      <div class="route-state">
        <section class="startup-card startup-card--compact" role="status" aria-live="polite">
          <img class="startup-mark" src={startupMark} alt="" />
          <p>{t('app.initializing')}</p>
        </section>
      </div>
    {:else if routeLoad.status === 'ready'}
      {const RouteView = $derived(routeLoad.module.default)}
      {#if currentViewName === 'collection'}
        <RouteView collectionId={currentCollectionId!} />
      {:else if currentViewName === 'item'}
        <RouteView itemId={currentItemId!} collectionId={currentCollectionId!} />
      {:else if currentViewName === 'investigation'}
        <RouteView
          jobId={(currentView as Extract<View, { name: 'investigation' }>).jobId}
          title={(currentView as Extract<View, { name: 'investigation' }>).title}
        />
      {:else if currentViewName === 'bibliography-work'}
        <RouteView
          itemId={(currentView as Extract<View, { name: 'bibliography-work' }>).itemId}
          itemKey={(currentView as Extract<View, { name: 'bibliography-work' }>).itemKey}
          libraryRowId={(currentView as Extract<View, { name: 'bibliography-work' }>).libraryRowId}
          title={(currentView as Extract<View, { name: 'bibliography-work' }>).title}
        />
      {:else if currentViewName === 'laboratory'}
        <RouteView tab={(currentView as Extract<View, { name: 'laboratory' }>).tab} />
      {:else}
        <RouteView />
      {/if}
    {:else}
      {const routeError = $derived(routeLoad.error)}
      <div class="route-state">
        <section class="startup-card startup-card--error" role="alert" aria-live="assertive">
          <div class="startup-copy">
            <h2>{t('app.initError')}</h2>
            <p>{routeError instanceof Error ? routeError.message : t('app.initError')}</p>
          </div>
          <button type="button" class="startup-action" onclick={retryRouteLoad}>
            {t('app.retryInit')}
          </button>
        </section>
      </div>
    {/if}
  </div>
</div>

{#if showDeleteAssetConfirm && pendingDeleteAssetView}
  <ConfirmDialog
    title={t('collection.deleteAssetTitle')}
    titleId="workpane-{paneId}-delete-asset-title"
    message={t('collection.deleteAssetMessage', { name: pendingDeleteAssetView.assetLabel ?? '' }) +
      (deleteAssetCitations.length > 0
        ? ' ' +
          t('collection.deleteAssetCited', {
            count: deleteAssetCitations.length,
            documents: deleteAssetCitations.map((d) => d.document_title).join(', '),
          })
        : '')}
    error={deleteAssetError}
    cancelLabel={t('collections.cancel')}
    confirmLabel={t('collections.deleteConfirm')}
    confirmAriaLabel={t('collection.deleteAssetAria')}
    variant="destructive"
    confirming={deletingAsset}
    cancelDisabled={deletingAsset}
    oncancel={closeDeleteAssetConfirm}
    onconfirm={handleDeleteAssetConfirm}
  />
{/if}

<style>
  /* Ports TopBar.svelte's breadcrumb/crumb/crumb-nav rule set (original
     lines 968-1055) renamed to this component's own class names below, plus
     App.svelte's route-state/startup-card rules (original lines 224-267)
     verbatim under the same class names — both carried over unchanged, only
     the selectors' file moved. New rules specific to this component: */
  .work-pane {
    display: flex;
    flex-direction: column;
    /* The side-by-side pane floor (MIN_PANE_PX) lives on `.content__pane` (AppShell)
       instead: that outer box is what SplitDivider/clampSplitRatio actually
       clamp, and it now carries its own inline padding, so a *second*,
       independent pane floor here would refuse to shrink below the floor of
       CONTENT width and overflow its own (padded) parent by the padding
       amount the moment the divider reached that clamp (split inner-spacing
       fix). Below that width this pane's own views reflow via the `pane`
       container query instead of overflowing. */
    min-width: 0;
    min-height: 0;
    flex: 1;
    /* Establishes the `pane` container so views can size their columns off
       this pane's own rendered width instead of the viewport — a split pane
       and the single-pane view are the same width the app window is, but a
       split pane rarely is (columns-adapt-to-pane-width fix). */
    container-type: inline-size;
    container-name: pane;
  }

  .location-strip {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    padding: var(--space-1) var(--space-3);
    border-bottom: 1px solid var(--border-subtle);
  }

  .work-pane__body {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    /* Explicit, not the CSS-spec default: pairing a set `overflow-y` with an
       unset `overflow-x` computes the unset axis to `auto` too, so this box
       would otherwise pick up its own independent horizontal scrollbar the
       moment any view's content refused to shrink below its own width
       (final visual check, split view — see HomeView.layout.test.ts). A
       narrowed pane must reflow its views, never scroll or clip against the
       pane's edge. */
    overflow-x: hidden;
    /* The pane's horizontal inset used to live only on AppShell's
       `.content__pane` (an ancestor outside this scrolling box), so a
       vertical scrollbar — rendered inside THIS box's own edge — sat flush
       against the content with no breathing room, while the ancestor's
       inset landed past the scrollbar instead of before it (visual round 3:
       cards touched the scrollbar on the right while the left margin
       stayed intact). Cancel the ancestor's padding here and reapply the
       same amount as this box's own padding instead: a scrollbar (when
       shown) now renders past this padding, level with the content on the
       left — and with no scrollbar, the cancel + reapply nets to the exact
       same width as before, so the single-pane look is unchanged. */
    margin-inline: calc(-1 * var(--space-5));
    padding-inline: var(--space-5);
  }

  .writing-elsewhere {
    display: grid;
    place-items: center;
    gap: var(--space-3);
    min-height: 100%;
    padding-block: var(--space-5);
    text-align: center;
    color: var(--color-text-secondary);
  }

  .breadcrumb {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    /* Grows to fill the space between Back and the prev/next/delete
       controls, so those controls stay pinned to the strip's right edge
       instead of trailing the breadcrumb's own (file-title-dependent)
       width; overflow truncates via `.crumb`'s ellipsis instead. */
    flex: 1 1 auto;
    min-width: 0;
    overflow: hidden;
    white-space: nowrap;
  }

  .crumb {
    min-width: 0;
    color: var(--color-text-secondary);
    font-size: var(--font-size-xs);
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .crumb--link {
    appearance: none;
    min-width: 0;
    padding: 0;
    border: 0;
    background: transparent;
    font: inherit;
    text-align: left;
    cursor: pointer;
  }

  .crumb--link:hover {
    color: var(--color-text-primary);
    text-decoration: underline;
    text-underline-offset: 3px;
  }

  .crumb--link:focus-visible {
    outline: none;
    border-radius: var(--radius-sm);
    box-shadow: var(--focus-ring);
  }

  .crumb--current {
    color: var(--color-text-primary);
    font-weight: var(--font-weight-medium);
  }

  .crumb--ellipsis {
    color: var(--color-text-muted);
  }

  .sep {
    color: var(--color-text-muted);
  }

  .crumb-nav {
    display: inline-flex;
    align-items: center;
    gap: var(--space-1);
    flex-shrink: 0;
    color: var(--color-text-muted);
  }

  .location-strip__delete {
    display: inline-flex;
    flex-shrink: 0;
  }

  .route-state {
    display: grid;
    place-items: center;
    min-height: 100%;
    padding-block: var(--space-5);
  }

  .startup-card {
    display: grid;
    grid-template-columns: auto minmax(0, 1fr);
    align-items: center;
    gap: var(--space-4);
    width: min(100%, 440px);
    padding: var(--space-5);
    border: 1px solid var(--color-hairline);
    border-radius: var(--radius-surface);
    background: color-mix(in srgb, var(--color-surface-glass) 88%, transparent);
    box-shadow: var(--shadow-surface);
  }

  .startup-card--compact {
    width: auto;
    max-width: 100%;
    gap: var(--space-3);
    padding: var(--space-3) var(--space-4);
    grid-template-columns: auto auto;
  }

  .startup-card--compact .startup-mark {
    width: 20px;
    height: 20px;
  }

  .startup-card--compact p {
    color: var(--color-text-secondary);
  }

  .startup-card--error {
    border-color: color-mix(in srgb, var(--color-danger) 32%, var(--color-hairline));
  }

  .startup-mark {
    display: block;
    width: 44px;
    height: 44px;
    object-fit: contain;
  }

  .startup-copy {
    display: grid;
    gap: var(--space-1);
  }

  .startup-action {
    grid-column: 2;
    justify-self: start;
    min-height: var(--control-height-md);
    padding: 0 var(--space-3);
    border: 1px solid color-mix(in srgb, var(--color-accent) 22%, var(--color-hairline));
    border-radius: var(--radius-control);
    background: color-mix(in srgb, var(--color-accent) 14%, var(--color-surface-glass));
    color: var(--color-text-primary);
    cursor: pointer;
    transition:
      background-color var(--transition-smooth),
      border-color var(--transition-smooth);
  }

  .startup-action:hover {
    border-color: color-mix(in srgb, var(--color-accent) 40%, var(--color-hairline));
    background: color-mix(in srgb, var(--color-accent) 20%, var(--color-surface-glass));
  }

  .startup-action:focus-visible {
    outline: none;
    box-shadow: var(--focus-ring);
  }
</style>
