<script lang="ts">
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
  import type { SchemaFieldDraft } from '$lib/extraction-schemas'

  /**
   * One extraction-schema field as a self-contained card: a bordered group
   * with a header row (drag handle, position/name, move/insert/duplicate/
   * delete actions) and the field inputs below it. The parent owns order,
   * keys, drafts and focus; the card only renders and forwards events.
   */

  interface Props {
    /** The draft field to render; the card mutates its properties in place. */
    field: SchemaFieldDraft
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
    /** A field is being dragged over this card as a drop target. */
    dropTarget?: boolean
    /** Where the dragged field would land relative to this card. */
    dropPosition?: 'before' | 'after' | null
    onmoveup: () => void
    onmovedown: () => void
    oninsertbelow: () => void
    onduplicate: () => void
    onremove: () => void
    onallowedinput: (text: string) => void
    onfielddragstart: (event: DragEvent) => void
    onfielddragover: (event: DragEvent) => void
    onfielddragleave: (event: DragEvent) => void
    onfielddrop: (event: DragEvent) => void
    onfielddragend: (event: DragEvent) => void
  }

  let {
    field,
    index,
    total,
    allowedText,
    typeLabel,
    typeItems,
    dropTarget = false,
    dropPosition = null,
    onmoveup,
    onmovedown,
    oninsertbelow,
    onduplicate,
    onremove,
    onallowedinput,
    onfielddragstart,
    onfielddragover,
    onfielddragleave,
    onfielddrop,
    onfielddragend,
  }: Props = $props()

  const displayName = $derived(field.name.trim() || t('batch.schemaFieldUnnamed'))
  const cardLabel = $derived(`${t('batch.schemaFieldName')} ${index + 1}: ${displayName}`)
  const isText = $derived((field.type ?? 'text') === 'text')
  const typeControlId = $derived(`schema-field-${field.key}-type`)
</script>

<article
  class="schema-field-card"
  class:schema-field-card--drop-target={dropTarget}
  class:schema-field-card--drop-before={dropTarget && dropPosition === 'before'}
  class:schema-field-card--drop-after={dropTarget && dropPosition === 'after'}
  role="group"
  aria-label={cardLabel}
  data-field-key={field.key}
  tabindex="-1"
  ondragover={onfielddragover}
  ondragleave={onfielddragleave}
  ondrop={onfielddrop}
>
  <div class="schema-field-card__header">
    <button
      type="button"
      class="schema-field-card__handle"
      draggable="true"
      use:tooltip={t('batch.schemaFieldDragHandle')}
      aria-label={t('batch.schemaFieldDragHandle')}
      data-handle="true"
      ondragstart={onfielddragstart}
      ondragend={onfielddragend}
    >
      <ActionIcon name="hand" size={14} />
    </button>
    <span class="schema-field-card__title" aria-hidden="true">{cardLabel}</span>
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
        disabled={total <= 1}
        onclick={onremove}
        data-action="remove"
      >
        <ActionIcon name="delete" size={14} />
      </IconButton>
    </span>
  </div>
  <div class="schema-field-card__body">
    <Input bind:value={field.name} label={t('batch.schemaFieldName')} data-field="name" />
    <Input
      bind:value={field.description}
      label={t('batch.schemaFieldDescription')}
      data-field="description"
    />
    <div class="schema-field-card__type">
      <span class="schema-field-card__type-label" id="{typeControlId}-label">
        {t('batch.schemaFieldType')}
      </span>
      <ToolbarMenu label={t('batch.schemaFieldType')} items={typeItems}>
        {#snippet trigger(triggerProps, { open })}
          <!-- Named by its label, then by itself: the current choice. -->
          <SelectTrigger
            {...triggerProps}
            id={typeControlId}
            size="sm"
            {open}
            label={typeLabel}
            aria-labelledby="{typeControlId}-label {typeControlId}"
          />
        {/snippet}
      </ToolbarMenu>
    </div>
    <Checkbox checked={field.required ?? false} onchange={(next) => (field.required = next)}>
      {t('batch.schemaFieldRequired')}
    </Checkbox>
    <Checkbox checked={field.repeatable} onchange={(next) => (field.repeatable = next)}>
      {t('batch.schemaFieldRepeatable')}
    </Checkbox>
    {#if isText}
      <Input
        value={allowedText}
        oninput={(event) => {
          onallowedinput(event.currentTarget.value)
        }}
        label={t('batch.schemaFieldAllowed')}
        data-field="allowed"
      />
    {/if}
  </div>
</article>

<style>
  .schema-field-card {
    display: grid;
    gap: var(--space-2);
    padding: var(--space-2);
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

  .schema-field-card__header {
    display: flex;
    align-items: center;
    gap: var(--space-1);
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
  }

  .schema-field-card__handle:active {
    cursor: grabbing;
  }

  .schema-field-card__handle:focus-visible {
    outline: none;
    box-shadow: var(--focus-ring);
  }

  .schema-field-card__title {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-family: var(--font-ui);
    font-size: var(--font-size-sm);
    font-weight: var(--font-weight-medium);
    color: var(--color-text-primary);
    user-select: none;
  }

  .schema-field-card__actions {
    display: inline-flex;
    align-items: center;
    gap: var(--space-1);
    margin-left: auto;
  }

  .schema-field-card__body {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-end;
    gap: var(--space-2);
  }

  .schema-field-card__type-label {
    font-family: var(--font-ui);
    font-size: var(--font-size-xs);
    font-weight: var(--font-weight-medium);
    color: var(--color-text-secondary);
    user-select: none;
  }

  /* No transitions on the card: with `prefers-reduced-motion` a reorder
     must not animate, so the drop indicator appears without motion. */
  @media (prefers-reduced-motion: reduce) {
    .schema-field-card__handle {
      cursor: default;
    }
  }
</style>
