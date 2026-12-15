import type { BatchUsageEntry } from './batch-processing'
import { formatNumber, t } from './i18n'

/** Each metric sums only its reported values; confirmed zero stays distinct from null. */
export function sumUsage(usage: readonly BatchUsageEntry[] = []) {
  let inputTokens: number | null = null
  let outputTokens: number | null = null
  let totalTokens: number | null = null
  let costUsd: number | null = null
  let updatedAt: number | null = null
  let missingRequests = 0
  for (const entry of usage) {
    if (entry.inputTokens !== null) inputTokens = (inputTokens ?? 0) + entry.inputTokens
    if (entry.outputTokens !== null) outputTokens = (outputTokens ?? 0) + entry.outputTokens
    if (entry.totalTokens !== null) totalTokens = (totalTokens ?? 0) + entry.totalTokens
    if (entry.costUsd !== null) costUsd = (costUsd ?? 0) + entry.costUsd
    updatedAt = Math.max(updatedAt ?? entry.updatedAt, entry.updatedAt)
    missingRequests += entry.missingRequests
  }
  return { inputTokens, outputTokens, totalTokens, costUsd, updatedAt, missingRequests }
}

export function formatUsageTokens(value: number | null): string {
  return value === null ? t('batch.usageNoData') : formatNumber(value)
}

export function formatUsageCost(value: number | null, withCurrency = false): string {
  if (value === null) return t('batch.usageNoData')
  // Keep four decimal places unless they would obscure a small charge.
  const precision = value !== 0 && Math.abs(value) < 0.0001
    ? { maximumSignificantDigits: 4 }
    : { minimumFractionDigits: 4, maximumFractionDigits: 4 }
  return formatNumber(value, {
    ...precision,
    ...(withCurrency ? { style: 'currency', currency: 'USD' } : {}),
  })
}
