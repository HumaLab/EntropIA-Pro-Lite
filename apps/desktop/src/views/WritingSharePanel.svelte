<script lang="ts">
  import { onMount } from 'svelte'
  import { Button, IconButton, ActionIcon, Input, Panel, Select } from '@entropia/ui'
  import { t } from '$lib/i18n'
  import { describeSyncError, syncNow } from '$lib/sync'
  import { openExternalUrl } from '$lib/external-links'
  import { SETTINGS_KEYS, settingsGet, settingsSet } from '$lib/settings'
  import {
    listWebSites,
    needsConnection,
    publishChapter,
    type PublishedChapter,
    type WebSites,
  } from '$lib/entropia-web'
  import {
    listWritingShares,
    publishToHlab,
    shareWriting,
    unshareWriting,
    type PublishedPost,
    type WritingShare,
  } from '$lib/writing-publish'
  import type { ShareMode } from './WritingShareMenu.svelte'

  /**
   * What WritingShareMenu chose, one at a time: share a manuscript with another
   * account, publish it as a chapter of one of the person's own sites on
   * EntropIA Web, or send it to the hlab.com.ar blog (T-33). Opens under the
   * writing bar, like the export notice. The view mounts it anew for each
   * manuscript and mode.
   */

  interface Props {
    mode: ShareMode
    documentId: string
    title: string
    /** Renders the article body at the moment of sending. */
    articleHtml: () => Promise<string>
    onclose: () => void
  }

  let { mode, documentId, title, articleHtml, onclose }: Props = $props()

  /** `undefined` while loading, `null` when the server cannot share. */
  let share = $state<WritingShare | null | undefined>(undefined)
  let shareSupported = $state(true)
  let shareError = $state('')
  let email = $state('')
  let busy = $state(false)

  const NEW_SITE = 'new'
  let webSites = $state<WebSites | null>(null)
  let target = $state('')
  let newSite = $state('')
  let connecting = $state(false)
  /** The site does not know this computer yet (or forgot it). */
  let disconnected = $state(false)
  /** Just approved in the browser: says so, and what comes next. */
  let justConnected = $state(false)
  let chapter = $state<PublishedChapter | null>(null)
  let siteError = $state('')

  const siteOptions = $derived([
    ...(webSites?.sitios ?? []).map((site) => ({ value: String(site.id), label: site.titulo })),
    { value: NEW_SITE, label: t('writing.siteNew') },
  ])

  let hasKey = $state(false)
  let key = $state('')
  let published = $state<PublishedPost | null>(null)
  let publishError = $state('')

  async function loadShares() {
    try {
      const shares = await listWritingShares()
      shareSupported = shares !== null
      share = shares?.find((entry) => entry.document_id === documentId) ?? null
    } catch (error) {
      share = null
      shareError = describeSyncError(error) || t('writing.shareNeedsSync')
    }
  }

  async function loadKey() {
    try {
      hasKey = Boolean(await settingsGet(SETTINGS_KEYS.HLAB_PUBLISH_KEY))
    } catch {
      hasKey = false
    }
  }

  onMount(() => {
    if (mode === 'site') void runSite(checkSites)
    else if (mode === 'share') void loadShares()
    else void loadKey()
  })

  async function run(action: () => Promise<void>, onError: (message: string) => void) {
    if (busy) return
    busy = true
    try {
      await action()
    } catch (error) {
      onError(error instanceof Error ? error.message : String(error))
    } finally {
      busy = false
    }
  }

  function add() {
    const address = email.trim()
    if (!address) return
    shareError = ''
    // A document the server has never seen cannot be shared: sync first.
    return run(
      async () => {
        await syncNow()
        share = await shareWriting(documentId, address)
        email = ''
      },
      (message) => (shareError = describeSyncError(message) || message)
    )
  }

  function remove(address: string) {
    shareError = ''
    return run(
      async () => {
        await unshareWriting(documentId, address)
        await loadShares()
      },
      (message) => (shareError = describeSyncError(message) || message)
    )
  }

  async function loadSites(onConnecting?: () => void) {
    const sites = await listWebSites(documentId, onConnecting)
    const sent = sites.sitios.find((site) => site.tiene_documento) ?? sites.sitios[0]
    webSites = sites
    target = sent ? String(sent.id) : NEW_SITE
    if (!sent) newSite = title
    disconnected = false
  }

  /** On opening: never sends the person to the browser without their click. */
  async function checkSites() {
    try {
      await loadSites()
    } catch (error) {
      if (!needsConnection(error)) throw error
      disconnected = true
    }
  }

  async function connect() {
    await loadSites(() => (connecting = true))
    justConnected = true
  }

  function runSite(action: () => Promise<void>) {
    siteError = ''
    return run(
      async () => {
        try {
          await action()
        } finally {
          connecting = false
        }
      },
      (message) =>
        (siteError = message.includes('entropia_web_connect_timeout')
          ? t('writing.siteConnectTimeout')
          : message)
    )
  }

  function sendToSite() {
    chapter = null
    justConnected = false
    return runSite(async () => {
      chapter = await publishChapter(
        documentId,
        title,
        await articleHtml(),
        target === NEW_SITE ? { newSite: newSite.trim() } : { siteId: Number(target) },
        () => (connecting = true)
      )
      // A site created by this send is now one to choose, not to create again.
      // The chapter already arrived: a failed refresh only means choosing anew.
      await loadSites().catch(() => (webSites = null))
    })
  }

  function saveKey() {
    publishError = ''
    return run(
      async () => {
        await settingsSet(SETTINGS_KEYS.HLAB_PUBLISH_KEY, key.trim())
        key = ''
        hasKey = true
      },
      (message) => (publishError = message)
    )
  }

  function publish() {
    publishError = ''
    published = null
    return run(
      async () => {
        published = await publishToHlab(documentId, title, await articleHtml())
      },
      (message) => {
        // A rejected key is asked for again rather than reported forever.
        if (message.includes('hlab_key_rejected') || message.includes('hlab_key_missing')) {
          hasKey = false
        }
        publishError = message.replace(/^hlab_[a-z_]+: /, '')
      }
    )
  }
</script>

<Panel padding="md">
  <div class="share-panel">
    <IconButton size="sm" variant="ghost" label={t('sync.notif.close')} onclick={onclose}>
      <ActionIcon name="close" size={14} />
    </IconButton>

    {#if mode === 'share'}
      <section>
        <h3>{t('writing.shareTitle')}</h3>
        {#if !shareSupported}
          <p class="share-panel__hint">{t('writing.shareUnavailable')}</p>
        {:else if share && !share.is_owner}
          <p>{t('writing.shareFrom', { email: share.owner_email })}</p>
          {#each share.members as member (member)}
            <!-- A member sees only themselves to remove: leaving keeps the copy. -->
            <Button variant="ghost" size="sm" disabled={busy} onclick={() => remove(member)}>
              {t('writing.shareLeave')}
            </Button>
          {/each}
        {:else}
          <p class="share-panel__hint">{t('writing.shareHint')}</p>
          {#if share}
            <ul>
              {#each share.members as member (member)}
                <li>
                  {member}
                  <Button variant="ghost" size="sm" disabled={busy} onclick={() => remove(member)}>
                    {t('writing.shareRemove')}
                  </Button>
                </li>
              {/each}
            </ul>
          {/if}
          <div class="share-panel__row">
            <Input type="email" bind:value={email} label={t('writing.shareEmail')} />
            <Button size="sm" disabled={busy || !email.trim()} onclick={add}>
              {t('writing.shareAdd')}
            </Button>
          </div>
        {/if}
        {#if shareError}<p class="share-panel__error" role="alert">{shareError}</p>{/if}
      </section>
    {:else if mode === 'site'}
      <section>
        <h3>{t('writing.siteTitle')}</h3>
        {#if webSites}
          {#if justConnected}
            <p class="share-panel__notice" role="status">
              <ActionIcon name="circle-check" size={20} />
              <span>
                <strong>{t('writing.siteConnected', { email: webSites.cuenta })}</strong>
                {t('writing.siteConnectedNext')}
              </span>
            </p>
          {/if}
          <p class="share-panel__hint">{t('writing.siteHint')}</p>
          <div class="share-panel__row">
            <Select
              label={t('writing.siteChoose')}
              bind:value={target}
              options={siteOptions}
              block
            />
            {#if target === NEW_SITE}
              <Input bind:value={newSite} label={t('writing.siteNewName')} />
            {/if}
            <Button
              size="sm"
              disabled={busy || (target === NEW_SITE && !newSite.trim())}
              onclick={sendToSite}
            >
              <ActionIcon name={busy ? 'loader' : 'send'} size={14} />
              {t('writing.siteSend')}
            </Button>
          </div>
          {#if !justConnected}
            <p class="share-panel__hint">{t('writing.siteAccount', { email: webSites.cuenta })}</p>
          {/if}
        {:else if disconnected}
          <p class="share-panel__hint">{t('writing.siteConnectHint')}</p>
          <Button size="sm" disabled={busy} onclick={() => runSite(connect)}>
            <ActionIcon name={busy ? 'loader' : 'link'} size={14} />
            {t('writing.siteConnect')}
          </Button>
        {:else if busy}
          <p class="share-panel__hint" role="status">{t('writing.siteChecking')}</p>
        {:else}
          <Button size="sm" variant="ghost" onclick={() => runSite(checkSites)}>
            <ActionIcon name="refresh" size={14} />
            {t('writing.retrySave')}
          </Button>
        {/if}
        {#if connecting}
          <p class="share-panel__notice" role="status">
            <ActionIcon name="external-link" size={20} />
            <span>{t('writing.siteConnecting')}</span>
          </p>
        {/if}
        {#if chapter}
          <p role="status">
            {t(chapter.publicado ? 'writing.siteDoneLive' : 'writing.siteDoneHidden', {
              site: chapter.sitio,
            })}
            <Button variant="ghost" size="sm" onclick={() => openExternalUrl(chapter!.url)}>
              <ActionIcon name="external-link" size={14} />
              {t('writing.siteOpen')}
            </Button>
          </p>
        {/if}
        {#if siteError}<p class="share-panel__error" role="alert">{siteError}</p>{/if}
      </section>
    {:else}
      <section>
        <h3>{t('writing.publishTitle')}</h3>
        <p class="share-panel__hint">{t('writing.publishHint')}</p>
        {#if hasKey}
          <Button size="sm" disabled={busy} onclick={publish}>
            <ActionIcon name={busy ? 'loader' : 'send'} size={14} />
            {t('writing.publishSend')}
          </Button>
        {:else}
          <div class="share-panel__row">
            <Input type="password" bind:value={key} label={t('writing.publishKey')} />
            <Button size="sm" disabled={busy || !key.trim()} onclick={saveKey}>
              {t('writing.publishSaveKey')}
            </Button>
          </div>
        {/if}
        {#if published}
          <p role="status">
            {t('writing.publishDone')}
            <Button variant="ghost" size="sm" onclick={() => openExternalUrl(published!.admin_url)}>
              <ActionIcon name="external-link" size={14} />
              {t('writing.publishOpenAdmin')}
            </Button>
          </p>
        {/if}
        {#if publishError}<p class="share-panel__error" role="alert">{publishError}</p>{/if}
      </section>
    {/if}
  </div>
</Panel>

<style>
  .share-panel {
    position: relative;
  }

  .share-panel > :global(button:first-child) {
    position: absolute;
    top: 0;
    right: 0;
  }

  /* The close button is pinned to the panel's top-right corner, over the
     heading: it keeps the button's 28px plus a gap clear of it. */
  h3 {
    margin: 0 0 var(--space-2);
    padding-inline-end: calc(28px + var(--space-2));
    font-size: var(--font-size-md);
  }

  ul {
    margin: 0 0 var(--space-2);
    padding: 0;
    list-style: none;
  }

  .share-panel__row {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-end;
    gap: var(--space-2);
  }

  .share-panel__row > :global(:first-child) {
    flex: 1 1 12rem;
    min-width: 0;
  }

  .share-panel__hint {
    margin: 0 0 var(--space-2);
    color: var(--color-text-secondary);
    font-size: var(--font-size-xs);
  }

  .share-panel__notice {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    margin: var(--space-2) 0;
    padding: var(--space-2) var(--space-3);
    border-radius: var(--radius-control);
    background: var(--color-success-soft);
  }

  .share-panel__notice > :global(svg) {
    flex: none;
    color: var(--color-success);
  }

  .share-panel__error {
    color: var(--color-danger);
  }
</style>
