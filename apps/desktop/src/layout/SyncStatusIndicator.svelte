<script lang="ts">
  import { fromAction } from 'svelte/attachments'
  /**
   * Cloud-sync status indicator for the AppShell statusbar (DESIGN §11).
   * Subscribes to the module-level SyncStore (fed by the `sync:status` Tauri
   * event) and renders a StatusBadge whose variant tracks the engine state.
   *
   * Renders NOTHING when the state is `disabled` (opt-in: the footer stays intact
   * for users who never enable sync). Clicking the badge opens Settings on its
   * Sincronización tab (`requestSettingsTab('sync')`, then `navigateActive`).
   */
  import { onMount, onDestroy } from 'svelte'
  import { formatDateTime, formatNumber, locale, t } from '$lib/i18n'
  import { workspace } from '$lib/workspace'
  import { requestSettingsTab } from '$lib/settings-tab-request'
  import { syncStore, badgeVariantForState } from '$lib/sync-store'
  import { accountSpaceWarning, describeSyncError, type SyncStatus } from '$lib/sync'
  import { tooltip, StatusBadge } from '@entropia/ui'

  let status = $state<SyncStatus>(syncStore.status)
  const unsubscribe = syncStore.subscribe((next) => {
    status = next
  })

  onMount(() => {
    // Idempotent: the store memoizes the bootstrap + listener attach.
    void syncStore.initialize()
  })

  onDestroy(() => {
    unsubscribe()
  })

  const currentLocale = locale
  const visible = $derived(status.state !== 'disabled')
  const clockWarning = $derived(
    status.clock_warning ||
      /reloj del dispositivo|clock[_ ]skew|device clock/i.test(status.message ?? '')
  )

  const spaceWarning = $derived(accountSpaceWarning(status))

  const variant = $derived(
    badgeVariantForState(
      status.state,
      status.conflicts,
      clockWarning,
      Boolean(status.storage_full || spaceWarning)
    )
  )

  const label = $derived.by(() => {
    $currentLocale
    if (status.conflicts > 0) return t('sync.statusbar.conflicts', { count: status.conflicts })
    if (clockWarning) return t('sync.statusbar.clockWarning')
    switch (status.state) {
      case 'syncing':
        return t('sync.statusbar.syncing')
      case 'offline':
        return t('sync.statusbar.offline')
      case 'error':
        return t('sync.statusbar.error')
      case 'idle':
      default:
        if (status.storage_full) return t('sync.statusbar.storageFull')
        if (spaceWarning) {
          return t(`sync.statusbar.space.${spaceWarning.level}`, { percent: spaceWarning.percent })
        }
        return t('sync.statusbar.idle')
    }
  })

  /**
   * Names the file the server refuses as too large plus the server limit, so
   * the tooltip says what is wrong instead of "Sin conexión" (S1). The size
   * formats like the Settings card's byte counts.
   */
  function describeOversized(notice: NonNullable<SyncStatus['oversized_blob']>): string {
    const size = formatBytes(notice.size_bytes)
    if (notice.limit_mb === null || notice.limit_mb === undefined) {
      return t('sync.statusbar.blobTooLargeUnknownLimit', { file: notice.file_name, size })
    }
    return t('sync.statusbar.blobTooLarge', {
      file: notice.file_name,
      size,
      limit: `${notice.limit_mb} MB`,
    })
  }

  function formatBytes(bytes: number): string {
    if (!Number.isFinite(bytes) || bytes <= 0) return '0 B'
    const units = ['B', 'KB', 'MB', 'GB', 'TB']
    const exp = Math.min(Math.floor(Math.log(bytes) / Math.log(1024)), units.length - 1)
    const value = bytes / 1024 ** exp
    return `${formatNumber(value, { minimumFractionDigits: exp === 0 ? 0 : 1, maximumFractionDigits: exp === 0 ? 0 : 1 })} ${units[exp]}`
  }

  const statusTooltip = $derived.by(() => {
    $currentLocale
    const lines: string[] = []
    lines.push(
      status.last_sync_at
        ? t('sync.statusbar.lastSync', { when: formatDateTime(status.last_sync_at) })
        : t('sync.statusbar.neverSynced')
    )
    if (status.pending > 0) lines.push(t('sync.statusbar.pending', { count: status.pending }))
    if (status.blobs_pending > 0)
      lines.push(t('sync.statusbar.blobsPending', { count: status.blobs_pending }))
    if (status.conflicts > 0)
      lines.push(t('sync.statusbar.conflictsTooltip', { count: status.conflicts }))
    if (status.oversized_blob) lines.push(describeOversized(status.oversized_blob))
    if (status.storage_full)
      lines.push(
        t('sync.statusbar.storageFullDetail', {
          count: status.storage_full.files,
          size: formatBytes(status.storage_full.bytes),
        })
      )
    if (spaceWarning)
      lines.push(
        t('sync.statusbar.spaceDetail', {
          used: formatBytes(spaceWarning.used),
          total: formatBytes(spaceWarning.total),
          percent: spaceWarning.percent,
        })
      )
    if (status.message) lines.push(describeSyncError(status.message))
    if (status.clock_warning) lines.push(t('sync.statusbar.clockWarning'))
    return lines.join('\n')
  })

  function openSyncSettings() {
    requestSettingsTab('sync')
    workspace.navigateActive({ name: 'settings' })
  }
</script>

{#if visible}
  <!-- Leading separator owned by the indicator so a `disabled` state renders
       NOTHING (no orphan `·`), per DESIGN §11. -->
  <span class="sync-indicator__sep" aria-hidden="true">·</span>
  <button
    type="button"
    class={['sync-indicator', { 'sync-indicator--syncing': status.state === 'syncing' }]}
    onclick={openSyncSettings}
    {@attach fromAction(tooltip, () => statusTooltip)}
    aria-label={`${t('sync.statusbar.openSettings')} — ${label}`}
  >
    <StatusBadge {variant} size="sm" class="sync-indicator__badge">{label}</StatusBadge>
  </button>
{/if}

<style>
  .sync-indicator {
    display: inline-flex;
    align-items: center;
    padding: 0;
    border: none;
    background: none;
    cursor: pointer;
    font: inherit;
    color: inherit;
  }

  /* Mirrors the existing `.statusbar__sep` opacity for visual consistency. */
  .sync-indicator__sep {
    opacity: 0.4;
  }

  :global(.sync-indicator__badge) {
    min-height: 18px;
    padding: 0 var(--space-2);
    font-size: calc(0.58rem + 3px);
    letter-spacing: var(--letter-spacing-tag);
  }

  /* Subtle motion while syncing (DESIGN §11: syncing → info with subtle motion). */
  .sync-indicator--syncing :global(.sync-indicator__badge) {
    animation: sync-indicator-pulse var(--duration-pulse) ease-in-out infinite;
  }

  @keyframes sync-indicator-pulse {
    0%,
    100% {
      opacity: 1;
    }
    50% {
      opacity: 0.55;
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .sync-indicator--syncing :global(.sync-indicator__badge) {
      animation: none;
    }
  }
</style>
