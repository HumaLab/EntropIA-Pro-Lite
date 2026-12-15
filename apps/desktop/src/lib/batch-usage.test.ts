import { describe, expect, it } from 'vitest'
import type { BatchUsageEntry } from './batch-processing'
import { formatUsageCost, usageProviders } from './batch-usage'

describe('formatUsageCost', () => {
  it('always shows six decimals in a table cell', () => {
    expect(formatUsageCost(0.0031)).toBe('0,003100')
    expect(formatUsageCost(0.00004507)).toBe('0,000045')
    expect(formatUsageCost(0)).toBe('0,000000')
  })

  it('marks a non-zero charge that rounds to zero', () => {
    expect(formatUsageCost(0.0000001)).toBe('< 0,000001')
    expect(formatUsageCost(0.0000005)).toBe('0,000001')
  })

  it('keeps null as no data', () => {
    expect(formatUsageCost(null)).toBe('Sin dato')
  })

  it('keeps the headline format with the currency', () => {
    expect(formatUsageCost(0.0036, true)).toMatch(/^US\$\s*0,0036$/)
    expect(formatUsageCost(0.00004507, true)).toMatch(/^US\$\s*0,00004507$/)
  })
})

describe('usageProviders', () => {
  const entry = (providers?: string[]): BatchUsageEntry => ({
    kind: 'embedding',
    model: 'baai/bge-m3',
    inputTokens: 1,
    outputTokens: null,
    totalTokens: 1,
    costUsd: 0,
    missingRequests: 0,
    updatedAt: 1,
    providers,
  })

  it('lists each serving provider once, sorted', () => {
    expect(usageProviders([entry(['Parasail']), entry(['DeepInfra', 'Parasail'])])).toEqual([
      'DeepInfra',
      'Parasail',
    ])
  })

  it('is empty for older payloads without providers', () => {
    expect(usageProviders([entry(), entry([])])).toEqual([])
    expect(usageProviders(undefined)).toEqual([])
  })
})
