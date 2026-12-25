<script lang="ts">
  import { tick } from 'svelte'
  import {
    ActionIcon,
    Button,
    IconButton,
    Input,
    SelectTrigger,
    Textarea,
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
    MAX_GROUP_DEPTH,
    validSchemaFields,
    saveSchema,
    stripFieldKeys,
    toFieldDrafts,
    validOutputExample,
    type ExtractionSchema,
    type SchemaFieldDraft,
  } from '$lib/extraction-schemas'
  import { landingSlot, slotFromPointerY } from '$lib/pointer-reorder'
  import ModelPicker from '../components/ModelPicker.svelte'
  import SchemaResultsExplorer from './SchemaResultsExplorer.svelte'
  import SchemaFieldCard from './SchemaFieldCard.svelte'
  import SchemaTrialPanel from './SchemaTrialPanel.svelte'

  /**
   * Extraction with a user-defined schema (T-51), under the batch operations.
   *
   * Pick the schema the next batch runs (or none), write a new one, try it
   * on a random sample, and look at what earlier batches extracted with it,
   * in the results explorer.
   */

  interface Props {
    /** The schema the next batch runs; '' runs none. */
    schemaId: string
    /** The selected collections, where a trial draws its random sample. */
    collectionIds?: string[]
    /** Why the schema's engine cannot run now; '' when it can. */
    blockedReason?: string
    /** Which engine a trial uses and what it costs; '' says nothing. */
    engineNotice?: string
    /** Told when saving a schema pins the provider of the schema flow. */
    onprovider?: (provider: ModelRoute) => void
  }

  let {
    schemaId = $bindable(''),
    collectionIds = [],
    blockedReason = '',
    engineNotice = '',
    onprovider,
  }: Props = $props()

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
  /** A trial is running: its schema must not change under it. */
  let trialRunning = $state(false)
  const locked = $derived(busy || trialRunning)
  /** Where the editor DOM lives, for delegated post-action focus. */
  let editorRoot = $state<HTMLDivElement | null>(null)
  /** Polite announcement of the last reorder (field moves only). */
  let announcement = $state('')
  /** The key of the field being dragged with the pointer, if any. */
  let draggingKey = $state<string | null>(null)
  /** The list slot (0..fields.length) the pointer hovers over, if any. */
  let dropSlot = $state<number | null>(null)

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
      clarifications: '',
      output_example_json: '',
      fields: [blankFieldDraft(), blankFieldDraft(), blankFieldDraft()],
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

  $effect(() => {
    void editing
    handleReorderCancel()
  })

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

  function moveField(fields: SchemaFieldDraft[], at: number, delta: -1 | 1) {
    const other = at + delta
    if (other < 0 || other >= fields.length) return
    const moved = fields[at]!
    fields[at] = fields[other]!
    fields[other] = moved
    announceMove(moved, other + 1, fields.length)
    void focusFieldControl(moved.key, `[data-action="${delta < 0 ? 'move-up' : 'move-down'}"]`)
  }

  function insertField(fields: SchemaFieldDraft[], at = fields.length, fresh = blankFieldDraft()) {
    fields.splice(at, 0, fresh)
    void focusFieldControl(fresh.key, '[data-field="name"]')
  }

  function duplicateField(fields: SchemaFieldDraft[], at: number) {
    const copy = toFieldDrafts([fields[at]!])[0]!
    copy.name += t('batch.schemaFieldCopySuffix')
    insertField(fields, at + 1, copy)
  }

  function removeField(fields: SchemaFieldDraft[], at: number, parentKey?: string) {
    if (!parentKey && fields.length <= 1) return
    fields.splice(at, 1)
    const next = fields[Math.min(at, fields.length - 1)]
    if (next || parentKey) void focusFieldControl(next?.key ?? parentKey!, null)
  }

  // Pointer reordering through the same keyed fields as the buttons: the
  // cards used native HTML5 DnD on the handle, but Tauri v2 windows leave
  // `dragDropEnabled` on by default (neither tauri.conf.json nor
  // tauri.lite.conf.json sets it) so CollectionView keeps its working file
  // drop — and on Windows WebView2 that default hijacks the drag before
  // `dragstart`/`dragover`/`drop` ever fire in the webview. The handle
  // captures the pointer instead (see pointer-reorder.ts) and the panel
  // maps its height to a list slot from the card midpoints; the buttons
  // stay as the keyboard path, joined by ArrowUp/ArrowDown on the handle.
  function cardMidpoints(key: string): number[] {
    const list = editorRoot?.querySelector(`[data-field-key="${key}"]`)?.parentElement
    const cards = list?.querySelectorAll<HTMLElement>(':scope > [data-field-key]')
    if (!cards) return []
    return Array.from(cards, (card) => {
      const rect = card.getBoundingClientRect()
      return rect.top + rect.height / 2
    })
  }

  function handleReorderStart(key: string, event: PointerEvent) {
    if (!editing) return
    draggingKey = key
    dropSlot = slotFromPointerY(cardMidpoints(key), event.clientY)
  }

  function handleReorderMove(key: string, event: PointerEvent) {
    if (!editing || draggingKey !== key) return
    event.preventDefault()
    dropSlot = slotFromPointerY(cardMidpoints(key), event.clientY)
  }

  function handleReorderCancel() {
    draggingKey = null
    dropSlot = null
  }

  function handleReorderEnd(fields: SchemaFieldDraft[], key: string) {
    const dragged = draggingKey
    const slot = dropSlot
    handleReorderCancel()
    if (!dragged || dragged !== key || slot === null) return
    const from = fields.findIndex((field) => field.key === dragged)
    const landed = from < 0 ? null : landingSlot({ from, rawSlot: slot, count: fields.length })
    // Dropping on the field's own slot is a no-op: no move, no announce.
    if (landed === null) return
    const [moved] = fields.splice(from, 1)
    fields.splice(landed, 0, moved!)
    announceMove(moved!, landed + 1, fields.length)
    void focusFieldControl(dragged, '[data-handle]')
  }

  /** The drop indicator for one card: a hovered slot lights the card it
      precedes (`before`), or the last card when the slot is the very end. */
  function dropIndicatorFor(fields: SchemaFieldDraft[], index: number): 'before' | 'after' | null {
    if (draggingKey === null || dropSlot === null) return null
    if (!fields.some((field) => field.key === draggingKey)) return null
    const count = fields.length
    if (dropSlot === index) return 'before'
    if (dropSlot === count && index === count - 1) return 'after'
    return null
  }

  function startEditing(schema: ExtractionSchema) {
    const draft = structuredClone($state.snapshot(schema))
    announcement = ''
    editing = {
      ...draft,
      clarifications: draft.clarifications ?? '',
      output_example_json: draft.output_example_json ?? '',
      fields: toFieldDrafts(draft.fields),
    }
  }

  function typeLabel(value: string): string {
    switch (value) {
      case 'group':
        return t('batch.schemaFieldTypeGroup')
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

  function typeItems(field: SchemaFieldDraft, depth: number): ToolbarMenuItem[] {
    const types = ['text', 'number', 'date', 'boolean', 'group'] as const
    return types
      .filter((value) => value !== 'group' || depth < MAX_GROUP_DEPTH)
      .map((value) => ({
        kind: 'radio' as const,
        id: value,
        label: typeLabel(value),
        checked: (field.type ?? 'text') === value,
        onselect: () => {
          if (field.children?.length) return
          field.type = value
          if (value === 'group') {
            field.children = []
            insertField(field.children)
          } else delete field.children
        },
      }))
  }

  function prepareFields(fields: SchemaFieldDraft[]): SchemaFieldDraft[] {
    return fields.map((field) => ({
      ...field,
      type: field.type ?? 'text',
      required: field.required ?? false,
      allowed_values:
        field.type === 'group'
          ? []
          : parseAllowed(field.allowedText ?? (field.allowed_values ?? []).join(', ')),
      ...(field.children && { children: prepareFields(field.children) }),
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
      const clarifications = draft.clarifications?.trim()
      const example = draft.output_example_json?.trim()
      const fields = draft.fields.filter((field) => field.type === 'group' || field.name.trim())
      if (!validSchemaFields(fields)) {
        error = t('batch.schemaInvalidFields')
        return
      }
      if (example && !validOutputExample(example, fields)) {
        error = t('batch.schemaInvalidExample')
        return
      }
      const saved = await saveSchema({
        id: draft.id,
        name: draft.name,
        model: draft.model,
        ...(clarifications && { clarifications }),
        ...(example && { output_example_json: example }),
        fields: stripFieldKeys(prepareFields(fields)),
      })
      // The provider pin and the custom-server slot persist under the saved
      // id; the OpenRouter slot already traveled in the schema column.
      // Never clear the other slot.
      if (saved?.id) {
        if (schemaProvider) {
          const provider = schemaProvider
          await settingsSet(providerKeyFor('schema'), provider)
            .then(() => onprovider?.(provider))
            .catch(() => {})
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
          disabled={locked}
        />
      {/snippet}
    </ToolbarMenu>
    <Button variant="ghost" size="sm" disabled={locked} onclick={newEditing}>
      <ActionIcon name="add" size={14} />
      {t('batch.schemaNew')}
    </Button>
    {#if current}
      <Button
        variant="ghost"
        size="sm"
        disabled={locked}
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
        disabled={locked}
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
          emptyLabel={t('batch.schemaModelDefault')}
          emptyProvider={schemaRoute === 'custom' ? 'custom' : 'openrouter'}
        />
      </div>
      <Textarea
        label={t('batch.schemaClarifications')}
        bind:value={editing.clarifications}
        rows={2}
      />
      <Textarea
        label={t('batch.schemaOutputExample')}
        bind:value={editing.output_example_json}
        font="mono"
        spellcheck={false}
      />
      {#snippet fieldList(fields: SchemaFieldDraft[], depth: number, parentKey?: string)}
        <div class="schema-panel__fields">
          {#each fields as field, index (field.key)}
            <SchemaFieldCard
              bind:field={() => field, (next) => (fields[index] = next)}
              {index}
              total={fields.length}
              nested={depth > 0}
              allowedText={field.allowedText ?? (field.allowed_values ?? []).join(', ')}
              typeLabel={typeLabel(field.type ?? 'text')}
              typeItems={typeItems(field, depth)}
              dragging={draggingKey === field.key}
              dropIndicator={dropIndicatorFor(fields, index)}
              onmoveup={() => moveField(fields, index, -1)}
              onmovedown={() => moveField(fields, index, 1)}
              oninsertbelow={() => insertField(fields, index + 1)}
              onduplicate={() => duplicateField(fields, index)}
              onremove={() => removeField(fields, index, parentKey)}
              onallowedinput={(text) => (field.allowedText = text)}
              onreorderstart={(event) => handleReorderStart(field.key, event)}
              onreordermove={(event) => handleReorderMove(field.key, event)}
              onreorderend={() => handleReorderEnd(fields, field.key)}
              onreordercancel={handleReorderCancel}
            >
              {#if field.type === 'group' && field.children}
                <p class="schema-panel__hint">{t('batch.schemaGroupHint')}</p>
                {@render fieldList(field.children, depth + 1, field.key)}
                <div class="schema-panel__row">
                  <Button variant="ghost" size="sm" onclick={() => insertField(field.children!)}>
                    <ActionIcon name="add" size={14} />
                    {t('batch.schemaFieldAddChild')}
                  </Button>
                </div>
              {/if}
            </SchemaFieldCard>
          {/each}
        </div>
      {/snippet}
      {@render fieldList(editing.fields, 0)}
      <div class="schema-panel__row">
        <Button variant="ghost" size="sm" onclick={() => editing && insertField(editing.fields)}>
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

  {#if current}
    {#key current.id}
      <SchemaTrialPanel
        schema={current}
        {collectionIds}
        editing={editing !== null}
        {blockedReason}
        {engineNotice}
        onrunning={(running) => (trialRunning = running)}
      />
    {/key}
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

  /* The card list is the container the cards query: their rows wrap
     against the panel width (a split pane is rarely the window's
     width), not the viewport. Gaps between cards stay tight. */
  .schema-panel__fields {
    display: grid;
    gap: var(--space-1);
    container-type: inline-size;
    container-name: schema-fields;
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
