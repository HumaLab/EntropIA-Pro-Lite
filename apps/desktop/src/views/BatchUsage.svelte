<script lang="ts">
  import { fromAction } from 'svelte/attachments'
  import { ActionIcon, Disclosure, tooltip } from '@entropia/ui'
  import type { BatchUsageEntry } from '$lib/batch-processing'
  import { formatUsageCost, formatUsageTokens, sumUsage, usageProviders } from '$lib/batch-usage'
  import { formatDateTime, formatNumber, t } from '$lib/i18n'

  let {
    usage = [],
    state: batchState,
    stateLabel,
    operationLabel,
  }: {
    usage?: BatchUsageEntry[]
    state: string
    stateLabel: string
    operationLabel: (kind: string) => string
  } = $props()

  let open = $state(true)
  const totals = $derived(sumUsage(usage))
</script>

<Disclosure class="batch-usage" size="sm" bind:open>
  {#snippet summary()}
    <span class="usage-summary">
      <span class="usage-metric">
        <b>{t('batch.usageTitle')}</b>
        <span class={{ 'usage-status--running': batchState === 'running' }}>
          {stateLabel}{#if totals.updatedAt !== null}
            &#32;·&#32;<time datetime={new Date(totals.updatedAt).toISOString()}>
              {formatDateTime(totals.updatedAt, { timeStyle: 'medium' })}
            </time>
          {/if}
        </span>
      </span>
      <span class="usage-metric">
        <span>{t('batch.usageConfirmedCost')}</span>
        <strong class="usage-figure">{formatUsageCost(totals.costUsd, true)}</strong>
      </span>
      <span class="usage-metric">
        <span>{t('batch.usageTotalTokens')}</span>
        <strong class="usage-figure">{formatUsageTokens(totals.totalTokens)}</strong>
      </span>
      <span class="usage-metric">
        <span>{t('batch.usageInput')}</span>
        <b>{formatUsageTokens(totals.inputTokens)}</b>
      </span>
      <span class="usage-metric">
        <span>{t('batch.usageOutput')}</span>
        <b>{formatUsageTokens(totals.outputTokens)}</b>
      </span>
    </span>
  {/snippet}
  {#snippet meta()}
    {const action = $derived(t(open ? 'batch.usageHide' : 'batch.usageShow'))}
    <span class="usage-toggle" {@attach fromAction(tooltip, () => action)}>
      <ActionIcon name={open ? 'eye' : 'eye-off'} size={16} />
      <span class="sr-only">{action}</span>
    </span>
  {/snippet}

  <div class="usage-breakdown">
    {#if usage.length === 0}
      <p>{t('batch.usageEmpty')}</p>
    {:else}
      <!-- svelte-ignore a11y_no_noninteractive_tabindex (Keyboard users must be able to scroll this region.) -->
      <div class="usage-scroll" role="region" aria-label={t('batch.usageBreakdown')} tabindex="0">
        <table aria-label={t('batch.usageBreakdown')}>
          <thead>
            <tr>
              <th scope="col">{t('batch.colOperation')}</th>
              <th scope="col">{t('batch.usageUsedModel')}</th>
              <th scope="col">{t('batch.usageInput')}</th>
              <th scope="col">{t('batch.usageOutput')}</th>
              <th scope="col">{t('batch.usageTotalTokens')}</th>
              <th scope="col">{t('batch.usageCost')}</th>
            </tr>
          </thead>
          <tbody>
            {#each usage as entry (JSON.stringify([entry.kind, entry.model]))}
              {const providers = $derived(usageProviders([entry]))}
              <tr>
                <td>{operationLabel(entry.kind)}</td>
                <td>
                  {entry.model}
                  {#if providers.length > 0}
                    <span class="usage-providers">
                      {t('batch.usageProviders', { providers: providers.join(', ') })}
                    </span>
                  {/if}
                </td>
                <td>{formatUsageTokens(entry.inputTokens)}</td>
                <td>{formatUsageTokens(entry.outputTokens)}</td>
                <td>{formatUsageTokens(entry.totalTokens)}</td>
                <td class="usage-cost-cell">
                  {#if totals.costUsd !== null && totals.costUsd > 0 && entry.costUsd !== null}
                    <span class="usage-share" aria-hidden="true">
                      <span style:width={`${(entry.costUsd / totals.costUsd) * 100}%`}></span>
                    </span>
                  {/if}
                  <b class="usage-cost">{formatUsageCost(entry.costUsd)}</b>
                </td>
              </tr>
            {/each}
          </tbody>
        </table>
      </div>
      <p class="usage-note">
        <span>{t('batch.usageIncludesRetries')}</span>
        {#if totals.missingRequests > 0}
          <span class="usage-warning">
            {t(totals.missingRequests === 1 ? 'batch.usageMissingOne' : 'batch.usageMissing', {
              count: formatNumber(totals.missingRequests),
            })}
          </span>
        {/if}
      </p>
    {/if}
  </div>
</Disclosure>

<style>
  :global(.disclosure.batch-usage) {
    margin-inline: calc(-1 * var(--space-3));
    padding: var(--space-2) var(--space-3);
    background: var(--color-surface-raised);
    border-block: 1px solid var(--color-border-strong);
    font-variant-numeric: tabular-nums;
  }

  .usage-summary {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: var(--space-2) var(--space-4);
  }

  .usage-metric {
    display: grid;
    gap: var(--space-1);
    color: var(--color-text-secondary);
  }

  .usage-metric b,
  .usage-figure,
  .usage-cost {
    color: var(--color-text-primary);
    font-weight: var(--font-weight-semibold);
  }

  .usage-figure {
    font-size: var(--font-size-lg);
    line-height: var(--line-height-base);
  }

  .usage-status--running {
    color: var(--color-success);
  }

  /* Clear of the "Salida" metric beside it; the icon is the whole control. */
  .usage-toggle {
    display: inline-flex;
    align-items: center;
    margin-inline-start: var(--space-4);
    color: var(--color-accent);
  }

  .sr-only {
    position: absolute;
    width: 1px;
    height: 1px;
    padding: 0;
    margin: -1px;
    overflow: hidden;
    clip: rect(0, 0, 0, 0);
    clip-path: inset(50%);
    white-space: nowrap;
    border: 0;
  }

  .usage-breakdown {
    color: var(--color-text-secondary);
    font-size: var(--font-size-xs);
  }

  .usage-breakdown p {
    margin: 0;
  }

  .usage-scroll {
    overflow-x: auto;
  }

  .usage-scroll:focus-visible {
    outline: none;
    box-shadow: var(--focus-ring);
  }

  table {
    width: 100%;
    border-collapse: collapse;
    text-align: end;
    white-space: nowrap;
  }

  th,
  td {
    padding: var(--space-1) var(--space-2);
    border-bottom: 1px solid var(--color-border);
  }

  :is(th, td):nth-child(-n + 2) {
    text-align: start;
  }

  th {
    font-weight: var(--font-weight-semibold);
  }

  tbody tr:hover {
    background: var(--color-accent-soft);
  }

  .usage-providers {
    display: block;
    font-size: var(--font-size-xs);
    color: var(--color-text-muted);
  }

  .usage-share {
    display: inline-block;
    inline-size: 5rem;
    block-size: var(--space-1);
    margin-inline-end: var(--space-2);
    border-radius: var(--radius-xs);
    background: var(--color-border);
    overflow: hidden;
    vertical-align: middle;
  }

  .usage-share > span {
    display: block;
    height: 100%;
    background: var(--color-success);
  }

  /* Fixed width + right alignment keep the digits and the share bars on the
     same columns in every row. */
  .usage-cost {
    display: inline-block;
    min-inline-size: 11ch;
    text-align: end;
    font-variant-numeric: tabular-nums;
  }

  .usage-breakdown .usage-note {
    margin-top: var(--space-2);
  }

  .usage-warning {
    color: var(--color-warning);
  }
</style>
