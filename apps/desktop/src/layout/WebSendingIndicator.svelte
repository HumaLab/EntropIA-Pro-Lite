<script lang="ts">
  import { fromAction } from 'svelte/attachments'
  /**
   * A collection or a manuscript on its way to EntropIA Web, in the footer:
   * uploading a large collection takes minutes, and the person can see the
   * computer is working and go back to what it is sending.
   */
  import { locale, t } from '$lib/i18n'
  import { sendingLabel, webSending } from '$lib/entropia-web'
  import { workspace } from '$lib/workspace'
  import { StatusBadge, tooltip } from '@entropia/ui'

  const currentLocale = locale
  const label = $derived.by(() => {
    $currentLocale
    return $webSending ? sendingLabel($webSending) : ''
  })

  function openSource(): void {
    const sending = $webSending
    if (!sending) return
    workspace.navigateActive(
      sending.kind === 'collection'
        ? { name: 'collection', id: sending.id, collectionName: sending.name }
        : { name: 'writing', documentId: sending.id, documentTitle: sending.name }
    )
  }
</script>

{#if $webSending}
  <span class="web-sending__sep" aria-hidden="true">·</span>
  <button
    type="button"
    class="web-sending"
    onclick={openSource}
    aria-label={`${t('entropiaWeb.sending.open')} — ${label}`}
    {@attach fromAction(tooltip, () => t('entropiaWeb.sending.open'))}
  >
    <StatusBadge variant="info" size="sm" class="web-sending__badge">{label}</StatusBadge>
  </button>
{/if}

<style>
  .web-sending {
    display: inline-flex;
    align-items: center;
    padding: 0;
    border: none;
    background: none;
    cursor: pointer;
    font: inherit;
    color: inherit;
  }

  .web-sending__sep {
    opacity: 0.4;
  }

  :global(.web-sending__badge) {
    min-height: 18px;
    padding: 0 var(--space-2);
    font-size: calc(0.58rem + 3px);
    letter-spacing: var(--letter-spacing-tag);
    animation: web-sending-pulse var(--duration-pulse) ease-in-out infinite;
  }

  @keyframes web-sending-pulse {
    0%,
    100% {
      opacity: 1;
    }
    50% {
      opacity: 0.6;
    }
  }

  @media (prefers-reduced-motion: reduce) {
    :global(.web-sending__badge) {
      animation: none;
    }
  }
</style>
