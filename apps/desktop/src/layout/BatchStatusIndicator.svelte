<script lang="ts">
  /**
   * Batch-queue status indicator for the AppShell statusbar.
   * Subscribes to the module-level BatchStore (fed by the `processing:changed`
   * Tauri event plus bounded polling while work is active) and renders a
   * StatusBadge whose variant tracks queue pressure.
   *
   * Renders NOTHING when the queue is uninitialized and idle (opt-in: the
   * footer stays intact for users who never run batches). Clicking the badge
   * opens Configuración directly on the batch tab via a focus request.
   */
  import { onDestroy, onMount } from 'svelte'
  import { locale, t } from '$lib/i18n'
  import { workspace } from '$lib/workspace'
  import { batchStore, isDraftBatch, type BatchGlobalSummary } from '$lib/batch-processing'
  import {
    bibliographyDerivedProgress,
    writingZotero,
    type BibliographyCurrentTask,
    type BibliographyDerivedProgress,
  } from '$lib/writing-zotero'
  import { requestSettingsTab } from '$lib/settings-tab-request'
  import { StatusBadge } from '@entropia/ui'

  let summary = $state<BatchGlobalSummary>(batchStore.snapshot())

  // P3: while the derived backlog of a library sync (fichas and pasajes)
  // still holds work, the footer says so compactly — with the real counts,
  // not a generic "running". Blocked work is counted separately: parked on
  // the owner is not progress.
  let bibliography = $state<BibliographyDerivedProgress | null>(null)
  // The derived unit running right now: its page counter is what shows one
  // huge attachment still moving while the two subject counts stand still.
  let currentWork = $state<BibliographyCurrentTask | null>(null)
  const unsubscribeZotero = writingZotero.subscribe((next) => {
    const status = next.bibliographyProgress?.status ?? null
    const derived = status ? bibliographyDerivedProgress(status) : null
    bibliography = derived && derived.remaining > 0 ? derived : null
    currentWork = bibliography !== null ? (status?.current ?? null) : null
  })

  // Which batch work the footer has already reacted to. A bibliography sync
  // admitted after startup carries a backlog this session never requested,
  // so the follower is asked again whenever the active set changes — never
  // on every refresh of the same set.
  let seenActiveIds: string | null = null
  const unsubscribe = batchStore.subscribe((next) => {
    summary = next
    const ids = next.active
      .map((batch) => batch.id)
      .sort()
      .join(',')
    if (seenActiveIds === null) {
      seenActiveIds = ids
      return
    }
    if (ids !== seenActiveIds) {
      seenActiveIds = ids
      void writingZotero.followBibliographyBacklog()
      return
    }
    // While the backlog is parked `blocked`, the configuration resume that
    // frees it has no user batch to activate: its first committed unit
    // announces itself through the queue alone. A refresh of the parked
    // snapshot is therefore one cheap status read that either finds the
    // resumed work (the follower goes live again) or finds the same parked
    // counts and stops.
    if (bibliography && bibliography.remainingActive === 0 && bibliography.blocked > 0) {
      void writingZotero.followBibliographyBacklog()
    }
  })

  onMount(() => {
    // Idempotent: the store memoizes the bootstrap + listener attach.
    void batchStore.initialize()
    // Restart-safe: a derived backlog still draining after an app restart was
    // never requested in this session, so the footer asks for it here.
    void writingZotero.followBibliographyBacklog()
  })

  onDestroy(() => {
    unsubscribe()
    unsubscribeZotero()
  })

  const currentLocale = locale
  // A draft waits for «Empezar»: nothing is processing yet.
  const activeCount = $derived(summary.active.filter((batch) => !isDraftBatch(batch)).length)
  const failedCount = $derived(summary.active.reduce((sum, batch) => sum + batch.failedUnits, 0))
  // Only blocked work left: nothing moves by itself, so the badge stops
  // pulsing and wears the attention styling the footer already uses for
  // work that needs the owner.
  const parkedBibliography = $derived(
    bibliography !== null && bibliography.remainingActive === 0 && bibliography.blocked > 0
  )
  const visible = $derived(
    summary.init !== null && (activeCount > 0 || failedCount > 0 || bibliography !== null)
  )

  const label = $derived.by(() => {
    $currentLocale
    const derived = bibliography
    // An extraction mid-OCR carries its own page counter; kinds without
    // pages never borrow it.
    const ocr = currentWork && currentWork.pagesTotal > 0 ? currentWork : null
    // §2.6 / S5: when EVERY remaining unit is parked by the pull-before-pay
    // gate the footer says why in one sentence instead of showing counters that
    // cannot move. While anything else is still queued or running the counters
    // stay: the work is moving, only part of it waits.
    if (derived && derived.waiting > 0 && derived.remainingActive === derived.waiting) {
      return t('batch.statusBibliographyWaitingSync')
    }
    if (derived && derived.remainingActive > 0) {
      const counts = {
        worksDone: derived.worksDone,
        worksTotal: derived.worksTotal,
        passagesDone: derived.passagesDone,
        passagesTotal: derived.passagesTotal,
      }
      if (derived.blocked > 0) {
        return ocr
          ? t('batch.statusBibliographyWaitingOcr', {
              ...counts,
              pagesDone: ocr.pagesDone,
              pagesTotal: ocr.pagesTotal,
              blocked: derived.blocked,
            })
          : t('batch.statusBibliographyWaiting', { ...counts, blocked: derived.blocked })
      }
      return ocr
        ? t('batch.statusBibliographyOcr', {
            ...counts,
            pagesDone: ocr.pagesDone,
            pagesTotal: ocr.pagesTotal,
          })
        : t('batch.statusBibliography', counts)
    }
    if (failedCount > 0) return t('batch.statusAttention', { count: failedCount })
    if (derived && derived.blocked > 0) {
      return t('batch.statusBibliographyBlocked', {
        blocked: derived.blocked,
        reason: derived.blockedReason,
      })
    }
    if (activeCount > 0) return t('batch.statusRunning', { count: activeCount })
    return t('batch.statusIdle')
  })

  function openBatchTab(): void {
    requestSettingsTab('batch')
    batchStore.requestFocus(summary.active[0]?.id ?? null)
    workspace.navigateActive({ name: 'settings' })
  }
</script>

{#if visible}
  <span class="batch-indicator__sep" aria-hidden="true">·</span>
  <button
    type="button"
    class={[
      'batch-indicator',
      { 'batch-indicator--running': failedCount === 0 && !parkedBibliography },
    ]}
    onclick={openBatchTab}
    aria-label={`${t('batch.openBatchTab')} — ${label}`}
  >
    <StatusBadge
      variant={failedCount > 0 || parkedBibliography ? 'danger' : 'info'}
      size="sm"
      class="batch-indicator__badge"
    >
      {label}
    </StatusBadge>
  </button>
{/if}

<style>
  .batch-indicator {
    display: inline-flex;
    align-items: center;
    padding: 0;
    border: none;
    background: none;
    cursor: pointer;
    font: inherit;
    color: inherit;
  }

  .batch-indicator__sep {
    opacity: 0.4;
  }

  :global(.batch-indicator__badge) {
    min-height: 18px;
    padding: 0 var(--space-2);
    font-size: calc(0.58rem + 3px);
    letter-spacing: var(--letter-spacing-tag);
  }

  .batch-indicator--running :global(.batch-indicator__badge) {
    animation: batch-indicator-pulse var(--duration-pulse) ease-in-out infinite;
  }

  @keyframes batch-indicator-pulse {
    0%,
    100% {
      opacity: 1;
    }
    50% {
      opacity: 0.55;
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .batch-indicator--running :global(.batch-indicator__badge) {
      animation: none;
    }
  }
</style>
