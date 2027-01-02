<script lang="ts">
  /**
   * A web page in a small floating window, so a link never takes the person
   * away from their screen. The page is a tab of the Navegador's own browser
   * (one native webview layer, see `createViewerSession`), so «Abrir en el
   * Navegador» shows the same page, already loaded and signed in.
   *
   * It sits bottom left: the native page draws above all HTML, and the help
   * bubble, its chat and the notifications live bottom right.
   */
  import { onDestroy, onMount, tick, untrack } from 'svelte'
  import { get } from 'svelte/store'
  import { ActionIcon, IconButton } from '@entropia/ui'
  import { locale, t } from '$lib/i18n'
  import {
    computeBounds,
    navegadorCloseTab,
    navegadorNavigate,
    navegadorNewTab,
    navegadorSession,
    navegadorState,
    type ViewerBounds,
  } from '$lib/navegador'
  import { overlayCovers } from '$lib/navegador-overlay'
  import { navegadorStore } from '$lib/navegador-store'
  import { MAX_TABS, activeTab, canOpenTab, hostOf } from '$lib/navegador-tabs'
  import { webPeek } from '$lib/web-peek'
  import { workspace } from '$lib/workspace'
  import { zoomFactor } from '$lib/zoom'

  let { url }: { url: string } = $props()

  const currentLocale = locale
  const instanceId = crypto.randomUUID()
  /** Same pace as the Navegador: catches moves and dialogs no event reveals. */
  const REMEASURE_MS = 200

  let page: HTMLDivElement | undefined = $state()
  let minimized = $state(false)
  let error = $state<string | null>(null)
  /** The browser tab this window opened; null until it exists. */
  let tab = $state<number | null>(null)
  let ownedPrivate = $state(false)
  let shown = false
  let lastSent = ''
  /** The Navegador takes the page over: leave its tab open. */
  let handedOver = false
  let gone = false

  const current = $derived(
    $navegadorStore.browser.tabs.find(
      (entry) =>
        entry.id === tab &&
        entry.id === $navegadorStore.browser.active &&
        entry.private === ownedPrivate
    )
  )
  /** Where the page really is, so a sign-in form can be trusted. */
  const host = $derived((tab !== null && hostOf(current?.url)) || hostOf(url) || url)

  function navegadorVisible(): boolean {
    const owner = workspace.navegadorOwnerId
    return owner !== null && workspace.visiblePaneIds.includes(owner)
  }

  function measure(): ViewerBounds | null {
    return page ? computeBounds(page.getBoundingClientRect(), get(zoomFactor)) : null
  }

  function fail(reason: unknown) {
    const message = reason instanceof Error ? reason.message : String(reason)
    error = t('navegador.error', { message })
  }

  async function load(address: string) {
    error = null
    minimized = false
    await tick()
    const bounds = measure()
    if (!bounds) return
    try {
      const result = await navegadorSession.show(instanceId, address, bounds, {
        beforeReveal: async () => {
          const state = await navegadorState()
          const expectedPrivate = state.private_only === true
          let target = activeTab(state)
          // A private-only system still needs a dedicated preview tab.
          if (
            target?.private !== expectedPrivate ||
            ((target.private || target.url) && target.id !== tab)
          ) {
            if (!canOpenTab(state.tabs.length))
              throw new Error(t('navegador.tabs.full', { max: MAX_TABS }))
            target = activeTab(await navegadorNewTab(expectedPrivate))
            if (state.tabs.some((entry) => entry.id === target?.id))
              throw new Error(t('navegador.tabs.new'))
          }
          if (!target || target.private !== expectedPrivate)
            throw new Error(t('navegador.tabs.new'))
          tab = target.id
          ownedPrivate = expectedPrivate
          return {
            tab: target.id,
            private: expectedPrivate,
            state: await navegadorNavigate(target.id, address),
          }
        },
      })
      shown = true
      lastSent = JSON.stringify(bounds)
      const state = result ?? (await navegadorState())
      const active = activeTab(state)
      if (active && tab === null && active.private === (state.private_only === true)) {
        ownedPrivate = active.private
        tab = active.id
      }
      navegadorStore.applyBrowser(state)
      // Closed while the page was still opening.
      if (gone) leave()
    } catch (reason) {
      fail(reason)
    }
  }

  /** Keeps the native page over its place, hidden while minimized or covered. */
  function sync() {
    if (tab === null) return
    const bounds = measure()
    const visible =
      !error &&
      !minimized &&
      !!current &&
      bounds !== null &&
      !overlayCovers(document.querySelector('[data-overlay-root]'), page)
    if (!visible) {
      if (shown) void navegadorSession.hide(instanceId).catch(fail)
      shown = false
      return
    }
    const key = JSON.stringify(bounds)
    if (shown && key === lastSent) return
    lastSent = key
    const moved = shown
      ? navegadorSession.setBounds(instanceId, bounds)
      : navegadorSession.show(instanceId, url, bounds, { tab, private: ownedPrivate })
    shown = true
    void moved.catch(fail)
  }

  /** Gives the page area back and closes the page, unless the Navegador has it. */
  function leave() {
    void navegadorSession.detach(instanceId)
    if (handedOver || tab === null) return
    // The backend replaces the last tab with a blank one: nothing keeps playing.
    void navegadorCloseTab(tab)
      .then((state) => navegadorStore.applyBrowser(state))
      .catch((reason) => console.warn('[web-peek] could not close the page:', reason))
  }

  function openInNavegador() {
    handedOver = true
    webPeek.set(null)
    // A tab of its own keeps this screen as it was; with no room, Back returns.
    if (workspace.openTab({ name: 'navegador' }) === null) {
      workspace.navigateActive({ name: 'navegador' })
    }
  }

  // Each request loads its page, also a second one while this is open.
  $effect(() => {
    const request = $webPeek
    if (request?.minimized) minimized = true
    else if (request) untrack(() => void load(request.url))
  })

  // The browser shows in one place: the Navegador on screen replaces this.
  const unsubscribe = workspace.subscribe(() => {
    if (!navegadorVisible()) return
    handedOver = true
    webPeek.set(null)
  })

  onMount(() => {
    void navegadorStore.startListening().catch((reason) => {
      console.warn('[web-peek] could not follow the browser:', reason)
    })
    const timer = window.setInterval(sync, REMEASURE_MS)
    window.addEventListener('resize', sync)
    return () => {
      window.clearInterval(timer)
      window.removeEventListener('resize', sync)
    }
  })

  onDestroy(() => {
    unsubscribe()
    gone = true
    leave()
  })
</script>

<section
  class={['web-peek', { 'web-peek--minimized': minimized }]}
  aria-label={$currentLocale && t('navegador.pageArea')}
>
  <header class="web-peek__head">
    <span class="web-peek__host">{host}</span>
    {#key $currentLocale}
      <IconButton
        size="xs"
        label={t('webPeek.openInNavegador')}
        title={t('webPeek.openInNavegador')}
        onclick={openInNavegador}
      >
        <ActionIcon name="browser" size={14} />
      </IconButton>
      <IconButton
        size="xs"
        label={t(minimized ? 'webPeek.restore' : 'webPeek.minimize')}
        title={t(minimized ? 'webPeek.restore' : 'webPeek.minimize')}
        onclick={() => {
          minimized = !minimized
          void tick().then(sync)
        }}
      >
        <ActionIcon name={minimized ? 'chevron-up' : 'chevron-down'} size={14} />
      </IconButton>
      <IconButton
        size="xs"
        label={t('webPeek.close')}
        title={t('webPeek.close')}
        onclick={() => webPeek.set(null)}
      >
        <ActionIcon name="close" size={14} />
      </IconButton>
    {/key}
  </header>
  {#if !minimized}
    <!-- Above the page's box: the native page would cover it. -->
    {#if error}
      <p class="web-peek__error" role="alert">{error}</p>
    {:else if tab !== null && current?.blocked}
      <p class="web-peek__error" role="alert">
        {$currentLocale && t('navegador.blocked', { reason: current.blocked })}
      </p>
    {/if}
    <div class="web-peek__page" bind:this={page}></div>
  {/if}
</section>

<style>
  .web-peek {
    position: fixed;
    left: var(--space-4);
    bottom: calc(var(--statusbar-height, 30px) + var(--space-3));
    z-index: var(--z-floating);
    display: flex;
    flex-direction: column;
    width: min(460px, calc(100vw - 32px));
    height: min(560px, calc(100vh - 140px));
    border: 1px solid var(--border-panel);
    border-radius: var(--radius-md);
    background: var(--surface-panel);
    box-shadow: var(--shadow-lg);
    overflow: hidden;
  }

  .web-peek--minimized {
    width: 280px;
    height: auto;
  }

  .web-peek__head {
    display: flex;
    align-items: center;
    gap: var(--space-1);
    padding: var(--space-2) var(--space-3);
    border-bottom: 1px solid var(--border-subtle);
    font-family: var(--font-ui);
    font-size: var(--font-size-sm);
    color: var(--color-text-primary);
  }

  .web-peek__host {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  /* The native page covers exactly this box. */
  .web-peek__page {
    flex: 1;
    min-height: 0;
  }

  .web-peek__error {
    margin: 0;
    padding: var(--space-4);
    font-family: var(--font-ui);
    font-size: var(--font-size-sm);
    color: var(--color-danger);
  }
</style>
