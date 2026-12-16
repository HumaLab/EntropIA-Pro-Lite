<script lang="ts">
  import { ActionIcon, Button } from '../Button'
  import type { ItemCardProps } from './ItemCard.types'

  let {
    id: _id,
    title,
    assetCount,
    countLabel,
    thumbnailPath,
    primaryAssetType,
    metadataPreview,
    note,
    onclick,
    onDelete,
    deleteAriaLabel = `Delete ${title}`,
  }: ItemCardProps = $props()

  const isAudio = $derived(primaryAssetType === 'audio')
  const isPdf = $derived(primaryAssetType === 'pdf')
  const isText = $derived(primaryAssetType === 'text')

  const chipLabel = $derived(countLabel ?? `${assetCount} ${assetCount === 1 ? 'page' : 'pages'}`)
  const showDelete = $derived(!!onDelete)
</script>

<div class="item-card">
  <button class="item-card__main" type="button" {onclick}>
    <div class="item-card__thumbnail">
      {#if isAudio}
        <div class="item-card__audio" data-testid="item-audio">
          <span class="item-card__play-icon" aria-hidden="true">
            <ActionIcon name="circle-play" size={40} />
          </span>
        </div>
      {:else if isText}
        <div class="item-card__placeholder" data-testid="item-text">
          <span class="item-card__placeholder-icon" aria-hidden="true">
            <ActionIcon name="message-circle" size={40} />
          </span>
        </div>
      {:else if thumbnailPath}
        <img
          src={thumbnailPath}
          alt={title}
          class="item-card__img"
          loading="lazy"
          decoding="async"
        />
      {:else if isPdf}
        <div class="item-card__pdf-icon" data-testid="item-pdf-icon">
          <ActionIcon name="file-text" size={40} />
        </div>
      {:else}
        <div class="item-card__placeholder" data-testid="item-placeholder">
          <span class="item-card__placeholder-icon" aria-hidden="true">
            <ActionIcon name="file-text" size={40} />
          </span>
        </div>
      {/if}
    </div>

    <div class="item-card__content">
      <span class="item-card__title">{title}</span>
      <span class="item-card__chip">{chipLabel}</span>
      {#if note}
        <span class="item-card__note" data-testid="item-card-note">{note}</span>
      {/if}
      {#if metadataPreview}
        <span class="item-card__metadata">{metadataPreview}</span>
      {/if}
    </div>
  </button>

  {#if showDelete}
    <Button
      class="item-card__delete"
      variant="ghost"
      size="sm"
      iconOnly
      aria-label={deleteAriaLabel}
      onclick={(e) => {
        e.stopPropagation()
        onDelete?.(e)
      }}
    >
      <ActionIcon name="delete" />
    </Button>
  {/if}
</div>

<style>
  .item-card {
    display: flex;
    flex-direction: column;
    background: var(--color-surface);
    border: 1px solid var(--color-hairline);
    border-radius: var(--radius-surface);
    transition:
      border-color var(--transition-smooth),
      box-shadow var(--transition-smooth);
    overflow: hidden;
    width: 100%;
    font-family: var(--font-ui);
    color: var(--color-text-primary);
    position: relative;
  }

  .item-card:hover,
  .item-card:focus-within {
    border-color: color-mix(in srgb, var(--color-accent) 26%, var(--color-border-strong));
    box-shadow: var(--shadow-surface);
  }

  /* The card's own shadow carries the ring: the card clips its content, so a
     ring on the inner button would be cut by the rounded corners. */
  .item-card:has(.item-card__main:focus-visible) {
    box-shadow: var(--focus-ring), var(--shadow-surface);
  }

  .item-card__main {
    display: flex;
    flex-direction: column;
    width: 100%;
    background: none;
    border: none;
    cursor: pointer;
    text-align: left;
    padding: 0;
    font-family: inherit;
    color: inherit;
  }

  .item-card__main:focus-visible {
    outline: none;
  }

  .item-card__thumbnail {
    width: 100%;
    height: 120px;
    overflow: hidden;
    background: var(--color-surface-sunken);
    border-bottom: 1px solid var(--color-hairline);
    display: flex;
    align-items: center;
    justify-content: center;
  }

  .item-card__img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }

  .item-card__placeholder {
    display: flex;
    align-items: center;
    justify-content: center;
    width: 100%;
    height: 100%;
  }

  .item-card__placeholder-icon {
    display: inline-flex;
    opacity: 0.4;
  }

  .item-card__audio {
    display: flex;
    align-items: center;
    justify-content: center;
    width: 100%;
    height: 100%;
  }

  .item-card__play-icon {
    color: var(--color-text-muted);
    opacity: 0.7;
    transition: opacity var(--transition-base);
  }

  .item-card:hover .item-card__play-icon,
  .item-card:focus-within .item-card__play-icon {
    opacity: 1;
  }

  .item-card__pdf-icon {
    display: flex;
    align-items: center;
    justify-content: center;
    width: 100%;
    height: 100%;
    color: var(--color-text-muted);
    opacity: 0.5;
  }

  .item-card__content {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
    /* Without this the nowrap title sets the card's min-content width and the
       card overflows its grid track instead of truncating. */
    min-width: 0;
    padding: var(--space-3);
    padding-right: calc(var(--space-3) + var(--control-height-sm) + var(--space-2));
    min-height: calc(var(--control-height-sm) + var(--space-4));
  }

  .item-card__title {
    font-size: var(--font-size-sm);
    font-weight: var(--font-weight-medium);
    color: var(--color-text-primary);
    min-width: 0;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }

  .item-card__chip {
    display: inline-block;
    width: fit-content;
    padding: var(--space-0-5) var(--space-2);
    font-size: var(--font-size-xs);
    font-weight: var(--font-weight-medium);
    color: var(--color-accent-hover);
    background-color: var(--color-accent-faint);
    border: 1px solid color-mix(in srgb, var(--color-accent) 18%, transparent);
    border-radius: var(--radius-control);
  }

  .item-card__note {
    font-size: var(--font-size-2xs);
    font-style: italic;
    color: var(--color-text-muted);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .item-card__metadata {
    font-size: var(--font-size-xs);
    color: var(--color-text-muted);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  /* Delete button overlay.
     The placement is scoped through .item-card on purpose. Button carries its
     own `position: relative`, at the same specificity as a bare :global() rule
     and later in the bundle, so an unscoped rule loses the tie and drops this
     control back into the card's flow. */
  .item-card :global(.item-card__delete) {
    position: absolute;
    bottom: var(--space-3);
    right: var(--space-2);
    z-index: 1;
  }

  /* Only the reveal lives here. Colour, border, focus ring and the opacity
     transition are the ghost Button's own: its scoped rules outrank a bare
     :global() class, so overrides written here never applied. */
  :global(.item-card__delete) {
    opacity: 0;
  }

  .item-card:hover :global(.item-card__delete),
  .item-card:focus-within :global(.item-card__delete),
  :global(.item-card__delete:focus-visible) {
    opacity: 1;
  }

  @media (prefers-reduced-motion: reduce) {
    .item-card,
    .item-card__play-icon {
      transition: none;
    }
  }
</style>
