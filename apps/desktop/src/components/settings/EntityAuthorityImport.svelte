<script lang="ts">
  /**
   * Adds many reference names at once, pasted or from a CSV/TXT file. A file
   * only fills the text field: the owner sees what was read before importing.
   */
  import { Button, Checkbox, Textarea } from '@entropia/ui'
  import {
    importAuthorities,
    parseAuthorityList,
    type AuthorityErrorCode,
    type AuthorityImportResult,
    type AuthorityListEntry,
    type AuthorityListErrorCode,
    type AuthorityState,
  } from '$lib/entity-authorities'
  import { t } from '$lib/i18n'
  import EntityAuthorityError from './EntityAuthorityError.svelte'

  type Props = {
    /** Saves a change over the stored state and reports it to the parent. */
    apply: (change: (state: AuthorityState) => AuthorityState) => Promise<void>
  }

  let { apply }: Props = $props()

  interface SkippedLine {
    line: number
    code: AuthorityErrorCode | AuthorityListErrorCode
    name?: string
  }

  interface Report {
    added: number
    unchanged: number
    homonyms: string[]
    skipped: SkippedLine[]
    ignoredColumns: string[]
  }

  let text = $state('')
  let onePerLine = $state(false)
  let importing = $state(false)
  let empty = $state(false)
  let error = $state.raw<unknown>(null)
  let report = $state.raw<Report | null>(null)
  let picker = $state<HTMLInputElement>()

  /** Spreadsheets still save CSV in the old Windows encoding. */
  function decode(bytes: ArrayBuffer): string {
    const [first, second] = new Uint8Array(bytes)
    if (first === 0xff && second === 0xfe) return new TextDecoder('utf-16le').decode(bytes)
    if (first === 0xfe && second === 0xff) return new TextDecoder('utf-16be').decode(bytes)
    try {
      return new TextDecoder('utf-8', { fatal: true }).decode(bytes)
    } catch {
      return new TextDecoder('windows-1252').decode(bytes)
    }
  }

  function clearOutcome(): void {
    empty = false
    error = null
    report = null
  }

  async function readFile(input: HTMLInputElement): Promise<void> {
    const file = input.files?.[0]
    if (!file) return
    clearOutcome()
    try {
      text = decode(await file.arrayBuffer())
      onePerLine = /\.txt$/i.test(file.name)
    } catch (failure) {
      error = failure
    } finally {
      // Lets the same file be chosen again after correcting it.
      input.value = ''
    }
  }

  async function importList(): Promise<void> {
    if (importing) return
    clearOutcome()
    const list = parseAuthorityList(text, onePerLine ? 'txt' : 'auto')
    if (list.entries.length === 0 && list.errors.length === 0) {
      empty = true
      return
    }
    importing = true
    try {
      let result: AuthorityImportResult<AuthorityListEntry> | null = null
      if (list.entries.length > 0) {
        await apply((state) => {
          result = importAuthorities(state, list.entries)
          return result.state
        })
      }
      report = summarize(result, list.errors, list.ignoredColumns)
      if (report.skipped.length === 0) text = ''
    } catch (failure) {
      error = failure
    } finally {
      importing = false
    }
  }

  function summarize(
    result: AuthorityImportResult<AuthorityListEntry> | null,
    errors: SkippedLine[],
    ignoredColumns: string[]
  ): Report {
    const conflicts = (result?.conflicts ?? []).map(({ entry, code }) => ({
      line: entry.line,
      name: entry.name,
      code,
    }))
    return {
      added: result?.added.length ?? 0,
      unchanged: result?.unchanged.length ?? 0,
      homonyms: (result?.homonyms ?? []).map(({ name }) => name),
      skipped: [...errors, ...conflicts].sort((a, b) => a.line - b.line),
      ignoredColumns,
    }
  }

  function lineLabel({ line, name }: SkippedLine): string {
    return name
      ? t('entityAuthorities.import.lineNamed', { line, name })
      : t('entityAuthorities.import.line', { line })
  }
</script>

<section class="authority-import" aria-labelledby="entity-authority-import-title">
  <h3 id="entity-authority-import-title">{t('entityAuthorities.import.title')}</h3>
  <p>{t('entityAuthorities.import.description')}</p>

  <Textarea
    label={t('entityAuthorities.import.text')}
    placeholder={t('entityAuthorities.import.placeholder')}
    rows={5}
    disabled={importing}
    bind:value={text}
  />
  <Checkbox bind:checked={onePerLine} disabled={importing} size="sm">
    {t('entityAuthorities.import.onePerLine')}
  </Checkbox>

  <div class="authority-import__actions">
    <Button size="sm" disabled={importing} onclick={() => void importList()}>
      {t('entityAuthorities.import.submit')}
    </Button>
    <Button variant="secondary" size="sm" disabled={importing} onclick={() => picker?.click()}>
      {t('entityAuthorities.import.file')}
    </Button>
    <input
      bind:this={picker}
      type="file"
      accept=".csv,.txt,text/csv,text/plain"
      hidden
      aria-label={t('entityAuthorities.import.fileAria')}
      onchange={(event) => void readFile(event.currentTarget)}
    />
  </div>

  {#if error}
    <EntityAuthorityError {error} />
  {/if}
  {#if empty}
    <p class="surface-message surface-message--error" role="alert">
      {t('entityAuthorities.import.empty')}
    </p>
  {/if}

  <div class="authority-import__report" role="status">
    {#if report}
      <p>
        {t('entityAuthorities.import.result', {
          added: report.added,
          unchanged: report.unchanged,
          skipped: report.skipped.length,
        })}
      </p>
      {#if report.homonyms.length > 0}
        <p>{t('entityAuthorities.import.homonyms', { names: report.homonyms.join(', ') })}</p>
      {/if}
      {#if report.ignoredColumns.length > 0}
        <p>
          {t('entityAuthorities.import.ignoredColumns', {
            columns: report.ignoredColumns.join(', '),
          })}
        </p>
      {/if}
      {#if report.skipped.length > 0}
        <ul>
          {#each report.skipped as skipped (skipped.line)}
            <li>{lineLabel(skipped)} {t(`entityAuthorities.error.${skipped.code}`)}</li>
          {/each}
        </ul>
      {/if}
    {/if}
  </div>
</section>

<style>
  .authority-import,
  .authority-import__report {
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
    min-width: 0;
    font-family: var(--font-ui);
    font-size: var(--font-size-sm);
    color: var(--color-text-secondary);
  }

  .authority-import__report:empty {
    display: none;
  }

  h3,
  p {
    margin: 0;
    overflow-wrap: anywhere;
  }

  h3 {
    font-size: var(--font-size-base);
    color: var(--color-text-primary);
  }

  .authority-import__actions {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-2);
  }

  ul {
    max-height: 14rem;
    margin: 0;
    padding-inline-start: var(--space-5);
    overflow-y: auto;
    overflow-wrap: anywhere;
  }
</style>
