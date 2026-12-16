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

/** Distinct, sorted names of the providers that answered, across entries. */
export function usageProviders(usage: readonly BatchUsageEntry[] = []): string[] {
  return [...new Set(usage.flatMap((entry) => entry.providers ?? []))].sort()
}

export function formatUsageTokens(value: number | null): string {
  return value === null ? t('batch.usageNoData') : formatNumber(value)
}

const CELL_DECIMALS = 6
const CELL_FLOOR = 10 ** -CELL_DECIMALS

/**
 * Cost for the US$ headline (`withCurrency`) or for a table cell.
 *
 * The headline keeps four decimals, widening to significant digits for a tiny
 * charge. A table cell always shows six decimals so the digits of every row
 * line up; a non-zero charge that rounds to zero reads `< 0,000001`.
 */
export function formatUsageCost(value: number | null, withCurrency = false): string {
  if (value === null) return t('batch.usageNoData')
  if (!withCurrency) {
    const fixed = { minimumFractionDigits: CELL_DECIMALS, maximumFractionDigits: CELL_DECIMALS }
    if (value !== 0 && Math.abs(value) < CELL_FLOOR / 2) {
      return `< ${formatNumber(CELL_FLOOR, fixed)}`
    }
    return formatNumber(value, fixed)
  }
  // Keep four decimal places unless they would obscure a small charge.
  const precision =
    value !== 0 && Math.abs(value) < 0.0001
      ? { maximumSignificantDigits: 4 }
      : { minimumFractionDigits: 4, maximumFractionDigits: 4 }
  return formatNumber(value, { ...precision, style: 'currency', currency: 'USD' })
}
