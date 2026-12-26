<script lang="ts">
  /**
   * "Importar paquete de EntropIA App": pick a `.entropia.zip`, let Rust check
   * it in full and plan the import (nothing written), show its fingerprint and
   * what will happen, then import with that same fingerprint and show the
   * result with the acknowledgement code. Opened from ImportSourcesDialog; the
   * parent (HomeView) owns it, as it owns the Internet Archive dialog.
   */
  import { t, type I18nKey } from '$lib/i18n'
  import {
    countOutcomes,
    importAppPackage,
    inspectAppPackage,
    isPackageChangedError,
    pickAppPackage,
    reasonKey,
    type AppPackageItemLine,
    type AppPackageSummary,
  } from '$lib/app-package'
  import { notifyDocumentExplorerCollectionChanged } from '$lib/document-explorer'
  import { Button, ConfirmDialog } from '@entropia/ui'

  let { onClose, onImported }: { onClose: () => void; onImported: (collectionId: string) => void } =
    $props()

  /**
   * 'idle': nothing chosen yet. 'inspecting' / 'importing': Rust is working,
   * the dialog cannot be dismissed. 'review': the plan, before writing.
   * 'done': the result and the acknowledgement code.
   */
  let phase = $state<'idle' | 'inspecting' | 'review' | 'importing' | 'done'>('idle')
  let packagePath = $state<string | null>(null)
  let summary = $state<AppPackageSummary | null>(null)
  let problem = $state<string | null>(null)
  let copied = $state(false)

  const busy = $derived(phase === 'inspecting' || phase === 'importing')
  const packageRejected = $derived((summary?.packageErrors.length ?? 0) > 0)
  const counts = $derived(summary ? countOutcomes(summary.items) : null)
  /** Something would be written: a new item or a new revision. */
  const hasWork = $derived(
    summary?.items.some((line) => line.outcome === 'new' || line.outcome === 'update') ?? false
  )
  /**
   * The ack after an import, and also when the package is already imported in
   * full: there is no import to run, and the phone may still need the code.
   */
  /** Every item is already in the archive: nothing to import, only the ack. */
  const alreadyImported = $derived(phase === 'review' && !packageRejected && !hasWork)
  const showAck = $derived(!!summary?.ack && (phase === 'done' || alreadyImported))
  /** No import can run from here, so the only way out closes rather than cancels. */
  const nothingToRun = $derived(phase === 'done' || alreadyImported)

  function errorText(error: unknown): string {
    if (isPackageChangedError(error)) return t('appPackage.error.changed')
    return error instanceof Error ? error.message : String(error)
  }

  async function choose() {
    problem = null
    let path: string | null
    try {
      path = await pickAppPackage()
    } catch (error) {
      problem = errorText(error)
      return
    }
    if (!path) return
    packagePath = path
    phase = 'inspecting'
    try {
      summary = await inspectAppPackage(path)
      phase = 'review'
    } catch (error) {
      problem = errorText(error)
      phase = 'idle'
    }
  }

  async function runImport() {
    if (!packagePath || !summary?.fingerprint) return
    problem = null
    phase = 'importing'
    try {
      summary = await importAppPackage(packagePath, summary.fingerprint)
      if (summary.collectionId) notifyDocumentExplorerCollectionChanged(summary.collectionId)
      phase = 'done'
    } catch (error) {
      problem = errorText(error)
      // A changed package needs a fresh look; any other failure keeps the plan.
      phase = isPackageChangedError(error) ? 'idle' : 'review'
    }
  }

  async function copyAck() {
    if (!summary?.ack) return
    try {
      await navigator.clipboard.writeText(summary.ack)
      copied = true
    } catch {
      copied = false
    }
  }

  function goToCollection() {
    if (summary?.collectionId) onImported(summary.collectionId)
    else onClose()
  }

  function handleConfirm() {
    if (phase === 'idle') void choose()
    else if (phase === 'review') void runImport()
    else if (phase === 'done') goToCollection()
  }

  function handleCancel() {
    if (!busy) onClose()
  }

  const confirmLabel = $derived.by(() => {
    if (phase === 'idle' || phase === 'inspecting') return t('appPackage.choose')
    if (phase === 'review' || phase === 'importing')
      return packageRejected || !hasWork ? undefined : t('appPackage.import')
    return summary?.collectionId ? t('appPackage.goToCollection') : undefined
  })

  function kindLabel(line: AppPackageItemLine): string {
    return line.kind ? t(`appPackage.kind.${line.kind}` as I18nKey) : ''
  }

  function reasonText(line: AppPackageItemLine): string | null {
    const key = reasonKey(line)
    if (key) {
      const consent = line.consent ? t(`appPackage.consent.status.${line.consent}` as I18nKey) : ''
      return t(key as I18nKey, { consent })
    }
    if (!line.code) return null
    return line.detail ? `${line.code}: ${line.detail}` : line.code
  }
</script>

{#snippet itemLine(line: AppPackageItemLine)}
  {const reason = $derived(reasonText(line))}
  <li class="app-package__line" data-outcome={line.outcome}>
    <div class="app-package__line-head">
      <span class="app-package__line-title">{line.title ?? t('appPackage.untitled')}</span>
      <span class="app-package__line-kind">{kindLabel(line)}</span>
      <span class="app-package__line-outcome">
        {t(`appPackage.outcome.${line.outcome}` as I18nKey)}
      </span>
    </div>
    {#if reason}
      <p class="app-package__line-note">{reason}</p>
    {/if}
    {#if line.removedPages > 0}
      <p class="app-package__line-note">
        {line.removedPages === 1
          ? t('appPackage.removedPages.one', { count: line.removedPages })
          : t('appPackage.removedPages.other', { count: line.removedPages })}
      </p>
    {/if}
    {#if line.outcome !== 'skipped' && line.outcome !== 'rejected'}
      {#if line.allowCloudStorage === false}
        <p class="app-package__line-note app-package__line-note--consent">
          {t('appPackage.consent.localOnly')}
        </p>
      {/if}
      {#if line.allowTranscriptionService === false}
        <p class="app-package__line-note app-package__line-note--consent">
          {t('appPackage.consent.noTranscriptionService')}
        </p>
      {/if}
    {/if}
  </li>
{/snippet}

<ConfirmDialog
  title={t('appPackage.title')}
  size="wide"
  titleId="app-package-dialog-title"
  cancelLabel={nothingToRun ? t('appPackage.close') : t('appPackage.cancel')}
  cancelDisabled={busy}
  dismissOnOverlay={false}
  {confirmLabel}
  confirmDisabled={busy}
  confirming={busy}
  error={problem}
  oncancel={handleCancel}
  onconfirm={handleConfirm}
>
  {#if phase === 'idle'}
    <p class="app-package__intro">{t('appPackage.intro')}</p>
  {:else if phase === 'inspecting'}
    <p class="app-package__status" role="status">{t('appPackage.inspecting')}</p>
  {:else if summary}
    <div class="app-package">
      <dl class="app-package__facts">
        {#if summary.fingerprint}
          <div>
            <dt>{t('appPackage.fingerprint')}</dt>
            <dd class="app-package__code" data-testid="app-package-fingerprint">
              {summary.fingerprint}
            </dd>
          </div>
        {/if}
        {#if summary.batchName}
          <div>
            <dt>{t('appPackage.batch')}</dt>
            <dd>{summary.batchName}</dd>
          </div>
        {/if}
        {#if showAck}
          <div>
            <dt>{t('appPackage.ack')}</dt>
            <dd class="app-package__ack">
              <span class="app-package__code" data-testid="app-package-ack">{summary.ack}</span>
              <Button variant="link" size="sm" onclick={copyAck}>
                {copied ? t('appPackage.copied') : t('appPackage.copy')}
              </Button>
            </dd>
          </div>
        {/if}
      </dl>
      {#if showAck}
        <p class="app-package__hint">{t('appPackage.ackHint')}</p>
      {:else if phase !== 'done' && summary.fingerprint && !packageRejected}
        <p class="app-package__hint">{t('appPackage.fingerprintHint')}</p>
      {/if}

      {#if packageRejected}
        <p class="surface-message surface-message--error" role="alert">
          {t('appPackage.packageRejected')}
        </p>
        <ul class="app-package__errors">
          {#each summary.packageErrors as issue, index (index)}
            <li><code>{issue.code}</code> {issue.detail}</li>
          {/each}
        </ul>
      {:else}
        {#if phase === 'importing'}
          <p class="app-package__status" role="status">{t('appPackage.importing')}</p>
        {/if}
        <h3 class="app-package__heading">
          {phase === 'done'
            ? t('appPackage.summaryTitle')
            : alreadyImported
              ? t('appPackage.alreadyImportedTitle')
              : t('appPackage.planTitle')}
        </h3>
        {#if counts}
          <dl class="app-package__counts">
            <div>
              <dt>{t('appPackage.count.imported')}</dt>
              <dd>{counts.imported}</dd>
            </div>
            <div>
              <dt>{t('appPackage.count.unchanged')}</dt>
              <dd>{counts.unchanged}</dd>
            </div>
            <div>
              <dt>{t('appPackage.count.skipped')}</dt>
              <dd>{counts.skipped}</dd>
            </div>
            <div>
              <dt>{t('appPackage.count.rejected')}</dt>
              <dd>{counts.rejected}</dd>
            </div>
          </dl>
        {/if}
        <ul class="app-package__lines">
          {#each summary.items as line (line.id)}
            {@render itemLine(line)}
          {/each}
        </ul>
        {#if summary.missing.length > 0}
          <p class="app-package__hint">
            {t('appPackage.missing', {
              titles: summary.missing.map((entry) => entry.title).join(', '),
            })}
          </p>
        {/if}
      {/if}
    </div>
  {/if}
</ConfirmDialog>

<style>
  .app-package {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
    font-size: var(--font-size-sm);
    color: var(--color-text-secondary);
  }

  .app-package__intro,
  .app-package__status {
    font-size: var(--font-size-sm);
    color: var(--color-text-secondary);
  }

  .app-package__facts,
  .app-package__counts {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-4);
  }

  .app-package__facts dt,
  .app-package__counts dt {
    font-size: var(--font-size-2xs);
    text-transform: uppercase;
    letter-spacing: var(--letter-spacing-caps);
    color: var(--color-text-muted);
  }

  .app-package__facts dd,
  .app-package__counts dd {
    margin: 0;
    color: var(--color-text-primary);
  }

  .app-package__counts dd {
    font-family: var(--font-reading);
    font-size: var(--font-size-lg);
  }

  .app-package__code {
    font-family: var(--font-mono);
    font-size: var(--font-size-lg);
  }

  .app-package__ack {
    display: flex;
    align-items: baseline;
    gap: var(--space-2);
  }

  .app-package__hint,
  .app-package__line-note {
    font-size: var(--font-size-xs);
    color: var(--color-text-muted);
  }

  .app-package__line-note--consent {
    color: var(--color-text-secondary);
  }

  .app-package__heading {
    font-size: var(--font-size-sm);
    font-weight: var(--font-weight-medium);
    color: var(--color-text-primary);
  }

  .app-package__lines,
  .app-package__errors {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
    max-height: 280px;
    overflow-y: auto;
    list-style: none;
  }

  .app-package__line-head {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: var(--space-2);
  }

  .app-package__line-title {
    color: var(--color-text-primary);
  }

  .app-package__line-kind,
  .app-package__line-outcome {
    font-size: var(--font-size-xs);
    color: var(--color-text-muted);
  }

  .app-package__line[data-outcome='rejected'] .app-package__line-outcome {
    color: var(--color-danger);
  }
</style>
