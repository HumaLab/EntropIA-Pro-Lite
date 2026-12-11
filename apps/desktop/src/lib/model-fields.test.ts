import { describe, expect, it } from 'vitest'
import {
  FLOW_IDS,
  MODEL_FIELDS,
  OPENROUTER_SUGGESTIONS,
  customKeyForSchema,
  parseFlowProvider,
  providerKeyFor,
  routeFor,
  type EngineState,
  type ModelFieldId,
} from './model-fields'
import { SETTINGS_KEYS } from './settings'

const PRO_OPENROUTER: EngineState = { variant: 'pro', llmMode: 'openrouter', customUrl: '' }
const PRO_AUTO: EngineState = { variant: 'pro', llmMode: 'auto', customUrl: '' }
const PRO_LOCAL: EngineState = { variant: 'pro', llmMode: 'local', customUrl: '' }
const PRO_CUSTOM: EngineState = {
  variant: 'pro',
  llmMode: 'openrouter',
  customUrl: 'http://127.0.0.1:11434',
}
const PRO_AUTO_CUSTOM: EngineState = {
  variant: 'pro',
  llmMode: 'auto',
  customUrl: 'http://127.0.0.1:11434  ',
}
const LITE: EngineState = { variant: 'lite', llmMode: 'openrouter', customUrl: '' }
const LITE_CUSTOM: EngineState = {
  variant: 'lite',
  llmMode: 'openrouter',
  customUrl: 'http://127.0.0.1:11434',
}

const GENERATION: ModelFieldId[] = [
  'general',
  'ocrCorrection',
  'summary',
  'ner',
  'triplets',
  'schema',
]

describe('model-fields registry (S1, S3, S7)', () => {
  it('declares every S7 generative field with its OpenRouter and custom-server keys', () => {
    expect(MODEL_FIELDS.general.openrouterKey).toBe(SETTINGS_KEYS.OPENROUTER_MODEL)
    expect(MODEL_FIELDS.general.customKey).toBe('openrouter_model_custom_server')
    expect(MODEL_FIELDS.ocrCorrection.openrouterKey).toBe(SETTINGS_KEYS.LLM_OCR_CORRECTION_MODEL)
    expect(MODEL_FIELDS.ocrCorrection.customKey).toBe('llm_ocr_correction_model_custom_server')
    expect(MODEL_FIELDS.summary.openrouterKey).toBe(SETTINGS_KEYS.LLM_SUMMARY_MODEL)
    expect(MODEL_FIELDS.summary.customKey).toBe('llm_summary_model_custom_server')
    expect(MODEL_FIELDS.ner.openrouterKey).toBe(SETTINGS_KEYS.LLM_NER_MODEL)
    expect(MODEL_FIELDS.ner.customKey).toBe('openrouter_ner_model_custom_server')
    expect(MODEL_FIELDS.triplets.openrouterKey).toBe(SETTINGS_KEYS.LLM_TRIPLETS_MODEL)
    expect(MODEL_FIELDS.triplets.customKey).toBe('llm_triplets_model_custom_server')
    expect(MODEL_FIELDS.writingAgent.openrouterKey).toBe(SETTINGS_KEYS.LLM_WRITING_AGENT_MODEL)
    // ENT-004b: rag, help, research and the writing agent may now use the
    // custom server, so they own a custom slot (research shares the RAG one).
    expect(MODEL_FIELDS.writingAgent.customKey).toBe(
      SETTINGS_KEYS.LLM_WRITING_AGENT_MODEL_CUSTOM_SERVER
    )
    expect(MODEL_FIELDS.rag.openrouterKey).toBe(SETTINGS_KEYS.RAG_MODEL)
    expect(MODEL_FIELDS.rag.customKey).toBe(SETTINGS_KEYS.RAG_MODEL_CUSTOM_SERVER)
    expect(MODEL_FIELDS.help.openrouterKey).toBe(SETTINGS_KEYS.HELP_MODEL)
    expect(MODEL_FIELDS.help.customKey).toBe(SETTINGS_KEYS.HELP_MODEL_CUSTOM_SERVER)
    // The schema keeps the OpenRouter id in its own column, never in app_settings.
    expect(MODEL_FIELDS.schema.openrouterKey).toBeNull()
    expect(MODEL_FIELDS.research.openrouterKey).toBeNull()
    // Research shares the RAG custom slot (its backend chain reads it too).
    expect(MODEL_FIELDS.research.customKey).toBe(SETTINGS_KEYS.RAG_MODEL_CUSTOM_SERVER)
  })

  it('routes only OCR correction to its own local id (S2)', () => {
    expect(MODEL_FIELDS.ocrCorrection.localSlot).toBe('ocrCorrection')
    for (const field of Object.keys(MODEL_FIELDS) as ModelFieldId[]) {
      if (field === 'ocrCorrection') continue
      if (field === 'writingAgent' || field === 'research') {
        expect(MODEL_FIELDS[field].localSlot).toBeNull()
        continue
      }
      expect(MODEL_FIELDS[field].localSlot).toBe('generation')
    }
  })

  it.each(GENERATION)('routes generation field %s: local stays local (Pro)', (field) => {
    expect(routeFor(field, PRO_LOCAL)).toBe('local')
  })

  it.each(GENERATION)('routes generation field %s to openrouter without a custom URL', (field) => {
    expect(routeFor(field, PRO_OPENROUTER)).toBe('openrouter')
    expect(routeFor(field, PRO_AUTO)).toBe('openrouter')
  })

  it.each(GENERATION)('routes generation field %s to custom when a URL is set', (field) => {
    expect(routeFor(field, PRO_CUSTOM)).toBe('custom')
    // A padded URL still counts as set.
    expect(routeFor(field, PRO_AUTO_CUSTOM)).toBe('custom')
  })

  it.each(GENERATION)('Lite always takes the remote branch for %s', (field) => {
    expect(routeFor(field, LITE)).toBe('openrouter')
    expect(routeFor(field, LITE_CUSTOM)).toBe('custom')
    expect(routeFor(field, { variant: 'lite', llmMode: 'local', customUrl: '' })).toBe('openrouter')
  })

  it('routes RAG and Help to local only under the local engine, never to custom', () => {
    for (const field of ['rag', 'help'] as const) {
      expect(routeFor(field, PRO_LOCAL)).toBe('local')
      expect(routeFor(field, PRO_OPENROUTER)).toBe('openrouter')
      expect(routeFor(field, PRO_AUTO)).toBe('openrouter')
      expect(routeFor(field, PRO_CUSTOM)).toBe('openrouter')
      expect(routeFor(field, PRO_AUTO_CUSTOM)).toBe('openrouter')
      expect(routeFor(field, LITE_CUSTOM)).toBe('openrouter')
    }
  })

  it('pins the writing and research agents to OpenRouter on every engine', () => {
    for (const field of ['writingAgent', 'research'] as const) {
      expect(routeFor(field, PRO_LOCAL)).toBe('openrouter')
      expect(routeFor(field, PRO_OPENROUTER)).toBe('openrouter')
      expect(routeFor(field, PRO_CUSTOM)).toBe('openrouter')
      expect(routeFor(field, LITE)).toBe('openrouter')
    }
  })

  it('builds the per-schema custom-server key (S3)', () => {
    expect(customKeyForSchema('abc')).toBe('extraction_schema_model_custom_server:abc')
  })

  it('lists the S6 OpenRouter suggestions in order', () => {
    expect(OPENROUTER_SUGGESTIONS).toEqual([
      'openai/gpt-6-luna',
      'anthropic/claude-haiku-5.5',
      'google/gemini-2.5-flash-lite',
      'z-ai/glm-5.3-flash',
      'minimax/minimax-m3.1-flash',
    ])
  })
})

describe('model-fields provider coexistence (ENT-004b)', () => {
  it('names every generative flow with its provider key', () => {
    expect(FLOW_IDS).toHaveLength(10)
    for (const flow of FLOW_IDS) {
      expect(providerKeyFor(flow)).toBe(`${flow}_provider`)
    }
  })

  it('parses stored provider pins, rejecting unknown values', () => {
    expect(parseFlowProvider('openrouter')).toBe('openrouter')
    expect(parseFlowProvider(' Custom ')).toBe('custom')
    expect(parseFlowProvider('LOCAL')).toBe('local')
    expect(parseFlowProvider(null)).toBeNull()
    expect(parseFlowProvider('')).toBeNull()
    expect(parseFlowProvider('ollama')).toBeNull()
  })

  it('an explicit pin beats URL presence, even for legacy-remote flows', () => {
    // A set custom URL no longer diverts a flow pinned to OpenRouter.
    expect(routeFor('summary', { ...PRO_CUSTOM, providers: { summary: 'openrouter' } })).toBe(
      'openrouter'
    )
    // rag/help/research/writingAgent may now use the custom server.
    for (const field of ['rag', 'help', 'research', 'writingAgent'] as const) {
      expect(routeFor(field, { ...PRO_OPENROUTER, providers: { [field]: 'custom' } })).toBe(
        'custom'
      )
    }
  })

  it('two flows route to different providers in the same run', () => {
    const engine: EngineState = {
      ...PRO_CUSTOM,
      providers: { summary: 'custom', ner: 'openrouter' },
    }
    expect(routeFor('summary', engine)).toBe('custom')
    expect(routeFor('ner', engine)).toBe('openrouter')
  })

  it('an unknown pin falls back to the legacy URL rule', () => {
    expect(routeFor('summary', { ...PRO_CUSTOM, providers: { summary: 'ollama' } })).toBe('custom')
    expect(routeFor('summary', { ...PRO_OPENROUTER, providers: { summary: 'ollama' } })).toBe(
      'openrouter'
    )
  })

  it('a local pin on Lite still returns local so the backend fails loudly', () => {
    expect(routeFor('summary', { ...LITE, providers: { summary: 'local' } })).toBe('local')
  })
})
