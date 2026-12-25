<script lang="ts">
  import { fromAction } from 'svelte/attachments'
  import { untrack } from 'svelte'
  import { save } from '@tauri-apps/plugin-dialog'
  import { writeFile } from '@tauri-apps/plugin-fs'
  import {
    ActionIcon,
    Button,
    Checkbox,
    IconButton,
    PageJump,
    SearchBar,
    SelectTrigger,
    ToolbarMenu,
    tooltip,
    type ToolbarMenuItem,
  } from '@entropia/ui'
  import { t } from '$lib/i18n'
  import { needsRelationalExport, recordsRelationalZip } from '../lib/schema-relational-export'
  import SchemaRecordDialog from './SchemaRecordDialog.svelte'
  import {
    LEGACY_VERSION,
    RESULTS_PAGE_SIZE,
    cellText,
    fetchAllRecords,
    listVersions,
    pageRecords,
    recordCell,
    recordIssues,
    recordsCsv,
    recordsJson,
    recordsJsonl,
    revalidateRecords,
    type ExtractionRecordRow,
    type ExtractionSchema,
    type FieldIssue,
    type RecordsFilter,
    type SchemaVersionRow,
  } from '$lib/extraction-schemas'

  /**
   * Results explorer for one custom extraction schema ("Esquema propio").
   *
   * A paginated table over `extraction_records_page` (50 rows at a time)
   * with a text search, an issues-only toggle and a version filter. Exports
   * download every record the current filters match, not just the visible
   * page, through the same save dialog the CSV export always used.
   */

  interface Props {
    /** The schema whose records this explorer pages through. */
    schema: ExtractionSchema
  }

  let { schema }: Props = $props()

  let rows = $state<ExtractionRecordRow[]>([])
  let selected = $state<ExtractionRecordRow | null>(null)
  let total = $state(0)
  let page = $state(1)
  let versions = $state<SchemaVersionRow[]>([])
  let query = $state('')
  let issuesOnly = $state(false)
  let versionSel = $state<string>('all')
  let loading = $state(false)
  let exporting = $state(false)
  let revalidating = $state(false)
  let notice = $state('')
  let error = $state('')
  let requestId = $state(0)

  const columns = $derived([
    ...new Set([
      ...schema.fields.map((field) => field.name),
      ...rows.flatMap((row) => Object.keys(row.record).filter((name) => !name.startsWith('_'))),
    ]),
  ])

  function versionFields(row: ExtractionRecordRow) {
    return versions.find((version) => version.version_no === row.version_no)?.fields
  }

  const pageCount = $derived(Math.max(1, Math.ceil(total / RESULTS_PAGE_SIZE)))
  const safePage = $derived(Math.min(Math.max(1, page), pageCount))
  const hasActiveFilters = $derived(query.trim() !== '' || issuesOnly || versionSel !== 'all')

  function currentFilters(): RecordsFilter {
    const filters: RecordsFilter = {}
    if (query.trim() !== '') filters.query = query.trim()
    if (issuesOnly) filters.issues_only = true
    if (versionSel !== 'all') filters.version = versionSel
    return filters
  }

  async function load(targetPage: number): Promise<void> {
    requestId += 1
    const mine = requestId
    loading = true
    error = ''
    const offset = (Math.max(1, targetPage) - 1) * RESULTS_PAGE_SIZE
    try {
      const filters = currentFilters()
      const [pageResult, versionRows] = await Promise.all([
        pageRecords(schema.id, offset, RESULTS_PAGE_SIZE, filters),
        listVersions(schema.id),
      ])
      // A newer load started while this one was in flight: its rows belong
      // to older filters and must never paint over the current ones.
      if (mine !== requestId) return
      const lastPage = Math.max(1, Math.ceil(pageResult.total / RESULTS_PAGE_SIZE))
      if (targetPage > lastPage) return load(lastPage)
      rows = pageResult.records
      total = pageResult.total
      versions = versionRows
      page = targetPage
    } catch (failure) {
      if (mine !== requestId) return
      error = failure instanceof Error ? failure.message : String(failure)
    } finally {
      if (mine === requestId) loading = false
    }
  }

  function goToPage(next: number) {
    const target = Math.min(Math.max(1, next), pageCount)
    page = target
    void load(target)
  }

  function refilter() {
    page = 1
    notice = ''
    void load(1)
  }

  // A different schema starts over: its own records, page and filters.
  // Everything past the id runs untracked, so resetting state cannot
  // loop back into this effect.
  $effect(() => {
    void schema.id
    untrack(() => {
      page = 1
      query = ''
      issuesOnly = false
      versionSel = 'all'
      selected = null
      rows = []
      total = 0
      notice = ''
      void load(1)
    })
  })

  const versionItems = $derived<ToolbarMenuItem[]>([
    {
      kind: 'radio' as const,
      id: 'all',
      label: t('batch.schemaVersionAll'),
      checked: versionSel === 'all',
      onselect: () => {
        versionSel = 'all'
        refilter()
      },
    },
    {
      kind: 'radio' as const,
      id: LEGACY_VERSION,
      label: t('batch.schemaVersionLegacy'),
      checked: versionSel === LEGACY_VERSION,
      onselect: () => {
        versionSel = LEGACY_VERSION
        refilter()
      },
    },
    ...versions.map((version) => ({
      kind: 'radio' as const,
      id: version.id,
      label: `v${version.version_no}`,
      checked: versionSel === version.id,
      onselect: () => {
        versionSel = version.id
        refilter()
      },
    })),
  ])

  const versionLabel = $derived(
    versionSel === 'all'
      ? t('batch.schemaVersionAll')
      : versionSel === LEGACY_VERSION
        ? t('batch.schemaVersionLegacy')
        : `v${versions.find((version) => version.id === versionSel)?.version_no ?? '?'}`
  )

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

  function clearFilters() {
    query = ''
    issuesOnly = false
    versionSel = 'all'
    refilter()
  }

  async function runRevalidate() {
    if (revalidating) return
    revalidating = true
    error = ''
    notice = ''
    try {
      const summary = await revalidateRecords(schema.id)
      notice = t('batch.schemaRevalidated', {
        checked: String(summary.checked),
        with_issues: String(summary.with_issues),
      })
      // The row count cannot move (revalidation rewrites no values, adds
      // no rows), but the issues behind the filters can: reload the
      // current page so «Solo con problemas» reflects the new findings.
      await load(safePage)
    } catch (failure) {
      error = failure instanceof Error ? failure.message : String(failure)
    } finally {
      revalidating = false
    }
  }

  async function runExport(kind: 'csv' | 'json' | 'jsonl') {
    if (exporting) return
    exporting = true
    error = ''
    try {
      const source = schema
      const all = await fetchAllRecords(source.id, currentFilters())
      const extension = kind === 'csv' && needsRelationalExport(source, all) ? 'zip' : kind
      const name = extension.toUpperCase()
      const path = await save({
        defaultPath: `${source.name}.${extension}`,
        filters: [{ name, extensions: [extension] }],
      })
      if (!path) return
      if (extension === 'zip') {
        await writeFile(path, recordsRelationalZip(source, all))
        return
      }
      const text =
        kind === 'csv'
          ? recordsCsv(source, all, t('batch.schemaDocument'), t('batch.schemaIssues'))
          : kind === 'json'
            ? recordsJson(all)
            : recordsJsonl(all)
      await writeFile(path, new TextEncoder().encode(text))
    } catch (failure) {
      error = failure instanceof Error ? failure.message : String(failure)
    } finally {
      exporting = false
    }
  }
</script>

<div class="results-explorer" role="group" aria-label={t('batch.schemaResults')}>
  <div class="results-explorer__filters">
    {#key schema.id}
      <SearchBar
        placeholder={t('batch.schemaResultsSearch')}
        ariaLabel={t('batch.schemaResultsSearchLabel')}
        clearAriaLabel={t('batch.schemaResultsSearchClear')}
        onsearch={(next) => {
          query = next
          refilter()
        }}
        onclear={() => {
          query = ''
          refilter()
        }}
      />
    {/key}
    <Checkbox
      checked={issuesOnly}
      onchange={(next) => {
        issuesOnly = next
        refilter()
      }}
    >
      {t('batch.schemaIssuesOnly')}
    </Checkbox>
    <span class="results-explorer__filter-label" id="results-explorer-version-label">
      {t('batch.schemaVersionFilter')}
    </span>
    <ToolbarMenu label={t('batch.schemaVersionFilter')} items={versionItems}>
      {#snippet trigger(props, { open })}
        <!-- Named by its label, then by itself: the current choice. -->
        <SelectTrigger
          {...props}
          id="results-explorer-version"
          size="sm"
          {open}
          label={versionLabel}
          aria-labelledby="results-explorer-version-label results-explorer-version"
        />
      {/snippet}
    </ToolbarMenu>
  </div>

  <div class="results-explorer__row">
    <span>{t('batch.schemaResultCount', { count: String(total) })}</span>
    <Button
      variant="ghost"
      size="sm"
      disabled={exporting || revalidating || total === 0}
      loading={revalidating}
      title={t('batch.schemaRevalidateHint')}
      onclick={runRevalidate}
    >
      <ActionIcon name="check-check" size={14} />
      {t('batch.schemaRevalidate')}
    </Button>
    <Button
      variant="ghost"
      size="sm"
      disabled={exporting || total === 0}
      onclick={() => runExport('csv')}
    >
      <ActionIcon name="file-spreadsheet" size={14} />
      {t('batch.schemaDownload')}{needsRelationalExport(schema, rows) ? ' (ZIP)' : ''}
    </Button>
    <Button
      variant="ghost"
      size="sm"
      disabled={exporting || total === 0}
      onclick={() => runExport('json')}
    >
      <ActionIcon name="file-text" size={14} />
      {t('batch.schemaDownloadJson')}
    </Button>
    <Button
      variant="ghost"
      size="sm"
      disabled={exporting || total === 0}
      onclick={() => runExport('jsonl')}
    >
      <ActionIcon name="file" size={14} />
      {t('batch.schemaDownloadJsonl')}
    </Button>
  </div>

  {#if notice}<p class="results-explorer__notice" role="status">{notice}</p>{/if}

  {#if total === 0 && !loading}
    {#if hasActiveFilters}
      <p class="results-explorer__hint">{t('batch.schemaNoResultsFiltered')}</p>
      <Button variant="ghost" size="sm" onclick={clearFilters}>
        {t('batch.schemaClearFilters')}
      </Button>
    {:else}
      <p class="results-explorer__hint">{t('batch.schemaNoResults')}</p>
    {/if}
  {:else}
    <div class="results-explorer__table">
      <table class="results-explorer__records">
        <thead>
          <tr>
            <th>{t('batch.schemaDocument')}</th>
            <th>{t('batch.schemaVersionColumn')}</th>
            {#each columns as name (name)}<th>{name}</th>{/each}
          </tr>
        </thead>
        <tbody>
          {#each rows as row, index (index)}
            {const problems = $derived(recordIssues(row.record))}
            <tr>
              <td>
                {row.item_title}
                {#if row.edited}<strong>{t('batch.schemaRecordEdited')}</strong>{/if}
                <Button size="sm" variant="ghost" onclick={() => (selected = row)}>
                  {t('batch.schemaRecordDetails')}
                </Button>
                {#if problems.length > 0}
                  {const label = $derived(issueLabel(problems))}
                  <span
                    class="results-explorer__issue"
                    role="img"
                    aria-label={label}
                    {@attach fromAction(tooltip, () => label)}
                  >
                    <ActionIcon name="triangle-alert" size={14} />
                  </span>
                {/if}
              </td>
              <td>{row.version_no ?? '—'}</td>
              {#each columns as name (name)}
                {const value = $derived(row.record[name])}
                {const group = $derived(
                  versionFields(row)?.find((field) => field.name === name)?.type === 'group'
                )}
                <td>
                  {#if Array.isArray(value) && (group || typeof value[0] === 'object')}
                    {value.length}
                  {:else if value && typeof value === 'object' && !Array.isArray(value)}
                    1
                  {:else}
                    {cellText(recordCell(row.record, name))}
                  {/if}
                </td>
              {/each}
            </tr>
          {/each}
        </tbody>
      </table>
    </div>
    <div class="results-explorer__pager" role="group" aria-label={t('batch.schemaResults')}>
      <IconButton
        size="sm"
        label={t('batch.firstPage')}
        title={t('batch.firstPage')}
        disabled={loading || safePage <= 1}
        onclick={() => goToPage(1)}
      >
        <ActionIcon name="chevrons-left" size={14} />
      </IconButton>
      <IconButton
        size="sm"
        label={t('batch.prevPage')}
        title={t('batch.prevPage')}
        disabled={loading || safePage <= 1}
        onclick={() => goToPage(safePage - 1)}
      >
        <ActionIcon name="chevron-left" size={14} />
      </IconButton>
      <PageJump
        page={safePage}
        total={pageCount}
        label={t('paginator.pageInput')}
        disabled={loading}
        onNavigate={goToPage}
      />
      <IconButton
        size="sm"
        label={t('batch.nextPage')}
        title={t('batch.nextPage')}
        disabled={loading || safePage >= pageCount}
        onclick={() => goToPage(safePage + 1)}
      >
        <ActionIcon name="chevron-right" size={14} />
      </IconButton>
      <IconButton
        size="sm"
        label={t('batch.lastPage')}
        title={t('batch.lastPage')}
        disabled={loading || safePage >= pageCount}
        onclick={() => goToPage(pageCount)}
      >
        <ActionIcon name="chevrons-right" size={14} />
      </IconButton>
    </div>
  {/if}

  {#if error}<p class="results-explorer__error" role="alert">{error}</p>{/if}
</div>

{#if selected}
  <SchemaRecordDialog
    row={selected}
    fields={versionFields(selected)}
    onclose={() => (selected = null)}
    onsaved={() => {
      selected = null
      notice = ''
      void load(safePage)
    }}
  />
{/if}

<style>
  .results-explorer {
    display: grid;
    gap: var(--space-2);
  }

  .results-explorer__filters,
  .results-explorer__row,
  .results-explorer__pager {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-2);
  }

  .results-explorer__hint {
    margin: 0;
    color: var(--color-text-secondary);
    font-size: var(--font-size-xs);
  }

  /* Polite confirmation of the last revalidation pass (role=status
     announces it without moving focus). */
  .results-explorer__notice {
    margin: 0;
    color: var(--color-text-secondary);
    font-size: var(--font-size-xs);
  }

  .results-explorer__filter-label {
    font-family: var(--font-ui);
    font-size: var(--font-size-xs);
    font-weight: var(--font-weight-medium);
    color: var(--color-text-secondary);
    user-select: none;
  }

  .results-explorer__table {
    max-height: 320px;
    overflow: auto;
  }

  /* Compact warning marker for rows whose record carries `_issues`: the
     accessible name and the tooltip list every `field: issue` pair. */
  .results-explorer__issue {
    display: inline-flex;
    margin-left: var(--space-1);
    color: var(--color-warning);
    vertical-align: text-bottom;
  }

  /* Same table as the batch tab's tasks and history: small tabular figures,
     muted header, one hairline under each row and no outer frame. */
  .results-explorer__records {
    border-collapse: collapse;
    width: 100%;
    font-size: var(--font-size-xs);
    font-variant-numeric: tabular-nums;
  }

  .results-explorer__records th,
  .results-explorer__records td {
    padding: var(--space-1) var(--space-2);
    border-bottom: 1px solid var(--border-subtle);
    text-align: left;
    vertical-align: top;
  }

  .results-explorer__records th {
    color: var(--color-text-muted);
    font-weight: var(--font-weight-medium);
  }

  .results-explorer__error {
    color: var(--color-danger);
  }
</style>
