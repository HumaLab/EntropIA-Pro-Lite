<script lang="ts">
  import { Button, Dialog, Textarea } from '@entropia/ui'
  import { t } from '$lib/i18n'
  import {
    editExtractionRecord,
    restoreExtractionRecord,
    type ExtractionRecord,
    type ExtractionRecordRow,
    type SchemaField,
  } from '$lib/extraction-schemas'

  let {
    row,
    fields,
    onsaved,
    onclose,
  }: {
    row: ExtractionRecordRow
    fields?: SchemaField[]
    onsaved: () => void
    onclose: () => void
  } = $props()

  let draft = $state<ExtractionRecord | null>(null)
  let confirming = $state(false)
  let saving = $state(false)
  let error = $state('')
  const editable = $derived(row.id && row.version_no != null && fields?.length)

  function edit() {
    // Findings belong to the expected snapshot, not to the user's corrections.
    const { _issues, ...data } = $state.snapshot(row.record)
    draft = data
  }

  function add(record: ExtractionRecord, field: SchemaField) {
    const current = record[field.name]
    if (field.type === 'group') {
      const child: ExtractionRecord = Object.fromEntries(
        (field.children ?? []).map((f) => [f.name, f.repeatable ? [] : null])
      )
      record[field.name] = field.repeatable
        ? [...((current as ExtractionRecord[]) ?? []), child]
        : child
    } else {
      record[field.name] = [...((current as string[]) ?? []), '']
    }
  }

  async function save() {
    if (saving || !editable || !row.id) return
    saving = true
    error = ''
    try {
      const expected = $state.snapshot(row.record)
      if (draft) await editExtractionRecord(row.id, expected, $state.snapshot(draft))
      else if (confirming && row.edited) await restoreExtractionRecord(row.id, expected)
      else return
      onsaved()
    } catch (failure) {
      error = failure instanceof Error ? failure.message : String(failure)
    } finally {
      saving = false
    }
  }
</script>

{#snippet details(record: ExtractionRecord, definitions: SchemaField[])}
  {const names = $derived([
    ...new Set([...definitions.map((field) => field.name), ...Object.keys(record)]),
  ])}
  {#each names as name (name)}
    {#if name !== '_issues'}
      {const field = $derived(definitions.find((f) => f.name === name))}
      {const value = $derived(Object.hasOwn(record, name) ? record[name] : null)}
      {const items = $derived(Array.isArray(value) ? value : value == null ? [] : [value])}
      {#if draft && field && !field.repeatable && field.type !== 'group'}
        <Textarea
          label={name}
          rows={1}
          autosize
          disabled={saving}
          value={typeof value === 'string' ? value : ''}
          oninput={(e) => (record[name] = e.currentTarget.value || null)}
        />
      {:else}
        <div class="field">
          <strong>{name}{Array.isArray(value) ? ` (${items.length})` : ''}</strong>
          {#each items as item, index (index)}
            {const label = $derived(Array.isArray(value) ? `${name} ${index + 1}` : name)}
            <div class="entry" role="group" aria-label={label}>
              {#if typeof item === 'object'}
                {#if Array.isArray(value)}<strong>{label}</strong>{/if}
                {@render details(item as ExtractionRecord, field?.children ?? [])}
              {:else if draft && field && Array.isArray(value)}
                <Textarea
                  {label}
                  rows={1}
                  autosize
                  disabled={saving}
                  value={item}
                  oninput={(e) => (value[index] = e.currentTarget.value)}
                />
              {:else}
                <span>{item}</span>
              {/if}
              {#if draft && field}
                <Button
                  size="sm"
                  variant="ghost"
                  disabled={saving}
                  onclick={() => {
                    if (Array.isArray(value)) value.splice(index, 1)
                    else record[name] = null
                  }}
                >
                  {t('batch.schemaRecordRemove')}
                </Button>
              {/if}
            </div>
          {:else}
            <span>—</span>
          {/each}
          {#if draft && field && (field.repeatable || !items.length)}
            <Button size="sm" variant="ghost" disabled={saving} onclick={() => add(record, field)}>
              {t('batch.schemaRecordAdd', { field: name })}
            </Button>
          {/if}
        </div>
      {/if}
    {/if}
  {/each}
{/snippet}

<Dialog
  title={row.item_title}
  size="lg"
  dismissible={!draft && !saving}
  {onclose}
  eyebrow={row.version_no == null ? t('batch.schemaVersionLegacy') : `v${row.version_no}`}
>
  {#if confirming}
    <p role="alert">{t('batch.schemaRecordRestoreWarning')}</p>
  {:else}
    {@render details(draft ?? row.record, fields ?? [])}
  {/if}
  {#snippet footer()}
    {#if error}<span role="alert">{error}</span>{/if}
    <Button variant="ghost" disabled={saving} onclick={onclose}>
      {draft || confirming ? t('batch.schemaCancel') : t('home.importDialog.close')}
    </Button>
    {#if editable}
      {#if draft || confirming}
        <Button loading={saving} disabled={saving} onclick={save}>
          {draft ? t('batch.flowSave') : t('batch.schemaRecordRestore')}
        </Button>
      {:else}
        {#if row.edited}
          <Button variant="ghost" onclick={() => (confirming = true)}>
            {t('batch.schemaRecordRestore')}
          </Button>
        {/if}
        <Button onclick={edit}>{t('batch.schemaEdit')}</Button>
      {/if}
    {/if}
  {/snippet}
</Dialog>

<style>
  .field,
  .entry {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    justify-items: start;
    gap: var(--space-2);
    width: 100%;
    overflow-wrap: anywhere;
    font-size: var(--font-size-sm);
  }
  .entry {
    box-sizing: border-box;
    border-left: 2px solid var(--border-subtle);
    padding-left: var(--space-3);
  }
  .entry span {
    white-space: pre-wrap;
  }
  span[role='alert'] {
    color: var(--color-danger);
  }
</style>
