<script lang="ts">
  import { fromAction } from 'svelte/attachments'
  /**
   * In-app web browser, present in every build.
   *
   * The page is not part of this DOM: the backend draws it in a native child
   * webview laid over the window. What this view owns is an empty placeholder
   * that marks where the page goes, and the controls around it. The native
   * webview draws above every HTML element, so anything from this UI that
   * overlaps the placeholder (a dialog, a menu) would be hidden behind it: the
   * view hides the page while an overlay is open in the shell's overlay root.
   * Not every child of that root is one: the help bubble lives there for good
   * (see `overlayCovers`). Menus that attach to <body> instead (ToolbarMenu)
   * are not detected.
   *
   * The capture panel sits below the placeholder, outside the native webview's
   * rect: showing it shrinks the placeholder, and the ResizeObserver below moves
   * the webview with it. Captures and downloads are drafts until the person
   * saves them: "Guardar" asks the backend to keep one (it holds the HTML and the
   * verified PDF itself, so only the id travels).
   *
   * This view comes and goes (another section, another app tab), the browser
   * does not: unmounting only hides it, and the next mount shows the same active
   * tab at its own rect. The browser's tabs, the drafts and the download list
   * live in `navegadorStore`, outside the component, for the same reason. The
   * browser closes when its app tab does (`watchNavegadorTabs`, installed by the
   * shell) or the app exits.
   *
   * The saved sources are a drawer BESIDE the placeholder (`NavegadorSources`):
   * opening it narrows the placeholder, and the same ResizeObserver moves the
   * native webview, so the drawer never sits under the page.
   *
   * A saved PDF opens in the app's own viewer (`NavegadorPdfViewer`), laid over
   * the page area: the native webview is hidden while it is open, exactly as for
   * a dialog in the overlay root, and shown again when it closes.
   *
   * The browser has its own tabs (up to four), each a native webview the backend
   * keeps; the strip above the address bar shows them. The backend owns which
   * one is active and tells this view through `navegadorStore`; every button
   * that acts on a page names the tab it meant, so a tab that became active in
   * between is never the one acted on.
   */
  import { onDestroy, onMount, tick, untrack } from 'svelte'
  import { get } from 'svelte/store'
  import { open as openFolderDialog } from '$lib/file-dialog'
  import {
    ActionIcon,
    Button,
    IconButton,
    Input,
    ResizeHandle,
    StatusBadge,
    tooltip,
  } from '@entropia/ui'
  import { locale, t } from '$lib/i18n'
  import { zoomFactor } from '$lib/zoom'
  import {
    computeBounds,
    navegadorActivateTab,
    navegadorBack,
    navegadorCloseTab,
    navegadorForward,
    navegadorNavigate,
    navegadorNewTab,
    navegadorReload,
    navegadorSession,
    navegadorState,
    type BrowserState,
    type ViewerBounds,
  } from '$lib/navegador'
  import { MAX_TABS, activeTab, canOpenTab, describeTabs } from '$lib/navegador-tabs'
  import { navegadorStore } from '$lib/navegador-store'
  import { navegadorRequests, requestAddress, type HelpNavegadorRequest } from '$lib/help-navegador'
  import { overlayCovers } from '$lib/navegador-overlay'
  import {
    THUMBNAIL_DELAY_MS,
    navegadorCaptureThumbnail,
    navegadorThumbnails,
    thumbnailSite,
    tileSite,
  } from '$lib/navegador-thumbs'
  import {
    CHAT_DOCK_WIDTH_KEY,
    chatDockBounds,
    chatDockFraction,
    helpDock,
    helpPanelOpen,
    parseChatDockFraction,
  } from '$lib/help-dock'
  import { getNavigation } from '$lib/pane-context'
  import NavegadorSources from './NavegadorSources.svelte'
  import NavegadorPdfViewer from './NavegadorPdfViewer.svelte'
  import NavegadorStartPage from './NavegadorStartPage.svelte'
  import { settingsGet, settingsSet } from '$lib/settings'
  import {
    DEFAULT_SEARCH_ENGINE,
    SEARCH_ENGINE_SETTING_KEY,
    parseSearchEngine,
    resolveAddress,
    type SearchEngineId,
  } from '$lib/navegador-address'
  import {
    DEFAULT_SHORTCUTS,
    SHORTCUTS_SETTING_KEY,
    parseShortcuts,
    serializeShortcuts,
    type Shortcut,
  } from '$lib/navegador-shortcuts'
  import {
    describeCaptureDraft,
    describeDownload,
    downloadReasonKey,
    formatBytes,
    navegadorCapturePage,
    navegadorCaptureSelection,
    navegadorDownloadDir,
    navegadorSetDownloadDir,
    parseCaptureError,
    type CaptureDraft,
    type DownloadFolder,
  } from '$lib/navegador-capture'

  const currentLocale = locale
  // Init-only (see `getNavigation`): the pane this view lives in.
  const navigation = getNavigation()
  const instanceId = crypto.randomUUID()
  /** How often the placeholder is re-measured, for moves no resize reveals. */
  const REMEASURE_MS = 400

  let placeholder: HTMLDivElement | undefined = $state()
  let addressInput: HTMLInputElement | null | undefined = $state()
  let address = $state('')
  let addressFocused = $state(false)
  /** Whether the browser exists (its first tab was made); not whether a tab has a page. */
  let opened = $state(false)
  let overlayOpen = $state(false)
  /** The saved-sources drawer is open (beside the page area, never over it). */
  let sourcesOpen = $state(false)

  // The help chat docks here instead of floating over the page (S1, S2): the
  // bubble sits in the rail, the chat in a column whose width is a share of
  // the body, between 25% and 35%, remembered on this device.
  let helpRail: HTMLDivElement | undefined = $state()
  let helpColumn: HTMLDivElement | undefined = $state()
  let bodyWidth = $state(0)
  let chatShare = $state(parseChatDockFraction(readChatShare()))
  const chatBounds = $derived(chatDockBounds(bodyWidth))
  const chatWidth = $derived(Math.round(bodyWidth * chatShare))

  function readChatShare(): string | null {
    try {
      return localStorage.getItem(CHAT_DOCK_WIDTH_KEY)
    } catch {
      return null
    }
  }

  function resizeChat(width: number): void {
    chatShare = chatDockFraction(width, bodyWidth)
  }

  function commitChatWidth(width: number): void {
    resizeChat(width)
    try {
      localStorage.setItem(CHAT_DOCK_WIDTH_KEY, String(chatShare))
    } catch {
      // Best effort: the width still applies for this session.
    }
  }
  /** A saved PDF is open in the viewer over the page area. */
  let pdf = $state<{ id: string; title: string } | null>(null)
  /** Asks the drawer to show one source; a new nonce asks again. */
  let sourceFocus = $state<{ id: string; nonce: number } | null>(null)
  let focusCount = 0
  let error = $state<string | null>(null)
  /** The start page's sites and the engine the address bar searches with. */
  let shortcuts = $state<Shortcut[]>([...DEFAULT_SHORTCUTS])
  let engine = $state<SearchEngineId>(DEFAULT_SEARCH_ENGINE)
  /** The saved engine was read (or could not be): a help request may run. */
  let settingsLoaded = $state(false)
  /** The start page's pictures, by site (S4): kept by the backend, shown here. */
  let thumbnails = $state<Record<string, string>>({})
  let lastSent: string | null = null
  /** The tab the address bar is showing, to tell a tab switch from a page moving. */
  let shownTab: number | null = null

  /** Something draws over the page area, so the native webview must not. */
  const covered = $derived(overlayOpen || pdf !== null)
  const browser = $derived($navegadorStore.browser)
  const current = $derived(activeTab(browser))
  // Before the first address there is no native tab to carry this choice.
  let privateStart = $state(false)
  const isPrivate = $derived(current?.private ?? privateStart)
  const privateLabel = $derived($currentLocale && t('navegador.tabs.private'))
  const choosingPrivate = $derived(privateStart && !current)
  const privateAction = $derived(
    $currentLocale && t(choosingPrivate ? 'navegador.tabs.normal' : 'navegador.tabs.addPrivate')
  )
  /** What the active tab's page says; all empty for a blank tab. */
  const status = $derived({
    url: current?.url ?? null,
    title: current?.title ?? null,
    blocked: current?.blocked ?? null,
  })
  /** The active tab has a page, so there is something to go back in or capture. */
  const hasPage = $derived(current?.url != null)
  const newTabLabel = $derived($currentLocale ? t('navegador.tabs.new') : '')
  const tabItems = $derived(describeTabs(browser, newTabLabel))
  const canAddTab = $derived(canOpenTab(tabItems.length))

  let capturing = $state(false)
  let folder = $state<DownloadFolder | null>(null)
  let folderError = $state<string | null>(null)
  const captureError = $derived($navegadorStore.captureError)
  const captureView = $derived(
    $navegadorStore.capture ? describeCaptureDraft($navegadorStore.capture) : null
  )
  const downloadViews = $derived($navegadorStore.downloads.map((draft) => describeDownload(draft)))
  const savingIds = $derived($navegadorStore.saving)
  const savedIds = $derived($navegadorStore.saved)
  const saveErrors = $derived($navegadorStore.saveErrors)
  const panelOpen = $derived(
    captureView !== null || captureError !== null || downloadViews.length > 0
  )

  type SaveState = 'idle' | 'saving' | 'saved'

  function saveState(id: string): SaveState {
    if (id in savedIds) return 'saved'
    return savingIds.includes(id) ? 'saving' : 'idle'
  }

  /** The message for the last failed save of an item, in the current language. */
  function saveProblem(id: string): string | null {
    const failure = saveErrors[id]
    if (!failure) return null
    return t(`navegador.save.error.${failure.code}`, { message: failure.detail ?? '' })
  }

  function measure(): ViewerBounds | null {
    if (!placeholder) return null
    return computeBounds(placeholder.getBoundingClientRect(), get(zoomFactor))
  }

  function describe(reason: unknown): string {
    return reason instanceof Error ? reason.message : String(reason)
  }

  /** Send the placeholder's rect if it moved since the last time. */
  async function syncBounds(force = false) {
    if (!opened || covered) return
    const bounds = measure()
    if (!bounds) return
    const key = JSON.stringify(bounds)
    if (!force && key === lastSent) return
    lastSent = key
    try {
      await navegadorSession.setBounds(instanceId, bounds)
    } catch (reason) {
      console.warn('[navegador] could not move the page area:', reason)
    }
  }

  async function submit(event: SubmitEvent) {
    event.preventDefault()
    await go(resolveAddress(address, engine))
  }

  async function saveSetting(key: string, value: string) {
    try {
      await settingsSet(key, value)
    } catch (reason) {
      error = t('navegador.start.saveError', { message: describe(reason) })
    }
  }

  async function loadThumbnails(sites: string[]) {
    if (sites.length === 0) return
    try {
      thumbnails = { ...thumbnails, ...(await navegadorThumbnails(sites)) }
    } catch (reason) {
      console.warn('[navegador] could not read the site pictures:', reason)
    }
  }

  // Every tile's picture, again whenever the tiles change.
  $effect(() => {
    if (isPrivate) return
    const sites = [
      ...new Set(
        shortcuts.map((shortcut) => tileSite(shortcut.url)).filter((site) => site !== null)
      ),
    ]
    untrack(() => void loadThumbnails(sites))
  })

  // A page of a tile's site, once it has settled on screen, becomes that tile's
  // picture (S4). A new address, a cover or a hidden page cancels the wait.
  $effect(() => {
    const site = thumbnailSite(status.url, shortcuts)
    if (!site || covered || isPrivate) return
    const timer = window.setTimeout(() => {
      void navegadorCaptureThumbnail(site)
        .then((kept) => {
          if (kept) void loadThumbnails([kept])
        })
        .catch((reason) => console.warn('[navegador] could not capture the site picture:', reason))
    }, THUMBNAIL_DELAY_MS)
    return () => window.clearTimeout(timer)
  })

  function changeShortcuts(next: Shortcut[]) {
    shortcuts = next
    void saveSetting(SHORTCUTS_SETTING_KEY, serializeShortcuts(next))
  }

  function changeEngine(next: SearchEngineId) {
    engine = next
    void saveSetting(SEARCH_ENGINE_SETTING_KEY, next)
  }

  /** Load `text` in the active tab, opening the browser first when it is not. */
  async function go(text: string, request?: HelpNavegadorRequest) {
    if (!text) return
    error = null
    const bounds = measure()
    if (!bounds) {
      error = t('navegador.error', { message: t('navegador.pageArea') })
      return
    }
    try {
      const selected = current
      const usePrivate = !request && isPrivate
      lastSent = JSON.stringify(bounds)
      const result = await navegadorSession.show(instanceId, text, bounds, {
        private: usePrivate,
        beforeReveal: async () => {
          let expectedPrivate = usePrivate
          let target = selected
          if (!target || request) {
            const state = await navegadorState()
            target = activeTab(state)
            expectedPrivate ||= state.private_only === true
            if (
              request?.newTab ||
              (request && target?.private) ||
              target?.private !== expectedPrivate
            ) {
              if (!canOpenTab(state.tabs.length))
                throw new Error(t('navegador.tabs.full', { max: MAX_TABS }))
              const created = await navegadorNewTab(expectedPrivate)
              navegadorStore.applyBrowser(created)
              target = activeTab(created)
              if (state.tabs.some((entry) => entry.id === target?.id))
                throw new Error(t('navegador.tabs.new'))
            }
          }
          if (!target || target.private !== expectedPrivate)
            throw new Error(t('navegador.tabs.new'))
          return {
            tab: target.id,
            private: expectedPrivate,
            state: await navegadorNavigate(target.id, text),
          }
        },
      })
      const next = result ?? (await navegadorState())
      privateStart = false
      navegadorStore.applyBrowser(next)
      opened = true
      const url = activeTab(next)?.url
      if (url) address = url
    } catch (reason) {
      error = t('navegador.error', { message: describe(reason) })
    }
  }

  /** What the help agent asked for (`navegador_open`): the same path as typing it. */
  async function openRequested(request: HelpNavegadorRequest) {
    const text = requestAddress(request, engine)
    if (!text) return
    await go(text, request)
  }

  // A help request waits until the view knows the person's search engine.
  $effect(() => {
    if (!settingsLoaded || !$navegadorRequests) return
    const request = untrack(() => navegadorRequests.take())
    if (request) untrack(() => void openRequested(request))
  })

  /** Open a saved source's address: the same path as typing it, URL policy included. */
  async function openSource(url: string) {
    address = url
    await go(url)
  }

  /** Open the document a copy of a saved PDF created, in this pane. */
  function openCopiedItem(target: {
    collectionId: string
    collectionName: string
    itemId: string
    itemTitle: string
  }) {
    navigation.navigate({
      name: 'item',
      collectionId: target.collectionId,
      collectionName: target.collectionName,
      itemId: target.itemId,
      itemTitle: target.itemTitle,
    })
  }

  /** Show the drawer with one source open (what a duplicate download points at). */
  function showSource(id: string) {
    sourcesOpen = true
    sourceFocus = { id, nonce: ++focusCount }
  }

  /** Run a command on the tab on screen right now; the tab is fixed at the click. */
  async function actOnTab(command: (tab: number) => Promise<void>) {
    const tab = current?.id
    if (tab === undefined) return
    error = null
    try {
      await command(tab)
    } catch (reason) {
      error = t('navegador.error', { message: describe(reason) })
    }
  }

  async function changeTabs(command: () => Promise<BrowserState>) {
    error = null
    try {
      navegadorStore.applyBrowser(await command())
    } catch (reason) {
      error = t('navegador.error', { message: describe(reason) })
    }
  }

  async function openTab(makePrivate = false) {
    if (!canAddTab) return
    if (!tabItems.length && !navegadorSession.isOpen()) {
      privateStart = makePrivate
      address = ''
      error = null
    } else {
      await changeTabs(() => navegadorNewTab(makePrivate))
    }
    // A blank tab is for typing an address into.
    await tick()
    addressInput?.focus()
  }

  async function takeCapture(command: (tab: number) => Promise<CaptureDraft>) {
    const tab = current?.id
    if (capturing || tab === undefined) return
    capturing = true
    navegadorStore.clearCapture()
    try {
      navegadorStore.setCapture(await command(tab))
    } catch (reason) {
      const { code, detail } = parseCaptureError(reason)
      navegadorStore.setCaptureError(
        t(`navegador.capture.error.${code}`, { message: detail ?? '' })
      )
    } finally {
      capturing = false
    }
  }

  async function changeFolder() {
    folderError = null
    try {
      const picked = await openFolderDialog({
        directory: true,
        multiple: false,
        defaultPath: folder?.path ?? undefined,
        title: t('navegador.download.folderDialog'),
      })
      if (typeof picked !== 'string') return
      folder = await navegadorSetDownloadDir(picked)
    } catch (reason) {
      folderError = t('navegador.download.folderError', { message: describe(reason) })
    }
  }

  function dismissCapture() {
    navegadorStore.clearCapture()
  }

  // Show the page while nothing covers it, hide it while an overlay is open.
  // A failure is shown rather than dropped: a page area that silently stays
  // empty is the one failure nobody can report.
  $effect(() => {
    if (!opened) return
    const visible = !covered
    untrack(() => {
      const bounds = measure()
      const failed = (reason: unknown) => {
        error = t('navegador.error', { message: describe(reason) })
      }
      if (visible && bounds) {
        lastSent = JSON.stringify(bounds)
        void navegadorSession
          .show(instanceId, address, bounds, { tab: current?.id, private: isPrivate })
          .catch(failed)
      } else if (!visible) {
        void navegadorSession.hide(instanceId).catch(failed)
      }
    })
  })

  // The address bar shows the active tab's page. Another tab always replaces
  // what is typed; a page that moves only does while the person is not typing.
  $effect(() => {
    const id = current?.id ?? null
    const url = current?.url ?? ''
    untrack(() => {
      if (id !== shownTab) {
        shownTab = id
        address = url
      } else if (!addressFocused) {
        address = url
      }
    })
  })

  // A zoom change moves the placeholder in logical pixels without resizing it.
  $effect(() => {
    void $zoomFactor
    untrack(() => void syncBounds(true))
  })

  onMount(() => {
    let disposed = false

    if (helpRail && helpColumn) helpDock.set({ rail: helpRail, panel: helpColumn })

    void Promise.all([settingsGet(SHORTCUTS_SETTING_KEY), settingsGet(SEARCH_ENGINE_SETTING_KEY)])
      .then(([savedShortcuts, savedEngine]) => {
        if (disposed) return
        shortcuts = parseShortcuts(savedShortcuts)
        engine = parseSearchEngine(savedEngine)
      })
      .catch(() => undefined)
      .finally(() => {
        if (!disposed) settingsLoaded = true
      })

    void navegadorDownloadDir()
      .then((next) => {
        if (next && !disposed) folder = next
      })
      .catch(() => undefined)

    // The store keeps listening after this view is gone: it hears the tabs and
    // the downloads for the rest of the session.
    void navegadorStore.startListening().catch((reason) => {
      console.warn('[navegador] could not follow the browser:', reason)
    })

    // Adopt a browser another view left open: same tabs, this view's rect.
    void navegadorState()
      .then((state) => {
        if (state.tabs.length > 0) {
          navegadorStore.applyBrowser(state)
          opened = navegadorSession.isOpen()
        }
      })
      .catch(() => undefined)

    const resize = new ResizeObserver(() => void syncBounds())
    if (placeholder) resize.observe(placeholder)
    const onWindowChange = () => void syncBounds()
    window.addEventListener('resize', onWindowChange)
    // Scrolling any ancestor moves the placeholder without resizing it.
    window.addEventListener('scroll', onWindowChange, true)
    const timer = window.setInterval(() => void syncBounds(), REMEASURE_MS)

    const overlayRoot = document.querySelector('[data-overlay-root]')
    const watchOverlay = () => {
      overlayOpen = overlayCovers(overlayRoot)
    }
    const overlays = new MutationObserver(watchOverlay)
    // `hidden` too: the help panel stays in the root and only toggles it.
    if (overlayRoot) {
      overlays.observe(overlayRoot, {
        childList: true,
        subtree: true,
        attributes: true,
        attributeFilter: ['hidden'],
      })
    }
    watchOverlay()

    return () => {
      disposed = true
      helpDock.set(null)
      resize.disconnect()
      overlays.disconnect()
      window.removeEventListener('resize', onWindowChange)
      window.removeEventListener('scroll', onWindowChange, true)
      window.clearInterval(timer)
    }
  })

  onDestroy(() => {
    void navegadorSession.detach(instanceId).catch((reason) => {
      console.warn('[navegador] could not hide the browser:', reason)
    })
  })
</script>

<div class="navegador-view page-shell">
  {#if tabItems.length > 0}
    <div
      class="navegador-view__tabs"
      role="group"
      aria-label={$currentLocale && t('navegador.tabs.aria')}
    >
      {#each tabItems as item (item.id)}
        {const label = $derived(item.private ? `${privateLabel} · ${item.label}` : item.label)}
        <div class={['navegador-view__tab', { 'navegador-view__tab--active': item.active }]}>
          <button
            type="button"
            class="navegador-view__tab-label"
            aria-current={item.active ? 'true' : undefined}
            {@attach fromAction(tooltip, () => item.url ?? item.label)}
            onclick={() => void changeTabs(() => navegadorActivateTab(item.id))}
          >
            {label}
          </button>
          <IconButton
            size="sm"
            variant="ghost"
            label={$currentLocale && t('navegador.tabs.close', { title: label })}
            title={$currentLocale && t('navegador.tabs.close', { title: label })}
            onclick={() => void changeTabs(() => navegadorCloseTab(item.id))}
          >
            <ActionIcon name="close" size={14} />
          </IconButton>
        </div>
      {/each}
      <IconButton
        size="sm"
        variant="ghost"
        label={$currentLocale &&
          (canAddTab ? t('navegador.tabs.add') : t('navegador.tabs.full', { max: MAX_TABS }))}
        title={$currentLocale &&
          (canAddTab ? t('navegador.tabs.add') : t('navegador.tabs.full', { max: MAX_TABS }))}
        disabled={!canAddTab}
        onclick={() => void openTab()}
      >
        <ActionIcon name="add" size={14} />
      </IconButton>
    </div>
  {/if}

  <form class="navegador-view__bar" onsubmit={submit}>
    <IconButton
      variant="secondary"
      label={privateAction}
      title={canAddTab ? privateAction : t('navegador.tabs.full', { max: MAX_TABS })}
      disabled={!canAddTab}
      active={choosingPrivate}
      onclick={() => void openTab(!choosingPrivate)}
    >
      <ActionIcon name="eye-off" size={16} />
    </IconButton>
    <IconButton
      size="md"
      variant="secondary"
      label={$currentLocale && t('navegador.back')}
      title={$currentLocale && t('navegador.back')}
      disabled={!hasPage}
      onclick={() => void actOnTab(navegadorBack)}
    >
      <ActionIcon name="chevron-left" size={16} />
    </IconButton>
    <IconButton
      size="md"
      variant="secondary"
      label={$currentLocale && t('navegador.forward')}
      title={$currentLocale && t('navegador.forward')}
      disabled={!hasPage}
      onclick={() => void actOnTab(navegadorForward)}
    >
      <ActionIcon name="chevron-right" size={16} />
    </IconButton>
    <IconButton
      size="md"
      variant="secondary"
      label={$currentLocale && t('navegador.reload')}
      title={$currentLocale && t('navegador.reload')}
      disabled={!hasPage}
      onclick={() => void actOnTab(navegadorReload)}
    >
      <ActionIcon name="refresh" size={16} />
    </IconButton>
    <IconButton
      size="md"
      variant="secondary"
      label={$currentLocale && t('navegador.capturePage')}
      title={$currentLocale && t('navegador.capturePage')}
      disabled={!hasPage || capturing}
      onclick={() => void takeCapture(navegadorCapturePage)}
    >
      <ActionIcon name="file-text" size={16} />
    </IconButton>
    <IconButton
      size="md"
      variant="secondary"
      label={$currentLocale && t('navegador.captureSelection')}
      title={$currentLocale && t('navegador.captureSelection')}
      disabled={!hasPage || capturing}
      onclick={() => void takeCapture(navegadorCaptureSelection)}
    >
      <ActionIcon name="text-quote" size={16} />
    </IconButton>
    <IconButton
      size="md"
      variant="secondary"
      active={sourcesOpen}
      label={$currentLocale && t('navegador.sources.open')}
      title={$currentLocale && t('navegador.sources.open')}
      onclick={() => (sourcesOpen = !sourcesOpen)}
    >
      <ActionIcon name="list" size={16} />
    </IconButton>
    <div class="navegador-view__address">
      <Input
        inputmode="url"
        autocomplete="off"
        autocapitalize="off"
        spellcheck="false"
        aria-label={$currentLocale && t('navegador.address')}
        placeholder={$currentLocale && t('navegador.addressPlaceholder')}
        bind:value={address}
        bind:element={addressInput}
        onfocus={() => (addressFocused = true)}
        onblur={() => (addressFocused = false)}
      />
    </div>
  </form>

  <p class="navegador-view__status" role="status" aria-live="polite">
    {#if isPrivate}<strong>{privateLabel}</strong>{/if}
    {#if error}
      <span class="navegador-view__problem">{error}</span>
    {:else if status.blocked}
      <span class="navegador-view__problem">
        {$currentLocale && t('navegador.blocked', { reason: status.blocked })}
      </span>
    {:else if status.url}
      {#if status.title}<strong>{status.title}</strong>{/if}
      <span>{status.url}</span>
    {:else}
      {$currentLocale && t('navegador.idle')}
    {/if}
  </p>

  <div class="navegador-view__body" bind:clientWidth={bodyWidth}>
    <div class="navegador-view__stage">
      <div
        class="navegador-view__page"
        role="region"
        aria-label={$currentLocale && t('navegador.pageArea')}
        bind:this={placeholder}
      >
        {#if !hasPage}
          <NavegadorStartPage
            {shortcuts}
            thumbnails={isPrivate ? {} : thumbnails}
            {engine}
            onopen={openSource}
            onchange={changeShortcuts}
            onengine={changeEngine}
          />
        {/if}
      </div>
      {#if pdf}
        <NavegadorPdfViewer captureId={pdf.id} title={pdf.title} onclose={() => (pdf = null)} />
      {/if}
    </div>
    {#if sourcesOpen}
      <NavegadorSources
        onopen={openSource}
        onclose={() => (sourcesOpen = false)}
        onviewpdf={(capture) => (pdf = capture)}
        onopenitem={openCopiedItem}
        focusSource={sourceFocus}
      />
    {/if}
    {#if $helpPanelOpen}
      <ResizeHandle
        width={chatWidth}
        bounds={chatBounds}
        side="end"
        label={$currentLocale && t('navegador.chatWidth')}
        controls="help-bubble-panel"
        onresize={resizeChat}
        oncommit={commitChatWidth}
      />
    {/if}
    <!-- Filled by HelpBubble while this view is mounted (lib/help-dock). -->
    <div
      class="navegador-view__chat"
      style:width={`${chatWidth}px`}
      hidden={!$helpPanelOpen}
      bind:this={helpColumn}
    ></div>
    <div class="navegador-view__rail" bind:this={helpRail}></div>
  </div>

  {#if panelOpen}
    <section
      class="navegador-view__panel"
      aria-label={$currentLocale && t('navegador.capture.title')}
    >
      {#if captureError}
        <p class="navegador-view__problem" role="alert">{captureError}</p>
      {/if}
      {#if captureView}
        <header class="navegador-view__panel-head">
          <strong class="navegador-view__panel-title">{captureView.title}</strong>
          <StatusBadge variant="neutral" size="sm">
            {$currentLocale && t(`navegador.capture.kind.${captureView.kind}`)}
          </StatusBadge>
          <IconButton
            size="sm"
            variant="ghost"
            label={$currentLocale && t('navegador.capture.dismiss')}
            title={$currentLocale && t('navegador.capture.dismiss')}
            onclick={dismissCapture}
          >
            <ActionIcon name="close" size={14} />
          </IconButton>
        </header>
        <dl class="navegador-view__facts">
          <dt>{$currentLocale && t('navegador.capture.finalUrl')}</dt>
          <dd>{captureView.finalUrl}</dd>
          <dt>{$currentLocale && t('navegador.capture.accessedAt')}</dt>
          <dd>{captureView.accessedAt}</dd>
          <dt>{$currentLocale && t(`navegador.capture.hash.${captureView.hashOf}`)}</dt>
          <dd><code>{captureView.shortSha}</code></dd>
        </dl>
        <p class="navegador-view__meta">
          {$currentLocale && t('navegador.capture.text', { count: captureView.textLength })}
          {#if captureView.kind === 'page'}
            · {$currentLocale &&
              t('navegador.capture.html', { size: formatBytes(captureView.htmlBytes) })}
          {/if}
        </p>
        {#if captureView.truncated}
          <p class="navegador-view__problem">
            {$currentLocale && t('navegador.capture.truncated')}
          </p>
        {/if}
        <blockquote class="navegador-view__preview">{captureView.preview}</blockquote>
        {const state = $derived(saveState(captureView.id))}
        {const problem = $derived($currentLocale && saveProblem(captureView.id))}
        <div class="navegador-view__save">
          <Button
            size="sm"
            variant="secondary"
            disabled={state === 'saved'}
            loading={state === 'saving'}
            onclick={() => void navegadorStore.saveCapture(captureView.id)}
          >
            {$currentLocale &&
              t(
                state === 'saved'
                  ? 'navegador.save.saved'
                  : state === 'saving'
                    ? 'navegador.save.saving'
                    : 'navegador.save.action'
              )}
          </Button>
          {#if problem}
            <span class="navegador-view__problem" role="alert">{problem}</span>
          {/if}
        </div>
      {/if}

      {#if downloadViews.length > 0}
        <header class="navegador-view__panel-head navegador-view__downloads-head">
          <h3 class="navegador-view__panel-subtitle">
            {$currentLocale && t('navegador.download.title')}
          </h3>
          <Button size="sm" variant="ghost" onclick={() => navegadorStore.clearDownloads()}>
            {$currentLocale && t('navegador.download.clear')}
          </Button>
        </header>
        <p class="navegador-view__folder">
          <span>{$currentLocale && t('navegador.download.folder')}</span>
          {#if folder?.path}<code>{folder.path}</code>{/if}
          <Button size="sm" variant="ghost" onclick={() => void changeFolder()}>
            {$currentLocale && t('navegador.download.folderChange')}
          </Button>
        </p>
        {#if folderError}
          <p class="navegador-view__problem" role="alert">{folderError}</p>
        {/if}
        <ul class="navegador-view__downloads">
          {#each downloadViews as item (item.id)}
            <li>
              <strong
                class="navegador-view__download-text"
                {@attach fromAction(tooltip, () => item.fileName)}
              >
                {item.fileName}
              </strong>
              <StatusBadge variant="neutral" size="sm">
                {$currentLocale && t(`navegador.download.status.${item.status}`)}
              </StatusBadge>
              {#if item.size}<span>{item.size}</span>{/if}
              {#if item.shortSha}<code>{item.shortSha}</code>{/if}
              {#if item.host}
                {const origin = $derived(
                  $currentLocale &&
                    (item.pageTitle
                      ? t('navegador.download.fromPage', { host: item.host, title: item.pageTitle })
                      : t('navegador.download.from', { host: item.host }))
                )}
                <span
                  class="navegador-view__download-text"
                  {@attach fromAction(tooltip, () => origin)}
                >
                  {origin}
                </span>
              {/if}
              {#if item.status === 'saved' && item.savedTo}
                {const saved = $derived(
                  $currentLocale && t('navegador.download.savedIn', { folder: item.savedTo })
                )}
                <span
                  class="navegador-view__download-text"
                  {@attach fromAction(tooltip, () => saved)}
                >
                  {saved}
                </span>
              {/if}
              {#if item.status === 'rejected' || item.status === 'failed'}
                {const problem = $derived($currentLocale && t(downloadReasonKey(item.reason)))}
                <span
                  class="navegador-view__problem navegador-view__download-text"
                  {@attach fromAction(tooltip, () => problem)}
                >
                  {problem}
                </span>
              {/if}
              {#if item.status === 'ready' && item.alreadySavedIn}
                {const sourceId = $derived(item.alreadySavedIn)}
                <StatusBadge variant="neutral" size="sm">
                  {$currentLocale && t('navegador.download.alreadySaved')}
                </StatusBadge>
                <Button
                  size="sm"
                  variant="secondary"
                  aria-label={$currentLocale &&
                    t('navegador.download.showSourceNamed', { name: item.fileName })}
                  onclick={() => showSource(sourceId)}
                >
                  {$currentLocale && t('navegador.download.showSource')}
                </Button>
              {:else if item.status === 'ready'}
                {const state = $derived(saveState(item.id))}
                {const problem = $derived($currentLocale && saveProblem(item.id))}
                <Button
                  size="sm"
                  variant="secondary"
                  disabled={state === 'saved'}
                  loading={state === 'saving'}
                  aria-label={$currentLocale &&
                    t(
                      state === 'saved'
                        ? 'navegador.save.savedNamed'
                        : state === 'saving'
                          ? 'navegador.save.savingNamed'
                          : 'navegador.save.actionNamed',
                      { name: item.fileName }
                    )}
                  onclick={() => void navegadorStore.saveDownload(item.id)}
                >
                  {$currentLocale &&
                    t(
                      state === 'saved'
                        ? 'navegador.save.saved'
                        : state === 'saving'
                          ? 'navegador.save.saving'
                          : 'navegador.save.action'
                    )}
                </Button>
                {#if problem}
                  <span
                    class="navegador-view__problem navegador-view__download-text"
                    role="alert"
                    {@attach fromAction(tooltip, () => problem)}
                  >
                    {problem}
                  </span>
                {/if}
              {/if}
              <span class="navegador-view__row-end">
                <IconButton
                  size="sm"
                  variant="ghost"
                  label={$currentLocale && t('navegador.download.dismiss', { name: item.fileName })}
                  title={$currentLocale && t('navegador.download.dismiss', { name: item.fileName })}
                  onclick={() => navegadorStore.dismissDownload(item.id)}
                >
                  <ActionIcon name="close" size={14} />
                </IconButton>
              </span>
            </li>
          {/each}
        </ul>
      {/if}
    </section>
  {/if}
</div>

<style>
  .navegador-view {
    height: 100%;
    padding-inline: var(--space-4);
    padding-block-start: var(--space-4);
  }

  .navegador-view__bar {
    display: flex;
    align-items: center;
    gap: var(--space-2);
  }

  .navegador-view__save {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    margin-block-start: var(--space-2);
    min-width: 0;
  }

  .navegador-view__tabs {
    display: flex;
    align-items: center;
    gap: var(--space-1);
    margin-block-end: var(--space-2);
    min-width: 0;
  }

  .navegador-view__tab {
    display: flex;
    align-items: center;
    min-width: 0;
    max-width: 16rem;
    padding-inline-start: var(--space-3);
    border: 1px solid var(--color-hairline);
    border-radius: var(--radius-input);
    background: var(--color-surface-sunken);
    color: var(--color-text-secondary);
    font-size: var(--font-size-xs);
  }

  .navegador-view__tab--active {
    border-color: var(--color-accent);
    background: var(--color-surface);
    color: var(--color-text-primary);
  }

  .navegador-view__tab-label {
    min-width: 0;
    padding: 0;
    overflow: hidden;
    border: 0;
    background: none;
    color: inherit;
    font: inherit;
    text-align: start;
    text-overflow: ellipsis;
    white-space: nowrap;
    cursor: pointer;
  }

  /* Only the share of the bar; the field itself is Input. */
  .navegador-view__address {
    flex: 1;
    min-width: 0;
  }

  .navegador-view__status {
    display: flex;
    gap: var(--space-2);
    min-height: 1.5em;
    margin: 0;
    overflow: hidden;
    font-size: var(--font-size-xs);
    color: var(--color-text-secondary);
    white-space: nowrap;
    text-overflow: ellipsis;
  }

  .navegador-view__panel {
    flex: none;
    max-height: 30%;
    overflow-y: auto;
    padding: var(--space-3);
    margin-block-start: var(--space-2);
    border: 1px solid var(--color-hairline);
    border-radius: var(--radius-surface);
    background: var(--color-surface);
    font-size: var(--font-size-xs);
    color: var(--color-text-secondary);
  }

  .navegador-view__panel-head {
    display: flex;
    align-items: center;
    gap: var(--space-2);
  }

  .navegador-view__panel-title {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    color: var(--color-text-primary);
    white-space: nowrap;
    text-overflow: ellipsis;
  }

  .navegador-view__panel-subtitle {
    margin: var(--space-3) 0 var(--space-1);
    font-size: var(--font-size-xs);
    color: var(--color-text-primary);
  }

  .navegador-view__downloads-head {
    margin-block-start: var(--space-3);
  }

  .navegador-view__downloads-head .navegador-view__panel-subtitle {
    flex: 1;
    margin: 0;
  }

  .navegador-view__folder {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-2);
    margin: var(--space-1) 0 var(--space-2);
  }

  .navegador-view__folder code {
    overflow-wrap: anywhere;
    color: var(--color-text-primary);
  }

  .navegador-view__row-end {
    margin-inline-start: auto;
  }

  .navegador-view__facts {
    display: grid;
    grid-template-columns: max-content 1fr;
    gap: var(--space-1) var(--space-3);
    margin: var(--space-2) 0;
  }

  .navegador-view__facts dd {
    min-width: 0;
    margin: 0;
    overflow-wrap: anywhere;
    color: var(--color-text-primary);
  }

  .navegador-view__meta {
    margin: 0;
  }

  .navegador-view__preview {
    margin: var(--space-2) 0 0;
    padding-inline-start: var(--space-3);
    border-inline-start: 2px solid var(--color-hairline);
    overflow-wrap: anywhere;
    color: var(--color-text-primary);
  }

  .navegador-view__downloads {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
    margin: 0;
    padding: 0;
    list-style: none;
  }

  /* One line per download: the long texts shrink with an ellipsis (full text
     in the tooltip) and the dismiss button stays pinned at the end. */
  .navegador-view__downloads li {
    display: flex;
    flex-wrap: nowrap;
    align-items: center;
    gap: var(--space-2);
    min-width: 0;
  }

  .navegador-view__downloads li > * {
    flex-shrink: 0;
  }

  .navegador-view__downloads li > .navegador-view__download-text {
    flex: 0 1 auto;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .navegador-view__problem {
    color: var(--color-danger);
  }

  /* The page area and the sources drawer share a row: the drawer is never over
     the native webview, it takes its width from the placeholder. */
  .navegador-view__body {
    display: flex;
    flex: 1;
    gap: var(--space-2);
    min-height: 0;
  }

  /* The docked help chat (S2): a column beside the page, never over it. */
  .navegador-view__chat {
    display: flex;
    flex: 0 0 auto;
    min-width: 0;
    min-height: 0;
  }

  .navegador-view__chat[hidden] {
    display: none;
  }

  /* The help bubble's place (S1): fixed on the right edge, vertically centred. */
  .navegador-view__rail {
    display: flex;
    flex: 0 0 auto;
    align-items: center;
    justify-content: center;
    width: 28px;
  }

  /* Only marks where the native webview goes; the page is not DOM. */
  /* The page area and, over it, the PDF viewer (the native webview is hidden
     then). The placeholder inside keeps its own rect either way. */
  .navegador-view__stage {
    position: relative;
    display: flex;
    flex: 1;
    min-width: 0;
    min-height: 200px;
  }

  .navegador-view__page {
    flex: 1;
    min-width: 0;
    min-height: 200px;
    border: 1px solid var(--color-hairline);
    border-radius: var(--radius-surface);
    background: var(--color-surface-sunken);
  }
</style>
