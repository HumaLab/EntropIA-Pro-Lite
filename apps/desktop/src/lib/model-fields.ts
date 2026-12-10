import { SETTINGS_KEYS } from './settings'

/**
 * Central registry of every generative model field (odd/tasks/engine-model-pickers S1).
 * Each field declares which endpoint actually serves it — its *route* — plus
 * which stored keys hold its per-provider configuration (S3, ENT-004b):
 * - the OpenRouter slot keeps the existing key, unchanged;
 * - the custom-server slot lives in `<key>_custom_server`, one set whatever
 *   the URL is (the per-schema value goes in
 *   `extraction_schema_model_custom_server:<schema id>`; research shares
 *   the RAG custom slot, like its backend chain);
 * - the schema keeps the OpenRouter id in its own column (`openrouterKey: null`).
 * Which provider serves the field comes from its `<flow>_provider` pin
 * (`routeFor`); the two slots are never mixed.
 */

export type ModelRoute = 'local' | 'openrouter' | 'custom'
export type EngineVariant = 'pro' | 'lite'
export type LlmModeSetting = 'local' | 'openrouter' | 'auto'

/**
 * Which provider serves a flow (ENT-004b, alternative A). The value stored
 * in `<flow>_provider` and reported by the backend resolver; it is also the
 * picker's selection together with the model id (`{ provider, modelId }`).
 * The two names match `FlowProvider::as_str` in
 * `src-tauri/src/llm/route.rs`.
 */
export type FlowProvider = 'openrouter' | 'custom' | 'local'

/** Every generative flow the resolver routes (`Flow::ALL` in `route.rs`). */
export const FLOW_IDS: readonly ModelFieldId[] = [
  'general',
  'ocrCorrection',
  'summary',
  'ner',
  'triplets',
  'schema',
  'rag',
  'help',
  'research',
  'writingAgent',
] as const

/** Settings key holding one flow's provider choice. */
export function providerKeyFor(flow: ModelFieldId): string {
  return `${flow}_provider`
}

/** Parses a stored `<flow>_provider` value. Unknown values are `null` so the
 * caller falls back to the legacy route instead of guessing. */
export function parseFlowProvider(raw: string | null | undefined): FlowProvider | null {
  switch (raw?.trim().toLowerCase()) {
    case 'openrouter':
      return 'openrouter'
    case 'custom':
      return 'custom'
    case 'local':
      return 'local'
    default:
      return null
  }
}

export interface EngineState {
  variant: EngineVariant
  llmMode: LlmModeSetting
  customUrl: string
  /** Explicit per-flow provider pins (`<flow>_provider` values). A flow
   * with a known pin routes there; without one it keeps the legacy
   * URL-presence route (custom-server URL set → the six custom-capable
   * flows go `custom`, everything else `openrouter`), mirroring the
   * backend resolver for databases the migration has not touched yet. */
  providers?: Partial<Record<ModelFieldId, string>>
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
    customKey: SETTINGS_KEYS.LLM_WRITING_AGENT_MODEL_CUSTOM_SERVER,
    localSlot: null,
  },
  rag: {
    id: 'rag',
    openrouterKey: SETTINGS_KEYS.RAG_MODEL,
    customKey: SETTINGS_KEYS.RAG_MODEL_CUSTOM_SERVER,
    localSlot: 'generation',
  },
  help: {
    id: 'help',
    openrouterKey: SETTINGS_KEYS.HELP_MODEL,
    customKey: SETTINGS_KEYS.HELP_MODEL_CUSTOM_SERVER,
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
    // Shares the RAG custom slot: the backend research chain reads
    // `rag_model` / `RAG_MODEL_CUSTOM_SERVER_KEY` too (`Flow::openrouter_keys`).
    customKey: SETTINGS_KEYS.RAG_MODEL_CUSTOM_SERVER,
    localSlot: null,
  },
}

/** Custom-server slot for one extraction schema (S3). */
export function customKeyForSchema(schemaId: string): string {
  return `extraction_schema_model_custom_server:${schemaId}`
}

/**
 * Deterministic route for a field (S1, ENT-004b): an explicit
 * `<flow>_provider` pin wins over everything, exactly like the backend
 * resolver; without one the legacy URL-presence rule applies (generation
 * flows go `custom` when a custom URL is set, RAG/Help/research/writing
 * stay `openrouter`, `local` mode stays local where the field offers it).
 * Lite always takes the remote branch in legacy mode. A `local` pin on
 * Lite still returns `local` so the backend answers its loud
 * `provider_unavailable` instead of silently billing another provider.
 */
export function routeFor(field: ModelFieldId, engine: EngineState): ModelRoute {
  const pin = parseFlowProvider(engine.providers?.[field])
  if (pin) return pin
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
