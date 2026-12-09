import { SETTINGS_KEYS } from './settings'

/**
 * Central registry of every generative model field (odd/tasks/engine-model-pickers S1).
 * Each field declares which endpoint actually serves it — its *route* — plus
 * which stored keys hold its per-provider configuration (S3):
 * - the OpenRouter slot keeps the existing key, unchanged;
 * - the custom-server slot lives in `<key>_custom_server`, one set whatever
 *   the URL is (the per-schema value goes in
 *   `extraction_schema_model_custom_server:<schema id>`);
 * - fields that never route to custom declare `customKey: null`.
 */

export type ModelRoute = 'local' | 'openrouter' | 'custom'
export type EngineVariant = 'pro' | 'lite'
export type LlmModeSetting = 'local' | 'openrouter' | 'auto'

export interface EngineState {
  variant: EngineVariant
  llmMode: LlmModeSetting
  customUrl: string
}

export type ModelFieldId =
  | 'general'
  | 'ocrCorrection'
  | 'summary'
  | 'ner'
  | 'triplets'
  | 'writingAgent'
  | 'rag'
  | 'help'
  | 'schema'
  | 'research'

export type LocalModelSlot = 'generation' | 'ocrCorrection'

export interface ModelFieldDef {
  id: ModelFieldId
  /** Existing key holding the OpenRouter-slot value; null when the field keeps
   * it elsewhere (the schema stores it in its own column). */
  openrouterKey: string | null
  /** Custom-server slot key; null for fields that never route to custom. */
  customKey: string | null
  /** Which local model id a `local` route shows; null when never local. */
  localSlot: LocalModelSlot | null
}

export const MODEL_FIELDS: Record<ModelFieldId, ModelFieldDef> = {
  general: {
    id: 'general',
    openrouterKey: SETTINGS_KEYS.OPENROUTER_MODEL,
    customKey: SETTINGS_KEYS.OPENROUTER_MODEL_CUSTOM_SERVER,
    localSlot: 'generation',
  },
  ocrCorrection: {
    id: 'ocrCorrection',
    openrouterKey: SETTINGS_KEYS.LLM_OCR_CORRECTION_MODEL,
    customKey: SETTINGS_KEYS.LLM_OCR_CORRECTION_MODEL_CUSTOM_SERVER,
    localSlot: 'ocrCorrection',
  },
  summary: {
    id: 'summary',
    openrouterKey: SETTINGS_KEYS.LLM_SUMMARY_MODEL,
    customKey: SETTINGS_KEYS.LLM_SUMMARY_MODEL_CUSTOM_SERVER,
    localSlot: 'generation',
  },
  ner: {
    id: 'ner',
    openrouterKey: SETTINGS_KEYS.LLM_NER_MODEL,
    customKey: SETTINGS_KEYS.LLM_NER_MODEL_CUSTOM_SERVER,
    localSlot: 'generation',
  },
  triplets: {
    id: 'triplets',
    openrouterKey: SETTINGS_KEYS.LLM_TRIPLETS_MODEL,
    customKey: SETTINGS_KEYS.LLM_TRIPLETS_MODEL_CUSTOM_SERVER,
    localSlot: 'generation',
  },
  writingAgent: {
    id: 'writingAgent',
    openrouterKey: SETTINGS_KEYS.LLM_WRITING_AGENT_MODEL,
    customKey: null,
    localSlot: null,
  },
  rag: {
    id: 'rag',
    openrouterKey: SETTINGS_KEYS.RAG_MODEL,
    customKey: null,
    localSlot: 'generation',
  },
  help: {
    id: 'help',
    openrouterKey: SETTINGS_KEYS.HELP_MODEL,
    customKey: null,
    localSlot: 'generation',
  },
  schema: {
    id: 'schema',
    openrouterKey: null,
    customKey: null,
    localSlot: 'generation',
  },
  research: {
    id: 'research',
    openrouterKey: null,
    customKey: null,
    localSlot: null,
  },
}

/** Custom-server slot for one extraction schema (S3). */
export function customKeyForSchema(schemaId: string): string {
  return `extraction_schema_model_custom_server:${schemaId}`
}

/**
 * Deterministic route for a field (S1):
 * - generation flows (general, OCR correction, Summary, NER, Triplets,
 *   extraction schemas): `local` → `local`; `openrouter`/`auto` → `custom`
 *   when a custom URL is set, otherwise `openrouter`. Lite always takes the
 *   remote branch.
 * - RAG chat and Help: `local` → `local`, else `openrouter` (the backend
 *   never sends them to the custom server).
 * - Writing and research agents: always `openrouter`.
 */
export function routeFor(field: ModelFieldId, engine: EngineState): ModelRoute {
  if (field === 'writingAgent' || field === 'research') return 'openrouter'
  const mode: LlmModeSetting =
    engine.variant === 'lite' && engine.llmMode === 'local' ? 'openrouter' : engine.llmMode
  if (field === 'rag' || field === 'help') return mode === 'local' ? 'local' : 'openrouter'
  if (mode === 'local') return 'local'
  return engine.customUrl.trim() ? 'custom' : 'openrouter'
}

/** S6: what an empty OpenRouter dropdown offers first, when present. */
export const OPENROUTER_SUGGESTIONS: readonly string[] = [
  'openai/gpt-6-luna',
  'anthropic/claude-haiku-5.5',
  'google/gemini-2.5-flash-lite',
  'z-ai/glm-5.3-flash',
  'minimax/minimax-m3.1-flash',
]
