import { DEFAULT_MODEL_PARAMS_BY_FLOW, SETTINGS_KEYS, isReasoningChoice } from './settings'

/**
 * Shared Model Params helpers (extracted from SettingsView).
 *
 * SettingsView renders one card per flow; the writing-agent tab reuses the
 * `writingAgent` card through ModelParamsCard. Both read and write the same
 * settings keys, so a change in one place shows in the other.
 */

export type ModelParamFlow =
  'ocrCorrection' | 'summary' | 'ner' | 'triplets' | 'writingAgent' | 'schema'

export type EditableModelParams = {
  model: string
  temperature: string
  maxTokens: string
  topP: string
  topK: string
  presencePenalty: string
  frequencyPenalty: string
  stopSequences: string
  reasoning: import('./settings').ReasoningChoice
}

export type SamplingParam =
  'topP' | 'topK' | 'presencePenalty' | 'frequencyPenalty' | 'stopSequences'

export type ModelParamKeys = Record<Exclude<keyof EditableModelParams, SamplingParam>, string> &
  Partial<Record<SamplingParam | 'custom', string>>

export const MODEL_PARAM_FLOWS: Array<{ id: ModelParamFlow; agent?: boolean }> = [
  { id: 'ocrCorrection' },
  { id: 'summary' },
  { id: 'ner' },
  { id: 'triplets' },
  { id: 'writingAgent', agent: true },
  { id: 'schema' },
]

export function maxTokensRange(flow: ModelParamFlow): [number, number] {
  return flow === 'writingAgent' ? [1024, 131072] : [1, 16000]
}

/**
 * Stepper bounds for the Model Params cards: the step only drives the
 * «−»/«+» buttons and the arrow keys — anything typed in range stays
 * accepted even off the step. The bounds mirror `validateModelParams`;
 * maxTokens varies per flow through `maxTokensRange` (1000-step writing
 * agent, 100-step the rest).
 */
export const MODEL_PARAM_RANGES = {
  temperature: { min: 0, max: 2, step: 0.1 },
  topP: { min: 0, max: 1, step: 0.05 },
  topK: { min: 0, max: 1000, step: 1 },
  presencePenalty: { min: -2, max: 2, step: 0.1 },
  frequencyPenalty: { min: -2, max: 2, step: 0.1 },
} as const

export const MODEL_PARAM_KEYS: Record<ModelParamFlow, ModelParamKeys> = {
  ocrCorrection: {
    model: SETTINGS_KEYS.LLM_OCR_CORRECTION_MODEL,
    custom: SETTINGS_KEYS.LLM_OCR_CORRECTION_MODEL_CUSTOM_SERVER,
    temperature: SETTINGS_KEYS.LLM_OCR_CORRECTION_TEMPERATURE,
    maxTokens: SETTINGS_KEYS.LLM_OCR_CORRECTION_MAX_TOKENS,
    topP: SETTINGS_KEYS.LLM_OCR_CORRECTION_TOP_P,
    topK: SETTINGS_KEYS.LLM_OCR_CORRECTION_TOP_K,
    presencePenalty: SETTINGS_KEYS.LLM_OCR_CORRECTION_PRESENCE_PENALTY,
    frequencyPenalty: SETTINGS_KEYS.LLM_OCR_CORRECTION_FREQUENCY_PENALTY,
    stopSequences: SETTINGS_KEYS.LLM_OCR_CORRECTION_STOP_SEQUENCES,
    reasoning: SETTINGS_KEYS.LLM_OCR_CORRECTION_REASONING,
  },
  summary: {
    model: SETTINGS_KEYS.LLM_SUMMARY_MODEL,
    custom: SETTINGS_KEYS.LLM_SUMMARY_MODEL_CUSTOM_SERVER,
    temperature: SETTINGS_KEYS.LLM_SUMMARY_TEMPERATURE,
    maxTokens: SETTINGS_KEYS.LLM_SUMMARY_MAX_TOKENS,
    topP: SETTINGS_KEYS.LLM_SUMMARY_TOP_P,
    topK: SETTINGS_KEYS.LLM_SUMMARY_TOP_K,
    presencePenalty: SETTINGS_KEYS.LLM_SUMMARY_PRESENCE_PENALTY,
    frequencyPenalty: SETTINGS_KEYS.LLM_SUMMARY_FREQUENCY_PENALTY,
    stopSequences: SETTINGS_KEYS.LLM_SUMMARY_STOP_SEQUENCES,
    reasoning: SETTINGS_KEYS.LLM_SUMMARY_REASONING,
  },
  ner: {
    model: SETTINGS_KEYS.LLM_NER_MODEL,
    custom: SETTINGS_KEYS.LLM_NER_MODEL_CUSTOM_SERVER,
    temperature: SETTINGS_KEYS.LLM_NER_TEMPERATURE,
    maxTokens: SETTINGS_KEYS.LLM_NER_MAX_TOKENS,
    topP: SETTINGS_KEYS.LLM_NER_TOP_P,
    topK: SETTINGS_KEYS.LLM_NER_TOP_K,
    presencePenalty: SETTINGS_KEYS.LLM_NER_PRESENCE_PENALTY,
    frequencyPenalty: SETTINGS_KEYS.LLM_NER_FREQUENCY_PENALTY,
    stopSequences: SETTINGS_KEYS.LLM_NER_STOP_SEQUENCES,
    reasoning: SETTINGS_KEYS.LLM_NER_REASONING,
  },
  triplets: {
    model: SETTINGS_KEYS.LLM_TRIPLETS_MODEL,
    custom: SETTINGS_KEYS.LLM_TRIPLETS_MODEL_CUSTOM_SERVER,
    temperature: SETTINGS_KEYS.LLM_TRIPLETS_TEMPERATURE,
    maxTokens: SETTINGS_KEYS.LLM_TRIPLETS_MAX_TOKENS,
    topP: SETTINGS_KEYS.LLM_TRIPLETS_TOP_P,
    topK: SETTINGS_KEYS.LLM_TRIPLETS_TOP_K,
    presencePenalty: SETTINGS_KEYS.LLM_TRIPLETS_PRESENCE_PENALTY,
    frequencyPenalty: SETTINGS_KEYS.LLM_TRIPLETS_FREQUENCY_PENALTY,
    stopSequences: SETTINGS_KEYS.LLM_TRIPLETS_STOP_SEQUENCES,
    reasoning: SETTINGS_KEYS.LLM_TRIPLETS_REASONING,
  },
  schema: {
    model: SETTINGS_KEYS.LLM_SCHEMA_MODEL,
    custom: SETTINGS_KEYS.LLM_SCHEMA_MODEL_CUSTOM_SERVER,
    temperature: SETTINGS_KEYS.LLM_SCHEMA_TEMPERATURE,
    maxTokens: SETTINGS_KEYS.LLM_SCHEMA_MAX_TOKENS,
    topP: SETTINGS_KEYS.LLM_SCHEMA_TOP_P,
    topK: SETTINGS_KEYS.LLM_SCHEMA_TOP_K,
    presencePenalty: SETTINGS_KEYS.LLM_SCHEMA_PRESENCE_PENALTY,
    frequencyPenalty: SETTINGS_KEYS.LLM_SCHEMA_FREQUENCY_PENALTY,
    stopSequences: SETTINGS_KEYS.LLM_SCHEMA_STOP_SEQUENCES,
    reasoning: SETTINGS_KEYS.LLM_SCHEMA_REASONING,
  },
  writingAgent: {
    model: SETTINGS_KEYS.LLM_WRITING_AGENT_MODEL,
    custom: SETTINGS_KEYS.LLM_WRITING_AGENT_MODEL_CUSTOM_SERVER,
    temperature: SETTINGS_KEYS.LLM_WRITING_AGENT_TEMPERATURE,
    maxTokens: SETTINGS_KEYS.LLM_WRITING_AGENT_MAX_TOKENS,
    reasoning: SETTINGS_KEYS.LLM_WRITING_AGENT_REASONING,
  },
}

export const INTEGER_TEXT_PATTERN = /^[+-]?\d+$/
export const DECIMAL_TEXT_PATTERN = /^[+-]?(\d+(\.\d+)?|\.\d+)$/

// Numeric values travel as TEXT to Rust (str::parse): only what Rust can
// parse is accepted — plain integers and plain decimals (no '12.0' for
// integers, no '1e3' or '0x10' notation). JS Number() is more lenient.

export function validNumberText(value: string | null, min: number, max: number): string | null {
  const trimmed = value?.trim()
  if (!trimmed || !DECIMAL_TEXT_PATTERN.test(trimmed)) return null
  const parsed = Number(trimmed)
  return Number.isFinite(parsed) && parsed >= min && parsed <= max ? trimmed : null
}

export function validIntegerText(value: string | null, min: number, max: number): string | null {
  const trimmed = value?.trim()
  if (!trimmed || !INTEGER_TEXT_PATTERN.test(trimmed)) return null
  const parsed = Number(trimmed)
  return Number.isInteger(parsed) && parsed >= min && parsed <= max ? trimmed : null
}

/** Canonicalizes validated numeric text ('007' → '7', '.5' → '0.5'); empty stays empty. */
export function normalizedNumericText(value: string): string {
  const trimmed = value.trim()
  return trimmed ? String(Number(trimmed)) : ''
}

export function readModelParamsFromSettings(
  settingsMap: Map<string, string>,
  flow: ModelParamFlow,
  effectiveGlobalModel: string | null
): EditableModelParams {
  const keys = MODEL_PARAM_KEYS[flow]
  const defaults = DEFAULT_MODEL_PARAMS_BY_FLOW[flow]
  const stored = (key: string | undefined) => (key ? (settingsMap.get(key) ?? null) : null)
  const [minTokens, maxTokens] = maxTokensRange(flow)
  // Keep schema inheritance live: saving a blank must not pin today's general model.
  const inheritedModel = flow === 'writingAgent' || flow === 'schema' ? null : effectiveGlobalModel
  return {
    model: settingsMap.get(keys.model)?.trim() || inheritedModel || defaults.model,
    temperature: validNumberText(stored(keys.temperature), 0, 2) ?? defaults.temperature,
    maxTokens: validIntegerText(stored(keys.maxTokens), minTokens, maxTokens) ?? defaults.maxTokens,
    topP: validNumberText(stored(keys.topP), 0, 1) ?? defaults.topP,
    topK: validIntegerText(stored(keys.topK), 0, 1000) ?? defaults.topK,
    presencePenalty:
      validNumberText(stored(keys.presencePenalty), -2, 2) ?? defaults.presencePenalty,
    frequencyPenalty:
      validNumberText(stored(keys.frequencyPenalty), -2, 2) ?? defaults.frequencyPenalty,
    stopSequences: stored(keys.stopSequences) ?? defaults.stopSequences,
    reasoning: (() => {
      const storedValue = settingsMap.get(keys.reasoning)?.trim()
      return isReasoningChoice(storedValue) ? storedValue : defaults.reasoning
    })(),
  }
}

/**
 * Validates one flow's params. Returns the offending param name, or null
 * when the flow is valid. The writing agent skips the sampling params and
 * stop sequences, exactly like the Settings card.
 */
export function validateModelParamsForFlow(
  flow: ModelParamFlow,
  params: EditableModelParams
): string | null {
  const agent = flow === 'writingAgent'
  const [minTokens, maxTokens] = maxTokensRange(flow)
  const checks: Array<[string, string, (value: string) => boolean]> = [
    ['model', params.model, (value) => flow === 'schema' || value.trim().length > 0],
    ['temperature', params.temperature, (value) => validNumberText(value, 0, 2) !== null],
    [
      'maxTokens',
      params.maxTokens,
      (value) => validIntegerText(value, minTokens, maxTokens) !== null,
    ],
  ]
  if (!agent) {
    checks.push(
      ['topP', params.topP, (value) => validNumberText(value, 0, 1) !== null],
      ['topK', params.topK, (value) => validIntegerText(value, 0, 1000) !== null],
      [
        'presencePenalty',
        params.presencePenalty,
        (value) => validNumberText(value, -2, 2) !== null,
      ],
      [
        'frequencyPenalty',
        params.frequencyPenalty,
        (value) => validNumberText(value, -2, 2) !== null,
      ]
    )
  }
  const invalid = checks.find(([, value, isValid]) => !isValid(value))
  if (invalid) return invalid[0]
  const stopSequenceCount = params.stopSequences
    .split('\n')
    .map((value) => value.trim())
    .filter(Boolean).length
  if (!agent && stopSequenceCount > 4) return 'stopSequences'
  return null
}
