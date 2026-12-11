import { describe, expect, it } from 'vitest'
import {
  INVALID_CUSTOM_SERVER,
  NO_MODEL_FOR_PROVIDER,
  OPENROUTER_KEY_MISSING,
  PROVIDER_DISABLED,
  PROVIDER_UNAVAILABLE,
  describeLlmError,
  llmErrorCode,
} from './llm-errors'

describe('llm-errors routing codes (ENT-004b)', () => {
  it('extracts the code from a backend rejection, string or Error', () => {
    expect(llmErrorCode(`${PROVIDER_DISABLED}: the custom provider is disabled`)).toBe(
      PROVIDER_DISABLED
    )
    expect(llmErrorCode(new Error(`${NO_MODEL_FOR_PROVIDER}: no model configured`))).toBe(
      NO_MODEL_FOR_PROVIDER
    )
    expect(llmErrorCode(new Error(`invoke failed: ${PROVIDER_UNAVAILABLE}`))).toBe(
      PROVIDER_UNAVAILABLE
    )
    expect(llmErrorCode(INVALID_CUSTOM_SERVER)).toBe(INVALID_CUSTOM_SERVER)
    expect(llmErrorCode(OPENROUTER_KEY_MISSING)).toBe(OPENROUTER_KEY_MISSING)
  })

  it('returns null when no routing code travels', () => {
    expect(llmErrorCode(new Error('boom'))).toBeNull()
    expect(llmErrorCode('')).toBeNull()
    expect(llmErrorCode(null)).toBeNull()
    expect(llmErrorCode(undefined)).toBeNull()
    expect(llmErrorCode(42)).toBeNull()
  })

  it('maps every routing code to its translated sentence', () => {
    const translate = (key: string) => `<${key}>`
    for (const code of [
      PROVIDER_DISABLED,
      PROVIDER_UNAVAILABLE,
      NO_MODEL_FOR_PROVIDER,
      INVALID_CUSTOM_SERVER,
      OPENROUTER_KEY_MISSING,
    ]) {
      expect(describeLlmError(new Error(`${code}: detail`), translate, () => 'fallback')).toBe(
        `<settings.providerError.${code}>`
      )
    }
  })

  it('keeps the backend message for unknown failures, like describeBackendError', () => {
    const translate = (key: string) => `<${key}>`
    expect(describeLlmError(new Error('boom'), translate, () => 'fallback')).toBe('boom')
    expect(describeLlmError('raw string', translate, () => 'fallback')).toBe('raw string')
    expect(describeLlmError(new Error('  '), translate, () => 'fallback')).toBe('fallback')
    expect(describeLlmError(null, translate, () => 'fallback')).toBe('fallback')
  })
})
