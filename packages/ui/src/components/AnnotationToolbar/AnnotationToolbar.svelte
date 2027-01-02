<script lang="ts">
  import { toolbarOrientation, toggleToolbarOrientation } from '../../lib/viewer-toolbar'
  import { fromAction } from 'svelte/attachments'
  import { tooltip } from '../Tooltip/tooltip'
  import ActionIcon from '../Button/ActionIcon.svelte'
  import type { ActionIconName } from '../Button/ActionIcon.types'
  import type { AnnotationTool, EditTool } from '../DocumentViewer/DocumentViewer.types'

  export interface AnnotationColorOption {
    value: string
    label: string
  }

  /**
   * Zotero-style markup tools (Biblioteca), drawn in this same column instead
   * of Collections' editing tools. Present also in read-only mode: the file is
   * never edited, only annotated.
   */
  export interface MarkupToolbarSection {
    tools: Array<{ value: string; label: string; icon: ActionIconName }>
    tool: string
    onToolChange: (tool: string) => void
    colors: AnnotationColorOption[]
    color: string
    onColorChange: (color: string) => void
    colorAriaLabel: (color: string) => string
    hasSelection: boolean
    deleteLabel: string
    onDeleteSelected: () => void
  }

  interface AnnotationToolbarProps {
    toolbarEl?: HTMLElement
    tool: AnnotationTool
    editTool: EditTool
    color: string
    hasSelection: boolean
    canUndo?: boolean
    canRedo?: boolean
    readOnly?: boolean
    panActive?: boolean
    colors: AnnotationColorOption[]
    onToolChange?: (tool: AnnotationTool) => void
    onEditToolChange?: (tool: EditTool) => void
    onPanToggle?: () => void
    onColorChange?: (color: string) => void
    onDeleteSelected?: () => void
    onRotateLeft?: () => void
    onRotateRight?: () => void
    fineRotationDegrees?: number | null
    canFineRotateLeft?: boolean
    canFineRotateRight?: boolean
    onFineRotate?: (deltaDegrees: number) => void
    onFineRotateCommit?: () => void | Promise<void>
    /** Absent: the action is not offered. */
    onPreprocess?: () => void | Promise<void>
    preprocessDisabled?: boolean
    /** Absent: UVDoc is not offered. */
    onUnwarp?: () => void | Promise<void>
    unwarping?: boolean
    onUndo?: () => void
    onRedo?: () => void
    onDuplicateAsset?: () => void | Promise<void>
    duplicateAssetDisabled?: boolean
    zoomPercent?: number | null
    canZoomOut?: boolean
    canZoomIn?: boolean
    onZoomOut?: () => void
    onZoomIn?: () => void
    labels?: Partial<AnnotationToolbarLabels>
    markup?: MarkupToolbarSection | null
  }

  interface AnnotationToolbarLabels {
    expandToolbar: string
    expandToolbarTitle: string
    collapseToolbar: string
    collapseToolbarTitle: string
    toolbarHorizontal: string
    toolbarVertical: string
    toolbarAriaLabel: string
    undo: string
    undoTitle: string
    redo: string
    redoTitle: string
    duplicateAsset: string
    panTool: string
    rectangleTool: string
    underlineTool: string
    cropTool: string
    eraseTool: string
    rotateLeft: string
    rotateRight: string
    fineRotateLeft: string
    fineRotateRight: string
    fineRotationAngle: (degrees: number) => string
    preprocess: string
    unwarp: string
    zoomOut: string
    zoomIn: string
    deleteSelected: string
    colorAriaLabel: (label: string) => string
  }

  const defaultLabels: AnnotationToolbarLabels = {
    expandToolbar: 'Expand annotation toolbar',
    expandToolbarTitle: 'Expand toolbar',
    collapseToolbar: 'Collapse annotation toolbar',
    collapseToolbarTitle: 'Collapse toolbar',
    toolbarHorizontal: 'Move toolbar to top',
    toolbarVertical: 'Move toolbar to side',
    toolbarAriaLabel: 'Document editing tools',
    undo: 'Undo last edit',
    undoTitle: 'Undo',
    redo: 'Redo last edit',
    redoTitle: 'Redo',
    duplicateAsset: 'Duplicate page',
    panTool: 'Pan image (hand tool)',
    rectangleTool: 'Rectangle annotation tool',
    underlineTool: 'Underline annotation tool',
    cropTool: 'Crop to selection',
    eraseTool: 'Erase region (white fill)',
    rotateLeft: 'Rotate 90° left',
    rotateRight: 'Rotate 90° right',
    fineRotateLeft: 'Fine rotation left, degree by degree',
    fineRotateRight: 'Fine rotation right, degree by degree',
    fineRotationAngle: (degrees: number) => `Fine rotation ${formatSignedDegrees(degrees)}`,
    preprocess: 'Preprocess image',
    unwarp: 'Unwarp image',
    zoomOut: 'Zoom out',
    zoomIn: 'Zoom in',
    deleteSelected: 'Delete selected annotation',
    colorAriaLabel: (label: string) => `${label} annotation color`,
  }

  let {
    toolbarEl = $bindable(),
    tool,
    editTool,
    color,
    hasSelection,
    canUndo = false,
    canRedo = false,
    readOnly = false,
    panActive = false,
    colors,
    onToolChange = () => {},
    onEditToolChange = () => {},
    onPanToggle = () => {},
    onColorChange = () => {},
    onDeleteSelected = () => {},
    onRotateLeft = () => {},
    onRotateRight = () => {},
    fineRotationDegrees = null,
    canFineRotateLeft = true,
    canFineRotateRight = true,
    onFineRotate = () => {},
    onFineRotateCommit = () => {},
    onPreprocess = undefined,
    preprocessDisabled = false,
    onUnwarp = undefined,
    unwarping = false,
    onUndo = () => {},
    onRedo = () => {},
    onDuplicateAsset = () => {},
    duplicateAssetDisabled = false,
    zoomPercent = null,
    canZoomOut = false,
    canZoomIn = false,
    onZoomOut = () => {},
    onZoomIn = () => {},
    labels: labelsProp = {},
    markup = null,
  }: AnnotationToolbarProps = $props()

  const labels = $derived({ ...defaultLabels, ...labelsProp })

  let collapsed = $state(false)
  const horizontal = $derived($toolbarOrientation === 'horizontal')
  const orientationLabel = $derived(horizontal ? labels.toolbarVertical : labels.toolbarHorizontal)
  let toolbarAvailableWidth = $state(720)
  let toolbarAvailableHeight = $state(720)
  let fineRotationDrag = $state<{
    pointerId: number
    direction: -1 | 1
    startClientX: number
    startClientY: number
    lastSteps: number
    applied: boolean
  } | null>(null)
  let suppressFineRotationClick = false

  const TOOLBAR_BASE_CONTROL_SIZE = 30
  const TOOLBAR_BASE_PADDING = 6
  const TOOLBAR_BASE_GAP = 4
  const TOOLBAR_SAFE_INSET = 12
  const TOOLBAR_MIN_SCALE = 0.8 // 24px minimum target
  const FINE_ROTATION_DRAG_PX_PER_DEGREE = 12

  function toolbarLength(items: number) {
    return (
      items * TOOLBAR_BASE_CONTROL_SIZE +
      Math.max(0, items - 1) * TOOLBAR_BASE_GAP +
      TOOLBAR_BASE_PADDING * 2
    )
  }

  const toolOptions = $derived.by(
    (): Array<{
      value: Exclude<AnnotationTool, 'select'>
      label: string
      icon: ActionIconName
    }> => [
      { value: 'rectangle', label: labels.rectangleTool, icon: 'rectangle' },
      { value: 'underline', label: labels.underlineTool, icon: 'underline' },
    ]
  )

  const editToolOptions = $derived.by(
    (): Array<{
      value: Exclude<EditTool, 'none'>
      label: string
      icon: ActionIconName
    }> => [
      { value: 'crop', label: labels.cropTool, icon: 'crop' },
      { value: 'erase', label: labels.eraseTool, icon: 'eraser' },
    ]
  )

  const visibleToolbarItemCount = $derived(
    1 +
      (readOnly
        ? 0
        : 2 +
          toolOptions.length +
          editToolOptions.length +
          3 +
          (fineRotationDegrees !== null ? 2 : 0) +
          (onPreprocess ? 1 : 0) +
          (onUnwarp ? 1 : 0) +
          colors.length +
          1) +
      (zoomPercent !== null ? 3 : 0) +
      (markup ? markup.tools.length + markup.colors.length + 1 : 0) +
      2 // orientation and collapse
  )
  const availableLength = $derived(horizontal ? toolbarAvailableWidth : toolbarAvailableHeight)
  const lanes = $derived(
    toolbarLength(visibleToolbarItemCount) * TOOLBAR_MIN_SCALE <= availableLength ? 1 : 2
  )
  const itemsPerLane = $derived(Math.ceil(visibleToolbarItemCount / lanes))
  const toolbarColumns = $derived(horizontal ? itemsPerLane : lanes)
  const toolbarRows = $derived(horizontal ? lanes : itemsPerLane)
  const toolbarScale = $derived(
    Math.max(TOOLBAR_MIN_SCALE, Math.min(1, availableLength / toolbarLength(itemsPerLane)))
  )

  $effect(() => {
    if (!toolbarEl) return
    const container = toolbarEl.closest('.document-viewer--editable') ?? toolbarEl.parentElement
    if (!container) return

    function measure() {
      if (!container) return
      const rect = container.getBoundingClientRect()
      const width = container.clientWidth || rect.width
      const height = container.clientHeight || rect.height
      if (width > 0) toolbarAvailableWidth = Math.max(0, width - TOOLBAR_SAFE_INSET)
      if (height > 0) toolbarAvailableHeight = Math.max(0, height - TOOLBAR_SAFE_INSET)
    }

    measure()
    const observer = new ResizeObserver(measure)
    observer.observe(container)

    return () => observer.disconnect()
  })

  function scrollToolbar(node: HTMLElement) {
    function navigate(event: KeyboardEvent) {
      if (event.altKey || event.ctrlKey || event.metaKey || event.shiftKey) return
      const next = horizontal ? 'ArrowRight' : 'ArrowDown'
      const previous = horizontal ? 'ArrowLeft' : 'ArrowUp'
      if (![next, previous, 'Home', 'End'].includes(event.key)) return
      const buttons = Array.from(node.querySelectorAll('button')).filter(
        (button) => !button.disabled
      )
      const index = buttons.indexOf(event.target as HTMLButtonElement)
      if (index < 0) return
      event.preventDefault()
      event.stopPropagation()
      if (event.key === 'Home') buttons[0]?.focus()
      else if (event.key === 'End') buttons.at(-1)?.focus()
      else buttons[index + (event.key === next ? 1 : -1)]?.focus()
    }

    function wheel(event: WheelEvent) {
      if (
        !horizontal ||
        event.defaultPrevented ||
        event.deltaX ||
        event.ctrlKey ||
        event.shiftKey
      ) {
        return
      }
      if (node.scrollWidth <= node.clientWidth || node.scrollHeight > node.clientHeight) return
      event.preventDefault()
      node.scrollLeft += event.deltaY * (event.deltaMode === 0 ? 1 : TOOLBAR_BASE_CONTROL_SIZE)
    }
    node.addEventListener('wheel', wheel, { passive: false })
    node.addEventListener('keydown', navigate)
    return () => {
      node.removeEventListener('wheel', wheel)
      node.removeEventListener('keydown', navigate)
    }
  }

  function handleToolClick(option: (typeof toolOptions)[number]) {
    if (tool === option.value) {
      onToolChange('select')
    } else {
      onToolChange(option.value)
    }
  }

  function handleEditToolClick(option: (typeof editToolOptions)[number]) {
    if (editTool === option.value) {
      onEditToolChange('none')
    } else {
      onEditToolChange(option.value)
    }
  }

  function formatSignedDegrees(degrees: number) {
    if (degrees > 0) return `+${degrees}°`
    return `${degrees}°`
  }

  function canApplyFineRotation(direction: -1 | 1) {
    return direction === -1 ? canFineRotateLeft : canFineRotateRight
  }

  function applyFineRotation(direction: -1 | 1, steps = 1) {
    if (!canApplyFineRotation(direction)) return
    onFineRotate(direction * steps)
  }

  function commitFineRotation() {
    void onFineRotateCommit()
  }

  function startFineRotationDrag(direction: -1 | 1, event: PointerEvent) {
    if (!canApplyFineRotation(direction)) return
    event.preventDefault()
    ;(event.currentTarget as HTMLButtonElement).setPointerCapture?.(event.pointerId)
    fineRotationDrag = {
      pointerId: event.pointerId,
      direction,
      startClientX: event.clientX,
      startClientY: event.clientY,
      lastSteps: 0,
      applied: false,
    }
  }

  function handleFineRotationPointerMove(event: PointerEvent) {
    if (!fineRotationDrag || fineRotationDrag.pointerId !== event.pointerId) return
    event.preventDefault()

    const distance = Math.hypot(
      event.clientX - fineRotationDrag.startClientX,
      event.clientY - fineRotationDrag.startClientY
    )
    const nextSteps = Math.floor(distance / FINE_ROTATION_DRAG_PX_PER_DEGREE)
    const deltaSteps = nextSteps - fineRotationDrag.lastSteps

    if (deltaSteps <= 0) return

    applyFineRotation(fineRotationDrag.direction, deltaSteps)
    fineRotationDrag.lastSteps = nextSteps
    fineRotationDrag.applied = true
  }

  function finishFineRotationDrag(event: PointerEvent, applyOnRelease = true) {
    if (!fineRotationDrag || fineRotationDrag.pointerId !== event.pointerId) return

    const target = event.currentTarget as HTMLButtonElement
    if (target.hasPointerCapture?.(event.pointerId)) {
      target.releasePointerCapture?.(event.pointerId)
    }

    if (applyOnRelease && !fineRotationDrag.applied) {
      applyFineRotation(fineRotationDrag.direction, 1)
    }

    if (applyOnRelease) {
      commitFineRotation()
    }

    fineRotationDrag = null
    suppressFineRotationClick = true
    setTimeout(() => {
      suppressFineRotationClick = false
    }, 0)
  }

  function handleFineRotationClick(direction: -1 | 1) {
    if (suppressFineRotationClick) {
      suppressFineRotationClick = false
      return
    }

    applyFineRotation(direction, 1)
    commitFineRotation()
  }

  function handleFineRotationWheel(direction: -1 | 1, event: WheelEvent) {
    if (!canApplyFineRotation(direction)) return
    event.preventDefault()
    const wheelDistance = Math.max(Math.abs(event.deltaY), Math.abs(event.deltaX))
    const steps = Math.max(1, Math.round(wheelDistance / 100))
    applyFineRotation(direction, steps)
    commitFineRotation()
  }
</script>

{#if collapsed}
  <button
    type="button"
    bind:this={toolbarEl}
    class="annotation-toolbar__fab"
    data-testid="annotation-toolbar-fab"
    aria-label={labels.expandToolbar}
    {@attach fromAction(tooltip, () => labels.expandToolbarTitle)}
    onclick={() => (collapsed = false)}
  >
    <ActionIcon name={readOnly ? 'expand' : 'edit'} size={16} />
  </button>
{:else}
  <div
    bind:this={toolbarEl}
    {@attach scrollToolbar}
    class="annotation-toolbar"
    style:max-height={toolbarAvailableHeight + 'px'}
    data-testid="annotation-toolbar"
    role="toolbar"
    aria-orientation={$toolbarOrientation}
    aria-label={labels.toolbarAriaLabel}
    style={`--annotation-toolbar-scale:${toolbarScale};grid-template-rows:repeat(${toolbarRows},max-content);grid-template-columns:repeat(${toolbarColumns},max-content);`}
  >
    <button
      type="button"
      class="annotation-toolbar__button annotation-toolbar__orientation"
      aria-label={orientationLabel}
      {@attach fromAction(tooltip, () => orientationLabel)}
      onclick={toggleToolbarOrientation}
    >
      <ActionIcon name="panel-left" size={16} />
    </button>
    {#if !readOnly}
      <button
        type="button"
        class="annotation-toolbar__button"
        aria-label={labels.undo}
        {@attach fromAction(tooltip, () => labels.undoTitle)}
        disabled={!canUndo}
        onclick={onUndo}
      >
        <ActionIcon name="undo" size={16} />
      </button>
      <button
        type="button"
        class="annotation-toolbar__button"
        aria-label={labels.redo}
        {@attach fromAction(tooltip, () => labels.redoTitle)}
        disabled={!canRedo}
        onclick={onRedo}
      >
        <ActionIcon name="redo" size={16} />
      </button>
      <button
        type="button"
        class="annotation-toolbar__button"
        aria-label={labels.duplicateAsset}
        {@attach fromAction(tooltip, () => labels.duplicateAsset)}
        disabled={duplicateAssetDisabled}
        onclick={() => void onDuplicateAsset()}
      >
        <ActionIcon name="copy" size={16} />
      </button>
    {/if}
    <button
      type="button"
      class={['annotation-toolbar__button', { 'annotation-toolbar__button--active': panActive }]}
      aria-label={labels.panTool}
      aria-pressed={panActive}
      {@attach fromAction(tooltip, () => labels.panTool)}
      onclick={onPanToggle}
    >
      <ActionIcon name="hand" size={16} />
    </button>
    {#if !readOnly}
      {#each toolOptions as option (option.value)}
        <button
          type="button"
          class={[
            'annotation-toolbar__button',
            { 'annotation-toolbar__button--active': tool === option.value },
          ]}
          aria-label={option.label}
          aria-pressed={tool === option.value}
          {@attach fromAction(tooltip, () => option.label)}
          onclick={() => handleToolClick(option)}
        >
          <ActionIcon name={option.icon} size={16} />
        </button>
      {/each}
      {#each editToolOptions as option (option.value)}
        <button
          type="button"
          class={[
            'annotation-toolbar__button',
            { 'annotation-toolbar__button--active': editTool === option.value },
          ]}
          aria-label={option.label}
          aria-pressed={editTool === option.value}
          {@attach fromAction(tooltip, () => option.label)}
          onclick={() => handleEditToolClick(option)}
        >
          <ActionIcon name={option.icon} size={16} />
        </button>
      {/each}
      <button
        type="button"
        class="annotation-toolbar__button"
        aria-label={labels.rotateLeft}
        {@attach fromAction(tooltip, () => labels.rotateLeft)}
        onclick={onRotateLeft}
      >
        <ActionIcon name="rotate-ccw" size={16} />
      </button>

      <button
        type="button"
        class="annotation-toolbar__button"
        aria-label={labels.rotateRight}
        {@attach fromAction(tooltip, () => labels.rotateRight)}
        onclick={onRotateRight}
      >
        <ActionIcon name="rotate-cw" size={16} />
      </button>

      {#if fineRotationDegrees !== null}
        <button
          type="button"
          class={[
            'annotation-toolbar__button',
            { 'annotation-toolbar__button--active': fineRotationDrag?.direction === -1 },
          ]}
          aria-label={labels.fineRotateLeft}
          {@attach fromAction(
            tooltip,
            () => `${labels.fineRotateLeft} · ${labels.fineRotationAngle(fineRotationDegrees)}`
          )}
          disabled={!canFineRotateLeft}
          onclick={() => handleFineRotationClick(-1)}
          onpointerdown={(event) => startFineRotationDrag(-1, event)}
          onpointermove={handleFineRotationPointerMove}
          onpointerup={(event) => finishFineRotationDrag(event)}
          onpointercancel={(event) => finishFineRotationDrag(event, false)}
          onwheel={(event) => handleFineRotationWheel(-1, event)}
        >
          <ActionIcon name="rotate-fine-ccw" size={16} />
        </button>

        <button
          type="button"
          class={[
            'annotation-toolbar__button',
            { 'annotation-toolbar__button--active': fineRotationDrag?.direction === 1 },
          ]}
          aria-label={labels.fineRotateRight}
          {@attach fromAction(
            tooltip,
            () => `${labels.fineRotateRight} · ${labels.fineRotationAngle(fineRotationDegrees)}`
          )}
          disabled={!canFineRotateRight}
          onclick={() => handleFineRotationClick(1)}
          onpointerdown={(event) => startFineRotationDrag(1, event)}
          onpointermove={handleFineRotationPointerMove}
          onpointerup={(event) => finishFineRotationDrag(event)}
          onpointercancel={(event) => finishFineRotationDrag(event, false)}
          onwheel={(event) => handleFineRotationWheel(1, event)}
        >
          <ActionIcon name="rotate-fine-cw" size={16} />
        </button>
      {/if}

      {#if onPreprocess}
        <button
          type="button"
          class="annotation-toolbar__button"
          aria-label={labels.preprocess}
          {@attach fromAction(tooltip, () => labels.preprocess)}
          disabled={preprocessDisabled}
          onclick={() => void onPreprocess()}
        >
          <ActionIcon name="wand" size={16} />
        </button>
      {/if}
      {#if onUnwarp}
        <button
          type="button"
          class="annotation-toolbar__button"
          aria-label={labels.unwarp}
          {@attach fromAction(tooltip, () => labels.unwarp)}
          disabled={unwarping}
          onclick={() => void onUnwarp()}
        >
          <ActionIcon name="scan" size={16} />
        </button>
      {/if}
    {/if}

    {#if markup}
      {#each markup.tools as option (option.value)}
        <button
          type="button"
          class={[
            'annotation-toolbar__button',
            { 'annotation-toolbar__button--active': markup.tool === option.value },
          ]}
          data-testid={`markup-tool-${option.value}`}
          aria-label={option.label}
          aria-pressed={markup.tool === option.value}
          {@attach fromAction(tooltip, () => option.label)}
          onclick={() => markup.onToolChange(option.value)}
        >
          <ActionIcon name={option.icon} size={16} />
        </button>
      {/each}
    {/if}

    {#if zoomPercent !== null}
      <button
        type="button"
        class="annotation-toolbar__button"
        aria-label={labels.zoomIn}
        {@attach fromAction(tooltip, () => labels.zoomIn)}
        disabled={!canZoomIn}
        onclick={onZoomIn}
      >
        <ActionIcon name="zoom-in" size={16} />
      </button>

      <span class="annotation-toolbar__zoom" data-testid="toolbar-zoom-info">{zoomPercent}%</span>

      <button
        type="button"
        class="annotation-toolbar__button"
        aria-label={labels.zoomOut}
        {@attach fromAction(tooltip, () => labels.zoomOut)}
        disabled={!canZoomOut}
        onclick={onZoomOut}
      >
        <ActionIcon name="zoom-out" size={16} />
      </button>
    {/if}

    {#if !readOnly}
      {#each colors as option (option.value)}
        <button
          type="button"
          class={[
            'annotation-toolbar__swatch',
            { 'annotation-toolbar__swatch--active': color === option.value },
          ]}
          aria-label={labels.colorAriaLabel(option.label)}
          aria-pressed={color === option.value}
          {@attach fromAction(tooltip, () => option.label)}
          onclick={() => onColorChange(option.value)}
        >
          <span class="annotation-toolbar__swatch-fill" style={`background:${option.value}`}></span>
        </button>
      {/each}

      <button
        type="button"
        class="annotation-toolbar__button annotation-toolbar__button--danger"
        aria-label={labels.deleteSelected}
        {@attach fromAction(tooltip, () => labels.deleteSelected)}
        disabled={!hasSelection}
        onclick={onDeleteSelected}
      >
        <ActionIcon name="delete" size={16} />
      </button>
    {/if}

    {#if markup}
      {#each markup.colors as option (option.value)}
        <button
          type="button"
          class={[
            'annotation-toolbar__swatch',
            { 'annotation-toolbar__swatch--active': markup.color === option.value },
          ]}
          aria-label={markup.colorAriaLabel(option.value)}
          aria-pressed={markup.color === option.value}
          {@attach fromAction(tooltip, () => option.label)}
          onclick={() => markup.onColorChange(option.value)}
        >
          <span class="annotation-toolbar__swatch-fill" style={`background:${option.value}`}></span>
        </button>
      {/each}

      <button
        type="button"
        class="annotation-toolbar__button annotation-toolbar__button--danger"
        aria-label={markup.deleteLabel}
        {@attach fromAction(tooltip, () => markup.deleteLabel)}
        disabled={!markup.hasSelection}
        onclick={markup.onDeleteSelected}
      >
        <ActionIcon name="delete" size={16} />
      </button>
    {/if}

    <button
      type="button"
      class="annotation-toolbar__button annotation-toolbar__button--collapse"
      aria-label={labels.collapseToolbar}
      {@attach fromAction(tooltip, () => labels.collapseToolbarTitle)}
      onclick={() => (collapsed = true)}
    >
      <ActionIcon name="chevron-up" size={16} />
    </button>
  </div>
{/if}

<style>
  .annotation-toolbar,
  .annotation-toolbar__fab {
    --annotation-toolbar-scale: 1;
    --annotation-toolbar-control-size: calc(30px * var(--annotation-toolbar-scale));
    --annotation-toolbar-icon-size: calc(16px * var(--annotation-toolbar-scale));
    --annotation-toolbar-padding: calc(6px * var(--annotation-toolbar-scale));
    --annotation-toolbar-gap: calc(4px * var(--annotation-toolbar-scale));
    --annotation-toolbar-swatch-size: calc(13px * var(--annotation-toolbar-scale));
    --annotation-toolbar-radius: calc(8px * var(--annotation-toolbar-scale));
  }

  .annotation-toolbar {
    display: grid;
    grid-auto-flow: column;
    align-items: center;
    justify-items: center;
    gap: var(--annotation-toolbar-gap);
    width: max-content;
    max-width: 100%;
    min-width: 0;
    overflow: auto;
    scrollbar-width: thin;
    overscroll-behavior: contain;
    scroll-padding: var(--annotation-toolbar-padding);
    box-sizing: border-box;
    padding: var(--annotation-toolbar-padding);
    border: 1px solid var(--color-border);
    border-radius: var(--annotation-toolbar-radius);
    background: color-mix(in srgb, var(--color-surface-raised) 92%, transparent);
    box-shadow: var(--shadow-md);
    backdrop-filter: blur(10px);
    pointer-events: auto;
  }

  .annotation-toolbar[aria-orientation='horizontal'] {
    grid-auto-flow: row;
  }

  .annotation-toolbar[aria-orientation='vertical'] .annotation-toolbar__orientation :global(svg) {
    transform: rotate(90deg);
  }

  .annotation-toolbar[aria-orientation='horizontal'] .annotation-toolbar__orientation :global(svg) {
    transform: rotate(180deg);
  }

  .annotation-toolbar__fab {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: var(--annotation-toolbar-control-size);
    height: var(--annotation-toolbar-control-size);
    padding: 0;
    border: 1px solid var(--color-border);
    border-radius: var(--annotation-toolbar-radius);
    background: color-mix(in srgb, var(--color-surface-raised) 90%, transparent);
    box-shadow: var(--shadow-sm);
    backdrop-filter: blur(10px);
    color: var(--color-text-secondary);
    cursor: pointer;
    font-size: var(--font-size-md);
    line-height: var(--line-height-none);
    pointer-events: auto;
    transition:
      background-color var(--transition-base),
      color var(--transition-base);
  }

  .annotation-toolbar__fab:hover {
    background: var(--color-surface-raised);
    color: var(--color-text-primary);
  }

  .annotation-toolbar__zoom {
    min-width: calc(var(--annotation-toolbar-control-size) + 2px);
    max-width: calc(var(--annotation-toolbar-control-size) + 8px);
    padding-inline: 1px;
    text-align: center;
    font-family: var(--font-mono);
    font-size: calc(0.78rem * var(--annotation-toolbar-scale));
    color: var(--color-text-secondary);
    font-variant-numeric: tabular-nums;
  }

  .annotation-toolbar__button,
  .annotation-toolbar__swatch {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: var(--annotation-toolbar-control-size);
    height: var(--annotation-toolbar-control-size);
    flex: 0 0 var(--annotation-toolbar-control-size);
    padding: 0;
    border: 1px solid var(--color-border);
    border-radius: var(--annotation-toolbar-radius);
    background: var(--color-surface);
    color: var(--color-text-primary);
    cursor: pointer;
    transition:
      background-color var(--transition-base),
      border-color var(--transition-base),
      transform var(--transition-base);
  }

  .annotation-toolbar__button:hover:not(:disabled),
  .annotation-toolbar__swatch:hover:not(:disabled) {
    background: var(--color-surface-raised);
    border-color: var(--color-text-secondary);
  }

  .annotation-toolbar__button :global(svg),
  .annotation-toolbar__fab :global(svg) {
    width: var(--annotation-toolbar-icon-size);
    height: var(--annotation-toolbar-icon-size);
  }

  .annotation-toolbar__button:disabled,
  .annotation-toolbar__swatch:disabled {
    opacity: var(--opacity-disabled);
    cursor: not-allowed;
  }

  .annotation-toolbar__button:focus-visible,
  .annotation-toolbar__swatch:focus-visible,
  .annotation-toolbar__fab:focus-visible {
    outline: none;
    box-shadow: var(--focus-ring);
  }

  .annotation-toolbar__button--active,
  .annotation-toolbar__swatch--active {
    border-color: var(--color-accent);
    box-shadow: inset 0 0 0 1px var(--color-accent);
  }

  .annotation-toolbar__button--danger:disabled {
    border-color: var(--color-border);
  }

  .annotation-toolbar__button--danger:not(:disabled) {
    color: var(--color-danger);
  }

  .annotation-toolbar__button--collapse {
    color: var(--color-text-secondary);
    font-size: var(--font-size-lg);
  }

  .annotation-toolbar__button--collapse:hover {
    color: var(--color-text-primary);
  }

  .annotation-toolbar__swatch-fill {
    width: var(--annotation-toolbar-swatch-size);
    height: var(--annotation-toolbar-swatch-size);
    border-radius: var(--radius-full);
    border: 1px solid color-mix(in srgb, var(--color-text-primary) 35%, transparent);
  }

  @media (max-width: 420px), (max-height: 520px) {
    .annotation-toolbar {
      box-shadow: var(--shadow-sm);
    }
  }
</style>
