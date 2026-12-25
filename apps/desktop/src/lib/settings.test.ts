import { describe, it, expect, vi, beforeEach } from 'vitest'
import { readFileSync } from 'node:fs'
import { resolve } from 'node:path'

// Mock @tauri-apps/api/core
vi.mock('@tauri-apps/api/core', () => ({
  invoke: vi.fn(),
}))

import { invoke } from '@tauri-apps/api/core'
import { LOCAL_ML } from './capabilities'
import {
  settingsGet,
  settingsGetMany,
  settingsSet,
  settingsGetAll,
  settingsDelete,
  describeSettingsError,
  testOpenrouterConnection,
  testAssemblyaiConnection,
  verifyZoteroKey,
  testGlmOcrConnection,
  llmModelCatalog,
  llmLocalModelIds,
  SETTINGS_KEYS,
  DEFAULT_OPENROUTER_MODEL,
  DEFAULT_OPENROUTER_OCR_CORRECTION_MODEL,
  DEFAULT_OPENROUTER_NER_MODEL,
  DEFAULT_LLM_MODE,
  DEFAULT_EMBEDDING_PROVIDER,
  DEFAULT_STT_MODE,
  DEFAULT_STT_LOCAL_ENGINE,
  DEFAULT_OCRH_MODE,
  DEFAULT_PROMPTS,
  DEFAULT_MODEL_PARAMS,
  DEFAULT_MODEL_PARAMS_BY_FLOW,
  DEFAULT_RAG_PARAMS,
  DEFAULT_LAYOUT_THRESHOLD,
  DEFAULT_OCRL_ENGINE,
  normalizeLayoutThreshold,
  chosenOcrlEngine,
  normalizeOcrlEngine,
  normalizeLibraryOcrEngine,
} from './settings'

const mockInvoke = vi.mocked(invoke)

beforeEach(() => {
  vi.clearAllMocks()
})

describe('settings', () => {
  describe('OCRL engine', () => {
    // Pro starts with PP-OCRv5 Latin; Lite only has the shared engine.
    const ownDefault = LOCAL_ML ? 'v5_latin' : 'tiny'

    it.each([
      [undefined, ownDefault],
      [null, ownDefault],
      ['', ownDefault],
      ['  ', ownDefault],
      ['v6_tiny', ownDefault],
      ['TINY', ownDefault],
      [' tiny ', ownDefault],
      ['v5_latin', ownDefault],
      ['tiny', 'tiny'],
    ])('reads %j as %s', (stored, engine) => {
      expect(normalizeOcrlEngine(stored)).toBe(engine)
    })

    it.each([
      [null, 'ocrh'],
      ['  ', 'ocrh'],
      ['ocrh', 'ocrh'],
      ['OCRL', 'ocrh'],
      ['glm', 'ocrh'],
      [' ocrl\n', 'ocrl'],
    ])('reads the library engine %j as %s', (stored, engine) => {
      expect(normalizeLibraryOcrEngine(stored)).toBe(engine)
    })

    it('is the stored choice in Pro and always the shared one in Lite', async () => {
      mockInvoke.mockResolvedValue(LOCAL_ML ? 'tiny' : 'v5_latin')
      await expect(chosenOcrlEngine()).resolves.toBe('tiny')
      expect(mockInvoke.mock.calls).toEqual(
        LOCAL_ML ? [['settings_get', { key: 'ocrl_engine' }]] : []
      )
      mockInvoke.mockReset()
    })

    it('is the default of the variant with no choice, or when it cannot be read', async () => {
      expect(DEFAULT_OCRL_ENGINE).toBe(ownDefault)
      mockInvoke.mockResolvedValueOnce(null)
      await expect(chosenOcrlEngine()).resolves.toBe(ownDefault)
      mockInvoke.mockReset().mockRejectedValueOnce(new Error('locked'))
      await expect(chosenOcrlEngine()).resolves.toBe(ownDefault)
      mockInvoke.mockReset()
    })
  })

  describe('settingsGet', () => {
    it('calls invoke with correct command and key', async () => {
      mockInvoke.mockResolvedValueOnce('test-value')
      const result = await settingsGet('my_key')
      expect(mockInvoke).toHaveBeenCalledWith('settings_get', { key: 'my_key' })
      expect(result).toBe('test-value')
    })

    it('returns null when setting does not exist', async () => {
      mockInvoke.mockResolvedValueOnce(null)
      const result = await settingsGet('nonexistent')
      expect(result).toBeNull()
    })
  })

  describe('settingsSet', () => {
    it('calls invoke with correct command, key and value', async () => {
      mockInvoke.mockResolvedValueOnce(undefined)
      await settingsSet('my_key', 'my_value')
      expect(mockInvoke).toHaveBeenCalledWith('settings_set', {
        key: 'my_key',
        value: 'my_value',
      })
    })
  })

  describe('settingsGetAll', () => {
    it('returns array of settings', async () => {
      const mockSettings = [
        { key: 'a', value: '1' },
        { key: 'b', value: '2' },
      ]
      mockInvoke.mockResolvedValueOnce(mockSettings)
      const result = await settingsGetAll()
      expect(mockInvoke).toHaveBeenCalledWith('settings_get_all')
      expect(result).toEqual(mockSettings)
    })
  })

  describe('settingsGetMany', () => {
    it('reads every key in one bulk command', async () => {
      mockInvoke.mockResolvedValueOnce({ a: '1', b: null })
      const result = await settingsGetMany(['a', 'b'])
      expect(mockInvoke).toHaveBeenCalledWith('settings_get_many', { keys: ['a', 'b'] })
      expect(result).toEqual({ a: '1', b: null })
    })
  })

  describe('settingsDelete', () => {
    it('calls invoke with correct command and key', async () => {
      mockInvoke.mockResolvedValueOnce(undefined)
      await settingsDelete('my_key')
      expect(mockInvoke).toHaveBeenCalledWith('settings_delete', { key: 'my_key' })
    })
  })

  describe('testOpenrouterConnection', () => {
    it('calls invoke with api key', async () => {
      const mockModels = [
        { id: 'google/gemma-4-26b-a4b-it', name: 'Gemma 4 26B', context_length: 8192 },
      ]
      mockInvoke.mockResolvedValueOnce(mockModels)
      const result = await testOpenrouterConnection('sk-or-test')
      expect(mockInvoke).toHaveBeenCalledWith('test_openrouter_connection', {
        apiKey: 'sk-or-test',
      })
      expect(result).toEqual(mockModels)
    })
  })

  describe('testAssemblyaiConnection', () => {
    it('calls invoke with api key', async () => {
      mockInvoke.mockResolvedValueOnce(undefined)
      await testAssemblyaiConnection('aai-test')
      expect(mockInvoke).toHaveBeenCalledWith('test_assemblyai_connection', {
        apiKey: 'aai-test',
      })
    })
  })

  describe('testGlmOcrConnection', () => {
    it('calls invoke with api key', async () => {
      mockInvoke.mockResolvedValueOnce(undefined)
      await testGlmOcrConnection('glm-test')
      expect(mockInvoke).toHaveBeenCalledWith('test_glm_ocr_connection', {
        apiKey: 'glm-test',
      })
    })
  })

  describe('verifyZoteroKey', () => {
    it('asks the backend to check the key, blank meaning the stored one', async () => {
      mockInvoke.mockResolvedValueOnce({ state: 'invalid_key' })
      const check = await verifyZoteroKey('')
      expect(mockInvoke).toHaveBeenCalledWith('zotero_verify_key', { apiKey: '' })
      expect(check).toEqual({ state: 'invalid_key' })
    })
  })

  describe('constants', () => {
    it('exports well-known setting keys', () => {
      expect(SETTINGS_KEYS.OPENROUTER_API_KEY).toBe('openrouter_api_key')
      expect(SETTINGS_KEYS.OPENROUTER_MODEL).toBe('openrouter_model')
      expect(SETTINGS_KEYS.OPENAI_COMPATIBLE_BASE_URL).toBe('openai_compatible_base_url')
      expect(SETTINGS_KEYS.LLM_MODE).toBe('llm_mode')
      expect(SETTINGS_KEYS.ASSEMBLYAI_API_KEY).toBe('assemblyai_api_key')
      expect(SETTINGS_KEYS.ASSEMBLYAI_SPEAKER_LABELS).toBe('assemblyai_role_speaker_identification')
      expect(SETTINGS_KEYS.STT_MODE).toBe('stt_mode')
      expect(SETTINGS_KEYS.STT_LOCAL_ENGINE).toBe('stt_local_engine')
      expect(SETTINGS_KEYS.STT_LOCAL_DIARIZE).toBe('stt_local_diarize')
      expect(SETTINGS_KEYS.GLM_OCR_API_KEY).toBe('glm_ocr_api_key')
      expect(SETTINGS_KEYS.ZOTERO_API_KEY).toBe('zotero_api_key')
      expect(SETTINGS_KEYS.OCRH_MODE).toBe('ocrh_mode')
      expect(SETTINGS_KEYS.LANGUAGE).toBe('language')
    })

    it('exports local-model setting keys (Pro)', () => {
      expect(SETTINGS_KEYS.DEPS_VENV_PYTHON_PATH).toBe('deps_venv_python_path')
      expect(SETTINGS_KEYS.PYTHON_RUNTIME_SELECTION).toBe('python.runtime_selection')
      expect(SETTINGS_KEYS.LOCAL_MODEL_FILENAME).toBe('local_model_filename')
      expect(SETTINGS_KEYS.LOCAL_MODEL_SOURCE_URL).toBe('local_model_source_url')
      expect(SETTINGS_KEYS.LOCAL_EMBEDDING_MODEL_DIR).toBe('local_embedding_model_dir')
    })

    it('exports prompt setting keys', () => {
      expect(SETTINGS_KEYS.OCR_CORRECTION_PROMPT).toBe('prompt_ocr_correction')
      expect(SETTINGS_KEYS.SUMMARY_PROMPT).toBe('prompt_summary')
      expect(SETTINGS_KEYS.NER_PROMPT).toBe('prompt_ner')
      expect(SETTINGS_KEYS.TRIPLETS_PROMPT).toBe('prompt_triplets')
    })

    it('exports RAG setting keys', () => {
      expect(SETTINGS_KEYS.RAG_ACTIVE_CONVERSATION).toBe('rag_active_conversation')
      expect(SETTINGS_KEYS.RAG_TOP_K).toBe('rag_top_k')
      expect(SETTINGS_KEYS.RAG_MIN_SIMILARITY).toBe('rag_min_similarity')
      expect(SETTINGS_KEYS.RAG_CANDIDATES_PER_LEG).toBe('rag_candidates_per_leg')
      expect(SETTINGS_KEYS.RAG_FUSION_CANDIDATE_LIMIT).toBe('rag_fusion_candidate_limit')
      expect(SETTINGS_KEYS.RAG_RERANK_DEPTH).toBe('rag_rerank_depth')
      expect(SETTINGS_KEYS.RAG_RRF_K).toBe('rag_rrf_k')
      expect(SETTINGS_KEYS.RAG_SNIPPET_MAX_CHARS).toBe('rag_snippet_max_chars')
      expect(SETTINGS_KEYS.RAG_CONTEXT_MAX_CHARS).toBe('rag_context_max_chars')
      expect(SETTINGS_KEYS.RAG_HISTORY_TURNS).toBe('rag_history_turns')
      expect(SETTINGS_KEYS.RAG_HISTORY_TURN_MAX_CHARS).toBe('rag_history_turn_max_chars')
      expect(SETTINGS_KEYS.RAG_TEMPERATURE).toBe('rag_temperature')
      expect(SETTINGS_KEYS.RAG_MAX_TOKENS).toBe('rag_max_tokens')
    })

    it('exports per-flow LLM param keys', () => {
      expect(SETTINGS_KEYS.LLM_TEMPERATURE).toBe('llm_temperature')
      expect(SETTINGS_KEYS.LLM_OCR_CORRECTION_TEMPERATURE).toBe('llm_ocr_correction_temperature')
      expect(SETTINGS_KEYS.LLM_SUMMARY_MAX_TOKENS).toBe('llm_summary_max_tokens')
      expect(SETTINGS_KEYS.LLM_NER_TOP_P).toBe('llm_ner_top_p')
      expect(SETTINGS_KEYS.LLM_TRIPLETS_STOP_SEQUENCES).toBe('llm_triplets_stop_sequences')
      expect(SETTINGS_KEYS.LLM_OCR_CORRECTION_MODEL).toBe('llm_ocr_correction_model')
      expect(SETTINGS_KEYS.LLM_SUMMARY_MODEL).toBe('llm_summary_model')
      expect(SETTINGS_KEYS.LLM_NER_MODEL).toBe('openrouter_ner_model')
      expect(SETTINGS_KEYS.LLM_TRIPLETS_MODEL).toBe('llm_triplets_model')
    })

    it('exports the ENT-004b provider coexistence keys', () => {
      expect(SETTINGS_KEYS.OPENROUTER_ENABLED).toBe('openrouter_enabled')
      expect(SETTINGS_KEYS.OPENAI_COMPATIBLE_ENABLED).toBe('openai_compatible_enabled')
      expect(SETTINGS_KEYS.RAG_MODEL_CUSTOM_SERVER).toBe('rag_model_custom_server')
      expect(SETTINGS_KEYS.HELP_MODEL_CUSTOM_SERVER).toBe('help_model_custom_server')
      expect(SETTINGS_KEYS.LLM_WRITING_AGENT_MODEL_CUSTOM_SERVER).toBe(
        'llm_writing_agent_model_custom_server'
      )
    })

    it('has correct defaults', () => {
      expect(DEFAULT_OPENROUTER_MODEL).toBe('openai/gpt-6-luna')
      expect(DEFAULT_OPENROUTER_OCR_CORRECTION_MODEL).toBe('google/gemini-2.5-flash-lite')
      expect(DEFAULT_LLM_MODE).toBe(LOCAL_ML ? 'local' : 'openrouter')
      expect(DEFAULT_EMBEDDING_PROVIDER).toBe(LOCAL_ML ? 'local' : 'api')
      expect(DEFAULT_STT_MODE).toBe(LOCAL_ML ? 'local' : 'assemblyai')
      expect(DEFAULT_STT_LOCAL_ENGINE).toBe('parakeet')
      expect(DEFAULT_OCRH_MODE).toBe(LOCAL_ML ? 'local' : 'glm_ocr')
    })

    it('exports default prompts for every flow', () => {
      expect(DEFAULT_PROMPTS.ocrCorrectionPrompt).toContain('{text}')
      expect(DEFAULT_PROMPTS.ocrCorrectionPrompt).toContain('REGLAS DE FORMATO OCR (OBLIGATORIAS):')
      expect(DEFAULT_PROMPTS.ocrCorrectionPrompt).toContain(
        'prioridad sobre cualquier instrucción contradictoria'
      )
      expect(DEFAULT_PROMPTS.ocrCorrectionPrompt).toContain('etiquetas HTML')
      expect(DEFAULT_PROMPTS.ocrCorrectionPrompt).toContain(
        'Mantené el contenido y el nivel de detalle, pero restablecé el orden natural de lectura'
      )
      expect(DEFAULT_PROMPTS.ocrCorrectionPrompt).not.toContain(
        'Mantené el contenido, el orden y el nivel de detalle'
      )
      expect(DEFAULT_PROMPTS.ocrCorrectionPrompt).toContain('Markdown')
      expect(DEFAULT_PROMPTS.ocrCorrectionPrompt).toContain(
        'Recorré la página completa en su orden natural de lectura'
      )
      expect(DEFAULT_PROMPTS.ocrCorrectionPrompt).toContain(
        'Reconstruí todas las palabras, oraciones y párrafos cortados por columnas'
      )
      expect(DEFAULT_PROMPTS.ocrCorrectionPrompt).toContain(
        'la imagen adjunta, cuando esté disponible, y la continuidad gramatical'
      )
      expect(DEFAULT_PROMPTS.ocrCorrectionPrompt).toContain(
        'el primer y el último texto legible, todos los encabezados y cada sección'
      )
      expect(DEFAULT_PROMPTS.ocrCorrectionPrompt).toContain(
        'Restituí negritas o cursivas en Markdown únicamente cuando una imagen adjunta muestre ese énfasis con claridad'
      )
      expect(DEFAULT_PROMPTS.ocrCorrectionPrompt).toContain(
        'La única excepción adicional es restituir delimitadores de énfasis Markdown'
      )
      expect(DEFAULT_PROMPTS.ocrCorrectionPrompt).toContain(
        'También tienen prioridad sobre cualquier instrucción contradictoria previa'
      )
      expect(DEFAULT_PROMPTS.ocrCorrectionPrompt).toContain(
        'La separación en párrafos del OCR es provisional'
      )
      expect(DEFAULT_PROMPTS.ocrCorrectionPrompt).toContain('aunque no sean líneas cortas')
      expect(DEFAULT_PROMPTS.summaryPrompt).toContain('{text}')
      expect(DEFAULT_PROMPTS.nerPrompt).toContain('{text}')
      expect(DEFAULT_PROMPTS.tripletsPrompt).toContain('{text}')
    })

    it('mirrors the Rust triples default byte for byte and asks for the evidence sentence', () => {
      // Settings stores this text when saved. The backend upgrades a stored copy
      // of the previous default only when it matches its constant exactly, so
      // the two defaults must never drift.
      const rust = readFileSync(
        resolve(__dirname, '../../src-tauri/src/llm/prompt.rs'),
        'utf8'
      ).replaceAll('\r\n', '\n')
      const current = rust.match(/pub const DEFAULT_TRIPLETS_PROMPT: &str = r#"([\s\S]*?)"#;/)
      expect(current?.[1]).toBe(DEFAULT_PROMPTS.tripletsPrompt)
      expect(DEFAULT_PROMPTS.tripletsPrompt).toContain('"evidence"')
    })

    it('asks the NER model for no character offsets', () => {
      // Espejo del default de Rust (`llm/prompt.rs`): NER calcula los offsets
      // por su cuenta, así que pedirlos solo gastaba tokens de salida.
      expect(DEFAULT_PROMPTS.nerPrompt).toContain(
        '[{"value":"...","type":"PER|LOC|ORG|DATE|MISC","confidence":0.95}]'
      )
      expect(DEFAULT_PROMPTS.nerPrompt).not.toContain('start_offset')
      expect(DEFAULT_PROMPTS.nerPrompt).not.toContain('end_offset')
    })

    it('exports default model params and per-flow overrides', () => {
      expect(DEFAULT_MODEL_PARAMS.model).toBe(DEFAULT_OPENROUTER_MODEL)
      expect(DEFAULT_MODEL_PARAMS.temperature).toBe('0.3')
      expect(DEFAULT_MODEL_PARAMS.maxTokens).toBe('4096')
      expect(DEFAULT_MODEL_PARAMS.topP).toBe('1')
      expect(DEFAULT_MODEL_PARAMS.topK).toBe('0')
      expect(DEFAULT_MODEL_PARAMS.presencePenalty).toBe('0')
      expect(DEFAULT_MODEL_PARAMS_BY_FLOW.ocrCorrection).toMatchObject({
        model: DEFAULT_OPENROUTER_OCR_CORRECTION_MODEL,
        temperature: '0.3',
        maxTokens: '8192',
      })
      expect(DEFAULT_MODEL_PARAMS_BY_FLOW.summary).toMatchObject({
        model: DEFAULT_OPENROUTER_MODEL,
        temperature: '0.3',
        maxTokens: '1024',
      })
      expect(DEFAULT_MODEL_PARAMS_BY_FLOW.ner).toMatchObject({
        model: DEFAULT_OPENROUTER_NER_MODEL,
        temperature: '0.3',
        maxTokens: '4096',
      })
      expect(DEFAULT_MODEL_PARAMS_BY_FLOW.triplets).toMatchObject({
        model: DEFAULT_OPENROUTER_MODEL,
        temperature: '0.3',
        maxTokens: '4096',
      })
      expect(DEFAULT_MODEL_PARAMS_BY_FLOW.writingAgent).toMatchObject({
        model: 'anthropic/claude-sonnet-5.5',
        temperature: '0.3',
        maxTokens: '16384',
        reasoning: 'medium',
      })
    })

    it('exports default RAG params', () => {
      expect(DEFAULT_RAG_PARAMS.topK).toBe('6')
      expect(DEFAULT_RAG_PARAMS.rrfK).toBe('60')
      // Espejo de los defaults de Rust (`rag/params.rs`): la profundidad de
      // reordenamiento tiene que quedar entre topK y el tope de fusión, y por
      // debajo del tope — no reordenar la lista fusionada entera es el punto.
      expect(DEFAULT_RAG_PARAMS.fusionCandidateLimit).toBe('40')
      expect(DEFAULT_RAG_PARAMS.rerankDepth).toBe('16')
      expect(Number(DEFAULT_RAG_PARAMS.rerankDepth)).toBeGreaterThanOrEqual(
        Number(DEFAULT_RAG_PARAMS.topK)
      )
      expect(Number(DEFAULT_RAG_PARAMS.rerankDepth)).toBeLessThan(
        Number(DEFAULT_RAG_PARAMS.fusionCandidateLimit)
      )
      expect(DEFAULT_RAG_PARAMS.temperature).toBe('0.2')
      expect(DEFAULT_RAG_PARAMS.maxTokens).toBe('4096')
    })
  })
})

describe('describeSettingsError', () => {
  const translate = (key: string) => `<${key}>`

  it('explains a missing or empty system credential store in plain words', () => {
    // What Rust returned on WSL: no Secret Service, then one with no default keyring.
    for (const raw of [
      "credential_store_unavailable: Could not store protected setting 'glm_ocr_api_key': Platform secure storage failure: DBus error",
      "credential_store_unavailable: Could not store protected setting 'glm_ocr_api_key': Couldn't access platform secure storage: Secret Service: no result found",
    ]) {
      expect(describeSettingsError(raw, translate)).toBe('<settings.credentialStoreUnavailable>')
    }
  })

  it('passes any other error through with its message', () => {
    expect(describeSettingsError(new Error('disk full'), translate)).toBe('Error: disk full')
    expect(describeSettingsError('boom', translate)).toBe('Error: boom')
  })
})

describe('llmModelCatalog', () => {
  it('calls the contract command with source and baseUrl', async () => {
    mockInvoke.mockResolvedValueOnce([{ id: 'a', name: 'A', context_length: 1 }])
    const result = await llmModelCatalog('openrouter', '')
    expect(mockInvoke).toHaveBeenCalledWith('llm_model_catalog', {
      source: 'openrouter',
      baseUrl: '',
    })
    expect(result).toEqual([{ id: 'a', name: 'A', context_length: 1 }])
  })

  it('passes a custom baseUrl through untouched', async () => {
    mockInvoke.mockResolvedValueOnce([])
    await llmModelCatalog('custom', 'http://127.0.0.1:11434')
    expect(mockInvoke).toHaveBeenCalledWith('llm_model_catalog', {
      source: 'custom',
      baseUrl: 'http://127.0.0.1:11434',
    })
  })

  it('rejects a non-array payload as unreachable', async () => {
    mockInvoke.mockResolvedValueOnce(null)
    await expect(llmModelCatalog('custom', 'http://x')).rejects.toThrow('catalog_unreachable:')
  })
})

describe('llmLocalModelIds', () => {
  it('returns the generation and ocrCorrection ids the engine runs', async () => {
    mockInvoke.mockResolvedValueOnce({ generation: 'gemma', ocrCorrection: 'qwen' })
    await expect(llmLocalModelIds()).resolves.toEqual({
      generation: 'gemma',
      ocrCorrection: 'qwen',
    })
    expect(mockInvoke).toHaveBeenCalledWith('llm_local_model_ids')
  })
})

describe('normalizeLayoutThreshold', () => {
  it('stores the layout threshold under its own key with 0.4 as the default', () => {
    expect(SETTINGS_KEYS.OCR_LAYOUT_THRESHOLD).toBe('ocr_layout_threshold')
    expect(DEFAULT_LAYOUT_THRESHOLD).toBe(0.4)
  })

  it('keeps a value inside 0.1-0.9 and writes it with at most two decimals', () => {
    expect(normalizeLayoutThreshold(0.35)).toBe('0.35')
    expect(normalizeLayoutThreshold('0.5')).toBe('0.5')
    expect(normalizeLayoutThreshold(0.1 + 0.2)).toBe('0.3')
  })

  it('clamps a value outside the range to its edge', () => {
    expect(normalizeLayoutThreshold(0.05)).toBe('0.1')
    expect(normalizeLayoutThreshold('2')).toBe('0.9')
  })

  it('falls back to the default for an empty or non-numeric value', () => {
    expect(normalizeLayoutThreshold('')).toBe('0.4')
    expect(normalizeLayoutThreshold(null)).toBe('0.4')
    expect(normalizeLayoutThreshold('abc')).toBe('0.4')
  })
})

describe('resolveSummaryPrompt', () => {
  it('replaces an untouched copy of the old default and keeps what a person wrote', async () => {
    const { DEFAULT_PROMPTS, resolveSummaryPrompt } = await import('./settings')
    const legacy = `Resumí este texto de documento histórico en uno o dos párrafos concisos, de 10 a 15 líneas en total. El resumen debe:
- Preservar nombres propios, fechas, lugares y eventos clave
- Estar escrito en el mismo idioma que el texto original (por defecto, español)
- SIEMPRE terminar con una oración completa que termine en punto

NO superes las 15 líneas. NO cortes a mitad de frase.

Texto:
{text}`
    expect(resolveSummaryPrompt(legacy)).toBe(DEFAULT_PROMPTS.summaryPrompt)
    const older = `Resumí este texto de documento histórico en un ÚNICO párrafo conciso. El resumen debe:
- Tener entre 10 y 15 líneas
- Preservar nombres propios, fechas, lugares y eventos clave
- Estar escrito en el mismo idioma que el texto original (por defecto, español)
- SIEMPRE terminar con una oración completa que termine en punto

NO superes las 15 líneas. NO cortes a mitad de frase.

Texto:
{text}`
    expect(resolveSummaryPrompt(older)).toBe(DEFAULT_PROMPTS.summaryPrompt)
    expect(resolveSummaryPrompt(null)).toBe(DEFAULT_PROMPTS.summaryPrompt)
    expect(resolveSummaryPrompt('Resumí en una línea: {text}')).toBe('Resumí en una línea: {text}')
  })

  it('is the same text the backend summarizes with', async () => {
    const { readFileSync } = await import('node:fs')
    const { resolve } = await import('node:path')
    const { DEFAULT_PROMPTS } = await import('./settings')
    // From this file, not the working directory: the root run starts elsewhere.
    const promptPath = resolve(import.meta.dirname, '../../src-tauri/src/llm/prompt.rs')
    const rust = readFileSync(promptPath, 'utf8').replace(/\r\n/g, '\n')
    expect(rust).toContain(`DEFAULT_SUMMARY_PROMPT: &str = r#"${DEFAULT_PROMPTS.summaryPrompt}"#;`)
  })
})
