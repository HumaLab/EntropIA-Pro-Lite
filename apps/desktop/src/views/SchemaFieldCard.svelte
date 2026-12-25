<script lang="ts">
  import { fromAction } from 'svelte/attachments'
  import {
    ActionIcon,
    Checkbox,
    IconButton,
    Input,
    SelectTrigger,
    ToolbarMenu,
    tooltip,
    type ToolbarMenuItem,
  } from '@entropia/ui'
  import { t } from '$lib/i18n'
  import type { Snippet } from 'svelte'
  import type { SchemaFieldDraft } from '$lib/extraction-schemas'

  /**
   * One extraction-schema field as a compact card: a single main row
   * (drag handle, position, name, type, toggles, actions) plus the full
   * width description — and allowed values for text fields — below it.
   * The parent owns order, keys, drafts and focus; the card renders,
   * forwards events, and captures the reorder pointer on its handle.
   *
   * Labels are compact on purpose: the name, description and allowed
   * inputs carry a placeholder plus an accessible name (no visible label
   * stacked above them). The only visible caption kept is «Tipo» — a bare
   * «Texto»/«Número»/… gives no hint of what the menu chooses — and the
   * checkboxes label themselves with their own text.
   */

  interface Props {
    /** The draft field to render; the card mutates its properties in place. */
    field: SchemaFieldDraft
    nested?: boolean
    children?: Snippet
    /** Zero-based position of the field in the draft. */
    index: number
    /** How many fields the draft holds (drives the disabled states). */
    total: number
    /** The plain-text draft of the allowed values for this field. */
    allowedText: string
    /** The translated label of the current type (for the type trigger). */
    typeLabel: string
    /** The type menu entries for this field. */
    typeItems: ToolbarMenuItem[]
    /** This card is being dragged: lifted, never animated. */
    dragging?: boolean
    /** Where the dragged field would land relative to this card. */
    dropIndicator?: 'before' | 'after' | null
    onmoveup: () => void
    onmovedown: () => void
    oninsertbelow: () => void
    onduplicate: () => void
    onremove: () => void
    onallowedinput: (text: string) => void
    onreorderstart: (event: PointerEvent) => void
    onreordermove: (event: PointerEvent) => void
    onreorderend: (event: PointerEvent) => void
    onreordercancel: () => void
  }

  let {
    field = $bindable(),
    nested = false,
    children,
    index,
    total,
    allowedText,
    typeLabel,
    typeItems,
    dragging = false,
    dropIndicator = null,
    onmoveup,
    onmovedown,
    oninsertbelow,
    onduplicate,
    onremove,
    onallowedinput,
    onreorderstart,
    onreordermove,
    onreorderend,
    onreordercancel,
  }: Props = $props()

  const displayName = $derived(field.name.trim() || t('batch.schemaFieldUnnamed'))
  const cardLabel = $derived(`${t('batch.schemaFieldName')} ${index + 1}: ${displayName}`)
  const isText = $derived((field.type ?? 'text') === 'text')
  const typeControlId = $derived(`schema-field-${field.key}-type`)

  // HTML5 DnD never fires here (see pointer-reorder.ts: Tauri keeps
  // `dragDropEnabled` on for the file drop), so the handle captures the
  // pointer and the panel maps its height to a list slot instead.
  function handlePointerDown(event: PointerEvent) {
    if (event.pointerType === 'mouse' && event.button !== 0) return
    const target = event.currentTarget as HTMLElement | null
    try {
      target?.setPointerCapture?.(event.pointerId)
    } catch {
      // An inactive pointer (tests) or a handle unmounted mid-gesture:
      // the drag still tracks through the panel's pointer handlers.
    }
    onreorderstart(event)
  }

  // The handle is keyboard-operable with the same actions as the buttons;
  // Escape aborts a pointer drag in progress (a no-op otherwise).
  function handleKeyDown(event: KeyboardEvent) {
    if (event.key === 'ArrowUp') {
      event.preventDefault()
      onmoveup()
    } else if (event.key === 'ArrowDown') {
      event.preventDefault()
      onmovedown()
    } else if (event.key === 'Escape') {
      onreordercancel()
    }
  }
</script>

<article
  class={[
    'schema-field-card',
    {
      'schema-field-card--dragging': dragging,
      'schema-field-card--drop-target': dropIndicator !== null,
      'schema-field-card--drop-before': dropIndicator === 'before',
      'schema-field-card--drop-after': dropIndicator === 'after',
    },
  ]}
  role="group"
  aria-label={cardLabel}
  data-field-key={field.key}
  tabindex="-1"
>
  <div class="schema-field-card__row schema-field-card__row--main">
    <button
      type="button"
      class="schema-field-card__handle"
      {@attach fromAction(tooltip, () => t('batch.schemaFieldDragHandle'))}
      aria-label={t('batch.schemaFieldDragHandle')}
      data-handle="true"
      onpointerdown={handlePointerDown}
      onpointermove={onreordermove}
      onpointerup={onreorderend}
      onpointercancel={onreordercancel}
      onkeydown={handleKeyDown}
    >
      <ActionIcon name="hand" size={14} />
    </button>
    <span class="schema-field-card__position" aria-hidden="true">{index + 1}</span>
    <span class="schema-field-card__name">
      <Input
        size="sm"
        bind:value={field.name}
        placeholder={t('batch.schemaFieldName')}
        aria-label={t('batch.schemaFieldName')}
        data-field="name"
      />
    </span>
    <span class="schema-field-card__type">
      <span class="schema-field-card__type-caption" id="{typeControlId}-label" aria-hidden="true">
        {t('batch.schemaFieldType')}
      </span>
      <ToolbarMenu label={t('batch.schemaFieldType')} items={typeItems}>
        {#snippet trigger(triggerProps, { open })}
          <!-- Named by its caption, then by itself: the current choice. -->
          <SelectTrigger
            {...triggerProps}
            id={typeControlId}
            size="sm"
            {open}
            label={typeLabel}
            disabled={!!field.children?.length}
            aria-labelledby="{typeControlId}-label {typeControlId}"
          />
        {/snippet}
      </ToolbarMenu>
    </span>
    <span class="schema-field-card__check">
      <Checkbox
        size="sm"
        checked={field.required ?? false}
        onchange={(next) => (field.required = next)}
      >
        {t('batch.schemaFieldRequired')}
      </Checkbox>
    </span>
    <span class="schema-field-card__check">
      <Checkbox size="sm" checked={field.repeatable} onchange={(next) => (field.repeatable = next)}>
        {t('batch.schemaFieldRepeatable')}
      </Checkbox>
    </span>
    <span class="schema-field-card__actions">
      <IconButton
        size="sm"
        variant="ghost"
        label={t('batch.schemaFieldMoveUp')}
        title={t('batch.schemaFieldMoveUp')}
        disabled={index === 0}
        onclick={onmoveup}
        data-action="move-up"
      >
        <ActionIcon name="chevron-up" size={14} />
      </IconButton>
      <IconButton
        size="sm"
        variant="ghost"
        label={t('batch.schemaFieldMoveDown')}
        title={t('batch.schemaFieldMoveDown')}
        disabled={index === total - 1}
        onclick={onmovedown}
        data-action="move-down"
      >
        <ActionIcon name="chevron-down" size={14} />
      </IconButton>
      <IconButton
        size="sm"
        variant="ghost"
        label={t('batch.schemaFieldInsertBelow')}
        title={t('batch.schemaFieldInsertBelow')}
        onclick={oninsertbelow}
        data-action="insert-below"
      >
        <ActionIcon name="add" size={14} />
      </IconButton>
      <IconButton
        size="sm"
        variant="ghost"
        label={t('batch.schemaFieldDuplicate')}
        title={t('batch.schemaFieldDuplicate')}
        onclick={onduplicate}
        data-action="duplicate"
      >
        <ActionIcon name="copy" size={14} />
      </IconButton>
      <IconButton
        size="sm"
        variant="ghost"
        hoverTone="danger"
        label={t('batch.schemaFieldRemove')}
        title={t('batch.schemaFieldRemove')}
        disabled={!nested && total <= 1}
        onclick={onremove}
        data-action="remove"
      >
        <ActionIcon name="delete" size={14} />
      </IconButton>
    </span>
  </div>
  <div class="schema-field-card__row schema-field-card__row--sub">
    <span class="schema-field-card__description">
      <Input
        size="sm"
        bind:value={field.description}
        placeholder={t('batch.schemaFieldDescription')}
        aria-label={t('batch.schemaFieldDescription')}
        data-field="description"
      />
    </span>
    {#if isText}
      <span
        class="schema-field-card__allowed"
        {@attach fromAction(tooltip, () => t('batch.schemaFieldAllowedHint'))}
      >
        <Input
          size="sm"
          value={allowedText}
          oninput={(event) => {
            onallowedinput(event.currentTarget.value)
          }}
          placeholder={t('batch.schemaFieldAllowedPlaceholder')}
          aria-label={t('batch.schemaFieldAllowed')}
          data-field="allowed"
        />
      </span>
    {/if}
  </div>
  {@render children?.()}
</article>

<style>
  .schema-field-card {
    display: grid;
    gap: var(--space-1);
    padding: var(--space-1) var(--space-2);
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-surface);
  }

  /* The focus ring belongs on the whole card when it takes focus after a
     delete (delegated focus), never on the drag handle alone: the handle is
     a bare grip, its button shape would read as an action. */
  .schema-field-card:focus {
    outline: none;
  }

  .schema-field-card:focus-visible {
    box-shadow: var(--focus-ring);
  }

  .schema-field-card--dragging {
    border-color: var(--color-accent);
    box-shadow: var(--focus-ring);
  }

  .schema-field-card--drop-target {
    border-color: var(--color-accent);
    box-shadow: var(--focus-ring);
  }

  .schema-field-card--drop-before {
    border-top: 2px solid var(--color-accent);
  }

  .schema-field-card--drop-after {
    border-bottom: 2px solid var(--color-accent);
  }

  .schema-field-card__row {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-1) var(--space-2);
  }

  .schema-field-card__row--main {
    align-items: center;
  }

  .schema-field-card__handle {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    flex: none;
    padding: var(--space-1);
    border: 1px solid transparent;
    border-radius: var(--radius-control);
    background: transparent;
    color: var(--color-text-secondary);
    cursor: grab;
    /* The pointer drives the reorder (with capture), never a scroll. */
    touch-action: none;
  }

  .schema-field-card__handle:active {
    cursor: grabbing;
  }

  .schema-field-card__handle:focus-visible {
    outline: none;
    box-shadow: var(--focus-ring);
  }

  .schema-field-card__position {
    flex: none;
    min-width: 1.5ch;
    text-align: end;
    font-family: var(--font-ui);
    font-size: var(--font-size-xs);
    color: var(--color-text-secondary);
    user-select: none;
  }

  .schema-field-card__name {
    flex: 1 1 10rem;
    min-width: 0;
  }

  .schema-field-card__type {
    display: inline-flex;
    flex: none;
    align-items: center;
    gap: var(--space-1);
  }

  .schema-field-card__type-caption {
    font-family: var(--font-ui);
    font-size: var(--font-size-xs);
    font-weight: var(--font-weight-medium);
    color: var(--color-text-secondary);
    user-select: none;
  }

  /* The row shares one control height (`sm`, capped at its token through
     the components' `size` prop): the toggle wrappers pin to it here, in
     this view, instead of restyling the shared component. */
  .schema-field-card__check {
    display: inline-flex;
    flex: none;
    align-items: center;
    min-height: var(--control-height-sm);
    font-size: var(--font-size-xs);
    white-space: nowrap;
  }

  /* The checked row paints a bordered chip inside the child Checkbox
     (background + border on `:has(input:checked)`), which the card's scoped
     CSS cannot reach without `:global`. Neutralize it here — in this card
     only, never in the shared component — so both toggles keep the same
     plain inline look whether checked or not. The child's own focus ring
     and reduced-motion rules still apply. */
  .schema-field-card__check :global(.checkbox),
  .schema-field-card__check :global(.checkbox:hover),
  .schema-field-card__check :global(.checkbox:has(input:checked)) {
    background: transparent;
    border-color: transparent;
  }

  .schema-field-card__actions {
    display: inline-flex;
    flex: none;
    align-items: center;
    gap: var(--space-1);
    margin-inline-start: auto;
  }

  .schema-field-card__description {
    flex: 3 1 12rem;
    min-width: 0;
  }

  .schema-field-card__allowed {
    flex: 2 1 8rem;
    min-width: 0;
  }

  /* The list adapts to the panel width (the `schema-fields` container the
     panel establishes), not the window: a split pane is rarely the
     window's width. Narrow: the name takes the full first line, then type
     plus toggles wrap below with the actions still reachable; the two
     full-width fields stack instead of sharing the line. */
  @container schema-fields (max-width: 40rem) {
    .schema-field-card__name {
      flex-basis: 100%;
    }
  }

  @container schema-fields (max-width: 32.5rem) {
    .schema-field-card__row--sub {
      flex-direction: column;
      flex-wrap: nowrap;
    }

    .schema-field-card__description,
    .schema-field-card__allowed {
      flex-basis: 100%;
    }
  }

  /* No transitions on the card: with `prefers-reduced-motion` a reorder
     must not animate, so the drop indicator and the lifted card appear
     without motion. */
  @media (prefers-reduced-motion: reduce) {
    .schema-field-card__handle {
      cursor: default;
    }
  }
</style>
