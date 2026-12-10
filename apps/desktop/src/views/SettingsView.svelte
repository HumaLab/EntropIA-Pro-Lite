<script module lang="ts">
  import type { AgentParametersForm } from '$lib/research'
  import type { EditableHelpParams } from './HelpSettingsTab.svelte'

  /**
   * Serializable snapshot of every user-editable settings value. Compared
   * against the baseline captured at load/save time to detect unsaved edits.
   */
  export type SettingsSnapshotInput = {
    apiKey: string
    model: string
    embeddingModel: string
    embeddingProvider: string
    localEmbeddingModelDir: string
    openaiCompatibleBaseUrl: string
    llmMode: string
    sttMode: string
    sttLocalEngine: string
    sttLocalDiarize: boolean
    ocrhMode: string
    ocrhLocalEngine: string
    ocrlProfile: string
    ocrLayoutThreshold: string
    localModelSourceUrl: string
    localModelFilename: string
    assemblyAiApiKey: string
    assemblyAiCollectionSpeakerLabels: boolean
    glmOcrApiKey: string
    zoteroApiKey: string
    enabledApis: Record<string, boolean>
    ocrCorrectionPrompt: string
    summaryPrompt: string
    nerPrompt: string
    tripletsPrompt: string
    modelParamsByFlow: Record<string, Record<string, string>>
    /** Custom-server slot per field (S3): shown when the route is `custom`. */
    modelCustom?: string
    modelParamsCustomByFlow?: Record<string, string>
    /** Custom-server slot of the RAG chat (ENT-004b). */
    ragCustomModel?: string
    /** Custom-server slot of the help answers (ENT-004b): the picker shows
     * this slot when the help route is `custom`, like the RAG chat. */
    helpCustomModel?: string
    /** Master switches (ENT-004b): absent means on. */
    openrouterEnabled?: boolean
    customServerEnabled?: boolean
    /** Explicit per-flow provider pins (`<flow>_provider`; absent = legacy route). */
    flowProviders?: Partial<Record<string, FlowProvider>>
    ragModel: string
    ragRerankerModel: string
    ragParams: Record<string, string>
    agentParams: AgentParametersForm
    helpParams: EditableHelpParams
  }

  export function buildSettingsSnapshot(input: SettingsSnapshotInput): string {
    return JSON.stringify(input)
  }

  /** Dirty = a baseline exists and the current snapshot differs from it. */
  export function hasUnsavedSettingsChanges(
    savedSnapshot: string | null,
    currentSnapshot: string
  ): boolean {
    return savedSnapshot !== null && savedSnapshot !== currentSnapshot
  }
</script>

<script lang="ts">
  import { onMount, onDestroy } from 'svelte'
  import { locale, t } from '$lib/i18n'
  import {
    downloadKey,
    isInflight,
    mirrorInflight,
    registerModelDownloads,
  } from '$lib/inflight.svelte'
  import { DOWNLOAD_SCOPES } from '$lib/local-setup'
  import { getNavigation, getPaneId } from '$lib/pane-context'
  import { registerEscapeInterceptor } from '$lib/keyboard'
  import { openExternalUrlFromClick } from '$lib/external-links'
  import {
    settingsGetMany,
    settingsGetAll,
    settingsSet,
    settingsDelete,
    describeSettingsError,
    llmModelCatalog,
    testOpenrouterConnection,
    testAssemblyaiConnection,
    testGlmOcrConnection,
    verifyZoteroKey,
    type ZoteroKeyCheck,
    SETTINGS_KEYS,
    DEFAULT_OPENROUTER_MODEL,
    DEFAULT_OPENROUTER_EMBEDDING_MODEL,
    DEFAULT_LLM_MODE,
    DEFAULT_EMBEDDING_PROVIDER,
    DEFAULT_STT_MODE,
    DEFAULT_STT_LOCAL_ENGINE,
    DEFAULT_OCRH_MODE,
    DEFAULT_OCRH_LOCAL_ENGINE,
    DEFAULT_OCRL_PROFILE,
    DEFAULT_LAYOUT_THRESHOLD,
    LAYOUT_THRESHOLD_MAX,
    LAYOUT_THRESHOLD_MIN,
    normalizeLayoutThreshold,
    DEFAULT_PROMPTS,
    DEFAULT_MODEL_PARAMS_BY_FLOW,
    DEFAULT_RAG_REASONING,
    isReasoningChoice,
    llmModelReasoningSupport,
    type ReasoningChoice,
    type ReasoningSupport,
    DEFAULT_HELP_CONTEXT_CHARS,
    DEFAULT_HELP_HISTORY_TURNS,
    DEFAULT_HELP_MAX_ROUNDS,
    DEFAULT_HELP_MAX_TOKENS,
    DEFAULT_HELP_TEMPERATURE,
    DEFAULT_RAG_PARAMS,
    DEFAULT_RAG_RERANKER_MODEL,
    type EmbeddingProvider,
    type LlmMode,
    type OcrhMode,
    type OcrhLocalEngine,
    type OcrlProfile,
    type SttLocalEngine,
    type SttMode,
  } from '$lib/settings'
  import {
    llmLocalModelInfo,
    llmOpenModelsDir,
    llmDownloadModel,
    type LocalModelInfo,
    type LlmDownloadProgressPayload,
    type LlmDownloadCompletePayload,
    type LlmDownloadErrorPayload,
  } from '$lib/llm'
  import {
    embeddingLocalModelInfo,
    embeddingOpenModelsDir,
    embeddingDownloadModel,
    type LocalEmbeddingModelInfo,
    type EmbeddingDownloadProgressPayload,
    type EmbeddingDownloadCompletePayload,
    type EmbeddingDownloadErrorPayload,
  } from '$lib/embeddings'
  import {
    rerankerLocalModelInfo,
    rerankerOpenModelsDir,
    rerankerDownloadModel,
    type LocalRerankerModelInfo,
    type RerankerDownloadProgressPayload,
    type RerankerDownloadCompletePayload,
    type RerankerDownloadErrorPayload,
  } from '$lib/reranker'
  import {
    glmOcrLocalInfo,
    glmOcrDownloadModels,
    glmOcrDeleteModels,
    llamaServerDownload,
    type LlamaServerSource,
    type GlmOcrLocalInfo,
    type GlmOcrDownloadProgressPayload,
    type GlmOcrDownloadCompletePayload,
    type GlmOcrDownloadErrorPayload,
  } from '$lib/glm-ocr-local'
  import {
    paddleVlLocalInfo,
    paddleVlDownloadModels,
    paddleVlDeleteModels,
    type PaddleVlLocalInfo,
  } from '$lib/paddle-vl-local'
  import {
    ppocrV6LocalInfo,
    ppocrV6DownloadModels,
    ppocrV6DeleteModels,
    type PpocrV6LocalInfo,
  } from '$lib/ppocr-v6-local'
  import {
    qwenCorrectionLocalInfo,
    qwenCorrectionDownloadModels,
    qwenCorrectionDeleteModels,
    type QwenLocalInfo,
    type QwenCorrectionDownloadProgressPayload,
    type QwenCorrectionDownloadCompletePayload,
    type QwenCorrectionDownloadErrorPayload,
  } from '$lib/qwen-correction'
  import {
    parakeetModelInfo,
    parakeetDownloadModel,
    type ParakeetModelInfo,
    type ParakeetDownloadProgressPayload,
    type ParakeetDownloadErrorPayload,
  } from '$lib/transcription'
  import { isCriticalMissing, onCriticalMissingChange } from '$lib/deps'
  import { LOCAL_ML } from '$lib/capabilities'
  import { registerListeners } from '$lib/register-listeners'
  import { PRODUCT_NAME } from '$lib/product'
  import { listen, type UnlistenFn } from '@tauri-apps/api/event'
  import {
    ActionIcon,
    Button,
    Card,
    Checkbox,
    ConfirmDialog,
    IconButton,
    Input,
    NumberField,
    ProgressBar,
    RadioCard,
    RadioGroup,
    SelectTrigger,
    StatusBadge,
    Textarea,
    TabButton,
    TabList,
    ToolbarMenu,
    type ToolbarMenuItem,
  } from '@entropia/ui'
  import LogsTab from './LogsTab.svelte'
  import BatchProcessingTab from './BatchProcessingTab.svelte'
  import AppearanceTab from './AppearanceTab.svelte'
  import BackupTab from './BackupTab.svelte'
  import AssistantsTab from './AssistantsTab.svelte'
  import HelpSettingsTab, { defaultHelpParams } from './HelpSettingsTab.svelte'
  import ModelPicker from '../components/ModelPicker.svelte'
  import {
    MODEL_FIELDS,
    parseFlowProvider,
    providerKeyFor,
    routeFor,
    type EngineState,
    type FlowProvider,
    type ModelFieldId,
    type ModelRoute,
  } from '$lib/model-fields'
  import VercelFallbackCard from './VercelFallbackCard.svelte'
  import SyncSettingsCard from './SyncSettingsCard.svelte'
  import MaintenanceSettingsCard from './MaintenanceSettingsCard.svelte'
  import SearchIndexSettingsCard from './SearchIndexSettingsCard.svelte'
  import { onSettingsTabRequest } from '$lib/settings-tab-request'
  import { reasoningHintText, reasoningMenuItems, reasoningValueText } from '$lib/reasoning-menu'
  import AgentParametersTab from '../components/settings/AgentParametersTab.svelte'
  import EntityAliasesTab from '../components/settings/EntityAliasesTab.svelte'
  import {
    agentParametersForm,
    agentParametersJson,
    describeBackendError,
    emptyAgentParametersForm,
    researchParametersDefaults,
    researchParametersValidate,
  } from '$lib/research'

  const navigation = getNavigation()
  const paneId = getPaneId()

  // DependenciasTab is genuinely Pro-only — its static import graph (deps /
  // runtime / llm / embeddings local-model surface) is heavy and must NOT enter
  // the API-only bundle. Load it lazily behind the compile-time LOCAL_ML literal
  // so Vite drops the dynamic import() entirely under OFF.
  let DependenciasTab = $state<(typeof import('./DependenciasTab.svelte'))['default'] | null>(null)

  // Tab state — auto-open deps tab if critical deps are missing (Pro-only behaviour).
  let hasDepsWarning = $state(isCriticalMissing())
  const unsubDeps = onCriticalMissingChange((v) => {
    hasDepsWarning = v
  })
  type SettingsTab =
    | 'engines'
    | 'api'
    | 'localModels'
    | 'prompts'
    | 'modelParams'
    | 'ragParams'
    | 'agentParams'
    | 'sync'
    | 'assistants'
    | 'help'
    | 'dependencias'
    | 'batch'
    | 'aliases'
    | 'logs'
    | 'backup'
    | 'maintenance'
    | 'appearance'
  // Pro opens on the engines (what runs where); Lite has only the API tab.
  let activeTab = $state<SettingsTab>(
    isCriticalMissing() ? 'dependencias' : LOCAL_ML ? 'engines' : 'api'
  )

  // State
  let apiKey = $state('')
  let maskedApiKey = $state('')
  let showApiKey = $state(false)
  let model = $state(DEFAULT_OPENROUTER_MODEL)
  let embeddingProvider = $state<EmbeddingProvider>(DEFAULT_EMBEDDING_PROVIDER)
  let embeddingModel = $state(DEFAULT_OPENROUTER_EMBEDDING_MODEL)
  let localEmbeddingModelDir = $state('')
  let openaiCompatibleBaseUrl = $state('')
  let localEmbeddingModel = $state<LocalEmbeddingModelInfo | null>(null)
  let llmMode = $state<LlmMode>(DEFAULT_LLM_MODE)
  let sttMode = $state<SttMode>(DEFAULT_STT_MODE)
  let sttLocalEngine = $state<SttLocalEngine>(DEFAULT_STT_LOCAL_ENGINE)
  let sttLocalDiarize = $state(false)
  let ocrhMode = $state<OcrhMode>(DEFAULT_OCRH_MODE)
  let ocrhLocalEngine = $state<OcrhLocalEngine>(DEFAULT_OCRH_LOCAL_ENGINE)
  let ocrlProfile = $state<OcrlProfile>(DEFAULT_OCRL_PROFILE)
  let ocrLayoutThreshold = $state<string | number>(String(DEFAULT_LAYOUT_THRESHOLD))
  let glmOcrLocal = $state<GlmOcrLocalInfo | null>(null)
  let paddleVlLocal = $state<PaddleVlLocalInfo | null>(null)
  let ppocrV6Local = $state<PpocrV6LocalInfo | null>(null)
  let qwenLocal = $state<QwenLocalInfo | null>(null)
  let localAvailable = $state(false)
  let localModel = $state<LocalModelInfo | null>(null)
  let assemblyAiApiKey = $state('')
  let maskedAssemblyAiApiKey = $state('')
  let showAssemblyAiApiKey = $state(false)
  let assemblyAiCollectionSpeakerLabels = $state(true)
  let glmOcrApiKey = $state('')
  let maskedGlmOcrApiKey = $state('')
  let showGlmOcrApiKey = $state(false)
  let zoteroApiKey = $state('')
  let maskedZoteroApiKey = $state('')
  let showZoteroApiKey = $state(false)
  let ocrCorrectionPrompt = $state<string>(DEFAULT_PROMPTS.ocrCorrectionPrompt)
  let summaryPrompt = $state<string>(DEFAULT_PROMPTS.summaryPrompt)
  let nerPrompt = $state<string>(DEFAULT_PROMPTS.nerPrompt)
  let tripletsPrompt = $state<string>(DEFAULT_PROMPTS.tripletsPrompt)
  type PromptKey = keyof typeof DEFAULT_PROMPTS
  type ValidationFeedback = { tone: 'success' | 'error'; text: string } | null
  let promptValidationFeedback = $state<Record<PromptKey, ValidationFeedback>>({
    ocrCorrectionPrompt: null,
    summaryPrompt: null,
    nerPrompt: null,
    tripletsPrompt: null,
  })
  type ModelParamFlow = 'ocrCorrection' | 'summary' | 'ner' | 'triplets' | 'writingAgent'
  type EditableModelParams = {
    model: string
    temperature: string
    maxTokens: string
    topP: string
    topK: string
    presencePenalty: string
    frequencyPenalty: string
    stopSequences: string
    reasoning: ReasoningChoice
  }
  /* `agent`: the writing agent's client (entropia-agent) takes only model,
     temperature, maxTokens and reasoning, always from OpenRouter, within its
     own maxTokens range. */
  const MODEL_PARAM_FLOWS: Array<{ id: ModelParamFlow; agent?: boolean }> = [
    { id: 'ocrCorrection' },
    { id: 'summary' },
    { id: 'ner' },
    { id: 'triplets' },
    { id: 'writingAgent', agent: true },
  ]
  /** A card's title, in the interface language. */
  function flowLabel(flow: ModelParamFlow): string {
    return t(`settings.modelParams.flow.${flow}`)
  }
  type SamplingParam = 'topP' | 'topK' | 'presencePenalty' | 'frequencyPenalty' | 'stopSequences'
  type ModelParamKeys = Record<Exclude<keyof EditableModelParams, SamplingParam>, string> &
    Partial<Record<SamplingParam | 'custom', string>>
  function maxTokensRange(flow: ModelParamFlow): [number, number] {
    return flow === 'writingAgent' ? [1024, 131072] : [1, 16000]
  }
  /**
   * Stepper bounds for the Model Params cards: the step only drives the
   * «−»/«+» buttons and the arrow keys — anything typed in range stays
   * accepted even off the step. The bounds mirror `validateModelParams`;
   * maxTokens varies per flow through `maxTokensRange` (1000-step writing
   * agent, 100-step the rest).
   */
  const MODEL_PARAM_RANGES = {
    temperature: { min: 0, max: 2, step: 0.1 },
    topP: { min: 0, max: 1, step: 0.05 },
    topK: { min: 0, max: 1000, step: 1 },
    presencePenalty: { min: -2, max: 2, step: 0.1 },
    frequencyPenalty: { min: -2, max: 2, step: 0.1 },
  } as const
  const MODEL_PARAM_KEYS: Record<ModelParamFlow, ModelParamKeys> = {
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
    writingAgent: {
      model: SETTINGS_KEYS.LLM_WRITING_AGENT_MODEL,
      custom: SETTINGS_KEYS.LLM_WRITING_AGENT_MODEL_CUSTOM_SERVER,
      temperature: SETTINGS_KEYS.LLM_WRITING_AGENT_TEMPERATURE,
      maxTokens: SETTINGS_KEYS.LLM_WRITING_AGENT_MAX_TOKENS,
      reasoning: SETTINGS_KEYS.LLM_WRITING_AGENT_REASONING,
    },
  }
  let modelParamsByFlow = $state<Record<ModelParamFlow, EditableModelParams>>({
    ocrCorrection: { ...DEFAULT_MODEL_PARAMS_BY_FLOW.ocrCorrection },
    summary: { ...DEFAULT_MODEL_PARAMS_BY_FLOW.summary },
    ner: { ...DEFAULT_MODEL_PARAMS_BY_FLOW.ner },
    triplets: { ...DEFAULT_MODEL_PARAMS_BY_FLOW.triplets },
    writingAgent: { ...DEFAULT_MODEL_PARAMS_BY_FLOW.writingAgent },
  })
  let modelParamsError = $state<string | null>(null)
  // Per-provider memory (S3): the custom-server slot per field, whatever the
  // URL. Switching the engine only swaps which slot each picker shows; save
  // writes each slot to its own keys and never clears the other one.
  let modelCustom = $state('')
  let modelParamsCustomByFlow = $state<Record<ModelParamFlow, string>>({
    ocrCorrection: '',
    summary: '',
    ner: '',
    triplets: '',
    writingAgent: '',
  })

  // ENT-004b coexistence: two independent master switches and one
  // explicit provider pin per flow. Absent switches mean on (the legacy
  // behavior); only an explicit off word disables. Disabling keeps every
  // key, URL and model row stored — nothing is ever cleared.
  let openrouterEnabled = $state(true)
  let customServerEnabled = $state(true)
  let flowProviders = $state<Partial<Record<ModelFieldId, FlowProvider>>>({})
  /** Whether a stored enable switch means on. Mirrors `is_provider_enabled`
   * in `src-tauri/src/llm/route.rs`: absent or blank is on; only an
   * explicit off word disables. */
  function parseEnabledSwitch(raw: string | null | undefined): boolean {
    const normalized = raw?.trim().toLowerCase()
    if (!normalized) return true
    return (
      normalized !== '0' && normalized !== 'false' && normalized !== 'no' && normalized !== 'off'
    )
  }
  // Engine → field routes (S1, ENT-004b): an explicit `<flow>_provider` pin
  // wins; without one the legacy URL-presence rule applies, mirroring the
  // backend resolver for databases the migration has not touched yet.
  const engineState = $derived<EngineState>({
    variant: LOCAL_ML ? 'pro' : 'lite',
    llmMode,
    customUrl: openaiCompatibleBaseUrl,
    providers: { ...flowProviders },
  })
  const generalRoute = $derived<ModelRoute>(routeFor('general', engineState))
  const ragRoute = $derived<ModelRoute>(routeFor('rag', engineState))
  const helpRoute = $derived<ModelRoute>(routeFor('help', engineState))
  const showAutoNote = $derived(LOCAL_ML && llmMode === 'auto')
  /** Remote providers the pickers may list: only the enabled ones. Local
   * is added per flow through `localOfferedFor`, only on Pro. */
  const enabledProviders = $derived<ModelRoute[]>([
    ...(openrouterEnabled ? (['openrouter'] as const) : []),
    ...(customServerEnabled ? (['custom'] as const) : []),
  ])
  /** Whether a flow may list the local engine: Pro build and a flow the
   * engine serves. Lite never offers it. */
  function localOfferedFor(flow: ModelFieldId): boolean {
    return LOCAL_ML && (MODEL_FIELDS[flow]?.localSlot ?? null) !== null
  }
  function flowRoute(flow: ModelParamFlow | 'general' | 'rag'): ModelRoute {
    return routeFor(flow as ModelFieldId, engineState)
  }
  /** The model the drafting picker shows: the slot of the selected provider.
   * A `local` pick shows the engine id itself, so both slots stay untouched. */
  function flowModel(flow: ModelParamFlow): string {
    const provider = flowRoute(flow)
    if (provider === 'custom') return modelParamsCustomByFlow[flow]
    if (provider === 'local') return ''
    return modelParamsByFlow[flow].model
  }
  /** A merged pick writes the provider key and the matching slot together:
   * the pair is never split across saves. */
  function chooseFlowModel(
    flow: ModelParamFlow,
    selection: { provider: ModelRoute; modelId: string }
  ) {
    flowProviders[flow as ModelFieldId] = selection.provider
    if (selection.provider === 'custom') modelParamsCustomByFlow[flow] = selection.modelId
    else if (selection.provider === 'openrouter') modelParamsByFlow[flow].model = selection.modelId
    // local: the engine id is fixed; both slots stay exactly as stored.
  }
  const displayedGeneralModel = $derived(
    generalRoute === 'custom' ? modelCustom : generalRoute === 'local' ? '' : model
  )
  function chooseGeneralModel(selection: { provider: ModelRoute; modelId: string }) {
    flowProviders.general = selection.provider
    if (selection.provider === 'custom') modelCustom = selection.modelId
    else if (selection.provider === 'openrouter') model = selection.modelId
  }

  /* Whether each flow's model reasons, asked of the server the request will go
     to (the custom endpoint typed here, else OpenRouter). `null` while asking.
     A model that does not reason gets the control disabled; one that only
     switches thinking on or off gets no levels to pick from. */
  let reasoningSupportByFlow = $state<Record<ModelParamFlow, ReasoningSupport | null>>({
    ocrCorrection: null,
    summary: null,
    ner: null,
    triplets: null,
    writingAgent: null,
  })
  $effect(() => {
    if (activeTab !== 'modelParams') return
    const baseUrl = openaiCompatibleBaseUrl
    const asked = MODEL_PARAM_FLOWS.map(
      (flow) => [flow.id, flowModel(flow.id).trim(), flowRoute(flow.id)] as const
    )
    const timer = setTimeout(() => {
      for (const [flow, model, route] of asked) {
        reasoningSupportByFlow[flow] = null
        // Ask the server the flow will use: the custom endpoint only for a
        // flow pinned to it, OpenRouter otherwise (writing agent included).
        const base = route === 'custom' ? baseUrl : ''
        llmModelReasoningSupport(model, base)
          .catch((): ReasoningSupport => 'unknown')
          .then((support) => {
            // A later edit owns the answer: drop one for a model no longer typed.
            const current = flowModel(flow).trim()
            if (
              current === model &&
              flowRoute(flow) === route &&
              openaiCompatibleBaseUrl === baseUrl
            ) {
              reasoningSupportByFlow[flow] = support
            }
          })
      }
    }, 400)
    return () => clearTimeout(timer)
  })

  function reasoningItems(flow: ModelParamFlow): ToolbarMenuItem[] {
    return reasoningMenuItems(
      reasoningSupportByFlow[flow],
      modelParamsByFlow[flow].reasoning,
      (choice) => (modelParamsByFlow[flow].reasoning = choice)
    )
  }

  function reasoningValueLabel(flow: ModelParamFlow) {
    return reasoningValueText(reasoningSupportByFlow[flow], modelParamsByFlow[flow].reasoning)
  }

  function reasoningHint(flow: ModelParamFlow) {
    return reasoningHintText(reasoningSupportByFlow[flow])
  }

  type EditableRagParams = {
    topK: string
    minSimilarity: string
    candidatesPerLeg: string
    fusionCandidateLimit: string
    rerankDepth: string
    rrfK: string
    snippetMaxChars: string
    passageMaxChars: string
    contextMaxChars: string
    historyTurns: string
    historyTurnMaxChars: string
    temperature: string
    maxTokens: string
  }
  const RAG_PARAM_KEYS: Record<keyof EditableRagParams, string> = {
    topK: SETTINGS_KEYS.RAG_TOP_K,
    minSimilarity: SETTINGS_KEYS.RAG_MIN_SIMILARITY,
    candidatesPerLeg: SETTINGS_KEYS.RAG_CANDIDATES_PER_LEG,
    fusionCandidateLimit: SETTINGS_KEYS.RAG_FUSION_CANDIDATE_LIMIT,
    rerankDepth: SETTINGS_KEYS.RAG_RERANK_DEPTH,
    rrfK: SETTINGS_KEYS.RAG_RRF_K,
    snippetMaxChars: SETTINGS_KEYS.RAG_SNIPPET_MAX_CHARS,
    passageMaxChars: SETTINGS_KEYS.RAG_PASSAGE_MAX_CHARS,
    contextMaxChars: SETTINGS_KEYS.RAG_CONTEXT_MAX_CHARS,
    historyTurns: SETTINGS_KEYS.RAG_HISTORY_TURNS,
    historyTurnMaxChars: SETTINGS_KEYS.RAG_HISTORY_TURN_MAX_CHARS,
    temperature: SETTINGS_KEYS.RAG_TEMPERATURE,
    maxTokens: SETTINGS_KEYS.RAG_MAX_TOKENS,
  }
  /**
   * Stepper bounds for the RAG Params card: the step only drives the «−»/«+»
   * buttons and the arrow keys. Every bound mirrors `validateRagParams` and
   * `readRagParamsFromSettings` exactly.
   */
  const RAG_PARAM_RANGES: Record<
    keyof EditableRagParams,
    { min: number; max: number; step: number }
  > = {
    topK: { min: 1, max: 20, step: 1 },
    minSimilarity: { min: 0, max: 1, step: 0.05 },
    candidatesPerLeg: { min: 4, max: 200, step: 1 },
    fusionCandidateLimit: { min: 4, max: 200, step: 1 },
    rerankDepth: { min: 1, max: 200, step: 1 },
    rrfK: { min: 1, max: 500, step: 1 },
    snippetMaxChars: { min: 200, max: 8000, step: 100 },
    passageMaxChars: { min: 800, max: 12000, step: 100 },
    contextMaxChars: { min: 1000, max: 350000, step: 1000 },
    historyTurns: { min: 0, max: 20, step: 1 },
    historyTurnMaxChars: { min: 100, max: 4000, step: 100 },
    temperature: { min: 0, max: 2, step: 0.1 },
    maxTokens: { min: 64, max: 16000, step: 100 },
  }
  let ragParams = $state<EditableRagParams>({ ...DEFAULT_RAG_PARAMS })
  // Modelo del chat RAG. Vive fuera de `ragParams` porque ese registro es
  // numérico de punta a punta (validación por rango, canonicalización con
  // Number()); un id de modelo no pasa por ninguno de esos caminos.
  let ragModel = $state(DEFAULT_OPENROUTER_MODEL)
  // Slot del servidor propio del chat RAG (ENT-004b): el picker fusionado
  // escribe el proveedor y el slot que tocan juntos.
  let ragCustomModel = $state('')
  const displayedRagModel = $derived(
    ragRoute === 'custom' ? ragCustomModel : ragRoute === 'local' ? '' : ragModel
  )
  function chooseRagModel(selection: { provider: ModelRoute; modelId: string }) {
    flowProviders.rag = selection.provider
    if (selection.provider === 'custom') ragCustomModel = selection.modelId
    else if (selection.provider === 'openrouter') ragModel = selection.modelId
    // local: the engine id is fixed; both slots stay exactly as stored.
  }
  // Modelo del reranker Lite (rerank vía OpenRouter). No aplica a Pro: el
  // build local rerankea siempre con el cross-encoder ONNX del equipo, por
  // eso el campo se oculta bajo `LOCAL_ML` en vez de mostrarse inerte.
  let ragRerankerModel = $state(DEFAULT_RAG_RERANKER_MODEL)
  let ragParamsError = $state<string | null>(null)
  // Razonamiento del chat RAG: una elección, no un número, así que vive fuera
  // de `ragParams` como el modelo. Se pregunta en el servidor que el chat
  // usará (el propio cuando el pin es `custom`); el agente de investigación
  // usa el mismo modelo, así que su solapa reusa esta respuesta.
  let ragReasoning = $state<ReasoningChoice>(DEFAULT_RAG_REASONING)
  let ragReasoningSupport = $state<ReasoningSupport | null>(null)
  $effect(() => {
    if (activeTab !== 'ragParams' && activeTab !== 'agentParams') return
    const route = ragRoute
    const model = (route === 'custom' ? ragCustomModel : ragModel).trim()
    const baseUrl = openaiCompatibleBaseUrl
    const base = route === 'custom' ? baseUrl : ''
    const timer = setTimeout(() => {
      ragReasoningSupport = null
      llmModelReasoningSupport(model, base)
        .catch((): ReasoningSupport => 'unknown')
        .then((support) => {
          if (
            (ragRoute === 'custom' ? ragCustomModel : ragModel).trim() === model &&
            ragRoute === route &&
            openaiCompatibleBaseUrl === baseUrl
          )
            ragReasoningSupport = support
        })
    }, 400)
    return () => clearTimeout(timer)
  })

  // Solapa «Ayuda»: modelo, contexto y límites de la ayuda en la app (S14).
  // Se guarda con el botón global como los RAG Params; el modelo vacío
  // hereda el general y los numéricos viajan como texto.
  let helpParams = $state<EditableHelpParams>(defaultHelpParams(DEFAULT_OPENROUTER_MODEL))
  let helpParamsError = $state<string | null>(null)
  // Slot del servidor propio de la ayuda (ENT-004b): el picker fusionado
  // escribe el proveedor y el slot que tocan juntos, igual que el chat RAG.
  let helpCustomModel = $state('')
  const displayedHelpModel = $derived(
    helpRoute === 'custom' ? helpCustomModel : helpRoute === 'local' ? '' : helpParams.model
  )
  function chooseHelpModel(selection: { provider: ModelRoute; modelId: string }) {
    flowProviders.help = selection.provider
    if (selection.provider === 'custom') helpCustomModel = selection.modelId
    else if (selection.provider === 'openrouter') helpParams.model = selection.modelId
    // local: the engine id is fixed; both slots stay exactly as stored.
  }

  // Solapa «Agente»: los parámetros del motor de investigación. El formulario
  // arranca vacío y lo llena la respuesta de defaults del motor
  // (`research_parameters_defaults`), que es también lo que restaura el botón.
  // Los valores y los rangos no se repiten acá: son del motor.
  let agentParamsDefaults = $state<Record<string, unknown>>({})
  let agentParams = $state<AgentParametersForm>(emptyAgentParametersForm())
  let agentParamsError = $state<string | null>(null)
  let agentParamsLoadError = $state<string | null>(null)

  // Test connection state
  let testing = $state(false)
  let testResult = $state<{ success: boolean; message: string } | null>(null)
  // The custom server has its own connection test: its catalog is the probe.
  let customTesting = $state(false)
  let customTestResult = $state<{ success: boolean; message: string } | null>(null)
  let testingAssemblyAi = $state(false)
  let assemblyAiTestResult = $state<{ success: boolean; message: string } | null>(null)
  let testingGlmOcr = $state(false)
  let glmOcrTestResult = $state<{ success: boolean; message: string } | null>(null)
  let verifyingZotero = $state(false)
  let zoteroCheck = $state<ZoteroKeyCheck | null>(null)
  let zoteroError = $state<string | null>(null)
  let loadSettingsError = $state<string | null>(null)

  // Stored-key removal: one confirmation shared by the four API key fields.
  type ClearableKey = 'openrouter' | 'assemblyai' | 'glmOcr' | 'zotero'
  const CLEARABLE_KEY_SETTINGS: Record<ClearableKey, string> = {
    openrouter: SETTINGS_KEYS.OPENROUTER_API_KEY,
    assemblyai: SETTINGS_KEYS.ASSEMBLYAI_API_KEY,
    glmOcr: SETTINGS_KEYS.GLM_OCR_API_KEY,
    zotero: SETTINGS_KEYS.ZOTERO_API_KEY,
  }
  const CLEARABLE_KEY_SERVICES: Record<ClearableKey, string> = {
    openrouter: 'OpenRouter',
    assemblyai: 'AssemblyAI',
    glmOcr: 'GLM-OCR',
    zotero: 'Zotero',
  }
  let pendingClearKey = $state<ClearableKey | null>(null)
  // Local vision models the card can delete; sizes are the two GGUF files together.
  const LOCAL_VISION_MODELS = {
    glmOcr: { name: 'GLM-OCR', gb: 1.4 },
    paddleVl: { name: 'PaddleOCR-VL', gb: 1.8 },
    qwen: { name: 'Qwen3-VL', gb: 2.9 },
  } as const
  type LocalVisionModel = keyof typeof LOCAL_VISION_MODELS
  let pendingDeleteModels = $state<LocalVisionModel | null>(null)
  let deletingModels = $state(false)
  let deleteModelsError = $state<string | null>(null)
  // "Usar esta API": a switched-off provider keeps its key, but the backend
  // reads it as absent (settings.rs `api_key_disabled`).
  const allApisOn = (): Record<ClearableKey, boolean> => ({
    openrouter: true,
    assemblyai: true,
    glmOcr: true,
    zotero: true,
  })
  let enabledApis = $state(allApisOn())
  // As loaded or last saved: only a change is written back.
  let savedEnabledApis = allApisOn()
  const disabledApiSetting = (provider: ClearableKey) =>
    `${CLEARABLE_KEY_SETTINGS[provider]}_disabled`
  let clearingKey = $state(false)
  let clearKeyError = $state<string | null>(null)

  const hasOpenRouterCredential = $derived(Boolean(apiKey.trim() || maskedApiKey))

  /**
   * What to say under an API key field, and whether it is good news.
   *
   * `maskedApiKey` and its siblings carry two different things: a masked key
   * (`sk-or-…abc`), or a whole sentence about where the key is kept. Wrapping
   * the sentence in "Clave cargada: {key}" is what produced the doubled line
   * in the panel. The sentences stand on their own; only a real masked key
   * gets the prefix.
   *
   * The legacy-plaintext sentence is a warning, not a receipt, so it never
   * gets the tick.
   */
  function keyStatus(masked: string): { text: string; warn: boolean } | null {
    if (!masked) return null
    if (masked === t('settings.keyStoredInCredentialManager')) {
      return { text: masked, warn: false }
    }
    if (masked === t('settings.keyStoredLegacyPlaintext')) {
      return { text: masked, warn: true }
    }
    return { text: t('settings.loadedKey', { key: masked }), warn: false }
  }

  const openRouterKeyStatus = $derived(keyStatus(maskedApiKey))
  const assemblyAiKeyStatus = $derived(keyStatus(maskedAssemblyAiApiKey))
  const glmOcrKeyStatus = $derived(keyStatus(maskedGlmOcrApiKey))
  const zoteroKeyStatus = $derived(keyStatus(maskedZoteroApiKey))

  /* The speaker-label choice was a native <select>, whose popup the operating
     system draws — white surface, foreign type — and no CSS here reaches it.
     ToolbarMenu is the same choice painted with the app's own tokens. */
  const speakerLabelItems = $derived<ToolbarMenuItem[]>([
    {
      kind: 'radio',
      id: 'enabled',
      label: t('settings.optionEnabled'),
      checked: assemblyAiCollectionSpeakerLabels,
      onselect: () => (assemblyAiCollectionSpeakerLabels = true),
    },
    {
      kind: 'radio',
      id: 'disabled',
      label: t('settings.optionDisabled'),
      checked: !assemblyAiCollectionSpeakerLabels,
      onselect: () => (assemblyAiCollectionSpeakerLabels = false),
    },
  ])

  const speakerLabelValue = $derived(
    assemblyAiCollectionSpeakerLabels ? t('settings.optionEnabled') : t('settings.optionDisabled')
  )
  const hasAssemblyAiCredential = $derived(
    Boolean(assemblyAiApiKey.trim() || maskedAssemblyAiApiKey)
  )
  const hasGlmOcrCredential = $derived(Boolean(glmOcrApiKey.trim() || maskedGlmOcrApiKey))
  const hasZoteroCredential = $derived(Boolean(zoteroApiKey.trim() || maskedZoteroApiKey))

  /* What a valid key can do, one plain line each: the account, the personal
     library, then every group the key reaches. */
  const zoteroAccessLines = $derived.by(() => {
    if (zoteroCheck?.state !== 'valid') return []
    const check = zoteroCheck
    const lines = [
      check.username
        ? t('settings.zotero.account', { username: check.username, userId: check.user_id })
        : t('settings.zotero.accountNoName', { userId: check.user_id }),
      !check.personal_library
        ? t('settings.zotero.personalNone')
        : check.personal_write
          ? t('settings.zotero.personalWrite')
          : t('settings.zotero.personalRead'),
    ]
    const groups = check.groups.filter((group) => group.library)
    if (groups.length === 0) lines.push(t('settings.zotero.groupsNone'))
    for (const group of groups) {
      if (group.id === 'all') {
        lines.push(
          group.write ? t('settings.zotero.groupAllWrite') : t('settings.zotero.groupAllRead')
        )
      } else {
        lines.push(
          t(group.write ? 'settings.zotero.groupWrite' : 'settings.zotero.groupRead', {
            id: group.name || group.id,
          })
        )
      }
    }
    return lines
  })

  const SECRET_REF_PREFIX = 'secret_ref:'
  const LEGACY_REF_PREFIX = 'legacy_ref:'
  const LEGACY_LOCAL_EMBEDDING_MODEL_DIR = 'resources/models/embeddings/bge-m3'
  const PROVIDER_LINKS = {
    openrouter: 'https://openrouter.ai/settings/keys',
    assemblyai: 'https://www.assemblyai.com/app/account',
    glmOcr: 'https://z.ai/manage-apikey/apikey-list',
    zotero: 'https://www.zotero.org/settings/keys/new',
  } as const

  // Local model download state
  let downloading = $state(isInflight(downloadKey('llm')))
  let downloadPct = $state(0)
  let downloadError = $state<string | null>(null)
  let localModelSourceUrl = $state('')
  let localModelFilename = $state('')
  let downloadUnlisteners: UnlistenFn[] = []
  // The download listeners register one at a time through the shared
  // helper, starting in onMount with no earlier await to bail after. A view
  // destroyed meanwhile releases the ones that land afterwards, and every
  // handler ignores what Tauri still delivers in between (drop-dup fix).
  let destroyed = false
  let embeddingDownloading = $state(isInflight(downloadKey('embedding')))
  let embeddingDownloadPct = $state(0)
  let embeddingDownloadFile = $state('')
  let embeddingDownloadError = $state<string | null>(null)
  let localRerankerModel = $state<LocalRerankerModelInfo | null>(null)
  let rerankerDownloading = $state(isInflight(downloadKey('reranker')))
  let rerankerDownloadPct = $state(0)
  let rerankerDownloadFile = $state('')
  let rerankerDownloadError = $state<string | null>(null)
  let glmOcrDownloading = $state(isInflight(downloadKey('glm-ocr')))
  let glmOcrDownloadPct = $state(0)
  let glmOcrDownloadError = $state<string | null>(null)
  let paddleVlDownloading = $state(isInflight(downloadKey('paddle-vl')))
  let paddleVlDownloadPct = $state(0)
  let paddleVlDownloadError = $state<string | null>(null)
  let ppocrV6Downloading = $state(isInflight(downloadKey('ppocr-v6')))
  let ppocrV6DownloadPct = $state(0)
  let ppocrV6DownloadError = $state<string | null>(null)
  let qwenDownloading = $state(isInflight(downloadKey('qwen-correct')))
  let qwenDownloadPct = $state(0)
  let qwenDownloadError = $state<string | null>(null)
  let llamaServerDownloading = $state(isInflight(downloadKey('llama-server')))
  let llamaServerDownloadPct = $state(0)
  let llamaServerDownloadError = $state<string | null>(null)
  let parakeetModel = $state<ParakeetModelInfo | null>(null)
  let parakeetDownloading = $state(isInflight(downloadKey('parakeet')))
  let parakeetDownloadPct = $state(0)
  let parakeetDownloadError = $state<string | null>(null)

  // A download keeps running while the user is on another screen; these
  // flags start from, and keep, the app-wide record of what is running.
  mirrorInflight(downloadKey('llm'), () => downloading)
  mirrorInflight(downloadKey('embedding'), () => embeddingDownloading)
  mirrorInflight(downloadKey('reranker'), () => rerankerDownloading)
  mirrorInflight(downloadKey('glm-ocr'), () => glmOcrDownloading)
  mirrorInflight(downloadKey('paddle-vl'), () => paddleVlDownloading)
  mirrorInflight(downloadKey('ppocr-v6'), () => ppocrV6Downloading)
  mirrorInflight(downloadKey('qwen-correct'), () => qwenDownloading)
  mirrorInflight(downloadKey('llama-server'), () => llamaServerDownloading)
  mirrorInflight(downloadKey('parakeet'), () => parakeetDownloading)
  if (LOCAL_ML) registerModelDownloads(Object.keys(DOWNLOAD_SCOPES))

  // Save state
  let saving = $state(false)
  let saveFeedback = $state<{ tone: 'success' | 'error'; text: string } | null>(null)

  // Unsaved-changes guard: baseline snapshot captured after load/save.
  let savedSnapshot = $state<string | null>(null)
  let showDiscardConfirm = $state(false)

  // A custom server no longer takes over any flow: each task names its own
  // provider, so the mode sentences name the engine only.
  const currentModeDescription = $derived(
    LOCAL_ML && llmMode === 'local'
      ? t('settings.llmMode.local.summary')
      : LOCAL_ML && llmMode === 'auto'
        ? t('settings.llmMode.auto.summary')
        : t('settings.llmMode.openrouter.summary')
  )

  let currentSttModeDescription = $derived(
    sttMode === 'local'
      ? t('settings.sttMode.local.summary')
      : sttMode === 'assemblyai'
        ? t('settings.sttMode.assemblyai.summary')
        : t('settings.sttMode.auto.summary')
  )

  let currentOcrhModeDescription = $derived(
    ocrhMode === 'local'
      ? t('settings.ocrhMode.local.summary')
      : ocrhMode === 'glm_ocr'
        ? t('settings.ocrhMode.glm_ocr.summary')
        : t('settings.ocrhMode.auto.summary')
  )

  const currentSnapshot = $derived(
    buildSettingsSnapshot({
      apiKey,
      model,
      embeddingModel,
      embeddingProvider,
      localEmbeddingModelDir,
      openaiCompatibleBaseUrl,
      llmMode,
      sttMode,
      sttLocalEngine,
      sttLocalDiarize,
      ocrhMode,
      ocrhLocalEngine,
      ocrlProfile,
      ocrLayoutThreshold: normalizeLayoutThreshold(ocrLayoutThreshold),
      localModelSourceUrl,
      localModelFilename,
      assemblyAiApiKey,
      assemblyAiCollectionSpeakerLabels,
      glmOcrApiKey,
      zoteroApiKey,
      enabledApis,
      ocrCorrectionPrompt,
      summaryPrompt,
      nerPrompt,
      tripletsPrompt,
      modelParamsByFlow,
      ragModel,
      ragRerankerModel,
      ragParams,
      agentParams,
      helpParams,
      modelCustom,
      modelParamsCustomByFlow,
      ragCustomModel,
      helpCustomModel,
      openrouterEnabled,
      customServerEnabled,
      flowProviders,
    })
  )
  // Phase-1 stored engines values (see loadInitialSettings): the dirty
  // baseline while the full load is pending, and the engines fields of the
  // saved snapshot once it lands.
  let storedEnginesBaseline: Pick<
    SettingsSnapshotInput,
    | 'embeddingProvider'
    | 'llmMode'
    | 'sttMode'
    | 'sttLocalEngine'
    | 'sttLocalDiarize'
    | 'ocrhMode'
    | 'ocrhLocalEngine'
    | 'ocrlProfile'
    | 'ocrLayoutThreshold'
  > | null = $state(null)
  // While the full load is pending (`savedSnapshot === null`) the engines
  // panel is already interactive, so an edit there must count as dirty —
  // otherwise leaving Settings before the load completes would discard it
  // silently. The phase-1 stored values are the baseline until the real one
  // lands; afterwards the saved snapshot (built with those same values)
  // agrees with this check, so it adds nothing and contradicts nothing.
  const enginesDirtyBeforeLoad = $derived.by(() => {
    const baseline = storedEnginesBaseline
    // Only while the full load is pending: afterwards the saved snapshot owns
    // dirtiness, and this stale baseline would keep a saved change dirty.
    if (baseline === null || savedSnapshot !== null) return false
    return (
      embeddingProvider !== baseline.embeddingProvider ||
      llmMode !== baseline.llmMode ||
      sttMode !== baseline.sttMode ||
      sttLocalEngine !== baseline.sttLocalEngine ||
      sttLocalDiarize !== baseline.sttLocalDiarize ||
      ocrhMode !== baseline.ocrhMode ||
      ocrhLocalEngine !== baseline.ocrhLocalEngine ||
      ocrlProfile !== baseline.ocrlProfile ||
      normalizeLayoutThreshold(ocrLayoutThreshold) !== baseline.ocrLayoutThreshold
    )
  })
  const isDirty = $derived(
    hasUnsavedSettingsChanges(savedSnapshot, currentSnapshot) || enginesDirtyBeforeLoad
  )
  // S1: the engines panel renders from the bulk settings read alone,
  // before the model probes below land. Save, dirty tracking and badges
  // still wait for the full load (`settingsLoaded`), so nothing is saved
  // or marked dirty from defaults and no badge flips from a probe default.
  let enginesSettingsReady = $state(false)
  const settingsLoaded = $derived(savedSnapshot !== null)
  const SETTINGS_BACKED_TABS: readonly SettingsTab[] = [
    'api',
    'engines',
    'localModels',
    'prompts',
    'modelParams',
    'ragParams',
    'agentParams',
  ]
  // The snapshot exists only once the saved values have loaded. Until then
  // every field holds its default, so settings-backed tabs stay hidden and
  // saving stays off — except the engines tab, which renders once the bulk
  // read applied its values (see above): a badge read before the load said
  // "Modelo no encontrado" for a model that was there, and a save would
  // have written the defaults over the user's settings.
  const waitingForSettings = $derived(
    SETTINGS_BACKED_TABS.includes(activeTab) &&
      (activeTab === 'engines' ? !enginesSettingsReady : !settingsLoaded)
  )

  const activeLocale = $derived($locale)

  onDestroy(() => {
    destroyed = true
    unsubDeps()
    downloadUnlisteners.forEach((fn) => fn())
    downloadUnlisteners = []
  })

  onMount(() => {
    void loadInitialSettings()
    void registerDownloadListeners()
    // Lazy-load the Pro-only DependenciasTab. The `if (LOCAL_ML)` body is dead
    // code under the API-only build (LOCAL_ML folds to false), so the dynamic
    // import() — and DependenciasTab's whole transitive graph — is dropped.
    if (LOCAL_ML) {
      void import('./DependenciasTab.svelte').then((m) => {
        DependenciasTab = m.default
      })
    }
    // Deep link from a statusbar or Home shortcut (sync, batch): open that tab
    // without touching saved preferences. The request is consumed once, so a
    // later plain visit opens the default tab; the batch to open travels
    // separately through `batchStore.requestFocus` to the batch tab.
    const unsubscribeTabRequest = onSettingsTabRequest((tab) => {
      activeTab = tab
    })
    // Escape must not silently discard unsaved edits: when dirty, ask for
    // confirmation instead of navigating back.
    const cleanupEscape = registerEscapeInterceptor(() => {
      if (!isDirty) return false
      pendingLeave = null
      showDiscardConfirm = true
      return true
    })
    // Leaving through the top bar, a shortcut or another section must not
    // drop unsaved edits either: hold the move and ask, as Escape does.
    navigation.setLeaveGuard((proceed) => {
      if (!isDirty || discarding) return false
      pendingLeave = proceed
      showDiscardConfirm = true
      return true
    })
    return () => {
      unsubscribeTabRequest()
      cleanupEscape()
      navigation.setLeaveGuard(null)
    }
  })

  /** The navigation held by the leave guard; null means Escape (go back). */
  let pendingLeave: (() => void) | null = null
  let discarding = false

  function handleDiscardConfirm() {
    showDiscardConfirm = false
    const proceed = pendingLeave
    pendingLeave = null
    discarding = true
    try {
      if (proceed) proceed()
      else navigation.back()
    } finally {
      discarding = false
    }
  }

  function handleDiscardCancel() {
    showDiscardConfirm = false
    pendingLeave = null
  }

  async function loadInitialSettings() {
    loadSettingsError = null
    enginesSettingsReady = false
    storedEnginesBaseline = null

    try {
      // S2: one bulk read replaces the 22 serialized `settingsGet` calls —
      // one IPC round trip and one backend connection acquisition, with the
      // same values, defaults handling and secret markers per key.
      const stored = await settingsGetMany([
        SETTINGS_KEYS.OPENROUTER_API_KEY,
        SETTINGS_KEYS.OPENROUTER_MODEL,
        SETTINGS_KEYS.EMBEDDING_PROVIDER,
        SETTINGS_KEYS.OPENROUTER_EMBEDDING_MODEL,
        SETTINGS_KEYS.LOCAL_EMBEDDING_MODEL_DIR,
        SETTINGS_KEYS.OPENAI_COMPATIBLE_BASE_URL,
        SETTINGS_KEYS.OPENROUTER_ENABLED,
        SETTINGS_KEYS.OPENAI_COMPATIBLE_ENABLED,
        SETTINGS_KEYS.LLM_MODE,
        SETTINGS_KEYS.STT_MODE,
        SETTINGS_KEYS.STT_LOCAL_ENGINE,
        SETTINGS_KEYS.STT_LOCAL_DIARIZE,
        SETTINGS_KEYS.OCRH_MODE,
        SETTINGS_KEYS.OCRH_LOCAL_ENGINE,
        SETTINGS_KEYS.OCRL_PROFILE,
        SETTINGS_KEYS.OCR_LAYOUT_THRESHOLD,
        SETTINGS_KEYS.ASSEMBLYAI_API_KEY,
        SETTINGS_KEYS.ASSEMBLYAI_SPEAKER_LABELS,
        SETTINGS_KEYS.GLM_OCR_API_KEY,
        SETTINGS_KEYS.ZOTERO_API_KEY,
        SETTINGS_KEYS.OCR_CORRECTION_PROMPT,
        SETTINGS_KEYS.SUMMARY_PROMPT,
        SETTINGS_KEYS.NER_PROMPT,
        SETTINGS_KEYS.TRIPLETS_PROMPT,
        // ENT-004b: one explicit provider pin per flow.
        ...(Object.keys(MODEL_FIELDS) as ModelFieldId[]).map((flow) => providerKeyFor(flow)),
      ])
      const storedKey = stored[SETTINGS_KEYS.OPENROUTER_API_KEY] ?? null
      const storedModel = stored[SETTINGS_KEYS.OPENROUTER_MODEL] ?? null
      const storedEmbeddingProvider = stored[SETTINGS_KEYS.EMBEDDING_PROVIDER] ?? null
      const storedEmbeddingModel = stored[SETTINGS_KEYS.OPENROUTER_EMBEDDING_MODEL] ?? null
      const storedLocalEmbeddingModelDir = stored[SETTINGS_KEYS.LOCAL_EMBEDDING_MODEL_DIR] ?? null
      const storedOpenaiCompatibleBaseUrl = stored[SETTINGS_KEYS.OPENAI_COMPATIBLE_BASE_URL] ?? null
      const storedMode = stored[SETTINGS_KEYS.LLM_MODE] ?? null
      const storedSttMode = stored[SETTINGS_KEYS.STT_MODE] ?? null
      const storedSttLocalEngine = stored[SETTINGS_KEYS.STT_LOCAL_ENGINE] ?? null
      const storedSttLocalDiarize = stored[SETTINGS_KEYS.STT_LOCAL_DIARIZE] ?? null
      const storedOcrhMode = stored[SETTINGS_KEYS.OCRH_MODE] ?? null
      const storedOcrhLocalEngine = stored[SETTINGS_KEYS.OCRH_LOCAL_ENGINE] ?? null
      const storedOcrlProfile = stored[SETTINGS_KEYS.OCRL_PROFILE] ?? null
      const storedOcrLayoutThreshold = stored[SETTINGS_KEYS.OCR_LAYOUT_THRESHOLD] ?? null
      const storedAssemblyAiKey = stored[SETTINGS_KEYS.ASSEMBLYAI_API_KEY] ?? null
      const storedAssemblyAiSpeakerLabels = stored[SETTINGS_KEYS.ASSEMBLYAI_SPEAKER_LABELS] ?? null
      const storedGlmOcrKey = stored[SETTINGS_KEYS.GLM_OCR_API_KEY] ?? null
      const storedZoteroKey = stored[SETTINGS_KEYS.ZOTERO_API_KEY] ?? null
      const storedOcrCorrectionPrompt = stored[SETTINGS_KEYS.OCR_CORRECTION_PROMPT] ?? null
      const storedSummaryPrompt = stored[SETTINGS_KEYS.SUMMARY_PROMPT] ?? null
      const storedNerPrompt = stored[SETTINGS_KEYS.NER_PROMPT] ?? null
      const storedTripletsPrompt = stored[SETTINGS_KEYS.TRIPLETS_PROMPT] ?? null
      // ENT-004b: the two master switches (absent means on) and the stored
      // per-flow pins. A flow without a pin keeps the legacy URL rule.
      openrouterEnabled = parseEnabledSwitch(stored[SETTINGS_KEYS.OPENROUTER_ENABLED])
      customServerEnabled = parseEnabledSwitch(stored[SETTINGS_KEYS.OPENAI_COMPATIBLE_ENABLED])
      flowProviders = {}
      for (const flow of Object.keys(MODEL_FIELDS) as ModelFieldId[]) {
        const pin = parseFlowProvider(stored[providerKeyFor(flow)] ?? null)
        if (pin) flowProviders[flow] = pin
      }
      // S1: the engines panel's values come from the bulk read alone — apply
      // them here so Motores renders before the model probes below resolve.
      // Save, dirty tracking and badges still wait for `savedSnapshot`, so
      // an edit made in the meantime is applied on top of stored values and
      // never silently absorbed into the baseline.
      if (storedOpenaiCompatibleBaseUrl) openaiCompatibleBaseUrl = storedOpenaiCompatibleBaseUrl
      if (storedEmbeddingProvider === 'api' || storedEmbeddingProvider === 'local') {
        embeddingProvider = storedEmbeddingProvider
      }
      if (storedMode) llmMode = storedMode as LlmMode
      if (storedSttMode) sttMode = storedSttMode as SttMode
      if (storedSttLocalEngine === 'parakeet' || storedSttLocalEngine === 'whisper') {
        sttLocalEngine = storedSttLocalEngine
      }
      sttLocalDiarize = storedSttLocalDiarize === 'true'
      if (storedOcrhMode) ocrhMode = storedOcrhMode as OcrhMode
      if (
        storedOcrhLocalEngine === 'auto' ||
        storedOcrhLocalEngine === 'glm_ocr' ||
        storedOcrhLocalEngine === 'paddle_vl'
      ) {
        ocrhLocalEngine = storedOcrhLocalEngine
      }
      if (storedOcrlProfile === 'v5_latin' || storedOcrlProfile === 'v6_tiny') {
        ocrlProfile = storedOcrlProfile
      }
      ocrLayoutThreshold = normalizeLayoutThreshold(storedOcrLayoutThreshold)
      // The Lite normalization only rewrites state, so it can run here:
      // nothing between this point and its old place at the end of the load
      // reads these values, and the engines baseline below must capture the
      // normalized values, not the raw stored ones.
      normalizeRemoteModesForCapabilities()
      // Dirty-baseline for S1: the stored engines values, captured
      // synchronously before any user edit can interleave. The saved
      // snapshot is built with these, so an edit made while the probes are
      // pending reads as dirty instead of being absorbed into the baseline.
      storedEnginesBaseline = {
        embeddingProvider,
        llmMode,
        sttMode,
        sttLocalEngine,
        sttLocalDiarize,
        ocrhMode,
        ocrhLocalEngine,
        ocrlProfile,
        ocrLayoutThreshold: normalizeLayoutThreshold(ocrLayoutThreshold),
      }
      enginesSettingsReady = true
      const [
        modelInfo,
        embeddingModelInfo,
        rerankerModelInfo,
        glmOcrModelInfo,
        paddleVlModelInfo,
        ppocrV6ModelInfo,
        qwenModelInfo,
        parakeetInfo,
      ] = await Promise.all([
        llmLocalModelInfo().catch(() => null),
        embeddingLocalModelInfo().catch(() => null),
        rerankerLocalModelInfo().catch(() => null),
        glmOcrLocalInfo().catch(() => null),
        paddleVlLocalInfo().catch(() => null),
        ppocrV6LocalInfo().catch(() => null),
        qwenCorrectionLocalInfo().catch(() => null),
        parakeetModelInfo().catch(() => null),
      ])
      const settingsMap = new Map((await settingsGetAll()).map((entry) => [entry.key, entry.value]))

      if (storedKey?.startsWith(SECRET_REF_PREFIX)) {
        apiKey = ''
        maskedApiKey = t('settings.keyStoredInCredentialManager')
      } else if (storedKey?.startsWith(LEGACY_REF_PREFIX)) {
        apiKey = ''
        maskedApiKey = t('settings.keyStoredLegacyPlaintext')
      } else if (storedKey) {
        apiKey = storedKey
        maskedApiKey = maskKey(storedKey)
      }
      if (storedModel) model = storedModel
      if (storedEmbeddingModel) embeddingModel = storedEmbeddingModel
      if (
        storedLocalEmbeddingModelDir &&
        !isLegacyLocalEmbeddingModelDir(storedLocalEmbeddingModelDir)
      ) {
        localEmbeddingModelDir = storedLocalEmbeddingModelDir
      }
      // S1: the engines values (llm/stt/ocrh modes, ocrl profile, layout
      // threshold) were already applied from the bulk read before the
      // probes, so Motores could render early — they are not re-applied
      // here and an edit made in the meantime is never clobbered.
      if (storedAssemblyAiKey?.startsWith(SECRET_REF_PREFIX)) {
        assemblyAiApiKey = ''
        maskedAssemblyAiApiKey = t('settings.keyStoredInCredentialManager')
      } else if (storedAssemblyAiKey?.startsWith(LEGACY_REF_PREFIX)) {
        assemblyAiApiKey = ''
        maskedAssemblyAiApiKey = t('settings.keyStoredLegacyPlaintext')
      } else if (storedAssemblyAiKey) {
        assemblyAiApiKey = storedAssemblyAiKey
        maskedAssemblyAiApiKey = maskKey(storedAssemblyAiKey, 5)
      }
      assemblyAiCollectionSpeakerLabels = parseEnabledByDefault(storedAssemblyAiSpeakerLabels)
      if (storedGlmOcrKey?.startsWith(SECRET_REF_PREFIX)) {
        glmOcrApiKey = ''
        maskedGlmOcrApiKey = t('settings.keyStoredInCredentialManager')
      } else if (storedGlmOcrKey?.startsWith(LEGACY_REF_PREFIX)) {
        glmOcrApiKey = ''
        maskedGlmOcrApiKey = t('settings.keyStoredLegacyPlaintext')
      } else if (storedGlmOcrKey) {
        glmOcrApiKey = storedGlmOcrKey
        maskedGlmOcrApiKey = maskKey(storedGlmOcrKey, 0)
      }
      if (storedZoteroKey?.startsWith(SECRET_REF_PREFIX)) {
        zoteroApiKey = ''
        maskedZoteroApiKey = t('settings.keyStoredInCredentialManager')
      } else if (storedZoteroKey?.startsWith(LEGACY_REF_PREFIX)) {
        zoteroApiKey = ''
        maskedZoteroApiKey = t('settings.keyStoredLegacyPlaintext')
      } else if (storedZoteroKey) {
        zoteroApiKey = storedZoteroKey
        maskedZoteroApiKey = maskKey(storedZoteroKey, 0)
      }
      localModel = modelInfo
      localAvailable = modelInfo?.available ?? false
      localModelSourceUrl = modelInfo?.source_url ?? ''
      localModelFilename = modelInfo?.filename ?? ''
      localEmbeddingModel = embeddingModelInfo
      localRerankerModel = rerankerModelInfo
      glmOcrLocal = glmOcrModelInfo
      paddleVlLocal = paddleVlModelInfo
      ppocrV6Local = ppocrV6ModelInfo
      if (ppocrV6Local?.installed) ppocrV6Downloading = false
      qwenLocal = qwenModelInfo
      // A two-file download that finished while the user was elsewhere.
      if (glmOcrLocal?.model_present && glmOcrLocal?.mmproj_present) glmOcrDownloading = false
      if (paddleVlLocal?.model_present && paddleVlLocal?.mmproj_present) paddleVlDownloading = false
      if (qwenLocal?.model_present && qwenLocal?.mmproj_present) qwenDownloading = false
      parakeetModel = parakeetInfo
      parakeetDownloading = parakeetInfo?.downloading ?? false
      ocrCorrectionPrompt = storedOcrCorrectionPrompt?.trim() || DEFAULT_PROMPTS.ocrCorrectionPrompt
      summaryPrompt = storedSummaryPrompt?.trim() || DEFAULT_PROMPTS.summaryPrompt
      nerPrompt = storedNerPrompt?.trim() || DEFAULT_PROMPTS.nerPrompt
      tripletsPrompt = storedTripletsPrompt?.trim() || DEFAULT_PROMPTS.tripletsPrompt
      const effectiveGlobalModel = storedModel?.trim() || null
      modelCustom = settingsMap.get(SETTINGS_KEYS.OPENROUTER_MODEL_CUSTOM_SERVER)?.trim() ?? ''
      for (const flow of MODEL_PARAM_FLOWS) {
        modelParamsByFlow[flow.id] = readModelParamsFromSettings(
          settingsMap,
          flow.id,
          effectiveGlobalModel
        )
        const customKey = MODEL_PARAM_KEYS[flow.id].custom
        modelParamsCustomByFlow[flow.id] = customKey
          ? (settingsMap.get(customKey)?.trim() ?? '')
          : ''
      }
      ragParams = readRagParamsFromSettings(settingsMap)
      ragModel = readRagModelFromSettings(settingsMap, effectiveGlobalModel)
      ragCustomModel = settingsMap.get(SETTINGS_KEYS.RAG_MODEL_CUSTOM_SERVER)?.trim() ?? ''
      {
        const stored = settingsMap.get(SETTINGS_KEYS.RAG_REASONING)?.trim()
        ragReasoning = isReasoningChoice(stored) ? stored : DEFAULT_RAG_REASONING
      }
      ragRerankerModel =
        settingsMap.get(SETTINGS_KEYS.RAG_RERANKER_MODEL)?.trim() || DEFAULT_RAG_RERANKER_MODEL
      helpParams = readHelpParamsFromSettings(settingsMap, effectiveGlobalModel)
      helpCustomModel = settingsMap.get(SETTINGS_KEYS.HELP_MODEL_CUSTOM_SERVER)?.trim() ?? ''
      await loadAgentParameters(settingsMap)
      for (const provider of Object.keys(enabledApis) as ClearableKey[]) {
        enabledApis[provider] = settingsMap.get(disabledApiSetting(provider)) !== '1'
      }
      savedEnabledApis = { ...enabledApis }
      // The baseline reflects the stored values: an edit made while the
      // probes were pending must read as dirty, never as already saved.
      savedSnapshot = buildSettingsSnapshot({
        ...(JSON.parse(currentSnapshot) as SettingsSnapshotInput),
        ...storedEnginesBaseline,
      })
    } catch (e) {
      loadSettingsError = e instanceof Error ? e.message : String(e)
    }
  }

  async function registerDownloadListeners() {
    // Listen to local model download events (Pro-only local inference wiring).
    // These events never fire under the API-only build — skip the dead listeners.
    if (!LOCAL_ML) return
    try {
      const registered = await registerListeners(
        [
          () =>
            listen<LlmDownloadProgressPayload>('llm:download_progress', (event) => {
              if (destroyed) return
              downloading = true
              downloadPct = event.payload.pct
              downloadError = null
            }),
          () =>
            listen<LlmDownloadCompletePayload>('llm:download_complete', async () => {
              if (destroyed) return
              downloading = false
              downloadPct = 100
              downloadError = null
              localModel = await llmLocalModelInfo().catch(() => null)
              localAvailable = localModel?.available ?? false
            }),
          () =>
            listen<LlmDownloadErrorPayload>('llm:download_error', (event) => {
              if (destroyed) return
              downloading = false
              downloadPct = 0
              downloadError = event.payload.error
            }),
          () =>
            listen<EmbeddingDownloadProgressPayload>('embedding:download_progress', (event) => {
              if (destroyed) return
              embeddingDownloading = true
              embeddingDownloadPct = event.payload.pct
              embeddingDownloadFile = event.payload.file
              embeddingDownloadError = null
            }),
          () =>
            listen<EmbeddingDownloadCompletePayload>('embedding:download_complete', async () => {
              if (destroyed) return
              embeddingDownloading = false
              embeddingDownloadPct = 100
              embeddingDownloadFile = ''
              embeddingDownloadError = null
              localEmbeddingModel = await embeddingLocalModelInfo().catch(() => null)
            }),
          () =>
            listen<EmbeddingDownloadErrorPayload>('embedding:download_error', (event) => {
              if (destroyed) return
              embeddingDownloading = false
              embeddingDownloadPct = 0
              embeddingDownloadFile = ''
              embeddingDownloadError = event.payload.error
            }),
          () =>
            listen<RerankerDownloadProgressPayload>('reranker:download_progress', (event) => {
              if (destroyed) return
              rerankerDownloading = true
              rerankerDownloadPct = event.payload.pct
              rerankerDownloadFile = event.payload.file
              rerankerDownloadError = null
            }),
          () =>
            listen<RerankerDownloadCompletePayload>('reranker:download_complete', async () => {
              if (destroyed) return
              rerankerDownloading = false
              rerankerDownloadPct = 100
              rerankerDownloadFile = ''
              rerankerDownloadError = null
              localRerankerModel = await rerankerLocalModelInfo().catch(() => null)
            }),
          () =>
            listen<RerankerDownloadErrorPayload>('reranker:download_error', (event) => {
              if (destroyed) return
              rerankerDownloading = false
              rerankerDownloadPct = 0
              rerankerDownloadFile = ''
              rerankerDownloadError = event.payload.error
            }),
          () =>
            listen<GlmOcrDownloadProgressPayload>('glm-ocr:download_progress', (event) => {
              if (destroyed) return
              glmOcrDownloading = true
              glmOcrDownloadPct = event.payload.pct
              glmOcrDownloadError = null
            }),
          () =>
            listen<GlmOcrDownloadCompletePayload>('glm-ocr:download_complete', async () => {
              if (destroyed) return
              glmOcrLocal = await glmOcrLocalInfo().catch(() => null)
              // Two files download in sequence with one `complete` each; stop
              // the spinner only when both are on disk.
              if (glmOcrLocal?.model_present && glmOcrLocal?.mmproj_present) {
                glmOcrDownloading = false
                glmOcrDownloadPct = 100
              }
              glmOcrDownloadError = null
            }),
          () =>
            listen<GlmOcrDownloadErrorPayload>('glm-ocr:download_error', (event) => {
              glmOcrDownloadPct = 0
              glmOcrDownloadError = event.payload.error
            }),
          () =>
            listen<GlmOcrDownloadProgressPayload>('ppocr-v6:download_progress', (event) => {
              if (destroyed) return
              ppocrV6Downloading = true
              ppocrV6DownloadPct = event.payload.pct
              ppocrV6DownloadError = null
            }),
          () =>
            listen<GlmOcrDownloadCompletePayload>('ppocr-v6:download_complete', async () => {
              if (destroyed) return
              ppocrV6Local = await ppocrV6LocalInfo().catch(() => null)
              // Three files download in sequence with one `complete` each; stop
              // the spinner only when all of them are on disk.
              if (ppocrV6Local?.installed) {
                ppocrV6Downloading = false
                ppocrV6DownloadPct = 100
              }
              ppocrV6DownloadError = null
            }),
          () =>
            listen<GlmOcrDownloadErrorPayload>('ppocr-v6:download_error', async (event) => {
              if (destroyed) return
              ppocrV6Downloading = false
              ppocrV6DownloadPct = 0
              ppocrV6DownloadError = event.payload.error
              ppocrV6Local = await ppocrV6LocalInfo().catch(() => null)
            }),
          () =>
            listen<GlmOcrDownloadProgressPayload>('paddle-vl:download_progress', (event) => {
              if (destroyed) return
              paddleVlDownloading = true
              paddleVlDownloadPct = event.payload.pct
              paddleVlDownloadError = null
            }),
          () =>
            listen<GlmOcrDownloadCompletePayload>('paddle-vl:download_complete', async () => {
              if (destroyed) return
              paddleVlLocal = await paddleVlLocalInfo().catch(() => null)
              // Two files download in sequence with one `complete` each; stop
              // the spinner only when both are on disk.
              if (paddleVlLocal?.model_present && paddleVlLocal?.mmproj_present) {
                paddleVlDownloading = false
                paddleVlDownloadPct = 100
              }
              paddleVlDownloadError = null
            }),
          () =>
            listen<GlmOcrDownloadErrorPayload>('paddle-vl:download_error', async (event) => {
              if (destroyed) return
              paddleVlDownloading = false
              paddleVlDownloadPct = 0
              paddleVlDownloadError = event.payload.error
              // A file that failed its checksum was removed: show it missing.
              paddleVlLocal = await paddleVlLocalInfo().catch(() => null)
            }),
          () =>
            listen<QwenCorrectionDownloadProgressPayload>(
              'qwen-correct:download_progress',
              (event) => {
                if (destroyed) return
                qwenDownloading = true
                qwenDownloadPct = event.payload.pct
                qwenDownloadError = null
              }
            ),
          () =>
            listen<QwenCorrectionDownloadCompletePayload>(
              'qwen-correct:download_complete',
              async () => {
                if (destroyed) return
                qwenLocal = await qwenCorrectionLocalInfo().catch(() => null)
                // Two files download in sequence with one `complete` each; stop
                // the spinner only when both are on disk.
                if (qwenLocal?.model_present && qwenLocal?.mmproj_present) {
                  qwenDownloading = false
                  qwenDownloadPct = 100
                }
                qwenDownloadError = null
              }
            ),
          () =>
            listen<QwenCorrectionDownloadErrorPayload>('qwen-correct:download_error', (event) => {
              if (destroyed) return
              qwenDownloading = false
              qwenDownloadPct = 0
              qwenDownloadError = event.payload.error
            }),
          () =>
            listen<GlmOcrDownloadProgressPayload>('llama-server:download_progress', (event) => {
              if (destroyed) return
              llamaServerDownloading = true
              llamaServerDownloadPct = event.payload.pct
              llamaServerDownloadError = null
            }),
          () =>
            listen<GlmOcrDownloadCompletePayload>('llama-server:download_complete', async () => {
              if (destroyed) return
              // One server serves every local model card.
              ;[glmOcrLocal, paddleVlLocal, qwenLocal] = await Promise.all([
                glmOcrLocalInfo().catch(() => null),
                paddleVlLocalInfo().catch(() => null),
                qwenCorrectionLocalInfo().catch(() => null),
              ])
              llamaServerDownloading = false
              llamaServerDownloadPct = 100
              llamaServerDownloadError = null
            }),
          () =>
            listen<GlmOcrDownloadErrorPayload>('llama-server:download_error', (event) => {
              if (destroyed) return
              llamaServerDownloading = false
              llamaServerDownloadPct = 0
              llamaServerDownloadError = event.payload.error
            }),
          () =>
            listen<ParakeetDownloadProgressPayload>('parakeet:download_progress', (event) => {
              if (destroyed) return
              parakeetDownloading = true
              parakeetDownloadPct = event.payload.pct
              parakeetDownloadError = null
            }),
          () =>
            listen('parakeet:download_complete', async () => {
              if (destroyed) return
              parakeetModel = await parakeetModelInfo().catch(() => null)
              parakeetDownloading = false
              parakeetDownloadPct = 100
              parakeetDownloadError = null
            }),
          () =>
            listen<ParakeetDownloadErrorPayload>('parakeet:download_error', async (event) => {
              if (destroyed) return
              parakeetDownloading = false
              parakeetDownloadError = event.payload.error
              parakeetModel = await parakeetModelInfo().catch(() => null)
            }),
        ],
        () => destroyed
      )
      downloadUnlisteners.push(...registered)
    } catch (e) {
      // Best-effort wiring: the helper already released what had landed, and
      // the view stays usable without download feedback.
      console.error('[SettingsView] Failed to register download listeners:', e)
    }
  }

  function maskKey(key: string, prefixLength = 4): string {
    const trimmed = key.trim()
    if (!trimmed) return ''
    if (trimmed.length <= prefixLength + 4) return '*'.repeat(trimmed.length)
    return `${trimmed.slice(0, prefixLength)}****...****${trimmed.slice(-4)}`
  }

  function parseEnabledByDefault(value: string | null): boolean {
    const normalized = value?.trim().toLowerCase()
    if (!normalized) return true
    return !['0', 'false', 'no', 'off'].includes(normalized)
  }

  function normalizeRemoteModesForCapabilities() {
    if (LOCAL_ML) return
    llmMode = DEFAULT_LLM_MODE
    embeddingProvider = DEFAULT_EMBEDDING_PROVIDER
    sttMode = DEFAULT_STT_MODE
    sttLocalEngine = DEFAULT_STT_LOCAL_ENGINE
    sttLocalDiarize = false
    ocrhMode = DEFAULT_OCRH_MODE
  }

  // Los params numéricos viajan como TEXTO a Rust (str::parse): solo se acepta
  // lo que Rust puede parsear — enteros planos y decimales planos (sin '12.0'
  // para enteros, sin notación '1e3' ni '0x10'). Number() de JS es más laxo.
  const INTEGER_TEXT_PATTERN = /^[+-]?\d+$/
  const DECIMAL_TEXT_PATTERN = /^[+-]?(\d+(\.\d+)?|\.\d+)$/

  function validNumberText(value: string | null, min: number, max: number): string | null {
    const trimmed = value?.trim()
    if (!trimmed || !DECIMAL_TEXT_PATTERN.test(trimmed)) return null
    const parsed = Number(trimmed)
    return Number.isFinite(parsed) && parsed >= min && parsed <= max ? trimmed : null
  }

  function validIntegerText(value: string | null, min: number, max: number): string | null {
    const trimmed = value?.trim()
    if (!trimmed || !INTEGER_TEXT_PATTERN.test(trimmed)) return null
    const parsed = Number(trimmed)
    return Number.isInteger(parsed) && parsed >= min && parsed <= max ? trimmed : null
  }

  /** Canonicaliza texto numérico ya validado ('007' → '7', '.5' → '0.5'); vacío queda vacío. */
  function normalizedNumericText(value: string): string {
    const trimmed = value.trim()
    return trimmed ? String(Number(trimmed)) : ''
  }

  function readModelParamsFromSettings(
    settingsMap: Map<string, string>,
    flow: ModelParamFlow,
    effectiveGlobalModel: string | null
  ): EditableModelParams {
    const keys = MODEL_PARAM_KEYS[flow]
    const defaults = DEFAULT_MODEL_PARAMS_BY_FLOW[flow]
    const stored = (key: string | undefined) => (key ? (settingsMap.get(key) ?? null) : null)
    const [minTokens, maxTokens] = maxTokensRange(flow)
    // The writing agent has its own default model, not the general one.
    const inheritedModel = flow === 'writingAgent' ? null : effectiveGlobalModel
    return {
      model: settingsMap.get(keys.model)?.trim() || inheritedModel || defaults.model,
      temperature: validNumberText(stored(keys.temperature), 0, 2) ?? defaults.temperature,
      maxTokens:
        validIntegerText(stored(keys.maxTokens), minTokens, maxTokens) ?? defaults.maxTokens,
      topP: validNumberText(stored(keys.topP), 0, 1) ?? defaults.topP,
      topK: validIntegerText(stored(keys.topK), 0, 1000) ?? defaults.topK,
      presencePenalty:
        validNumberText(stored(keys.presencePenalty), -2, 2) ?? defaults.presencePenalty,
      frequencyPenalty:
        validNumberText(stored(keys.frequencyPenalty), -2, 2) ?? defaults.frequencyPenalty,
      stopSequences: stored(keys.stopSequences) ?? defaults.stopSequences,
      reasoning: (() => {
        const stored = settingsMap.get(keys.reasoning)?.trim()
        return isReasoningChoice(stored) ? stored : defaults.reasoning
      })(),
    }
  }

  function validateModelParams(): string | null {
    for (const flow of MODEL_PARAM_FLOWS) {
      const params = modelParamsByFlow[flow.id]
      const [minTokens, maxTokens] = maxTokensRange(flow.id)
      const checks: Array<[string, string, (value: string) => boolean]> = [
        ['model', params.model, (value) => value.trim().length > 0],
        ['temperature', params.temperature, (value) => validNumberText(value, 0, 2) !== null],
        [
          'maxTokens',
          params.maxTokens,
          (value) => validIntegerText(value, minTokens, maxTokens) !== null,
        ],
      ]
      if (!flow.agent)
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
      const invalid = checks.find(([_, value, isValid]) => !isValid(value))
      if (invalid)
        return t('settings.modelParams.invalidParam', {
          flow: flowLabel(flow.id),
          param: invalid[0],
        })
      const stopSequenceCount = params.stopSequences
        .split('\n')
        .map((value) => value.trim())
        .filter(Boolean).length
      if (!flow.agent && stopSequenceCount > 4) {
        return t('settings.modelParams.invalidParam', {
          flow: flowLabel(flow.id),
          param: 'stopSequences',
        })
      }
    }
    return null
  }

  function readRagParamsFromSettings(settingsMap: Map<string, string>): EditableRagParams {
    const keys = RAG_PARAM_KEYS
    return {
      topK: validIntegerText(settingsMap.get(keys.topK) ?? null, 1, 20) ?? DEFAULT_RAG_PARAMS.topK,
      minSimilarity:
        validNumberText(settingsMap.get(keys.minSimilarity) ?? null, 0, 1) ??
        DEFAULT_RAG_PARAMS.minSimilarity,
      candidatesPerLeg:
        validIntegerText(settingsMap.get(keys.candidatesPerLeg) ?? null, 4, 200) ??
        DEFAULT_RAG_PARAMS.candidatesPerLeg,
      fusionCandidateLimit:
        validIntegerText(settingsMap.get(keys.fusionCandidateLimit) ?? null, 4, 200) ??
        DEFAULT_RAG_PARAMS.fusionCandidateLimit,
      rerankDepth:
        validIntegerText(settingsMap.get(keys.rerankDepth) ?? null, 1, 200) ??
        DEFAULT_RAG_PARAMS.rerankDepth,
      rrfK: validIntegerText(settingsMap.get(keys.rrfK) ?? null, 1, 500) ?? DEFAULT_RAG_PARAMS.rrfK,
      snippetMaxChars:
        validIntegerText(settingsMap.get(keys.snippetMaxChars) ?? null, 200, 8000) ??
        DEFAULT_RAG_PARAMS.snippetMaxChars,
      passageMaxChars:
        validIntegerText(settingsMap.get(keys.passageMaxChars) ?? null, 800, 12000) ??
        DEFAULT_RAG_PARAMS.passageMaxChars,
      contextMaxChars:
        validIntegerText(settingsMap.get(keys.contextMaxChars) ?? null, 1000, 350000) ??
        DEFAULT_RAG_PARAMS.contextMaxChars,
      historyTurns:
        validIntegerText(settingsMap.get(keys.historyTurns) ?? null, 0, 20) ??
        DEFAULT_RAG_PARAMS.historyTurns,
      historyTurnMaxChars:
        validIntegerText(settingsMap.get(keys.historyTurnMaxChars) ?? null, 100, 4000) ??
        DEFAULT_RAG_PARAMS.historyTurnMaxChars,
      temperature:
        validNumberText(settingsMap.get(keys.temperature) ?? null, 0, 2) ??
        DEFAULT_RAG_PARAMS.temperature,
      maxTokens:
        validIntegerText(settingsMap.get(keys.maxTokens) ?? null, 64, 16000) ??
        DEFAULT_RAG_PARAMS.maxTokens,
    }
  }

  /**
   * Modelo del chat RAG que muestra la solapa: override propio si existe,
   * si no el modelo general de Configuración (herencia), y por último el
   * default del producto. Espeja la precedencia de `resolve_answer_model` en
   * Rust, así el campo muestra el modelo que el chat va a usar de verdad.
   */
  function readRagModelFromSettings(
    settingsMap: Map<string, string>,
    effectiveGlobalModel: string | null
  ): string {
    return (
      settingsMap.get(SETTINGS_KEYS.RAG_MODEL)?.trim() ||
      effectiveGlobalModel ||
      DEFAULT_OPENROUTER_MODEL
    )
  }

  /** Modelo general vigente en el formulario, usado como valor heredado. */
  function inheritedRagModel(): string {
    return model.trim() || DEFAULT_OPENROUTER_MODEL
  }

  /**
   * Valores de la solapa «Ayuda» que muestra el formulario (S14): el modelo
   * con la misma herencia que el chat RAG (override propio, si no el modelo
   * general, si no el default), los numéricos validados contra sus rangos y
   * el interruptor de respuestas locales. Espeja la precedencia y los clamps
   * de `resolve_help_settings` en Rust.
   */
  function readHelpParamsFromSettings(
    settingsMap: Map<string, string>,
    effectiveGlobalModel: string | null
  ): EditableHelpParams {
    return {
      model:
        settingsMap.get(SETTINGS_KEYS.HELP_MODEL)?.trim() ||
        effectiveGlobalModel ||
        DEFAULT_OPENROUTER_MODEL,
      contextChars:
        validIntegerText(settingsMap.get(SETTINGS_KEYS.HELP_CONTEXT_CHARS) ?? null, 4000, 60000) ??
        DEFAULT_HELP_CONTEXT_CHARS,
      maxTokens:
        validIntegerText(settingsMap.get(SETTINGS_KEYS.HELP_MAX_TOKENS) ?? null, 200, 8000) ??
        DEFAULT_HELP_MAX_TOKENS,
      temperature:
        validNumberText(settingsMap.get(SETTINGS_KEYS.HELP_TEMPERATURE) ?? null, 0, 1) ??
        DEFAULT_HELP_TEMPERATURE,
      historyTurns:
        validIntegerText(settingsMap.get(SETTINGS_KEYS.HELP_HISTORY_TURNS) ?? null, 0, 12) ??
        DEFAULT_HELP_HISTORY_TURNS,
      maxRounds:
        validIntegerText(settingsMap.get(SETTINGS_KEYS.HELP_MAX_ROUNDS) ?? null, 1, 20) ??
        DEFAULT_HELP_MAX_ROUNDS,
      localAnswers: parseEnabledByDefault(
        settingsMap.get(SETTINGS_KEYS.HELP_LOCAL_ANSWERS) ?? null
      ),
    }
  }

  /** Modelo general vigente en el formulario, usado como valor heredado por la ayuda. */
  function inheritedHelpModel(): string {
    return model.trim() || DEFAULT_OPENROUTER_MODEL
  }

  /**
   * Un numérico de la ayuda como texto canónico para persistir: vacío = el
   * default, fuera de rango = se fija al borde, basura = `null` (invalida el
   * guardado como en los RAG Params). `DEFAULT_HELP_*` ya trae esa forma.
   * Acepta números porque `NumberField` escribe el valor nativo del input
   * cuando se usan sus botones.
   */
  function clampedHelpInteger(
    value: string | number | null | undefined,
    min: number,
    max: number,
    fallback: string
  ): string | null {
    const trimmed = String(value ?? '').trim()
    if (!trimmed) return fallback
    if (!INTEGER_TEXT_PATTERN.test(trimmed)) return null
    const parsed = Number(trimmed)
    if (!Number.isInteger(parsed)) return null
    return String(Math.min(max, Math.max(min, parsed)))
  }

  function clampedHelpDecimal(
    value: string | number | null | undefined,
    min: number,
    max: number,
    fallback: string
  ): string | null {
    const trimmed = String(value ?? '').trim()
    if (!trimmed) return fallback
    if (!DECIMAL_TEXT_PATTERN.test(trimmed)) return null
    const parsed = Number(trimmed)
    if (!Number.isFinite(parsed)) return null
    return String(Math.min(max, Math.max(min, parsed)))
  }

  function validateHelpParams(): string | null {
    const checks: Array<[string, string | null]> = [
      [
        'contextChars',
        clampedHelpInteger(helpParams.contextChars, 4000, 60000, DEFAULT_HELP_CONTEXT_CHARS),
      ],
      ['maxTokens', clampedHelpInteger(helpParams.maxTokens, 200, 8000, DEFAULT_HELP_MAX_TOKENS)],
      ['temperature', clampedHelpDecimal(helpParams.temperature, 0, 1, DEFAULT_HELP_TEMPERATURE)],
      [
        'historyTurns',
        clampedHelpInteger(helpParams.historyTurns, 0, 12, DEFAULT_HELP_HISTORY_TURNS),
      ],
      ['maxRounds', clampedHelpInteger(helpParams.maxRounds, 1, 20, DEFAULT_HELP_MAX_ROUNDS)],
    ]
    const invalid = checks.find(([, value]) => value === null)
    if (invalid) return t('settings.help.invalidParam', { param: invalid[0] })
    return null
  }

  /**
   * Carga la solapa Agente desde el motor: los defaults y los valores vigentes
   * salen de él. Los rangos y las reglas también, así que acá no hay ninguno.
   */
  async function loadAgentParameters(settingsMap: Map<string, string>) {
    try {
      agentParamsDefaults = await researchParametersDefaults()
      agentParams = agentParametersForm(
        agentParamsDefaults,
        settingsMap.get(SETTINGS_KEYS.RESEARCH_AGENT_PARAMETERS) ?? null
      )
      agentParamsLoadError = null
    } catch (e) {
      agentParamsLoadError = describeBackendError(e, () => String(e))
    }
  }

  /**
   * Restaura los defaults del motor en el formulario y en la clave guardada:
   * una investigación nueva no arrastra lo que había antes de restaurar.
   */
  async function resetAgentParameters() {
    agentParams = agentParametersForm(agentParamsDefaults)
    agentParamsError = null
    try {
      await settingsDelete(SETTINGS_KEYS.RESEARCH_AGENT_PARAMETERS)
    } catch (e) {
      agentParamsError = describeSettingsError(e, t)
    }
  }

  /**
   * Los parámetros del agente que hay que guardar, o `null` cuando el motor los
   * rechaza. El mensaje que se muestra es el suyo, palabra por palabra.
   */
  async function validatedAgentParameters(): Promise<Record<string, unknown> | null> {
    const parameters = agentParametersJson(agentParams)
    try {
      await researchParametersValidate(parameters)
      return parameters
    } catch (e) {
      agentParamsError = describeBackendError(e, () => String(e))
      return null
    }
  }

  /** Valor RAG efectivo para chequeos cross-field: texto editado o default si quedó vacío. */
  function effectiveRagNumber(param: keyof EditableRagParams): number {
    return Number(ragParams[param].trim() || DEFAULT_RAG_PARAMS[param])
  }

  function validateRagParams(): string | null {
    const checks: Array<[keyof EditableRagParams, (value: string) => boolean]> = [
      ['topK', (value) => !value.trim() || validIntegerText(value, 1, 20) !== null],
      ['minSimilarity', (value) => !value.trim() || validNumberText(value, 0, 1) !== null],
      ['candidatesPerLeg', (value) => !value.trim() || validIntegerText(value, 4, 200) !== null],
      [
        'fusionCandidateLimit',
        (value) => !value.trim() || validIntegerText(value, 4, 200) !== null,
      ],
      ['rerankDepth', (value) => !value.trim() || validIntegerText(value, 1, 200) !== null],
      ['rrfK', (value) => !value.trim() || validIntegerText(value, 1, 500) !== null],
      ['snippetMaxChars', (value) => !value.trim() || validIntegerText(value, 200, 8000) !== null],
      ['passageMaxChars', (value) => !value.trim() || validIntegerText(value, 800, 12000) !== null],
      [
        'contextMaxChars',
        (value) => !value.trim() || validIntegerText(value, 1000, 350000) !== null,
      ],
      ['historyTurns', (value) => !value.trim() || validIntegerText(value, 0, 20) !== null],
      [
        'historyTurnMaxChars',
        (value) => !value.trim() || validIntegerText(value, 100, 4000) !== null,
      ],
      ['temperature', (value) => !value.trim() || validNumberText(value, 0, 2) !== null],
      ['maxTokens', (value) => !value.trim() || validIntegerText(value, 64, 16000) !== null],
    ]
    const invalid = checks.find(([param, isValid]) => !isValid(ragParams[param]))
    if (invalid) return t('settings.ragParams.invalidParam', { param: invalid[0] })
    // El modelo se guarda tal cual: si queda vacío no hay id que mandar al
    // proveedor, así que se bloquea igual que en Model Params.
    if (!ragModel.trim()) return t('settings.ragParams.invalidParam', { param: 'model' })
    // El reranker Lite es igual de directo: sin id no hay a quién mandarle
    // la solicitud de rerank.
    if (!LOCAL_ML && !ragRerankerModel.trim())
      return t('settings.ragParams.invalidParam', { param: 'rerankerModel' })
    // Invariante cross-field (espejo del clamp del backend): el snippet no
    // puede superar el presupuesto total de contexto.
    if (effectiveRagNumber('snippetMaxChars') > effectiveRagNumber('contextMaxChars')) {
      return t('settings.ragParams.snippetVsContext')
    }
    // Fusionar menos candidatos de los que se citan perdería fuentes por
    // configuración y no por relevancia.
    const topK = effectiveRagNumber('topK')
    const fusionLimit = effectiveRagNumber('fusionCandidateLimit')
    if (fusionLimit < topK) {
      return t('settings.ragParams.fusionVsTopK')
    }
    // El reranker no puede reordenar menos de lo que se cita ni más de lo que
    // la fusión dejó pasar.
    const rerankDepth = effectiveRagNumber('rerankDepth')
    if (rerankDepth < topK || rerankDepth > fusionLimit) {
      return t('settings.ragParams.rerankDepthRange')
    }
    return null
  }

  function promptValue(key: PromptKey): string {
    if (key === 'ocrCorrectionPrompt') return ocrCorrectionPrompt
    if (key === 'summaryPrompt') return summaryPrompt
    if (key === 'nerPrompt') return nerPrompt
    return tripletsPrompt
  }

  function validatePromptContract(key: PromptKey, value = promptValue(key)): string | null {
    const prompt = value.trim()
    if (!prompt) return t('settings.promptValidation.empty')
    if ((key === 'ocrCorrectionPrompt' || key === 'summaryPrompt') && !prompt.includes('{text}')) {
      return t('settings.promptValidation.missingText')
    }
    if (key === 'nerPrompt') {
      if (!prompt.includes('{text}')) return t('settings.promptValidation.nerMissingText')
      const requiredLabels = ['PER', 'LOC', 'ORG', 'DATE', 'MISC']
      const missing = requiredLabels.filter((label) => !prompt.includes(label))
      if (missing.length > 0)
        return t('settings.promptValidation.nerMissingLabels', { labels: missing.join(', ') })
    }
    if (key === 'tripletsPrompt') {
      if (!prompt.includes('{text}')) return t('settings.promptValidation.tripletsMissingText')
      const requiredKeys = ['subject', 'predicate', 'object']
      const missing = requiredKeys.filter((label) => !prompt.includes(label))
      if (missing.length > 0)
        return t('settings.promptValidation.tripletsMissingKeys', { keys: missing.join(', ') })
    }
    return null
  }

  function validatePrompt(key: PromptKey): boolean {
    const error = validatePromptContract(key)
    promptValidationFeedback[key] = error
      ? { tone: 'error', text: error }
      : { tone: 'success', text: t('settings.promptValidation.valid') }
    return !error
  }

  function validateAllPrompts(): string | null {
    const keys: PromptKey[] = [
      'ocrCorrectionPrompt',
      'summaryPrompt',
      'nerPrompt',
      'tripletsPrompt',
    ]
    for (const key of keys) {
      const error = validatePromptContract(key)
      if (error) {
        promptValidationFeedback[key] = { tone: 'error', text: error }
        return `${promptLabel(key)}: ${error}`
      }
      promptValidationFeedback[key] = {
        tone: 'success',
        text: t('settings.promptValidation.valid'),
      }
    }
    return null
  }

  function promptLabel(key: PromptKey): string {
    if (key === 'ocrCorrectionPrompt') return 'OCR correction prompt'
    if (key === 'summaryPrompt') return 'Summary prompt'
    if (key === 'nerPrompt') return 'NER prompt'
    return 'Triplets prompt'
  }

  async function handleTestConnection() {
    if (!hasOpenRouterCredential) {
      testResult = { success: false, message: t('settings.enterApiKey') }
      return
    }
    testing = true
    testResult = null
    try {
      const models = await testOpenrouterConnection(apiKey.trim())
      testResult = {
        success: true,
        message: t('settings.connectionReady', { count: models.length }),
      }
    } catch (e) {
      testResult = {
        success: false,
        message: e instanceof Error ? e.message : String(e),
      }
    } finally {
      testing = false
    }
  }

  /** Probes the custom server by listing its catalog: the count is the receipt. */
  async function handleTestCustomServer() {
    const url = openaiCompatibleBaseUrl.trim()
    if (!url) {
      customTestResult = { success: false, message: t('settings.customServer.noUrl') }
      return
    }
    customTesting = true
    customTestResult = null
    try {
      const models = await llmModelCatalog('custom', url)
      customTestResult = {
        success: true,
        message: t('settings.customServer.connectionReady', { count: models.length }),
      }
    } catch (e) {
      customTestResult = {
        success: false,
        message: e instanceof Error ? e.message : String(e),
      }
    } finally {
      customTesting = false
    }
  }

  async function handleTestAssemblyAiConnection() {
    if (!hasAssemblyAiCredential) {
      assemblyAiTestResult = { success: false, message: t('settings.enterAssemblyAiApiKey') }
      return
    }

    testingAssemblyAi = true
    assemblyAiTestResult = null
    try {
      await testAssemblyaiConnection(assemblyAiApiKey.trim())
      assemblyAiTestResult = {
        success: true,
        message: t('settings.assemblyAiConnectionReady'),
      }
    } catch (e) {
      assemblyAiTestResult = {
        success: false,
        message: e instanceof Error ? e.message : String(e),
      }
    } finally {
      testingAssemblyAi = false
    }
  }

  async function handleTestGlmOcrConnection() {
    if (!hasGlmOcrCredential) {
      glmOcrTestResult = { success: false, message: t('settings.enterGlmOcrApiKey') }
      return
    }

    testingGlmOcr = true
    glmOcrTestResult = null
    try {
      await testGlmOcrConnection(glmOcrApiKey.trim())
      glmOcrTestResult = {
        success: true,
        message: t('settings.glmOcrConnectionReady'),
      }
    } catch (e) {
      glmOcrTestResult = {
        success: false,
        message: e instanceof Error ? e.message : String(e),
      }
    } finally {
      testingGlmOcr = false
    }
  }

  /* Checks the typed key, or the stored one when the field is blank. The command
     records the account id only for the stored key, which is the one the
     Web API writers use. */
  async function runZoteroCheck(key: string) {
    verifyingZotero = true
    zoteroCheck = null
    zoteroError = null
    try {
      zoteroCheck = await verifyZoteroKey(key)
    } catch (e) {
      zoteroError = e instanceof Error ? e.message : String(e)
    } finally {
      verifyingZotero = false
    }
  }

  async function handleVerifyZoteroKey() {
    if (!hasZoteroCredential) {
      zoteroCheck = null
      zoteroError = t('settings.zotero.enterKey')
      return
    }
    await runZoteroCheck(zoteroApiKey.trim())
  }

  /* A stored key can be removed, not just replaced. The button only exists
     while a masked key is around, and the removal goes through the same
     destructive confirmation as the other deletions. */
  function requestClearKey(target: ClearableKey) {
    clearKeyError = null
    pendingClearKey = target
  }

  /** Fresh-profile state for one key field: no typed key, no masked key, and
      no leftovers of what the removed key had produced (test results, the
      verified Zotero account, suggested models). */
  function applyClearedKeyState(target: ClearableKey) {
    switch (target) {
      case 'openrouter':
        apiKey = ''
        maskedApiKey = ''
        showApiKey = false
        testResult = null
        break
      case 'assemblyai':
        assemblyAiApiKey = ''
        maskedAssemblyAiApiKey = ''
        showAssemblyAiApiKey = false
        assemblyAiTestResult = null
        break
      case 'glmOcr':
        glmOcrApiKey = ''
        maskedGlmOcrApiKey = ''
        showGlmOcrApiKey = false
        glmOcrTestResult = null
        break
      case 'zotero':
        zoteroApiKey = ''
        maskedZoteroApiKey = ''
        showZoteroApiKey = false
        zoteroCheck = null
        zoteroError = null
        break
    }
  }

  async function handleClearKeyConfirm() {
    const target = pendingClearKey
    if (!target) return
    clearingKey = true
    clearKeyError = null
    try {
      await settingsDelete(CLEARABLE_KEY_SETTINGS[target])
      applyClearedKeyState(target)
      pendingClearKey = null
    } catch (e) {
      clearKeyError = describeSettingsError(e, t)
    } finally {
      clearingKey = false
    }
  }

  function openDeleteModels(target: LocalVisionModel) {
    deleteModelsError = null
    pendingDeleteModels = target
  }

  async function handleDeleteModelsConfirm() {
    const target = pendingDeleteModels
    if (!target) return
    deletingModels = true
    deleteModelsError = null
    try {
      if (target === 'glmOcr') {
        await glmOcrDeleteModels()
        glmOcrLocal = await glmOcrLocalInfo().catch(() => null)
      } else if (target === 'paddleVl') {
        await paddleVlDeleteModels()
        paddleVlLocal = await paddleVlLocalInfo().catch(() => null)
      } else {
        await qwenCorrectionDeleteModels()
        qwenLocal = await qwenCorrectionLocalInfo().catch(() => null)
      }
      pendingDeleteModels = null
    } catch (e) {
      deleteModelsError = e instanceof Error ? e.message : String(e)
    } finally {
      deletingModels = false
    }
  }

  const formatGb = (gb: number) => gb.toLocaleString(activeLocale)

  async function handleSave() {
    if (!settingsLoaded) return
    saving = true
    saveFeedback = null
    const promptError = validateAllPrompts()
    if (promptError) {
      saving = false
      saveFeedback = { tone: 'error', text: promptError }
      activeTab = 'prompts'
      return
    }
    modelParamsError = validateModelParams()
    if (modelParamsError) {
      saving = false
      saveFeedback = { tone: 'error', text: modelParamsError }
      activeTab = 'modelParams'
      return
    }
    ragParamsError = validateRagParams()
    if (ragParamsError) {
      saving = false
      saveFeedback = { tone: 'error', text: ragParamsError }
      activeTab = 'ragParams'
      return
    }
    helpParamsError = validateHelpParams()
    if (helpParamsError) {
      saving = false
      saveFeedback = { tone: 'error', text: helpParamsError }
      activeTab = 'help'
      return
    }
    // La solapa Agente valida con el motor: si rechaza, se muestra su mensaje
    // y no se persiste nada (ni los parámetros ni el resto de la página).
    agentParamsError = null
    let agentParameters: Record<string, unknown> | null = null
    if (!agentParamsLoadError) {
      agentParameters = await validatedAgentParameters()
      if (!agentParameters) {
        saving = false
        saveFeedback = { tone: 'error', text: agentParamsError ?? '' }
        activeTab = 'agentParams'
        return
      }
    }

    try {
      normalizeRemoteModesForCapabilities()
      const writes: Promise<void>[] = [
        settingsSet(SETTINGS_KEYS.OPENROUTER_MODEL, model),
        settingsSet(SETTINGS_KEYS.OPENROUTER_MODEL_CUSTOM_SERVER, modelCustom.trim()),
        // ENT-004b: the two master switches and the explicit per-flow pins.
        // Disabling a provider never clears its key, URL or models.
        settingsSet(SETTINGS_KEYS.OPENROUTER_ENABLED, openrouterEnabled ? '1' : '0'),
        settingsSet(SETTINGS_KEYS.OPENAI_COMPATIBLE_ENABLED, customServerEnabled ? '1' : '0'),
        ...Object.entries(flowProviders).map(([flow, provider]) =>
          settingsSet(providerKeyFor(flow as ModelFieldId), provider)
        ),
        settingsSet(SETTINGS_KEYS.RAG_MODEL_CUSTOM_SERVER, ragCustomModel.trim()),
        settingsSet(SETTINGS_KEYS.HELP_MODEL_CUSTOM_SERVER, helpCustomModel.trim()),
        settingsSet(
          SETTINGS_KEYS.OPENROUTER_EMBEDDING_MODEL,
          embeddingModel.trim() || DEFAULT_OPENROUTER_EMBEDDING_MODEL
        ),
        settingsSet(SETTINGS_KEYS.OPENAI_COMPATIBLE_BASE_URL, openaiCompatibleBaseUrl.trim()),
        settingsSet(
          SETTINGS_KEYS.ASSEMBLYAI_SPEAKER_LABELS,
          assemblyAiCollectionSpeakerLabels ? 'true' : 'false'
        ),
        settingsSet(
          SETTINGS_KEYS.OCR_CORRECTION_PROMPT,
          ocrCorrectionPrompt.trim() || DEFAULT_PROMPTS.ocrCorrectionPrompt
        ),
        settingsSet(
          SETTINGS_KEYS.SUMMARY_PROMPT,
          summaryPrompt.trim() || DEFAULT_PROMPTS.summaryPrompt
        ),
        settingsSet(SETTINGS_KEYS.NER_PROMPT, nerPrompt.trim() || DEFAULT_PROMPTS.nerPrompt),
        settingsSet(
          SETTINGS_KEYS.TRIPLETS_PROMPT,
          tripletsPrompt.trim() || DEFAULT_PROMPTS.tripletsPrompt
        ),
      ]
      // Pro is local-first: persist the user-selected modes, not hardcoded
      // cloud ones. Lite shows none of these controls and never writes them:
      // the archive is shared, and Lite writing its cloud defaults here would
      // switch Pro to remote providers without anyone choosing it.
      if (LOCAL_ML) {
        writes.push(
          settingsSet(SETTINGS_KEYS.EMBEDDING_PROVIDER, embeddingProvider),
          settingsSet(SETTINGS_KEYS.LOCAL_EMBEDDING_MODEL_DIR, localEmbeddingModelDir.trim()),
          settingsSet(SETTINGS_KEYS.LLM_MODE, llmMode),
          settingsSet(SETTINGS_KEYS.STT_MODE, sttMode),
          settingsSet(SETTINGS_KEYS.STT_LOCAL_ENGINE, sttLocalEngine),
          settingsSet(SETTINGS_KEYS.STT_LOCAL_DIARIZE, sttLocalDiarize ? 'true' : 'false'),
          settingsSet(SETTINGS_KEYS.OCRH_MODE, ocrhMode),
          settingsSet(SETTINGS_KEYS.OCRH_LOCAL_ENGINE, ocrhLocalEngine),
          settingsSet(SETTINGS_KEYS.OCRL_PROFILE, ocrlProfile),
          settingsSet(
            SETTINGS_KEYS.OCR_LAYOUT_THRESHOLD,
            normalizeLayoutThreshold(ocrLayoutThreshold)
          ),
          settingsSet(SETTINGS_KEYS.LOCAL_MODEL_SOURCE_URL, localModelSourceUrl.trim()),
          settingsSet(
            SETTINGS_KEYS.LOCAL_MODEL_FILENAME,
            (localModelFilename.trim() || localModel?.filename) ?? ''
          )
        )
      }
      for (const flow of MODEL_PARAM_FLOWS) {
        const params = modelParamsByFlow[flow.id]
        const keys = MODEL_PARAM_KEYS[flow.id]
        // Each slot persists to its own keys; the other slot is never cleared.
        writes.push(
          settingsSet(keys.model, params.model.trim()),
          settingsSet(keys.temperature, normalizedNumericText(params.temperature)),
          settingsSet(keys.maxTokens, normalizedNumericText(params.maxTokens)),
          settingsSet(keys.reasoning, params.reasoning)
        )
        if (keys.custom) {
          writes.push(settingsSet(keys.custom, modelParamsCustomByFlow[flow.id].trim()))
        }
        if (keys.topP) writes.push(settingsSet(keys.topP, normalizedNumericText(params.topP)))
        if (keys.topK) writes.push(settingsSet(keys.topK, normalizedNumericText(params.topK)))
        if (keys.presencePenalty)
          writes.push(
            settingsSet(keys.presencePenalty, normalizedNumericText(params.presencePenalty))
          )
        if (keys.frequencyPenalty)
          writes.push(
            settingsSet(keys.frequencyPenalty, normalizedNumericText(params.frequencyPenalty))
          )
        if (keys.stopSequences) writes.push(settingsSet(keys.stopSequences, params.stopSequences))
      }
      // El override RAG se persiste SOLO si difiere del modelo general: si
      // coincide, se guarda vacío para que la herencia siga viva y un cambio
      // posterior del modelo general también mueva el chat. Guardar la copia
      // congelaría la herencia en el primer guardado.
      const ragModelOverride = ragModel.trim()
      writes.push(
        settingsSet(
          SETTINGS_KEYS.RAG_MODEL,
          ragModelOverride === inheritedRagModel() ? '' : ragModelOverride
        ),
        settingsSet(SETTINGS_KEYS.RAG_RERANKER_MODEL, ragRerankerModel.trim()),
        settingsSet(SETTINGS_KEYS.RAG_REASONING, ragReasoning)
      )
      for (const param of Object.keys(RAG_PARAM_KEYS) as Array<keyof EditableRagParams>) {
        // Se persiste el valor canónico ('0.20' → '0.2') para que el texto
        // guardado coincida con lo que Rust parsea y la UI relee.
        writes.push(
          settingsSet(
            RAG_PARAM_KEYS[param],
            normalizedNumericText(ragParams[param]) || DEFAULT_RAG_PARAMS[param]
          )
        )
      }
      // Los parámetros del agente se guardan como el JSON completo que ya
      // validó el motor; ése es el que viaja en el `create` de la investigación.
      if (agentParameters) {
        writes.push(
          settingsSet(SETTINGS_KEYS.RESEARCH_AGENT_PARAMETERS, JSON.stringify(agentParameters))
        )
      }
      // El override de la ayuda se persiste como el del chat RAG: vacío si
      // coincide con el modelo general, para que la herencia siga viva. Los
      // numéricos se guardan fijados a sus rangos ('999999' → '60000').
      const helpModelOverride = helpParams.model.trim()
      writes.push(
        settingsSet(
          SETTINGS_KEYS.HELP_MODEL,
          helpModelOverride === inheritedHelpModel() ? '' : helpModelOverride
        ),
        settingsSet(
          SETTINGS_KEYS.HELP_CONTEXT_CHARS,
          clampedHelpInteger(helpParams.contextChars, 4000, 60000, DEFAULT_HELP_CONTEXT_CHARS) ??
            DEFAULT_HELP_CONTEXT_CHARS
        ),
        settingsSet(
          SETTINGS_KEYS.HELP_MAX_TOKENS,
          clampedHelpInteger(helpParams.maxTokens, 200, 8000, DEFAULT_HELP_MAX_TOKENS) ??
            DEFAULT_HELP_MAX_TOKENS
        ),
        settingsSet(
          SETTINGS_KEYS.HELP_TEMPERATURE,
          clampedHelpDecimal(helpParams.temperature, 0, 1, DEFAULT_HELP_TEMPERATURE) ??
            DEFAULT_HELP_TEMPERATURE
        ),
        settingsSet(
          SETTINGS_KEYS.HELP_HISTORY_TURNS,
          clampedHelpInteger(helpParams.historyTurns, 0, 12, DEFAULT_HELP_HISTORY_TURNS) ??
            DEFAULT_HELP_HISTORY_TURNS
        ),
        settingsSet(
          SETTINGS_KEYS.HELP_MAX_ROUNDS,
          clampedHelpInteger(helpParams.maxRounds, 1, 20, DEFAULT_HELP_MAX_ROUNDS) ??
            DEFAULT_HELP_MAX_ROUNDS
        ),
        settingsSet(SETTINGS_KEYS.HELP_LOCAL_ANSWERS, helpParams.localAnswers ? 'true' : 'false')
      )
      if (apiKey.trim()) writes.push(settingsSet(SETTINGS_KEYS.OPENROUTER_API_KEY, apiKey.trim()))
      if (assemblyAiApiKey.trim())
        writes.push(settingsSet(SETTINGS_KEYS.ASSEMBLYAI_API_KEY, assemblyAiApiKey.trim()))
      if (glmOcrApiKey.trim())
        writes.push(settingsSet(SETTINGS_KEYS.GLM_OCR_API_KEY, glmOcrApiKey.trim()))
      if (zoteroApiKey.trim())
        writes.push(settingsSet(SETTINGS_KEYS.ZOTERO_API_KEY, zoteroApiKey.trim()))
      const switchedApis = (Object.keys(enabledApis) as ClearableKey[]).filter(
        (provider) => enabledApis[provider] !== savedEnabledApis[provider]
      )
      for (const provider of switchedApis) {
        writes.push(settingsSet(disabledApiSetting(provider), enabledApis[provider] ? '0' : '1'))
      }
      const savedZoteroKey = Boolean(zoteroApiKey.trim())
      const savedOpenRouterKey = Boolean(apiKey.trim())
      const savedAssemblyAiKey = Boolean(assemblyAiApiKey.trim())
      const savedGlmOcrKey = Boolean(glmOcrApiKey.trim())
      await Promise.all(writes)
      savedEnabledApis = { ...enabledApis }
      if (savedOpenRouterKey) {
        apiKey = ''
        maskedApiKey = t('settings.keyStoredInCredentialManager')
      }
      if (savedAssemblyAiKey) {
        assemblyAiApiKey = ''
        maskedAssemblyAiApiKey = t('settings.keyStoredInCredentialManager')
      }
      if (savedGlmOcrKey) {
        glmOcrApiKey = ''
        maskedGlmOcrApiKey = t('settings.keyStoredInCredentialManager')
      }
      if (savedZoteroKey) {
        zoteroApiKey = ''
        maskedZoteroApiKey = t('settings.keyStoredInCredentialManager')
        // Saving forgets the account the previous key was verified for; checking
        // the stored key learns it again for the Web API writers.
        void runZoteroCheck('')
      }
      savedSnapshot = currentSnapshot
      saveFeedback = {
        tone: 'success',
        text: t('settings.saved'),
      }
      setTimeout(() => {
        saveFeedback = null
      }, 3000)
    } catch (e) {
      saveFeedback = {
        tone: 'error',
        text: describeSettingsError(e, t),
      }
    } finally {
      saving = false
    }
  }

  function formatBytes(bytes: number | null): string {
    if (bytes == null) return '—'
    if (bytes === 0) return '0 B'
    const k = 1024
    const sizes = ['B', 'KB', 'MB', 'GB', 'TB']
    const i = Math.floor(Math.log(bytes) / Math.log(k))
    return `${parseFloat((bytes / Math.pow(k, i)).toFixed(2))} ${sizes[i]}`
  }

  function validateLocalModelDownload(
    rawFilename: string,
    sourceUrl: string,
    fallbackFilename?: string
  ): string | null {
    // Espejo del `validate_local_model_filename` del backend: un nombre con
    // espacios alrededor se rechaza (`trim() != filename`) en lugar de
    // corregirse silenciosamente y persistir un valor que el backend
    // invalidaría más tarde.
    if (rawFilename && rawFilename.trim() !== rawFilename) {
      return t('settings.localModel.filenameInvalid')
    }
    const filename = rawFilename.trim() || fallbackFilename || ''
    if (filename.trim() !== filename) {
      return t('settings.localModel.filenameInvalid')
    }
    const hasDrivePrefix = /^[A-Za-z]:/.test(filename)
    if (
      !filename ||
      filename === '.' ||
      filename === '..' ||
      filename.includes('/') ||
      filename.includes('\\') ||
      hasDrivePrefix ||
      !filename.endsWith('.gguf')
    ) {
      return t('settings.localModel.filenameInvalid')
    }

    try {
      const parsed = new URL(sourceUrl)
      if (parsed.protocol !== 'https:' || !parsed.hostname) {
        return t('settings.localModel.sourceUrlInvalid')
      }
    } catch {
      return t('settings.localModel.sourceUrlInvalid')
    }

    return null
  }

  async function handleDownloadModel() {
    if (downloading) return
    const sourceUrl = localModelSourceUrl.trim() || localModel?.source_url || ''
    if (!sourceUrl) {
      downloadError = t('settings.localModel.sourceUrlRequired')
      return
    }
    const validationError = validateLocalModelDownload(
      localModelFilename,
      sourceUrl,
      localModel?.filename
    )
    if (validationError) {
      downloadError = validationError
      return
    }
    const filename = localModelFilename.trim() || localModel?.filename || ''
    downloading = true
    downloadPct = 0
    downloadError = null
    try {
      await Promise.all([
        settingsSet(SETTINGS_KEYS.LOCAL_MODEL_SOURCE_URL, sourceUrl),
        settingsSet(SETTINGS_KEYS.LOCAL_MODEL_FILENAME, filename),
      ])
      await llmDownloadModel()
    } catch (e) {
      downloading = false
      downloadError = e instanceof Error ? e.message : String(e)
    }
  }

  function isLegacyLocalEmbeddingModelDir(value: string): boolean {
    const normalized = value.trim().replaceAll('\\', '/').replace(/^\.\//, '').toLowerCase()
    return (
      normalized === LEGACY_LOCAL_EMBEDDING_MODEL_DIR ||
      normalized.endsWith(`/${LEGACY_LOCAL_EMBEDDING_MODEL_DIR}`)
    )
  }

  async function handleDownloadEmbeddingModel() {
    if (embeddingDownloading) return
    embeddingDownloading = true
    embeddingDownloadPct = 0
    embeddingDownloadError = null
    try {
      // The provider stays whatever the user saved: downloading the model is
      // not a choice to switch engines.
      await Promise.all([
        settingsSet(
          SETTINGS_KEYS.OPENROUTER_EMBEDDING_MODEL,
          embeddingModel.trim() || DEFAULT_OPENROUTER_EMBEDDING_MODEL
        ),
        settingsSet(SETTINGS_KEYS.LOCAL_EMBEDDING_MODEL_DIR, localEmbeddingModelDir.trim()),
      ])
      await embeddingDownloadModel()
    } catch (e) {
      embeddingDownloading = false
      embeddingDownloadError = e instanceof Error ? e.message : String(e)
    }
  }

  async function handleDownloadRerankerModel() {
    if (rerankerDownloading) return
    rerankerDownloading = true
    rerankerDownloadPct = 0
    rerankerDownloadFile = ''
    rerankerDownloadError = null
    try {
      const state = await rerankerDownloadModel()
      if (state === 'in_progress') rerankerDownloading = true
    } catch (e) {
      rerankerDownloading = false
      rerankerDownloadError = e instanceof Error ? e.message : String(e)
    }
  }

  async function handleDownloadGlmOcrModels() {
    if (glmOcrDownloading) return
    glmOcrDownloading = true
    glmOcrDownloadPct = 0
    glmOcrDownloadError = null
    try {
      const state = await glmOcrDownloadModels()
      // 'already complete' means nothing was queued; refresh and stop.
      if (state !== 'started') {
        glmOcrLocal = await glmOcrLocalInfo().catch(() => null)
        glmOcrDownloading = false
      }
    } catch (e) {
      glmOcrDownloading = false
      glmOcrDownloadError = e instanceof Error ? e.message : String(e)
    }
  }

  async function handleDownloadPpocrV6Models() {
    if (ppocrV6Downloading) return
    ppocrV6Downloading = true
    ppocrV6DownloadPct = 0
    ppocrV6DownloadError = null
    try {
      const state = await ppocrV6DownloadModels()
      // 'already complete' means nothing was queued; refresh and stop.
      if (state !== 'started') {
        ppocrV6Local = await ppocrV6LocalInfo().catch(() => null)
        ppocrV6Downloading = false
      }
    } catch (e) {
      ppocrV6Downloading = false
      ppocrV6DownloadError = e instanceof Error ? e.message : String(e)
    }
  }

  // Three small files that download again in seconds: no confirmation.
  async function handleDeletePpocrV6Models() {
    ppocrV6DownloadError = null
    try {
      await ppocrV6DeleteModels()
    } catch (e) {
      ppocrV6DownloadError = e instanceof Error ? e.message : String(e)
    }
    ppocrV6Local = await ppocrV6LocalInfo().catch(() => null)
  }

  async function handleDownloadPaddleVlModels() {
    if (paddleVlDownloading) return
    paddleVlDownloading = true
    paddleVlDownloadPct = 0
    paddleVlDownloadError = null
    try {
      const state = await paddleVlDownloadModels()
      // 'already complete' means nothing was queued; refresh and stop.
      if (state !== 'started') {
        paddleVlLocal = await paddleVlLocalInfo().catch(() => null)
        paddleVlDownloading = false
      }
    } catch (e) {
      paddleVlDownloading = false
      paddleVlDownloadError = e instanceof Error ? e.message : String(e)
    }
  }

  async function handleDownloadQwenModels() {
    if (qwenDownloading) return
    qwenDownloading = true
    qwenDownloadPct = 0
    qwenDownloadError = null
    try {
      const state = await qwenCorrectionDownloadModels()
      // 'already complete' means nothing was queued; refresh and stop.
      if (state !== 'started') {
        qwenLocal = await qwenCorrectionLocalInfo().catch(() => null)
        qwenDownloading = false
      }
    } catch (e) {
      qwenDownloading = false
      qwenDownloadError = e instanceof Error ? e.message : String(e)
    }
  }

  async function handleDownloadLlamaServer() {
    if (llamaServerDownloading) return
    llamaServerDownloading = true
    llamaServerDownloadPct = 0
    llamaServerDownloadError = null
    try {
      const state = await llamaServerDownload()
      // 'already running' keeps the progress coming from the running download.
      if (state !== 'started' && state !== 'already running') {
        ;[glmOcrLocal, paddleVlLocal, qwenLocal] = await Promise.all([
          glmOcrLocalInfo().catch(() => null),
          paddleVlLocalInfo().catch(() => null),
          qwenCorrectionLocalInfo().catch(() => null),
        ])
        llamaServerDownloading = false
      }
    } catch (e) {
      llamaServerDownloading = false
      llamaServerDownloadError = e instanceof Error ? e.message : String(e)
    }
  }

  async function handleDownloadParakeet() {
    if (parakeetDownloading) return
    parakeetDownloading = true
    parakeetDownloadPct = 0
    parakeetDownloadError = null
    try {
      const state = await parakeetDownloadModel()
      // 'in_progress' keeps the bar: another start is already running.
      if (state !== 'started' && state !== 'in_progress') {
        parakeetModel = await parakeetModelInfo().catch(() => null)
        parakeetDownloading = false
      }
    } catch (e) {
      parakeetDownloading = false
      parakeetDownloadError = e instanceof Error ? e.message : String(e)
    }
  }

  async function resetPrompt(key: keyof typeof DEFAULT_PROMPTS) {
    const value = DEFAULT_PROMPTS[key]
    if (key === 'ocrCorrectionPrompt') ocrCorrectionPrompt = value
    if (key === 'summaryPrompt') summaryPrompt = value
    if (key === 'nerPrompt') nerPrompt = value
    if (key === 'tripletsPrompt') tripletsPrompt = value
    promptValidationFeedback[key] = null
  }

  function resetModelParams(flow: ModelParamFlow) {
    modelParamsByFlow[flow] = { ...DEFAULT_MODEL_PARAMS_BY_FLOW[flow] }
    modelParamsError = null
  }

  function resetRagParams() {
    ragParams = { ...DEFAULT_RAG_PARAMS }
    // El default del modelo RAG es "heredar el modelo general", no un id fijo.
    ragModel = inheritedRagModel()
    ragRerankerModel = DEFAULT_RAG_RERANKER_MODEL
    ragReasoning = DEFAULT_RAG_REASONING
    ragParamsError = null
  }

  function resetHelpParams() {
    // El default del modelo de ayuda también es heredar el general.
    helpParams = defaultHelpParams(inheritedHelpModel())
    helpParamsError = null
  }

  async function openProviderLink(event: MouseEvent, url: string, providerName: string) {
    try {
      await openExternalUrlFromClick(event, url)
    } catch (error) {
      console.error(`[Settings] No se pudo abrir el enlace de ${providerName}`, error)
    }
  }
</script>

{#key activeLocale}
  <div class="settings-view page-shell" data-locale={activeLocale}>
    <div class="settings-view__sticky-header">
      <section class="page-header settings-view__header">
        <div class="page-header__content">
          <span class="page-header__eyebrow">{t('settings.preferences')}</span>
          <h1>{t('settings.title')}</h1>
          <p>{t('settings.subtitle', { product: PRODUCT_NAME })}</p>
          <ul class="settings-provider-summary" aria-label={t('settings.remoteApisTab')}>
            <li class="settings-provider-summary__item">
              <span class="settings-provider-summary__dot" aria-hidden="true"></span>
              OpenRouter
            </li>
            <li class="settings-provider-summary__item">
              <span class="settings-provider-summary__dot" aria-hidden="true"></span>
              AssemblyAI
            </li>
            <li class="settings-provider-summary__item">
              <span class="settings-provider-summary__dot" aria-hidden="true"></span>
              Z.ai
            </li>
          </ul>
        </div>

        <div class="page-toolbar settings-view__toolbar">
          <Button
            variant="primary"
            iconOnly
            aria-label={t('settings.save')}
            title={t('settings.save')}
            onclick={handleSave}
            disabled={saving || !settingsLoaded}
          >
            <ActionIcon name="save" size={20} />
          </Button>
          {#if isDirty}
            <span class="settings-view__pending" role="status">{t('settings.unsavedChanges')}</span>
          {/if}
        </div>
      </section>

      <TabList aria-label={t('settings.tabsAria')}>
        {#if LOCAL_ML}
          <TabButton active={activeTab === 'engines'} onclick={() => (activeTab = 'engines')}>
            {t('settings.enginesTab')}
          </TabButton>
        {/if}
        <TabButton active={activeTab === 'api'} onclick={() => (activeTab = 'api')}>
          {t('settings.remoteApisTab')}
        </TabButton>
        {#if LOCAL_ML}
          <TabButton
            active={activeTab === 'localModels'}
            onclick={() => (activeTab = 'localModels')}
          >
            {t('settings.localModelsTab')}
          </TabButton>
        {/if}
        <TabButton active={activeTab === 'prompts'} onclick={() => (activeTab = 'prompts')}>
          {t('settings.promptsTab')}
        </TabButton>
        <TabButton active={activeTab === 'modelParams'} onclick={() => (activeTab = 'modelParams')}>
          {t('settings.modelParamsTab')}
        </TabButton>
        <TabButton active={activeTab === 'ragParams'} onclick={() => (activeTab = 'ragParams')}>
          {t('settings.ragParamsTab')}
        </TabButton>
        <TabButton active={activeTab === 'agentParams'} onclick={() => (activeTab = 'agentParams')}>
          {t('settings.agentParamsTab')}
        </TabButton>
        <TabButton active={activeTab === 'sync'} onclick={() => (activeTab = 'sync')}>
          {t('settings.syncTab')}
        </TabButton>
        <TabButton active={activeTab === 'assistants'} onclick={() => (activeTab = 'assistants')}>
          {t('settings.assistantsTab')}
        </TabButton>
        <TabButton active={activeTab === 'help'} onclick={() => (activeTab = 'help')}>
          {t('settings.helpTab')}
        </TabButton>
        {#if LOCAL_ML}
          <TabButton
            active={activeTab === 'dependencias'}
            onclick={() => (activeTab = 'dependencias')}
          >
            {t('settings.dependenciesTab')}{#if hasDepsWarning}<span class="settings-tab__badge"
              ></span>{/if}
          </TabButton>
        {/if}
        <TabButton active={activeTab === 'batch'} onclick={() => (activeTab = 'batch')}>
          {t('settings.batchTab')}
        </TabButton>
        <TabButton active={activeTab === 'aliases'} onclick={() => (activeTab = 'aliases')}>
          {t('settings.aliasesTab')}
        </TabButton>
        <TabButton active={activeTab === 'logs'} onclick={() => (activeTab = 'logs')}>
          {t('settings.logsTab')}
        </TabButton>
        <TabButton active={activeTab === 'backup'} onclick={() => (activeTab = 'backup')}>
          {t('settings.backupTab')}
        </TabButton>
        <TabButton active={activeTab === 'maintenance'} onclick={() => (activeTab = 'maintenance')}>
          {t('settings.maintenanceTab')}
        </TabButton>
        <TabButton active={activeTab === 'appearance'} onclick={() => (activeTab = 'appearance')}>
          {t('settings.appearanceTab')}
        </TabButton>
      </TabList>
    </div>

    {#if waitingForSettings}
      {#if loadSettingsError}
        <div class="surface-message surface-message--error settings__load-error" role="alert">
          <span>{t('settings.loadError', { error: loadSettingsError })}</span>
          <Button variant="secondary" size="sm" onclick={loadInitialSettings}>
            {t('settings.retryLoad')}
          </Button>
        </div>
      {:else}
        <p class="surface-message" role="status">{t('settings.loading')}</p>
      {/if}
    {:else if activeTab === 'api' || activeTab === 'engines' || activeTab === 'localModels'}
      {#if saveFeedback}
        <p
          class="surface-message"
          class:surface-message--error={saveFeedback.tone === 'error'}
          class:surface-message--success={saveFeedback.tone === 'success'}
        >
          {saveFeedback.text}
        </p>
      {/if}

      {#if loadSettingsError}
        <div class="surface-message surface-message--error settings__load-error" role="alert">
          <span>{t('settings.loadError', { error: loadSettingsError })}</span>
          <Button variant="secondary" size="sm" onclick={loadInitialSettings}>
            {t('settings.retryLoad')}
          </Button>
        </div>
      {/if}

      <!-- Each of these tabs is one grid, so the order on the page is the
           order in the markup. Pro splits what Lite keeps in one tab: the
           engines (where each feature runs), the providers' keys, and the
           local models, which show whatever mode is chosen. `auto-fit`
           measures the grid's own box, which is the only right measurement
           here: the Configuración sidebar takes width the viewport does not
           know about. `align-items: start` is what stops a short card being
           stretched to the height of a tall neighbour. -->
      {#if activeTab === 'engines'}
        <div class="settings__provider-grid">
          {#if LOCAL_ML}
            <Card>
              <section class="settings-card-section">
                <div class="settings-card-section__copy">
                  <h2>{t('settings.llmModeTitle')}</h2>
                  <p>{currentModeDescription}</p>
                </div>

                <RadioGroup
                  name="llm_mode"
                  value={llmMode}
                  onchange={(next) => (llmMode = next as LlmMode)}
                  label={t('settings.llmModeTitle')}
                  hideLabel
                  columnMin="100%"
                >
                  <RadioCard
                    value="local"
                    label={t('settings.llmMode.local.label')}
                    wrapDescription
                  >
                    {#snippet description()}
                      {t('settings.llmMode.local.description')}
                      {#if settingsLoaded}
                        {#if localModel?.exists}
                          <StatusBadge variant="success" size="xs">
                            {t('settings.badge.available')}
                          </StatusBadge>
                        {:else if localModel?.can_auto_download || localAvailable}
                          <StatusBadge variant="warning" size="xs">
                            {t('settings.badge.downloadable')}
                          </StatusBadge>
                        {:else}
                          <StatusBadge variant="warning" size="xs">
                            {t('settings.badge.notFound')}
                          </StatusBadge>
                        {/if}
                        <!-- S1: no badge while the probes are pending — a
                             "not found" here would flip once they land. -->
                      {/if}
                    {/snippet}
                  </RadioCard>
                  <RadioCard
                    value="openrouter"
                    label={t('settings.llmMode.openrouter.label')}
                    description={t('settings.llmMode.openrouter.description')}
                    wrapDescription
                  />
                  <RadioCard
                    value="auto"
                    label={t('settings.llmMode.auto.label')}
                    description={t('settings.llmMode.auto.description')}
                    wrapDescription
                  />
                </RadioGroup>
              </section>
            </Card>
          {/if}

          {#if LOCAL_ML}
            <Card>
              <section class="settings-card-section">
                <div class="settings-card-section__copy">
                  <h2>{t('settings.embeddingProvider.title')}</h2>
                  <p>
                    {t(
                      embeddingProvider === 'local'
                        ? 'settings.embeddingProvider.descriptionLocal'
                        : 'settings.embeddingProvider.description',
                      { product: PRODUCT_NAME }
                    )}
                  </p>
                </div>

                <RadioGroup
                  name="embedding_provider"
                  value={embeddingProvider}
                  onchange={(next) => (embeddingProvider = next as EmbeddingProvider)}
                  label={t('settings.embeddingProvider.title')}
                  hideLabel
                  columnMin="100%"
                >
                  <RadioCard
                    value="api"
                    label={t('settings.embeddingProvider.api.label')}
                    description={t('settings.embeddingProvider.api.description')}
                    wrapDescription
                  />
                  <RadioCard
                    value="local"
                    label={t('settings.embeddingProvider.local.label')}
                    description={t('settings.embeddingProvider.local.description')}
                    wrapDescription
                  />
                </RadioGroup>

                {#if embeddingProvider !== 'local'}
                  <p class="settings__hint settings__hint--privacy">
                    {t('settings.embeddingProvider.apiPrivacyNotice')}
                  </p>
                {/if}
              </section>
            </Card>
          {/if}

          {#if LOCAL_ML}
            <Card>
              <section class="settings-card-section">
                <div class="settings-card-section__copy">
                  <h2>{t('settings.sttModeTitle')}</h2>
                  <p>{currentSttModeDescription}</p>
                </div>

                <RadioGroup
                  name="stt_mode"
                  value={sttMode}
                  onchange={(next) => (sttMode = next as SttMode)}
                  label={t('settings.sttModeTitle')}
                  hideLabel
                  columnMin="100%"
                >
                  <RadioCard
                    value="local"
                    label={t('settings.sttMode.local.label')}
                    description={t('settings.sttMode.local.description')}
                    wrapDescription
                  />
                  <RadioCard
                    value="assemblyai"
                    label={t('settings.sttMode.assemblyai.label')}
                    description={t('settings.sttMode.assemblyai.description')}
                    wrapDescription
                  />
                  <RadioCard
                    value="auto"
                    label={t('settings.sttMode.auto.label')}
                    description={t('settings.sttMode.auto.description')}
                    wrapDescription
                  />
                </RadioGroup>

                {#if sttMode === 'local'}
                  <div class="settings__field settings__field--stacked">
                    <RadioGroup
                      name="stt_local_engine"
                      value={sttLocalEngine}
                      onchange={(next) => (sttLocalEngine = next as SttLocalEngine)}
                      label={t('settings.sttLocalEngine.title')}
                      columnMin="100%"
                    >
                      <RadioCard
                        value="parakeet"
                        label={t('settings.sttLocalEngine.parakeet.label')}
                        description={t('settings.sttLocalEngine.parakeet.description')}
                        wrapDescription
                      />
                      <RadioCard
                        value="whisper"
                        label={t('settings.sttLocalEngine.whisper.label')}
                        description={t('settings.sttLocalEngine.whisper.description')}
                        wrapDescription
                      />
                    </RadioGroup>
                    {#if sttLocalEngine === 'parakeet'}
                      <!-- Checkbox is its own label: no wrapping label around it. -->
                      <Checkbox bind:checked={sttLocalDiarize}>
                        <strong>{t('settings.sttLocalDiarize.label')}</strong>
                        <span class="settings__check-desc">
                          {t('settings.sttLocalDiarize.description')}
                        </span>
                      </Checkbox>
                    {/if}
                  </div>
                {/if}
                {#if sttMode !== 'local'}
                  <p class="settings__hint settings__hint--privacy">
                    {t('settings.sttPrivacyNotice')}
                  </p>
                {/if}
              </section>
            </Card>
          {/if}

          {#if LOCAL_ML}
            <Card>
              <section class="settings-card-section">
                <div class="settings-card-section__copy">
                  <h2>{t('settings.ocrhModeTitle')}</h2>
                  <p>{currentOcrhModeDescription}</p>
                </div>

                <RadioGroup
                  name="ocrh_mode"
                  value={ocrhMode}
                  onchange={(next) => (ocrhMode = next as OcrhMode)}
                  label={t('settings.ocrhModeTitle')}
                  hideLabel
                  columnMin="100%"
                >
                  <RadioCard
                    value="local"
                    label={t('settings.ocrhMode.local.label')}
                    description={t('settings.ocrhMode.local.description')}
                    wrapDescription
                  />
                  <RadioCard
                    value="glm_ocr"
                    label={t('settings.ocrhMode.glm_ocr.label')}
                    description={t('settings.ocrhMode.glm_ocr.description')}
                    wrapDescription
                  />
                  <RadioCard
                    value="auto"
                    label={t('settings.ocrhMode.auto.label')}
                    description={t('settings.ocrhMode.auto.description')}
                    wrapDescription
                  />
                </RadioGroup>

                {#if ocrhMode !== 'local'}
                  <p class="settings__hint settings__hint--privacy">
                    {t('settings.ocrhPrivacyNotice')}
                  </p>
                {/if}

                {#if ocrhMode === 'local'}
                  <div class="settings__field settings__field--stacked">
                    <RadioGroup
                      name="ocrh_local_engine"
                      value={ocrhLocalEngine}
                      onchange={(next) => (ocrhLocalEngine = next as OcrhLocalEngine)}
                      label={t('settings.ocrhLocalEngine.title')}
                      columnMin="100%"
                    >
                      <RadioCard
                        value="auto"
                        label={t('settings.ocrhLocalEngine.auto.label')}
                        description={t('settings.ocrhLocalEngine.auto.description')}
                        wrapDescription
                      />
                      <RadioCard
                        value="glm_ocr"
                        label={t('settings.ocrhLocalEngine.glm_ocr.label')}
                        description={t('settings.ocrhLocalEngine.glm_ocr.description')}
                        wrapDescription
                      />
                      <RadioCard
                        value="paddle_vl"
                        label={t('settings.ocrhLocalEngine.paddle_vl.label')}
                        description={t('settings.ocrhLocalEngine.paddle_vl.description')}
                        wrapDescription
                      />
                    </RadioGroup>
                  </div>
                {/if}
              </section>
            </Card>
            <Card>
              <section class="settings-card-section">
                <div class="settings-card-section__copy">
                  <h2>{t('settings.ocrlProfile.title')}</h2>
                  <p>{t('settings.ocrlProfile.description')}</p>
                </div>

                <RadioGroup
                  name="ocrl_profile"
                  value={ocrlProfile}
                  onchange={(next) => (ocrlProfile = next as OcrlProfile)}
                  label={t('settings.ocrlProfile.title')}
                  hideLabel
                  columnMin="100%"
                >
                  <RadioCard
                    value="v5_latin"
                    label={t('settings.ocrlProfile.v5_latin.label')}
                    description={t('settings.ocrlProfile.v5_latin.description')}
                    wrapDescription
                  />
                  <RadioCard
                    value="v6_tiny"
                    label={t('settings.ocrlProfile.v6_tiny.label')}
                    description={t('settings.ocrlProfile.v6_tiny.description')}
                    wrapDescription
                  />
                </RadioGroup>

                {#if ocrlProfile === 'v6_tiny' && ppocrV6Local && !ppocrV6Local.installed}
                  <p class="settings__hint">{t('settings.ocrlProfile.notInstalled')}</p>
                {/if}
              </section>
            </Card>
            <Card>
              <section class="settings-card-section">
                <div class="settings-card-section__copy">
                  <h2>{t('settings.layoutThreshold.title')}</h2>
                  <p>{t('settings.layoutThreshold.description')}</p>
                </div>

                <label class="settings__field settings__field--stacked">
                  <span class="number-field-label">{t('settings.layoutThreshold.label')}</span>
                  <NumberField
                    bind:value={ocrLayoutThreshold}
                    min={LAYOUT_THRESHOLD_MIN}
                    max={LAYOUT_THRESHOLD_MAX}
                    step="0.05"
                    label={t('settings.layoutThreshold.label')}
                    decrementLabel={t('numberField.decrease')}
                    incrementLabel={t('numberField.increase')}
                  />
                  <span class="settings__hint">
                    {t('settings.layoutThreshold.hint', {
                      value: String(DEFAULT_LAYOUT_THRESHOLD),
                    })}
                  </span>
                </label>
              </section>
            </Card>
          {/if}
        </div>
      {:else if activeTab === 'localModels'}
        <div class="settings__provider-grid">
          {#if LOCAL_ML}
            <Card>
              <section class="settings-card-section">
                <div class="settings-card-section__copy">
                  <h2>
                    {t('settings.localModel.title', {
                      model: localModelFilename.trim() || localModel?.filename || '',
                    })}
                  </h2>
                  <p>{t('settings.localModel.description')}</p>
                </div>

                {#if localModel}
                  <div class="settings__local-model">
                    <div class="settings__local-model-row">
                      <span class="settings__label">{t('settings.localModel.status')}</span>
                      {#if localModel.exists}
                        <StatusBadge variant="success" size="xs">
                          {t('settings.localModel.found')}
                        </StatusBadge>
                        <span class="settings__local-model-size">
                          {formatBytes(localModel.size_bytes)}
                        </span>
                      {:else if localModel.can_auto_download}
                        <StatusBadge variant="warning" size="xs">
                          {t('settings.localModel.downloadable')}
                        </StatusBadge>
                      {:else}
                        <StatusBadge variant="warning" size="xs">
                          {t('settings.localModel.missing')}
                        </StatusBadge>
                      {/if}
                    </div>

                    <div class="settings__local-model-row">
                      <span class="settings__label">{t('settings.localModel.path')}</span>
                      <code class="settings__local-model-path">{localModel.path}</code>
                    </div>

                    {#if !localModel.exists}
                      <p class="settings__local-model-guide">
                        {t('settings.localModel.guide')}
                        <code>{localModel.filename}</code>
                      </p>

                      <div class="settings__field settings__field--stacked">
                        <label class="settings__label" for="local-model-filename-{paneId}">
                          {t('settings.localModel.filename')}
                        </label>
                        <Input
                          id="local-model-filename-{paneId}"
                          size="sm"
                          font="mono"
                          bind:value={localModelFilename}
                          placeholder={localModel?.filename ?? ''}
                        />
                      </div>

                      <div class="settings__field settings__field--stacked">
                        <label class="settings__label" for="local-model-source-{paneId}">
                          {t('settings.localModel.sourceUrl')}
                        </label>
                        <Input
                          id="local-model-source-{paneId}"
                          size="sm"
                          font="mono"
                          bind:value={localModelSourceUrl}
                          placeholder="https://…"
                        />
                      </div>

                      {#if downloading}
                        <div class="settings__download-progress">
                          <ProgressBar
                            value={downloadPct}
                            label={t('settings.localModel.downloading')}
                          />
                          <span class="settings__download-progress-text">
                            {downloadPct}% — {t('settings.localModel.downloading')}
                          </span>
                        </div>
                      {:else}
                        <Button
                          variant="primary"
                          size="sm"
                          onclick={handleDownloadModel}
                          disabled={!localModelSourceUrl.trim()}
                        >
                          {t('settings.localModel.download')}
                        </Button>
                      {/if}

                      {#if downloadError}
                        <p class="surface-message surface-message--error">{downloadError}</p>
                      {/if}
                    {/if}

                    <Button variant="secondary" size="sm" onclick={() => llmOpenModelsDir()}>
                      {t('settings.localModel.openFolder')}
                    </Button>
                  </div>
                {:else}
                  <p class="settings__hint">{t('settings.localModel.loading')}</p>
                {/if}
              </section>
            </Card>
          {/if}
          <Card>
            <section class="settings-card-section">
              <div class="settings-card-section__copy">
                <h2>{t('settings.localModels.bgeTitle')}</h2>
                <p>{t('settings.localModels.bgeDescription')}</p>
              </div>
              <div class="settings__field settings__field--stacked">
                <label class="settings__label" for="local-embedding-model-dir-{paneId}">
                  {t('settings.embeddingProvider.localPath')}
                </label>
                <Input
                  id="local-embedding-model-dir-{paneId}"
                  size="sm"
                  font="mono"
                  bind:value={localEmbeddingModelDir}
                  placeholder={t('settings.embeddingProvider.localPathPlaceholder')}
                />
                <p class="settings__hint">
                  {t('settings.embeddingProvider.localPathHint', { product: PRODUCT_NAME })}
                </p>
              </div>

              {#if localEmbeddingModel}
                <div class="settings__local-model">
                  <div class="settings__local-model-row">
                    <span class="settings__label">
                      {t('settings.embeddingProvider.localStatus')}
                    </span>
                    {#if localEmbeddingModel.available}
                      <StatusBadge variant="success" size="xs">
                        {t('settings.embeddingProvider.localComplete')}
                      </StatusBadge>
                    {:else}
                      <StatusBadge variant="warning" size="xs">
                        {t('settings.embeddingProvider.localIncomplete')}
                      </StatusBadge>
                    {/if}
                  </div>

                  <div class="settings__local-model-row">
                    <span class="settings__label">{t('settings.embeddingProvider.localPath')}</span>
                    <code class="settings__local-model-path">{localEmbeddingModel.directory}</code>
                  </div>

                  <p class="settings__hint">
                    {t('settings.embeddingProvider.localInstallHint', {
                      product: PRODUCT_NAME,
                      repo: localEmbeddingModel.source_repo,
                    })}
                  </p>

                  {#if localEmbeddingModel.missing_files.length > 0}
                    <ul class="settings__hint settings__file-list">
                      {#each localEmbeddingModel.missing_files as file (file.filename)}
                        <li>
                          <code>{file.filename}</code> ← {file.source_path} ({formatBytes(
                            file.size_bytes
                          )})
                        </li>
                      {/each}
                    </ul>
                  {/if}

                  {#if embeddingDownloading}
                    <div class="settings__download-progress">
                      <ProgressBar
                        value={embeddingDownloadPct}
                        label={t('settings.embeddingProvider.downloading')}
                      />
                      <span class="settings__download-progress-text">
                        {embeddingDownloadPct}% — {embeddingDownloadFile ||
                          t('settings.embeddingProvider.downloading')}
                      </span>
                    </div>
                  {:else if !localEmbeddingModel.available}
                    <Button variant="primary" size="sm" onclick={handleDownloadEmbeddingModel}>
                      {t('settings.embeddingProvider.installLocal')}
                    </Button>
                  {/if}

                  {#if embeddingDownloadError}
                    <p class="surface-message surface-message--error">{embeddingDownloadError}</p>
                  {/if}

                  <Button variant="secondary" size="sm" onclick={() => embeddingOpenModelsDir()}>
                    {t('settings.embeddingProvider.openLocalFolder')}
                  </Button>
                </div>
              {/if}
            </section>
          </Card>
          {#if LOCAL_ML}
            <Card>
              <section class="settings-card-section">
                <div class="settings-card-section__copy">
                  <h2>{t('settings.reranker.title')}</h2>
                  <p>{t('settings.reranker.description')}</p>
                </div>

                {#if localRerankerModel}
                  <div class="settings__local-model">
                    <div class="settings__local-model-row">
                      <span class="settings__label">{t('settings.reranker.title')}</span>
                      {#if localRerankerModel.available}
                        <StatusBadge variant="success" size="xs">
                          {t('settings.reranker.ready')}
                        </StatusBadge>
                      {:else}
                        <StatusBadge variant="warning" size="xs">
                          {t('settings.reranker.missing')}
                        </StatusBadge>
                      {/if}
                    </div>

                    <div class="settings__local-model-row">
                      <span class="settings__label">
                        {t('settings.embeddingProvider.localPath')}
                      </span>
                      <code class="settings__local-model-path">{localRerankerModel.directory}</code>
                    </div>

                    <p class="settings__hint">
                      {t('settings.reranker.installHint', { repo: localRerankerModel.sourceRepo })}
                    </p>

                    {#if rerankerDownloading}
                      <div class="settings__download-progress">
                        <ProgressBar
                          value={rerankerDownloadPct}
                          label={t('settings.reranker.downloading')}
                        />
                        <span class="settings__download-progress-text">
                          {rerankerDownloadPct}% — {rerankerDownloadFile ||
                            t('settings.reranker.downloading')}
                        </span>
                      </div>
                    {:else if !localRerankerModel.available}
                      <Button variant="primary" size="sm" onclick={handleDownloadRerankerModel}>
                        {t('settings.reranker.install')}
                      </Button>
                    {/if}

                    {#if rerankerDownloadError}
                      <p class="surface-message surface-message--error">{rerankerDownloadError}</p>
                    {/if}

                    <Button variant="secondary" size="sm" onclick={() => rerankerOpenModelsDir()}>
                      {t('settings.reranker.openFolder')}
                    </Button>
                  </div>
                {:else}
                  <p class="settings__hint">{t('settings.localModel.loading')}</p>
                {/if}
              </section>
            </Card>
          {/if}
          <Card>
            <section class="settings-card-section">
              <div class="settings-card-section__copy">
                <h2>{t('settings.localModels.parakeetTitle')}</h2>
                <p>{t('settings.localModels.parakeetDescription')}</p>
              </div>
              {#if parakeetModel}
                <div class="settings__local-model">
                  {#if parakeetModel.installed}
                    <p class="settings__hint">{t('settings.parakeetModel.ready')}</p>
                  {:else if parakeetDownloading}
                    <div class="settings__download-progress">
                      <ProgressBar
                        value={parakeetDownloadPct}
                        label={t('settings.parakeetModel.downloading')}
                      />
                      <span class="settings__download-progress-text">
                        {parakeetDownloadPct}% — {t('settings.parakeetModel.downloading')}
                      </span>
                    </div>
                  {:else}
                    <p class="settings__hint">{t('settings.parakeetModel.missing')}</p>
                    <Button variant="primary" size="sm" onclick={handleDownloadParakeet}>
                      {t('settings.parakeetModel.download', {
                        size: formatBytes(parakeetModel.missing_bytes),
                      })}
                    </Button>
                  {/if}
                  {#if parakeetDownloadError}
                    <p class="surface-message surface-message--error">
                      {parakeetDownloadError}
                      <Button variant="secondary" size="sm" onclick={handleDownloadParakeet}>
                        {t('settings.parakeetModel.retry')}
                      </Button>
                    </p>
                  {/if}
                </div>
              {/if}
            </section>
          </Card>
          {#snippet llamaServerStatus(info: {
            server_present: boolean
            server_source: LlamaServerSource
            gpu_fits: boolean
            min_vram_gb: number
          })}
            {#if info.server_source !== 'requires_gpu' && !info.gpu_fits}
              <p class="settings__hint">
                {t('settings.llamaServer.notEnoughVram', { gb: info.min_vram_gb })}
              </p>
            {/if}
            {#if !info.server_present}
              {#if info.server_source === 'download'}
                <p class="settings__hint">{t('settings.llamaServer.missing')}</p>
                {#if llamaServerDownloading}
                  <div class="settings__download-progress">
                    <ProgressBar
                      value={llamaServerDownloadPct}
                      label={t('settings.llamaServer.downloading')}
                    />
                    <span class="settings__download-progress-text">
                      {llamaServerDownloadPct}% — {t('settings.llamaServer.downloading')}
                    </span>
                  </div>
                {:else}
                  <Button variant="primary" size="sm" onclick={handleDownloadLlamaServer}>
                    {t('settings.llamaServer.download')}
                  </Button>
                {/if}
                {#if llamaServerDownloadError}
                  <p class="surface-message surface-message--error">
                    {llamaServerDownloadError}
                    <Button variant="secondary" size="sm" onclick={handleDownloadLlamaServer}>
                      {t('settings.llamaServer.retry')}
                    </Button>
                  </p>
                {/if}
              {:else if info.server_source === 'requires_gpu'}
                <p class="settings__hint">{t('settings.llamaServer.requiresGpu')}</p>
              {:else}
                <p class="settings__hint">{t('settings.glmOcrLocal.serverMissing')}</p>
              {/if}
            {/if}
          {/snippet}

          <Card>
            <section class="settings-card-section">
              <div class="settings-card-section__copy">
                <h2>{t('settings.localModels.glmOcrTitle')}</h2>
                <p>{t('settings.localModels.glmOcrDescription')}</p>
              </div>
              {#if glmOcrLocal}
                <div class="settings__local-model">
                  <div class="settings__local-model-row">
                    {#if glmOcrLocal.model_present && glmOcrLocal.mmproj_present}
                      <StatusBadge variant="success" size="xs">
                        {t('settings.glmOcrLocal.modelsReady')}
                      </StatusBadge>
                    {:else}
                      <!-- The badge holds the state; the file names, long enough to
                             overflow a one-line pill, sit beside it. -->
                      <StatusBadge variant="warning" size="xs">
                        {t('settings.glmOcrLocal.modelsMissing')}
                      </StatusBadge>
                      <code class="settings__local-model-path">
                        {[
                          !glmOcrLocal.model_present && 'GLM-OCR-Q8_0.gguf',
                          !glmOcrLocal.mmproj_present && 'mmproj-GLM-OCR-Q8_0.gguf',
                        ]
                          .filter(Boolean)
                          .join(' ')}
                      </code>
                    {/if}
                  </div>

                  {#if !glmOcrLocal.gpu_fits && (!glmOcrLocal.model_present || !glmOcrLocal.mmproj_present)}
                    <p class="settings__hint">
                      {t('settings.localModels.needsGpu', { gb: glmOcrLocal.min_vram_gb })}
                    </p>
                  {:else}
                    {@render llamaServerStatus(glmOcrLocal)}
                  {/if}

                  {#if glmOcrDownloading}
                    <div class="settings__download-progress">
                      <ProgressBar
                        value={glmOcrDownloadPct}
                        label={t('settings.glmOcrLocal.downloading')}
                      />
                      <span class="settings__download-progress-text">
                        {glmOcrDownloadPct}% — {t('settings.glmOcrLocal.downloading')}
                      </span>
                    </div>
                  {:else if glmOcrLocal.gpu_fits && (!glmOcrLocal.model_present || !glmOcrLocal.mmproj_present)}
                    <Button variant="primary" size="sm" onclick={handleDownloadGlmOcrModels}>
                      {t('settings.glmOcrLocal.download')}
                    </Button>
                  {/if}

                  {#if !glmOcrDownloading && (glmOcrLocal.model_present || glmOcrLocal.mmproj_present)}
                    {#if !glmOcrLocal.gpu_fits}
                      <p class="settings__hint">
                        {t('settings.localModels.deleteToFree', {
                          gb: formatGb(LOCAL_VISION_MODELS.glmOcr.gb),
                        })}
                      </p>
                    {/if}
                    <Button
                      variant="secondary"
                      size="sm"
                      onclick={() => openDeleteModels('glmOcr')}
                    >
                      {t('settings.localModels.deleteModels')}
                    </Button>
                  {/if}

                  {#if glmOcrDownloadError}
                    <p class="surface-message surface-message--error">
                      {glmOcrDownloadError}
                      <Button variant="secondary" size="sm" onclick={handleDownloadGlmOcrModels}>
                        {t('settings.glmOcrLocal.retry')}
                      </Button>
                    </p>
                  {/if}
                </div>
              {/if}
            </section>
          </Card>
          <Card>
            <section class="settings-card-section">
              <div class="settings-card-section__copy">
                <h2>{t('settings.localModels.paddleVlTitle')}</h2>
                <p>{t('settings.localModels.paddleVlDescription')}</p>
              </div>
              {#if paddleVlLocal}
                <div class="settings__local-model">
                  <div class="settings__local-model-row">
                    {#if paddleVlLocal.model_present && paddleVlLocal.mmproj_present}
                      <StatusBadge variant="success" size="xs">
                        {t('settings.paddleVlLocal.modelsReady')}
                      </StatusBadge>
                    {:else}
                      <!-- The badge holds the state; the file names, long enough to
                             overflow a one-line pill, sit beside it. -->
                      <StatusBadge variant="warning" size="xs">
                        {t('settings.glmOcrLocal.modelsMissing')}
                      </StatusBadge>
                      <code class="settings__local-model-path">
                        {[
                          !paddleVlLocal.model_present && 'PaddleOCR-VL-1.6-GGUF.gguf',
                          !paddleVlLocal.mmproj_present && 'PaddleOCR-VL-1.6-GGUF-mmproj.gguf',
                        ]
                          .filter(Boolean)
                          .join(' ')}
                      </code>
                    {/if}
                  </div>

                  {#if !paddleVlLocal.gpu_fits && (!paddleVlLocal.model_present || !paddleVlLocal.mmproj_present)}
                    <p class="settings__hint">
                      {t('settings.localModels.needsGpu', { gb: paddleVlLocal.min_vram_gb })}
                    </p>
                  {:else}
                    {@render llamaServerStatus(paddleVlLocal)}
                  {/if}

                  {#if paddleVlDownloading}
                    <div class="settings__download-progress">
                      <ProgressBar
                        value={paddleVlDownloadPct}
                        label={t('settings.glmOcrLocal.downloading')}
                      />
                      <span class="settings__download-progress-text">
                        {paddleVlDownloadPct}% — {t('settings.glmOcrLocal.downloading')}
                      </span>
                    </div>
                  {:else if paddleVlLocal.gpu_fits && (!paddleVlLocal.model_present || !paddleVlLocal.mmproj_present)}
                    <Button variant="primary" size="sm" onclick={handleDownloadPaddleVlModels}>
                      {t('settings.paddleVlLocal.download')}
                    </Button>
                  {/if}

                  {#if !paddleVlDownloading && (paddleVlLocal.model_present || paddleVlLocal.mmproj_present)}
                    {#if !paddleVlLocal.gpu_fits}
                      <p class="settings__hint">
                        {t('settings.localModels.deleteToFree', {
                          gb: formatGb(LOCAL_VISION_MODELS.paddleVl.gb),
                        })}
                      </p>
                    {/if}
                    <Button
                      variant="secondary"
                      size="sm"
                      onclick={() => openDeleteModels('paddleVl')}
                    >
                      {t('settings.localModels.deleteModels')}
                    </Button>
                  {/if}

                  {#if paddleVlDownloadError}
                    <p class="surface-message surface-message--error">
                      {paddleVlDownloadError}
                      <Button variant="secondary" size="sm" onclick={handleDownloadPaddleVlModels}>
                        {t('settings.glmOcrLocal.retry')}
                      </Button>
                    </p>
                  {/if}
                </div>
              {/if}
            </section>
          </Card>
          <Card>
            <section class="settings-card-section">
              <div class="settings-card-section__copy">
                <h2>{t('settings.localModels.ppocrV6Title')}</h2>
                <p>{t('settings.localModels.ppocrV6Description')}</p>
              </div>
              {#if ppocrV6Local}
                <div class="settings__local-model">
                  <div class="settings__local-model-row">
                    {#if ppocrV6Local.installed}
                      <StatusBadge variant="success" size="xs">
                        {t('settings.ppocrV6Local.modelsReady')}
                      </StatusBadge>
                    {:else}
                      <StatusBadge variant="warning" size="xs">
                        {t('settings.glmOcrLocal.modelsMissing')}
                      </StatusBadge>
                      <code class="settings__local-model-path">
                        PP-OCRv6_tiny_det.mnn PP-OCRv6_tiny_rec.mnn ppocr_keys_v6_tiny.txt
                      </code>
                    {/if}
                  </div>

                  {#if ppocrV6Downloading}
                    <div class="settings__download-progress">
                      <ProgressBar
                        value={ppocrV6DownloadPct}
                        label={t('settings.glmOcrLocal.downloading')}
                      />
                      <span class="settings__download-progress-text">
                        {ppocrV6DownloadPct}% — {t('settings.glmOcrLocal.downloading')}
                      </span>
                    </div>
                  {:else if ppocrV6Local.installed}
                    <Button variant="secondary" size="sm" onclick={handleDeletePpocrV6Models}>
                      {t('settings.ppocrV6Local.delete')}
                    </Button>
                  {:else}
                    <Button variant="primary" size="sm" onclick={handleDownloadPpocrV6Models}>
                      {t('settings.ppocrV6Local.download')}
                    </Button>
                  {/if}

                  {#if ppocrV6DownloadError}
                    <p class="surface-message surface-message--error">
                      {ppocrV6DownloadError}
                      <Button variant="secondary" size="sm" onclick={handleDownloadPpocrV6Models}>
                        {t('settings.glmOcrLocal.retry')}
                      </Button>
                    </p>
                  {/if}
                </div>
              {/if}
            </section>
          </Card>
          <Card>
            <section class="settings-card-section">
              <div class="settings-card-section__copy">
                <h2>{t('settings.qwenCorrectLocal.title')}</h2>
                <p>{t('settings.qwenCorrectLocal.description')}</p>
              </div>
              {#if qwenLocal}
                <div class="settings__local-model">
                  <div class="settings__local-model-row">
                    {#if qwenLocal.model_present && qwenLocal.mmproj_present}
                      <StatusBadge variant="success" size="xs">
                        {t('settings.qwenCorrectLocal.modelsReady')}
                      </StatusBadge>
                    {:else}
                      <StatusBadge variant="warning" size="xs">
                        {t('settings.qwenCorrectLocal.modelsMissing')}
                      </StatusBadge>
                      <code class="settings__local-model-path">
                        {[
                          !qwenLocal.model_present && 'Qwen3VL-4B-Instruct-Q4_K_M.gguf',
                          !qwenLocal.mmproj_present && 'mmproj-Qwen3VL-4B-Instruct-Q8_0.gguf',
                        ]
                          .filter(Boolean)
                          .join(' ')}
                      </code>
                    {/if}
                  </div>
                  {#if !qwenLocal.gpu_fits && (!qwenLocal.model_present || !qwenLocal.mmproj_present)}
                    <p class="settings__hint">
                      {t('settings.localModels.needsGpu', { gb: qwenLocal.min_vram_gb })}
                    </p>
                  {:else}
                    {@render llamaServerStatus(qwenLocal)}
                  {/if}

                  {#if qwenDownloading}
                    <div class="settings__download-progress">
                      <ProgressBar
                        value={qwenDownloadPct}
                        label={t('settings.qwenCorrectLocal.downloading')}
                      />
                      <span class="settings__download-progress-text">
                        {qwenDownloadPct}% — {t('settings.qwenCorrectLocal.downloading')}
                      </span>
                    </div>
                  {:else if qwenLocal.gpu_fits && (!qwenLocal.model_present || !qwenLocal.mmproj_present)}
                    <Button variant="primary" size="sm" onclick={handleDownloadQwenModels}>
                      {t('settings.qwenCorrectLocal.download')}
                    </Button>
                  {/if}

                  {#if !qwenDownloading && (qwenLocal.model_present || qwenLocal.mmproj_present)}
                    {#if !qwenLocal.gpu_fits}
                      <p class="settings__hint">
                        {t('settings.localModels.deleteToFree', {
                          gb: formatGb(LOCAL_VISION_MODELS.qwen.gb),
                        })}
                      </p>
                    {/if}
                    <Button variant="secondary" size="sm" onclick={() => openDeleteModels('qwen')}>
                      {t('settings.localModels.deleteModels')}
                    </Button>
                  {/if}

                  {#if qwenDownloadError}
                    <p class="surface-message surface-message--error">
                      {qwenDownloadError}
                      <Button variant="secondary" size="sm" onclick={handleDownloadQwenModels}>
                        {t('settings.qwenCorrectLocal.retry')}
                      </Button>
                    </p>
                  {/if}
                </div>
              {/if}
            </section>
          </Card>
        </div>
      {:else}
        {#snippet apiSwitch(provider: ClearableKey)}
          <Checkbox bind:checked={enabledApis[provider]}>
            <strong>{t('settings.apiSwitch.label')}</strong>
            <span class="settings__check-desc">
              {enabledApis[provider]
                ? t('settings.apiSwitch.on', { service: CLEARABLE_KEY_SERVICES[provider] })
                : t('settings.apiSwitch.off', { service: CLEARABLE_KEY_SERVICES[provider] })}
            </span>
          </Checkbox>
        {/snippet}
        <div class="settings__provider-grid">
          <Card>
            <section class="settings-card-section">
              <div class="settings-card-section__copy">
                <!-- Title and the key link share the line; the description sits
                 under both. Three stacked lines was most of this card's
                 height, and two of them were one word wide. -->
                <div class="settings-card-section__head">
                  <h2>{t('settings.openrouter.title')}</h2>
                  <a
                    class="settings__provider-link"
                    href={PROVIDER_LINKS.openrouter}
                    onclick={(event) =>
                      openProviderLink(event, PROVIDER_LINKS.openrouter, 'OpenRouter')}
                    aria-label={t('settings.getApiKeyLink', { provider: 'OpenRouter' })}
                  >
                    <!-- Short on screen, but three links reading "Obtener API
                     key" would be three identical accessible names: the label
                     keeps the provider for anyone who cannot see which card
                     the link sits in. -->
                    <span>{t('settings.getApiKeyShort')}</span>
                    <ActionIcon name="external-link" size={14} />
                  </a>
                </div>
                <p>{t('settings.openrouter.description')}</p>
              </div>
              {@render apiSwitch('openrouter')}
              <!-- ENT-004b: the provider switch is independent from the key
               switch above. Disabling keeps the key and every model row. -->
              <Checkbox bind:checked={openrouterEnabled}>
                <strong>{t('settings.provider.enabled')}</strong>
                <span class="settings__check-desc">
                  {openrouterEnabled
                    ? t('settings.provider.enabledOn', { service: 'OpenRouter' })
                    : t('settings.provider.enabledOff', { service: 'OpenRouter' })}
                </span>
              </Checkbox>

              <div class="settings__field settings__field--stacked">
                <label class="settings__label" for="api-key-{paneId}">{t('settings.apiKey')}</label>
                <div class="settings__input-row">
                  <div class="settings__key-field">
                    <Input
                      id="api-key-{paneId}"
                      type={showApiKey ? 'text' : 'password'}
                      size="sm"
                      font="mono"
                      bind:value={apiKey}
                      placeholder={t('settings.apiKeyPlaceholder')}
                    />
                  </div>
                  <IconButton
                    variant="secondary"
                    size="sm"
                    onclick={() => (showApiKey = !showApiKey)}
                    title={showApiKey ? t('settings.hideApiKey') : t('settings.showApiKey')}
                    label={showApiKey ? t('settings.hideApiKey') : t('settings.showApiKey')}
                  >
                    <ActionIcon name={showApiKey ? 'eye-off' : 'eye'} size={14} />
                  </IconButton>
                  {#if maskedApiKey}
                    <IconButton
                      variant="secondary"
                      size="sm"
                      onclick={() => requestClearKey('openrouter')}
                      title={t('settings.clearKey', { service: 'OpenRouter' })}
                      label={t('settings.clearKey', { service: 'OpenRouter' })}
                    >
                      <ActionIcon name="delete" size={14} />
                    </IconButton>
                  {/if}
                  <div class="settings__key-action">
                    <Button
                      variant="secondary"
                      size="sm"
                      onclick={handleTestConnection}
                      disabled={testing || !hasOpenRouterCredential}
                    >
                      {testing ? t('settings.testingConnection') : t('settings.testConnection')}
                    </Button>
                  </div>
                </div>

                {#if openRouterKeyStatus}
                  <p
                    class="settings__hint settings__key-status"
                    class:settings__key-status--warn={openRouterKeyStatus.warn}
                  >
                    <ActionIcon
                      name={openRouterKeyStatus.warn ? 'triangle-alert' : 'circle-check'}
                      size={12}
                    />
                    <span>{openRouterKeyStatus.text}</span>
                  </p>
                {:else if !apiKey.trim()}
                  <p class="settings__hint">{t('settings.keyNotConfigured')}</p>
                {/if}

                {#if testResult}
                  <p
                    class="surface-message settings__feedback"
                    class:surface-message--success={testResult.success}
                    class:surface-message--error={!testResult.success}
                  >
                    {testResult.message}
                  </p>
                {/if}
              </div>

              <div class="settings__field settings__field--stacked">
                <!-- The two model names are short and belong together, so they
                 share a row once the card is wide enough for both and fall
                 back to one column when it is not. -->
                <div class="settings__model-fields">
                  <ModelPicker
                    provider={generalRoute}
                    {enabledProviders}
                    localOffered={localOfferedFor('general')}
                    route={generalRoute}
                    customUrl={openaiCompatibleBaseUrl}
                    value={displayedGeneralModel}
                    onpick={chooseGeneralModel}
                    label={t('settings.model')}
                    placeholder={t('settings.modelPlaceholder')}
                    autoNote={showAutoNote}
                  />
                  <Input
                    label={t('settings.embeddingProvider.model')}
                    type="text"
                    size="sm"
                    bind:value={embeddingModel}
                    placeholder={DEFAULT_OPENROUTER_EMBEDDING_MODEL}
                  />
                </div>

                <p class="settings__hint">{t('settings.embeddingProvider.modelHint')}</p>
              </div>
            </section>
          </Card>

          <Card>
            <section class="settings-card-section">
              <div class="settings-card-section__copy">
                <div class="settings-card-section__head">
                  <h2>{t('settings.customServer.title')}</h2>
                </div>
                <p>{t('settings.customServer.description')}</p>
              </div>
              <!-- ENT-004b: independent from OpenRouter. Disabling keeps the
               URL and every model row; the URL alone never switches a flow. -->
              <Checkbox bind:checked={customServerEnabled}>
                <strong>{t('settings.provider.enabled')}</strong>
                <span class="settings__check-desc">
                  {customServerEnabled
                    ? t('settings.provider.enabledOn', {
                        service: t('settings.customServer.title'),
                      })
                    : t('settings.provider.enabledOff', {
                        service: t('settings.customServer.title'),
                      })}
                </span>
              </Checkbox>

              <div class="settings__field settings__field--stacked">
                <label class="settings__label" for="openai-base-url-{paneId}">
                  {t('settings.openaiCompatibleBaseUrl.label')}
                </label>
                <div class="settings__input-row">
                  <div class="settings__key-field">
                    <Input
                      id="openai-base-url-{paneId}"
                      size="sm"
                      font="mono"
                      bind:value={openaiCompatibleBaseUrl}
                      placeholder="http://127.0.0.1:11434"
                    />
                  </div>
                  <div class="settings__key-action">
                    <Button
                      variant="secondary"
                      size="sm"
                      onclick={handleTestCustomServer}
                      disabled={customTesting}
                    >
                      {customTesting
                        ? t('settings.customServer.testingConnection')
                        : t('settings.customServer.testConnection')}
                    </Button>
                  </div>
                </div>
                <p class="settings__hint">{t('settings.openaiCompatibleBaseUrl.description')}</p>
                {#if customTestResult}
                  <p
                    class="surface-message settings__feedback"
                    class:surface-message--success={customTestResult.success}
                    class:surface-message--error={!customTestResult.success}
                  >
                    {customTestResult.message}
                  </p>
                {/if}
                <div>
                  <Button variant="secondary" size="sm" onclick={() => (activeTab = 'modelParams')}>
                    {t('settings.openaiCompatibleBaseUrl.openModelParams')}
                  </Button>
                </div>
              </div>
            </section>
          </Card>

          <VercelFallbackCard />
          <Card>
            <section class="settings-card-section">
              <div class="settings-card-section__copy">
                <!-- Title and the key link share the line; the description sits
                 under both. Three stacked lines was most of this card's
                 height, and two of them were one word wide. -->
                <div class="settings-card-section__head">
                  <h2>{t('settings.assemblyai.title')}</h2>
                  <a
                    class="settings__provider-link"
                    href={PROVIDER_LINKS.assemblyai}
                    onclick={(event) =>
                      openProviderLink(event, PROVIDER_LINKS.assemblyai, 'AssemblyAI')}
                    aria-label={t('settings.getApiKeyLink', { provider: 'AssemblyAI' })}
                  >
                    <!-- Short on screen, but three links reading "Obtener API
                     key" would be three identical accessible names: the label
                     keeps the provider for anyone who cannot see which card
                     the link sits in. -->
                    <span>{t('settings.getApiKeyShort')}</span>
                    <ActionIcon name="external-link" size={14} />
                  </a>
                </div>
                <p>{t('settings.assemblyai.description')}</p>
              </div>
              {@render apiSwitch('assemblyai')}

              <div class="settings__field settings__field--stacked">
                <label class="settings__label" for="assemblyai-api-key-{paneId}">
                  {t('settings.apiKey')}
                </label>
                <div class="settings__input-row">
                  <div class="settings__key-field">
                    <Input
                      id="assemblyai-api-key-{paneId}"
                      type={showAssemblyAiApiKey ? 'text' : 'password'}
                      size="sm"
                      font="mono"
                      bind:value={assemblyAiApiKey}
                      placeholder={t('settings.assemblyAiApiKeyPlaceholder')}
                    />
                  </div>
                  <IconButton
                    variant="secondary"
                    size="sm"
                    onclick={() => (showAssemblyAiApiKey = !showAssemblyAiApiKey)}
                    title={showAssemblyAiApiKey
                      ? t('settings.hideApiKey')
                      : t('settings.showApiKey')}
                    label={showAssemblyAiApiKey
                      ? t('settings.hideApiKey')
                      : t('settings.showApiKey')}
                  >
                    <ActionIcon name={showAssemblyAiApiKey ? 'eye-off' : 'eye'} size={14} />
                  </IconButton>
                  {#if maskedAssemblyAiApiKey}
                    <IconButton
                      variant="secondary"
                      size="sm"
                      onclick={() => requestClearKey('assemblyai')}
                      title={t('settings.clearKey', { service: 'AssemblyAI' })}
                      label={t('settings.clearKey', { service: 'AssemblyAI' })}
                    >
                      <ActionIcon name="delete" size={14} />
                    </IconButton>
                  {/if}
                  <div class="settings__key-action">
                    <Button
                      variant="secondary"
                      size="sm"
                      onclick={handleTestAssemblyAiConnection}
                      disabled={testingAssemblyAi || !hasAssemblyAiCredential}
                    >
                      {testingAssemblyAi
                        ? t('settings.testingConnection')
                        : t('settings.testConnection')}
                    </Button>
                  </div>
                </div>

                {#if assemblyAiKeyStatus}
                  <p
                    class="settings__hint settings__key-status"
                    class:settings__key-status--warn={assemblyAiKeyStatus.warn}
                  >
                    <ActionIcon
                      name={assemblyAiKeyStatus.warn ? 'triangle-alert' : 'circle-check'}
                      size={12}
                    />
                    <span>{assemblyAiKeyStatus.text}</span>
                  </p>
                {:else if !assemblyAiApiKey.trim()}
                  <p class="settings__hint">{t('settings.keyNotConfigured')}</p>
                {/if}

                {#if assemblyAiTestResult}
                  <p
                    class="surface-message settings__feedback"
                    class:surface-message--success={assemblyAiTestResult.success}
                    class:surface-message--error={!assemblyAiTestResult.success}
                  >
                    {assemblyAiTestResult.message}
                  </p>
                {/if}
              </div>

              <div class="settings__field settings__field--stacked">
                <!-- Label and control on one line: a whole block for a two-option
                 choice was the tallest thing in this card. -->
                <div class="settings__inline-field">
                  <span class="settings__label" id="assemblyai-speaker-labels-label-{paneId}">
                    {t('settings.assemblyAiSpeakerLabels')}
                  </span>
                  <ToolbarMenu
                    label={t('settings.assemblyAiSpeakerLabels')}
                    items={speakerLabelItems}
                  >
                    {#snippet trigger(props, { open })}
                      <!-- Named by the visible label and its own value, read
                         together: the trigger lists itself in aria-labelledby. -->
                      <SelectTrigger
                        {...props}
                        id="assemblyai-speaker-labels-value-{paneId}"
                        size="sm"
                        {open}
                        label={speakerLabelValue}
                        aria-labelledby="assemblyai-speaker-labels-label-{paneId} assemblyai-speaker-labels-value-{paneId}"
                      />
                    {/snippet}
                  </ToolbarMenu>
                </div>
                <p class="settings__hint">{t('settings.assemblyAiSpeakerLabelsHint')}</p>
              </div>
            </section>
          </Card>
          <Card>
            <section class="settings-card-section">
              <div class="settings-card-section__copy">
                <!-- Title and the key link share the line; the description sits
                 under both. Three stacked lines was most of this card's
                 height, and two of them were one word wide. -->
                <div class="settings-card-section__head">
                  <h2>{t('settings.glmOcr.title')}</h2>
                  <a
                    class="settings__provider-link"
                    href={PROVIDER_LINKS.glmOcr}
                    onclick={(event) => openProviderLink(event, PROVIDER_LINKS.glmOcr, 'Z.ai')}
                    aria-label={t('settings.getApiKeyLink', { provider: 'Z.ai' })}
                  >
                    <!-- Short on screen, but three links reading "Obtener API
                     key" would be three identical accessible names: the label
                     keeps the provider for anyone who cannot see which card
                     the link sits in. -->
                    <span>{t('settings.getApiKeyShort')}</span>
                    <ActionIcon name="external-link" size={14} />
                  </a>
                </div>
                <p>{t('settings.glmOcr.description')}</p>
              </div>
              {@render apiSwitch('glmOcr')}

              <div class="settings__field settings__field--stacked">
                <label class="settings__label" for="glm-ocr-api-key-{paneId}">
                  {t('settings.apiKey')}
                </label>
                <div class="settings__input-row">
                  <div class="settings__key-field">
                    <Input
                      id="glm-ocr-api-key-{paneId}"
                      type={showGlmOcrApiKey ? 'text' : 'password'}
                      size="sm"
                      font="mono"
                      bind:value={glmOcrApiKey}
                      placeholder={t('settings.glmOcrApiKeyPlaceholder')}
                    />
                  </div>
                  <IconButton
                    variant="secondary"
                    size="sm"
                    onclick={() => (showGlmOcrApiKey = !showGlmOcrApiKey)}
                    title={showGlmOcrApiKey ? t('settings.hideApiKey') : t('settings.showApiKey')}
                    label={showGlmOcrApiKey ? t('settings.hideApiKey') : t('settings.showApiKey')}
                  >
                    <ActionIcon name={showGlmOcrApiKey ? 'eye-off' : 'eye'} size={14} />
                  </IconButton>
                  {#if maskedGlmOcrApiKey}
                    <IconButton
                      variant="secondary"
                      size="sm"
                      onclick={() => requestClearKey('glmOcr')}
                      title={t('settings.clearKey', { service: 'GLM-OCR' })}
                      label={t('settings.clearKey', { service: 'GLM-OCR' })}
                    >
                      <ActionIcon name="delete" size={14} />
                    </IconButton>
                  {/if}
                  <div class="settings__key-action">
                    <Button
                      variant="secondary"
                      size="sm"
                      onclick={handleTestGlmOcrConnection}
                      disabled={testingGlmOcr || !hasGlmOcrCredential}
                    >
                      {testingGlmOcr
                        ? t('settings.testingConnection')
                        : t('settings.testConnection')}
                    </Button>
                  </div>
                </div>

                {#if glmOcrKeyStatus}
                  <p
                    class="settings__hint settings__key-status"
                    class:settings__key-status--warn={glmOcrKeyStatus.warn}
                  >
                    <ActionIcon
                      name={glmOcrKeyStatus.warn ? 'triangle-alert' : 'circle-check'}
                      size={12}
                    />
                    <span>{glmOcrKeyStatus.text}</span>
                  </p>
                {:else if !glmOcrApiKey.trim()}
                  <p class="settings__hint">{t('settings.keyNotConfigured')}</p>
                {/if}

                {#if glmOcrTestResult}
                  <p
                    class="surface-message settings__feedback"
                    class:surface-message--success={glmOcrTestResult.success}
                    class:surface-message--error={!glmOcrTestResult.success}
                  >
                    {glmOcrTestResult.message}
                  </p>
                {/if}
              </div>
            </section>
          </Card>

          <Card>
            <section class="settings-card-section">
              <div class="settings-card-section__copy">
                <div class="settings-card-section__head">
                  <h2>{t('settings.zotero.title')}</h2>
                  <a
                    class="settings__provider-link"
                    href={PROVIDER_LINKS.zotero}
                    onclick={(event) => openProviderLink(event, PROVIDER_LINKS.zotero, 'Zotero')}
                    aria-label={t('settings.getApiKeyLink', { provider: 'Zotero' })}
                  >
                    <span>{t('settings.getApiKeyShort')}</span>
                    <ActionIcon name="external-link" size={14} />
                  </a>
                </div>
                <p>{t('settings.zotero.description')}</p>
              </div>
              {@render apiSwitch('zotero')}

              <div class="settings__field settings__field--stacked">
                <label class="settings__label" for="zotero-api-key-{paneId}">
                  {t('settings.zotero.keyLabel')}
                </label>
                <div class="settings__input-row">
                  <div class="settings__key-field">
                    <Input
                      id="zotero-api-key-{paneId}"
                      type={showZoteroApiKey ? 'text' : 'password'}
                      size="sm"
                      font="mono"
                      bind:value={zoteroApiKey}
                      placeholder={t('settings.zotero.keyPlaceholder')}
                      autocomplete="off"
                    />
                  </div>
                  <IconButton
                    variant="secondary"
                    size="sm"
                    onclick={() => (showZoteroApiKey = !showZoteroApiKey)}
                    title={showZoteroApiKey ? t('settings.hideApiKey') : t('settings.showApiKey')}
                    label={showZoteroApiKey ? t('settings.hideApiKey') : t('settings.showApiKey')}
                  >
                    <ActionIcon name={showZoteroApiKey ? 'eye-off' : 'eye'} size={14} />
                  </IconButton>
                  {#if maskedZoteroApiKey}
                    <IconButton
                      variant="secondary"
                      size="sm"
                      onclick={() => requestClearKey('zotero')}
                      title={t('settings.clearKey', { service: 'Zotero' })}
                      label={t('settings.clearKey', { service: 'Zotero' })}
                    >
                      <ActionIcon name="delete" size={14} />
                    </IconButton>
                  {/if}
                  <div class="settings__key-action">
                    <Button
                      variant="secondary"
                      size="sm"
                      onclick={handleVerifyZoteroKey}
                      disabled={verifyingZotero || !hasZoteroCredential}
                    >
                      {verifyingZotero
                        ? t('settings.zotero.verifying')
                        : t('settings.zotero.verify')}
                    </Button>
                  </div>
                </div>

                {#if zoteroKeyStatus}
                  <p
                    class="settings__hint settings__key-status"
                    class:settings__key-status--warn={zoteroKeyStatus.warn}
                  >
                    <ActionIcon
                      name={zoteroKeyStatus.warn ? 'triangle-alert' : 'circle-check'}
                      size={12}
                    />
                    <span>{zoteroKeyStatus.text}</span>
                  </p>
                {:else if !zoteroApiKey.trim()}
                  <p class="settings__hint">{t('settings.keyNotConfigured')}</p>
                {/if}

                <p class="settings__hint">{t('settings.zotero.syncNote')}</p>

                {#if zoteroCheck?.state === 'valid'}
                  <ul class="surface-message surface-message--success settings__access-list">
                    {#each zoteroAccessLines as line (line)}
                      <li>{line}</li>
                    {/each}
                  </ul>
                {:else if zoteroCheck?.state === 'invalid_key'}
                  <p class="surface-message surface-message--error settings__feedback">
                    {t('settings.zotero.invalidKey')}
                  </p>
                {:else if zoteroCheck?.state === 'unreachable'}
                  <p class="surface-message surface-message--error settings__feedback">
                    {t('settings.zotero.unreachable')}
                  </p>
                {:else if zoteroError}
                  <p class="surface-message surface-message--error settings__feedback">
                    {zoteroError}
                  </p>
                {/if}
              </div>
            </section>
          </Card>
        </div>
      {/if}
    {:else if activeTab === 'prompts'}
      {#if saveFeedback}
        <p
          class="surface-message"
          class:surface-message--error={saveFeedback.tone === 'error'}
          class:surface-message--success={saveFeedback.tone === 'success'}
        >
          {saveFeedback.text}
        </p>
      {/if}

      <Card>
        <section class="settings-card-section settings-card-section--vertical">
          <div class="settings-card-section__copy">
            <h2>{t('settings.prompts.title')}</h2>
            <p>
              {t('settings.prompts.descriptionLead')} <code>{'{text}'}</code>
              {t('settings.prompts.descriptionTrail')}
            </p>
          </div>

          <div class="settings__prompt-grid">
            <div class="settings__field settings__field--stacked settings__prompt-card">
              <Textarea
                label="OCR correction prompt"
                font="mono"
                rows={14}
                bind:value={ocrCorrectionPrompt}
              />
              {#if promptValidationFeedback.ocrCorrectionPrompt}
                <p
                  class="settings__validation"
                  class:settings__validation--error={promptValidationFeedback.ocrCorrectionPrompt
                    .tone === 'error'}
                >
                  {promptValidationFeedback.ocrCorrectionPrompt.text}
                </p>
              {/if}
              <div class="settings__button-row">
                <Button
                  variant="secondary"
                  size="sm"
                  onclick={() => validatePrompt('ocrCorrectionPrompt')}
                >
                  {t('settings.prompts.validate')}
                </Button>
                <Button
                  variant="secondary"
                  size="sm"
                  onclick={() => resetPrompt('ocrCorrectionPrompt')}
                >
                  {t('settings.prompts.restoreDefault')}
                </Button>
              </div>
            </div>
            <div class="settings__field settings__field--stacked settings__prompt-card">
              <Textarea label="Summary prompt" font="mono" rows={14} bind:value={summaryPrompt} />
              {#if promptValidationFeedback.summaryPrompt}
                <p
                  class="settings__validation"
                  class:settings__validation--error={promptValidationFeedback.summaryPrompt.tone ===
                    'error'}
                >
                  {promptValidationFeedback.summaryPrompt.text}
                </p>
              {/if}
              <div class="settings__button-row">
                <Button
                  variant="secondary"
                  size="sm"
                  onclick={() => validatePrompt('summaryPrompt')}
                >
                  {t('settings.prompts.validate')}
                </Button>
                <Button variant="secondary" size="sm" onclick={() => resetPrompt('summaryPrompt')}>
                  {t('settings.prompts.restoreDefault')}
                </Button>
              </div>
            </div>
            <div class="settings__field settings__field--stacked settings__prompt-card">
              <Textarea label="NER prompt" font="mono" rows={14} bind:value={nerPrompt} />
              {#if promptValidationFeedback.nerPrompt}
                <p
                  class="settings__validation"
                  class:settings__validation--error={promptValidationFeedback.nerPrompt.tone ===
                    'error'}
                >
                  {promptValidationFeedback.nerPrompt.text}
                </p>
              {/if}
              <div class="settings__button-row">
                <Button variant="secondary" size="sm" onclick={() => validatePrompt('nerPrompt')}>
                  {t('settings.prompts.validate')}
                </Button>
                <Button variant="secondary" size="sm" onclick={() => resetPrompt('nerPrompt')}>
                  {t('settings.prompts.restoreDefault')}
                </Button>
              </div>
            </div>
            <div class="settings__field settings__field--stacked settings__prompt-card">
              <Textarea label="Triplets prompt" font="mono" rows={14} bind:value={tripletsPrompt} />
              {#if promptValidationFeedback.tripletsPrompt}
                <p
                  class="settings__validation"
                  class:settings__validation--error={promptValidationFeedback.tripletsPrompt
                    .tone === 'error'}
                >
                  {promptValidationFeedback.tripletsPrompt.text}
                </p>
              {/if}
              <div class="settings__button-row">
                <Button
                  variant="secondary"
                  size="sm"
                  onclick={() => validatePrompt('tripletsPrompt')}
                >
                  {t('settings.prompts.validate')}
                </Button>
                <Button variant="secondary" size="sm" onclick={() => resetPrompt('tripletsPrompt')}>
                  {t('settings.prompts.restoreDefault')}
                </Button>
              </div>
            </div>
          </div>
        </section>
      </Card>
    {:else if activeTab === 'modelParams'}
      {#if saveFeedback}
        <p
          class="surface-message"
          class:surface-message--error={saveFeedback.tone === 'error'}
          class:surface-message--success={saveFeedback.tone === 'success'}
        >
          {saveFeedback.text}
        </p>
      {/if}

      <Card>
        <section class="settings-card-section settings-card-section--vertical">
          <div class="settings-card-section__copy">
            <h2>{t('settings.modelParams.title')}</h2>
            <p>
              <strong>{t('settings.modelParams.advancedLabel')}</strong>
              {t('settings.modelParams.description')}
            </p>
          </div>

          {#if modelParamsError}
            <p class="surface-message surface-message--error">{modelParamsError}</p>
          {/if}

          <div class="settings__params-grid settings__params-grid--flows">
            {#each MODEL_PARAM_FLOWS as flow (flow.id)}
              <div class="settings__field settings__field--stacked settings__param-card">
                <h3>{flowLabel(flow.id)}</h3>
                <div class="settings__param-card-grid">
                  <div class="settings__field--wide">
                    <ModelPicker
                      provider={flowRoute(flow.id)}
                      {enabledProviders}
                      localOffered={localOfferedFor(flow.id)}
                      route={flowRoute(flow.id)}
                      customUrl={openaiCompatibleBaseUrl}
                      value={flowModel(flow.id)}
                      onpick={(selection) => chooseFlowModel(flow.id, selection)}
                      label="model"
                      localSlot={flow.id === 'ocrCorrection' ? 'ocrCorrection' : 'generation'}
                      hint={t('settings.modelParams.hint.model')}
                      autoNote={showAutoNote && !flow.agent}
                    />
                  </div>
                  <!-- Numeric params keep travelling as text: the number↔string
                       conversion lives at this binding edge, so validation, the
                       dirty snapshot and the save path see the same strings. -->
                  <div class="settings__field settings__field--stacked">
                    <label
                      class="settings__label number-field-label"
                      for="model-param-temperature-{flow.id}-{paneId}"
                    >
                      temperature (0-2)
                    </label>
                    <NumberField
                      id="model-param-temperature-{flow.id}-{paneId}"
                      min={MODEL_PARAM_RANGES.temperature.min}
                      max={MODEL_PARAM_RANGES.temperature.max}
                      step={MODEL_PARAM_RANGES.temperature.step}
                      bind:value={
                        () => modelParamsByFlow[flow.id].temperature,
                        (next) =>
                          (modelParamsByFlow[flow.id].temperature =
                            next === null || next === undefined ? '' : String(next))
                      }
                      decrementLabel={t('numberField.decrease')}
                      incrementLabel={t('numberField.increase')}
                    />
                    <p class="settings__hint">{t('settings.modelParams.hint.temperature')}</p>
                  </div>
                  <div class="settings__field settings__field--stacked">
                    <label
                      class="settings__label number-field-label"
                      for="model-param-maxTokens-{flow.id}-{paneId}"
                    >
                      maxTokens ({maxTokensRange(flow.id).join('-')})
                    </label>
                    <NumberField
                      id="model-param-maxTokens-{flow.id}-{paneId}"
                      min={maxTokensRange(flow.id)[0]}
                      max={maxTokensRange(flow.id)[1]}
                      step={flow.id === 'writingAgent' ? 1000 : 100}
                      bind:value={
                        () => modelParamsByFlow[flow.id].maxTokens,
                        (next) =>
                          (modelParamsByFlow[flow.id].maxTokens =
                            next === null || next === undefined ? '' : String(next))
                      }
                      decrementLabel={t('numberField.decrease')}
                      incrementLabel={t('numberField.increase')}
                    />
                    <p class="settings__hint">{t('settings.modelParams.hint.maxTokens')}</p>
                  </div>
                  {#if !flow.agent}
                    <div class="settings__field settings__field--stacked">
                      <label
                        class="settings__label number-field-label"
                        for="model-param-topP-{flow.id}-{paneId}"
                      >
                        topP (0-1)
                      </label>
                      <NumberField
                        id="model-param-topP-{flow.id}-{paneId}"
                        min={MODEL_PARAM_RANGES.topP.min}
                        max={MODEL_PARAM_RANGES.topP.max}
                        step={MODEL_PARAM_RANGES.topP.step}
                        bind:value={
                          () => modelParamsByFlow[flow.id].topP,
                          (next) =>
                            (modelParamsByFlow[flow.id].topP =
                              next === null || next === undefined ? '' : String(next))
                        }
                        decrementLabel={t('numberField.decrease')}
                        incrementLabel={t('numberField.increase')}
                      />
                      <p class="settings__hint">{t('settings.modelParams.hint.topP')}</p>
                    </div>
                    <div class="settings__field settings__field--stacked">
                      <label
                        class="settings__label number-field-label"
                        for="model-param-topK-{flow.id}-{paneId}"
                      >
                        topK (0-1000)
                      </label>
                      <NumberField
                        id="model-param-topK-{flow.id}-{paneId}"
                        min={MODEL_PARAM_RANGES.topK.min}
                        max={MODEL_PARAM_RANGES.topK.max}
                        step={MODEL_PARAM_RANGES.topK.step}
                        bind:value={
                          () => modelParamsByFlow[flow.id].topK,
                          (next) =>
                            (modelParamsByFlow[flow.id].topK =
                              next === null || next === undefined ? '' : String(next))
                        }
                        decrementLabel={t('numberField.decrease')}
                        incrementLabel={t('numberField.increase')}
                      />
                      <p class="settings__hint">{t('settings.modelParams.hint.topK')}</p>
                    </div>
                    <div class="settings__field settings__field--stacked">
                      <label
                        class="settings__label number-field-label"
                        for="model-param-presencePenalty-{flow.id}-{paneId}"
                      >
                        presencePenalty (-2 a 2)
                      </label>
                      <NumberField
                        id="model-param-presencePenalty-{flow.id}-{paneId}"
                        min={MODEL_PARAM_RANGES.presencePenalty.min}
                        max={MODEL_PARAM_RANGES.presencePenalty.max}
                        step={MODEL_PARAM_RANGES.presencePenalty.step}
                        bind:value={
                          () => modelParamsByFlow[flow.id].presencePenalty,
                          (next) =>
                            (modelParamsByFlow[flow.id].presencePenalty =
                              next === null || next === undefined ? '' : String(next))
                        }
                        decrementLabel={t('numberField.decrease')}
                        incrementLabel={t('numberField.increase')}
                      />
                      <p class="settings__hint">
                        {t('settings.modelParams.hint.presencePenalty')}
                      </p>
                    </div>
                    <div class="settings__field settings__field--stacked">
                      <label
                        class="settings__label number-field-label"
                        for="model-param-frequencyPenalty-{flow.id}-{paneId}"
                      >
                        frequencyPenalty (-2 a 2)
                      </label>
                      <NumberField
                        id="model-param-frequencyPenalty-{flow.id}-{paneId}"
                        min={MODEL_PARAM_RANGES.frequencyPenalty.min}
                        max={MODEL_PARAM_RANGES.frequencyPenalty.max}
                        step={MODEL_PARAM_RANGES.frequencyPenalty.step}
                        bind:value={
                          () => modelParamsByFlow[flow.id].frequencyPenalty,
                          (next) =>
                            (modelParamsByFlow[flow.id].frequencyPenalty =
                              next === null || next === undefined ? '' : String(next))
                        }
                        decrementLabel={t('numberField.decrease')}
                        incrementLabel={t('numberField.increase')}
                      />
                      <p class="settings__hint">
                        {t('settings.modelParams.hint.frequencyPenalty')}
                      </p>
                    </div>
                    <div class="settings__field--wide">
                      <Textarea
                        label="stopSequences"
                        hint={t('settings.modelParams.hint.stopSequences')}
                        font="mono"
                        rows={3}
                        bind:value={modelParamsByFlow[flow.id].stopSequences}
                        placeholder={t('settings.modelParams.stopSequencesPlaceholder')}
                      />
                    </div>
                  {/if}
                  <div class="settings__field--wide settings__field settings__field--stacked">
                    <div class="settings__inline-field">
                      <span class="settings__label" id="reasoning-label-{flow.id}-{paneId}">
                        {t('settings.modelParams.reasoning.label')}
                      </span>
                      <ToolbarMenu
                        label={t('settings.modelParams.reasoning.label')}
                        items={reasoningItems(flow.id)}
                      >
                        {#snippet trigger(props, { open })}
                          <SelectTrigger
                            {...props}
                            id="reasoning-value-{flow.id}-{paneId}"
                            size="sm"
                            {open}
                            disabled={reasoningSupportByFlow[flow.id] === 'none'}
                            label={reasoningValueLabel(flow.id)}
                            aria-labelledby="reasoning-label-{flow.id}-{paneId} reasoning-value-{flow.id}-{paneId}"
                          />
                        {/snippet}
                      </ToolbarMenu>
                    </div>
                    <p class="settings__hint">{reasoningHint(flow.id)}</p>
                  </div>
                </div>
                <div class="settings__card-actions">
                  <Button variant="secondary" size="sm" onclick={() => resetModelParams(flow.id)}>
                    {t('settings.modelParams.restoreDefaults')}
                  </Button>
                </div>
              </div>
            {/each}
          </div>
        </section>
      </Card>
    {:else if activeTab === 'ragParams'}
      {#if saveFeedback}
        <p
          class="surface-message"
          class:surface-message--error={saveFeedback.tone === 'error'}
          class:surface-message--success={saveFeedback.tone === 'success'}
        >
          {saveFeedback.text}
        </p>
      {/if}

      <Card>
        <section class="settings-card-section settings-card-section--vertical">
          <div class="settings-card-section__copy">
            <h2>{t('settings.ragParams.title')}</h2>
            <p>{t('settings.ragParams.description')}</p>
          </div>

          {#if ragParamsError}
            <p class="surface-message surface-message--error">{ragParamsError}</p>
          {/if}

          <div class="settings__params-grid">
            <div class="settings__field settings__field--stacked settings__param-card">
              <div class="settings__param-card-grid">
                <div class="settings__field--wide">
                  <ModelPicker
                    provider={ragRoute}
                    {enabledProviders}
                    localOffered={localOfferedFor('rag')}
                    route={ragRoute}
                    customUrl={openaiCompatibleBaseUrl}
                    value={displayedRagModel}
                    onpick={chooseRagModel}
                    label="model"
                    hint={t('settings.ragParams.hint.model')}
                    placeholder={inheritedRagModel()}
                  />
                </div>
                {#if !LOCAL_ML}
                  <div class="settings__field--wide">
                    <Input
                      label="rerankerModel"
                      hint={t('settings.ragParams.hint.rerankerModel')}
                      type="text"
                      bind:value={ragRerankerModel}
                      placeholder={DEFAULT_RAG_RERANKER_MODEL}
                    />
                  </div>
                {/if}
                <!-- Same string-at-the-edge contract as the Model Params cards:
                     the draft stays text for validation, snapshots and saving. -->
                <div class="settings__field settings__field--stacked">
                  <label class="settings__label number-field-label" for="rag-param-topK-{paneId}">
                    topK (1-20)
                  </label>
                  <NumberField
                    id="rag-param-topK-{paneId}"
                    min={RAG_PARAM_RANGES.topK.min}
                    max={RAG_PARAM_RANGES.topK.max}
                    step={RAG_PARAM_RANGES.topK.step}
                    bind:value={
                      () => ragParams.topK,
                      (next) =>
                        (ragParams.topK = next === null || next === undefined ? '' : String(next))
                    }
                    decrementLabel={t('numberField.decrease')}
                    incrementLabel={t('numberField.increase')}
                  />
                  <p class="settings__hint">{t('settings.ragParams.hint.topK')}</p>
                </div>
                <div class="settings__field settings__field--stacked">
                  <label
                    class="settings__label number-field-label"
                    for="rag-param-minSimilarity-{paneId}"
                  >
                    minSimilarity (0-1, 0 = off)
                  </label>
                  <NumberField
                    id="rag-param-minSimilarity-{paneId}"
                    min={RAG_PARAM_RANGES.minSimilarity.min}
                    max={RAG_PARAM_RANGES.minSimilarity.max}
                    step={RAG_PARAM_RANGES.minSimilarity.step}
                    bind:value={
                      () => ragParams.minSimilarity,
                      (next) =>
                        (ragParams.minSimilarity =
                          next === null || next === undefined ? '' : String(next))
                    }
                    decrementLabel={t('numberField.decrease')}
                    incrementLabel={t('numberField.increase')}
                  />
                  <p class="settings__hint">{t('settings.ragParams.hint.minSimilarity')}</p>
                </div>
                <div class="settings__field settings__field--stacked">
                  <label
                    class="settings__label number-field-label"
                    for="rag-param-candidatesPerLeg-{paneId}"
                  >
                    candidatesPerLeg (4-200)
                  </label>
                  <NumberField
                    id="rag-param-candidatesPerLeg-{paneId}"
                    min={RAG_PARAM_RANGES.candidatesPerLeg.min}
                    max={RAG_PARAM_RANGES.candidatesPerLeg.max}
                    step={RAG_PARAM_RANGES.candidatesPerLeg.step}
                    bind:value={
                      () => ragParams.candidatesPerLeg,
                      (next) =>
                        (ragParams.candidatesPerLeg =
                          next === null || next === undefined ? '' : String(next))
                    }
                    decrementLabel={t('numberField.decrease')}
                    incrementLabel={t('numberField.increase')}
                  />
                  <p class="settings__hint">{t('settings.ragParams.hint.candidatesPerLeg')}</p>
                </div>
                <div class="settings__field settings__field--stacked">
                  <label
                    class="settings__label number-field-label"
                    for="rag-param-fusionCandidateLimit-{paneId}"
                  >
                    fusionCandidateLimit (4-200)
                  </label>
                  <NumberField
                    id="rag-param-fusionCandidateLimit-{paneId}"
                    min={RAG_PARAM_RANGES.fusionCandidateLimit.min}
                    max={RAG_PARAM_RANGES.fusionCandidateLimit.max}
                    step={RAG_PARAM_RANGES.fusionCandidateLimit.step}
                    bind:value={
                      () => ragParams.fusionCandidateLimit,
                      (next) =>
                        (ragParams.fusionCandidateLimit =
                          next === null || next === undefined ? '' : String(next))
                    }
                    decrementLabel={t('numberField.decrease')}
                    incrementLabel={t('numberField.increase')}
                  />
                  <p class="settings__hint">
                    {t('settings.ragParams.hint.fusionCandidateLimit')}
                  </p>
                </div>
                <div class="settings__field settings__field--stacked">
                  <label
                    class="settings__label number-field-label"
                    for="rag-param-rerankDepth-{paneId}"
                  >
                    rerankDepth (1-200)
                  </label>
                  <NumberField
                    id="rag-param-rerankDepth-{paneId}"
                    min={RAG_PARAM_RANGES.rerankDepth.min}
                    max={RAG_PARAM_RANGES.rerankDepth.max}
                    step={RAG_PARAM_RANGES.rerankDepth.step}
                    bind:value={
                      () => ragParams.rerankDepth,
                      (next) =>
                        (ragParams.rerankDepth =
                          next === null || next === undefined ? '' : String(next))
                    }
                    decrementLabel={t('numberField.decrease')}
                    incrementLabel={t('numberField.increase')}
                  />
                  <p class="settings__hint">{t('settings.ragParams.hint.rerankDepth')}</p>
                </div>
                <div class="settings__field settings__field--stacked">
                  <label class="settings__label number-field-label" for="rag-param-rrfK-{paneId}">
                    rrfK (1-500)
                  </label>
                  <NumberField
                    id="rag-param-rrfK-{paneId}"
                    min={RAG_PARAM_RANGES.rrfK.min}
                    max={RAG_PARAM_RANGES.rrfK.max}
                    step={RAG_PARAM_RANGES.rrfK.step}
                    bind:value={
                      () => ragParams.rrfK,
                      (next) =>
                        (ragParams.rrfK = next === null || next === undefined ? '' : String(next))
                    }
                    decrementLabel={t('numberField.decrease')}
                    incrementLabel={t('numberField.increase')}
                  />
                  <p class="settings__hint">{t('settings.ragParams.hint.rrfK')}</p>
                </div>
                <div class="settings__field settings__field--stacked">
                  <label
                    class="settings__label number-field-label"
                    for="rag-param-snippetMaxChars-{paneId}"
                  >
                    snippetMaxChars (200-8000)
                  </label>
                  <NumberField
                    id="rag-param-snippetMaxChars-{paneId}"
                    min={RAG_PARAM_RANGES.snippetMaxChars.min}
                    max={RAG_PARAM_RANGES.snippetMaxChars.max}
                    step={RAG_PARAM_RANGES.snippetMaxChars.step}
                    bind:value={
                      () => ragParams.snippetMaxChars,
                      (next) =>
                        (ragParams.snippetMaxChars =
                          next === null || next === undefined ? '' : String(next))
                    }
                    decrementLabel={t('numberField.decrease')}
                    incrementLabel={t('numberField.increase')}
                  />
                  <p class="settings__hint">{t('settings.ragParams.hint.snippetMaxChars')}</p>
                </div>
                <div class="settings__field settings__field--stacked">
                  <label
                    class="settings__label number-field-label"
                    for="rag-param-passageMaxChars-{paneId}"
                  >
                    passageMaxChars (800-12000)
                  </label>
                  <NumberField
                    id="rag-param-passageMaxChars-{paneId}"
                    min={RAG_PARAM_RANGES.passageMaxChars.min}
                    max={RAG_PARAM_RANGES.passageMaxChars.max}
                    step={RAG_PARAM_RANGES.passageMaxChars.step}
                    bind:value={
                      () => ragParams.passageMaxChars,
                      (next) =>
                        (ragParams.passageMaxChars =
                          next === null || next === undefined ? '' : String(next))
                    }
                    decrementLabel={t('numberField.decrease')}
                    incrementLabel={t('numberField.increase')}
                  />
                  <p class="settings__hint">{t('settings.ragParams.hint.passageMaxChars')}</p>
                </div>
                <div class="settings__field settings__field--stacked">
                  <label
                    class="settings__label number-field-label"
                    for="rag-param-contextMaxChars-{paneId}"
                  >
                    contextMaxChars (1000-350000)
                  </label>
                  <NumberField
                    id="rag-param-contextMaxChars-{paneId}"
                    min={RAG_PARAM_RANGES.contextMaxChars.min}
                    max={RAG_PARAM_RANGES.contextMaxChars.max}
                    step={RAG_PARAM_RANGES.contextMaxChars.step}
                    bind:value={
                      () => ragParams.contextMaxChars,
                      (next) =>
                        (ragParams.contextMaxChars =
                          next === null || next === undefined ? '' : String(next))
                    }
                    decrementLabel={t('numberField.decrease')}
                    incrementLabel={t('numberField.increase')}
                  />
                  <p class="settings__hint">{t('settings.ragParams.hint.contextMaxChars')}</p>
                </div>
                <div class="settings__field settings__field--stacked">
                  <label
                    class="settings__label number-field-label"
                    for="rag-param-historyTurns-{paneId}"
                  >
                    historyTurns (0-20)
                  </label>
                  <NumberField
                    id="rag-param-historyTurns-{paneId}"
                    min={RAG_PARAM_RANGES.historyTurns.min}
                    max={RAG_PARAM_RANGES.historyTurns.max}
                    step={RAG_PARAM_RANGES.historyTurns.step}
                    bind:value={
                      () => ragParams.historyTurns,
                      (next) =>
                        (ragParams.historyTurns =
                          next === null || next === undefined ? '' : String(next))
                    }
                    decrementLabel={t('numberField.decrease')}
                    incrementLabel={t('numberField.increase')}
                  />
                  <p class="settings__hint">{t('settings.ragParams.hint.historyTurns')}</p>
                </div>
                <div class="settings__field settings__field--stacked">
                  <label
                    class="settings__label number-field-label"
                    for="rag-param-historyTurnMaxChars-{paneId}"
                  >
                    historyTurnMaxChars (100-4000)
                  </label>
                  <NumberField
                    id="rag-param-historyTurnMaxChars-{paneId}"
                    min={RAG_PARAM_RANGES.historyTurnMaxChars.min}
                    max={RAG_PARAM_RANGES.historyTurnMaxChars.max}
                    step={RAG_PARAM_RANGES.historyTurnMaxChars.step}
                    bind:value={
                      () => ragParams.historyTurnMaxChars,
                      (next) =>
                        (ragParams.historyTurnMaxChars =
                          next === null || next === undefined ? '' : String(next))
                    }
                    decrementLabel={t('numberField.decrease')}
                    incrementLabel={t('numberField.increase')}
                  />
                  <p class="settings__hint">
                    {t('settings.ragParams.hint.historyTurnMaxChars')}
                  </p>
                </div>
                <div class="settings__field settings__field--stacked">
                  <label
                    class="settings__label number-field-label"
                    for="rag-param-temperature-{paneId}"
                  >
                    temperature (0-2)
                  </label>
                  <NumberField
                    id="rag-param-temperature-{paneId}"
                    min={RAG_PARAM_RANGES.temperature.min}
                    max={RAG_PARAM_RANGES.temperature.max}
                    step={RAG_PARAM_RANGES.temperature.step}
                    bind:value={
                      () => ragParams.temperature,
                      (next) =>
                        (ragParams.temperature =
                          next === null || next === undefined ? '' : String(next))
                    }
                    decrementLabel={t('numberField.decrease')}
                    incrementLabel={t('numberField.increase')}
                  />
                  <p class="settings__hint">{t('settings.ragParams.hint.temperature')}</p>
                </div>
                <div class="settings__field settings__field--stacked">
                  <label
                    class="settings__label number-field-label"
                    for="rag-param-maxTokens-{paneId}"
                  >
                    maxTokens (64-16000)
                  </label>
                  <NumberField
                    id="rag-param-maxTokens-{paneId}"
                    min={RAG_PARAM_RANGES.maxTokens.min}
                    max={RAG_PARAM_RANGES.maxTokens.max}
                    step={RAG_PARAM_RANGES.maxTokens.step}
                    bind:value={
                      () => ragParams.maxTokens,
                      (next) =>
                        (ragParams.maxTokens =
                          next === null || next === undefined ? '' : String(next))
                    }
                    decrementLabel={t('numberField.decrease')}
                    incrementLabel={t('numberField.increase')}
                  />
                  <p class="settings__hint">{t('settings.ragParams.hint.maxTokens')}</p>
                </div>
              </div>
              <div class="settings__field settings__field--stacked">
                <div class="settings__inline-field">
                  <span class="settings__label" id="rag-reasoning-label-{paneId}">
                    {t('settings.modelParams.reasoning.label')}
                  </span>
                  <ToolbarMenu
                    label={t('settings.modelParams.reasoning.label')}
                    items={reasoningMenuItems(
                      ragReasoningSupport,
                      ragReasoning,
                      (choice) => (ragReasoning = choice)
                    )}
                  >
                    {#snippet trigger(props, { open })}
                      <SelectTrigger
                        {...props}
                        id="rag-reasoning-value-{paneId}"
                        size="sm"
                        {open}
                        disabled={ragReasoningSupport === 'none'}
                        label={reasoningValueText(ragReasoningSupport, ragReasoning)}
                        aria-labelledby="rag-reasoning-label-{paneId} rag-reasoning-value-{paneId}"
                      />
                    {/snippet}
                  </ToolbarMenu>
                </div>
                <p class="settings__hint">{reasoningHintText(ragReasoningSupport)}</p>
              </div>
              <div class="settings__card-actions">
                <Button variant="secondary" size="sm" onclick={resetRagParams}>
                  {t('settings.ragParams.restoreDefaults')}
                </Button>
              </div>
            </div>
          </div>
        </section>
      </Card>
    {:else if activeTab === 'agentParams'}
      {#if saveFeedback}
        <p
          class="surface-message"
          class:surface-message--error={saveFeedback.tone === 'error'}
          class:surface-message--success={saveFeedback.tone === 'success'}
        >
          {saveFeedback.text}
        </p>
      {/if}

      {#if agentParamsLoadError}
        <p class="surface-message surface-message--error" role="alert">
          {t('settings.agentParams.loadError', { error: agentParamsLoadError })}
        </p>
      {:else}
        <AgentParametersTab
          bind:form={agentParams}
          defaults={agentParamsDefaults}
          error={agentParamsError}
          reasoningSupport={ragReasoningSupport}
          onrestore={resetAgentParameters}
        />
      {/if}
    {:else if activeTab === 'dependencias'}
      {#if LOCAL_ML && DependenciasTab}
        <DependenciasTab />
      {/if}
    {:else if activeTab === 'sync'}
      <SyncSettingsCard />
    {:else if activeTab === 'assistants'}
      <AssistantsTab />
    {:else if activeTab === 'help'}
      {#if saveFeedback}
        <p
          class="surface-message"
          class:surface-message--error={saveFeedback.tone === 'error'}
          class:surface-message--success={saveFeedback.tone === 'success'}
        >
          {saveFeedback.text}
        </p>
      {/if}

      <HelpSettingsTab
        bind:form={helpParams}
        inheritedModel={inheritedHelpModel()}
        route={helpRoute}
        customUrl={openaiCompatibleBaseUrl}
        {enabledProviders}
        localOffered={localOfferedFor('help')}
        displayedModel={displayedHelpModel}
        error={helpParamsError}
        onpick={chooseHelpModel}
        onrestore={resetHelpParams}
      />
    {:else if activeTab === 'logs'}
      <LogsTab />
    {:else if activeTab === 'batch'}
      <BatchProcessingTab />
    {:else if activeTab === 'aliases'}
      <EntityAliasesTab />
    {:else if activeTab === 'backup'}
      <BackupTab />
    {:else if activeTab === 'maintenance'}
      <SearchIndexSettingsCard />
      <MaintenanceSettingsCard />
    {:else if activeTab === 'appearance'}
      <AppearanceTab />
    {/if}

    {#if showDiscardConfirm}
      <ConfirmDialog
        title={t('settings.discardTitle')}
        titleId="settings-discard-title"
        message={t('settings.discardMessage')}
        cancelLabel={t('settings.discardCancel')}
        confirmLabel={t('settings.discardConfirm')}
        variant="destructive"
        oncancel={handleDiscardCancel}
        onconfirm={handleDiscardConfirm}
      />
    {/if}

    {#if pendingClearKey}
      <ConfirmDialog
        title={t('settings.clearKeyTitle', { service: CLEARABLE_KEY_SERVICES[pendingClearKey] })}
        titleId="settings-clear-key-title"
        message={t('settings.clearKeyMessage', {
          service: CLEARABLE_KEY_SERVICES[pendingClearKey],
        })}
        error={clearKeyError}
        cancelLabel={t('collections.cancel')}
        confirmLabel={t('settings.clearKeyConfirm')}
        variant="destructive"
        confirming={clearingKey}
        oncancel={() => (pendingClearKey = null)}
        onconfirm={handleClearKeyConfirm}
      />
    {/if}

    {#if pendingDeleteModels}
      <ConfirmDialog
        title={t('settings.localModels.deleteTitle', {
          model: LOCAL_VISION_MODELS[pendingDeleteModels].name,
        })}
        titleId="settings-delete-models-title"
        message={t('settings.localModels.deleteMessage', {
          gb: formatGb(LOCAL_VISION_MODELS[pendingDeleteModels].gb),
        })}
        error={deleteModelsError}
        cancelLabel={t('collections.cancel')}
        confirmLabel={t('settings.localModels.deleteModels')}
        variant="destructive"
        confirming={deletingModels}
        oncancel={() => (pendingDeleteModels = null)}
        onconfirm={handleDeleteModelsConfirm}
      />
    {/if}
  </div>
{/key}

<style>
  .settings-view {
    min-height: 100%;
  }

  .settings-view__sticky-header {
    display: flex;
    flex-direction: column;
    gap: var(--space-4);
  }

  .settings-view__toolbar {
    justify-content: flex-end;
    flex: 1;
    align-self: center;
  }

  /* Reads before the save button it refers to. */
  .settings-view__pending {
    order: -1;
    color: var(--color-warning);
    font-size: var(--font-size-sm);
  }

  .settings-view__header {
    position: static;
    z-index: auto;
    margin: 0;
    padding: 0;
    border: 0;
    border-radius: 0;
    background: transparent;
  }

  .settings-provider-summary {
    display: inline-flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-2);
    width: fit-content;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .settings-provider-summary__item {
    display: inline-flex;
    align-items: center;
    gap: var(--space-2);
    min-height: var(--control-height-sm);
    padding: 0 var(--space-3);
    border: 1px solid color-mix(in srgb, var(--color-hairline) 78%, transparent);
    border-radius: var(--radius-control);
    background: color-mix(in srgb, var(--color-surface-raised) 48%, transparent);
    color: color-mix(in srgb, var(--color-text-secondary) 86%, transparent);
    font-size: var(--font-size-xs);
    font-weight: var(--font-weight-medium);
    white-space: nowrap;
    box-shadow: var(--shadow-highlight);
  }

  .settings-provider-summary__dot {
    width: 5px;
    height: 5px;
    border: 1px solid currentColor;
    border-radius: var(--radius-full);
    background: transparent;
    opacity: 0.52;
  }

  .settings-tab__badge {
    display: inline-block;
    width: 6px;
    height: 6px;
    border-radius: var(--radius-full);
    background: var(--color-warning);
    margin-left: var(--space-1);
    vertical-align: middle;
    animation: tab-badge-pulse var(--duration-pulse) ease-in-out 3;
  }

  @keyframes tab-badge-pulse {
    0%,
    100% {
      box-shadow: 0 0 0 0 transparent;
    }
    50% {
      box-shadow: 0 0 0 3px color-mix(in srgb, var(--color-warning) 25%, transparent);
    }
  }

  .settings-card-section {
    display: flex;
    flex-direction: column;
    gap: var(--space-5);
  }

  /* One track per card, sized from the grid's own box rather than the
     viewport's — the Configuración sidebar sits beside it. `min(100%, 380px)`
     keeps the floor from exceeding the track once there is only one column,
     which is what would otherwise force an overflow. */
  .settings__provider-grid {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(min(100%, 380px), 1fr));
    gap: var(--space-4);
    align-items: start;
  }

  /* Inside the grid a card is one column wide, so it can afford far less air
     between its parts than it could across the whole page. */
  .settings__provider-grid .settings-card-section {
    gap: var(--space-3);
  }

  .settings__provider-grid .settings-card-section__copy {
    gap: var(--space-1);
  }

  .settings__provider-grid .settings__field {
    margin-bottom: 0;
  }

  .settings__provider-grid .settings__field--stacked {
    gap: var(--space-2);
  }

  .settings-card-section__head {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    justify-content: space-between;
    gap: var(--space-2);
  }

  /* Label and control on one line, the control hard right. */
  .settings__inline-field {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-2);
  }

  .settings__inline-field .settings__label {
    margin-bottom: 0;
  }

  /* Two short model names share a row, and fall back to one column when the
     card is too narrow to hold both comfortably. */
  .settings__model-fields {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(min(100%, 190px), 1fr));
    gap: var(--space-2) var(--space-3);
  }

  .settings__key-status {
    display: flex;
    align-items: center;
    gap: var(--space-1);
    font-size: var(--font-size-xs);
  }

  /* What a verified Zotero key can reach: one short line per library. */
  .settings__access-list {
    display: grid;
    gap: var(--space-1);
    margin: 0;
    padding: 0;
    list-style: none;
    font-size: var(--font-size-xs);
  }

  /* A key still in plaintext is a warning, not a receipt: it never gets the
     tick, and it reads at full strength rather than as secondary copy. */
  .settings__key-status--warn {
    color: var(--color-text-primary);
  }

  .settings-card-section--vertical {
    align-items: stretch;
  }

  .settings-card-section__copy {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
  }

  .settings-card-section__copy h2 {
    margin: 0;
    font-size: var(--font-size-base);
    font-weight: var(--font-weight-semibold);
  }

  .settings-card-section__copy p,
  .settings__hint {
    font-size: var(--font-size-sm);
    color: var(--color-text-secondary);
    line-height: var(--line-height-reading);
    margin: 0;
  }

  .settings__provider-link {
    align-items: center;
    display: inline-flex;
    gap: var(--space-1);
    width: fit-content;
    color: var(--color-accent);
    font-size: var(--font-size-sm);
    font-weight: var(--font-weight-semibold);
    text-decoration: none;
  }

  .settings__provider-link:hover {
    text-decoration: underline;
  }

  /* The explanation under the diarization checkbox's label. */
  .settings__check-desc {
    font-size: var(--font-size-xs);
    color: var(--color-text-secondary);
    line-height: var(--line-height-base);
  }

  .settings__field {
    margin-bottom: var(--space-1);
  }

  .settings__field--stacked {
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
  }

  .settings__field--wide {
    grid-column: 1 / -1;
  }

  .settings__prompt-grid,
  .settings__params-grid {
    display: grid;
    gap: var(--space-4);
  }

  .settings__prompt-grid {
    grid-template-columns: repeat(2, minmax(0, 1fr));
    align-items: stretch;
  }

  .settings__params-grid {
    grid-template-columns: repeat(auto-fit, minmax(260px, 1fr));
  }

  .settings__params-grid--flows {
    grid-template-columns: repeat(2, minmax(0, 1fr));
    align-items: stretch;
  }

  .settings__prompt-card {
    min-height: 430px;
    margin-bottom: 0;
    padding: var(--space-4);
    border: 1px solid color-mix(in srgb, var(--color-hairline) 72%, transparent);
    border-radius: var(--radius-surface);
    background: color-mix(in srgb, var(--color-surface-glass) 70%, transparent);
  }

  .settings__button-row {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-start;
    gap: var(--space-2);
    margin-top: auto;
  }

  .settings__validation {
    margin: 0;
    color: var(--color-success);
    font-size: var(--font-size-sm);
    line-height: var(--line-height-base);
  }

  .settings__validation--error {
    color: var(--color-danger);
  }

  .settings__param-card {
    min-height: 520px;
    margin-bottom: 0;
    padding: var(--space-4);
    border: 1px solid color-mix(in srgb, var(--color-hairline) 72%, transparent);
    border-radius: var(--radius-surface);
    background: color-mix(in srgb, var(--color-surface-glass) 70%, transparent);
  }

  .settings__param-card h3 {
    margin: 0;
    font-size: var(--font-size-sm);
    font-weight: var(--font-weight-semibold);
  }

  .settings__param-card-grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: var(--space-3);
  }

  /* The reset action sits at the foot of the card, at its own width. */
  .settings__card-actions {
    margin-top: auto;
  }

  /* Keyed to this pane's own width (the `pane` container WorkPane.svelte
     establishes), not the window: a split pane is rarely the window's
     width, so a plain `@media` query never fired there and these grids kept
     their multi-column tracks past the point they had room for them
     (columns-adapt-to-pane-width fix). Same 760px breakpoint as before, so
     a single pane behaves exactly as it did. */
  @container pane (max-width: 760px) {
    .settings__prompt-grid,
    .settings__params-grid--flows {
      grid-template-columns: 1fr;
    }

    .settings__param-card-grid {
      grid-template-columns: 1fr;
    }
  }

  .settings__label {
    display: block;
    font-size: var(--font-size-xs);
    font-weight: var(--font-weight-medium);
    color: var(--color-text-muted);
    margin-bottom: var(--space-1);
    text-transform: uppercase;
    letter-spacing: var(--letter-spacing-caps);
  }

  .settings__input-row {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-2);
    align-items: center;
  }

  /* The key field gives up its content width so a long key ends in an
     ellipsis rather than pushing the eye and the test button onto their own
     line. */
  .settings__key-field {
    min-width: 0;
    flex: 1 1 8rem;
  }

  .settings__key-action {
    display: grid;
  }

  .settings__feedback {
    margin: 0;
    line-height: var(--line-height-base);
  }

  .settings__load-error {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-3);
  }

  .settings__file-list {
    padding-inline-start: var(--space-5);
  }

  .settings__hint--privacy {
    margin: 0;
    padding: var(--space-3);
    border: 1px solid color-mix(in srgb, var(--color-warning) 35%, transparent);
    border-radius: var(--radius-surface);
    background: color-mix(in srgb, var(--color-warning) 10%, var(--color-surface-glass));
  }

  .settings__local-model {
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
  }

  .settings__local-model-row {
    display: flex;
    align-items: center;
    gap: var(--space-3);
    flex-wrap: wrap;
  }

  .settings__local-model-path {
    font-family: var(--font-mono);
    font-size: var(--font-size-xs);
    background: var(--color-surface-sunken);
    padding: var(--space-1) var(--space-2);
    border-radius: var(--radius-sm);
    color: var(--color-text-secondary);
    word-break: break-all;
  }

  .settings__local-model-size {
    font-size: var(--font-size-xs);
    color: var(--color-text-muted);
    font-family: var(--font-mono);
  }

  .settings__local-model-guide {
    font-size: var(--font-size-sm);
    color: var(--color-text-secondary);
    margin: 0;
    line-height: var(--line-height-base);
  }

  .settings__local-model-guide code {
    font-family: var(--font-mono);
    background: var(--color-surface-sunken);
    padding: var(--space-0-5) var(--space-1);
    border-radius: var(--radius-sm);
    font-size: var(--font-size-xs);
  }

  .settings__download-progress {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
  }

  .settings__download-progress-text {
    font-size: var(--font-size-xs);
    font-weight: var(--font-weight-medium);
    color: var(--color-text-secondary);
  }

  /* Keyed to this pane's own width (the `pane` container WorkPane.svelte
     establishes), not the window: a split pane is rarely the window's width,
     so a viewport query never stretched this toolbar inside a narrow pane.
     Same 720px breakpoint, so a single pane behaves exactly as before. */
  @container pane (max-width: 720px) {
    .settings-view__toolbar,
    .settings__input-row {
      width: 100%;
    }

    /* A grid item stretches, so the connection test takes the whole row;
       the save button is a fixed square and stays one. */
    .settings__key-action {
      flex: 1 1 100%;
    }
  }
</style>
