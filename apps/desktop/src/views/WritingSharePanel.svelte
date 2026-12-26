<script lang="ts" module>
  /** The mail of the account connected last, to offer it for the other one. */
  let knownEmail = ''
</script>

<script lang="ts">
  import { onDestroy, onMount } from 'svelte'
  import { Button, IconButton, ActionIcon, Input, Panel, ProgressBar, Select } from '@entropia/ui'
  import { t } from '$lib/i18n'
  import {
    DEFAULT_SYNC_SERVER_URL,
    describeSyncError,
    syncLogin,
    syncNow,
    syncRegisterAccount,
  } from '$lib/sync'
  import { syncAndWait, syncStore } from '$lib/sync-store'
  import { openExternalUrl } from '$lib/external-links'
  import { SETTINGS_KEYS, settingsGet, settingsSet } from '$lib/settings'
  import {
    listWebSites,
    needsConnection,
    openApprovalPage,
    publishChapter,
    sendingLabel,
    sendingPercent,
    webSending,
    whileSending,
    type ChapterTarget,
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
    /** Moves on to the other thing the paper plane does. */
    onmode: (mode: ShareMode) => void
  }

  let { mode, documentId, title, articleHtml, onclose, onmode }: Props = $props()

  /** `undefined` while loading, `null` when the server cannot share. */
  let share = $state<WritingShare | null | undefined>(undefined)
  let shareSupported = $state(true)
  let shareError = $state('')
  let email = $state('')
  let busy = $state(false)

  /** Sharing goes through EntropIA Cloud: without an account, that comes first. */
  let syncStatus = $state(syncStore.status)
  const unsubscribeSync = syncStore.subscribe((next) => (syncStatus = next))
  const cloudConnected = $derived(syncStatus.state !== 'disabled')
  let cloudEmail = $state(knownEmail)
  let cloudPassword = $state('')
  let cloudReady = $state(false)
  /** The document is on its way to the server, which the share waits for. */
  let uploading = $state(false)
  /** The mail it was just shared with, to say so and offer what comes next. */
  let sharedWith = $state('')
  /** With «Todo», the first sync takes the whole archive up, not just this document. */
  const FIRST_SYNC_MS = 60 * 60 * 1000

  const NEW_SITE = 'new'
  let webSites = $state<WebSites | null>(null)
  let target = $state('')
  let newSite = $state('')
  /** The chosen site already has this manuscript: sending updates it there. */
  const alreadyThere = $derived(
    webSites?.sitios.some((site) => String(site.id) === target && site.tiene_documento) ?? false
  )
  let connecting = $state(false)
  /** This manuscript on its way, also when the panel was closed and opened again. */
  const ownSending = $derived(
    $webSending?.kind === 'writing' && $webSending.id === documentId ? $webSending : null
  )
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
    if (!cloudConnected) return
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
    else if (mode === 'share') void syncStore.initialize().then(loadShares)
    else void loadKey()
  })

  onDestroy(() => unsubscribeSync())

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

  /** Creates the account (or enters with the one there is) and stays connected. */
  function connectCloud(create: boolean) {
    const address = cloudEmail.trim()
    shareError = ''
    return run(
      async () => {
        if (create) await syncRegisterAccount(DEFAULT_SYNC_SERVER_URL, address, cloudPassword)
        await syncLogin(DEFAULT_SYNC_SERVER_URL, address, cloudPassword)
        cloudPassword = ''
        knownEmail = address
        cloudReady = true
        syncStore.setStatus({ ...syncStore.status, state: 'idle' })
        await loadShares()
      },
      (message) => (shareError = describeSyncError(message))
    )
  }

  /**
   * The server can only share a document it already has: if not, sync and retry,
   * also when that sync fails, because the document may have gone up before it did.
   * The text is the one `sync_writing_share` answers with (`sync/commands.rs`).
   */
  async function shareOnceUploaded(address: string): Promise<WritingShare> {
    let syncError: unknown = null
    // Two syncs: one already running may have started before this document.
    for (let syncs = 0; ; syncs += 1) {
      try {
        return await shareWriting(documentId, address)
      } catch (error) {
        const missing = /todavía no llegó al servidor/.test(
          error instanceof Error ? error.message : String(error)
        )
        // Only a missing document is explained better by the sync that failed.
        if (missing && syncError) throw syncError
        if (!missing || syncs === 2) throw error
      }
      uploading = true
      await syncAndWait(FIRST_SYNC_MS).catch((error) => (syncError = error))
    }
  }

  function add() {
    const address = email.trim()
    if (!address) return
    shareError = ''
    sharedWith = ''
    return run(
      async () => {
        try {
          share = await shareOnceUploaded(address)
        } finally {
          uploading = false
        }
        sharedWith = address
        email = ''
        // The other person gets the latest edits, not only what was up there.
        void syncNow().catch(() => undefined)
      },
      (message) =>
        (shareError = message.includes('no existe una cuenta con ese email')
          ? t('writing.shareNoAccount', { email: address })
          : describeSyncError(message))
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

  async function loadSites(onConnecting?: () => void, newAccount = false) {
    const sites = await listWebSites(documentId, onConnecting, newAccount)
    const sent = sites.sitios.find((site) => site.tiene_documento) ?? sites.sitios[0]
    webSites = sites
    knownEmail = sites.cuenta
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

  /** While it waits, the buttons bring the window back, on either page. */
  function connect(newAccount: boolean) {
    if (connecting) return openApprovalPage(newAccount)
    return runSite(async () => {
      await loadSites(() => (connecting = true), newAccount)
      justConnected = true
    })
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
      const destination: ChapterTarget =
        target === NEW_SITE ? { newSite: newSite.trim() } : { siteId: Number(target) }
      chapter = await whileSending(
        { kind: 'writing', id: documentId, name: title },
        async (update) =>
          publishChapter(documentId, title, await articleHtml(), destination, () => {
            connecting = true
            update({ connecting: true })
          })
      )
      // A site created by this send is now one to choose, not to create again.
      // The chapter already arrived: a failed refresh only means choosing anew.
      await loadSites().catch(() => (webSites = null))
    })
  }

  /** Back to the form, to send a later version or to another site. */
  function sendAgain() {
    chapter = null
    if (!webSites) void runSite(checkSites)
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
      <div>
        <h3>{t('writing.shareTitle')}</h3>
        <p class="share-panel__hint">{t('writing.shareHint')}</p>
      </div>
      <section>
        {#if !cloudConnected}
          <p class="share-panel__hint">{t('writing.cloudNeeded')}</p>
          <div class="share-panel__field">
            <Input type="email" bind:value={cloudEmail} label={t('writing.cloudEmail')} />
          </div>
          <div class="share-panel__field">
            <Input
              type="password"
              bind:value={cloudPassword}
              label={t('sync.card.passwordLabel')}
              placeholder={t('sync.card.passwordPlaceholder')}
            />
          </div>
          <p class="share-panel__hint">{t('writing.cloudUploads')}</p>
          <div class="share-panel__actions">
            <Button
              size="sm"
              disabled={busy || !cloudEmail.trim() || cloudPassword.length < 10}
              onclick={() => connectCloud(true)}
            >
              {t('writing.cloudCreate')}
            </Button>
            <Button
              variant="secondary"
              size="sm"
              disabled={busy || !cloudEmail.trim() || !cloudPassword}
              onclick={() => connectCloud(false)}
            >
              {t('writing.cloudLogin')}
            </Button>
          </div>
        {:else if !shareSupported}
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
          {#if sharedWith}
            <div class="share-panel__notice" role="status">
              <ActionIcon name="circle-check" size={20} />
              <strong>{t('writing.shareDone', { email: sharedWith })}</strong>
            </div>
          {:else if cloudReady}
            <div class="share-panel__notice" role="status">
              <ActionIcon name="circle-check" size={20} />
              <strong>{t('writing.cloudReady')}</strong>
            </div>
          {/if}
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
          {#if uploading}
            <p class="share-panel__hint share-panel__waiting" role="status">
              {t('writing.shareUploading')}
            </p>
          {/if}
          {#if sharedWith}
            <Button variant="link" onclick={() => onmode('site')}>
              {t('writing.shareThenPublish')}
            </Button>
          {/if}
        {/if}
        {#if shareError}<p class="share-panel__error" role="alert">{shareError}</p>{/if}
      </section>
    {:else if mode === 'site'}
      <div>
        <h3>{t('writing.siteTitle')}</h3>
        <p class="share-panel__hint">{t('writing.siteHint')}</p>
        {#if webSites}
          <p class="share-panel__hint share-panel__account">
            <ActionIcon name="circle-check" size={16} />
            {t('writing.siteAccount', { email: webSites.cuenta })}
          </p>
        {/if}
      </div>
      <section>
        {#if chapter}
          <div class="share-panel__notice" role="status">
            <ActionIcon name="circle-check" size={20} />
            <div>
              <strong>{t('writing.siteDone', { site: chapter.sitio })}</strong>
              <p>{t(chapter.publicado ? 'writing.siteDoneLive' : 'writing.siteDoneHidden')}</p>
            </div>
          </div>
          <div class="share-panel__actions">
            <Button size="sm" onclick={() => openExternalUrl(chapter!.url)}>
              <ActionIcon name="external-link" size={14} />
              {t('writing.siteOpen')}
            </Button>
            <Button variant="ghost" size="sm" disabled={busy} onclick={sendAgain}>
              {t('writing.siteAgain')}
            </Button>
          </div>
          <Button variant="link" onclick={() => onmode('share')}>
            {t('writing.publishThenShare')}
          </Button>
        {:else if webSites}
          {#if justConnected}
            <div class="share-panel__notice" role="status">
              <ActionIcon name="circle-check" size={20} />
              <strong>{t('writing.siteConnected')}</strong>
            </div>
          {/if}
          <div class="share-panel__field">
            <span class="share-panel__label" aria-hidden="true">{t('writing.siteChoose')}</span>
            <Select
              label={t('writing.siteChoose')}
              bind:value={target}
              options={siteOptions}
              block
            />
          </div>
          {#if target === NEW_SITE}
            <div class="share-panel__field">
              <Input bind:value={newSite} label={t('writing.siteNewName')} />
            </div>
          {:else if alreadyThere}
            <p class="share-panel__hint">{t('writing.siteUpdates')}</p>
          {/if}
          <Button
            size="sm"
            disabled={busy || (target === NEW_SITE && !newSite.trim())}
            onclick={sendToSite}
          >
            <ActionIcon name={busy ? 'loader' : 'send'} size={14} />
            {t('writing.siteSend')}
          </Button>
          {#if ownSending && !ownSending.connecting}
            {const percent = $derived(sendingPercent(ownSending))}
            <div class="share-panel__progress" role="status">
              <p class="share-panel__hint">{sendingLabel(ownSending)}</p>
              <ProgressBar
                size="sm"
                value={percent ?? 0}
                indeterminate={percent === null || percent === 100}
                label={sendingLabel(ownSending)}
              />
            </div>
          {/if}
        {:else if disconnected}
          {#if !connecting}
            <p class="share-panel__hint">{t('writing.siteConnectHint')}</p>
          {/if}
          <div class="share-panel__actions">
            <Button size="sm" disabled={busy && !connecting} onclick={() => connect(true)}>
              {t('writing.cloudCreate')}
            </Button>
            <Button
              variant="secondary"
              size="sm"
              disabled={busy && !connecting}
              onclick={() => connect(false)}
            >
              {t('writing.cloudLogin')}
            </Button>
          </div>
        {:else if busy}
          <p class="share-panel__hint" role="status">{t('writing.siteChecking')}</p>
        {:else}
          <Button size="sm" variant="ghost" onclick={() => runSite(checkSites)}>
            <ActionIcon name="refresh" size={14} />
            {t('writing.retrySave')}
          </Button>
        {/if}
        {#if connecting}
          <p class="share-panel__hint share-panel__waiting" role="status">
            {t('writing.siteConnecting')}
          </p>
        {/if}
        {#if siteError}<p class="share-panel__error" role="alert">{siteError}</p>{/if}
      </section>
    {:else}
      <div>
        <h3>{t('writing.publishTitle')}</h3>
        <p class="share-panel__hint">{t('writing.publishHint')}</p>
      </div>
      <section>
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
  .share-panel__progress {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
  }

  /* What this is on the left, what to do on the right; stacked once each
     column would get less than 18rem. The end padding keeps both clear of the
     close button pinned to the corner (its 28px plus a gap). */
  .share-panel {
    position: relative;
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(min(100%, 18rem), 1fr));
    gap: var(--space-4) var(--space-8);
    padding-inline-end: calc(28px + var(--space-2));
  }

  .share-panel > :global(button:first-child) {
    position: absolute;
    top: 0;
    right: 0;
  }

  h3 {
    margin: 0 0 var(--space-2);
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

  .share-panel__field {
    display: flex;
    flex-direction: column;
    margin-bottom: var(--space-3);
  }

  .share-panel__label {
    display: block;
    margin-bottom: var(--space-1);
    font-size: var(--font-size-sm);
    font-weight: 500;
  }

  .share-panel__actions {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-2);
  }

  .share-panel__hint {
    margin: 0 0 var(--space-3);
    color: var(--color-text-secondary);
    font-size: var(--font-size-sm);
    line-height: var(--line-height-base);
  }

  .share-panel__account {
    display: flex;
    align-items: center;
    gap: var(--space-1);
    margin: 0;
    overflow-wrap: anywhere;
  }

  .share-panel__waiting {
    margin: var(--space-3) 0 0;
  }

  .share-panel__notice {
    display: flex;
    align-items: flex-start;
    gap: var(--space-2);
    margin-bottom: var(--space-3);
    padding: var(--space-3);
    border-radius: var(--radius-control);
    background: var(--color-success-soft);
    font-size: var(--font-size-sm);
    line-height: var(--line-height-base);
  }

  .share-panel__notice p {
    margin: 0;
  }

  .share-panel__notice > :global(svg),
  .share-panel__account > :global(svg) {
    flex: none;
    color: var(--color-success);
  }

  .share-panel__error {
    margin: var(--space-3) 0 0;
    color: var(--color-danger);
  }
</style>
