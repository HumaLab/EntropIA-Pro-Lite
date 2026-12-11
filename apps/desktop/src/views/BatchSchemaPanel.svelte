<script lang="ts">
  import { save } from '@tauri-apps/plugin-dialog'
  import { writeFile } from '@tauri-apps/plugin-fs'
  import {
    ActionIcon,
    Button,
    Checkbox,
    IconButton,
    Input,
    SelectTrigger,
    ToolbarMenu,
    tooltip,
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
    cellText,
    deleteSchema,
    listRecords,
    listSchemas,
    recordCell,
    recordIssues,
    recordsCsv,
    saveSchema,
    type ExtractionRecordRow,
    type ExtractionSchema,
    type FieldIssue,
    type SchemaField,
  } from '$lib/extraction-schemas'
  import ModelPicker from '../components/ModelPicker.svelte'

  /**
   * Extraction with a user-defined schema (T-51), under the batch operations.
   *
   * Pick the schema the next batch runs (or none), write a new one, and look
   * at what earlier batches extracted with it, as a table or a CSV file.
   */

  interface Props {
    /** The schema the next batch runs; '' runs none. */
    schemaId: string
  }

  let { schemaId = $bindable('') }: Props = $props()

  let schemas = $state<ExtractionSchema[]>([])
  let editing = $state<ExtractionSchema | null>(null)
  let records = $state<ExtractionRecordRow[] | null>(null)
  let error = $state('')
  let busy = $state(false)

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

  // A different schema shows its own records, after "Ver resultados".
  $effect(() => {
    void schemaId
    records = null
  })

  function blankSchema(): ExtractionSchema {
    return {
      id: '',
      name: '',
      model: '',
      fields: [
        {
          name: '',
          description: '',
          repeatable: false,
          type: 'text',
          required: false,
          allowed_values: [],
        },
      ],
    }
  }

  /** Comma-separated allowed values, trimmed with empty entries dropped. */
  function parseAllowed(text: string): string[] {
    return text
      .split(',')
      .map((part) => part.trim())
      .filter((part) => part !== '')
  }

  // The allowed-values inputs edit plain text; the field holds the parsed
  // list. Drafts live outside the schema so typing never mutates saved data.
  let allowedDrafts = $state<Record<number, string>>({})
  // A new edit session drops the previous session's drafts; typing in the
  // editor keeps the `editing` reference, so its own drafts survive it.
  $effect(() => {
    void editing
    allowedDrafts = {}
  })

  function allowedText(field: SchemaField, index: number): string {
    return allowedDrafts[index] ?? (field.allowed_values ?? []).join(', ')
  }

  function removeField(index: number) {
    editing?.fields.splice(index, 1)
    const next: Record<number, string> = {}
    for (const [key, value] of Object.entries(allowedDrafts)) {
      const at = Number(key)
      if (at < index) next[at] = value
      else if (at > index) next[at - 1] = value
    }
    allowedDrafts = next
  }

  /** An edit session normalizes legacy fields (no type/required/allowed
      keys) to their defaults, so the editor binds to defined values. */
  function startEditing(schema: ExtractionSchema) {
    const draft = structuredClone($state.snapshot(schema))
    for (const field of draft.fields) {
      field.type ??= 'text'
      field.required ??= false
      field.allowed_values ??= []
    }
    editing = draft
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

  function typeItems(field: SchemaField): ToolbarMenuItem[] {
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

  function issueName(code: string): string {
    switch (code) {
      case 'invalid_number':
        return t('batch.schemaIssue_invalid_number')
      case 'invalid_date':
        return t('batch.schemaIssue_invalid_date')
      case 'invalid_boolean':
        return t('batch.schemaIssue_invalid_boolean')
      case 'not_allowed':
        return t('batch.schemaIssue_not_allowed')
      case 'missing_required':
        return t('batch.schemaIssue_missing_required')
      default:
        // A newer backend may flag codes this frontend does not name yet.
        return code
    }
  }

  /** Accessible name and tooltip of the row marker: `field: localized
      issue` pairs, the way the CSV's issues column lists `field:code`. */
  function issueLabel(problems: FieldIssue[]): string {
    return t('batch.schemaRecordIssues', {
      issues: problems.map((problem) => `${problem.field}: ${issueName(problem.code)}`).join('; '),
    })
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
        // Draft texts parse here, on the pre-filter indices; then empty
        // names drop out. The backend trims and drops empties again.
        fields: draft.fields
          .map((field, index) => ({
            ...field,
            required: field.required ?? false,
            allowed_values: parseAllowed(
              allowedDrafts[index] ?? (field.allowed_values ?? []).join(', ')
            ),
          }))
          .filter((field) => field.name.trim()),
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
    const target = current
    if (!target) return
    return run(async () => {
      records = await listRecords(target.id)
    })
  }

  function downloadCsv() {
    const target = current
    if (!target || !records) return
    const rows = records
    return run(async () => {
      const path = await save({
        defaultPath: `${target.name}.csv`,
        filters: [{ name: 'CSV', extensions: ['csv'] }],
      })
      if (!path) return
      const csv = recordsCsv(target, rows, t('batch.schemaDocument'), t('batch.schemaIssues'))
      await writeFile(path, new TextEncoder().encode(csv))
    })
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
    <Button variant="ghost" size="sm" disabled={busy} onclick={() => (editing = blankSchema())}>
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
    <div class="schema-panel__editor">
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
      {#each editing.fields as field, index (index)}
        <div class="schema-panel__field">
          <Input bind:value={field.name} label={t('batch.schemaFieldName')} />
          <Input bind:value={field.description} label={t('batch.schemaFieldDescription')} />
          <div class="schema-panel__type">
            <span class="schema-panel__type-label" id="schema-field-{index}-type-label">
              {t('batch.schemaFieldType')}
            </span>
            <ToolbarMenu label={t('batch.schemaFieldType')} items={typeItems(field)}>
              {#snippet trigger(props, { open })}
                <!-- Named by its label, then by itself: the current choice. -->
                <SelectTrigger
                  {...props}
                  id="schema-field-{index}-type"
                  size="sm"
                  {open}
                  label={typeLabel(field.type ?? 'text')}
                  aria-labelledby="schema-field-{index}-type-label schema-field-{index}-type"
                />
              {/snippet}
            </ToolbarMenu>
          </div>
          <Checkbox checked={field.required ?? false} onchange={(next) => (field.required = next)}>
            {t('batch.schemaFieldRequired')}
          </Checkbox>
          <Checkbox bind:checked={field.repeatable}>{t('batch.schemaFieldRepeatable')}</Checkbox>
          {#if (field.type ?? 'text') === 'text'}
            <Input
              value={allowedText(field, index)}
              oninput={(event) => {
                allowedDrafts[index] = event.currentTarget.value
              }}
              label={t('batch.schemaFieldAllowed')}
            />
          {/if}
          <IconButton
            size="sm"
            variant="ghost"
            label={t('batch.schemaFieldRemove')}
            onclick={() => removeField(index)}
          >
            <ActionIcon name="close" size={14} />
          </IconButton>
        </div>
      {/each}
      <div class="schema-panel__row">
        <Button
          variant="ghost"
          size="sm"
          onclick={() =>
            editing &&
            editing.fields.push({
              name: '',
              description: '',
              repeatable: false,
              type: 'text',
              required: false,
              allowed_values: [],
            })}
        >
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
    </div>
  {/if}

  {#if records && current}
    {#if records.length === 0}
      <p class="schema-panel__hint">{t('batch.schemaNoResults')}</p>
    {:else}
      <div class="schema-panel__row">
        <span>{t('batch.schemaResultCount', { count: String(records.length) })}</span>
        <Button variant="ghost" size="sm" disabled={busy} onclick={downloadCsv}>
          <ActionIcon name="download" size={14} />
          {t('batch.schemaDownload')}
        </Button>
      </div>
      <div class="schema-panel__table">
        <table class="schema-panel__records">
          <thead>
            <tr>
              <th>{t('batch.schemaDocument')}</th>
              {#each current.fields as field (field.name)}<th>{field.name}</th>{/each}
            </tr>
          </thead>
          <tbody>
            {#each records as row, index (index)}
              {@const problems = recordIssues(row.record)}
              <tr>
                <td>
                  {row.item_title}
                  {#if problems.length > 0}
                    {@const label = issueLabel(problems)}
                    <span
                      class="schema-panel__issue"
                      role="img"
                      aria-label={label}
                      use:tooltip={label}
                    >
                      <ActionIcon name="triangle-alert" size={14} />
                    </span>
                  {/if}
                </td>
                {#each current.fields as field (field.name)}
                  <td>{cellText(recordCell(row.record, field.name))}</td>
                {/each}
              </tr>
            {/each}
          </tbody>
        </table>
      </div>
    {/if}
  {/if}

  {#if error}<p class="schema-panel__error" role="alert">{error}</p>{/if}
</div>

<style>
  .schema-panel {
    display: grid;
    gap: var(--space-2);
  }

  .schema-panel__row,
  .schema-panel__field {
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

  .schema-panel__table {
    max-height: 320px;
    overflow: auto;
  }

  /* Compact warning marker for rows whose record carries `_issues`: the
     accessible name and the tooltip list every `field: issue` pair. */
  .schema-panel__issue {
    display: inline-flex;
    margin-left: var(--space-1);
    color: var(--color-warning);
    vertical-align: text-bottom;
  }

  .schema-panel__type-label {
    font-family: var(--font-ui);
    font-size: var(--font-size-xs);
    font-weight: var(--font-weight-medium);
    color: var(--color-text-secondary);
    user-select: none;
  }

  /* Same table as the batch tab's tasks and history: small tabular figures,
     muted header, one hairline under each row and no outer frame. */
  .schema-panel__records {
    border-collapse: collapse;
    width: 100%;
    font-size: var(--font-size-xs);
    font-variant-numeric: tabular-nums;
  }

  .schema-panel__records th,
  .schema-panel__records td {
    padding: var(--space-1) var(--space-2);
    border-bottom: 1px solid var(--border-subtle);
    text-align: left;
    vertical-align: top;
  }

  .schema-panel__records th {
    color: var(--color-text-muted);
    font-weight: var(--font-weight-medium);
  }

  .schema-panel__error {
    color: var(--color-danger);
  }
</style>
