/**
 * Settings frontend client for EntropIA Pro desktop app.
 * Wraps Tauri commands for the app_settings key-value store.
 */

import { invoke } from '@tauri-apps/api/core'

export interface SettingEntry {
  key: string
  value: string
}

export interface ModelInfo {
  id: string
  name: string
  /** Published by OpenRouter; a custom server's catalog usually omits it. */
  context_length?: number
}

// ---------------------------------------------------------------------------
// Settings CRUD
// ---------------------------------------------------------------------------

export function settingsGet(key: string): Promise<string | null> {
  return invoke<string | null>('settings_get', { key })
}

export function settingsSet(key: string, value: string): Promise<void> {
  return invoke<void>('settings_set', { key, value })
}

export function settingsGetAll(): Promise<SettingEntry[]> {
  return invoke<SettingEntry[]>('settings_get_all')
}

/**
 * One IPC round trip for every setting the view needs at load (S2): the
 * backend reads them under a single connection acquisition with the same
 * redaction and secret/keyring semantics as `settingsGet`. Missing keys
 * read as `null`, exactly like `settingsGet`.
 */
export function settingsGetMany(keys: string[]): Promise<Record<string, string | null>> {
  return invoke<Record<string, string | null>>('settings_get_many', { keys })
}

export function settingsDelete(key: string): Promise<void> {
  return invoke<void>('settings_delete', { key })
}

/**
 * Whether a provider key can be used: `missing` when none is stored,
 * `disabled` when the person switched it off ("Usar esta API"; the backend
 * then reads it as absent, settings.rs `api_key_disabled`). `undefined` when
 * the read answered nothing at all, which must not pass for a missing key.
 */
export type ApiKeyState = 'usable' | 'missing' | 'disabled'

export async function apiKeyState(key: string): Promise<ApiKeyState | undefined> {
  const [stored, disabled] = await Promise.all([settingsGet(key), settingsGet(`${key}_disabled`)])
  if (stored === undefined) return undefined
  if (!stored?.trim()) return 'missing'
  return disabled === '1' ? 'disabled' : 'usable'
}

/**
 * Marker Rust puts in front of a credential error when the system has no usable
 * credential store (src-tauri/src/settings.rs, `CREDENTIAL_STORE_UNAVAILABLE`).
 */
const CREDENTIAL_STORE_UNAVAILABLE = 'credential_store_unavailable'

/**
 * The message to show when saving settings fails. A missing or empty system
 * credential store (Linux without gnome-keyring or KWallet, or with no default
 * keyring) is explained with what to do; anything else keeps its own message.
 */
export function describeSettingsError(error: unknown, translate: (key: string) => string): string {
  const message = error instanceof Error ? error.message : String(error)
  if (message.includes(CREDENTIAL_STORE_UNAVAILABLE)) {
    return translate('settings.credentialStoreUnavailable')
  }
  return `Error: ${message}`
}

// ---------------------------------------------------------------------------
// OpenRouter-specific
// ---------------------------------------------------------------------------

export function testVercelConnection(): Promise<void> {
  return invoke<void>('test_vercel_connection')
}

export function testOpenrouterConnection(apiKey: string): Promise<ModelInfo[]> {
  return invoke<ModelInfo[]>('test_openrouter_connection', { apiKey })
}

export function testAssemblyaiConnection(apiKey: string): Promise<void> {
  return invoke<void>('test_assemblyai_connection', { apiKey })
}

export function testGlmOcrConnection(apiKey: string): Promise<void> {
  return invoke<void>('test_glm_ocr_connection', { apiKey })
}

// ---------------------------------------------------------------------------
// Zotero Web API key
// ---------------------------------------------------------------------------

/** What a key may do in one library group (`all` is the default for every group). */
export type ZoteroGroupAccess = {
  id: string
  library: boolean
  write: boolean
  /** The group's name when Zotero returned it; the id is shown otherwise. */
  name?: string | null
}

export type ZoteroKeyInfo = {
  user_id: number
  username: string
  personal_library: boolean
  personal_write: boolean
  groups: ZoteroGroupAccess[]
}

export type ZoteroKeyCheck =
  ({ state: 'valid' } & ZoteroKeyInfo) | { state: 'invalid_key' } | { state: 'unreachable' }

/** Check a Zotero key against api.zotero.org. A blank key checks the stored one. */
export function verifyZoteroKey(apiKey: string): Promise<ZoteroKeyCheck> {
  return invoke<ZoteroKeyCheck>('zotero_verify_key', { apiKey })
}

// ---------------------------------------------------------------------------
// Well-known setting keys
// ---------------------------------------------------------------------------

export const SETTINGS_KEYS = {
  OPENROUTER_API_KEY: 'openrouter_api_key',
  OPENROUTER_MODEL: 'openrouter_model',
  /** Custom-server slot for the general model (S3): one set, whatever the URL. */
  OPENROUTER_MODEL_CUSTOM_SERVER: 'openrouter_model_custom_server',
  OPENAI_COMPATIBLE_BASE_URL: 'openai_compatible_base_url',
  /** Master switch of the OpenRouter provider (`"1"` on, `"0"` off).
   * Disabling keeps the key and every model row; absent or blank means on.
   * Mirrors `OPENROUTER_ENABLED_KEY` in `src-tauri/src/llm/route.rs`. */
  OPENROUTER_ENABLED: 'openrouter_enabled',
  /** Master switch of the user-pointed OpenAI-compatible server.
   * Disabling keeps the URL and every model row; absent or blank means on.
   * Mirrors `CUSTOM_ENABLED_KEY` in `src-tauri/src/llm/route.rs`. */
  OPENAI_COMPATIBLE_ENABLED: 'openai_compatible_enabled',
  OPENROUTER_EMBEDDING_MODEL: 'openrouter_embedding_model',
  LLM_MODE: 'llm_mode',
  EMBEDDING_PROVIDER: 'embedding_provider',
  LOCAL_EMBEDDING_MODEL_DIR: 'local_embedding_model_dir',
  ASSEMBLYAI_API_KEY: 'assemblyai_api_key',
  ASSEMBLYAI_SPEAKER_LABELS: 'assemblyai_role_speaker_identification',
  STT_MODE: 'stt_mode',
  STT_LIVE_DICTATION: 'stt_live_dictation',
  STT_LIVE_DICTATION_LOCAL: 'stt_live_dictation_local',
  STT_LOCAL_ENGINE: 'stt_local_engine',
  STT_LOCAL_DIARIZE: 'stt_local_diarize',
  GLM_OCR_API_KEY: 'glm_ocr_api_key',
  ZOTERO_API_KEY: 'zotero_api_key',
  HLAB_PUBLISH_KEY: 'hlab_publish_key',
  /** Vercel AI Gateway key, the fallback when OpenRouter fails (T-45). */
  VERCEL_AI_GATEWAY_API_KEY: 'vercel_ai_gateway_api_key',
  OCRH_MODE: 'ocrh_mode',
  OCRH_LOCAL_ENGINE: 'ocrh_local_engine',
  /**
   * The engine OCRL runs in Pro (`v5_latin`, the default, or `tiny`);
   * mirrors `OCRL_SETTING_ENGINE` in `ocr/shared_engine.rs`. The older
   * `ocrl_profile` is not read: it was stored on every save, so it does not
   * tell a choice from a default.
   */
  OCRL_ENGINE: 'ocrl_engine',
  /**
   * The engine the library reads its scanned pages with in Lite; mirrors
   * `LIBRARY_OCR_SETTING_ENGINE` in `bibliography/ocr_engine.rs`. Pro ignores
   * it: its library follows `OCRL_ENGINE`.
   */
  LIBRARY_OCR_ENGINE: 'library_ocr_engine',
  /**
   * Minimum score of a PP-DocLayoutV3 box, shared by local OCRH and OCRL with
   * PP-OCRv5 Latin; mirrors `LAYOUT_THRESHOLD_SETTING` in `ocr/paddle_vl.rs`.
   */
  OCR_LAYOUT_THRESHOLD: 'ocr_layout_threshold',
  LANGUAGE: 'language',
  UI_ZOOM_FACTOR: 'ui_zoom_factor',
  // How wide each side panel of the writing workspace is (§18). Persisted so a
  // width someone chose is not a width they choose again every session.
  WRITING_OUTLINE_WIDTH: 'writing_outline_width',
  WRITING_RESEARCH_WIDTH: 'writing_research_width',
  // How a manuscript is exported (§17.2), chosen once in the Export tab and
  // applied to every download, whatever the format.
  WRITING_EXPORT_CITATIONS: 'writing_export_citations',
  WRITING_EXPORT_BIBLIOGRAPHY: 'writing_export_bibliography',
  // Whether searches also try close variants of the words ('off' disables it).
  // Read by the Rust side too (rag lexical retrieval) — keep the two in step.
  SEARCH_FUZZY: 'search_fuzzy',
  // --- Pro local-model wiring (preserved) ---
  DEPS_VENV_PYTHON_PATH: 'deps_venv_python_path',
  PYTHON_RUNTIME_SELECTION: 'python.runtime_selection',
  LOCAL_MODEL_FILENAME: 'local_model_filename',
  LOCAL_MODEL_SOURCE_URL: 'local_model_source_url',
  // --- Shared structure from Lite ---
  RAG_ACTIVE_CONVERSATION: 'rag_active_conversation',
  OCR_CORRECTION_PROMPT: 'prompt_ocr_correction',
  SUMMARY_PROMPT: 'prompt_summary',
  NER_PROMPT: 'prompt_ner',
  TRIPLETS_PROMPT: 'prompt_triplets',
  SCHEMA_PROMPT: 'prompt_schema',
  /** Writing-agent rules. Mirrors `RULES_KEY` in `writing/agent_prompt.rs`. */
  PROMPT_WRITING_AGENT_RULES: 'prompt_writing_agent_rules',
  /** Writing-agent action instructions. Mirrors `action_prompt_key` in Rust. */
  PROMPT_WRITING_AGENT_FIX_SPELLING: 'prompt_writing_agent_fix_spelling',
  PROMPT_WRITING_AGENT_REVIEW_WORDING: 'prompt_writing_agent_review_wording',
  PROMPT_WRITING_AGENT_IMPROVE_CLARITY: 'prompt_writing_agent_improve_clarity',
  PROMPT_WRITING_AGENT_IMPROVE_ARGUMENT: 'prompt_writing_agent_improve_argument',
  PROMPT_WRITING_AGENT_SHORTEN: 'prompt_writing_agent_shorten',
  PROMPT_WRITING_AGENT_EXPAND: 'prompt_writing_agent_expand',
  PROMPT_WRITING_AGENT_SUMMARISE: 'prompt_writing_agent_summarise',
  PROMPT_WRITING_AGENT_REPHRASE: 'prompt_writing_agent_rephrase',
  PROMPT_WRITING_AGENT_DETECT_REPETITION: 'prompt_writing_agent_detect_repetition',
  PROMPT_WRITING_AGENT_DETECT_CONTRADICTION: 'prompt_writing_agent_detect_contradiction',
  PROMPT_WRITING_AGENT_RECALL_NOTES: 'prompt_writing_agent_recall_notes',
  PROMPT_WRITING_AGENT_FIND_EVIDENCE: 'prompt_writing_agent_find_evidence',
  PROMPT_WRITING_AGENT_FIND_COUNTER_EVIDENCE: 'prompt_writing_agent_find_counter_evidence',
  PROMPT_WRITING_AGENT_FIND_COUNTEREXAMPLES: 'prompt_writing_agent_find_counterexamples',
  LLM_TEMPERATURE: 'llm_temperature',
  LLM_MAX_TOKENS: 'llm_max_tokens',
  LLM_TOP_P: 'llm_top_p',
  LLM_TOP_K: 'llm_top_k',
  LLM_PRESENCE_PENALTY: 'llm_presence_penalty',
  LLM_FREQUENCY_PENALTY: 'llm_frequency_penalty',
  LLM_STOP_SEQUENCES: 'llm_stop_sequences',
  LLM_OCR_CORRECTION_MODEL: 'llm_ocr_correction_model',
  LLM_OCR_CORRECTION_MODEL_CUSTOM_SERVER: 'llm_ocr_correction_model_custom_server',
  LLM_OCR_CORRECTION_TEMPERATURE: 'llm_ocr_correction_temperature',
  LLM_OCR_CORRECTION_MAX_TOKENS: 'llm_ocr_correction_max_tokens',
  LLM_OCR_CORRECTION_TOP_P: 'llm_ocr_correction_top_p',
  LLM_OCR_CORRECTION_TOP_K: 'llm_ocr_correction_top_k',
  LLM_OCR_CORRECTION_PRESENCE_PENALTY: 'llm_ocr_correction_presence_penalty',
  LLM_OCR_CORRECTION_FREQUENCY_PENALTY: 'llm_ocr_correction_frequency_penalty',
  LLM_OCR_CORRECTION_STOP_SEQUENCES: 'llm_ocr_correction_stop_sequences',
  LLM_OCR_CORRECTION_REASONING: 'llm_ocr_correction_reasoning',
  LLM_SUMMARY_MODEL: 'llm_summary_model',
  LLM_SUMMARY_MODEL_CUSTOM_SERVER: 'llm_summary_model_custom_server',
  LLM_SUMMARY_TEMPERATURE: 'llm_summary_temperature',
  LLM_SUMMARY_MAX_TOKENS: 'llm_summary_max_tokens',
  LLM_SUMMARY_TOP_P: 'llm_summary_top_p',
  LLM_SUMMARY_TOP_K: 'llm_summary_top_k',
  LLM_SUMMARY_PRESENCE_PENALTY: 'llm_summary_presence_penalty',
  LLM_SUMMARY_FREQUENCY_PENALTY: 'llm_summary_frequency_penalty',
  LLM_SUMMARY_STOP_SEQUENCES: 'llm_summary_stop_sequences',
  LLM_SUMMARY_REASONING: 'llm_summary_reasoning',
  LLM_NER_MODEL: 'openrouter_ner_model',
  LLM_NER_MODEL_CUSTOM_SERVER: 'openrouter_ner_model_custom_server',
  LLM_NER_TEMPERATURE: 'llm_ner_temperature',
  LLM_NER_MAX_TOKENS: 'llm_ner_max_tokens',
  LLM_NER_TOP_P: 'llm_ner_top_p',
  LLM_NER_TOP_K: 'llm_ner_top_k',
  LLM_NER_PRESENCE_PENALTY: 'llm_ner_presence_penalty',
  LLM_NER_FREQUENCY_PENALTY: 'llm_ner_frequency_penalty',
  LLM_NER_STOP_SEQUENCES: 'llm_ner_stop_sequences',
  LLM_NER_REASONING: 'llm_ner_reasoning',
  LLM_TRIPLETS_MODEL: 'llm_triplets_model',
  LLM_TRIPLETS_MODEL_CUSTOM_SERVER: 'llm_triplets_model_custom_server',
  LLM_TRIPLETS_TEMPERATURE: 'llm_triplets_temperature',
  LLM_TRIPLETS_MAX_TOKENS: 'llm_triplets_max_tokens',
  LLM_TRIPLETS_TOP_P: 'llm_triplets_top_p',
  LLM_TRIPLETS_TOP_K: 'llm_triplets_top_k',
  LLM_TRIPLETS_PRESENCE_PENALTY: 'llm_triplets_presence_penalty',
  LLM_TRIPLETS_FREQUENCY_PENALTY: 'llm_triplets_frequency_penalty',
  LLM_TRIPLETS_STOP_SEQUENCES: 'llm_triplets_stop_sequences',
  LLM_TRIPLETS_REASONING: 'llm_triplets_reasoning',
  LLM_SCHEMA_MODEL: 'llm_schema_model',
  LLM_SCHEMA_MODEL_CUSTOM_SERVER: 'llm_schema_model_custom_server',
  LLM_SCHEMA_TEMPERATURE: 'llm_schema_temperature',
  LLM_SCHEMA_MAX_TOKENS: 'llm_schema_max_tokens',
  LLM_SCHEMA_TOP_P: 'llm_schema_top_p',
  LLM_SCHEMA_TOP_K: 'llm_schema_top_k',
  LLM_SCHEMA_PRESENCE_PENALTY: 'llm_schema_presence_penalty',
  LLM_SCHEMA_FREQUENCY_PENALTY: 'llm_schema_frequency_penalty',
  LLM_SCHEMA_STOP_SEQUENCES: 'llm_schema_stop_sequences',
  LLM_SCHEMA_REASONING: 'llm_schema_reasoning',
  /** Writing agent (Escritura › Agente). Mirrors `writing/agent_prompt.rs`. */
  LLM_WRITING_AGENT_MODEL: 'llm_writing_agent_model',
  /** Custom-server slot of the writing agent (ENT-004b). Mirrors
   * `WRITING_AGENT_MODEL_CUSTOM_SERVER_KEY` in `src-tauri/src/llm/route.rs`. */
  LLM_WRITING_AGENT_MODEL_CUSTOM_SERVER: 'llm_writing_agent_model_custom_server',
  LLM_WRITING_AGENT_TEMPERATURE: 'llm_writing_agent_temperature',
  LLM_WRITING_AGENT_MAX_TOKENS: 'llm_writing_agent_max_tokens',
  LLM_WRITING_AGENT_REASONING: 'llm_writing_agent_reasoning',
  /**
   * Modelo del chat RAG. Vacío o ausente = hereda `openrouter_model` (el
   * modelo general de Configuración); el backend resuelve esa herencia.
   */
  RAG_MODEL: 'rag_model',
  /** Custom-server slot shared by the RAG chat and the research agent
   * (ENT-004b; research inherits the RAG chain on both sides). Mirrors
   * `RAG_MODEL_CUSTOM_SERVER_KEY` in `src-tauri/src/llm/route.rs`. */
  RAG_MODEL_CUSTOM_SERVER: 'rag_model_custom_server',
  RAG_TOP_K: 'rag_top_k',
  RAG_MIN_SIMILARITY: 'rag_min_similarity',
  RAG_CANDIDATES_PER_LEG: 'rag_candidates_per_leg',
  RAG_FUSION_CANDIDATE_LIMIT: 'rag_fusion_candidate_limit',
  RAG_RERANK_DEPTH: 'rag_rerank_depth',
  RAG_RRF_K: 'rag_rrf_k',
  RAG_SNIPPET_MAX_CHARS: 'rag_snippet_max_chars',
  RAG_PASSAGE_MAX_CHARS: 'rag_passage_max_chars',
  RAG_CONTEXT_MAX_CHARS: 'rag_context_max_chars',
  RAG_HISTORY_TURNS: 'rag_history_turns',
  RAG_HISTORY_TURN_MAX_CHARS: 'rag_history_turn_max_chars',
  RAG_TEMPERATURE: 'rag_temperature',
  RAG_MAX_TOKENS: 'rag_max_tokens',
  RAG_REASONING: 'rag_reasoning',
  /**
   * Modelo del reranker Lite (rerank vía OpenRouter). Vacío o ausente = usa
   * el default del backend (`cohere/rerank-4-fast`). No aplica a Pro: el
   * build local siempre rerankea con el cross-encoder ONNX del equipo.
   */
  RAG_RERANKER_MODEL: 'rag_reranker_model',
  /**
   * Parámetros del Agente de Investigación, como JSON de `ParametrosAgente`
   * (`src-tauri/src/research.rs` los manda en el `create`). Clave ausente =
   * defaults del motor. Ver `docs/parametros-agente.md` en el motor.
   */
  RESEARCH_AGENT_PARAMETERS: 'research_agent_parameters',
  /**
   * Ajustes de la ayuda en la app (S14, D10). `help_model` vacío o ausente =
   * hereda `openrouter_model` (el modelo general); el backend resuelve esa
   * herencia y aplica clamps y defaults.
   */
  HELP_MODEL: 'help_model',
  /** Custom-server slot of the help assistant (ENT-004b). Mirrors
   * `HELP_MODEL_CUSTOM_SERVER_KEY` in `src-tauri/src/llm/route.rs`. */
  HELP_MODEL_CUSTOM_SERVER: 'help_model_custom_server',
  HELP_CONTEXT_CHARS: 'help_context_chars',
  HELP_MAX_TOKENS: 'help_max_tokens',
  HELP_TEMPERATURE: 'help_temperature',
  HELP_HISTORY_TURNS: 'help_history_turns',
  HELP_MAX_ROUNDS: 'help_max_rounds',
  /** `help_local_answers`: 'false' apaga las respuestas locales (S10). */
  HELP_LOCAL_ANSWERS: 'help_local_answers',
} as const

export type LlmMode = 'local' | 'openrouter' | 'auto'
export type EmbeddingProvider = 'api' | 'local'
export type SttMode = 'local' | 'assemblyai' | 'auto'
export type OcrhMode = 'local' | 'glm_ocr' | 'auto'
/** Which local backend transcribes when `stt_mode` is `local`. */
export type SttLocalEngine = 'parakeet' | 'whisper'
/** Which local backend OCRH uses when `ocrh_mode` is `local`. */
export type OcrhLocalEngine = 'auto' | 'glm_ocr' | 'paddle_vl'
/**
 * The engines OCRL can run; mirrors `OcrlEngine` in `ocr/shared_engine.rs`.
 * `tiny` is the one Lite and Pro share (PP-DocLayoutV4 + PP-OCRv6 Tiny);
 * `v5_latin` ships with Pro (PP-DocLayoutV3 + PP-OCRv5 Latin).
 */
export type OcrlEngine = 'tiny' | 'v5_latin'
/** What Lite's library reads scanned pages with: the paid GLM-OCR, or OCRL. */
export type LibraryOcrEngine = 'ocrh' | 'ocrl'

export const DEFAULT_OPENROUTER_MODEL = 'openai/gpt-6-luna'
/** OCR correction runs on its own install default; every other flow uses
 *  `DEFAULT_OPENROUTER_MODEL`. Mirrors `generation.rs`. */
export const DEFAULT_OPENROUTER_OCR_CORRECTION_MODEL = 'google/gemini-2.5-flash-lite'
export const DEFAULT_OPENROUTER_NER_MODEL = DEFAULT_OPENROUTER_MODEL
/** Mirrors `DEFAULT_MODEL` in `src-tauri/src/writing/agent_prompt.rs`. */
export const DEFAULT_WRITING_AGENT_MODEL = 'anthropic/claude-sonnet-5.5'
export const DEFAULT_OPENROUTER_EMBEDDING_MODEL = 'baai/bge-m3'
/** Mirrors `DEFAULT_OPENROUTER_RERANK_MODEL` in `rag/reranker.rs` (Lite-only path). */
export const DEFAULT_RAG_RERANKER_MODEL = 'cohere/rerank-4-fast'

// Default operating modes flip with the build variant. The Pro (local-ML) build
// lands on the local engines; the API-only build lands on the remote providers
// (the exact values a fresh lite install ships). Inline compare so the
// define()'d VITE_LOCAL_ML literal tree-shakes the dead arm per build.
const _pro = import.meta.env.VITE_LOCAL_ML === '1'
export const DEFAULT_LLM_MODE: LlmMode = _pro ? 'local' : 'openrouter'
export const DEFAULT_EMBEDDING_PROVIDER: EmbeddingProvider = _pro ? 'local' : 'api'
export const DEFAULT_STT_MODE: SttMode = _pro ? 'local' : 'assemblyai'
export const DEFAULT_STT_LOCAL_ENGINE: SttLocalEngine = 'parakeet'
export const DEFAULT_OCRH_MODE: OcrhMode = _pro ? 'local' : 'glm_ocr'
export const DEFAULT_OCRH_LOCAL_ENGINE: OcrhLocalEngine = 'auto'
/** Pro starts with the engine it ships; Lite only has the shared one. */
export const DEFAULT_OCRL_ENGINE: OcrlEngine = _pro ? 'v5_latin' : 'tiny'
export const DEFAULT_LIBRARY_OCR_ENGINE: LibraryOcrEngine = 'ocrh'
/** Layout box threshold: default and range, as in `scripts/layout_settings.py`. */
export const DEFAULT_LAYOUT_THRESHOLD = 0.4
export const LAYOUT_THRESHOLD_MIN = 0.1
export const LAYOUT_THRESHOLD_MAX = 0.9

/**
 * The layout threshold as saved: inside 0.1-0.9, at most two decimals; empty
 * or not a number means the default. Takes a number because `NumberField`
 * writes the input's native value when its buttons are used.
 */
export function normalizeLayoutThreshold(value: string | number | null | undefined): string {
  const text = String(value ?? '').trim()
  const parsed = text === '' ? Number.NaN : Number(text)
  if (!Number.isFinite(parsed)) return String(DEFAULT_LAYOUT_THRESHOLD)
  const clamped = Math.min(LAYOUT_THRESHOLD_MAX, Math.max(LAYOUT_THRESHOLD_MIN, parsed))
  return String(Math.round(clamped * 100) / 100)
}

/** Anything but the exact `tiny` is the variant's default, as in the backend. */
export function normalizeOcrlEngine(value: string | null | undefined): OcrlEngine {
  return value === 'tiny' ? 'tiny' : DEFAULT_OCRL_ENGINE
}

/** An absent, blank or unknown value is OCRH, as in the backend. */
export function normalizeLibraryOcrEngine(value: string | null | undefined): LibraryOcrEngine {
  return value?.trim() === 'ocrl' ? 'ocrl' : DEFAULT_LIBRARY_OCR_ENGINE
}

/**
 * The engine OCRL runs right now, read again on every call so a change in
 * Settings applies at once. Lite only has the shared one. Never throws: a
 * setting that cannot be read is the variant's default.
 */
export async function chosenOcrlEngine(): Promise<OcrlEngine> {
  if (!_pro) return DEFAULT_OCRL_ENGINE
  try {
    return normalizeOcrlEngine(await settingsGet(SETTINGS_KEYS.OCRL_ENGINE))
  } catch {
    return DEFAULT_OCRL_ENGINE
  }
}

export const DEFAULT_PROMPTS = {
  ocrCorrectionPrompt: `Sos un especialista en transcripción de documentos históricos. El siguiente texto fue extraído por OCR de un documento impreso y contiene errores.

Tu tarea:
1. Corregí errores de OCR únicamente dentro del contenido textual visible: sustituciones de caracteres, espacios faltantes, palabras mal leídas y letras incorrectas.
2. Preservá el idioma, estilo y terminología histórica originales. No modernices ni interpretes.
3. Si una palabra o fragmento es dudoso, conservá la versión más probable según el contexto, pero no inventes contenido ausente.
4. No resumas ni reescribas. Mantené el contenido y el nivel de detalle, pero restablecé el orden natural de lectura y unificá los cortes de línea causados por columnas para que no queden oraciones ni párrafos cortados.
5. Si una palabra quedó cortada por un guion de fin de línea, reconstruila únicamente cuando el guion sea un corte de layout y no parte del contenido.

Devolvé únicamente el contenido corregido y detenete exactamente donde termina el texto dado: no continúes la redacción ni agregues cierre.
No agregues explicaciones, títulos, comillas, bloques de código ni JSON.
No repitas la consigna.

REGLAS DE FORMATO OCR (OBLIGATORIAS):
Estas reglas tienen prioridad sobre cualquier instrucción contradictoria previa del prompt personalizado.
- No elimines, agregues, reordenes ni modifiques etiquetas HTML.
- Conservá todos los atributos HTML, etiquetas de apertura y cierre, y su anidamiento.
- Conservá todo el etiquetado Markdown: encabezados, negritas, cursivas, listas, enlaces, tablas, bloques de código y referencias de imágenes.
- No conviertas HTML a Markdown ni Markdown a HTML.
- No elimines ni modifiques referencias \`page/bbox\` ni otros destinos de imágenes.
- La única excepción son los saltos de línea claramente producidos por el formato de columnas: uní líneas o bloques que corten una oración según la continuidad gramatical y el contexto, aunque no sean líneas cortas.
- No unas líneas si eso altera una estructura Markdown o HTML, un encabezado, una lista, una tabla, un bloque de código, un enlace, una imagen o un límite real de párrafo.
- No uses la longitud de una línea como único criterio: evaluá también la continuidad gramatical y el contexto.
- No alteres delimitadores o símbolos de HTML o Markdown aunque estén cerca de un error OCR. La única excepción adicional es restituir delimitadores de énfasis Markdown cuando la imagen muestre claramente negrita o cursiva; no modifiques ningún otro delimitador.

La salida debe conservar el HTML, el Markdown, las referencias \`page/bbox\` y los saltos de línea que no sean artefactos del layout de columnas.

REGLAS DE RECONSTRUCCIÓN VISUAL OCRC (OBLIGATORIAS):
También tienen prioridad sobre cualquier instrucción contradictoria previa del prompt personalizado.
- Recorré la página completa en su orden natural de lectura y respetá la secuencia entre columnas, bloques, encabezados y párrafos.
- La separación en párrafos del OCR es provisional: uní bloques separados por líneas en blanco cuando la continuidad gramatical muestre que forman el mismo párrafo o la imagen adjunta lo confirme, aunque no sean líneas cortas. Conservá la separación únicamente cuando el OCR o la imagen muestren un límite real.
- Reconstruí todas las palabras, oraciones y párrafos cortados por columnas usando la imagen adjunta, cuando esté disponible, y la continuidad gramatical; no dejes fragmentos breves aislados si continúan en otro bloque.
- Verificá antes de responder que estén representados el primer y el último texto legible, todos los encabezados y cada sección de la página.
- Restituí negritas o cursivas en Markdown únicamente cuando una imagen adjunta muestre ese énfasis con claridad; sin imagen, conservá intacto todo el etiquetado existente.
- No inventes texto ilegible ni completes contenido que no pueda sostenerse con la imagen disponible o el contexto.

Texto OCR:
{text}`,
  summaryPrompt: `Resumí este texto de documento histórico en uno o dos párrafos concisos. El resumen debe:
- Decir solo lo que está escrito en el texto: no agregues causas, objetivos, alcances, contexto ni interpretaciones que el texto no diga
- Tener una extensión proporcional al texto: siempre más corto que el original, una o dos oraciones si el texto es breve, y 15 líneas como máximo si es largo
- Preservar nombres propios, fechas, lugares y eventos clave
- Estar escrito en el mismo idioma que el texto original (por defecto, español)
- SIEMPRE terminar con una oración completa que termine en punto

NO superes las 15 líneas. NO cortes a mitad de frase.

Texto:
{text}`,
  nerPrompt: `Extraé entidades nombradas del texto histórico. Devolvé SOLO JSON válido, sin markdown. Usá exclusivamente estas categorías: PER, LOC, ORG, DATE, MISC. Formato: [{"value":"...","type":"PER|LOC|ORG|DATE|MISC","confidence":0.95}]. Si no hay entidades, devolvé []. No inventes entidades ni uses categorías fuera del contrato.

Texto:
{text}`,
  schemaPrompt: 'Extraé información estructurada de un documento histórico según este esquema.',
  tripletsPrompt: `Extraé triples semánticos (sujeto-predicado-objeto) de este texto de documento histórico.

Reglas obligatorias:
- Devolvé SOLO un array JSON válido.
- Cada elemento DEBE ser un objeto con EXACTAMENTE estas claves: "subject", "predicate", "object", "evidence".
- "evidence" es la oración del texto de la que sale la relación, copiada al pie de la letra: sin corregir, traducir ni resumir. Si la oración es larga, copiá solo el fragmento continuo más breve que sostenga la relación, de hasta 200 caracteres.
- Todos los valores DEBEN ser strings JSON válidos.
- No agregues claves extra.
- No agregues texto antes ni después del array.
- Si no encontrás relaciones confiables, devolvé [].
- Preferí sujetos y objetos completos (sintagmas nominales completos), no fragmentos sueltos, pronombres ni títulos aislados si el referente explícito aparece en el texto.
- Evitá duplicados o variantes mínimas de la misma relación.

Enfocate en relaciones fácticas: quién hizo qué, quién está relacionado con quién, qué pasó dónde y cuándo. Usá los términos exactos del texto. Respondé en el mismo idioma que el texto original (por defecto, español).

Ejemplo válido:
[
  {"subject":"Juan Pérez","predicate":"firmó","object":"el acta","evidence":"Juan Pérez firmó el acta en presencia del escribano."}
]

Texto:
{text}`,
} as const

export const DEFAULT_MODEL_PARAMS = {
  model: DEFAULT_OPENROUTER_MODEL,
  temperature: '0.3',
  maxTokens: '4096',
  topP: '1',
  topK: '0',
  presencePenalty: '0',
  frequencyPenalty: '0',
  stopSequences: '',
  reasoning: 'model',
} as const

/**
 * Per-flow reasoning, mirrored from `parse_reasoning_setting` in
 * `src-tauri/src/llm/generation.rs`: `model` sends no key (the model decides),
 * the rest go out as OpenRouter's `reasoning.effort`, which Ollama reads too.
 */
export const REASONING_CHOICES = ['model', 'none', 'low', 'medium', 'high'] as const
export type ReasoningChoice = (typeof REASONING_CHOICES)[number]

export function isReasoningChoice(value: string | null | undefined): value is ReasoningChoice {
  return (REASONING_CHOICES as readonly string[]).includes(value ?? '')
}

/** What the server said about one model (`llm_model_reasoning_support`). */
export type ReasoningSupport = 'none' | 'toggle' | 'levels' | 'unknown'

export function llmModelReasoningSupport(
  model: string,
  baseUrl: string
): Promise<ReasoningSupport> {
  return invoke<ReasoningSupport>('llm_model_reasoning_support', { model, baseUrl })
}

// ---------------------------------------------------------------------------
// Model catalog + local model ids (odd/tasks/engine-model-pickers contract)
// ---------------------------------------------------------------------------

/** Which provider list `llm_model_catalog` reads. */
export type ModelCatalogSource = 'openrouter' | 'custom'

/**
 * Live model catalog: OpenRouter's public list (no key, cached server-side)
 * or the custom server's `GET <baseUrl>/v1/models`, uncached. Failures
 * surface as `catalog_unreachable:…`; anything else shaped is rejected here
 * so pickers never render a payload they cannot choose from.
 */
export async function llmModelCatalog(
  source: ModelCatalogSource,
  baseUrl: string
): Promise<ModelInfo[]> {
  const list: unknown = await invoke('llm_model_catalog', { source, baseUrl })
  if (!Array.isArray(list)) throw new Error('catalog_unreachable: unexpected response')
  return list as ModelInfo[]
}

/** The model ids the local engine actually runs (generation vs OCR). */
export interface LocalModelIds {
  generation: string
  ocrCorrection: string
}

export function llmLocalModelIds(): Promise<LocalModelIds> {
  return invoke<LocalModelIds>('llm_local_model_ids')
}

/** The research chat reasons at a medium effort unless the person chose
 * otherwise (mirrors `DEFAULT_REASONING` in `src-tauri/src/rag/params.rs`). */
export const DEFAULT_RAG_REASONING: ReasoningChoice = 'medium'

export const DEFAULT_MODEL_PARAMS_BY_FLOW = {
  ocrCorrection: {
    ...DEFAULT_MODEL_PARAMS,
    model: DEFAULT_OPENROUTER_OCR_CORRECTION_MODEL,
    maxTokens: '8192',
  },
  summary: { ...DEFAULT_MODEL_PARAMS, maxTokens: '1024' },
  // NER answers one JSON array: it turned thinking off before the setting existed.
  ner: { ...DEFAULT_MODEL_PARAMS, model: DEFAULT_OPENROUTER_NER_MODEL, reasoning: 'none' },
  triplets: { ...DEFAULT_MODEL_PARAMS },
  schema: { ...DEFAULT_MODEL_PARAMS, model: '', maxTokens: '2048' },
  // The agent crate's own defaults (`ParametrosAgente`), with Sonnet 5.5.
  writingAgent: {
    ...DEFAULT_MODEL_PARAMS,
    model: DEFAULT_WRITING_AGENT_MODEL,
    maxTokens: '16384',
    reasoning: 'medium',
  },
} as const

export const DEFAULT_RAG_PARAMS = {
  topK: '6',
  minSimilarity: '0',
  candidatesPerLeg: '24',
  fusionCandidateLimit: '40',
  rerankDepth: '16',
  rrfK: '60',
  snippetMaxChars: '1600',
  passageMaxChars: '2400',
  contextMaxChars: '10000',
  historyTurns: '6',
  historyTurnMaxChars: '500',
  temperature: '0.2',
  maxTokens: '4096',
} as const

/**
 * Defaults de la ayuda en la app (S14, D10): espejan los del backend
 * (`src-tauri/src/help/settings.rs`). `model` vacío = hereda el modelo
 * general de Configuración; `localAnswers` encendido = las preguntas
 * frecuentes se responden en este equipo, sin consultar a OpenRouter (S10).
 */
export const DEFAULT_HELP_MODEL = ''
export const DEFAULT_HELP_CONTEXT_CHARS = '24000'
export const DEFAULT_HELP_MAX_TOKENS = '1500'
export const DEFAULT_HELP_TEMPERATURE = '0.2'
export const DEFAULT_HELP_HISTORY_TURNS = '6'
/** Agent tool rounds per question (S15, D13, T24): each round is a paid
 * OpenRouter call; mirrors `HELP_MAX_ROUNDS_DEFAULT` in Rust. */
export const DEFAULT_HELP_MAX_ROUNDS = '8'
export const DEFAULT_HELP_LOCAL_ANSWERS = true

/** The summary defaults before 1.9.21, kept to recognise a stored copy of one. */
const LEGACY_SUMMARY_PROMPTS = [
  `Resumí este texto de documento histórico en uno o dos párrafos concisos, de 10 a 15 líneas en total. El resumen debe:
- Preservar nombres propios, fechas, lugares y eventos clave
- Estar escrito en el mismo idioma que el texto original (por defecto, español)
- SIEMPRE terminar con una oración completa que termine en punto

NO superes las 15 líneas. NO cortes a mitad de frase.

Texto:
{text}`,
  `Resumí este texto de documento histórico en un ÚNICO párrafo conciso. El resumen debe:
- Tener entre 10 y 15 líneas
- Preservar nombres propios, fechas, lugares y eventos clave
- Estar escrito en el mismo idioma que el texto original (por defecto, español)
- SIEMPRE terminar con una oración completa que termine en punto

NO superes las 15 líneas. NO cortes a mitad de frase.

Texto:
{text}`,
]

/** The summary prompt in force: an untouched copy of the old default is not a choice. */
export function resolveSummaryPrompt(stored: string | null | undefined): string {
  const prompt = stored?.trim()
  return !prompt || LEGACY_SUMMARY_PROMPTS.includes(prompt) ? DEFAULT_PROMPTS.summaryPrompt : prompt
}
