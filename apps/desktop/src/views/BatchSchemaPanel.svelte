<script lang="ts">
  import { tick } from 'svelte'
  import {
    ActionIcon,
    Button,
    IconButton,
    Input,
    SelectTrigger,
    ToolbarMenu,
    type ToolbarMenuItem,
  } from '@entropia/ui'
  import { t } from '$lib/i18n'
  import { describeLlmError, llmErrorCode } from '$lib/llm-errors'
  import { settingsGet, settingsSet, SETTINGS_KEYS } from '$lib/settings'
  import { LOCAL_ML } from '$lib/capabilities'
  import {
    customKeyForSchema,
    MODEL_FIELDS,
    providerKeyFor,
    routeFor,
    type EngineState,
    type LlmModeSetting,
    type ModelRoute,
  } from '$lib/model-fields'
  import {
    blankFieldDraft,
    deleteSchema,
    listSchemas,
    newFieldKey,
    saveSchema,
    stripFieldKeys,
    toFieldDrafts,
    type ExtractionSchema,
    type SchemaFieldDraft,
  } from '$lib/extraction-schemas'
  import ModelPicker from '../components/ModelPicker.svelte'
  import SchemaResultsExplorer from './SchemaResultsExplorer.svelte'
  import SchemaFieldCard from './SchemaFieldCard.svelte'

  /**
   * Extraction with a user-defined schema (T-51), under the batch operations.
   *
   * Pick the schema the next batch runs (or none), write a new one, and look
   * at what earlier batches extracted with it, in the results explorer.
   */

  interface Props {
    /** The schema the next batch runs; '' runs none. */
    schemaId: string
  }

  let { schemaId = $bindable('') }: Props = $props()

  let schemas = $state<ExtractionSchema[]>([])
  /**
   * The schema being edited, with client-only keys on every field so field
   * state follows the field, not its array index (see SchemaFieldDraft).
   * The keys never leave the editor: saving strips them.
   */
  type EditingSchema = Omit<ExtractionSchema, 'fields'> & { fields: SchemaFieldDraft[] }
  let editing = $state<EditingSchema | null>(null)
  let showResults = $state(false)
  let error = $state('')
  let busy = $state(false)
  /** Where the editor DOM lives, for delegated post-action focus. */
  let editorRoot = $state<HTMLDivElement | null>(null)
  /** Polite announcement of the last reorder (field moves only). */
  let announcement = $state('')
  /** The key of the field being dragged, if any. */
  let draggingKey = $state<string | null>(null)
  /** The card currently under the dragged field, if any. */
  let dropTargetKey = $state<string | null>(null)
  /** Where the dragged field would land relative to the drop target. */
  let dropPosition = $state<'before' | 'after' | null>(null)

  // Engine state for the schema route (S1, ENT-004b): the explicit
  // `schema_provider` pin wins; without one the legacy URL rule applies.
  // Each slot persists to its own keys: the OpenRouter id lives in the
  // schema column, the custom-server id in
  // `extraction_schema_model_custom_server:<id>`; switching never clears.
  let llmMode = $state<LlmModeSetting>('openrouter')
  let customUrl = $state('')
  let schemaProvider = $state<ModelRoute | null>(null)
  let openrouterEnabled = $state(true)
  let customServerEnabled = $state(true)
  let editingCustomModel = $state('')
  const schemaRoute = $derived(
    routeFor('schema', {
      variant: LOCAL_ML ? 'pro' : 'lite',
      llmMode,
      customUrl,
      providers: schemaProvider ? { schema: schemaProvider } : {},
    } satisfies EngineState)
  )
  /** Remote providers the picker may list: only the enabled ones. */
  const schemaProviders = $derived<ModelRoute[]>([
    ...(openrouterEnabled ? (['openrouter'] as const) : []),
    ...(customServerEnabled ? (['custom'] as const) : []),
  ])

  async function loadEngine() {
    try {
      const [mode, url, pin, openrouterOn, customOn] = await Promise.all([
        settingsGet('llm_mode'),
        settingsGet('openai_compatible_base_url'),
        settingsGet(providerKeyFor('schema')),
        settingsGet(SETTINGS_KEYS.OPENROUTER_ENABLED),
        settingsGet(SETTINGS_KEYS.OPENAI_COMPATIBLE_ENABLED),
      ])
      if (mode === 'local' || mode === 'openrouter' || mode === 'auto') llmMode = mode
      customUrl = url?.trim() ?? ''
      schemaProvider = pin === 'openrouter' || pin === 'custom' || pin === 'local' ? pin : null
      // Absent or blank means on; only an explicit off word disables.
      const off = (raw: string | null) =>
        !!raw?.trim() && ['0', 'false', 'no', 'off'].includes(raw.trim().toLowerCase())
      openrouterEnabled = !off(openrouterOn)
      customServerEnabled = !off(customOn)
    } catch {
      // Without settings the field stays on the OpenRouter route.
    }
  }

  $effect(() => {
    loadEngine()
  })

  // Each schema keeps its own custom-server id; a new schema has none yet.
  $effect(() => {
    const id = editing?.id
    editingCustomModel = ''
    if (!id) return
    let alive = true
    settingsGet(customKeyForSchema(id))
      .then((stored) => {
        if (alive) editingCustomModel = stored?.trim() ?? ''
      })
      .catch(() => {})
    return () => {
      alive = false
    }
  })

  /** A merged pick writes the provider pin and the matching slot together. */
  function chooseEditingModel(selection: { provider: ModelRoute; modelId: string }) {
    schemaProvider = selection.provider
    if (selection.provider === 'custom') editingCustomModel = selection.modelId
    else if (selection.provider === 'openrouter' && editing) editing.model = selection.modelId
    // local: the engine id is fixed; both slots stay exactly as stored.
  }

  const current = $derived(schemas.find((schema) => schema.id === schemaId) ?? null)

  const schemaItems = $derived<ToolbarMenuItem[]>([
    {
      kind: 'radio',
      id: '',
      label: t('batch.schemaNone'),
      checked: schemaId === '',
      onselect: () => (schemaId = ''),
    },
    ...schemas.map((schema) => ({
      kind: 'radio' as const,
      id: schema.id,
      label: schema.name,
      checked: schemaId === schema.id,
      onselect: () => (schemaId = schema.id),
    })),
  ])

  async function reload() {
    try {
      schemas = (await listSchemas()) ?? []
      if (schemaId && !schemas.some((schema) => schema.id === schemaId)) schemaId = ''
    } catch (failure) {
      error = String(failure)
    }
  }

  $effect(() => {
    reload()
  })

  // A different schema hides the explorer until "Ver resultados" again.
  $effect(() => {
    void schemaId
    showResults = false
  })

  function blankSchema(): EditingSchema {
    return {
      id: '',
      name: '',
      model: '',
      fields: [blankFieldDraft()],
    }
  }

  /** Start an edit session with a clean announcement and fresh field keys. */
  function newEditing() {
    announcement = ''
    editing = blankSchema()
  }

  /** Comma-separated allowed values, trimmed with empty entries dropped. */
  function parseAllowed(text: string): string[] {
    return text
      .split(',')
      .map((part) => part.trim())
      .filter((part) => part !== '')
  }

  // The allowed-values inputs edit plain text; the field holds the parsed
  // list. Drafts live outside the schema so typing never mutates saved data,
  // keyed by the field's client key so they follow the field across moves.
  let allowedDrafts = $state<Record<string, string>>({})
  // A new edit session drops the previous session's drafts; typing in the
  // editor keeps the `editing` reference, so its own drafts survive it.
  $effect(() => {
    void editing
    allowedDrafts = {}
    draggingKey = null
    dropTargetKey = null
    dropPosition = null
  })

  function allowedText(field: SchemaFieldDraft): string {
    return allowedDrafts[field.key] ?? (field.allowed_values ?? []).join(', ')
  }

  /** Focus a control of a field card after a move/insert/duplicate/delete.
      When the selector finds nothing (or a now-disabled button), focus
      falls back to the card itself so keyboard users never lose place. */
  async function focusFieldControl(key: string, selector: string | null) {
    await tick()
    const card = editorRoot?.querySelector<HTMLElement>(`[data-field-key="${key}"]`)
    const target = selector ? card?.querySelector<HTMLElement>(selector) : null
    if (target && !(target as HTMLButtonElement).disabled) target.focus()
    else card?.focus()
  }

  /** Announce a move in the new position ("Sujeto movido a la posición 2 de 3"). */
  function announceMove(moved: SchemaFieldDraft, position: number, total: number) {
    const name = moved.name.trim() || t('batch.schemaFieldUnnamed')
    announcement = t('batch.schemaFieldMoved', { name, position, total })
  }

  function moveField(key: string, delta: -1 | 1) {
    const draft = editing
    if (!draft) return
    const at = draft.fields.findIndex((field) => field.key === key)
    const other = at + delta
    if (at < 0 || other < 0 || other >= draft.fields.length) return
    const moved = draft.fields[at]!
    draft.fields[at] = draft.fields[other]!
    draft.fields[other] = moved
    announceMove(moved, other + 1, draft.fields.length)
    void focusFieldControl(key, `[data-action="${delta < 0 ? 'move-up' : 'move-down'}"]`)
  }

  /** Insert an empty field below `key`, or append when `key` is null. */
  function insertBelow(key: string | null) {
    const draft = editing
    if (!draft) return
    const fresh = blankFieldDraft()
    if (key === null) draft.fields.push(fresh)
    else {
      const at = draft.fields.findIndex((field) => field.key === key)
      if (at < 0) return
      draft.fields.splice(at + 1, 0, fresh)
    }
    void focusFieldControl(fresh.key, '[data-field="name"]')
  }

  function duplicateField(key: string) {
    const draft = editing
    if (!draft) return
    const at = draft.fields.findIndex((field) => field.key === key)
    if (at < 0) return
    const source = draft.fields[at]!
    const copy: SchemaFieldDraft = {
      ...source,
      name: `${source.name}${t('batch.schemaFieldCopySuffix')}`,
      allowed_values: [...(source.allowed_values ?? [])],
      key: newFieldKey(),
    }
    allowedDrafts[copy.key] = allowedText(source)
    draft.fields.splice(at + 1, 0, copy)
    void focusFieldControl(copy.key, '[data-field="name"]')
  }

  function removeField(key: string) {
    const draft = editing
    if (!draft || draft.fields.length <= 1) return
    const at = draft.fields.findIndex((field) => field.key === key)
    if (at < 0) return
    draft.fields.splice(at, 1)
    delete allowedDrafts[key]
    // Focus the card that took the deleted one's place (next, or previous
    // when the last one went).
    const next = draft.fields[Math.min(at, draft.fields.length - 1)]!
    void focusFieldControl(next.key, null)
  }

  // Drag and drop reorders through the same keyed fields as the buttons:
  // no existing list in the app drags to reorder (CollectionView only
  // highlights file drops, TabStrip has no DnD), so the cards use native
  // HTML5 DnD on the handle, with the buttons as the keyboard path.
  function handleDragStart(event: DragEvent, key: string) {
    draggingKey = key
    dropTargetKey = null
    dropPosition = null
    if (event.dataTransfer) {
      event.dataTransfer.effectAllowed = 'move'
      try {
        event.dataTransfer.setData('text/plain', key)
      } catch {
        // A test double without setData still drags by key state.
      }
    }
  }

  function handleDragOver(event: DragEvent, key: string) {
    // Without preventDefault the drop never fires.
    event.preventDefault()
    if (event.dataTransfer) event.dataTransfer.dropEffect = 'move'
    const draft = editing
    if (!draft || !draggingKey || draggingKey === key) {
      dropTargetKey = null
      dropPosition = null
      return
    }
    const from = draft.fields.findIndex((field) => field.key === draggingKey)
    const to = draft.fields.findIndex((field) => field.key === key)
    if (from < 0 || to < 0) return
    dropTargetKey = key
    dropPosition = from < to ? 'after' : 'before'
  }

  function handleDragLeave(event: DragEvent) {
    // Dragleave fires on every child hop: only clear when truly outside.
    const current = event.currentTarget as HTMLElement | null
    const related = event.relatedTarget as Node | null
    if (current && related && current.contains(related)) return
    dropTargetKey = null
    dropPosition = null
  }

  function clearDragState() {
    draggingKey = null
    dropTargetKey = null
    dropPosition = null
  }

  function handleDrop(event: DragEvent, key: string) {
    event.preventDefault()
    const draft = editing
    const dragged = draggingKey
    clearDragState()
    if (!draft || !dragged || dragged === key) return
    const from = draft.fields.findIndex((field) => field.key === dragged)
    const to = draft.fields.findIndex((field) => field.key === key)
    if (from < 0 || to < 0) return
    const [moved] = draft.fields.splice(from, 1)
    // Dropping on a card below takes the slot after it, on one above the
    // slot before it, so adjacent cards swap like the buttons do.
    const targetNow = draft.fields.findIndex((field) => field.key === key)
    const landed = targetNow + (from < to ? 1 : 0)
    draft.fields.splice(landed, 0, moved!)
    announceMove(moved!, landed + 1, draft.fields.length)
    void focusFieldControl(dragged, '[data-handle]')
  }

  /** An edit session normalizes legacy fields (no type/required/allowed
      keys) to their defaults and attaches fresh client keys, so the editor
      binds to defined values that follow their field. */
  function startEditing(schema: ExtractionSchema) {
    const draft = structuredClone($state.snapshot(schema))
    for (const field of draft.fields) {
      field.type ??= 'text'
      field.required ??= false
      field.allowed_values ??= []
    }
    announcement = ''
    editing = { ...draft, fields: toFieldDrafts(draft.fields) }
  }

  function typeLabel(value: string): string {
    switch (value) {
      case 'number':
        return t('batch.schemaFieldTypeNumber')
      case 'date':
        return t('batch.schemaFieldTypeDate')
      case 'boolean':
        return t('batch.schemaFieldTypeBoolean')
      default:
        return t('batch.schemaFieldTypeText')
    }
  }

  function typeItems(field: SchemaFieldDraft): ToolbarMenuItem[] {
    return (['text', 'number', 'date', 'boolean'] as const).map((value) => ({
      kind: 'radio' as const,
      id: value,
      label: typeLabel(value),
      checked: (field.type ?? 'text') === value,
      onselect: () => {
        field.type = value
      },
    }))
  }

  async function run(action: () => Promise<void>) {
    if (busy) return
    busy = true
    error = ''
    try {
      await action()
    } catch (failure) {
      // Routing failures speak their translated sentence, like the batch tab.
      error = llmErrorCode(failure)
        ? describeLlmError(
            failure,
            (key) => t(key),
            () => ''
          )
        : failure instanceof Error
          ? failure.message
          : String(failure)
    } finally {
      busy = false
    }
  }

  function saveEditing() {
    const draft = editing
    if (!draft) return
    return run(async () => {
      const saved = await saveSchema({
        ...draft,
        // Draft texts parse here, per field key; then empty names drop out.
        // The client-only keys never leave the editor: the payload keeps
        // exactly the old fields_json shape, in the new order.
        fields: stripFieldKeys(
          draft.fields.map((field) => ({
            ...field,
            required: field.required ?? false,
            allowed_values: parseAllowed(
              allowedDrafts[field.key] ?? (field.allowed_values ?? []).join(', ')
            ),
          }))
        ).filter((field) => field.name.trim()),
      })
      // The provider pin and the custom-server slot persist under the saved
      // id; the OpenRouter slot already traveled in the schema column.
      // Never clear the other slot.
      if (saved?.id) {
        if (schemaProvider) {
          await settingsSet(providerKeyFor('schema'), schemaProvider).catch(() => {})
        }
        if (schemaRoute === 'custom' || editingCustomModel.trim()) {
          await settingsSet(customKeyForSchema(saved.id), editingCustomModel.trim()).catch(() => {})
        }
      }
      editing = null
      await reload()
      schemaId = saved.id
    })
  }

  function removeCurrent() {
    const target = current
    if (!target) return
    return run(async () => {
      await deleteSchema(target.id)
      schemaId = ''
      await reload()
    })
  }

  function showRecords() {
    if (current) showResults = true
  }
</script>

<div class="schema-panel" role="group" aria-labelledby="schema-panel-label">
  <div class="schema-panel__row">
    <span class="batch-field__legend" id="schema-panel-label">{t('batch.schema')}</span>
    <ToolbarMenu label={t('batch.schema')} items={schemaItems}>
      {#snippet trigger(props, { open })}
        <SelectTrigger
          {...props}
          id="schema-panel-value"
          size="sm"
          {open}
          label={current?.name ?? t('batch.schemaNone')}
          aria-labelledby="schema-panel-label schema-panel-value"
          disabled={busy}
        />
      {/snippet}
    </ToolbarMenu>
    <Button variant="ghost" size="sm" disabled={busy} onclick={newEditing}>
      <ActionIcon name="add" size={14} />
      {t('batch.schemaNew')}
    </Button>
    {#if current}
      <Button
        variant="ghost"
        size="sm"
        disabled={busy}
        onclick={() => current && startEditing(current)}
      >
        <ActionIcon name="edit" size={14} />
        {t('batch.schemaEdit')}
      </Button>
      <Button variant="ghost" size="sm" disabled={busy} onclick={showRecords}>
        <ActionIcon name="table" size={14} />
        {t('batch.schemaResults')}
      </Button>
      <IconButton
        size="sm"
        variant="ghost"
        label={t('batch.schemaDelete')}
        disabled={busy}
        onclick={removeCurrent}
      >
        <ActionIcon name="delete" size={14} />
      </IconButton>
    {/if}
  </div>
  <p class="schema-panel__hint">{t('batch.schemaHint')}</p>

  {#if editing}
    <div class="schema-panel__editor" bind:this={editorRoot}>
      <div class="schema-panel__row">
        <Input bind:value={editing.name} label={t('batch.schemaName')} />
        <ModelPicker
          provider={schemaRoute}
          enabledProviders={schemaProviders}
          localOffered={LOCAL_ML && (MODEL_FIELDS.schema.localSlot ?? null) !== null}
          route={schemaRoute}
          value={schemaRoute === 'custom' ? editingCustomModel : editing.model}
          onpick={chooseEditingModel}
          label={t('batch.schemaModel')}
          hint={t('batch.schemaModelHint')}
          {customUrl}
          allowEmpty
          emptyLabel={t('batch.schemaModelPlaceholder')}
        />
      </div>
      {#each editing.fields as field, index (field.key)}
        <SchemaFieldCard
          {field}
          {index}
          total={editing.fields.length}
          allowedText={allowedText(field)}
          typeLabel={typeLabel(field.type ?? 'text')}
          typeItems={typeItems(field)}
          dropTarget={dropTargetKey === field.key}
          dropPosition={dropTargetKey === field.key ? dropPosition : null}
          onmoveup={() => moveField(field.key, -1)}
          onmovedown={() => moveField(field.key, 1)}
          oninsertbelow={() => insertBelow(field.key)}
          onduplicate={() => duplicateField(field.key)}
          onremove={() => removeField(field.key)}
          onallowedinput={(text) => {
            allowedDrafts[field.key] = text
          }}
          onfielddragstart={(event) => handleDragStart(event, field.key)}
          onfielddragover={(event) => handleDragOver(event, field.key)}
          onfielddragleave={handleDragLeave}
          onfielddrop={(event) => handleDrop(event, field.key)}
          onfielddragend={clearDragState}
        />
      {/each}
      <div class="schema-panel__row">
        <Button variant="ghost" size="sm" onclick={() => insertBelow(null)}>
          <ActionIcon name="add" size={14} />
          {t('batch.schemaFieldAdd')}
        </Button>
        <Button size="sm" disabled={busy || !editing.name.trim()} onclick={saveEditing}>
          {t('batch.schemaSave')}
        </Button>
        <Button variant="ghost" size="sm" onclick={() => (editing = null)}>
          {t('batch.schemaCancel')}
        </Button>
      </div>
      <p class="schema-panel__announcement" role="status" aria-live="polite">{announcement}</p>
    </div>
  {/if}

  {#if showResults && current}
    <SchemaResultsExplorer schema={current} />
  {/if}

  {#if error}<p class="schema-panel__error" role="alert">{error}</p>{/if}
</div>

<style>
  .schema-panel {
    display: grid;
    gap: var(--space-2);
  }

  .schema-panel__row {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-end;
    gap: var(--space-2);
  }

  .schema-panel__editor {
    display: grid;
    gap: var(--space-2);
    padding: var(--space-3);
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-surface);
  }

  .schema-panel__hint {
    margin: 0;
    color: var(--color-text-secondary);
    font-size: var(--font-size-xs);
  }

  /* The reorder announcements live here: status + polite live region,
     visually hidden, never a layout shift. */
  .schema-panel__announcement {
    position: absolute;
    width: 1px;
    height: 1px;
    padding: 0;
    margin: -1px;
    overflow: hidden;
    clip: rect(0, 0, 0, 0);
    white-space: nowrap;
  }

  .schema-panel__error {
    color: var(--color-danger);
  }
</style>
