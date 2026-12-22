import { describe, expect, it } from 'vitest'
import {
  MODEL_PARAM_FLOWS,
  MODEL_PARAM_KEYS,
  MODEL_PARAM_RANGES,
  maxTokensRange,
  normalizedNumericText,
  readModelParamsFromSettings,
  validateModelParamsForFlow,
} from './model-params'
import { DEFAULT_MODEL_PARAMS_BY_FLOW, SETTINGS_KEYS } from './settings'

describe('shared model-params helpers', () => {
  it('exposes the six flows with the writing agent flagged', () => {
    expect(MODEL_PARAM_FLOWS.map((flow) => flow.id)).toEqual([
      'ocrCorrection',
      'summary',
      'ner',
      'triplets',
      'writingAgent',
      'schema',
    ])
    expect(MODEL_PARAM_FLOWS.find((flow) => flow.id === 'writingAgent')?.agent).toBe(true)
  })

  it('maps the writing agent to its settings keys', () => {
    expect(MODEL_PARAM_KEYS.writingAgent.model).toBe(SETTINGS_KEYS.LLM_WRITING_AGENT_MODEL)
    expect(MODEL_PARAM_KEYS.writingAgent.temperature).toBe(
      SETTINGS_KEYS.LLM_WRITING_AGENT_TEMPERATURE
    )
    expect(MODEL_PARAM_KEYS.writingAgent.maxTokens).toBe(SETTINGS_KEYS.LLM_WRITING_AGENT_MAX_TOKENS)
    expect(MODEL_PARAM_KEYS.writingAgent.reasoning).toBe(SETTINGS_KEYS.LLM_WRITING_AGENT_REASONING)
  })

  it('gives the writing agent its wider token range with 1000-steppers', () => {
    expect(maxTokensRange('writingAgent')).toEqual([1024, 131072])
    expect(maxTokensRange('summary')).toEqual([1, 16000])
    expect(MODEL_PARAM_RANGES.temperature).toMatchObject({ min: 0, max: 2 })
  })

  it('reads the writing agent from settings with its own default model', () => {
    const params = readModelParamsFromSettings(new Map(), 'writingAgent', 'openai/gpt-x')
    expect(params.model).toBe(DEFAULT_MODEL_PARAMS_BY_FLOW.writingAgent.model)
    expect(params.maxTokens).toBe(DEFAULT_MODEL_PARAMS_BY_FLOW.writingAgent.maxTokens)
  })

  it('validates the writing agent flow without sampling params', () => {
    const valid = { ...DEFAULT_MODEL_PARAMS_BY_FLOW.writingAgent }
    expect(validateModelParamsForFlow('writingAgent', valid)).toBeNull()
    expect(validateModelParamsForFlow('writingAgent', { ...valid, temperature: '9' })).toContain(
      'temperature'
    )
    expect(validateModelParamsForFlow('writingAgent', { ...valid, model: '  ' })).toContain('model')
  })

  it('canonicalizes numeric text the way the Settings save does', () => {
    expect(normalizedNumericText('007')).toBe('7')
    expect(normalizedNumericText('')).toBe('')
  })
})
