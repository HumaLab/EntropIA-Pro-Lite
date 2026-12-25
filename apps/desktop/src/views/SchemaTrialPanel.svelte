<script module lang="ts">
  /** The asset being processed per schema: it outlives the panel that asked for it. */
  const inFlight = new Map<string, Promise<unknown>>()
</script>

<script lang="ts">
  import { fromAction } from 'svelte/attachments'
  import { onDestroy, onMount } from 'svelte'
  import {
    ActionIcon,
    Button,
    SelectTrigger,
    ToolbarMenu,
    tooltip,
    type ToolbarMenuItem,
  } from '@entropia/ui'
  import { formatDateTime, formatNumber, t } from '$lib/i18n'
  import { describeLlmError } from '$lib/llm-errors'
  import {
    cellText,
    createTrialSample,
    deleteTrialSample,
    listTrialSamples,
    listVersions,
    MAX_TRIAL_SIZE,
    recordCell,
    recordIssues,
    runTrialAsset,
    type ExtractionRecord,
    type ExtractionRecordRow,
    type ExtractionSchema,
    type FieldIssue,
    type SchemaField,
    type SchemaVersionRow,
    type TrialResult,
    type TrialSample,
  } from '$lib/extraction-schemas'
  import SchemaRecordDialog from './SchemaRecordDialog.svelte'

  /**
   * Tries the saved schema on a few random documents before the full batch.
   *
   * The loop lives here, one asset per command, so it can stop between
   * assets. Every run of a sample stays as a column of the comparison table;
   * none of it touches the records the batch stores. The parent mounts one
   * panel per schema (keyed by id).
   */

  interface Props {
    /** The saved schema the trial runs. */
    schema: ExtractionSchema
    /** Collections a new sample is drawn from. */
    collectionIds: string[]
    /** The schema editor is open: the saved schema may not be what is on screen. */
    editing?: boolean
    /** Why the schema's engine cannot run now; '' when it can. */
    blockedReason?: string
    /** Which engine the trial uses and what it costs; '' says nothing. */
    engineNotice?: string
    /** Told when a run starts and ends, so the parent can lock the schema. */
    onrunning?: (running: boolean) => void
  }

  let {
    schema,
    collectionIds,
    editing = false,
    blockedReason = '',
    engineNotice = '',
    onrunning,
  }: Props = $props()

  let samples = $state<TrialSample[]>([])
  let selectedId = $state('')
  let versions = $state<SchemaVersionRow[]>([])
  let size = $state(5)
  let running = $state(false)
  let stopping = $state(false)
  let discarding = $state(false)
  /** An earlier mount left an asset running: its result is not listed yet. */
  // svelte-ignore state_referenced_locally (The parent mounts one panel per schema.)
  let settling = $state(inFlight.has(schema.id))
  let progress = $state<{ run: number; done: number; total: number } | null>(null)
  /** The sample that came out smaller than asked, and the size asked for. */
  let short = $state<{ id: string; size: number } | null>(null)
  let error = $state('')
  let opened = $state<{ row: ExtractionRecordRow; fields: SchemaField[] } | null>(null)
  let alive = true

  const busy = $derived(running || discarding || settling)
  const shown = $derived(samples.find((sample) => sample.id === selectedId) ?? samples[0] ?? null)
  const runs = $derived(
    [...new Set((shown?.results ?? []).map((result) => result.run_no))].sort((a, b) => a - b)
  )
  const blocked = $derived(editing ? t('batch.trialNeedsSave') : blockedReason)
  const newBlocked = $derived(
    blocked || (collectionIds.length === 0 ? t('batch.trialNeedsCollection') : '')
  )

  const sizeItems = $derived<ToolbarMenuItem[]>(
    Array.from({ length: MAX_TRIAL_SIZE }, (_, index) => ({
      kind: 'radio' as const,
      id: String(index + 1),
      label: String(index + 1),
      checked: size === index + 1,
      onselect: () => (size = index + 1),
    }))
  )

  const sampleItems = $derived<ToolbarMenuItem[]>(
    samples.map((sample, index) => ({
      kind: 'radio' as const,
      id: sample.id,
      label: sampleLabel(sample, samples.length - index),
      checked: sample.id === shown?.id,
      onselect: () => {
        selectedId = sample.id
        progress = null
        error = ''
      },
    }))
  )

  function sampleLabel(sample: TrialSample, number: number): string {
    // A PDF contributes one row per page: the documents are fewer than the rows.
    const count = new Set(sample.assets.map((asset) => asset.item_id)).size
    return t(count === 1 ? 'batch.trialSampleOption.one' : 'batch.trialSampleOption', {
      number,
      date: formatDateTime(sample.created_at, { dateStyle: 'short', timeStyle: 'short' }),
      count,
    })
  }

  const ERROR_LABELS: Record<string, string> = {
    trial_no_text_assets: 'batch.trialErrorNoText',
    trial_not_found: 'batch.trialErrorNotFound',
    trial_already_run: 'batch.trialErrorAlreadyRun',
    schema_deleted: 'batch.trialErrorSchemaDeleted',
    no_source_text: 'batch.trialErrorNoSourceText',
    unreadable_reply: 'batch.trialErrorUnreadable',
  }

  function describe(failure: unknown): string {
    const text = failure instanceof Error ? failure.message : String(failure)
    const code = Object.keys(ERROR_LABELS).find((known) => text.startsWith(known))
    if (code) return t(ERROR_LABELS[code]!)
    return describeLlmError(
      failure,
      (key) => t(key),
      () => text
    )
  }

  onMount(async () => {
    if (settling) onrunning?.(true)
    // Offering the next run before that result is stored would pay for it twice.
    await inFlight.get(schema.id)?.catch(() => {})
    try {
      const listed = (await listTrialSamples(schema.id)) ?? []
      // A sample created while the list was loading is newer than all of it.
      const local = new Set(samples.map((sample) => sample.id))
      samples = [...samples, ...listed.filter((sample) => !local.has(sample.id))]
    } catch (failure) {
      error = describe(failure)
    } finally {
      if (settling && alive) onrunning?.(false)
      settling = false
    }
  })

  // Saving the schema replaces the object, and may add a version.
  $effect(() => {
    listVersions(schema.id)
      .then((rows) => (versions = rows ?? []))
      // Without versions the records read with the current fields.
      .catch(() => {})
  })

  onDestroy(() => {
    alive = false
    if (running || settling) onrunning?.(false)
  })

  async function runLoop(sampleId: string, assetIds: string[], run: number) {
    const schemaId = schema.id
    progress = { run, done: 0, total: assetIds.length }
    for (const [index, assetId] of assetIds.entries()) {
      if (!alive || stopping) return
      const request = runTrialAsset(sampleId, assetId, run)
      inFlight.set(schemaId, request)
      const result = await request.finally(() => inFlight.delete(schemaId))
      samples.find((sample) => sample.id === sampleId)?.results.push(result)
      progress = { run, done: index + 1, total: assetIds.length }
    }
  }

  /** Runs `action` as the only trial, with the schema locked meanwhile. */
  async function exclusively(action: () => Promise<void>) {
    if (busy) return
    running = true
    stopping = false
    progress = null
    error = ''
    onrunning?.(true)
    try {
      await action()
    } catch (failure) {
      if (!alive) return
      error = describe(failure)
      // The sample or one of its documents may be gone: show what is left.
      await listTrialSamples(schema.id)
        .then((listed) => (samples = listed ?? samples))
        .catch(() => {})
    } finally {
      // Once unmounted the lock belongs to the next panel.
      if (alive) {
        running = false
        onrunning?.(false)
      }
    }
  }

  function runNew() {
    if (newBlocked) return
    const asked = size
    return exclusively(async () => {
      const created = await createTrialSample(schema.id, [...collectionIds], asked)
      if (!created) return
      samples = [created, ...samples]
      selectedId = created.id
      if (created.assets.length < asked) short = { id: created.id, size: asked }
      await runLoop(
        created.id,
        created.assets.map((asset) => asset.asset_id),
        1
      )
    })
  }

  function rerun() {
    const sample = shown
    if (!sample || blocked) return
    return exclusively(() =>
      runLoop(
        sample.id,
        sample.assets.map((asset) => asset.asset_id),
        Math.max(0, ...runs) + 1
      )
    )
  }

  async function discard() {
    const sample = shown
    if (!sample || busy) return
    discarding = true
    error = ''
    try {
      await deleteTrialSample(sample.id)
      samples = samples.filter((other) => other.id !== sample.id)
      progress = null
    } catch (failure) {
      error = describe(failure)
    } finally {
      discarding = false
    }
  }

  /** What a run used, one line each. A run normally has one value per line;
      a fallback model or a setting changed midway shows as several. */
  function runSettings(run: number): string[] {
    const results = shown?.results.filter((result) => result.run_no === run) ?? []
    const line = (read: (result: TrialResult) => string | null): string =>
      [...new Set(results.map(read).filter((value) => value !== null))].join(', ') || '—'
    const params = (read: (params: NonNullable<TrialResult['params']>) => string | null) =>
      line((result) => (result.params ? read(result.params) : null))
    const topP = params(({ top_p }) => (top_p == null ? null : formatNumber(top_p)))
    const reasoning = params((used) => used.reasoning || null)
    return [
      line((result) => (result.schema_version_no == null ? null : `v${result.schema_version_no}`)),
      line((result) =>
        result.model_id && result.provider
          ? `${result.model_id} (${result.provider})`
          : result.model_id || result.provider || null
      ),
      t('batch.trialTemperature', {
        value: params(({ temperature }) =>
          temperature == null ? null : formatNumber(temperature)
        ),
      }),
      t('batch.trialMaxTokens', {
        value: params(({ max_tokens }) => (max_tokens == null ? null : String(max_tokens))),
      }),
      // Optional settings: listed only when the run set them.
      ...(topP === '—' ? [] : [t('batch.trialTopP', { value: topP })]),
      ...(reasoning === '—' ? [] : [t('batch.trialReasoning', { value: reasoning })]),
    ]
  }

  /** The fields of the version that ran, or the current ones. */
  function resultFields(result: TrialResult): SchemaField[] {
    return (
      versions.find((version) => version.version_no === result.schema_version_no)?.fields ??
      schema.fields
    )
  }

  function recordValues(record: ExtractionRecord, fields: SchemaField[]) {
    const names = new Set([
      ...fields.map((field) => field.name),
      ...Object.keys(record).filter((name) => !name.startsWith('_')),
    ])
    return [...names].map((name) => {
      const value = record[name]
      const group = fields.find((field) => field.name === name)?.type === 'group'
      // Groups read as counts, like in the results explorer.
      if (Array.isArray(value) && (group || typeof value[0] === 'object'))
        return { name, text: String(value.length) }
      if (value && typeof value === 'object' && !Array.isArray(value)) return { name, text: '1' }
      return { name, text: cellText(recordCell(record, name)) || '—' }
    })
  }

  function issueLabel(problems: FieldIssue[]): string {
    const issues = problems.map(({ field, code }) => {
      const key = `batch.schemaIssue_${code}`
      const name = t(key)
      // A newer backend may flag codes this frontend does not name yet.
      return `${field}: ${name === key ? code : name}`
    })
    return t('batch.schemaRecordIssues', { issues: issues.join('; ') })
  }
</script>

<div class="schema-trial" role="group" aria-labelledby="schema-trial-label">
  <span class="schema-trial__title" id="schema-trial-label">{t('batch.trialTitle')}</span>
  <p class="schema-trial__hint">
    {t('batch.trialHint')}
    {#if engineNotice}<strong>{engineNotice}</strong>{/if}
  </p>

  <div class="schema-trial__row">
    <span class="schema-trial__label" id="schema-trial-size-label">{t('batch.trialSize')}</span>
    <ToolbarMenu label={t('batch.trialSize')} items={sizeItems}>
      {#snippet trigger(props, { open })}
        <SelectTrigger
          {...props}
          id="schema-trial-size"
          size="sm"
          {open}
          label={String(size)}
          aria-labelledby="schema-trial-size-label schema-trial-size"
          disabled={busy}
        />
      {/snippet}
    </ToolbarMenu>
    <Button
      variant="secondary"
      size="sm"
      disabled={busy || newBlocked !== ''}
      processing={running}
      aria-describedby={newBlocked ? 'schema-trial-blocked' : undefined}
      onclick={runNew}
    >
      <ActionIcon name="play" size={14} />
      {t('batch.trialRunNew')}
    </Button>
    {#if running}
      <Button variant="ghost" size="sm" disabled={stopping} onclick={() => (stopping = true)}>
        <ActionIcon name="close" size={14} />
        {t('batch.trialStop')}
      </Button>
    {/if}
    <span class="schema-trial__label" role="status">
      {#if progress}
        {t('batch.trialRun', { number: progress.run })}:
        {t('batch.trialProgress', { done: progress.done, total: progress.total })}
      {/if}
      {#if settling || (running && stopping)}{t('batch.trialStopping')}{/if}
    </span>
  </div>
  {#if newBlocked}
    <p class="schema-trial__hint" id="schema-trial-blocked">{newBlocked}</p>
  {/if}

  {#if shown}
    <div class="schema-trial__row">
      <span class="schema-trial__label" id="schema-trial-sample-label">
        {t('batch.trialSample')}
      </span>
      <ToolbarMenu label={t('batch.trialSample')} items={sampleItems}>
        {#snippet trigger(props, { open })}
          <SelectTrigger
            {...props}
            id="schema-trial-sample"
            size="sm"
            {open}
            label={sampleLabel(shown, samples.length - samples.indexOf(shown))}
            aria-labelledby="schema-trial-sample-label schema-trial-sample"
            disabled={busy}
          />
        {/snippet}
      </ToolbarMenu>
      <Button
        variant="ghost"
        size="sm"
        disabled={busy || blocked !== ''}
        aria-describedby={blocked ? 'schema-trial-blocked' : undefined}
        onclick={rerun}
      >
        <ActionIcon name="refresh" size={14} />
        {t('batch.trialRerun')}
      </Button>
      <Button variant="ghost" size="sm" disabled={busy} onclick={discard}>
        <ActionIcon name="delete" size={14} />
        {t('batch.trialDiscard')}
      </Button>
    </div>
    {#if short?.id === shown.id}
      <p class="schema-trial__hint">
        {t('batch.trialShort', { size: short.size, count: shown.assets.length })}
      </p>
    {/if}
    {#if runs.length > 0}
      <!-- svelte-ignore a11y_no_noninteractive_tabindex (Keyboard users must be able to scroll this region.) -->
      <div
        class="schema-trial__scroll"
        role="region"
        aria-label={t('batch.trialTable')}
        tabindex="0"
      >
        <table class="schema-trial__table" aria-label={t('batch.trialTable')}>
          <thead>
            <tr>
              <th scope="col">{t('batch.schemaDocument')}</th>
              {#each runs as run (run)}
                <th scope="col">
                  <strong>{t('batch.trialRun', { number: run })}</strong>
                  {#each runSettings(run) as setting, index (index)}
                    <span class="schema-trial__setting">{setting}</span>
                  {/each}
                </th>
              {/each}
            </tr>
          </thead>
          <tbody>
            {#each shown.assets as asset, position (asset.asset_id)}
              <tr>
                <!-- Numbered: two files of one document share its title. -->
                <th scope="row">
                  {position + 1}. {asset.item_title}{asset.page_number != null
                    ? ` · ${t('item.pageShort', { page: asset.page_number })}`
                    : ''}
                </th>
                {#each runs as run (run)}
                  {const result = $derived(
                    shown.results.find(
                      (other) => other.asset_id === asset.asset_id && other.run_no === run
                    )
                  )}
                  <td>
                    {#if !result}
                      —
                    {:else if result.error !== null}
                      <span class="schema-trial__error">{describe(result.error)}</span>
                    {:else}
                      {const fields = $derived(resultFields(result))}
                      {#each result.records ?? [] as record, index (index)}
                        {const problems = $derived(recordIssues(record))}
                        <div class="schema-trial__record">
                          <dl>
                            {#each recordValues(record, fields) as value (value.name)}
                              <div>
                                <dt>{value.name}</dt>
                                <dd>{value.text}</dd>
                              </div>
                            {/each}
                          </dl>
                          <Button
                            size="sm"
                            variant="ghost"
                            aria-label={t('batch.trialRecordLabel', {
                              record: index + 1,
                              document: asset.item_title,
                              run,
                            })}
                            onclick={() =>
                              (opened = {
                                // No id: the dialog only reads it.
                                row: {
                                  ...asset,
                                  record,
                                  version_no: result.schema_version_no,
                                },
                                fields,
                              })}
                          >
                            {t('batch.schemaRecordDetails')}
                          </Button>
                          {#if problems.length > 0}
                            {const label = $derived(issueLabel(problems))}
                            <span
                              class="schema-trial__issue"
                              role="img"
                              aria-label={label}
                              {@attach fromAction(tooltip, () => label)}
                            >
                              <ActionIcon name="triangle-alert" size={14} />
                            </span>
                          {/if}
                        </div>
                      {:else}
                        {t('batch.trialNoRecords')}
                      {/each}
                    {/if}
                  </td>
                {/each}
              </tr>
            {/each}
          </tbody>
        </table>
      </div>
    {/if}
  {/if}

  {#if error}<p class="schema-trial__error" role="alert">{error}</p>{/if}
</div>

{#if opened}
  <SchemaRecordDialog
    row={opened.row}
    fields={opened.fields}
    onsaved={() => (opened = null)}
    onclose={() => (opened = null)}
  />
{/if}

<style>
  .schema-trial {
    display: grid;
    /* The table scrolls inside its own box instead of widening the panel. */
    grid-template-columns: minmax(0, 1fr);
    gap: var(--space-2);
    padding: var(--space-3);
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-surface);
  }

  .schema-trial__title {
    font-family: var(--font-ui);
    font-size: var(--font-size-sm);
    font-weight: var(--font-weight-medium);
  }

  .schema-trial__row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-2);
  }

  .schema-trial__hint {
    margin: 0;
    color: var(--color-text-secondary);
    font-size: var(--font-size-xs);
  }

  .schema-trial__label {
    font-family: var(--font-ui);
    font-size: var(--font-size-xs);
    font-weight: var(--font-weight-medium);
    color: var(--color-text-secondary);
  }

  .schema-trial__scroll {
    max-height: 480px;
    overflow: auto;
  }

  .schema-trial__scroll:focus-visible {
    outline: none;
    box-shadow: var(--focus-ring);
  }

  /* Same table as the results explorer: small tabular figures, muted header
     and one hairline under each row. */
  .schema-trial__table {
    border-collapse: collapse;
    width: 100%;
    font-size: var(--font-size-xs);
    font-variant-numeric: tabular-nums;
  }

  .schema-trial__table th,
  .schema-trial__table td {
    min-width: 12rem;
    padding: var(--space-1) var(--space-2);
    border-bottom: 1px solid var(--border-subtle);
    text-align: left;
    vertical-align: top;
    overflow-wrap: anywhere;
  }

  .schema-trial__table th {
    color: var(--color-text-muted);
    font-weight: var(--font-weight-medium);
  }

  .schema-trial__setting {
    display: block;
  }

  .schema-trial__record + .schema-trial__record {
    margin-top: var(--space-1);
    padding-top: var(--space-1);
    border-top: 1px solid var(--border-subtle);
  }

  .schema-trial__record dl {
    margin: 0;
  }

  .schema-trial__record dt,
  .schema-trial__record dd {
    display: inline;
    margin: 0;
  }

  .schema-trial__record dt {
    color: var(--color-text-muted);
  }

  .schema-trial__record dt::after {
    content: ':';
  }

  .schema-trial__issue {
    display: inline-flex;
    color: var(--color-warning);
    vertical-align: middle;
  }

  .schema-trial__error {
    margin: 0;
    color: var(--color-danger);
  }
</style>
