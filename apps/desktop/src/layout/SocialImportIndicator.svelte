<script lang="ts">
  import { fromAction } from 'svelte/attachments'
  /**
   * The import of posts and comments, in the footer: it keeps going when the
   * person leaves the collection, so they can see it and go back to it.
   */
  import { locale, t } from '$lib/i18n'
  import { socialImportProgress } from '$lib/social-import'
  import { workspace } from '$lib/workspace'
  import { StatusBadge, tooltip } from '@entropia/ui'

  const currentLocale = locale
  const label = $derived.by(() => {
    $currentLocale
    const progress = $socialImportProgress
    return progress
      ? t('collection.social.footer', {
          done: progress.done,
          total: progress.total,
          name: progress.collectionName,
        })
      : ''
  })

  function openCollection(): void {
    const progress = $socialImportProgress
    if (!progress) return
    workspace.navigateActive({
      name: 'collection',
      id: progress.collectionId,
      collectionName: progress.collectionName,
    })
  }
</script>

{#if $socialImportProgress}
  <span class="social-indicator__sep" aria-hidden="true">·</span>
  <button
    type="button"
    class="social-indicator"
    onclick={openCollection}
    aria-label={`${t('collection.social.footerOpen')} — ${label}`}
    {@attach fromAction(tooltip, () => t('collection.social.footerOpen'))}
  >
    <StatusBadge variant="info" size="sm" class="social-indicator__badge">{label}</StatusBadge>
  </button>
{/if}

<style>
  .social-indicator {
    display: inline-flex;
    align-items: center;
    padding: 0;
    border: none;
    background: none;
    cursor: pointer;
    font: inherit;
    color: inherit;
  }

  .social-indicator__sep {
    opacity: 0.4;
  }

  :global(.social-indicator__badge) {
    min-height: 18px;
    padding: 0 var(--space-2);
    font-size: calc(0.58rem + 3px);
    letter-spacing: var(--letter-spacing-tag);
    animation: social-indicator-pulse var(--duration-pulse) ease-in-out infinite;
  }

  @keyframes social-indicator-pulse {
    0%,
    100% {
      opacity: 1;
    }
    50% {
      opacity: 0.6;
    }
  }

  @media (prefers-reduced-motion: reduce) {
    :global(.social-indicator__badge) {
      animation: none;
    }
  }
</style>
