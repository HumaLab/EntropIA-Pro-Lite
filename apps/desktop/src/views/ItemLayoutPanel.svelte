<script lang="ts">
  import { Button, SelectTrigger, StatusBadge, ToolbarMenu } from '@entropia/ui'
  import {
    LAYOUT_BLOCK_FILTERS,
    type AssetLayout,
    type LayoutBlockFilterCounts,
    type LayoutBlockFilterId,
    type LayoutBlockEditMode,
    type LayoutBlockView,
    type LayoutBoxDraft,
    type LayoutPageBlockCounts,
  } from '$lib/layouts'
  import {
    formatLayoutBbox,
    getLayoutOverlaySourceMeta,
    serializeLayoutBlock,
  } from '$lib/layout-inspector'
  import type { I18nKey, I18nParams } from '$lib/i18n'
  import { LayoutRepo, type Asset } from '@entropia/store'
  import { onDestroy } from 'svelte'

  let {
    selectedAssetType,
    viewerType,
    assetLayout,
    layoutLoading,
    layoutError,
    showLayout,
    layoutActivePage,
    layoutBlockCountsByPage,
    layoutBlocks,
    layoutPageRegionCount,
    layoutRegionCount,
    layoutPageOptions,
    layoutTypeFilter,
    layoutFilterLabels,
    layoutFilterCounts,
    layoutPageBlocks,
    visibleLayoutBlocks,
    layoutHoveredBlockId,
    layoutSelectedBlockId,
    selectedLayoutBlock,
    hasLayoutData,
    translate,
    onToggleLayout,
    onPageChange,
    onFilterChange,
    onHoverBlock,
    onSelectBlock,
    onChangeLabel,
    labelSaveFailed,
    layoutBoxDraft = null,
    layoutBoxBusy = false,
    layoutBoxMessage = null,
    onStartBoxEdit = () => {},
    onCancelBoxEdit = () => {},
    onApplyBoxEdit = () => {},
  }: {
    selectedAssetType: Asset['type'] | null
    viewerType: 'image' | 'pdf' | 'audio'
    assetLayout: AssetLayout | null
    layoutLoading: boolean
    layoutError: string | null
    showLayout: boolean
    layoutActivePage: number
    layoutBlockCountsByPage: LayoutPageBlockCounts
    layoutBlocks: LayoutBlockView[]
    layoutPageRegionCount: number
    layoutRegionCount: number
    layoutPageOptions: number[]
    layoutTypeFilter: LayoutBlockFilterId
    layoutFilterLabels: Record<LayoutBlockFilterId, string>
    layoutFilterCounts: LayoutBlockFilterCounts
    layoutPageBlocks: LayoutBlockView[]
    visibleLayoutBlocks: LayoutBlockView[]
    layoutHoveredBlockId: string | null
    layoutSelectedBlockId: string | null
    selectedLayoutBlock: LayoutBlockView | null
    hasLayoutData: boolean
    translate: (key: I18nKey, params?: I18nParams) => string
    onToggleLayout: (show: boolean) => void
    onPageChange: (page: number) => void
    onFilterChange: (filter: LayoutBlockFilterId) => void
    onHoverBlock: (blockId: string | null) => void
    onSelectBlock: (blockId: string | null) => void
    onChangeLabel: (label: string) => void
    labelSaveFailed: boolean
    /** The box being corrected over the viewer, if any. */
    layoutBoxDraft?: LayoutBoxDraft | null
    /** A corrected box is being recognized. */
    layoutBoxBusy?: boolean
    layoutBoxMessage?: { tone: 'success' | 'warning' | 'error'; text: string } | null
    onStartBoxEdit?: (blockId: string, mode: LayoutBlockEditMode) => void
    onCancelBoxEdit?: () => void
    onApplyBoxEdit?: () => void
  } = $props()

  let labelItems = $derived(
    LayoutRepo.blockLabels(assetLayout?.model ?? '').map((label) => ({
      kind: 'radio' as const,
      id: label,
      label,
      checked: selectedLayoutBlock?.label === label,
      onselect: () => onChangeLabel(label),
    }))
  )
  let layoutBlockListEl = $state<HTMLDivElement | null>(null)
  let lastAutoScrolledLayoutBlockId = $state<string | null>(null)
  let layoutInspectorCopyMessage = $state<{ tone: 'success' | 'error'; text: string } | null>(null)
  let layoutInspectorCopyTimer = $state<ReturnType<typeof setTimeout> | null>(null)

  function scrollSelectedLayoutBlockIntoView(blockId: string | null) {
    if (!layoutBlockListEl || !blockId) return
    const selector = `[data-layout-block-id="${blockId}"]`
    const blockEl = layoutBlockListEl.querySelector<HTMLElement>(selector)
    blockEl?.scrollIntoView({ block: 'nearest', behavior: 'smooth' })
  }

  function clearLayoutInspectorCopyMessage() {
    if (layoutInspectorCopyTimer) {
      clearTimeout(layoutInspectorCopyTimer)
      layoutInspectorCopyTimer = null
    }
  }

  function showLayoutInspectorCopyMessage(tone: 'success' | 'error', text: string) {
    clearLayoutInspectorCopyMessage()
    layoutInspectorCopyMessage = { tone, text }
    layoutInspectorCopyTimer = setTimeout(() => {
      layoutInspectorCopyMessage = null
      layoutInspectorCopyTimer = null
    }, 2200)
  }

  async function copyLayoutInspectorValue(value: string, successText: string) {
    try {
      if (!navigator?.clipboard?.writeText) {
        throw new Error('Clipboard API unavailable')
      }

      await navigator.clipboard.writeText(value)
      showLayoutInspectorCopyMessage('success', successText)
    } catch {
      showLayoutInspectorCopyMessage('error', 'No se pudo copiar desde el inspector.')
    }
  }

  $effect(() => {
    const selectedBlockId = layoutSelectedBlockId

    if (!selectedBlockId) {
      lastAutoScrolledLayoutBlockId = null
      return
    }

    if (!visibleLayoutBlocks.some((block) => block.id === selectedBlockId)) {
      lastAutoScrolledLayoutBlockId = null
      return
    }

    if (lastAutoScrolledLayoutBlockId === selectedBlockId) {
      return
    }

    lastAutoScrolledLayoutBlockId = selectedBlockId
    queueMicrotask(() => {
      scrollSelectedLayoutBlockIntoView(selectedBlockId)
    })
  })

  onDestroy(clearLayoutInspectorCopyMessage)
</script>

{#if selectedAssetType && selectedAssetType !== 'audio' && selectedAssetType !== 'text'}
  <section class="section">
    <div class="layout-section-header">
      <div>
        <h3>
          {translate('item.layoutTab')}{#if viewerType === 'pdf'}
            {translate('item.pageInline', { page: layoutActivePage })}{/if}
        </h3>
        {#if assetLayout}
          <p class="layout-meta">
            {assetLayout.model} · {viewerType === 'pdf'
              ? translate('item.layoutBlocksCount', {
                  count: layoutBlockCountsByPage[layoutActivePage] ?? 0,
                })
              : translate('item.layoutBlocksCount', { count: layoutBlocks.length })} · {viewerType ===
            'pdf'
              ? translate('item.layoutRegionsCount', { count: layoutPageRegionCount })
              : translate('item.layoutRegionsCount', { count: layoutRegionCount })}
          </p>
        {/if}
      </div>

      <Button
        variant="secondary"
        size="sm"
        type="button"
        disabled={!hasLayoutData}
        aria-pressed={showLayout}
        onclick={() => onToggleLayout(!showLayout)}
      >
        {showLayout ? translate('item.layoutToggleHide') : translate('item.layoutToggleShow')}
      </Button>
    </div>

    {#if layoutLoading}
      <p class="empty-text">{translate('item.layoutLoading')}</p>
    {:else if layoutError}
      <p class="error">{translate('item.layoutLoadError', { error: layoutError })}</p>
    {:else if !assetLayout}
      <p class="empty-text">{translate('item.layoutMissing')}</p>
    {:else if layoutBlocks.length === 0}
      <p class="empty-text">{translate('item.layoutNoBlocks')}</p>
    {:else}
      {#if showLayout}
        <p class="layout-help">{translate('item.layoutHelp')}</p>
      {/if}

      {#if viewerType === 'pdf' && layoutPageOptions.length > 1}
        <div class="layout-page-toolbar">
          <p class="layout-page-summary" data-testid="layout-page-summary">
            {translate('item.pageOf', {
              page: layoutActivePage,
              total: layoutPageOptions.length,
            })}
          </p>

          <div
            class="layout-page-group"
            role="group"
            aria-label={translate('item.layoutPageSelect')}
          >
            {#each layoutPageOptions as page (page)}
              <button
                type="button"
                class={['layout-page-chip', { active: layoutActivePage === page }]}
                data-testid={`layout-page-chip-${page}`}
                aria-pressed={layoutActivePage === page}
                onclick={() => onPageChange(page)}
              >
                <span>{translate('item.pageShort', { page })}</span>
                <StatusBadge
                  variant="count"
                  tone="neutral"
                  size="xs"
                  count={layoutBlockCountsByPage[page] ?? 0}
                />
              </button>
            {/each}
          </div>
        </div>
      {/if}

      <div class="layout-filter-toolbar">
        <div
          class="layout-filter-group"
          role="group"
          aria-label={translate('item.layoutFilterGroup')}
        >
          {#each LAYOUT_BLOCK_FILTERS as filter (filter.id)}
            {const count = $derived(layoutFilterCounts[filter.id])}
            <button
              type="button"
              class={['layout-filter-chip', { active: layoutTypeFilter === filter.id }]}
              data-testid={`layout-filter-${filter.id}`}
              aria-pressed={layoutTypeFilter === filter.id}
              onclick={() => onFilterChange(filter.id)}
            >
              <span>{layoutFilterLabels[filter.id]}</span>
              <StatusBadge
                variant="count"
                tone="neutral"
                size="xs"
                {count}
                data-testid={`layout-filter-count-${filter.id}`}
              />
            </button>
          {/each}
        </div>

        <p class="layout-filter-summary">
          {translate('item.layoutShowing', {
            visible: visibleLayoutBlocks.length,
            total: layoutPageBlocks.length,
          })}
        </p>
      </div>

      {#if layoutPageBlocks.length === 0}
        <p class="empty-text">{translate('item.layoutNoPageBlocks')}</p>
      {:else if visibleLayoutBlocks.length === 0}
        <p class="empty-text">{translate('item.layoutNoFilterBlocks')}</p>
      {:else}
        <div class="layout-block-list" bind:this={layoutBlockListEl}>
          {#each visibleLayoutBlocks as block (block.id)}
            {const isHovered = $derived(layoutHoveredBlockId === block.id)}
            {const isSelected = $derived(layoutSelectedBlockId === block.id)}
            {const overlayMeta = $derived(getLayoutOverlaySourceMeta(block.overlaySource))}
            <button
              type="button"
              data-testid={`layout-block-item-${block.id}`}
              data-layout-block-id={block.id}
              class={[
                'layout-block-item',
                {
                  hovered: isHovered,
                  selected: isSelected,
                  fallback: block.overlaySource === 'block',
                },
              ]}
              onmouseenter={() => onHoverBlock(block.id)}
              onmouseleave={() => onHoverBlock(null)}
              onclick={() => onSelectBlock(block.id)}
            >
              <span class="layout-block-order">#{block.order}</span>
              <span class="layout-block-content">
                <span class="layout-block-heading">
                  <span class="layout-block-label">{block.label}</span>
                  <StatusBadge
                    variant={block.overlaySource === 'block' ? 'warning' : 'info'}
                    size="xs"
                  >
                    {overlayMeta.shortLabel}
                  </StatusBadge>
                  {#if viewerType === 'pdf'}
                    <StatusBadge size="xs">
                      {translate('item.pageShort', { page: block.page })}
                    </StatusBadge>
                  {/if}
                </span>
                <span class="layout-block-preview">
                  {block.preview || translate('item.layoutNoPreview')}
                </span>
              </span>
            </button>
          {/each}
        </div>

        <div class="layout-inspector" data-testid="layout-block-inspector">
          {#if selectedLayoutBlock}
            {const overlayMeta = $derived(
              getLayoutOverlaySourceMeta(selectedLayoutBlock.overlaySource)
            )}
            <div class="layout-inspector__header">
              <div>
                <p class="layout-inspector__eyebrow">
                  {translate('item.layoutInspector')}
                </p>
                <h4>
                  {translate('item.layoutSelectedBlock', {
                    order: selectedLayoutBlock.order,
                  })}
                </h4>
              </div>

              <div class="layout-inspector__actions">
                <Button
                  variant="secondary"
                  size="sm"
                  type="button"
                  data-testid="layout-inspector-copy-text"
                  disabled={!selectedLayoutBlock.content.trim()}
                  onclick={() =>
                    copyLayoutInspectorValue(
                      selectedLayoutBlock.content,
                      translate('item.layoutCopiedText')
                    )}
                >
                  {translate('item.layoutCopyText')}
                </Button>
                <Button
                  variant="secondary"
                  size="sm"
                  type="button"
                  data-testid="layout-inspector-copy-bbox"
                  onclick={() =>
                    copyLayoutInspectorValue(
                      formatLayoutBbox(selectedLayoutBlock.overlayBbox),
                      translate('item.layoutCopiedBbox')
                    )}
                >
                  {translate('item.layoutCopyBbox')}
                </Button>
                <Button
                  variant="secondary"
                  size="sm"
                  type="button"
                  data-testid="layout-inspector-copy-json"
                  onclick={() =>
                    copyLayoutInspectorValue(
                      serializeLayoutBlock(selectedLayoutBlock),
                      translate('item.layoutCopiedJson')
                    )}
                >
                  {translate('item.layoutCopyJson')}
                </Button>
              </div>
            </div>

            <div class="layout-inspector__grid">
              <div>
                <span class="layout-inspector__label">{translate('item.layoutLabel')}</span>
                {#if labelItems.length}
                  <ToolbarMenu label={translate('item.layoutLabel')} items={labelItems}>
                    {#snippet trigger(props, { open })}
                      <SelectTrigger
                        {...props}
                        {open}
                        size="sm"
                        data-testid="layout-inspector-label"
                        aria-label={`${translate('item.layoutLabel')}: ${selectedLayoutBlock.label}`}
                        label={selectedLayoutBlock.label}
                        disabled={layoutLoading || layoutBoxBusy || !!layoutBoxDraft}
                      />
                    {/snippet}
                  </ToolbarMenu>
                  {#if labelSaveFailed}
                    <p role="alert">{translate('item.layoutLabelSaveError')}</p>
                  {/if}
                {:else}
                  <strong data-testid="layout-inspector-label">{selectedLayoutBlock.label}</strong>
                {/if}
              </div>
              <div>
                <span class="layout-inspector__label">{translate('item.layoutOrder')}</span>
                <strong>#{selectedLayoutBlock.order}</strong>
              </div>
              <div>
                <span class="layout-inspector__label">{translate('item.layoutPage')}</span>
                <strong>{selectedLayoutBlock.page}</strong>
              </div>
              <div>
                <span class="layout-inspector__label">{translate('item.layoutGroup')}</span>
                <strong>{selectedLayoutBlock.groupId || '—'}</strong>
              </div>
              <div>
                <span class="layout-inspector__label">{translate('item.layoutBlockBbox')}</span>
                <code>{formatLayoutBbox(selectedLayoutBlock.bbox)}</code>
              </div>
              <div>
                <span class="layout-inspector__label">{translate('item.layoutOverlayBbox')}</span>
                <code data-testid="layout-inspector-bbox">
                  {formatLayoutBbox(selectedLayoutBlock.overlayBbox)}
                </code>
              </div>
              <div class="layout-inspector__field layout-inspector__field--wide">
                <span class="layout-inspector__label">{translate('item.layoutOverlaySource')}</span>
                <StatusBadge
                  variant={selectedLayoutBlock.overlaySource === 'block' ? 'warning' : 'info'}
                  size="md"
                  data-testid="layout-inspector-overlay-source"
                >
                  {overlayMeta.label}
                </StatusBadge>
                <p>{overlayMeta.description}</p>
              </div>
            </div>

            <div class="layout-box-edit" data-testid="layout-box-edit">
              <span class="layout-inspector__label">{translate('item.layoutBoxEditTitle')}</span>
              {#if layoutBoxDraft && layoutBoxDraft.blockId === selectedLayoutBlock.id}
                <p class="layout-box-edit__hint" data-testid="layout-box-edit-hint">
                  {translate('item.layoutBoxEditDragHint')}
                </p>
                <div class="layout-box-edit__actions">
                  <Button
                    variant="primary"
                    size="sm"
                    type="button"
                    data-testid="layout-box-edit-apply"
                    disabled={layoutBoxBusy}
                    onclick={() => onApplyBoxEdit()}
                  >
                    {layoutBoxBusy
                      ? translate('item.layoutBoxEditApplying')
                      : translate('item.layoutBoxEditApply')}
                  </Button>
                  <Button
                    variant="secondary"
                    size="sm"
                    type="button"
                    data-testid="layout-box-edit-cancel"
                    disabled={layoutBoxBusy}
                    onclick={() => onCancelBoxEdit()}
                  >
                    {translate('item.layoutBoxEditCancel')}
                  </Button>
                </div>
              {:else}
                <p class="layout-box-edit__hint">{translate('item.layoutBoxEditHelp')}</p>
                <div class="layout-box-edit__actions">
                  <Button
                    variant="secondary"
                    size="sm"
                    type="button"
                    data-testid="layout-box-edit-adjust"
                    disabled={layoutBoxBusy}
                    onclick={() => onStartBoxEdit(selectedLayoutBlock.id, 'replace')}
                  >
                    {translate('item.layoutBoxEditAdjust')}
                  </Button>
                  <Button
                    variant="secondary"
                    size="sm"
                    type="button"
                    data-testid="layout-box-edit-insert-before"
                    disabled={layoutBoxBusy}
                    onclick={() => onStartBoxEdit(selectedLayoutBlock.id, 'insert_before')}
                  >
                    {translate('item.layoutBoxEditInsertBefore')}
                  </Button>
                  <Button
                    variant="secondary"
                    size="sm"
                    type="button"
                    data-testid="layout-box-edit-insert"
                    disabled={layoutBoxBusy}
                    onclick={() => onStartBoxEdit(selectedLayoutBlock.id, 'insert_after')}
                  >
                    {translate('item.layoutBoxEditInsert')}
                  </Button>
                </div>
              {/if}
              {#if layoutBoxMessage}
                <p
                  class={[
                    'layout-box-edit__message',
                    {
                      'layout-box-edit__message--error': layoutBoxMessage.tone === 'error',
                      'layout-box-edit__message--warning': layoutBoxMessage.tone === 'warning',
                    },
                  ]}
                  data-testid="layout-box-edit-message"
                  role="status"
                >
                  {layoutBoxMessage.text}
                </p>
              {/if}
            </div>

            <div class="layout-inspector__content">
              <span class="layout-inspector__label">{translate('item.layoutPreview')}</span>
              <pre data-testid="layout-inspector-content">{selectedLayoutBlock.content ||
                  translate('item.layoutNoFullText')}</pre>
            </div>

            {#if layoutInspectorCopyMessage}
              <p
                class={[
                  'layout-inspector__message',
                  {
                    'layout-inspector__message--error': layoutInspectorCopyMessage.tone === 'error',
                  },
                ]}
                data-testid="layout-inspector-copy-message"
              >
                {layoutInspectorCopyMessage.text}
              </p>
            {/if}
          {:else}
            <div class="layout-inspector__empty" data-testid="layout-inspector-empty">
              {translate('item.layoutEmptyInspector')}
            </div>
          {/if}
        </div>
      {/if}
    {/if}
  </section>
{:else}
  <section class="section">
    <p class="empty-text">{translate('item.layoutUnavailableForAudio')}</p>
  </section>
{/if}

<style>
  .section {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
    padding: var(--space-2);
    border: 1px solid var(--color-hairline);
    border-radius: var(--radius-surface);
    background: var(--color-surface);
    box-shadow: var(--shadow-surface);
  }

  .section h3 {
    font-size: var(--font-size-sm);
    font-weight: var(--font-weight-medium);
    color: var(--color-text-secondary);
    margin-bottom: var(--space-1);
  }

  .layout-section-header {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-start;
    justify-content: space-between;
    gap: var(--space-3);
  }

  .layout-meta {
    margin: var(--space-1) 0 0;
    color: var(--color-text-muted);
    font-size: var(--font-size-xs);
  }

  .layout-help {
    margin: 0;
    color: var(--color-text-secondary);
    font-size: var(--font-size-sm);
  }

  .layout-page-toolbar {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
    margin-top: var(--space-2);
  }

  .layout-page-summary {
    margin: 0;
    color: var(--color-text-muted);
    font-size: var(--font-size-xs);
  }

  .layout-page-group {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-2);
  }

  .layout-page-chip {
    display: inline-flex;
    align-items: center;
    gap: var(--space-2);
    padding: var(--space-1) var(--space-2);
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-control);
    background: var(--surface-input);
    color: var(--color-text-primary);
    font-size: var(--font-size-xs);
    cursor: pointer;
    transition:
      border-color var(--transition-base),
      background-color var(--transition-base),
      color var(--transition-base),
      box-shadow var(--transition-base);
  }

  .layout-page-chip:hover {
    border-color: var(--border-focus);
    background: var(--color-accent-faint);
  }

  .layout-page-chip.active {
    border-color: var(--border-focus);
    background: var(--color-accent-soft);
    color: var(--color-text-primary);
  }

  .layout-page-chip:focus-visible {
    outline: none;
    border-color: var(--border-focus);
    box-shadow: var(--focus-ring);
  }

  .layout-filter-toolbar {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
    margin-top: var(--space-2);
  }

  .layout-filter-group {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-2);
  }

  .layout-filter-chip {
    display: inline-flex;
    align-items: center;
    gap: var(--space-2);
    padding: var(--space-1) var(--space-2);
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-control);
    background: var(--surface-input);
    color: var(--color-text-primary);
    font-size: var(--font-size-xs);
    cursor: pointer;
    transition:
      border-color var(--transition-base),
      background-color var(--transition-base),
      color var(--transition-base),
      box-shadow var(--transition-base);
  }

  .layout-filter-chip:hover {
    border-color: var(--border-focus);
    background: var(--color-accent-faint);
  }

  .layout-filter-chip.active {
    border-color: var(--border-focus);
    background: var(--color-accent-soft);
    color: var(--color-text-primary);
  }

  .layout-filter-chip:focus-visible {
    outline: none;
    border-color: var(--border-focus);
    box-shadow: var(--focus-ring);
  }

  .layout-filter-summary {
    margin: 0;
    color: var(--color-text-muted);
    font-size: var(--font-size-xs);
  }

  .layout-block-list {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
    max-height: 320px;
    overflow: auto;
  }

  .layout-block-item {
    display: flex;
    align-items: flex-start;
    gap: var(--space-2);
    width: 100%;
    padding: var(--space-2);
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-md);
    background: var(--surface-card);
    color: inherit;
    text-align: left;
    cursor: pointer;
    transition:
      border-color var(--transition-base),
      background-color var(--transition-base),
      box-shadow var(--transition-base);
  }

  .layout-block-item:hover,
  .layout-block-item.hovered,
  .layout-block-item.selected {
    border-color: var(--color-accent);
    background: var(--color-accent-faint);
  }

  .layout-block-item.hovered:not(.selected) {
    border-color: var(--color-warning);
    background: color-mix(in srgb, var(--color-warning) 10%, var(--surface-card));
  }

  .layout-block-item.selected {
    box-shadow: var(--focus-ring);
  }

  .layout-block-item.fallback {
    border-style: dashed;
  }

  .layout-block-item.fallback.selected {
    border-color: color-mix(in srgb, var(--color-warning) 65%, var(--color-accent));
    background: color-mix(in srgb, var(--color-warning) 14%, var(--surface-card));
  }

  .layout-block-item:focus-visible {
    outline: none;
    border-color: var(--border-focus);
    box-shadow: var(--focus-ring);
  }

  .layout-block-order {
    flex-shrink: 0;
    min-width: 42px;
    color: var(--color-text-muted);
    font-family: var(--font-mono);
    font-size: var(--font-size-xs);
  }

  .layout-block-content {
    display: flex;
    flex-direction: column;
    gap: var(--space-0-5);
    min-width: 0;
  }

  .layout-block-heading {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-1);
  }

  .layout-block-label {
    text-transform: uppercase;
    letter-spacing: var(--letter-spacing-caps);
    font-size: var(--font-size-xs);
    color: var(--color-text-secondary);
  }

  .layout-block-preview {
    color: var(--color-text-primary);
    font-size: var(--font-size-sm);
    line-height: var(--line-height-base);
    word-break: break-word;
  }

  .layout-inspector {
    margin-top: var(--space-3);
    padding: var(--space-3);
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-surface);
    background: var(--surface-card);
  }

  .layout-inspector__header {
    display: flex;
    justify-content: space-between;
    gap: var(--space-3);
    align-items: flex-start;
  }

  .layout-inspector__eyebrow {
    margin: 0 0 var(--space-1);
    font-size: var(--font-size-2xs);
    text-transform: uppercase;
    letter-spacing: var(--letter-spacing-caps);
    color: var(--color-text-muted);
  }

  .layout-inspector h4 {
    margin: 0;
    font-size: var(--font-size-md);
    color: var(--color-text-primary);
  }

  .layout-inspector__actions {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-2);
    justify-content: flex-end;
  }

  .layout-inspector__grid {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(180px, 1fr));
    gap: var(--space-3);
    margin-top: var(--space-3);
  }

  .layout-inspector__field {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
  }

  .layout-inspector__field--wide {
    grid-column: 1 / -1;
  }

  .layout-inspector__label {
    display: block;
    margin-bottom: var(--space-1);
    font-size: var(--font-size-2xs);
    text-transform: uppercase;
    letter-spacing: var(--letter-spacing-caps);
    color: var(--color-text-muted);
  }

  .layout-inspector__grid strong,
  .layout-inspector__grid code {
    color: var(--color-text-primary);
    font-size: var(--font-size-sm);
  }

  .layout-inspector__grid p {
    margin: 0;
    color: var(--color-text-secondary);
    font-size: var(--font-size-xs);
    line-height: var(--line-height-base);
  }

  .layout-inspector__content {
    margin-top: var(--space-3);
  }

  .layout-box-edit {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
    margin-top: var(--space-3);
    padding-top: var(--space-3);
    border-top: 1px solid var(--border-subtle);
  }

  .layout-box-edit__hint {
    margin: 0;
    color: var(--color-text-secondary);
    font-size: var(--font-size-xs);
    line-height: var(--line-height-base);
  }

  .layout-box-edit__actions {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-2);
  }

  .layout-box-edit__message {
    width: fit-content;
    margin: 0;
    padding: var(--space-1) var(--space-2);
    border: 1px solid color-mix(in srgb, var(--color-success) 28%, transparent);
    border-radius: var(--radius-sm);
    background: var(--color-success-soft);
    color: var(--color-success);
    font-size: var(--font-size-sm);
  }

  .layout-box-edit__message--warning {
    border-color: color-mix(in srgb, var(--color-warning) 35%, transparent);
    background: color-mix(in srgb, var(--color-warning) 12%, var(--surface-card));
    color: var(--color-text-primary);
  }

  .layout-box-edit__message--error {
    border-color: color-mix(in srgb, var(--color-danger) 30%, transparent);
    background: var(--color-danger-soft);
    color: var(--color-danger);
  }

  .layout-inspector__content pre {
    margin: 0;
    padding: var(--space-3);
    max-height: 220px;
    overflow: auto;
    white-space: pre-wrap;
    word-break: break-word;
    border-radius: var(--radius-md);
    border: 1px solid var(--border-subtle);
    background: var(--surface-input);
    color: var(--color-text-primary);
    font-family: var(--font-ui);
    font-size: var(--font-size-sm);
    line-height: var(--line-height-base);
  }

  .layout-inspector__message,
  .layout-inspector__empty {
    margin: var(--space-3) 0 0;
    color: var(--color-text-secondary);
    font-size: var(--font-size-sm);
  }

  .layout-inspector__message {
    width: fit-content;
    padding: var(--space-1) var(--space-2);
    border: 1px solid color-mix(in srgb, var(--color-success) 28%, transparent);
    border-radius: var(--radius-sm);
    background: var(--color-success-soft);
    color: var(--color-success);
  }

  .layout-inspector__message--error {
    border-color: color-mix(in srgb, var(--color-danger) 30%, transparent);
    background: var(--color-danger-soft);
    color: var(--color-danger);
  }

  .empty-text {
    color: var(--color-text-secondary);
    font-size: var(--font-size-sm);
  }

  .error {
    color: var(--color-danger);
  }
</style>
