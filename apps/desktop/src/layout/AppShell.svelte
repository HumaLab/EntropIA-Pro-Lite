<script lang="ts">
  import { fromAction } from 'svelte/attachments'
  import { onMount, onDestroy } from 'svelte'
  import { openExternalUrl, openExternalUrlFromClick } from '$lib/external-links'
  import { MICROSOFT_STORE_PRODUCT_URI } from '$lib/store-updates'
  import { locale, t } from '$lib/i18n'
  import { workspace } from '$lib/workspace'
  import { requestCreateCollection } from '$lib/document-explorer'
  import {
    getCachedDepsStatuses,
    checkAllDeps,
    getUvStatus,
    installAllDeps,
    onDepsComplete,
    onDepsProgress,
    CRITICAL_DEPS,
    DEP_DISPLAY_NAMES,
    setCriticalMissing,
    type DepCheckResult,
    type UvStatusResult,
  } from '$lib/deps'
  import {
    getRuntimeStatus,
    onRuntimeStatus,
    onRuntimeProgress,
    repairRuntime,
    startRuntimeBootstrap,
    cancelRuntimeDownload,
    formatBootstrapSize,
    runtimeBlocksCurrentUse,
    shouldShowRuntimeRepairAction,
    type RuntimeOperation,
    type RuntimeStatus,
  } from '$lib/runtime'
  import { LOCAL_ML } from '$lib/capabilities'
  import { installNavegadorLifecycle } from '$lib/navegador-lifecycle'
  import { installHelpNavegador } from '$lib/help-navegador'
  import { installHelpUiOpen } from '$lib/help-ui-open'
  import { APP_VERSION, GITHUB_REPO_URL, PRODUCT_NAME, PRODUCT_NAME_BADGE } from '$lib/product'
  import { watchSplitFit } from '$lib/resize-split-fit'
  import { clampSplitRatio } from '$lib/split-ratio'
  import {
    tooltip,
    TooltipLayer,
    ActionIcon,
    Button,
    IconButton,
    SearchBar,
    StatusBadge,
  } from '@entropia/ui'
  import DocumentExplorer from './DocumentExplorer.svelte'
  import TopBar from './TopBar.svelte'
  import CommandPalette from './CommandPalette.svelte'
  import EntropicConstellation from './EntropicConstellation.svelte'
  import SyncStatusIndicator from './SyncStatusIndicator.svelte'
  import BatchStatusIndicator from './BatchStatusIndicator.svelte'
  import SocialImportIndicator from './SocialImportIndicator.svelte'
  import WebSendingIndicator from './WebSendingIndicator.svelte'
  import NotificationBell from './NotificationBell.svelte'
  import WebPeek from './WebPeek.svelte'
  import { webPeek } from '$lib/web-peek'
  import HelpBubble from '../components/HelpBubble.svelte'
  import WorkPane from './WorkPane.svelte'
  import ImportSourcesFlow from '../views/ImportSourcesFlow.svelte'
  import SplitDivider from './SplitDivider.svelte'
  import { startInflightEventTracking } from '../lib/inflight.svelte'

  const HLAB_URL = 'https://hlab.com.ar/'

  let {
    storeUpdateAvailable = false,
    onDismissStoreUpdate,
  }: {
    storeUpdateAvailable?: boolean
    onDismissStoreUpdate?: () => void
  } = $props()
  const currentLocale = locale
  // The active tab can change (TabStrip, Task 2.1), so chrome that used to
  // read a single frozen `workspace.activeNavigation` capture must instead
  // re-derive which tab is active from the subscribed workspace snapshot on
  // every emit, then re-subscribe (via the `$`-prefixed store read below) to
  // whichever NavigationStore that tab currently owns — plain `.current`
  // reads on a `$derived`-held NavigationStore reference would freeze: the
  // derived only recomputes when the active tab *id* changes, not when that
  // tab's own history changes, so `$activeNav` (not `activeNav`) is what
  // keeps this reactive to in-tab navigation too.
  const wsSnapshot = $derived($workspace)
  const activeNav = $derived(workspace.navigationFor(wsSnapshot.activeTabId))
  // Whether the split group applies to the active tab — i.e. the pairing is
  // "shown" (spec, Split view) — regardless of whether the split area is
  // currently wide enough to actually render both of its panes side by
  // side. This is the group truth; `showBothPanes` below is the render
  // truth (user rule, 2026-09-25: below the width threshold there is no
  // split view at all, but the group itself is never dissolved).
  const groupActive = $derived(
    wsSnapshot.split !== null &&
      (wsSnapshot.activeTabId === wsSnapshot.split.leftId ||
        wsSnapshot.activeTabId === wsSnapshot.split.rightId)
  )
  // Whether the split container can currently fit two 640px panes side by
  // side plus the divider (`fitsSideBySide`, split-ratio.ts) — driven live
  // by `watchSplitFit` below; fitting is the correct default until the
  // first ResizeObserver callback fires (or forever, if ResizeObserver is
  // unavailable there).
  let splitFits = $state(true)
  let splitContainerEl: HTMLElement | undefined = $state()
  // Raw pixel width of the split container, kept live via Svelte's own
  // `bind:clientWidth` (not `watchSplitFit`, which only reports the
  // fits/doesn't-fit transition) so the render-time ratio below can be
  // clamped to the CURRENT size rather than the size the ratio was last
  // dragged/stored at. happy-dom has no real layout, so it stays 0 in
  // tests; the real proof is a human's narrow-window check.
  let splitWidth = $state(0)

  $effect(() => {
    if (!splitContainerEl) return
    return watchSplitFit(splitContainerEl, (fits) => {
      splitFits = fits
    })
  })

  // Both panes are actually rendered side by side only when the group is
  // active AND the area is wide enough — otherwise the active tab's pane
  // alone fills the width (no divider, no dissolving the group: widening the
  // window brings both panes back at the same stored ratio, spec/user rule).
  const showBothPanes = $derived(groupActive && splitFits)
  // Recomputed from the subscribed `wsSnapshot`, not from a bare
  // `workspace.visiblePaneIds` getter call: the getter reads plain class
  // fields with no rune/store involved, so a `$derived` that called it
  // directly would capture only its value at mount and never update again
  // (the same freeze pitfall as reading a NavigationStore without `$`,
  // carried forward from Task 1.4/2.3's rulings).
  const visiblePaneIds: readonly [string, string] | readonly [string] = $derived(
    showBothPanes
      ? ([wsSnapshot.split!.leftId, wsSnapshot.split!.rightId] as const)
      : ([wsSnapshot.activeTabId] as const)
  )

  // Clamped to the container's current width so a ratio stored on a wide
  // window never squeezes a pane below 640px on a narrower one — the stored
  // ratio itself is never rewritten just because the window shrank (Task
  // 3.4 ruling, carried forward).
  const clampedSplitRatio = $derived(clampSplitRatio(wsSnapshot.split?.ratio ?? 0.5, splitWidth))
  // The left pane takes the ratio as its basis, the right pane fills the
  // rest. A lone pane keeps the stylesheet's plain `flex: 1 1 0`.
  function paneFlexBasis(index: number): string | undefined {
    if (!showBothPanes || index !== 0) return undefined
    return `${clampedSplitRatio * 100}%`
  }
  function paneFlexGrow(index: number): number | undefined {
    if (!showBothPanes) return undefined
    return index === 0 ? 0 : 1
  }
  const activeLocale = $derived($currentLocale)
  const sidebarLabels = $derived.by(() => {
    $currentLocale
    return {
      aria: t('appshell.sidebarAria'),
      collapse: t('appshell.sidebarCollapse'),
      expand: t('appshell.sidebarExpand'),
      newCollection: t('appshell.sidebarNewCollection'),
      import: t('appshell.sidebarImport'),
      filter: t('appshell.sidebarFilterCollections'),
      filterPlaceholder: t('appshell.sidebarFilterCollectionsPlaceholder'),
      filterClear: t('collections.searchClear'),
      drawer: t('appshell.explorerDrawerAria'),
      closeDrawer: t('appshell.explorerDrawerClose'),
    }
  })
  // The explorer belongs to the Collections hierarchy only. The tree is the
  // collection list, so it stands on its own on the Collections root too — with
  // no collection open, no row is marked active. The root sections reachable
  // from that breadcrumb (database, chat, settings) are not part of it.
  const showExplorer = $derived(
    $activeNav.current.name === 'collections' ||
      $activeNav.current.name === 'collection' ||
      $activeNav.current.name === 'item'
  )

  // ── Ribbon sidebar state ──
  let sidebarOpen = $state(true)
  let searchExpanded = $state(false)
  /** The sidebar's import action: the same flow Home and Collections open. */
  let showImport = $state(false)
  let searchFilter = $state('')
  let searchInputEl: HTMLInputElement | undefined = $state()

  // ── Explorer drawer (split view) ──
  // Split view keeps ONE explorer and never docks it: a docked column would
  // squeeze both panes. It starts closed, and opening it draws a drawer over
  // the ACTIVE pane's left edge, so neither pane reflows. `sidebarOpen` above
  // is the single-pane state only; split view never writes it, so turning
  // split off brings the docked sidebar back exactly as it was.
  const DRAWER_ID = 'explorer-drawer'
  const activePaneId = $derived(wsSnapshot.activeTabId)
  let drawerOpen = $state(false)
  let drawerEl: HTMLElement | undefined = $state()
  let drawerReturnFocus: HTMLElement | null = null
  // Split-view drawer semantics only make sense while a second pane is
  // actually visible to draw the drawer over — collapsed to one pane (group
  // active but too narrow to fit both), the explorer falls back to ordinary
  // single-pane behaviour: a docked sidebar with its own `sidebarOpen`
  // preference (design decision, 2026-09-25).
  const dockedOpen = $derived(!showBothPanes && sidebarOpen)
  const explorerExpanded = $derived(showBothPanes ? drawerOpen : sidebarOpen)

  // Turning split on or off (including collapsing/expanding at the width
  // threshold), activating the other pane, or leaving the Collections
  // hierarchy closes the drawer instead of moving it: reopening shows it in
  // whichever pane is active then. Each of these is a primitive derived, so
  // in-pane navigation (a new snapshot, same values) keeps it open.
  $effect(() => {
    void showBothPanes
    void activePaneId
    void showExplorer
    drawerOpen = false
  })

  function openDrawer() {
    if (!showExplorer) return
    drawerReturnFocus =
      document.activeElement instanceof HTMLElement ? document.activeElement : null
    drawerOpen = true
  }

  // Focus goes back only when the user closed the drawer on purpose (toggle,
  // close button, Escape). A click in the pane content already put focus
  // where the user wanted it, so it is left there.
  function closeDrawer(restoreFocus: boolean) {
    drawerOpen = false
    if (!restoreFocus) return
    const target =
      drawerReturnFocus?.isConnected && drawerReturnFocus !== document.body
        ? drawerReturnFocus
        : document.querySelector<HTMLElement>('[data-explorer-toggle]')
    drawerReturnFocus = null
    target?.focus()
  }

  // Moves focus into the drawer as it opens and closes it on Escape. A key
  // already handled below it (the filter input clearing itself) is marked,
  // so one Escape never does both.
  function drawerBehaviour(node: HTMLElement) {
    const handleKeydown = (event: KeyboardEvent) => {
      if (event.key !== 'Escape' || event.defaultPrevented) return
      event.preventDefault()
      closeDrawer(true)
    }
    node.addEventListener('keydown', handleKeydown)
    const first = node.querySelector<HTMLElement>(
      'button:not(:disabled), input, [href], [tabindex]:not([tabindex="-1"])'
    )
    ;(first ?? node).focus()
    return () => node.removeEventListener('keydown', handleKeydown)
  }

  function handlePanePointerDown(paneId: string, event: PointerEvent) {
    if (drawerOpen && !(event.target instanceof Node && drawerEl?.contains(event.target))) {
      closeDrawer(false)
    }
    workspace.activateTab(paneId)
  }

  function toggleSidebar() {
    if (showBothPanes) {
      if (drawerOpen) closeDrawer(true)
      else openDrawer()
      return
    }
    sidebarOpen = !sidebarOpen
  }

  function expandSearch() {
    searchExpanded = true
    setTimeout(() => searchInputEl?.focus(), 0)
  }

  function collapseSearch() {
    if (!searchFilter) {
      searchExpanded = false
    }
  }

  // Sync sidebar filter to CollectionsView via custom event
  $effect(() => {
    window.dispatchEvent(new CustomEvent('entropia:filter-collections', { detail: searchFilter }))
  })

  function handleCreateCollection() {
    requestCreateCollection($activeNav.current.name === 'collections')
  }

  function isEditableTarget(target: EventTarget | null): boolean {
    if (!(target instanceof Element)) return false

    const tagName = target.tagName.toLowerCase()
    return (
      tagName === 'input' ||
      tagName === 'textarea' ||
      tagName === 'select' ||
      target.closest('[contenteditable="true"]') !== null
    )
  }

  function handleKeydown(e: KeyboardEvent) {
    if ((e.ctrlKey || e.metaKey) && e.key === 'b') {
      // Editors use Ctrl+B for bold (e.g. the TipTap note editor); leave it to them.
      if (e.defaultPrevented || isEditableTarget(e.target)) return
      e.preventDefault()
      toggleSidebar()
    }
  }

  // ── Microsoft Store update notice ──
  let storeOpenFailed = $state(false)

  // Opening the listing neither installs nor dismisses anything. rundll32 only
  // reports a failure to launch, so there is no success to announce.
  async function openStoreListing() {
    storeOpenFailed = false
    try {
      await openExternalUrl(MICROSOFT_STORE_PRODUCT_URI)
    } catch (e) {
      console.error('[AppShell] Opening Microsoft Store failed:', e)
      storeOpenFailed = true
    }
  }

  // The close button leaves with the notice; focus goes to the content area
  // instead of being dropped on the document. The area is focusable only for
  // that hand-off, so clicking the content never focuses it.
  function dismissStoreUpdate(event: MouseEvent) {
    const content = (event.currentTarget as HTMLElement).closest('main')
    onDismissStoreUpdate?.()
    if (!content) return
    content.tabIndex = -1
    content.addEventListener('blur', () => content.removeAttribute('tabindex'), { once: true })
    content.focus({ preventScroll: true })
  }

  // ── Deps banner (Pro-only local subsystem) ──
  let depsResults = $state<DepCheckResult[]>([])
  let runtimeStatus = $state<RuntimeStatus | null>(null)
  let uvStatus = $state<UvStatusResult | null>(null)
  // Latest bootstrap transfer snapshot from `runtime://progress` events.
  // The status snapshot's `activeOperation` is the fallback (it is what
  // paints first when T4 auto-started the download before mount).
  let runtimeProgress = $state<RuntimeOperation | null>(null)
  let bootstrapBusy = $state(false)
  let depsInstallBusy = $state(false)

  const hasCriticalMissing = $derived(
    depsResults.some(
      (d) =>
        CRITICAL_DEPS.includes(d.id) && (d.status.type === 'missing' || d.status.type === 'failed')
    )
  )
  const criticalDepsStatusKnown = $derived(
    CRITICAL_DEPS.every((id) => depsResults.some((dep) => dep.id === id))
  )
  const allCriticalDepsInstalled = $derived(
    criticalDepsStatusKnown &&
      CRITICAL_DEPS.every((id) =>
        depsResults.some((dep) => dep.id === id && dep.status.type === 'installed')
      )
  )
  // The backend installs the AI dependencies on its own once the runtime is
  // ready; `deps://progress` says which one is running right now.
  const installingDep = $derived(depsResults.find((dep) => dep.status.type === 'installing'))
  // Retrying only makes sense once the runtime (and its offline wheelhouse)
  // is ready; before that the runtime banner owns the retry.
  const showDepsInstallRetry = $derived(runtimeStatus?.state === 'healthy')
  const runtimeBlocksActiveCapabilities = $derived(
    runtimeStatus?.state === 'fixture' && uvStatus?.dev_fallback_available
      ? false
      : runtimeBlocksCurrentUse(
          runtimeStatus,
          criticalDepsStatusKnown && allCriticalDepsInstalled,
          uvStatus?.dev_fallback_available === true
        )
  )
  const blockedRuntimeCapabilities = $derived(
    runtimeBlocksActiveCapabilities ? (runtimeStatus?.blockedCapabilities ?? []).join(', ') : ''
  )
  // The transfer the banner reports on: live progress events win, the
  // status snapshot covers the auto-started download on first paint.
  const bootstrapOperation = $derived(runtimeProgress ?? runtimeStatus?.activeOperation ?? null)
  // The banner also renders on live-transfer evidence alone: if the
  // first-paint status snapshot never arrived (slow/blocking catalog
  // fetch), `runtime://progress` events still describe the real download.
  const hasLiveBootstrapProgress = $derived(
    runtimeProgress?.kind === 'bootstrap' && runtimeProgress?.stage === 'downloading'
  )
  const showRuntimeBanner = $derived(runtimeBlocksActiveCapabilities || hasLiveBootstrapProgress)
  // Neutral fallback while downloading without a snapshot — consistent
  // with the backend's own downloading summary copy.
  /** While the runtime is being fetched, the banner names the step under way. */
  const BOOTSTRAP_STAGE_SUMMARY: Partial<Record<string, string>> = {
    downloading: 'Descargando el runtime de IA',
    verifying: 'Verificando el runtime de IA descargado',
    hydrating: 'Extrayendo el runtime de IA',
    activating: 'Activando el runtime de IA',
  }
  const bootstrapStageSummary = $derived(
    bootstrapOperation?.stage ? BOOTSTRAP_STAGE_SUMMARY[bootstrapOperation.stage] : undefined
  )
  const bannerSummary = $derived(
    bootstrapStageSummary ??
      runtimeStatus?.summary ??
      (hasLiveBootstrapProgress ? 'Descargando el runtime de IA' : '')
  )
  const bannerGuidance = $derived(
    bootstrapStageSummary
      ? 'OCR, NLP y transcripción se habilitan solos cuando termine.'
      : runtimeStatus?.guidance?.[0]
  )
  const isBootstrapDownloading = $derived(
    bootstrapOperation?.stage === 'downloading' || runtimeStatus?.state === 'downloading'
  )
  // Failed/offline (`blocked` + retryable) and eligible-but-pending
  // fixture banners offer a retry — this is the action users stuck on the
  // fixture banner without a button were missing.
  const showBootstrapRetry = $derived(
    !isBootstrapDownloading &&
      runtimeStatus?.bootstrapEligible === true &&
      bootstrapOperation?.retryable === true
  )
  const bootstrapPercent = $derived.by(() => {
    const op = bootstrapOperation
    if (!isBootstrapDownloading || !op) return null
    if (op.progressPercent != null)
      return Math.max(0, Math.min(100, Math.round(op.progressPercent)))
    if (op.downloadedBytes != null && op.totalBytes)
      return Math.max(0, Math.min(100, Math.round((op.downloadedBytes / op.totalBytes) * 100)))
    return null
  })
  const bootstrapProgressLabel = $derived.by(() => {
    const op = bootstrapOperation
    if (!isBootstrapDownloading || !op) return null
    const downloaded = formatBootstrapSize(op.downloadedBytes)
    const total = formatBootstrapSize(op.totalBytes)
    if (downloaded && total && bootstrapPercent != null)
      return `${downloaded} de ${total} (${bootstrapPercent} %)`
    if (bootstrapPercent != null) return `${bootstrapPercent} %`
    return op.summary
  })

  // Critical-missing is announced through a single persistent channel: the
  // actionable deps banner in <main> (see template below). The TopBar badge is
  // kept as a discreet indicator via the shared state synced here. The legacy
  // toast was removed so banner and toast never co-exist for this state (#27).
  $effect(() => {
    setCriticalMissing(hasCriticalMissing)
  })

  let unlistenDepsComplete: (() => void) | undefined
  let unlistenDepsProgress: (() => void) | undefined
  let unlistenRuntimeStatus: (() => void) | undefined
  let unlistenRuntimeProgress: (() => void) | undefined
  let stopNavegadorLifecycle: (() => void) | undefined
  let stopHelpNavegador: (() => void) | undefined
  let stopHelpUiOpen: (() => void) | undefined

  // The first-paint `runtime_get_status` rides a blocking catalog fetch (up
  // to ~15 s) and used to share one single-shot `Promise.all` with the uv
  // fetch: either side rejecting discarded BOTH snapshots forever. Each
  // fetch now settles on its own, and the status fetch retries on a small
  // bounded backoff (3 attempts total, no unbounded polling).
  const RUNTIME_STATUS_ATTEMPTS = 3
  const RUNTIME_STATUS_RETRY_DELAYS_MS = [100, 400]
  let runtimeStatusFetchInFlight = false
  let progressTriggeredRefetchDone = false
  let destroyed = false
  let retryTimer: ReturnType<typeof setTimeout> | null = null
  let retryWake: (() => void) | null = null

  function cancelPendingStatusRetry() {
    if (retryTimer) {
      clearTimeout(retryTimer)
      retryTimer = null
    }
    retryWake?.()
    retryWake = null
  }

  async function fetchRuntimeStatusWithRetry(): Promise<void> {
    if (runtimeStatusFetchInFlight) return
    runtimeStatusFetchInFlight = true
    try {
      for (let attempt = 1; attempt <= RUNTIME_STATUS_ATTEMPTS; attempt += 1) {
        try {
          const status = await getRuntimeStatus()
          if (destroyed) return
          runtimeStatus = status
          return
        } catch (e) {
          if (attempt >= RUNTIME_STATUS_ATTEMPTS) {
            console.error('[AppShell] runtime status fetch failed', e)
            return
          }
          await new Promise<void>((resolve) => {
            retryWake = resolve
            retryTimer = setTimeout(
              () => {
                retryTimer = null
                retryWake = null
                resolve()
              },
              RUNTIME_STATUS_RETRY_DELAYS_MS[attempt - 1] ?? 400
            )
          })
          retryWake = null
          if (destroyed) return
        }
      }
    } finally {
      runtimeStatusFetchInFlight = false
    }
  }

  async function fetchUvStatus(): Promise<void> {
    try {
      const uv = await getUvStatus()
      if (!destroyed) uvStatus = uv
    } catch (e) {
      console.error('[AppShell] uv status fetch failed', e)
    }
  }

  onMount(async () => {
    document.addEventListener('keydown', handleKeydown)

    // The browser outlives its view; closing its tab is what ends it.
    stopNavegadorLifecycle = installNavegadorLifecycle(workspace)
    // The help agent opens pages in the Navegador (`navegador_open`).
    stopHelpNavegador = installHelpNavegador(workspace)
    // The help agent opens documents, collections and views (`ui_open_item`).
    stopHelpUiOpen = installHelpUiOpen(workspace)

    // Running processes keep their "in progress" state across views.
    void startInflightEventTracking()

    // The local dependency manager and managed runtime only exist in the
    // local-ML (Pro) build. Skip the dead deps/runtime wiring under the
    // API-only variant — the kept-stubs return inert values anyway.
    if (!LOCAL_ML) return

    unlistenDepsComplete = await onDepsComplete((event) => {
      depsResults = event.results ?? []
      void fetchRuntimeStatusWithRetry()
      void fetchUvStatus()
    })

    unlistenDepsProgress = await onDepsProgress((event) => {
      const others = depsResults.filter((dep) => dep.id !== event.id)
      const previous = depsResults.find((dep) => dep.id === event.id)
      depsResults = [
        ...others,
        { id: event.id, status: event.status, version: previous?.version ?? null },
      ]
    })

    void getCachedDepsStatuses()
      .then((results) => {
        depsResults = results
      })
      .catch((e) => {
        console.error('[AppShell] cached deps fetch failed', e)
      })

    unlistenRuntimeStatus = await onRuntimeStatus((status) => {
      runtimeStatus = status
      // A status that is no longer downloading ends the transfer the
      // progress events were describing — drop the stale snapshot so the
      // banner falls back to the status payload (pending, retryable, done).
      if (status.state !== 'downloading' && status.activeOperation?.stage !== 'downloading') {
        runtimeProgress = null
      }
    })

    unlistenRuntimeProgress = await onRuntimeProgress((operation) => {
      // DependenciasTab owns the full operation panel; the banner only
      // tracks the bootstrap transfer, never a repair.
      if (operation.kind !== 'bootstrap') return
      runtimeProgress = operation
      // A live transfer proves backend activity worth re-querying while the
      // first-paint snapshot is still missing — once per mount, bounded.
      if (!runtimeStatus && !progressTriggeredRefetchDone) {
        progressTriggeredRefetchDone = true
        void fetchRuntimeStatusWithRetry()
      }
    })

    void fetchRuntimeStatusWithRetry()
    void fetchUvStatus()
  })

  onDestroy(() => {
    destroyed = true
    cancelPendingStatusRetry()
    document.removeEventListener('keydown', handleKeydown)
    unlistenDepsComplete?.()
    unlistenDepsProgress?.()
    unlistenRuntimeStatus?.()
    unlistenRuntimeProgress?.()
    stopNavegadorLifecycle?.()
    stopHelpNavegador?.()
    stopHelpUiOpen?.()
  })

  function goToDepSettings() {
    workspace.navigateActive({ name: 'settings' })
  }

  async function handleRuntimeRepair() {
    try {
      runtimeStatus = await repairRuntime()
      const [results, status, uv] = await Promise.all([
        checkAllDeps(),
        getRuntimeStatus(),
        getUvStatus(),
      ])
      depsResults = results
      runtimeStatus = status
      uvStatus = uv
    } catch (error) {
      console.error('[AppShell] runtime repair failed', error)
    }
  }

  async function handleBootstrapRetry() {
    bootstrapBusy = true
    try {
      const status = await startRuntimeBootstrap()
      runtimeStatus = status
      if (status.state !== 'downloading' && status.activeOperation?.stage !== 'downloading') {
        runtimeProgress = null
      }
    } catch (error) {
      console.error('[AppShell] runtime bootstrap retry failed', error)
    } finally {
      bootstrapBusy = false
    }
  }

  async function handleDepsInstallRetry() {
    depsInstallBusy = true
    try {
      // Progress and the final results arrive through the deps listeners.
      await installAllDeps()
    } catch (error) {
      console.error('[AppShell] dependency install retry failed', error)
    } finally {
      depsInstallBusy = false
    }
  }

  async function handleBootstrapCancel() {
    bootstrapBusy = true
    try {
      // A user cancel is quiet by design (T2): the backend keeps the
      // partial for resume and re-emits the pending status, which clears
      // the progress snapshot through the status listener above.
      if (await cancelRuntimeDownload()) runtimeProgress = null
    } catch (error) {
      console.error('[AppShell] runtime bootstrap cancel failed', error)
    } finally {
      bootstrapBusy = false
    }
  }

  async function openHlabWebsite(event: MouseEvent) {
    try {
      await openExternalUrlFromClick(event, HLAB_URL)
    } catch (error) {
      console.error('[Footer] No se pudo abrir el sitio de HLab', error)
    }
  }

  async function openGithubRepo(event: MouseEvent) {
    try {
      await openExternalUrlFromClick(event, GITHUB_REPO_URL)
    } catch (error) {
      console.error('[Footer] No se pudo abrir el repositorio de GitHub', error)
    }
  }
</script>

<!-- Fondo constelación entrópica: animada solo en Inicio (home-view.md T6) -->
<EntropicConstellation animated={$activeNav.current.name === 'home'} />

<div class="shell">
  <!-- One bubble for the whole application, mounted here so it escapes every
       overflow-hidden panel below and needs a single z-index. -->
  <TooltipLayer />

  <!-- Where full-window overlays go (see `portal` in @entropia/ui): out of the
       work panes, which are size containers and would clip a fixed overlay,
       but still inside the shell's stacking context, under the tooltip. -->
  <div data-overlay-root></div>

  <!-- The help bubble (S13, D9): one floating entry point for the whole app,
       visible on every screen, in Lite and Pro. -->
  <HelpBubble />

  <!-- A web page opened from anywhere in the app, in a small floating window. -->
  {#if $webPeek}
    <WebPeek url={$webPeek.url} />
  {/if}

  {#if showImport}
    <ImportSourcesFlow onClose={() => (showImport = false)} />
  {/if}

  <TopBar splitAvailable={splitFits} />

  <!-- Command palette (F03): one instance for the whole shell, opened from
       Ctrl/Cmd+K or its TopBar button. Its Dialog portals into the overlay
       root above, which is also what hides the Navegador's native page. -->
  <CommandPalette />

  <div class={['workspace', { 'workspace--home': $activeNav.current.name === 'home' }]}>
    <!-- Sidebar: only mounted inside the Collections hierarchy, so the root
         sections (database, chat, settings) get the full workspace width. -->
    {#if showExplorer}
      <aside
        class={['sidebar', { 'sidebar--collapsed': !dockedOpen }]}
        aria-label={sidebarLabels.aria}
      >
        <!-- Sidebar toolbar -->
        <div class="sidebar__toolbar">
          <!-- Toggle sidebar; in split view it opens the drawer in the active pane -->
          <IconButton
            size="sm"
            variant="ghost"
            label={explorerExpanded ? sidebarLabels.collapse : sidebarLabels.expand}
            onclick={toggleSidebar}
            title={explorerExpanded ? sidebarLabels.collapse : sidebarLabels.expand}
            aria-expanded={explorerExpanded}
            aria-controls={showBothPanes && drawerOpen ? DRAWER_ID : undefined}
            data-explorer-toggle
          >
            <ActionIcon name={explorerExpanded ? 'panel-left-close' : 'panel-left'} size={16} />
          </IconButton>

          {#if dockedOpen}
            {@render explorerTools()}
          {/if}
        </div>

        <!-- Sidebar body (hidden when collapsed) -->
        {#if dockedOpen}
          <div class="sidebar__body">
            <DocumentExplorer filterText={searchFilter} />
          </div>
        {/if}
      </aside>
    {/if}

    <!-- The docked toolbar and the split drawer share these tools; only one of
         them renders at a time. -->
    {#snippet explorerTools()}
      <!-- New collection -->
      <IconButton
        size="sm"
        variant="ghost"
        label={sidebarLabels.newCollection}
        onclick={handleCreateCollection}
        title={sidebarLabels.newCollection}
      >
        <ActionIcon name="folder-plus" size={16} />
      </IconButton>

      <!-- Import sources -->
      <IconButton
        size="sm"
        variant="ghost"
        label={sidebarLabels.import}
        onclick={() => (showImport = true)}
        title={sidebarLabels.import}
      >
        <ActionIcon name="add" size={16} />
      </IconButton>

      <!-- Search / filter -->
      {#if searchExpanded}
        <div class="sidebar__search">
          <SearchBar
            size="sm"
            value={searchFilter}
            placeholder={sidebarLabels.filterPlaceholder}
            clearAriaLabel={sidebarLabels.filterClear}
            emitSearch={false}
            inputRef={(element) => (searchInputEl = element)}
            onvaluechange={(query) => (searchFilter = query)}
            onclear={() => {
              searchFilter = ''
              searchInputEl?.focus()
            }}
            onblur={collapseSearch}
            onkeydown={(e) => {
              if (e.key === 'Escape') {
                // Handled here: the drawer must not also close on this Escape.
                e.preventDefault()
                searchFilter = ''
                searchExpanded = false
              }
            }}
          />
        </div>
      {:else}
        <div class="sidebar__toolbar-spacer"></div>
        <IconButton
          size="sm"
          variant="ghost"
          label={sidebarLabels.filter}
          onclick={expandSearch}
          title={sidebarLabels.filter}
        >
          <ActionIcon name="search" size={16} />
        </IconButton>
      {/if}
    {/snippet}

    <main
      class={[
        'content',
        {
          'content--item': $activeNav.current.name === 'item',
          'content--home': $activeNav.current.name === 'home',
        },
      ]}
    >
      {#if storeUpdateAvailable}
        <section class="store-update" aria-labelledby="store-update-title">
          <div class="store-update__copy" role="status" aria-live="polite">
            <strong id="store-update-title">{t('storeUpdate.title')}</strong>
            <span>{t('storeUpdate.body', { product: PRODUCT_NAME })}</span>
            {#if storeOpenFailed}
              <span class="store-update__error">{t('storeUpdate.openError')}</span>
            {/if}
          </div>
          <div class="store-update__actions">
            <Button variant="secondary" size="sm" onclick={openStoreListing}>
              <ActionIcon name="external-link" size={14} />
              {t('storeUpdate.view')}
            </Button>
            <Button
              variant="ghost"
              size="sm"
              aria-label={t('storeUpdate.closeLabel')}
              onclick={dismissStoreUpdate}
            >
              {t('storeUpdate.close')}
            </Button>
          </div>
        </section>
      {/if}

      {#if LOCAL_ML}
        {#if showRuntimeBanner}
          <div class="deps-banner" role="alert">
            <div class="deps-banner__copy">
              <strong>{bannerSummary}</strong>
              {#if runtimeStatus?.state === 'fixture' && uvStatus?.dev_fallback_available}
                <span>
                  La app no se cayó: esta compilación de desarrollo todavía no tiene el runtime de
                  IA completo, así que OCR, NLP y transcripción quedan en pausa.
                </span>
              {/if}
              {#if blockedRuntimeCapabilities}
                <span>Capacidades afectadas: {blockedRuntimeCapabilities}</span>
              {/if}
              {#if bannerGuidance}
                <span>{bannerGuidance}</span>
              {/if}
              {#if isBootstrapDownloading && bootstrapProgressLabel}
                <div class="deps-banner__progress">
                  <span>{bootstrapProgressLabel}</span>
                  {#if bootstrapPercent != null}
                    <div
                      class="deps-banner__bar"
                      role="progressbar"
                      aria-valuemin="0"
                      aria-valuemax="100"
                      aria-valuenow={bootstrapPercent}
                      aria-label="Progreso de descarga del runtime"
                    >
                      <div class="deps-banner__bar-fill" style:width={`${bootstrapPercent}%`}></div>
                    </div>
                  {/if}
                </div>
              {/if}
            </div>
            {#if shouldShowRuntimeRepairAction(runtimeStatus)}
              <Button variant="secondary" size="sm" onclick={handleRuntimeRepair}>
                <ActionIcon name="wrench" size={14} />
                Reparar runtime
              </Button>
            {/if}
            {#if isBootstrapDownloading}
              <Button
                variant="secondary"
                size="sm"
                onclick={handleBootstrapCancel}
                disabled={bootstrapBusy}
              >
                Pausar descarga
              </Button>
            {:else if showBootstrapRetry}
              <Button
                variant="secondary"
                size="sm"
                onclick={handleBootstrapRetry}
                disabled={bootstrapBusy}
              >
                Reintentar descarga
              </Button>
            {/if}
          </div>
        {/if}

        {#if installingDep}
          <div class="deps-banner" role="status">
            <span class="deps-banner__message">
              <ActionIcon name="rotate-cw" size={20} />
              Instalando dependencias de IA: {DEP_DISPLAY_NAMES[installingDep.id]}…
            </span>
          </div>
        {:else if criticalDepsStatusKnown && hasCriticalMissing}
          <div class="deps-banner" role="alert">
            <span class="deps-banner__message">
              <ActionIcon name="triangle-alert" size={20} />
              Algunas funciones de IA no están disponibles.
            </span>
            {#if showDepsInstallRetry}
              <Button
                variant="secondary"
                size="sm"
                onclick={handleDepsInstallRetry}
                disabled={depsInstallBusy}
              >
                <ActionIcon name="rotate-cw" size={14} />
                Reintentar instalación
              </Button>
            {/if}
            <Button variant="secondary" size="sm" onclick={goToDepSettings}>
              <ActionIcon name="settings" size={14} />
              Configurar dependencias
            </Button>
          </div>
        {/if}
      {/if}

      <!-- One keyed list for one pane or two, so turning split on or off
           never remounts the pane that stays on screen (final review item 5):
           a template-branch switch here would throw away its editor state,
           scroll and in-flight work. A tab switch still remounts, because the
           key is the tab id. -->
      <div class="content__split" bind:this={splitContainerEl} bind:clientWidth={splitWidth}>
        {#each visiblePaneIds as paneId, index (paneId)}
          {#if index === 1}
            <SplitDivider
              ratio={clampedSplitRatio}
              onratiochange={(r) => workspace.setSplitRatio(r, { persist: false })}
              onratiocommit={(r) => workspace.setSplitRatio(r)}
            />
          {/if}
          <div
            class={[
              'content__pane',
              { 'content__pane--active': showBothPanes && wsSnapshot.activeTabId === paneId },
            ]}
            style:flex-basis={paneFlexBasis(index)}
            style:flex-grow={paneFlexGrow(index)}
            onfocusin={() => workspace.activateTab(paneId)}
            onpointerdowncapture={(event) => handlePanePointerDown(paneId, event)}
          >
            <WorkPane {paneId} />
            {#if showBothPanes && drawerOpen && showExplorer && paneId === activePaneId}
              <!-- Absolutely positioned over this pane, so opening it resizes
                   neither pane (a fixed overlay would be clipped by the
                   `.work-pane` size container anyway). -->
              <div
                bind:this={drawerEl}
                id={DRAWER_ID}
                class="explorer-drawer"
                role="region"
                aria-label={sidebarLabels.drawer}
                {@attach drawerBehaviour}
              >
                <div class="sidebar__toolbar">
                  {@render explorerTools()}
                  <IconButton
                    size="sm"
                    variant="ghost"
                    label={sidebarLabels.closeDrawer}
                    onclick={() => closeDrawer(true)}
                    title={sidebarLabels.closeDrawer}
                  >
                    <ActionIcon name="panel-left-close" size={16} />
                  </IconButton>
                </div>
                <div class="sidebar__body">
                  <DocumentExplorer filterText={searchFilter} />
                </div>
              </div>
            {/if}
          </div>
        {/each}
      </div>
    </main>
  </div>

  <!-- Status bar -->
  {#key activeLocale}
    <footer class="statusbar" data-locale={activeLocale}>
      <div class="statusbar__left">
        <StatusBadge variant="neutral" size="xs">{PRODUCT_NAME_BADGE}</StatusBadge>
        <span class="statusbar__sep">·</span>
        <span>{APP_VERSION}</span>
        <span class="statusbar__sep">·</span>
        <span class="statusbar__caption">{t('appshell.caption')}</span>
      </div>
      <div class="statusbar__center">
        <a
          class="statusbar__link"
          href={GITHUB_REPO_URL}
          onclick={openGithubRepo}
          aria-label={t('appshell.githubAria')}
          {@attach fromAction(tooltip, () => t('appshell.githubTitle'))}
          data-help-bubble-anchor
        >
          <svg width="14" height="14" viewBox="0 0 16 16" fill="currentColor" aria-hidden="true">
            <path
              d="M8 0C3.58 0 0 3.58 0 8c0 3.54 2.29 6.53 5.47 7.59.4.07.55-.17.55-.38 0-.19-.01-.82-.01-1.49C3.78 14.2 3.31 12.73 3.31 12.73c-.36-.92-.88-1.16-.88-1.16-.72-.49.05-.48.05-.48.79.06 1.21.82 1.21.82.71 1.21 1.87.86 2.33.66.07-.51.28-.86.5-1.06-1.78-.2-3.64-.89-3.64-3.95 0-.87.31-1.58.82-2.14-.08-.2-.36-1.02.08-2.12 0 0 .67-.21 2.2.82A7.64 7.64 0 0 1 8 4.77c.68 0 1.36.09 2 .27 1.53-1.03 2.2-.82 2.2-.82.44 1.1.16 1.92.08 2.12.51.56.82 1.27.82 2.14 0 3.07-1.87 3.75-3.65 3.95.29.25.54.73.54 1.48 0 1.06-.01 1.91-.01 2.17 0 .21.15.46.55.38A8.01 8.01 0 0 0 16 8c0-4.42-3.58-8-8-8Z"
            />
          </svg>
        </a>
      </div>
      <div class="statusbar__right">
        <SyncStatusIndicator />
        <BatchStatusIndicator />
        <SocialImportIndicator />
        <WebSendingIndicator />
        <NotificationBell />
        <span>
          {t('appshell.developedBy')}
          <a class="statusbar__link" href={HLAB_URL} onclick={openHlabWebsite}><b>HLab</b></a>
        </span>
      </div>
    </footer>
  {/key}
</div>

<style>
  .shell {
    --statusbar-height: 30px;
    position: relative;
    z-index: 1;
    display: flex;
    flex-direction: column;
    height: 100%;
    background: transparent;
  }

  /* ── Workspace: ribbon + sidebar + content ── */
  .workspace {
    display: flex;
    flex: 1;
    min-height: 0;
    overflow: hidden;
    background: color-mix(in srgb, var(--surface-app) 72%, transparent);
  }

  /* ── Sidebar (Zotero-style, always visible) ── */
  .sidebar {
    display: flex;
    flex-direction: column;
    flex: 0 0 auto;
    background: var(--surface-panel);
    transition: width var(--transition-base);
  }

  .sidebar--collapsed {
    width: 36px;
  }

  .sidebar__toolbar {
    display: flex;
    align-items: center;
    gap: 1px;
    padding: 3px var(--space-1);
    border-bottom: 1px solid var(--border-subtle);
    background: color-mix(in srgb, var(--surface-toolbar) 78%, transparent);
    flex-shrink: 0;
  }

  .sidebar--collapsed .sidebar__toolbar {
    flex-direction: column;
    padding: var(--space-1) 3px;
  }

  .sidebar__toolbar-spacer {
    flex: 1;
  }

  /* The filter takes the room the spacer leaves when it is closed. The sidebar
     is as wide as its widest row, so a definite zero width keeps the input's
     natural width out of that measure: it fills what the explorer already
     set and never widens the sidebar. */
  .sidebar__search {
    flex: 1;
    width: 0;
    min-width: 0;
  }

  .sidebar__body {
    display: flex;
    flex: 1;
    min-height: 0;
  }

  /* ── Main content ── */
  /* A column flex container, not just a block: WorkPane (and, before Stage 2,
     each routed view directly) needs a flex *container* with a definite
     height to fill via `flex: 1; min-height: 0`, otherwise it collapses to
     its own content height instead of filling the pane. */
  /* No inline padding here, on purpose: this is a scroll container, and the
     split wrapper used to cancel that padding with a negative margin-inline.
     WKWebView (macOS) still counted the cancelled inline-end padding as
     scrollable overflow, so with classic scrollbars (an Intel Mac, a mouse) a
     full-width horizontal scrollbar sat above the status bar. Every child
     brings its own inset instead: the panes their padding-inline, the notices
     their margin-inline (AppShell.overflow.test.ts). */
  .content {
    display: flex;
    flex-direction: column;
    flex: 1;
    min-width: 0;
    min-height: 0;
    overflow-y: auto;
    background: color-mix(in srgb, var(--surface-app) 42%, transparent);
  }

  /* Inicio is the one view that animates the constellation; the two veils
     above (72 % and 42 %) would hide ~84 % of it, so they step aside there. */
  .workspace--home {
    background: transparent;
  }

  .content--home {
    background: transparent;
  }

  .content--item {
    padding-block-end: 0;
  }

  /* The split-view row wrapper: `.content` is a COLUMN flex container (the
     banners above it stack), so this needs its own `flex: 1; min-height: 0`
     to fill the remaining height rather than the `height: 100%` a plain
     nested box would need — matching how the single-pane `.work-pane`
     already fills `.content` (Stage 2 visual fix, carried forward to 3.3). */
  .content__split {
    display: flex;
    flex: 1;
    min-width: 0;
    min-height: 0;
    /* Spans `.content` edge to edge: each pane below carries its own inset
       (`.content__pane`'s padding-inline), so the edge next to the divider
       gets it too, not just the two edges that touch the window (split
       inner-spacing fix — cards used to sit flush against the divider and
       against each other's pane). */
  }

  .content__pane {
    /* The containing block of the split-view explorer drawer. */
    position: relative;
    display: flex;
    min-width: 0;
    min-height: 0;
    flex: 1 1 0;
    overflow: hidden;
    /* Every pane owns its own inset now, on every side — including the one
       against the divider, which used to get none: `.content`'s padding
       only ever reached the two edges touching the window. WorkPane no
       longer imposes its own pane floor (WorkPane.svelte), so this can pad
       inward without ever pushing the pane past the width SplitDivider/
       clampSplitRatio already clamped it to (split inner-spacing fix). */
    padding-inline: var(--space-5);
    /* Same geometry on every pane, transparent by default: only the color
       changes below on activation, never whether a shadow layer exists at
       all — so nothing in the pane's painted layout shifts when it does. */
    box-shadow: inset 0 0 0 1px transparent;
    /* An explicit stacking context for this pane and everything in it — the
       explorer drawer below and WorkPane's own sticky page-header both live
       here, and without this boundary the two compete on raw z-index value
       (visual round 3, item 2): WorkPane's `container-type` was assumed to
       already fence its own content into a separate context, but that
       assumption didn't hold — the header's z-index: 20 (app.css
       `.page-header`) painted straight over the drawer's z-index: 2. */
    isolation: isolate;
  }

  /* The active pane is the last one clicked or focused (spec, Split view).
     A thin, low-contrast border — not the bright accent color the ring used
     to draw in, which read as a glow against these very dark surfaces and
     drew far more attention to its crisp corners than "which pane is
     active" needed (visual polish round, split view). */
  .content__pane--active {
    box-shadow: inset 0 0 0 1px var(--color-border-strong);
  }

  /* ── Split-view explorer drawer ── */
  /* Over the active pane's left edge, never beside it: it takes no width
     from either pane. The explorer keeps its own width rules, capped so the
     drawer always leaves some of the pane visible to click back into. */
  .explorer-drawer {
    position: absolute;
    inset-block: 0;
    inset-inline-start: 0;
    /* Above every sticky header a WorkPane can render (the shared
       `.page-header` / `.collections-intro` / `.settings-view__sticky-header`
       rule in app.css tops out at z-index: 20), but well below any
       app-level overlay (ToolbarMenu: 210, dialogs: 1000+, TooltipLayer:
       1300) — `.content__pane`'s `isolation: isolate` above keeps this
       comparison scoped to the pane instead of leaking either way (visual
       round 3, item 2: this used to be z-index: 2, below the header). */
    z-index: var(--z-drawer);
    display: flex;
    flex-direction: column;
    max-width: 85%;
    background: var(--surface-panel);
    box-shadow: var(--shadow-lg);
  }

  .explorer-drawer :global(.explorer) {
    min-width: 0;
    max-width: 100%;
  }

  /* Focus lands here only after the Store notice closes, never through the tab
     order, so it needs no ring. */
  .content:focus {
    outline: none;
  }

  /* ── Microsoft Store update notice (Lite) ── */
  .store-update {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-3);
    margin-block: var(--space-3);
    margin-inline: var(--space-5);
    padding: var(--space-3);
    border: 1px solid color-mix(in srgb, var(--color-accent) 28%, var(--color-hairline));
    border-radius: var(--radius-md);
    background: color-mix(in srgb, var(--color-accent) 8%, transparent);
    color: var(--color-text-secondary);
    font-size: var(--font-size-sm);
  }

  .store-update__copy {
    display: flex;
    flex: 1 1 16rem;
    flex-direction: column;
    gap: var(--space-0-5);
    min-width: 0;
  }

  .store-update__copy strong {
    color: var(--color-text-primary);
  }

  .store-update__error {
    color: var(--color-danger);
  }

  .store-update__actions {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-2);
  }

  /* ── Deps / runtime banner (Pro-only local subsystem) ── */
  .deps-banner {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: var(--space-3);
    margin-inline: var(--space-5);
    margin-bottom: var(--space-4);
    padding: var(--space-3);
    border: 1px solid color-mix(in srgb, var(--color-warning) 30%, transparent);
    border-radius: var(--radius-md);
    background: var(--color-warning-soft);
    color: var(--color-text-secondary);
    font-size: var(--font-size-sm);
  }

  .deps-banner__copy {
    display: flex;
    flex-direction: column;
    gap: var(--space-0-5);
  }

  .deps-banner__copy strong {
    color: var(--color-text-primary);
  }

  /* Bootstrap download progress: label plus a thin fill bar under the copy. */
  .deps-banner__progress {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
    margin-top: var(--space-1);
  }

  .deps-banner__bar {
    height: 6px;
    overflow: hidden;
    border-radius: var(--radius-sm);
    background: color-mix(in srgb, var(--color-warning) 30%, transparent);
  }

  .deps-banner__bar-fill {
    height: 100%;
    border-radius: var(--radius-sm);
    background: var(--color-warning);
    transition: width var(--transition-base);
  }

  /* Leading icon + label: the arrow glyph these buttons used to end with said
     nothing the label did not already say. The icon names the action instead. */
  .deps-banner__message {
    display: inline-flex;
    align-items: center;
    gap: var(--space-2);
  }

  /* ── Status bar (compact, replaces footer) ── */
  /* Three columns with equal sides, so the centre group (the GitHub link, the
     help bubble's anchor) sits at the true centre of the bar whatever the
     widths of the left and right groups. The right side never shrinks below
     its content (`max-content`); when it needs more than half, the sides stop
     being equal and the centre shifts left instead of overlapping. The left
     side is the one that yields (`minmax(0, …)`), as before. */
  .statusbar {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto minmax(max-content, 1fr);
    align-items: center;
    column-gap: var(--space-2);
    height: var(--statusbar-height);
    padding: 0 var(--space-3);
    border-top: 1px solid var(--border-subtle);
    background: var(--surface-input);
    font-family: var(--font-mono);
    font-size: var(--font-size-sm);
    color: var(--color-text-muted);
    flex-shrink: 0;
  }

  .statusbar__left,
  .statusbar__center,
  .statusbar__right {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    /* The bar is one line tall by declaration (`--statusbar-height`), so text
       that wraps does not make it taller — it spills out of it. Every group
       therefore stays on one line, and what cannot fit is dealt with below by
       deciding what yields rather than by letting the layout decide. */
    white-space: nowrap;
  }

  /* Neither the link nor the indicators may be squeezed: an icon at 80% of its
     size is not smaller, it is broken. They keep their width and the left group
     gives way instead. */
  .statusbar__center,
  .statusbar__right {
    flex-shrink: 0;
  }

  .statusbar__right {
    justify-content: flex-end;
  }

  /* The only group that yields, because it is the only one holding something
     nobody needs complete. `min-width: 0` is what lets it: a flex child's
     default floor is its content, which is precisely why the bar overflowed
     instead of shortening. */
  .statusbar__left {
    min-width: 0;
  }

  /* And within it, the tagline goes first. The product name and the version
     identify the build someone is looking at — a truncated version number is
     worse than no version number — while a sentence describing the product is
     the one thing in this bar that can end in an ellipsis and lose nothing. */
  .statusbar__caption {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .statusbar__sep {
    opacity: 0.4;
  }

  .statusbar__link {
    display: inline-flex;
    align-items: center;
    color: var(--color-text-muted);
    text-decoration: none;
    transition: color var(--transition-base);
  }

  .statusbar__link:hover {
    color: var(--color-accent);
  }

  .statusbar__link b {
    font-weight: var(--font-weight-semibold);
  }
</style>
