import { fireEvent, render, screen, waitFor, within } from '@testing-library/svelte'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import SettingsView, {
  buildSettingsSnapshot,
  hasUnsavedSettingsChanges,
  type SettingsSnapshotInput,
} from './SettingsView.svelte'
import settingsViewSource from './SettingsView.svelte?raw'
import collectionsViewSource from './CollectionsView.svelte?raw'
import collectionViewSource from './CollectionView.svelte?raw'
import { locale } from '$lib/i18n'
// Fix round 1: `setupKeyboardShortcuts` (lib/keyboard.ts) now acts on the
// active pane too (`workspace.activeNavigation.back()`), the same object
// SettingsView's own discard confirmation calls through `getNavigation()`.
// Both Escape paths below — the global fallback and SettingsView's own
// confirm-discard handler — spy on the same store.
import { workspace } from '$lib/workspace'
import { setupKeyboardShortcuts } from '$lib/keyboard'
import { DEFAULT_PROMPTS, type ModelInfo } from '$lib/settings'
import {
  DEFAULT_WRITING_AGENT_INSTRUCTIONS,
  DEFAULT_WRITING_AGENT_RULES,
  WRITING_AGENT_ACTION_KEYS,
} from '$lib/prompts'
import { LOCAL_ML } from '$lib/capabilities'
import { PRODUCT_NAME } from '$lib/product'
import { listen } from '@tauri-apps/api/event'
import { requestSettingsTab } from '$lib/settings-tab-request'
import { webPeek } from '$lib/web-peek'
import { get } from 'svelte/store'

const {
  invokeMock,
  settingsGetMock,
  settingsGetManyMock,
  settingsGetAllMock,
  settingsSetMock,
  settingsDeleteMock,
  testOpenrouterConnectionMock,
  testAssemblyaiConnectionMock,
  testGlmOcrConnectionMock,
  verifyZoteroKeyMock,
  llmIsAvailableMock,
  llmLocalModelInfoMock,
  llmDownloadModelMock,
  embeddingLocalModelInfoMock,
  embeddingOpenModelsDirMock,
  embeddingDownloadModelMock,
  rerankerLocalModelInfoMock,
  rerankerOpenModelsDirMock,
  rerankerDownloadModelMock,
} = vi.hoisted(() => ({
  invokeMock: vi.fn(),
  settingsGetMock: vi.fn(),
  settingsGetManyMock: vi.fn(),
  settingsGetAllMock: vi.fn(),
  settingsSetMock: vi.fn(),
  settingsDeleteMock: vi.fn(),
  testOpenrouterConnectionMock: vi.fn(),
  testAssemblyaiConnectionMock: vi.fn(),
  testGlmOcrConnectionMock: vi.fn(),
  verifyZoteroKeyMock: vi.fn(),
  llmIsAvailableMock: vi.fn(),
  llmLocalModelInfoMock: vi.fn(),
  llmDownloadModelMock: vi.fn(),
  embeddingLocalModelInfoMock: vi.fn(),
  embeddingOpenModelsDirMock: vi.fn(),
  embeddingDownloadModelMock: vi.fn(),
  rerankerLocalModelInfoMock: vi.fn(),
  rerankerOpenModelsDirMock: vi.fn(),
  rerankerDownloadModelMock: vi.fn(),
}))

vi.mock('@tauri-apps/api/core', () => ({
  invoke: invokeMock,
}))

vi.mock('$lib/settings', async () => {
  const actual = await vi.importActual<typeof import('$lib/settings')>('$lib/settings')
  return {
    ...actual,
    settingsGet: settingsGetMock,
    settingsGetMany: settingsGetManyMock,
    settingsGetAll: settingsGetAllMock,
    settingsSet: settingsSetMock,
    settingsDelete: settingsDeleteMock,
    testOpenrouterConnection: testOpenrouterConnectionMock,
    testAssemblyaiConnection: testAssemblyaiConnectionMock,
    testGlmOcrConnection: testGlmOcrConnectionMock,
    verifyZoteroKey: verifyZoteroKeyMock,
  }
})

vi.mock('$lib/llm', () => ({
  llmIsAvailable: llmIsAvailableMock,
  llmLocalModelInfo: llmLocalModelInfoMock,
  llmOpenModelsDir: vi.fn(),
  llmDownloadModel: llmDownloadModelMock,
}))

vi.mock('$lib/embeddings', () => ({
  embeddingLocalModelInfo: embeddingLocalModelInfoMock,
  embeddingOpenModelsDir: embeddingOpenModelsDirMock,
  embeddingDownloadModel: embeddingDownloadModelMock,
}))

vi.mock('$lib/reranker', () => ({
  rerankerLocalModelInfo: rerankerLocalModelInfoMock,
  rerankerOpenModelsDir: rerankerOpenModelsDirMock,
  rerankerDownloadModel: rerankerDownloadModelMock,
}))

vi.mock('$lib/db', () => ({ getStore: () => ({}) }))

/**
 * The catalog the model pickers read in these tests: the product defaults,
 * the S6 suggestions and the ids the tests choose below.
 */
function settingsCatalog(): ModelInfo[] {
  return [
    { id: 'anthropic/claude-3.7-sonnet', name: 'Claude 3.7 Sonnet', context_length: 200000 },
    { id: 'openai/gpt-6-luna', name: 'GPT Luna', context_length: 1048576 },
    { id: 'google/gemini-2.5-flash-lite', name: 'Gemini Flash Lite', context_length: 1048576 },
    { id: 'anthropic/claude-haiku-5.5', name: 'Claude Haiku', context_length: 200000 },
    { id: 'openai/gpt-test', name: 'GPT Test', context_length: 8000 },
    { id: 'openai/gpt-rag', name: 'GPT RAG', context_length: 8000 },
    { id: 'vendor/rag-model', name: 'RAG', context_length: 8000 },
    { id: 'vendor/help-model', name: 'Help', context_length: 8000 },
    { id: 'vendor/other-model', name: 'Other', context_length: 8000 },
  ]
}

/**
 * Chooses a catalog entry in a ModelPicker the way a person does: the field
 * only accepts catalog entries, never free text.
 */
async function chooseModel(box: HTMLElement, query: string) {
  const input = box as HTMLInputElement
  await waitFor(() => expect(input).toBeEnabled())
  await fireEvent.input(input, { target: { value: query } })
  await fireEvent.keyDown(input, { key: 'Enter' })
}

function applyDefaultSettingsBackend() {
  settingsGetMock.mockImplementation(async (key: string) => {
    if (key === 'openrouter_api_key') return 'sk-or-v1-test-key'
    if (key === 'openrouter_model') return 'anthropic/claude-3.7-sonnet'
    if (key === 'embedding_provider') return 'api'
    if (key === 'openrouter_embedding_model') return 'baai/bge-m3'
    if (key === 'llm_mode') return 'openrouter'
    if (key === 'stt_mode') return 'assemblyai'
    if (key === 'ocrh_mode') return 'glm_ocr'
    if (key === 'assemblyai_api_key') return 'aai-orig-test-1234'
    if (key === 'assemblyai_role_speaker_identification') return null
    if (key === 'language') return 'es'
    return null
  })
}

// Most of these tests exercise the provider cards. Pro opens on Motores and
// keeps those cards on APIs remotas, so the first mount of every test lands
// there; the tests about the default tab, the modes and the local models
// choose their tab themselves.
beforeEach(() => {
  requestSettingsTab('api')
})

/** Opens a Configuración tab by its visible name. */
async function openTab(name: string) {
  await fireEvent.click(await screen.findByRole('tab', { name }))
}

/**
 * Renders Configuración and waits for its saved values: the settings tabs stay
 * hidden, and saving stays off, until they load.
 */
async function renderLoadedSettingsView() {
  render(SettingsView)
  await waitFor(() => expect(screen.getByRole('button', { name: 'Guardar cambios' })).toBeEnabled())
}

/** The tab a plain visit opens on. */
const DEFAULT_TAB = LOCAL_ML ? 'Motores' : 'APIs remotas'

describe('SettingsView', () => {
  beforeEach(() => {
    locale.set('es')
    invokeMock.mockReset()
    invokeMock.mockImplementation(async (command: string) => {
      if (command === 'llm_model_catalog') return settingsCatalog()
      if (command === 'llm_local_model_ids') {
        return { generation: 'gemma-4-local', ocrCorrection: 'qwen-2.5-local' }
      }
      return undefined
    })
    settingsGetMock.mockReset()
    // The view reads its settings through one bulk call; tests use the same
    // per-key backend as `settingsGetMock`.
    settingsGetManyMock.mockReset().mockImplementation(async (keys: string[]) => {
      const out: Record<string, string | null> = {}
      for (const key of keys) out[key] = await settingsGetMock(key)
      return out
    })
    settingsGetAllMock.mockReset().mockResolvedValue([])
    settingsSetMock.mockReset().mockResolvedValue(undefined)
    settingsDeleteMock.mockReset().mockResolvedValue(undefined)
    testOpenrouterConnectionMock.mockReset()
    testAssemblyaiConnectionMock.mockReset().mockResolvedValue(undefined)
    testGlmOcrConnectionMock.mockReset().mockResolvedValue(undefined)
    verifyZoteroKeyMock.mockReset().mockResolvedValue({ state: 'invalid_key' })
    llmIsAvailableMock.mockReset().mockResolvedValue(true)
    llmDownloadModelMock.mockReset().mockResolvedValue(undefined)
    embeddingOpenModelsDirMock.mockReset().mockResolvedValue(undefined)
    embeddingDownloadModelMock.mockReset().mockResolvedValue('started')
    rerankerOpenModelsDirMock.mockReset().mockResolvedValue(undefined)
    rerankerDownloadModelMock.mockReset().mockResolvedValue('started')
    rerankerLocalModelInfoMock.mockReset().mockResolvedValue({
      available: false,
      canAutoDownload: true,
      directory:
        'C:/Users/test/AppData/Roaming/com.entropia.pro.desktop/models/rerankers/bge-reranker-v2-m3',
      path: 'C:/Users/test/AppData/Roaming/com.entropia.pro.desktop/models/rerankers/bge-reranker-v2-m3/model_int8.onnx',
      requiredFiles: [
        {
          filename: 'model_int8.onnx',
          sourcePath: 'onnx/model_int8.onnx',
          destination: 'model_int8.onnx',
          expectedSizeBytes: 570727094,
          actualSizeBytes: null,
          valid: false,
        },
      ],
      sourceRepo: 'onnx-community/bge-reranker-v2-m3-ONNX',
    })
    embeddingLocalModelInfoMock.mockReset().mockResolvedValue({
      exists: false,
      available: false,
      can_auto_download: true,
      directory: 'C:/Users/test/AppData/Roaming/com.entropia.pro.desktop/models/embeddings/bge-m3',
      path: 'C:/Users/test/AppData/Roaming/com.entropia.pro.desktop/models/embeddings/bge-m3/model.onnx',
      size_bytes: null,
      required_files: [
        {
          filename: 'model.onnx',
          source_path: 'onnx/model.onnx',
          destination: 'model.onnx',
          size_bytes: 724923,
          exists: false,
        },
        {
          filename: 'model.onnx_data',
          source_path: 'onnx/model.onnx_data',
          destination: 'model.onnx_data',
          size_bytes: 2266820608,
          exists: false,
        },
        {
          filename: 'tokenizer.json',
          source_path: 'onnx/tokenizer.json',
          destination: 'tokenizer.json',
          size_bytes: 17082821,
          exists: false,
        },
      ],
      missing_files: [
        {
          filename: 'model.onnx',
          source_path: 'onnx/model.onnx',
          destination: 'model.onnx',
          size_bytes: 724923,
          exists: false,
        },
        {
          filename: 'model.onnx_data',
          source_path: 'onnx/model.onnx_data',
          destination: 'model.onnx_data',
          size_bytes: 2266820608,
          exists: false,
        },
        {
          filename: 'tokenizer.json',
          source_path: 'onnx/tokenizer.json',
          destination: 'tokenizer.json',
          size_bytes: 17082821,
          exists: false,
        },
      ],
      source_repo: 'BAAI/bge-m3',
    })
    llmLocalModelInfoMock.mockReset().mockResolvedValue({
      exists: true,
      available: true,
      can_auto_download: false,
      disabled_reason: null,
      path: '/home/test/.local/share/com.entropia.pro.desktop/models/gemma-4-E2B-it-Q4_K_M.gguf',
      size_bytes: 2_500_000_000,
      filename: 'gemma-4-E2B-it-Q4_K_M.gguf',
      source_url:
        'https://huggingface.co/unsloth/gemma-4-E2B-it-GGUF/resolve/main/gemma-4-E2B-it-Q4_K_M.gguf?download=true',
    })

    applyDefaultSettingsBackend()
  })

  // The space above the status bar belongs to the shared `.page-shell` class
  // (page-shell.test.ts), not to each view.
  it('keeps bottom spacing below the last settings section', () => {
    expect(settingsViewSource).toContain('class="settings-view page-shell"')
  })

  it('renders an icon-only save action and a static provider summary in the header', async () => {
    render(SettingsView)

    expect(await screen.findByText('Preferencias')).toBeInTheDocument()
    expect(screen.getByRole('heading', { name: 'Configuración' })).toBeInTheDocument()
    expect(
      screen.getByText(
        `Ajustá proveedores, credenciales y parámetros de inteligencia artificial para ${PRODUCT_NAME}.`
      )
    ).toBeInTheDocument()

    const save = screen.getByRole('button', { name: 'Guardar cambios' })
    expect(save).toHaveAttribute('data-tooltip', 'Guardar cambios')
    expect(save.querySelector('svg')).not.toBeNull()
    expect(save.textContent?.trim()).toBe('')

    const providers = screen.getByRole('list', { name: 'APIs remotas' })
    const providerItems = within(providers).getAllByRole('listitem')

    expect(providerItems).toHaveLength(3)
    expect(providerItems.map((item) => item.textContent?.trim())).toEqual([
      'OpenRouter',
      'AssemblyAI',
      'Z.ai',
    ])
    expect(within(providers).queryAllByRole('button')).toHaveLength(0)
  })

  it.runIf(LOCAL_ML)(
    'renders the full tab structure including the Pro-only Dependencias tab',
    async () => {
      render(SettingsView)

      expect(await screen.findByRole('tab', { name: 'APIs remotas' })).toBeInTheDocument()
      expect(screen.getByRole('tab', { name: 'Prompts' })).toBeInTheDocument()
      expect(screen.getByRole('tab', { name: 'Model Params' })).toBeInTheDocument()
      expect(screen.getByRole('tab', { name: 'RAG Params' })).toBeInTheDocument()
      expect(screen.getByRole('tab', { name: 'Ayuda' })).toBeInTheDocument()
      expect(screen.getByRole('tab', { name: /Dependencias de IA/ })).toBeInTheDocument()
      expect(screen.getByRole('tab', { name: 'Logs' })).toBeInTheDocument()
    }
  )

  it('opens on the tab a statusbar shortcut asked for, once', async () => {
    requestSettingsTab('sync')
    const first = render(SettingsView)
    expect(await screen.findByRole('tab', { name: 'Sincronización' })).toHaveAttribute(
      'aria-selected',
      'true'
    )
    first.unmount()

    render(SettingsView)
    expect(await screen.findByRole('tab', { name: DEFAULT_TAB })).toHaveAttribute(
      'aria-selected',
      'true'
    )
  })

  it('leaves Lotes and Alias to Laboratorio', async () => {
    render(SettingsView)
    expect(await screen.findByRole('tab', { name: 'APIs remotas' })).toBeInTheDocument()
    expect(screen.queryByRole('tab', { name: 'Lotes' })).not.toBeInTheDocument()
    expect(screen.queryByRole('tab', { name: 'Alias' })).not.toBeInTheDocument()
  })

  it('lists Apariencia last, after Logs, without changing the default tab', async () => {
    // The first mount takes the file-level request; a plain visit follows.
    render(SettingsView).unmount()
    render(SettingsView)

    const tabs = await screen.findAllByRole('tab')
    expect(tabs.at(-1)).toHaveAccessibleName('Apariencia')
    // The default tab does not move: Apariencia sits last, so it does not
    // become the one that opens first.
    expect(screen.getByRole('tab', { name: DEFAULT_TAB })).toHaveAttribute('aria-selected', 'true')
  })

  it('opens the Apariencia tab and renders the five preferences', async () => {
    render(SettingsView)

    await fireEvent.click(screen.getByRole('tab', { name: 'Apariencia' }))

    expect(screen.getByRole('button', { name: 'Tema Oscuro' })).toBeInTheDocument()
    expect(screen.getByRole('button', { name: 'Contraste Contraste normal' })).toBeInTheDocument()
    expect(screen.getByRole('button', { name: 'Idioma Español' })).toBeInTheDocument()
    expect(screen.getByTestId('appearance-zoom-level')).toBeInTheDocument()
    // A dropdown like the others: the cards only appear once it is opened.
    expect(screen.getByRole('button', { name: 'Tipografía Académica' })).toBeInTheDocument()
  })

  describe('Navegador data in Mantenimiento', () => {
    const action = { name: 'Borrar datos de navegación' }
    const confirm = { name: 'Borrar al reiniciar' }
    const pending = 'Borrado programado para el próximo inicio de EntropIA.'

    it('schedules only after confirmation and reads the pending status on reopening', async () => {
      await renderLoadedSettingsView()
      let finish!: () => void
      const scheduled = new Promise<void>((resolve) => (finish = resolve))
      invokeMock.mockImplementation(async (command: string) => {
        if (command === 'navegador_clear_pending') return false
        if (command === 'navegador_schedule_clear') return scheduled
      })
      await openTab('Mantenimiento')
      const button = screen.getByRole('button', action)
      await fireEvent.click(button)
      const dialog = within(screen.getByRole('dialog'))
      expect(dialog.getByText(/cookies, datos de sitios, caché y miniaturas/)).toHaveTextContent(
        /Se cerrarán tus sesiones.*Se conservarán tus descargas, fuentes guardadas y colecciones/
      )
      await fireEvent.click(dialog.getByRole('button', { name: 'Cancelar' }))
      expect(screen.queryByRole('dialog')).toBeNull()
      await fireEvent.click(button)
      expect(invokeMock).not.toHaveBeenCalledWith('navegador_schedule_clear')
      const submit = within(screen.getByRole('dialog')).getByRole('button', confirm)
      await fireEvent.click(submit)
      expect(submit).toHaveAttribute('aria-busy', 'true')
      expect(submit).toBeDisabled()
      expect(invokeMock).toHaveBeenCalledWith('navegador_schedule_clear')
      finish()
      expect(await screen.findByText(pending)).toHaveAttribute('role', 'status')
      expect(button).toBeDisabled()
      await openTab('Copias')
      invokeMock.mockImplementation(
        async (command: string) => command === 'navegador_clear_pending'
      )
      await openTab('Mantenimiento')
      expect(await screen.findByText(pending)).toHaveAttribute('role', 'status')
      expect(screen.getByRole('button', action)).toBeDisabled()
    })

    it('keeps the confirmation open on scheduling failure without reporting success', async () => {
      await renderLoadedSettingsView()
      await openTab('Mantenimiento')
      await fireEvent.click(screen.getByRole('button', action))
      const dialog = within(screen.getByRole('dialog'))
      invokeMock.mockRejectedValueOnce(new Error('failed'))
      await fireEvent.click(dialog.getByRole('button', confirm))
      expect(await dialog.findByRole('alert')).toHaveTextContent('No se pudo programar el borrado')
      expect(dialog.getByRole('button', confirm)).toBeEnabled()
      expect(screen.queryByText(pending)).toBeNull()
    })

    it('reports an unreadable pending status instead of offering another clear', async () => {
      await renderLoadedSettingsView()
      invokeMock.mockImplementation(async (command: string) => {
        if (command === 'navegador_clear_pending') throw new Error('failed')
      })
      await openTab('Mantenimiento')
      expect(await screen.findByRole('alert')).toHaveTextContent(
        'No se pudo comprobar si hay un borrado pendiente'
      )
      expect(screen.getByRole('button', action)).toBeDisabled()
      expect(invokeMock).not.toHaveBeenCalledWith('navegador_schedule_clear')
    })
  })

  it('opens the Mantenimiento tab, in Pro and in Lite, on the image versions review', async () => {
    render(SettingsView)

    const tabs = (await screen.findAllByRole('tab')).map((tab) => tab.textContent?.trim())
    // After Copias; Apariencia stays last.
    expect(tabs.indexOf('Mantenimiento')).toBe(tabs.indexOf('Copias') + 1)

    await fireEvent.click(screen.getByRole('tab', { name: 'Mantenimiento' }))

    expect(screen.getByRole('tab', { name: 'Mantenimiento' })).toHaveAttribute(
      'aria-selected',
      'true'
    )
    expect(
      screen.getByRole('heading', { name: 'Revisar versiones de imágenes' })
    ).toBeInTheDocument()
    // Opening the tab reviews nothing: the review starts on its button.
    expect(screen.getByRole('button', { name: 'Revisar' })).toBeInTheDocument()
    expect(invokeMock).not.toHaveBeenCalledWith('scan_image_version_repairs')
  })

  it.runIf(LOCAL_ML)(
    'exposes the local speaker-diarization checkbox under the Parakeet engine',
    async () => {
      settingsGetMock.mockImplementation(async (key: string) => {
        if (key === 'stt_mode') return 'local'
        return null
      })
      const { unmount } = render(SettingsView)
      try {
        await openTab('Motores')
        const name = { name: /Detectar hablantes/i }
        expect(await screen.findByRole('checkbox', name)).not.toBeChecked()
        await fireEvent.click(await screen.findByRole('checkbox', name))
        await waitFor(() => expect(screen.getByRole('checkbox', name)).toBeChecked())
        await fireEvent.click(screen.getByRole('button', { name: 'Guardar cambios' }))
        await waitFor(() =>
          expect(settingsSetMock).toHaveBeenCalledWith('stt_local_diarize', 'true')
        )
      } finally {
        unmount()
      }
    }
  )

  // R11: dictation no longer downloads Parakeet; Configuración says whether
  // the model is there and starts the download.
  it.runIf(LOCAL_ML)('offers the Parakeet download while the model is missing', async () => {
    settingsGetMock.mockImplementation(async (key: string) => {
      if (key === 'stt_mode') return 'local'
      return null
    })
    invokeMock.mockImplementation(async (command: string) => {
      if (command === 'stt_parakeet_model_info') {
        return {
          installed: false,
          downloading: false,
          missing_bytes: 2_552_491_649,
          total_bytes: 2_552_491_649,
          directory: 'C:/cache/models/parakeet-tdt-0.6b-v3',
        }
      }
      if (command === 'stt_parakeet_download_model') return 'started'
      return undefined
    })
    const { unmount } = render(SettingsView)
    try {
      await openTab('Modelos locales')
      await fireEvent.click(await screen.findByRole('button', { name: /Descargar Parakeet/ }))
      await waitFor(() => expect(invokeMock).toHaveBeenCalledWith('stt_parakeet_download_model'))
      expect(await screen.findByText(/Descargando Parakeet/)).toBeInTheDocument()
    } finally {
      unmount()
    }
  })

  // The local vision engines run on NVIDIA, AMD, Intel or Apple GPUs; a
  // non-NVIDIA one needs 4 GB for GLM-OCR and 6 GB for the Qwen corrector.
  const visionInfo = (overrides: Record<string, unknown>) => ({
    model_present: true,
    mmproj_present: true,
    server_present: false,
    server_source: 'download',
    gpu_fits: true,
    min_vram_gb: 4,
    models_dir: 'C:/models',
    repo_url: 'https://huggingface.co',
    ...overrides,
  })

  it.runIf(LOCAL_ML)(
    'offers llama-server on a GPU that fits and warns where one does not',
    async () => {
      invokeMock.mockImplementation(async (command: string) => {
        if (command === 'glm_ocr_local_info') return visionInfo({})
        if (command === 'qwen_correction_local_info')
          return visionInfo({ gpu_fits: false, min_vram_gb: 6 })
        return undefined
      })
      const { unmount } = render(SettingsView)
      try {
        await openTab('Modelos locales')
        expect(
          await screen.findAllByRole('button', { name: 'Descargar llama-server' })
        ).toHaveLength(2)
        expect(
          screen.getAllByText(
            'La GPU de este equipo tiene menos de 6 GB de memoria de video: este modelo no entra, así que no se usa.'
          )
        ).toHaveLength(1)
        expect(screen.queryByText(/menos de 4 GB/)).not.toBeInTheDocument()
      } finally {
        unmount()
      }
    }
  )

  it.runIf(LOCAL_ML)('says llama-server is not offered without a usable GPU', async () => {
    invokeMock.mockImplementation(async (command: string) =>
      command === 'glm_ocr_local_info' || command === 'qwen_correction_local_info'
        ? visionInfo({ server_source: 'requires_gpu', gpu_fits: false })
        : undefined
    )
    const { unmount } = render(SettingsView)
    try {
      await openTab('Modelos locales')
      expect(
        await screen.findAllByText(
          /se descarga solo en equipos con GPU NVIDIA, o AMD, Intel o Apple/
        )
      ).toHaveLength(2)
      expect(
        screen.queryByRole('button', { name: 'Descargar llama-server' })
      ).not.toBeInTheDocument()
      expect(screen.queryByText(/memoria de video: este modelo no entra/)).not.toBeInTheDocument()
    } finally {
      unmount()
    }
  })

  describe('the OCRL package card', () => {
    const handlers = new Map<string, Array<(event: unknown) => unknown>>()
    const emit = async (name: string, payload: unknown = {}) => {
      for (const handler of [...(handlers.get(name) ?? [])]) await handler({ payload })
    }
    let installed: boolean
    let download: () => Promise<string>

    beforeEach(() => {
      installed = false
      download = async () => 'complete'
      handlers.clear()
      vi.mocked(listen).mockImplementation((async (
        name: string,
        handler: (event: unknown) => unknown
      ) => {
        handlers.set(name, [...(handlers.get(name) ?? []), handler])
        return () =>
          handlers.set(
            name,
            (handlers.get(name) ?? []).filter((candidate) => candidate !== handler)
          )
      }) as unknown as typeof listen)
      settingsGetMock.mockImplementation(async () => null)
      invokeMock.mockImplementation(async (command: string) => {
        if (command === 'ppocr_v6_local_info')
          return {
            installed,
            download_bytes: 70_242_664,
            models_dir: 'C:/cache/models/ppocr-v6-tiny',
            repo_url: 'https://github.com/zibo-chen/rust-paddle-ocr',
          }
        if (command === 'ppocr_v6_download_models') return download()
        if (command === 'ppocr_v6_delete_models') {
          installed = false
          return 70_242_664
        }
        return undefined
      })
    })
    afterEach(() => {
      vi.mocked(listen).mockImplementation(() => Promise.resolve(vi.fn()))
    })

    it('names the four files, downloads them with progress and deletes them', async () => {
      let finish!: (state: string) => void
      download = () => new Promise((resolve) => (finish = resolve))
      await renderLoadedSettingsView()
      await openTab('Modelos locales')
      expect(await screen.findByRole('heading', { name: /^Paquete de OCRL/ })).toBeInTheDocument()
      expect(
        screen.getByText(
          'PP-DocLayoutV4_official_fp16.mnn PP-OCRv6_tiny_det.mnn PP-OCRv6_tiny_rec.mnn ppocr_keys_v6_tiny.txt'
        )
      ).toBeInTheDocument()

      await fireEvent.click(screen.getByRole('button', { name: 'Descargar paquete (67 MiB)' }))
      await waitFor(() => expect(finish).toBeTypeOf('function'))
      await emit('ppocr-v6:download_progress', { pct: 40 })
      expect(await screen.findByText('40% — Descargando modelos…')).toBeInTheDocument()

      installed = true
      finish('complete')
      expect(await screen.findByText('Paquete de OCRL instalado.')).toBeInTheDocument()

      await fireEvent.click(screen.getByRole('button', { name: 'Borrar paquete de OCRL' }))
      expect(invokeMock).toHaveBeenCalledWith('ppocr_v6_delete_models')
      expect(
        await screen.findByRole('button', { name: 'Descargar paquete (67 MiB)' })
      ).toBeInTheDocument()
    })

    it('shows why a download failed and offers it again', async () => {
      download = () => Promise.reject('Sin espacio')
      await renderLoadedSettingsView()
      await openTab('Modelos locales')
      await fireEvent.click(
        await screen.findByRole('button', { name: 'Descargar paquete (67 MiB)' })
      )
      expect(await screen.findByText(/Sin espacio/)).toBeInTheDocument()
      expect(screen.getByRole('button', { name: 'Reintentar descarga' })).toBeEnabled()
    })

    it.runIf(LOCAL_ML)('stays in progress until the last file of the Pro download', async () => {
      download = async () => 'started'
      await renderLoadedSettingsView()
      await openTab('Modelos locales')
      await fireEvent.click(
        await screen.findByRole('button', { name: 'Descargar paquete (67 MiB)' })
      )
      await waitFor(() => expect(invokeMock).toHaveBeenCalledWith('ppocr_v6_download_models'))
      await emit('ppocr-v6:download_complete')
      expect(screen.getByRole('progressbar', { name: 'Descargando modelos…' })).toBeInTheDocument()
      installed = true
      await emit('ppocr-v6:download_complete')
      expect(await screen.findByText('Paquete de OCRL instalado.')).toBeInTheDocument()
    })

    it.runIf(LOCAL_ML)('says the package is optional until its engine is chosen', async () => {
      const optional = /Solo hace falta si elegís este motor en Motores/
      await renderLoadedSettingsView()
      await openTab('Modelos locales')
      const card = within(
        (await screen.findByRole('heading', { name: /^Paquete de OCRL/ })).closest('section')!
      )
      expect(card.getByText(optional)).toBeInTheDocument()
      expect(card.queryByText('Faltan modelos:')).not.toBeInTheDocument()
      expect(card.getByRole('button', { name: 'Descargar paquete (67 MiB)' })).toBeEnabled()

      await openTab('Motores')
      await fireEvent.click(screen.getByRole('radio', { name: /PP-OCRv6 Tiny/ }))
      await openTab('Modelos locales')
      expect(await screen.findByText('Faltan modelos:', { selector: 'section *' })).toBeVisible()
      expect(screen.queryByText(optional)).not.toBeInTheDocument()
    })

    it.runIf(!LOCAL_ML)('says in Lite that the package is missing', async () => {
      await renderLoadedSettingsView()
      await openTab('Modelos locales')
      expect(await screen.findByText('Faltan modelos:')).toBeInTheDocument()
      expect(screen.queryByText(/Solo hace falta si elegís/)).not.toBeInTheDocument()
    })

    it.runIf(LOCAL_ML)('offers no library engine in Pro: the library follows OCRL', async () => {
      await renderLoadedSettingsView()
      expect(screen.queryByRole('heading', { name: 'OCR de la Biblioteca' })).toBeNull()
      await openTab('Motores')
      expect(
        screen.getByText(/El elegido también lee las páginas escaneadas de la Biblioteca/)
      ).toBeVisible()
      expect(screen.queryByText(/Hasta entonces, la Biblioteca lee/)).not.toBeInTheDocument()
      await fireEvent.click(screen.getByRole('radio', { name: /PP-OCRv6 Tiny/ }))
      expect(
        screen.getByText(/Hasta entonces, la Biblioteca lee con PP-OCRv5 Latin/)
      ).toBeInTheDocument()
      await fireEvent.click(screen.getByRole('button', { name: 'Guardar cambios' }))
      await waitFor(() => expect(settingsSetMock).toHaveBeenCalledWith('ocrl_engine', 'tiny'))
      expect(settingsSetMock).not.toHaveBeenCalledWith('library_ocr_engine', expect.anything())
    })

    describe.runIf(!LOCAL_ML)('the library engine in Lite', () => {
      const ocrh = () => screen.getByRole('radio', { name: /^OCRH/ })
      const ocrl = () => screen.getByRole('radio', { name: /^OCRL/ })
      const waiting = /Podés guardar igual: las obras que necesiten OCR esperan/
      const downloads = () =>
        invokeMock.mock.calls.filter(([command]) => command === 'ppocr_v6_download_models')
      const save = async () => {
        await fireEvent.click(screen.getByRole('button', { name: 'Guardar cambios' }))
      }

      it.each([
        [null, 'ocrh'],
        ['', 'ocrh'],
        ['glm', 'ocrh'],
        ['ocrh', 'ocrh'],
        ['ocrl', 'ocrl'],
      ])('shows a stored %j as %s', async (stored, engine) => {
        settingsGetMock.mockImplementation(async (key: string) =>
          key === 'library_ocr_engine' ? stored : null
        )
        await renderLoadedSettingsView()
        expect(screen.getByRole('heading', { name: 'OCR de la Biblioteca' })).toBeInTheDocument()
        expect(engine === 'ocrl' ? ocrl() : ocrh()).toBeChecked()
        // Reading a stored choice never asks anything.
        expect(screen.queryByRole('dialog')).toBeNull()
        expect(screen.queryAllByText(waiting)).toHaveLength(engine === 'ocrl' ? 1 : 0)
        expect(screen.queryByText('Cambios sin guardar')).toBeNull()
      })

      it('says what each engine costs and what happens to the works', async () => {
        await renderLoadedSettingsView()
        expect(
          screen.getByText(
            /Lo que ya está leído no se vuelve a leer.*en el momento en que les toca/
          )
        ).toBeInTheDocument()
        expect(ocrh()).toHaveAccessibleDescription(/Remoto y pago/)
        expect(ocrl()).toHaveAccessibleDescription(/en este equipo, gratis y sin clave.*67 MiB/)
      })

      it('saves OCRL without asking when the package is installed', async () => {
        installed = true
        await renderLoadedSettingsView()
        await fireEvent.click(ocrl())
        expect(screen.queryByRole('dialog')).toBeNull()
        expect(screen.queryByText(waiting)).toBeNull()
        await save()
        await waitFor(() =>
          expect(settingsSetMock).toHaveBeenCalledWith('library_ocr_engine', 'ocrl')
        )
        expect(downloads()).toHaveLength(0)
        // Pro's own engine is not touched from Lite.
        expect(settingsSetMock).not.toHaveBeenCalledWith('ocrl_engine', expect.anything())
      })

      it('downloads the package once the person accepts', async () => {
        download = async () => {
          installed = true
          return 'complete'
        }
        await renderLoadedSettingsView()
        await fireEvent.click(ocrl())
        const dialog = screen.getByRole('dialog', { name: 'Paquete de OCRL' })
        expect(dialog).toHaveTextContent(/PP-DocLayoutV4 y PP-OCRv6 Tiny \(67 MiB\)/)
        expect(downloads()).toHaveLength(0)
        await fireEvent.click(within(dialog).getByRole('button', { name: 'Descargar (67 MiB)' }))
        await waitFor(() => expect(screen.queryByText(waiting)).toBeNull())
        expect(downloads()).toHaveLength(1)
        expect(screen.queryByRole('dialog')).toBeNull()
        expect(ocrl()).toBeChecked()
      })

      it('keeps OCRL and saves it when the person declines the download', async () => {
        await renderLoadedSettingsView()
        await fireEvent.click(ocrl())
        await fireEvent.click(
          within(screen.getByRole('dialog')).getByRole('button', { name: 'Cancelar' })
        )
        expect(screen.queryByRole('dialog')).toBeNull()
        expect(ocrl()).toBeChecked()
        expect(screen.getByText(waiting)).toBeInTheDocument()
        expect(screen.getByRole('button', { name: 'Descargar paquete (67 MiB)' })).toBeEnabled()
        await save()
        await waitFor(() =>
          expect(settingsSetMock).toHaveBeenCalledWith('library_ocr_engine', 'ocrl')
        )
        expect(downloads()).toHaveLength(0)
      })

      it('says why the download failed and offers it again', async () => {
        download = () => Promise.reject('Sin espacio')
        await renderLoadedSettingsView()
        await fireEvent.click(ocrl())
        await fireEvent.click(screen.getByRole('button', { name: 'Descargar (67 MiB)' }))
        expect(await screen.findByText(/Sin espacio/)).toBeInTheDocument()
        expect(ocrl()).toBeChecked()
        expect(screen.getByText(waiting)).toBeInTheDocument()
        await fireEvent.click(screen.getByRole('button', { name: 'Reintentar descarga' }))
        await waitFor(() => expect(downloads()).toHaveLength(2))
      })
    })
  })

  describe.runIf(LOCAL_ML)('local vision models on this machine', () => {
    const missingModels = (command: string, gpuFits: boolean) => ({
      model_present: false,
      mmproj_present: false,
      server_present: false,
      server_source: gpuFits ? 'download' : 'requires_gpu',
      gpu_fits: gpuFits,
      min_vram_gb: command === 'qwen_correction_local_info' ? 6 : 4,
      models_dir: 'C:/cache/models/glm-ocr',
      repo_url: 'https://huggingface.co/ggml-org/GLM-OCR-GGUF',
    })

    function answerVisionInfo(gpuFits: boolean) {
      settingsGetMock.mockImplementation(async () => null)
      invokeMock.mockImplementation(async (command: string) =>
        command === 'glm_ocr_local_info' || command === 'qwen_correction_local_info'
          ? missingModels(command, gpuFits)
          : undefined
      )
    }

    it('explains why GLM-OCR and Qwen are not downloaded without a GPU that runs them', async () => {
      answerVisionInfo(false)
      const { unmount } = render(SettingsView)
      try {
        await openTab('Modelos locales')
        expect(
          await screen.findByText(
            'Necesita una GPU NVIDIA, o AMD, Intel o Apple con al menos 4 GB de memoria de video: este equipo no tiene, así que no se descarga. Esta función usa el motor remoto o PaddleOCR-VL.'
          )
        ).toBeInTheDocument()
        expect(
          screen.getByText(/con al menos 6 GB de memoria de video: este equipo no tiene/)
        ).toBeInTheDocument()
        expect(screen.queryByRole('button', { name: /Descargar modelos/ })).toBeNull()
        expect(screen.queryByRole('button', { name: /Descargar llama-server/ })).toBeNull()
      } finally {
        unmount()
      }
    })

    it('offers the GLM-OCR and Qwen downloads on a GPU that runs them', async () => {
      answerVisionInfo(true)
      const { unmount } = render(SettingsView)
      try {
        await openTab('Modelos locales')
        expect(await screen.findAllByRole('button', { name: /Descargar modelos/ })).toHaveLength(2)
        expect(screen.queryByText(/este equipo no tiene, así que no se descarga/)).toBeNull()
      } finally {
        unmount()
      }
    })

    function answerInstalledModels(gpuFits: boolean, deleteFails = false) {
      let qwenDeleted = false
      settingsGetMock.mockImplementation(async () => null)
      invokeMock.mockImplementation(async (command: string) => {
        if (command === 'glm_ocr_local_info') return visionInfo({ gpu_fits: gpuFits })
        if (command === 'qwen_correction_local_info')
          return qwenDeleted
            ? missingModels(command, gpuFits)
            : visionInfo({ gpu_fits: gpuFits, min_vram_gb: 6 })
        if (command === 'qwen_correction_delete_models') {
          if (deleteFails) throw new Error('No se pudo borrar el modelo: está en uso')
          qwenDeleted = true
          return 3_100_000_000
        }
        return undefined
      })
    }

    it('offers to delete installed models and not missing ones', async () => {
      answerInstalledModels(true)
      const { unmount } = render(SettingsView)
      try {
        await openTab('Modelos locales')
        expect(await screen.findAllByRole('button', { name: 'Borrar modelos' })).toHaveLength(2)
        expect(screen.queryByText(/Podés borrarlos para liberar/)).toBeNull()
      } finally {
        unmount()
      }

      answerVisionInfo(true)
      const missing = render(SettingsView)
      try {
        await openTab('Modelos locales')
        await screen.findAllByRole('button', { name: /Descargar modelos/ })
        expect(screen.queryByRole('button', { name: 'Borrar modelos' })).toBeNull()
      } finally {
        missing.unmount()
      }
    })

    it('says how much space deleting frees when the GPU cannot run the models', async () => {
      answerInstalledModels(false)
      const { unmount } = render(SettingsView)
      try {
        await openTab('Modelos locales')
        expect(
          await screen.findByText('Podés borrarlos para liberar unos 1,4 GB.')
        ).toBeInTheDocument()
        expect(screen.getByText('Podés borrarlos para liberar unos 2,9 GB.')).toBeInTheDocument()
      } finally {
        unmount()
      }
    })

    it('deletes the models only after confirming, then shows them missing', async () => {
      answerInstalledModels(true)
      const { unmount } = render(SettingsView)
      try {
        await openTab('Modelos locales')
        const buttons = await screen.findAllByRole('button', { name: 'Borrar modelos' })
        await fireEvent.click(buttons[1]!)
        const dialog = await screen.findByRole('dialog')
        expect(within(dialog).getByText('¿Borrar los modelos de Qwen3-VL?')).toBeInTheDocument()
        expect(within(dialog).getByText(/se liberan unos 2,9 GB/)).toBeInTheDocument()
        expect(invokeMock).not.toHaveBeenCalledWith('qwen_correction_delete_models')

        await fireEvent.click(within(dialog).getByRole('button', { name: 'Borrar modelos' }))
        await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull())
        expect(invokeMock).toHaveBeenCalledWith('qwen_correction_delete_models')
        expect(invokeMock).not.toHaveBeenCalledWith('glm_ocr_delete_models')
        expect(
          screen.getByText('Qwen3VL-4B-Instruct-Q4_K_M.gguf mmproj-Qwen3VL-4B-Instruct-Q8_0.gguf')
        ).toBeInTheDocument()
        expect(screen.getAllByRole('button', { name: 'Borrar modelos' })).toHaveLength(1)
      } finally {
        unmount()
      }
    })

    it('starts with PP-OCRv5 Latin, and offers the shared engine as the faster choice', async () => {
      settingsGetMock.mockImplementation(async (key: string) =>
        // The old profile was stored on every save: it says nothing.
        key === 'ocrl_profile' ? 'v6_tiny' : null
      )
      invokeMock.mockImplementation(async (command: string) =>
        command === 'ppocr_v6_local_info'
          ? { installed: false, download_bytes: 70_242_664, models_dir: '', repo_url: '' }
          : undefined
      )
      await renderLoadedSettingsView()
      await openTab('Motores')
      const engines = within(screen.getByRole('radiogroup', { name: 'Motor de OCRL' }))
      const [v5, tiny] = engines.getAllByRole('radio')
      expect(engines.getAllByRole('radio')).toHaveLength(2)
      expect(v5).toHaveAccessibleName(/PP-DocLayoutV3 \+ PP-OCRv5 Latin/)
      expect(v5).toHaveAccessibleDescription(/predeterminado.*Viene con la base de IA de Pro/)
      expect(v5).toBeChecked()
      expect(tiny).toHaveAccessibleName(/PP-DocLayoutV4 \+ PP-OCRv6 Tiny/)
      expect(tiny).toHaveAccessibleDescription(/más rápid.*EntropIA Lite.*una sola vez/)
      expect(screen.queryByText(/la primera vez que uses OCRL/)).not.toBeInTheDocument()

      await fireEvent.click(tiny!)
      expect(
        screen.getByText(/se descarga la primera vez que uses OCRL, después de preguntarte/)
      ).toBeInTheDocument()
      await fireEvent.click(v5!)
      expect(screen.queryByText(/la primera vez que uses OCRL/)).not.toBeInTheDocument()
      await fireEvent.click(screen.getByRole('button', { name: 'Guardar cambios' }))
      await waitFor(() => expect(settingsSetMock).toHaveBeenCalledWith('ocrl_engine', 'v5_latin'))
      expect(settingsSetMock).not.toHaveBeenCalledWith('ocrl_profile', expect.anything())
    })

    it.each([
      ['v5_latin', /PP-OCRv5 Latin/],
      ['tiny', /PP-DocLayoutV4 \+ PP-OCRv6 Tiny/],
      ['something else', /PP-OCRv5 Latin/],
    ])('shows the OCRL engine for a stored %j', async (stored, name) => {
      settingsGetMock.mockImplementation(async (key: string) =>
        key === 'ocrl_engine' ? stored : null
      )
      await renderLoadedSettingsView()
      await openTab('Motores')
      expect(screen.getByRole('radio', { name })).toBeChecked()
    })

    it('shows the saved layout threshold and saves a new one inside its range', async () => {
      settingsGetMock.mockImplementation(async (key: string) =>
        key === 'ocr_layout_threshold' ? '0.35' : null
      )
      invokeMock.mockImplementation(async () => undefined)
      await renderLoadedSettingsView()
      await openTab('Motores')
      const field = await screen.findByRole('spinbutton', { name: 'Umbral de detección de cajas' })
      expect(field).toHaveValue(0.35)
      await fireEvent.input(field, { target: { value: '0.95' } })
      await fireEvent.click(screen.getByRole('button', { name: 'Guardar cambios' }))
      await waitFor(() =>
        expect(settingsSetMock).toHaveBeenCalledWith('ocr_layout_threshold', '0.9')
      )
    })

    it('shows the default layout threshold when none is saved', async () => {
      settingsGetMock.mockImplementation(async () => null)
      invokeMock.mockImplementation(async () => undefined)
      await renderLoadedSettingsView()
      await openTab('Motores')
      const field = await screen.findByRole('spinbutton', { name: 'Umbral de detección de cajas' })
      expect(field).toHaveValue(0.4)
    })

    it('downloads and deletes the PaddleOCR-VL models from their own card', async () => {
      let installed = false
      settingsGetMock.mockImplementation(async () => null)
      invokeMock.mockImplementation(async (command: string) => {
        if (command === 'paddle_vl_local_info')
          return installed
            ? visionInfo({ download_bytes: 1_817_539_616 })
            : {
                ...missingModels(command, true),
                download_bytes: 1_817_539_616,
                models_dir: 'C:/cache/models/paddleocr-vl',
              }
        if (command === 'paddle_vl_download_models') return 'started'
        if (command === 'paddle_vl_delete_models') {
          installed = false
          return 1_817_539_616
        }
        return undefined
      })
      const { unmount } = render(SettingsView)
      try {
        await openTab('Modelos locales')
        expect(
          await screen.findByRole('heading', { name: 'OCRH local (PaddleOCR-VL en la GPU)' })
        ).toBeInTheDocument()
        expect(
          screen.getByText('PaddleOCR-VL-1.6-GGUF.gguf PaddleOCR-VL-1.6-GGUF-mmproj.gguf')
        ).toBeInTheDocument()

        await fireEvent.click(screen.getByRole('button', { name: 'Descargar modelos (~1,8 GB)' }))
        expect(invokeMock).toHaveBeenCalledWith('paddle_vl_download_models')
        expect(invokeMock).not.toHaveBeenCalledWith('glm_ocr_download_models')
        expect(await screen.findByText(/Descargando modelos…/)).toBeInTheDocument()
      } finally {
        unmount()
      }

      installed = true
      const ready = render(SettingsView)
      try {
        await openTab('Modelos locales')
        expect(await screen.findByText('Modelos PaddleOCR-VL instalados.')).toBeInTheDocument()
        await fireEvent.click(screen.getByRole('button', { name: 'Borrar modelos' }))
        const dialog = await screen.findByRole('dialog')
        expect(within(dialog).getByText('¿Borrar los modelos de PaddleOCR-VL?')).toBeInTheDocument()
        expect(within(dialog).getByText(/se liberan unos 1,8 GB/)).toBeInTheDocument()
        await fireEvent.click(within(dialog).getByRole('button', { name: 'Borrar modelos' }))
        await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull())
        expect(invokeMock).toHaveBeenCalledWith('paddle_vl_delete_models')
        expect(invokeMock).not.toHaveBeenCalledWith('glm_ocr_delete_models')
        expect(
          await screen.findByRole('button', { name: 'Descargar modelos (~1,8 GB)' })
        ).toBeInTheDocument()
      } finally {
        ready.unmount()
      }
    })

    it('keeps the dialog open with the reason when the files cannot be deleted', async () => {
      answerInstalledModels(true, true)
      const { unmount } = render(SettingsView)
      try {
        await openTab('Modelos locales')
        const buttons = await screen.findAllByRole('button', { name: 'Borrar modelos' })
        await fireEvent.click(buttons[1]!)
        const dialog = await screen.findByRole('dialog')
        await fireEvent.click(within(dialog).getByRole('button', { name: 'Borrar modelos' }))
        expect(
          await within(dialog).findByText('No se pudo borrar el modelo: está en uso')
        ).toBeInTheDocument()
        expect(screen.getAllByRole('button', { name: 'Borrar modelos' }).length).toBeGreaterThan(1)
      } finally {
        unmount()
      }
    })
  })

  it.runIf(LOCAL_ML)('shows the Parakeet model as ready once it is on disk', async () => {
    settingsGetMock.mockImplementation(async (key: string) => {
      if (key === 'stt_mode') return 'local'
      return null
    })
    invokeMock.mockImplementation(async (command: string) =>
      command === 'stt_parakeet_model_info'
        ? {
            installed: true,
            downloading: false,
            missing_bytes: 0,
            total_bytes: 2_552_491_649,
            directory: 'C:/cache/models/parakeet-tdt-0.6b-v3',
          }
        : undefined
    )
    const { unmount } = render(SettingsView)
    try {
      await openTab('Modelos locales')
      expect(await screen.findByText('Modelo Parakeet descargado.')).toBeInTheDocument()
      expect(screen.queryByRole('button', { name: /Descargar Parakeet/ })).toBeNull()
    } finally {
      unmount()
    }
  })

  it('keeps naming OpenRouter once a custom server is set: the URL no longer replaces it', async () => {
    const stored: Record<string, string> = {
      openai_compatible_base_url: 'http://127.0.0.1:11434',
      llm_mode: 'openrouter',
    }
    settingsGetMock.mockImplementation(async (key: string) => stored[key] ?? null)
    const { unmount } = render(SettingsView)
    try {
      await openTab(DEFAULT_TAB)
      // The LLM mode block exists only where a local model can run.
      if (LOCAL_ML) {
        // ENT-004b: a set URL no longer diverts the mode sentences to the
        // custom server; every mode names OpenRouter.
        expect(
          await screen.findByText('Usa exclusivamente tu cuenta remota de OpenRouter.')
        ).toBeInTheDocument()
        expect(screen.queryByText(/Usa tu servidor propio para/)).toBeNull()
      }

      await fireEvent.click(screen.getByRole('tab', { name: 'Model Params' }))
      // Every flow names its provider in the catalog now: one shared hint.
      expect(
        (await screen.findAllByText('Modelo de este proceso, del proveedor elegido en el catálogo'))
          .length
      ).toBe(6)
      expect(screen.queryByText('Modelo de tu servidor propio que usa este proceso')).toBeNull()
    } finally {
      unmount()
    }
  })

  it.runIf(LOCAL_ML)('describes local embeddings without OpenRouter', async () => {
    settingsGetMock.mockImplementation(async (key: string) =>
      key === 'embedding_provider' ? 'local' : null
    )
    const { unmount } = render(SettingsView)
    try {
      await openTab('Motores')
      expect(
        await screen.findByText(/vectoriza en este equipo con un modelo BGE-M3/)
      ).toBeInTheDocument()
      expect(screen.queryByText(/vectoriza por API usando OpenRouter/)).toBeNull()
    } finally {
      unmount()
    }
  })

  it('saves a custom OpenAI-compatible base URL for remote generation', async () => {
    settingsGetMock.mockImplementation(async () => null)
    const { unmount } = render(SettingsView)
    try {
      // The label is shared with the provider checkbox: target the URL field.
      const input = await screen.findByRole('textbox', {
        name: /Servidor OpenAI-compatible/,
      })
      await fireEvent.input(input, { target: { value: 'http://127.0.0.1:11434' } })
      await fireEvent.click(screen.getByRole('button', { name: 'Guardar cambios' }))
      await waitFor(() =>
        expect(settingsSetMock).toHaveBeenCalledWith(
          'openai_compatible_base_url',
          'http://127.0.0.1:11434'
        )
      )
    } finally {
      unmount()
    }
  })

  it.runIf(LOCAL_ML)(
    'exposes the LLM mode, embedding provider, STT and OCR-H local selectors',
    async () => {
      render(SettingsView)
      await openTab('Motores')

      // LLM mode (3) + embedding provider (2) + STT (3) + OCR-H (3) + OCRL engine (2) = 13 radios.
      await waitFor(() => {
        expect(screen.getAllByRole('radio')).toHaveLength(13)
      })
      // The embedding provider exposes the unambiguous local ONNX option.
      expect(screen.getByRole('radio', { name: /Local ONNX/i })).toBeInTheDocument()
      // Each modal flow (LLM, STT, OCR-H) plus embeddings exposes a "Local" option.
      expect(screen.getAllByRole('radio', { name: /^Local/ }).length).toBeGreaterThanOrEqual(4)
    }
  )

  // The download listeners are registered one `await listen(...)` at a
  // time. A view torn down mid-registration used to push the late ones into
  // a list its onDestroy had already emptied, leaving them live for the rest
  // of the session (drop-dup fix, same leak class as CollectionView's).
  it.runIf(LOCAL_ML)(
    'releases download listeners that finish registering after the view is gone',
    async () => {
      applyDefaultSettingsBackend()
      const pending: Array<(unlisten: () => void) => void> = []
      vi.mocked(listen).mockImplementation(
        () =>
          new Promise((resolve) => {
            pending.push(resolve as (unlisten: () => void) => void)
          })
      )
      try {
        const { unmount } = render(SettingsView)
        await waitFor(() => expect(pending.length).toBeGreaterThan(0))
        unmount()

        const unlistens: Array<ReturnType<typeof vi.fn>> = []
        while (pending.length > 0) {
          const unlisten = vi.fn()
          unlistens.push(unlisten)
          pending.shift()!(unlisten)
          await new Promise((resolve) => setTimeout(resolve, 0))
        }

        expect(unlistens.length).toBeGreaterThan(1)
        for (const unlisten of unlistens) expect(unlisten).toHaveBeenCalledOnce()
      } finally {
        vi.mocked(listen).mockImplementation(() => Promise.resolve(vi.fn()))
      }
    }
  )

  // A failed registration used to abandon the listeners that had already
  // landed: the sequential array literal never completed, so nothing called
  // their unlisten (same leak class as the destroy race above).
  it.runIf(LOCAL_ML)(
    'releases the download listeners already registered when a later registration fails',
    async () => {
      applyDefaultSettingsBackend()
      const consoleError = vi.spyOn(console, 'error').mockImplementation(() => undefined)
      const unlistens: Array<ReturnType<typeof vi.fn>> = []
      vi.mocked(listen).mockImplementation((async (name: string) => {
        if (name === 'embedding:download_progress') throw new Error('listen failed')
        const unlisten = vi.fn()
        unlistens.push(unlisten)
        return unlisten
      }) as unknown as typeof listen)
      try {
        render(SettingsView)

        await waitFor(() => {
          expect(unlistens).toHaveLength(8)
          for (const unlisten of unlistens) expect(unlisten).toHaveBeenCalledOnce()
        })
        expect(consoleError).toHaveBeenCalled()
      } finally {
        consoleError.mockRestore()
        vi.mocked(listen).mockImplementation(() => Promise.resolve(vi.fn()))
      }
    }
  )

  it.runIf(LOCAL_ML)(
    'ignores a download event Tauri still delivers after the view is gone',
    async () => {
      applyDefaultSettingsBackend()
      const handlers = new Map<string, (event: unknown) => unknown>()
      vi.mocked(listen).mockImplementation((async (
        name: string,
        handler: (event: unknown) => unknown
      ) => {
        handlers.set(name, handler)
        return vi.fn()
      }) as unknown as typeof listen)
      try {
        const { unmount } = render(SettingsView)
        await waitFor(() => expect(handlers.has('reranker:download_error')).toBe(true))
        unmount()
        llmLocalModelInfoMock.mockClear()

        await handlers.get('llm:download_complete')!({ payload: {} })

        expect(llmLocalModelInfoMock).not.toHaveBeenCalled()
      } finally {
        vi.mocked(listen).mockImplementation(() => Promise.resolve(vi.fn()))
      }
    }
  )

  it.runIf(LOCAL_ML)('shows and starts installation of the Pro local RAG reranker', async () => {
    render(SettingsView)
    await openTab('Modelos locales')

    expect(await screen.findByRole('heading', { name: 'Reranker RAG local' })).toBeInTheDocument()
    expect(await screen.findByText('Modelo sin instalar')).toBeInTheDocument()

    await fireEvent.click(screen.getByRole('button', { name: 'Instalar reranker local' }))

    expect(rerankerDownloadModelMock).toHaveBeenCalledOnce()
  })

  // Audit item 17: the download keeps running while the user is elsewhere.
  it.runIf(LOCAL_ML)(
    'keeps a model download in progress after leaving and coming back, until it ends',
    async () => {
      const handlers = new Map<string, Array<(event: unknown) => unknown>>()
      vi.mocked(listen).mockImplementation((async (
        name: string,
        handler: (event: unknown) => unknown
      ) => {
        handlers.set(name, [...(handlers.get(name) ?? []), handler])
        return () => {
          handlers.set(
            name,
            (handlers.get(name) ?? []).filter((candidate) => candidate !== handler)
          )
        }
      }) as unknown as typeof listen)
      try {
        const first = render(SettingsView)
        await openTab('Modelos locales')
        await fireEvent.click(
          await screen.findByRole('button', { name: 'Instalar reranker local' })
        )
        expect(rerankerDownloadModelMock).toHaveBeenCalledOnce()
        first.unmount()

        render(SettingsView)
        await openTab('Modelos locales')
        expect(
          await screen.findByRole('progressbar', { name: 'Instalando reranker…' })
        ).toBeInTheDocument()
        expect(screen.queryByRole('button', { name: 'Instalar reranker local' })).toBeNull()

        for (const handler of handlers.get('reranker:download_complete') ?? []) {
          await handler({ payload: { path: 'C:/models/reranker' } })
        }
        expect(
          await screen.findByRole('button', { name: 'Instalar reranker local' })
        ).toBeInTheDocument()
      } finally {
        vi.mocked(listen).mockImplementation(() => Promise.resolve(vi.fn()))
      }
    }
  )

  it('saves schema instructions without placeholders and keeps model inheritance live', async () => {
    await renderLoadedSettingsView()
    await fireEvent.click(await screen.findByRole('tab', { name: 'Prompts' }))
    const prompt = screen.getByLabelText('Schema prompt')
    expect(prompt).toHaveValue(
      'Extraé información estructurada de un documento histórico según este esquema.'
    )
    await fireEvent.input(prompt, { target: { value: '  Extraé barcos.  ' } })
    await fireEvent.click(screen.getByRole('button', { name: 'Guardar cambios' }))
    await waitFor(() =>
      expect(settingsSetMock).toHaveBeenCalledWith('prompt_schema', 'Extraé barcos.')
    )
    expect(settingsSetMock).toHaveBeenCalledWith('llm_schema_model', '')
    expect(settingsSetMock).toHaveBeenCalledWith('llm_schema_reasoning', 'model')
    expect(settingsSetMock).toHaveBeenCalledWith('llm_schema_temperature', '0.3')
    expect(settingsSetMock).toHaveBeenCalledWith('llm_schema_max_tokens', '2048')
  })

  it('loads and resets the schema instructions and model defaults', async () => {
    settingsGetMock.mockImplementation(async (key: string) =>
      key === 'prompt_schema' ? 'Extraé nombres.' : null
    )
    settingsGetAllMock.mockResolvedValue([
      { key: 'llm_schema_model', value: 'vendor/schema' },
      { key: 'llm_schema_model_custom_server', value: 'custom/schema' },
      { key: 'llm_schema_temperature', value: '1.4' },
    ])
    await renderLoadedSettingsView()
    await fireEvent.click(await screen.findByRole('tab', { name: 'Prompts' }))
    const prompt = screen.getByLabelText('Schema prompt')
    expect(prompt).toHaveValue('Extraé nombres.')
    const card = within(prompt.closest('.settings__prompt-card') as HTMLElement)
    await fireEvent.click(card.getByRole('button', { name: 'Restaurar default' }))
    expect(prompt).toHaveValue(DEFAULT_PROMPTS.schemaPrompt)
    await fireEvent.click(screen.getByRole('tab', { name: 'Model Params' }))
    const model = screen.getByPlaceholderText('El modelo general')
    const params = within(model.closest('.settings__param-card') as HTMLElement)
    expect(params.getByLabelText('temperature (0-2)')).toHaveValue(1.4)
    await fireEvent.click(params.getByRole('button', { name: 'Restaurar defaults' }))
    await fireEvent.click(screen.getByRole('button', { name: 'Guardar cambios' }))
    await waitFor(() =>
      expect(settingsSetMock).toHaveBeenCalledWith('prompt_schema', DEFAULT_PROMPTS.schemaPrompt)
    )
    expect(settingsSetMock).toHaveBeenCalledWith('llm_schema_model', '')
    expect(settingsSetMock).toHaveBeenCalledWith('llm_schema_model_custom_server', '')
    expect(settingsSetMock).toHaveBeenCalledWith('llm_schema_temperature', '0.3')
  })

  it('edits and saves prompt and model parameter settings', async () => {
    await renderLoadedSettingsView()

    await fireEvent.click(await screen.findByRole('tab', { name: 'Prompts' }))
    const ocrPrompt = screen.getByLabelText('OCR correction prompt')
    await fireEvent.input(ocrPrompt, { target: { value: 'Custom OCR {text}' } })

    await fireEvent.click(screen.getByRole('tab', { name: 'Model Params' }))
    const modelInput = screen.getAllByRole('combobox', { name: 'model' })[0]
    const temperatureInput = screen.getAllByLabelText('temperature (0-2)')[0]
    const maxTokensInput = screen.getAllByLabelText('maxTokens (1-16000)')[0]
    expect(modelInput).toBeDefined()
    expect(temperatureInput).toBeDefined()
    expect(maxTokensInput).toBeDefined()
    expect(
      screen.getAllByText('Temperatura: gradúa la creatividad de la respuesta generada (0-2)')
    ).not.toHaveLength(0)
    expect(
      screen.getAllByText('Tokens máximos: limita la longitud de la respuesta generada (1-16000)')
    ).not.toHaveLength(0)
    // The model only travels as a catalog entry, never as free text.
    await chooseModel(modelInput!, 'gpt-test')
    await fireEvent.input(temperatureInput!, { target: { value: '0.6' } })
    await fireEvent.input(maxTokensInput!, { target: { value: '1234' } })

    await fireEvent.click(screen.getByRole('button', { name: 'Guardar cambios' }))

    expect(settingsSetMock).toHaveBeenCalledWith('prompt_ocr_correction', 'Custom OCR {text}')
    expect(settingsSetMock).toHaveBeenCalledWith('llm_ocr_correction_model', 'openai/gpt-test')
    expect(settingsSetMock).toHaveBeenCalledWith('llm_summary_model', 'anthropic/claude-3.7-sonnet')
    expect(settingsSetMock).toHaveBeenCalledWith(
      'openrouter_ner_model',
      'anthropic/claude-3.7-sonnet'
    )
    expect(settingsSetMock).toHaveBeenCalledWith(
      'llm_triplets_model',
      'anthropic/claude-3.7-sonnet'
    )
    expect(settingsSetMock).toHaveBeenCalledWith('llm_ocr_correction_temperature', '0.6')
    expect(settingsSetMock).toHaveBeenCalledWith('llm_ocr_correction_max_tokens', '1234')
  })

  describe('per-flow reasoning', () => {
    // The default backend stores one global model, so all four flows ask
    // about the same one and get the same answer.
    function reasoningSupport(answer: string) {
      invokeMock.mockImplementation(async (command: string) =>
        command === 'llm_model_reasoning_support' ? answer : null
      )
    }

    async function openModelParams() {
      await renderLoadedSettingsView()
      await fireEvent.click(screen.getByRole('tab', { name: 'Model Params' }))
    }

    const reasoningTriggers = () => screen.getAllByRole('button', { name: /^Razonamiento / })

    it('starts NER off and leaves the other flows to the model', async () => {
      reasoningSupport('levels')
      await openModelParams()

      await waitFor(() =>
        expect(reasoningTriggers().map((button) => button.textContent?.trim())).toEqual([
          'Por defecto del modelo',
          'Por defecto del modelo',
          'Apagado',
          'Por defecto del modelo',
          'Medio',
          'Por defecto del modelo',
        ])
      )
    })

    it('disables the control for a model that does not reason', async () => {
      reasoningSupport('none')
      await openModelParams()

      await waitFor(() => expect(reasoningTriggers()[0]).toBeDisabled())
      for (const trigger of reasoningTriggers()) {
        expect(trigger).toBeDisabled()
        expect(trigger).toHaveTextContent('No razona')
      }
      expect(screen.getAllByText('Este modelo no razona: no hay nada que ajustar.')).toHaveLength(6)
    })

    it('offers only off and on for a model without levels', async () => {
      reasoningSupport('toggle')
      await openModelParams()
      await waitFor(() =>
        expect(
          screen.getAllByText(/Este modelo solo prende o apaga el razonamiento/)
        ).not.toHaveLength(0)
      )

      await fireEvent.click(reasoningTriggers()[1]!)

      expect(screen.getAllByRole('menuitemradio').map((item) => item.textContent?.trim())).toEqual([
        'Por defecto del modelo',
        'Apagado',
        'Encendido',
      ])
    })

    it('says when the server could not tell, and keeps the control usable', async () => {
      reasoningSupport('unknown')
      await openModelParams()

      await waitFor(() =>
        expect(screen.getAllByText(/No pude verificar si este modelo razona/)).toHaveLength(6)
      )
      expect(reasoningTriggers()[0]).toBeEnabled()
    })

    it('starts the research chat at medium and saves its choice', async () => {
      reasoningSupport('levels')
      await renderLoadedSettingsView()
      await fireEvent.click(screen.getByRole('tab', { name: 'RAG Params' }))

      const trigger = await screen.findByRole('button', { name: /^Razonamiento / })
      expect(trigger).toHaveTextContent('Medio')
      await fireEvent.click(trigger)
      await fireEvent.click(screen.getByRole('menuitemradio', { name: 'Apagado' }))
      await fireEvent.click(screen.getByRole('button', { name: 'Guardar cambios' }))

      await waitFor(() => expect(settingsSetMock).toHaveBeenCalledWith('rag_reasoning', 'none'))
      // The chat talks to OpenRouter only, so the model is checked there.
      await waitFor(() =>
        expect(invokeMock).toHaveBeenCalledWith(
          'llm_model_reasoning_support',
          expect.objectContaining({ baseUrl: '' })
        )
      )
    })

    it('saves the level picked for each flow', async () => {
      reasoningSupport('levels')
      await openModelParams()
      await waitFor(() => expect(reasoningTriggers()).toHaveLength(6))

      await fireEvent.click(reasoningTriggers()[3]!)
      await fireEvent.click(screen.getByRole('menuitemradio', { name: 'Alto' }))
      await fireEvent.click(screen.getByRole('button', { name: 'Guardar cambios' }))

      await waitFor(() =>
        expect(settingsSetMock).toHaveBeenCalledWith('llm_triplets_reasoning', 'high')
      )
      expect(settingsSetMock).toHaveBeenCalledWith('llm_ner_reasoning', 'none')
      expect(settingsSetMock).toHaveBeenCalledWith('llm_ocr_correction_reasoning', 'model')
      expect(settingsSetMock).toHaveBeenCalledWith('llm_writing_agent_reasoning', 'medium')
    })

    it('asks OpenRouter about the writing agent model even with a custom server', async () => {
      reasoningSupport('levels')
      settingsGetMock.mockImplementation(async (key: string) =>
        key === 'openai_compatible_base_url' ? 'http://127.0.0.1:11434' : null
      )
      await openModelParams()

      await waitFor(() =>
        expect(invokeMock).toHaveBeenCalledWith('llm_model_reasoning_support', {
          model: 'anthropic/claude-sonnet-5.5',
          baseUrl: '',
        })
      )
    })
  })

  it('points the custom server at the per-task models it will receive', async () => {
    await renderLoadedSettingsView()

    expect(screen.getByText(/Dirección de tu servidor/)).toBeInTheDocument()
    await fireEvent.click(screen.getByRole('button', { name: 'Ver modelos por tarea' }))

    expect(screen.getByRole('tab', { name: 'Model Params' })).toHaveAttribute(
      'aria-selected',
      'true'
    )
  })

  it('shows the effective model and numeric defaults for every flow', async () => {
    settingsGetMock.mockImplementation(async (key: string) => {
      if (key === 'openrouter_api_key') return 'sk-or-v1-test-key'
      if (key === 'language') return 'es'
      if (key === 'llm_mode') return 'openrouter'
      return null
    })
    await renderLoadedSettingsView()

    await fireEvent.click(await screen.findByRole('tab', { name: 'Model Params' }))

    expect(
      screen.getAllByLabelText('model').map((input) => (input as HTMLInputElement).value)
    ).toEqual([
      'google/gemini-2.5-flash-lite',
      'openai/gpt-6-luna',
      'openai/gpt-6-luna',
      'openai/gpt-6-luna',
      'anthropic/claude-sonnet-5.5',
      '',
    ])
    expect(
      screen
        .getAllByLabelText('maxTokens (1-16000)')
        .map((input) => (input as HTMLInputElement).value)
    ).toEqual(['8192', '1024', '4096', '4096', '2048'])
    // The writing agent: its client's own range, and no sampling fields.
    expect((screen.getByLabelText('maxTokens (1024-131072)') as HTMLInputElement).value).toBe(
      '16384'
    )
    expect(screen.getAllByLabelText('temperature (0-2)')).toHaveLength(6)
    expect(
      screen.getAllByLabelText('topP (0-1)').map((input) => (input as HTMLInputElement).value)
    ).toEqual(['1', '1', '1', '1', '1'])
    expect(
      screen.getAllByLabelText('topK (0-1000)').map((input) => (input as HTMLInputElement).value)
    ).toEqual(['0', '0', '0', '0', '0'])
  })

  it('loads persisted per-flow models and token limits independently', async () => {
    settingsGetAllMock.mockResolvedValue([
      { key: 'llm_ocr_correction_model', value: 'vendor/ocr' },
      { key: 'llm_ocr_correction_max_tokens', value: '3000' },
      { key: 'llm_summary_model', value: 'vendor/summary' },
      { key: 'llm_summary_max_tokens', value: '700' },
      { key: 'openrouter_ner_model', value: 'vendor/ner' },
      { key: 'llm_ner_max_tokens', value: '4096' },
      { key: 'llm_triplets_model', value: 'vendor/triplets' },
      { key: 'llm_triplets_max_tokens', value: '1800' },
      { key: 'llm_schema_model', value: 'vendor/schema' },
      { key: 'llm_schema_max_tokens', value: '3050' },
      { key: 'llm_writing_agent_model', value: 'vendor/writer' },
      { key: 'llm_writing_agent_max_tokens', value: '2048' },
    ])
    await renderLoadedSettingsView()

    await fireEvent.click(await screen.findByRole('tab', { name: 'Model Params' }))

    expect(
      screen.getAllByLabelText('model').map((input) => (input as HTMLInputElement).value)
    ).toEqual([
      'vendor/ocr',
      'vendor/summary',
      'vendor/ner',
      'vendor/triplets',
      'vendor/writer',
      'vendor/schema',
    ])
    expect(
      screen
        .getAllByLabelText('maxTokens (1-16000)')
        .map((input) => (input as HTMLInputElement).value)
    ).toEqual(['3000', '700', '4096', '1800', '3050'])
    expect((screen.getByLabelText('maxTokens (1024-131072)') as HTMLInputElement).value).toBe(
      '2048'
    )
  })

  it('keeps the writing agent on its own model when a general model is set', async () => {
    // The default fixture stores a general model, which the other flows inherit.
    await renderLoadedSettingsView()

    await fireEvent.click(await screen.findByRole('tab', { name: 'Model Params' }))

    const models = screen
      .getAllByLabelText('model')
      .map((input) => (input as HTMLInputElement).value)
    expect(models.slice(1, 4)).toEqual([
      'anthropic/claude-3.7-sonnet',
      'anthropic/claude-3.7-sonnet',
      'anthropic/claude-3.7-sonnet',
    ])
    expect(models[4]).toBe('anthropic/claude-sonnet-5.5')
  })

  it('rejects a writing agent maxTokens below its client range', async () => {
    await renderLoadedSettingsView()
    await fireEvent.click(await screen.findByRole('tab', { name: 'Model Params' }))

    await fireEvent.input(screen.getByLabelText('maxTokens (1024-131072)'), {
      target: { value: '500' },
    })
    await fireEvent.click(screen.getByRole('button', { name: 'Guardar cambios' }))

    expect(
      await screen.findAllByText('Parámetro inválido en Agente de escritura: maxTokens')
    ).not.toHaveLength(0)
    expect(settingsSetMock).not.toHaveBeenCalledWith('llm_writing_agent_max_tokens', '500')
  })

  it('coerces number spellings the Rust parser cannot parse before validating', async () => {
    // A NumberField is a real `type="number"`: Svelte coerces what is typed
    // with unary plus before the draft sees it, so '12.0' arrives as 12,
    // '1e3' as 1000 and '0x1' as 1. The save-side regexes
    // (`validNumberText`, `validIntegerText`) are untouched and still reject
    // those spellings wherever they can still arrive (an out-of-range value
    // below, a legacy stored value falling back to the default on load);
    // only the field itself can no longer produce them.
    render(SettingsView)

    await screen.findByText(/sk-o\*\*\*\*\.\.\.\*\*\*\*-key/)
    await fireEvent.click(screen.getByRole('tab', { name: 'Model Params' }))

    const maxTokensInput = screen.getAllByLabelText('maxTokens (1-16000)')[0]
    const temperatureInput = screen.getAllByLabelText('temperature (0-2)')[0]

    await fireEvent.input(maxTokensInput!, { target: { value: '16001' } })
    await fireEvent.click(screen.getByRole('button', { name: 'Guardar cambios' }))

    expect(
      await screen.findAllByText('Parámetro inválido en Corrección OCR: maxTokens')
    ).not.toHaveLength(0)
    expect(settingsSetMock).not.toHaveBeenCalled()

    // Out of range stays a save-side rejection; these spellings land in range.
    await fireEvent.input(maxTokensInput!, { target: { value: '12.0' } })
    await fireEvent.input(temperatureInput!, { target: { value: '0x1' } })
    await fireEvent.click(screen.getByRole('button', { name: 'Guardar cambios' }))

    await waitFor(() =>
      expect(settingsSetMock).toHaveBeenCalledWith('llm_ocr_correction_max_tokens', '12')
    )
    expect(settingsSetMock).toHaveBeenCalledWith('llm_ocr_correction_temperature', '1')

    settingsSetMock.mockClear()
    await fireEvent.input(maxTokensInput!, { target: { value: '1e3' } })
    await fireEvent.click(screen.getByRole('button', { name: 'Guardar cambios' }))

    await waitFor(() =>
      expect(settingsSetMock).toHaveBeenCalledWith('llm_ocr_correction_max_tokens', '1000')
    )
  })

  it('normalizes model param text to plain numbers when saving', async () => {
    render(SettingsView)

    await screen.findByText(/sk-o\*\*\*\*\.\.\.\*\*\*\*-key/)
    await fireEvent.click(screen.getByRole('tab', { name: 'Model Params' }))

    const temperatureInput = screen.getAllByLabelText('temperature (0-2)')[0]
    const maxTokensInput = screen.getAllByLabelText('maxTokens (1-16000)')[0]
    await fireEvent.input(temperatureInput!, { target: { value: '.5' } })
    await fireEvent.input(maxTokensInput!, { target: { value: '007' } })

    await fireEvent.click(screen.getByRole('button', { name: 'Guardar cambios' }))

    await waitFor(() =>
      expect(settingsSetMock).toHaveBeenCalledWith('llm_ocr_correction_temperature', '0.5')
    )
    expect(settingsSetMock).toHaveBeenCalledWith('llm_ocr_correction_max_tokens', '7')
  })

  it('switches to the Model Params tab when validation fails from another tab', async () => {
    invokeMock.mockImplementation(async (cmd: string) => (cmd === 'logs_get' ? [] : undefined))
    render(SettingsView)

    await screen.findByText(/sk-o\*\*\*\*\.\.\.\*\*\*\*-key/)
    await fireEvent.click(screen.getByRole('tab', { name: 'Model Params' }))

    const maxTokensInput = screen.getAllByLabelText('maxTokens (1-16000)')[0]
    // '12.0' used to fail the save-side integer check; the stepper coerces it
    // to 12 before validation, so the tab-switch case needs an out-of-range
    // value to stay invalid.
    await fireEvent.input(maxTokensInput!, { target: { value: '16001' } })

    // El error debe ser visible aunque el guardado se dispare desde otra tab.
    await fireEvent.click(screen.getByRole('tab', { name: 'Logs' }))
    await fireEvent.click(screen.getByRole('button', { name: 'Guardar cambios' }))

    expect(
      await screen.findAllByText('Parámetro inválido en Corrección OCR: maxTokens')
    ).not.toHaveLength(0)
    expect(screen.getByRole('tab', { name: 'Model Params' })).toHaveAttribute(
      'aria-selected',
      'true'
    )
    expect(settingsSetMock).not.toHaveBeenCalled()
  })

  it('switches to the RAG params tab and shows defaults when no settings are stored', async () => {
    render(SettingsView)

    await screen.findByText(/sk-o\*\*\*\*\.\.\.\*\*\*\*-key/)
    await fireEvent.click(screen.getByRole('tab', { name: 'RAG Params' }))

    expect(screen.getByRole('heading', { name: 'RAG Params' })).toBeInTheDocument()
    expect(screen.getByLabelText('topK (1-20)')).toHaveValue(6)
    expect(screen.getByLabelText('minSimilarity (0-1, 0 = off)')).toHaveValue(0)
    expect(screen.getByLabelText('candidatesPerLeg (4-200)')).toHaveValue(24)
    expect(screen.getByLabelText('rrfK (1-500)')).toHaveValue(60)
    expect(screen.getByLabelText('snippetMaxChars (200-8000)')).toHaveValue(1600)
    expect(screen.getByLabelText('passageMaxChars (800-12000)')).toHaveValue(2400)
    expect(screen.getByLabelText('contextMaxChars (1000-350000)')).toHaveValue(10000)
    expect(screen.getByLabelText('historyTurns (0-20)')).toHaveValue(6)
    expect(screen.getByLabelText('historyTurnMaxChars (100-4000)')).toHaveValue(500)
    expect(screen.getByLabelText('temperature (0-2)')).toHaveValue(0.2)
    expect(screen.getByLabelText('maxTokens (64-16000)')).toHaveValue(4096)
    expect(
      screen.getByText('Temperatura: gradúa la creatividad del modelo (0-2)')
    ).toBeInTheDocument()
    expect(
      screen.getByText('Respuesta: limita tokens generados por el modelo (64-16000)')
    ).toBeInTheDocument()
  })

  it('inherits the general model in the RAG params tab when there is no RAG override', async () => {
    render(SettingsView)

    await screen.findByText(/sk-o\*\*\*\*\.\.\.\*\*\*\*-key/)
    await fireEvent.click(screen.getByRole('tab', { name: 'RAG Params' }))

    expect(screen.getByLabelText('model')).toHaveValue('anthropic/claude-3.7-sonnet')
  })

  it('shows the stored RAG model override instead of the general model', async () => {
    settingsGetAllMock.mockResolvedValue([{ key: 'rag_model', value: 'openai/gpt-rag' }])

    render(SettingsView)

    await screen.findByText(/sk-o\*\*\*\*\.\.\.\*\*\*\*-key/)
    await fireEvent.click(screen.getByRole('tab', { name: 'RAG Params' }))

    await waitFor(() => expect(screen.getByLabelText('model')).toHaveValue('openai/gpt-rag'))
  })

  it('saves the RAG model override so the chat picks it up', async () => {
    render(SettingsView)

    await screen.findByText(/sk-o\*\*\*\*\.\.\.\*\*\*\*-key/)
    await fireEvent.click(screen.getByRole('tab', { name: 'RAG Params' }))

    await chooseModel(screen.getByRole('combobox', { name: 'model' }), 'rag-model')
    await fireEvent.click(screen.getByRole('button', { name: 'Guardar cambios' }))

    await waitFor(() =>
      expect(settingsSetMock).toHaveBeenCalledWith('rag_model', 'vendor/rag-model')
    )
  })

  it('keeps inheritance alive by persisting an empty RAG model when it matches the general one', async () => {
    render(SettingsView)

    await screen.findByText(/sk-o\*\*\*\*\.\.\.\*\*\*\*-key/)
    await fireEvent.click(screen.getByRole('tab', { name: 'RAG Params' }))
    await fireEvent.click(screen.getByRole('button', { name: 'Guardar cambios' }))

    await waitFor(() => expect(settingsSetMock).toHaveBeenCalledWith('rag_model', ''))
  })

  it('keeps the previous RAG model when typed text matches nothing', async () => {
    render(SettingsView)

    await screen.findByText(/sk-o\*\*\*\*\.\.\.\*\*\*\*-key/)
    await fireEvent.click(screen.getByRole('tab', { name: 'RAG Params' }))

    // Free text never travels: with no catalog match the field keeps its value.
    const box = screen.getByRole('combobox', { name: 'model' }) as HTMLInputElement
    await waitFor(() => expect(box).toBeEnabled())
    await fireEvent.input(box, { target: { value: 'acme/fantasma-1' } })
    await fireEvent.keyDown(box, { key: 'Enter' })
    expect(box.value).toBe('anthropic/claude-3.7-sonnet')
    await fireEvent.blur(box)
    expect(box.value).toBe('anthropic/claude-3.7-sonnet')

    await fireEvent.click(screen.getByRole('button', { name: 'Guardar cambios' }))

    await waitFor(() => expect(settingsSetMock).toHaveBeenCalledWith('rag_model', ''))
    expect(settingsSetMock).not.toHaveBeenCalledWith('rag_model', 'acme/fantasma-1')
  })

  it('restores the RAG model back to the inherited general model', async () => {
    render(SettingsView)

    await screen.findByText(/sk-o\*\*\*\*\.\.\.\*\*\*\*-key/)
    await fireEvent.click(screen.getByRole('tab', { name: 'RAG Params' }))

    const box = screen.getByRole('combobox', { name: 'model' }) as HTMLInputElement
    await chooseModel(box, 'other-model')
    expect(box.value).toBe('vendor/other-model')

    await fireEvent.click(screen.getByRole('button', { name: 'Restaurar defaults' }))

    expect(screen.getByRole('combobox', { name: 'model' })).toHaveValue(
      'anthropic/claude-3.7-sonnet'
    )
  })

  it('shows the Ayuda tab with defaults inheriting the general model', async () => {
    render(SettingsView)

    await screen.findByText(/sk-o\*\*\*\*\.\.\.\*\*\*\*-key/)
    await fireEvent.click(screen.getByRole('tab', { name: 'Ayuda' }))

    expect(screen.getByRole('tab', { name: 'Ayuda' })).toHaveAttribute('aria-selected', 'true')
    expect(screen.getByRole('heading', { name: 'Ayuda' })).toBeInTheDocument()
    expect(screen.getByLabelText('Modelo')).toHaveValue('anthropic/claude-3.7-sonnet')
    expect(screen.getByLabelText('Modelo')).toHaveAttribute(
      'placeholder',
      'anthropic/claude-3.7-sonnet'
    )
    expect(screen.getByLabelText('Contexto del manual (caracteres)')).toHaveValue(24000)
    expect(screen.getByLabelText('Largo máximo de la respuesta (tokens)')).toHaveValue(1500)
    expect(screen.getByLabelText('Temperatura')).toHaveValue(0.2)
    expect(screen.getByLabelText('Turnos de historial')).toHaveValue(6)
    expect(screen.getByLabelText('Vueltas máximas del agente')).toHaveValue(8)
    expect(screen.getByRole('checkbox', { name: 'Respuestas locales' })).toBeChecked()
    expect(
      screen.getByText('Modelo de la ayuda: vacío usa el modelo general de Configuración')
    ).toBeInTheDocument()
    expect(
      screen.getByText(
        'Las preguntas que van al modelo se cobran en tu cuenta de OpenRouter. El diagnóstico y tus documentos solo viajan si los activás en cada pregunta.'
      )
    ).toBeInTheDocument()
  })

  it('loads stored help settings instead of the defaults', async () => {
    settingsGetAllMock.mockResolvedValue([
      { key: 'help_model', value: 'vendor/help-model' },
      { key: 'help_context_chars', value: '12000' },
      { key: 'help_max_tokens', value: '800' },
      { key: 'help_temperature', value: '0.7' },
      { key: 'help_history_turns', value: '2' },
      { key: 'help_local_answers', value: 'false' },
    ])
    render(SettingsView)

    await screen.findByText(/sk-o\*\*\*\*\.\.\.\*\*\*\*-key/)
    await fireEvent.click(screen.getByRole('tab', { name: 'Ayuda' }))

    await waitFor(() => expect(screen.getByLabelText('Modelo')).toHaveValue('vendor/help-model'))
    expect(screen.getByLabelText('Contexto del manual (caracteres)')).toHaveValue(12000)
    expect(screen.getByLabelText('Largo máximo de la respuesta (tokens)')).toHaveValue(800)
    expect(screen.getByLabelText('Temperatura')).toHaveValue(0.7)
    expect(screen.getByLabelText('Turnos de historial')).toHaveValue(2)
    expect(screen.getByRole('checkbox', { name: 'Respuestas locales' })).not.toBeChecked()
  })

  it('loads a stored agent rounds value instead of the default', async () => {
    settingsGetAllMock.mockResolvedValue([{ key: 'help_max_rounds', value: '3' }])
    render(SettingsView)

    await screen.findByText(/sk-o\*\*\*\*\.\.\.\*\*\*\*-key/)
    await fireEvent.click(screen.getByRole('tab', { name: 'Ayuda' }))

    await waitFor(() => expect(screen.getByLabelText('Vueltas máximas del agente')).toHaveValue(3))
  })

  it('saves help settings clamped to their ranges', async () => {
    render(SettingsView)

    await screen.findByText(/sk-o\*\*\*\*\.\.\.\*\*\*\*-key/)
    await fireEvent.click(screen.getByRole('tab', { name: 'Ayuda' }))

    await chooseModel(screen.getByRole('combobox', { name: 'Modelo' }), 'help-model')
    await fireEvent.input(screen.getByLabelText('Contexto del manual (caracteres)'), {
      target: { value: '999999' },
    })
    await fireEvent.input(screen.getByLabelText('Largo máximo de la respuesta (tokens)'), {
      target: { value: '1' },
    })
    await fireEvent.input(screen.getByLabelText('Temperatura'), {
      target: { value: '5' },
    })
    await fireEvent.input(screen.getByLabelText('Turnos de historial'), {
      target: { value: '99' },
    })
    await fireEvent.input(screen.getByLabelText('Vueltas máximas del agente'), {
      target: { value: '999' },
    })
    await fireEvent.click(screen.getByRole('checkbox', { name: 'Respuestas locales' }))
    await fireEvent.click(screen.getByRole('button', { name: 'Guardar cambios' }))

    await waitFor(() =>
      expect(settingsSetMock).toHaveBeenCalledWith('help_model', 'vendor/help-model')
    )
    expect(settingsSetMock).toHaveBeenCalledWith('help_context_chars', '60000')
    expect(settingsSetMock).toHaveBeenCalledWith('help_max_tokens', '200')
    expect(settingsSetMock).toHaveBeenCalledWith('help_temperature', '1')
    expect(settingsSetMock).toHaveBeenCalledWith('help_history_turns', '12')
    expect(settingsSetMock).toHaveBeenCalledWith('help_max_rounds', '20')
    expect(settingsSetMock).toHaveBeenCalledWith('help_local_answers', 'false')
  })

  it('keeps help model inheritance alive when it matches the general model', async () => {
    render(SettingsView)

    await screen.findByText(/sk-o\*\*\*\*\.\.\.\*\*\*\*-key/)
    await fireEvent.click(screen.getByRole('tab', { name: 'Ayuda' }))
    await fireEvent.click(screen.getByRole('button', { name: 'Guardar cambios' }))

    await waitFor(() => expect(settingsSetMock).toHaveBeenCalledWith('help_model', ''))
    expect(settingsSetMock).toHaveBeenCalledWith('help_local_answers', 'true')
  })

  it('saves the default when a numeric field is emptied', async () => {
    render(SettingsView)

    await screen.findByText(/sk-o\*\*\*\*\.\.\.\*\*\*\*-key/)
    await fireEvent.click(screen.getByRole('tab', { name: 'Ayuda' }))

    // Un número no puede guardar basura: el navegador la sanea a vacío, y
    // el vacío vuelve al default.
    await fireEvent.input(screen.getByLabelText('Contexto del manual (caracteres)'), {
      target: { value: '' },
    })
    await fireEvent.click(screen.getByRole('button', { name: 'Guardar cambios' }))

    await waitFor(() => expect(settingsSetMock).toHaveBeenCalledWith('help_context_chars', '24000'))
  })

  it('restores help defaults back to the inherited general model', async () => {
    render(SettingsView)

    await screen.findByText(/sk-o\*\*\*\*\.\.\.\*\*\*\*-key/)
    await fireEvent.click(screen.getByRole('tab', { name: 'Ayuda' }))

    const helpBox = screen.getByRole('combobox', { name: 'Modelo' }) as HTMLInputElement
    await chooseModel(helpBox, 'other-model')
    expect(helpBox.value).toBe('vendor/other-model')

    await fireEvent.click(screen.getByRole('button', { name: 'Restaurar defaults' }))

    expect(screen.getByRole('combobox', { name: 'Modelo' })).toHaveValue(
      'anthropic/claude-3.7-sonnet'
    )
    expect(screen.getByLabelText('Contexto del manual (caracteres)')).toHaveValue(24000)
    expect(screen.getByLabelText('Vueltas máximas del agente')).toHaveValue(8)
    expect(screen.getByRole('checkbox', { name: 'Respuestas locales' })).toBeChecked()
  })

  it.runIf(LOCAL_ML)(
    'hides the reranker model field on Pro (reranking is always local there)',
    async () => {
      render(SettingsView)

      await screen.findByText(/sk-o\*\*\*\*\.\.\.\*\*\*\*-key/)
      await fireEvent.click(screen.getByRole('tab', { name: 'RAG Params' }))

      expect(screen.queryByLabelText('rerankerModel')).not.toBeInTheDocument()
    }
  )

  it.runIf(!LOCAL_ML)(
    'shows the reranker model default in the RAG params tab on Lite',
    async () => {
      render(SettingsView)

      await screen.findByText(/sk-o\*\*\*\*\.\.\.\*\*\*\*-key/)
      await fireEvent.click(screen.getByRole('tab', { name: 'RAG Params' }))

      expect(screen.getByLabelText('rerankerModel')).toHaveValue('cohere/rerank-4-fast')
    }
  )

  it.runIf(!LOCAL_ML)('shows the stored reranker model override', async () => {
    settingsGetAllMock.mockResolvedValue([
      { key: 'rag_reranker_model', value: 'cohere/rerank-3.5' },
    ])

    render(SettingsView)

    await screen.findByText(/sk-o\*\*\*\*\.\.\.\*\*\*\*-key/)
    await fireEvent.click(screen.getByRole('tab', { name: 'RAG Params' }))

    await waitFor(() =>
      expect(screen.getByLabelText('rerankerModel')).toHaveValue('cohere/rerank-3.5')
    )
  })

  it.runIf(!LOCAL_ML)('saves the reranker model override', async () => {
    render(SettingsView)

    await screen.findByText(/sk-o\*\*\*\*\.\.\.\*\*\*\*-key/)
    await fireEvent.click(screen.getByRole('tab', { name: 'RAG Params' }))

    await fireEvent.input(screen.getByLabelText('rerankerModel'), {
      target: { value: '  cohere/rerank-3.5  ' },
    })
    await fireEvent.click(screen.getByRole('button', { name: 'Guardar cambios' }))

    await waitFor(() =>
      expect(settingsSetMock).toHaveBeenCalledWith('rag_reranker_model', 'cohere/rerank-3.5')
    )
  })

  it.runIf(!LOCAL_ML)('blocks saving an empty reranker model', async () => {
    render(SettingsView)

    await screen.findByText(/sk-o\*\*\*\*\.\.\.\*\*\*\*-key/)
    await fireEvent.click(screen.getByRole('tab', { name: 'RAG Params' }))

    await fireEvent.input(screen.getByLabelText('rerankerModel'), { target: { value: '   ' } })
    await fireEvent.click(screen.getByRole('button', { name: 'Guardar cambios' }))

    expect(await screen.findAllByText('Parámetro RAG inválido: rerankerModel')).not.toHaveLength(0)
    expect(settingsSetMock).not.toHaveBeenCalled()
  })

  it.runIf(!LOCAL_ML)('restores the reranker model back to its default', async () => {
    render(SettingsView)

    await screen.findByText(/sk-o\*\*\*\*\.\.\.\*\*\*\*-key/)
    await fireEvent.click(screen.getByRole('tab', { name: 'RAG Params' }))

    await fireEvent.input(screen.getByLabelText('rerankerModel'), {
      target: { value: 'cohere/rerank-3.5' },
    })
    await fireEvent.click(screen.getByRole('button', { name: 'Restaurar defaults' }))

    expect(screen.getByLabelText('rerankerModel')).toHaveValue('cohere/rerank-4-fast')
  })

  it('shows stored RAG params overrides instead of defaults', async () => {
    settingsGetAllMock.mockResolvedValue([
      { key: 'rag_top_k', value: '12' },
      { key: 'rag_temperature', value: '0.7' },
    ])

    render(SettingsView)

    await screen.findByText(/sk-o\*\*\*\*\.\.\.\*\*\*\*-key/)
    await fireEvent.click(screen.getByRole('tab', { name: 'RAG Params' }))

    await waitFor(() => expect(screen.getByLabelText('topK (1-20)')).toHaveValue(12))
    expect(screen.getByLabelText('temperature (0-2)')).toHaveValue(0.7)
    expect(screen.getByLabelText('rrfK (1-500)')).toHaveValue(60)
  })

  it('edits and saves RAG params, persisting defaults for untouched fields', async () => {
    render(SettingsView)

    await screen.findByText(/sk-o\*\*\*\*\.\.\.\*\*\*\*-key/)
    await fireEvent.click(screen.getByRole('tab', { name: 'RAG Params' }))

    await fireEvent.input(screen.getByLabelText('topK (1-20)'), { target: { value: '9' } })
    await fireEvent.input(screen.getByLabelText('contextMaxChars (1000-350000)'), {
      target: { value: '20000' },
    })

    await fireEvent.click(screen.getByRole('button', { name: 'Guardar cambios' }))

    await waitFor(() => expect(settingsSetMock).toHaveBeenCalledWith('rag_top_k', '9'))
    expect(settingsSetMock).toHaveBeenCalledWith('rag_context_max_chars', '20000')
    expect(settingsSetMock).toHaveBeenCalledWith('rag_min_similarity', '0')
    expect(settingsSetMock).toHaveBeenCalledWith('rag_candidates_per_leg', '24')
    expect(settingsSetMock).toHaveBeenCalledWith('rag_rrf_k', '60')
    expect(settingsSetMock).toHaveBeenCalledWith('rag_snippet_max_chars', '1600')
    expect(settingsSetMock).toHaveBeenCalledWith('rag_passage_max_chars', '2400')
    expect(settingsSetMock).toHaveBeenCalledWith('rag_history_turns', '6')
    expect(settingsSetMock).toHaveBeenCalledWith('rag_history_turn_max_chars', '500')
    expect(settingsSetMock).toHaveBeenCalledWith('rag_temperature', '0.2')
    expect(settingsSetMock).toHaveBeenCalledWith('rag_max_tokens', '4096')
  })

  it('blocks saving out-of-range RAG params and shows the validation error', async () => {
    render(SettingsView)

    await screen.findByText(/sk-o\*\*\*\*\.\.\.\*\*\*\*-key/)
    await fireEvent.click(screen.getByRole('tab', { name: 'RAG Params' }))

    await fireEvent.input(screen.getByLabelText('maxTokens (64-16000)'), {
      target: { value: '16001' },
    })
    await fireEvent.click(screen.getByRole('button', { name: 'Guardar cambios' }))

    expect(await screen.findAllByText('Parámetro RAG inválido: maxTokens')).not.toHaveLength(0)
    expect(settingsSetMock).not.toHaveBeenCalled()
  })

  it('blocks saving when snippetMaxChars exceeds contextMaxChars', async () => {
    render(SettingsView)

    await screen.findByText(/sk-o\*\*\*\*\.\.\.\*\*\*\*-key/)
    await fireEvent.click(screen.getByRole('tab', { name: 'RAG Params' }))

    await fireEvent.input(screen.getByLabelText('snippetMaxChars (200-8000)'), {
      target: { value: '5000' },
    })
    await fireEvent.input(screen.getByLabelText('contextMaxChars (1000-350000)'), {
      target: { value: '2000' },
    })
    await fireEvent.click(screen.getByRole('button', { name: 'Guardar cambios' }))

    expect(
      await screen.findAllByText('snippetMaxChars no puede superar contextMaxChars.')
    ).not.toHaveLength(0)
    expect(settingsSetMock).not.toHaveBeenCalled()
  })

  it('normalizes RAG numeric text to its canonical form on save', async () => {
    render(SettingsView)

    await screen.findByText(/sk-o\*\*\*\*\.\.\.\*\*\*\*-key/)
    await fireEvent.click(screen.getByRole('tab', { name: 'RAG Params' }))

    await fireEvent.input(screen.getByLabelText('temperature (0-2)'), {
      target: { value: '0.20' },
    })
    await fireEvent.click(screen.getByRole('button', { name: 'Guardar cambios' }))

    await waitFor(() => expect(settingsSetMock).toHaveBeenCalledWith('rag_temperature', '0.2'))
  })

  it('restores RAG params defaults from the tab button', async () => {
    render(SettingsView)

    await screen.findByText(/sk-o\*\*\*\*\.\.\.\*\*\*\*-key/)
    await fireEvent.click(screen.getByRole('tab', { name: 'RAG Params' }))

    await fireEvent.input(screen.getByLabelText('topK (1-20)'), { target: { value: '15' } })
    expect(screen.getByLabelText('topK (1-20)')).toHaveValue(15)

    await fireEvent.click(screen.getByRole('button', { name: 'Restaurar defaults' }))

    expect(screen.getByLabelText('topK (1-20)')).toHaveValue(6)
  })

  describe('numeric steppers', () => {
    function stepper(field: HTMLElement) {
      const buttons = within(field.closest('.number-field') as HTMLElement)
      return {
        field: field as HTMLInputElement,
        decrease: buttons.getByRole('button', { name: 'Disminuir' }),
        increase: buttons.getByRole('button', { name: 'Aumentar' }),
      }
    }

    it('steps the OCR correction card within its bounds and saves canonical strings', async () => {
      render(SettingsView)

      await screen.findByText(/sk-o\*\*\*\*\.\.\.\*\*\*\*-key/)
      await fireEvent.click(screen.getByRole('tab', { name: 'Model Params' }))

      // First card, first flow: temperature 0–2 step 0.1.
      const temperature = stepper(
        screen.getAllByRole('spinbutton', { name: 'temperature (0-2)' })[0]!
      )
      expect(temperature.field).toHaveAttribute('min', '0')
      expect(temperature.field).toHaveAttribute('max', '2')
      expect(temperature.field).toHaveAttribute('step', '0.1')
      expect(temperature.field).toHaveValue(0.3)

      await fireEvent.click(temperature.increase)
      expect(temperature.field).toHaveValue(0.4)
      await fireEvent.click(temperature.decrease)
      await fireEvent.click(temperature.decrease)
      expect(temperature.field).toHaveValue(0.2)

      // The buttons stop at the limits without changing the value.
      await fireEvent.input(temperature.field, { target: { value: '2' } })
      expect(temperature.increase).toHaveAttribute('aria-disabled', 'true')
      await fireEvent.click(temperature.increase)
      expect(temperature.field).toHaveValue(2)
      await fireEvent.input(temperature.field, { target: { value: '0' } })
      expect(temperature.decrease).toHaveAttribute('aria-disabled', 'true')
      await fireEvent.click(temperature.decrease)
      expect(temperature.field).toHaveValue(0)

      // Typed off-step values stay accepted when in range; the leading zero
      // of a typed integer is canonicalized on save, as before.
      await fireEvent.input(temperature.field, { target: { value: '0.15' } })
      expect(temperature.field.value).toBe('0.15')
      const maxTokens = stepper(
        screen.getAllByRole('spinbutton', { name: 'maxTokens (1-16000)' })[0]!
      )
      expect(maxTokens.field).toHaveAttribute('step', '100')
      await fireEvent.input(maxTokens.field, { target: { value: '0800' } })

      await fireEvent.click(screen.getByRole('button', { name: 'Guardar cambios' }))

      await waitFor(() =>
        expect(settingsSetMock).toHaveBeenCalledWith('llm_ocr_correction_temperature', '0.15')
      )
      expect(settingsSetMock).toHaveBeenCalledWith('llm_ocr_correction_max_tokens', '800')
    })

    it('steps a RAG field within its bounds and saves the canonical string', async () => {
      render(SettingsView)

      await screen.findByText(/sk-o\*\*\*\*\.\.\.\*\*\*\*-key/)
      await fireEvent.click(screen.getByRole('tab', { name: 'RAG Params' }))

      const topK = stepper(screen.getByRole('spinbutton', { name: 'topK (1-20)' }))
      expect(topK.field).toHaveAttribute('min', '1')
      expect(topK.field).toHaveAttribute('max', '20')
      expect(topK.field).toHaveAttribute('step', '1')
      expect(topK.field).toHaveValue(6)

      await fireEvent.click(topK.increase)
      expect(topK.field).toHaveValue(7)
      await fireEvent.click(topK.decrease)
      expect(topK.field).toHaveValue(6)

      await fireEvent.input(topK.field, { target: { value: '20' } })
      expect(topK.increase).toHaveAttribute('aria-disabled', 'true')
      await fireEvent.click(topK.increase)
      expect(topK.field).toHaveValue(20)
      await fireEvent.input(topK.field, { target: { value: '1' } })
      expect(topK.decrease).toHaveAttribute('aria-disabled', 'true')
      await fireEvent.click(topK.decrease)
      expect(topK.field).toHaveValue(1)

      await fireEvent.input(topK.field, { target: { value: '9' } })
      expect(topK.field).toHaveValue(9)
      await fireEvent.click(screen.getByRole('button', { name: 'Guardar cambios' }))

      await waitFor(() => expect(settingsSetMock).toHaveBeenCalledWith('rag_top_k', '9'))
      expect(settingsSetMock).toHaveBeenCalledWith('rag_temperature', '0.2')
    })
  })

  it('blocks saving OCR and Summary prompts without the text placeholder', async () => {
    await renderLoadedSettingsView()

    await fireEvent.click(await screen.findByRole('tab', { name: 'Prompts' }))
    await fireEvent.input(screen.getByLabelText('OCR correction prompt'), {
      target: { value: 'Custom OCR without placeholder' },
    })

    await fireEvent.click(screen.getByRole('button', { name: 'Guardar cambios' }))

    expect(
      await screen.findByText('OCR correction prompt: Debe incluir el placeholder {text}.')
    ).toBeInTheDocument()
    expect(settingsSetMock).not.toHaveBeenCalled()

    await fireEvent.input(screen.getByLabelText('OCR correction prompt'), {
      target: { value: 'Custom OCR {text}' },
    })
    await fireEvent.input(screen.getByLabelText('Summary prompt'), {
      target: { value: 'Summarize this document' },
    })

    await fireEvent.click(screen.getByRole('button', { name: 'Guardar cambios' }))

    expect(
      await screen.findByText('Summary prompt: Debe incluir el placeholder {text}.')
    ).toBeInTheDocument()
    expect(settingsSetMock).not.toHaveBeenCalled()
  })

  it('blocks saving NER prompts missing required labels', async () => {
    await renderLoadedSettingsView()

    await fireEvent.click(await screen.findByRole('tab', { name: 'Prompts' }))
    await fireEvent.input(screen.getByLabelText('NER prompt'), {
      target: { value: 'Extract PER, LOC, ORG and DATE from {text}' },
    })

    await fireEvent.click(screen.getByRole('button', { name: 'Guardar cambios' }))

    expect(
      await screen.findByText('NER prompt: NER debe conservar estas etiquetas: MISC.')
    ).toBeInTheDocument()
    expect(settingsSetMock).not.toHaveBeenCalled()
  })

  it('blocks saving Triplets prompts missing required JSON keys', async () => {
    await renderLoadedSettingsView()

    await fireEvent.click(await screen.findByRole('tab', { name: 'Prompts' }))
    await fireEvent.input(screen.getByLabelText('Triplets prompt'), {
      target: { value: 'Return subject and predicate for {text}' },
    })

    await fireEvent.click(screen.getByRole('button', { name: 'Guardar cambios' }))

    expect(
      await screen.findByText('Triplets prompt: Triplets debe conservar estas claves: object.')
    ).toBeInTheDocument()
    expect(settingsSetMock).not.toHaveBeenCalled()
  })

  it('validates prompt edits without saving settings', async () => {
    await renderLoadedSettingsView()

    await fireEvent.click(await screen.findByRole('tab', { name: 'Prompts' }))
    const ocrPrompt = screen.getByLabelText('OCR correction prompt')
    const ocrPromptCard = ocrPrompt.closest('.settings__prompt-card')
    expect(ocrPromptCard).not.toBeNull()

    await fireEvent.input(ocrPrompt, { target: { value: 'Missing placeholder' } })
    await fireEvent.click(
      within(ocrPromptCard as HTMLElement).getByRole('button', { name: 'Validar cambios' })
    )

    expect(
      await within(ocrPromptCard as HTMLElement).findByText('Debe incluir el placeholder {text}.')
    ).toBeInTheDocument()
    expect(settingsSetMock).not.toHaveBeenCalled()

    await fireEvent.input(ocrPrompt, { target: { value: 'Correct {text}' } })
    await fireEvent.click(
      within(ocrPromptCard as HTMLElement).getByRole('button', { name: 'Validar cambios' })
    )

    expect(
      await within(ocrPromptCard as HTMLElement).findByText('Prompt válido.')
    ).toBeInTheDocument()
    expect(settingsSetMock).not.toHaveBeenCalled()
  })

  it('restores and saves the default prompt for an edited flow', async () => {
    await renderLoadedSettingsView()

    await fireEvent.click(await screen.findByRole('tab', { name: 'Prompts' }))
    const ocrPrompt = screen.getByLabelText('OCR correction prompt')
    const ocrPromptCard = ocrPrompt.closest('.settings__prompt-card')
    expect(ocrPromptCard).not.toBeNull()

    await fireEvent.input(ocrPrompt, { target: { value: 'Custom OCR {text}' } })
    await fireEvent.click(
      within(ocrPromptCard as HTMLElement).getByRole('button', {
        name: 'Restaurar default',
      })
    )

    expect(ocrPrompt).toHaveValue(DEFAULT_PROMPTS.ocrCorrectionPrompt)

    await fireEvent.click(screen.getByRole('button', { name: 'Guardar cambios' }))
    expect(settingsSetMock).toHaveBeenCalledWith(
      'prompt_ocr_correction',
      DEFAULT_PROMPTS.ocrCorrectionPrompt
    )
  })

  it('renders the writing-agent section with 15 prompts, modificado, edit, reset and save', async () => {
    await renderLoadedSettingsView()

    await fireEvent.click(await screen.findByRole('tab', { name: 'Prompts' }))
    const section = await screen.findByTestId('prompts-writing-agent')
    expect(section).toBeInTheDocument()
    // Rules + 14 actions.
    const boxes = within(section as HTMLElement).getAllByRole('textbox')
    expect(boxes).toHaveLength(15)
    expect(screen.getByLabelText('Reglas del agente')).toHaveValue(DEFAULT_WRITING_AGENT_RULES)
    // Fixed output format is shown read-only.
    expect(screen.getByTestId('writing-agent-output-format')).toBeInTheDocument()
    // No modificado before any edit.
    expect(screen.queryByTestId('modified-writingAgent-shorten')).toBeNull()

    const shortenKey = WRITING_AGENT_ACTION_KEYS.shorten
    const shortenBox = screen.getByDisplayValue(DEFAULT_WRITING_AGENT_INSTRUCTIONS.shorten)
    await fireEvent.input(shortenBox, { target: { value: 'Acorta a la mitad.' } })
    expect(screen.getByTestId('modified-writingAgent-shorten')).toBeInTheDocument()

    await fireEvent.click(screen.getByRole('button', { name: 'Guardar cambios' }))
    expect(settingsSetMock).toHaveBeenCalledWith(shortenKey, 'Acorta a la mitad.')
    expect(settingsSetMock).toHaveBeenCalledWith(
      'prompt_writing_agent_rules',
      DEFAULT_WRITING_AGENT_RULES
    )

    // Reset restores the default locally.
    const card = shortenBox.closest('.settings__prompt-card')
    await fireEvent.click(
      within(card as HTMLElement).getByRole('button', { name: 'Restaurar default' })
    )
    expect(shortenBox).toHaveValue(DEFAULT_WRITING_AGENT_INSTRUCTIONS.shorten)
  })

  it('renders existing and writing-agent prompts through the shared PromptCard', async () => {
    // One card component for Resumen/NER/etc. and the 15 agent prompts.
    expect(settingsViewSource).toContain('PromptCard')
    await renderLoadedSettingsView()

    await fireEvent.click(await screen.findByRole('tab', { name: 'Prompts' }))
    const ocrPrompt = screen.getByLabelText('OCR correction prompt')
    expect(ocrPrompt.closest('.settings__prompt-card')).not.toBeNull()
    const section = await screen.findByTestId('prompts-writing-agent')
    expect(section).toHaveAttribute('id', 'prompts-writing-agent')
    for (const box of within(section as HTMLElement).getAllByRole('textbox')) {
      expect(box.closest('.settings__prompt-card')).not.toBeNull()
    }
    const note = screen.getByTestId('writing-agent-output-format')
    expect(section.contains(note)).toBe(true)
    expect(note).toHaveClass('surface-message')
  })

  it('opens provider API key links in the Navegador', async () => {
    render(SettingsView)

    for (const [name, url] of [
      [/OpenRouter/, 'https://openrouter.ai/settings/keys'],
      [/AssemblyAI/, 'https://www.assemblyai.com/app/account'],
      [/Z\.ai/, 'https://z.ai/manage-apikey/apikey-list'],
    ] as const) {
      await fireEvent.click(await screen.findByRole('link', { name }))
      expect(get(webPeek)).toEqual({ url })
      webPeek.set(null)
    }
  })

  it('shows refined success feedback for connection checks and saves', async () => {
    testOpenrouterConnectionMock.mockResolvedValue([
      { id: 'google/gemma-3-4b-it', name: 'Gemma 3 4B', context_length: 8192 },
      { id: 'anthropic/claude-3.7-sonnet', name: 'Claude 3.7 Sonnet', context_length: 200000 },
    ])

    render(SettingsView)

    const testButtons = await screen.findAllByRole('button', { name: 'Probar conexión' })
    // OpenRouter, the custom server, AssemblyAI, GLM OCR.
    expect(testButtons).toHaveLength(4)

    const openrouterTestButton = testButtons[0]
    const customTestButton = testButtons[1]
    const assemblyaiTestButton = testButtons[2]
    const glmOcrTestButton = testButtons[3]
    expect(openrouterTestButton).toBeDefined()
    expect(customTestButton).toBeDefined()
    expect(assemblyaiTestButton).toBeDefined()
    expect(glmOcrTestButton).toBeDefined()

    await waitFor(() => expect(openrouterTestButton!).toBeEnabled())
    await fireEvent.click(openrouterTestButton!)

    expect(await screen.findByText('Conexión lista · 2 modelos disponibles.')).toBeInTheDocument()
    expect(testOpenrouterConnectionMock).toHaveBeenCalledWith('sk-or-v1-test-key')
    // The custom server probes its own catalog: point it at a URL first.
    await fireEvent.input(screen.getByRole('textbox', { name: /Servidor OpenAI-compatible/ }), {
      target: { value: 'http://127.0.0.1:11434' },
    })
    await fireEvent.click(customTestButton!)
    expect(await screen.findByText('Conexión lista · 9 modelos disponibles.')).toBeInTheDocument()
    // The general field is one picker: focusing it offers the S6 suggestions
    // first, then the rest of the catalog.
    const general = screen.getByRole('combobox', { name: 'Modelo generativo' })
    await fireEvent.focus(general)
    const listbox = await screen.findByRole('listbox')
    expect(listbox).toBeInTheDocument()
    // Both providers list it; the accessible name carries the badge.
    expect(
      screen.getByRole('option', { name: /openai\/gpt-6-luna.*OpenRouter/ })
    ).toBeInTheDocument()

    await fireEvent.click(assemblyaiTestButton!)

    expect(
      await screen.findByText('Conexión lista · AssemblyAI validó tu cuenta.')
    ).toBeInTheDocument()
    expect(testAssemblyaiConnectionMock).toHaveBeenCalledWith('aai-orig-test-1234')
    expect(screen.getByText(/aai-o\*\*\*\*\.\.\.\*\*\*\*1234/)).toBeInTheDocument()

    await fireEvent.click(screen.getByRole('button', { name: 'Guardar cambios' }))

    expect(
      await screen.findByText(
        'Configuración guardada. Ya podés usar esta preferencia en toda la app.'
      )
    ).toBeInTheDocument()
    expect(settingsSetMock).toHaveBeenCalledWith('openrouter_embedding_model', 'baai/bge-m3')
    expect(settingsSetMock).toHaveBeenCalledWith('assemblyai_role_speaker_identification', 'true')
    if (LOCAL_ML) {
      // Pro persists the user-selected modes, not hardcoded cloud ones.
      expect(settingsSetMock).toHaveBeenCalledWith('embedding_provider', 'api')
      expect(settingsSetMock).toHaveBeenCalledWith('llm_mode', 'openrouter')
      expect(settingsSetMock).toHaveBeenCalledWith('stt_mode', 'assemblyai')
      expect(settingsSetMock).toHaveBeenCalledWith('ocrh_mode', 'glm_ocr')
      expect(settingsSetMock).toHaveBeenCalledWith('local_embedding_model_dir', '')
    }
  })

  it.runIf(!LOCAL_ML)(
    "leaves Pro's local engine choices in the shared archive when Lite saves",
    async () => {
      const proChoices: Record<string, string> = {
        embedding_provider: 'local',
        local_embedding_model_dir: 'D:/models/bge-m3',
        llm_mode: 'local',
        stt_mode: 'local',
        stt_local_engine: 'whisper',
        stt_local_diarize: 'true',
        ocrh_mode: 'local',
        ocrh_local_engine: 'paddle_vl',
        ocrl_engine: 'v5_latin',
        ocr_layout_threshold: '0.3',
        local_model_source_url: 'https://example.test/model.gguf',
        local_model_filename: 'model.gguf',
      }
      settingsGetMock.mockImplementation(async (key: string) => {
        if (key in proChoices) return proChoices[key]
        if (key === 'openrouter_api_key') return 'sk-or-v1-test-key'
        if (key === 'language') return 'es'
        return null
      })
      settingsGetAllMock.mockResolvedValue(
        Object.entries(proChoices).map(([key, value]) => ({ key, value }))
      )
      render(SettingsView)
      await screen.findByText(/sk-o\*\*\*\*\.\.\.\*\*\*\*-key/)
      await fireEvent.click(screen.getByRole('tab', { name: 'RAG Params' }))
      await fireEvent.input(screen.getByLabelText('rerankerModel'), {
        target: { value: 'cohere/rerank-3.5' },
      })

      await fireEvent.click(screen.getByRole('button', { name: 'Guardar cambios' }))

      await waitFor(() =>
        expect(settingsSetMock).toHaveBeenCalledWith('rag_reranker_model', 'cohere/rerank-3.5')
      )
      const written = settingsSetMock.mock.calls.map(([key]) => key)
      for (const key of Object.keys(proChoices)) {
        expect(written, key).not.toContain(key)
      }
    }
  )

  it('opts into live dictation only after explaining audio transmission and billing', async () => {
    await renderLoadedSettingsView()
    const toggle = screen.getByRole('checkbox', { name: /Dictado en vivo/ })
    expect(toggle).not.toBeChecked()
    expect(toggle).toHaveAccessibleName(/AssemblyAI mientras hablás.*tiempo de conexión/)
    expect(toggle).toHaveAccessibleName(/Solo para dictar con el micrófono.*audios importados/)
    await fireEvent.click(toggle)
    await fireEvent.click(screen.getByRole('button', { name: 'Guardar cambios' }))
    expect(settingsSetMock).toHaveBeenCalledWith('stt_live_dictation', 'true')
    expect(settingsSetMock).toHaveBeenCalledWith('assemblyai_role_speaker_identification', 'true')
  })

  it('loads live dictation and lets users return to transcription on stop', async () => {
    const defaultGet = settingsGetMock.getMockImplementation()!
    settingsGetMock.mockImplementation(async (key: string) => {
      if (key === 'stt_live_dictation') return 'true'
      if (key === 'assemblyai_api_key') return 'secret_ref:assemblyai_api_key'
      return defaultGet(key)
    })
    await renderLoadedSettingsView()
    const toggle = screen.getByRole('checkbox', { name: /Dictado en vivo/ })
    expect(toggle).toBeChecked()
    await fireEvent.click(toggle)
    await fireEvent.click(screen.getByRole('button', { name: 'Guardar cambios' }))
    expect(settingsSetMock).toHaveBeenCalledWith('stt_live_dictation', 'false')
    expect(settingsSetMock).not.toHaveBeenCalledWith('assemblyai_api_key', expect.anything())
  })

  it('never uses saved local consent for cloud dictation', async () => {
    const defaultGet = settingsGetMock.getMockImplementation()!
    settingsGetMock.mockImplementation(async (key: string) => {
      if (key === 'stt_mode') return 'local'
      if (key === 'stt_live_dictation_local') return 'true'
      return defaultGet(key)
    })
    await renderLoadedSettingsView()
    if (LOCAL_ML) {
      await openTab('Motores')
      expect(screen.getByRole('checkbox', { name: /Dictado en vivo/ })).toBeChecked()
      await fireEvent.click(screen.getByRole('radio', { name: 'AssemblyAI' }))
      await openTab('APIs remotas')
    }
    expect(screen.getByRole('checkbox', { name: /Dictado en vivo/ })).not.toBeChecked()
    await fireEvent.click(screen.getByRole('button', { name: 'Guardar cambios' }))
    expect(settingsSetMock).toHaveBeenCalledWith('stt_live_dictation', 'false')
    expect(settingsSetMock).not.toHaveBeenCalledWith('stt_live_dictation_local', expect.anything())
  })

  it.runIf(LOCAL_ML)(
    'shares local microphone consent across Parakeet and Whisper only',
    async () => {
      await renderLoadedSettingsView()
      await openTab('Motores')
      const modes = within(screen.getByRole('radiogroup', { name: 'Modo STT' }))
      await fireEvent.click(modes.getByRole('radio', { name: 'Local' }))
      expect(screen.getByRole('radio', { name: /Parakeet/ })).toBeChecked()
      const toggle = screen.getByRole('checkbox', { name: /Dictado en vivo/ })
      expect(toggle).not.toBeChecked()
      expect(toggle).toHaveAccessibleName(/Solo para dictar con el micrófono.*audios importados/)
      expect(toggle).toHaveAccessibleName(/parciales.*sin enviar.*nube.*depende de tu equipo/)
      await fireEvent.click(toggle)
      await fireEvent.click(screen.getByRole('radio', { name: 'Whisper' }))
      expect(screen.getByRole('checkbox', { name: /Dictado en vivo/ })).toBeChecked()
      await fireEvent.click(modes.getByRole('radio', { name: 'Automático' }))
      expect(screen.queryByRole('checkbox', { name: /Dictado en vivo/ })).not.toBeInTheDocument()
      await fireEvent.click(modes.getByRole('radio', { name: 'Local' }))
      expect(screen.getByRole('checkbox', { name: /Dictado en vivo/ })).toBeChecked()
      await fireEvent.click(screen.getByRole('button', { name: 'Guardar cambios' }))
      expect(settingsSetMock).toHaveBeenCalledWith('stt_live_dictation_local', 'true')
      expect(settingsSetMock).not.toHaveBeenCalledWith('stt_live_dictation', expect.anything())
    }
  )

  it.each(['local', 'auto'])('respects a shared Pro STT mode of %s', async (mode) => {
    const defaultGet = settingsGetMock.getMockImplementation()!
    settingsGetMock.mockImplementation(async (key: string) => {
      if (key === 'stt_mode') return mode
      if (key === 'stt_live_dictation') return 'true'
      return defaultGet(key)
    })
    await renderLoadedSettingsView()
    const toggle = screen.queryByRole('checkbox', { name: /Dictado en vivo/ })
    if (LOCAL_ML) {
      expect(toggle).not.toBeInTheDocument()
      await openTab('Motores')
      const local = screen.queryByRole('checkbox', { name: /Dictado en vivo/ })
      if (mode === 'auto') expect(local).not.toBeInTheDocument()
      else expect(local).not.toBeChecked()
    } else expect(toggle).toBeChecked()
    await fireEvent.click(screen.getByRole('button', { name: 'Guardar cambios' }))
    if (!LOCAL_ML || mode === 'auto') {
      expect(settingsSetMock).not.toHaveBeenCalledWith(
        'stt_live_dictation_local',
        expect.anything()
      )
    }
    if (LOCAL_ML) {
      expect(settingsSetMock).not.toHaveBeenCalledWith('stt_live_dictation', expect.anything())
    } else {
      expect(settingsSetMock).not.toHaveBeenCalledWith('stt_mode', expect.anything())
    }
  })

  it('loads collection audio AssemblyAI speaker labels enabled by default and saves it', async () => {
    render(SettingsView)

    const speakerFilter = await screen.findByRole('button', {
      name: 'Identificación de hablantes en audio de colección Activado',
    })
    expect(speakerFilter).toHaveAttribute('aria-haspopup', 'menu')

    await fireEvent.click(screen.getByRole('button', { name: 'Guardar cambios' }))

    expect(settingsSetMock).toHaveBeenCalledWith('assemblyai_role_speaker_identification', 'true')
  })

  it('respects a saved false value for collection audio AssemblyAI speaker labels', async () => {
    settingsGetMock.mockImplementation(async (key: string) => {
      if (key === 'openrouter_api_key') return 'sk-or-v1-test-key'
      if (key === 'openrouter_model') return 'anthropic/claude-3.7-sonnet'
      if (key === 'openrouter_embedding_model') return 'baai/bge-m3'
      if (key === 'assemblyai_api_key') return 'aai-orig-test-1234'
      if (key === 'assemblyai_role_speaker_identification') return 'false'
      return null
    })

    render(SettingsView)

    await waitFor(() =>
      expect(
        screen.getByRole('button', {
          name: 'Identificación de hablantes en audio de colección Desactivado',
        })
      ).toBeInTheDocument()
    )

    await fireEvent.click(screen.getByRole('button', { name: 'Guardar cambios' }))

    expect(settingsSetMock).toHaveBeenCalledWith('assemblyai_role_speaker_identification', 'false')
  })

  it('enables connection tests for saved keyring credentials without retyping secrets', async () => {
    settingsGetMock.mockImplementation(async (key: string) => {
      if (key === 'openrouter_api_key') return 'secret_ref:openrouter_api_key'
      if (key === 'assemblyai_api_key') return 'secret_ref:assemblyai_api_key'
      if (key === 'glm_ocr_api_key') return 'secret_ref:glm_ocr_api_key'
      if (key === 'openrouter_model') return 'anthropic/claude-3.7-sonnet'
      if (key === 'openrouter_embedding_model') return 'baai/bge-m3'
      return null
    })
    testOpenrouterConnectionMock.mockResolvedValue([
      { id: 'google/gemma-4-26b-a4b-it', name: 'Gemma 4 26B', context_length: 8192 },
    ])

    render(SettingsView)

    const testButtons = await screen.findAllByRole('button', { name: 'Probar conexión' })
    // OpenRouter, the custom server, AssemblyAI, GLM OCR.
    expect(testButtons).toHaveLength(4)
    await waitFor(() => {
      expect(testButtons[0]).toBeEnabled()
      expect(testButtons[1]).toBeEnabled()
      expect(testButtons[2]).toBeEnabled()
      expect(testButtons[3]).toBeEnabled()
    })

    await fireEvent.click(testButtons[0]!)
    await fireEvent.click(testButtons[2]!)
    await fireEvent.click(testButtons[3]!)

    expect(testOpenrouterConnectionMock).toHaveBeenCalledWith('')
    expect(testAssemblyaiConnectionMock).toHaveBeenCalledWith('')
    expect(testGlmOcrConnectionMock).toHaveBeenCalledWith('')
  })

  it('clears plaintext API keys from component state after saving them', async () => {
    render(SettingsView)

    // Three fields share the "API Key" label (OpenRouter, AssemblyAI, GLM
    // OCR); their ids are now pane-scoped (`api-key-{paneId}`, not a fixed
    // literal), so this picks the first one by document order — OpenRouter's,
    // which renders before the other two — instead of a CSS id selector.
    const [openRouterInput] = await screen.findAllByLabelText('API Key')
    await waitFor(() => expect(openRouterInput).toHaveValue('sk-or-v1-test-key'))

    await fireEvent.click(screen.getByRole('button', { name: 'Guardar cambios' }))

    await waitFor(() => expect(openRouterInput).toHaveValue(''))
    expect(
      screen.getAllByText(/Clave guardada en el almacén del sistema/).length
    ).toBeGreaterThanOrEqual(1)
  })

  it('shows a retryable error when initial settings fail to load', async () => {
    // Fail the load's own key read, not whichever settingsGet runs first: the
    // Vercel fallback card reads its key on its own.
    const defaultGet = settingsGetMock.getMockImplementation()!
    let failed = false
    settingsGetMock.mockImplementation(async (key: string) => {
      if (key === 'openrouter_api_key' && !failed) {
        failed = true
        throw new Error('credential store unavailable')
      }
      return defaultGet(key)
    })

    render(SettingsView)

    expect(
      await screen.findByText(
        'No se pudo cargar la configuración guardada: credential store unavailable'
      )
    ).toBeInTheDocument()

    await fireEvent.click(screen.getByRole('button', { name: 'Reintentar carga' }))

    expect(await screen.findByText(/sk-o\*\*\*\*\.\.\.\*\*\*\*-key/)).toBeInTheDocument()
  })

  // --- Pro-only local model sections (preserved from Pro's original suite) ---

  it.runIf(LOCAL_ML)('saves the local BGE-M3 embedding provider and model directory', async () => {
    render(SettingsView)

    // Wait for the async settings load to settle before toggling: a
    // late-resolving load() would otherwise clobber the radio selection.
    await screen.findByText(/sk-o\*\*\*\*\.\.\.\*\*\*\*-key/)
    await openTab('Motores')
    const localEmbeddingOption = await screen.findByRole('radio', { name: /Local ONNX/i })
    await fireEvent.click(localEmbeddingOption)

    await openTab('Modelos locales')
    const localPathInput = await screen.findByLabelText('Carpeta del modelo local BGE-M3')
    await fireEvent.input(localPathInput, { target: { value: 'C:/models/bge-m3' } })

    await fireEvent.click(screen.getByRole('button', { name: 'Guardar cambios' }))

    await waitFor(() => {
      expect(settingsSetMock).toHaveBeenCalledWith('embedding_provider', 'local')
      expect(settingsSetMock).toHaveBeenCalledWith('openrouter_embedding_model', 'baai/bge-m3')
      expect(settingsSetMock).toHaveBeenCalledWith('local_embedding_model_dir', 'C:/models/bge-m3')
    })
  })

  it.runIf(LOCAL_ML)(
    'starts the local BGE-M3 download without switching the saved embedding provider',
    async () => {
      render(SettingsView)

      await screen.findByText(/sk-o\*\*\*\*\.\.\.\*\*\*\*-key/)
      await openTab('Modelos locales')

      expect(await screen.findByText('Modelo BGE-M3 local incompleto')).toBeInTheDocument()
      expect(screen.getAllByText(/model\.onnx_data/).length).toBeGreaterThan(0)
      expect(screen.getByText(/BAAI\/bge-m3/)).toBeInTheDocument()

      await fireEvent.click(screen.getByRole('button', { name: 'Instalar BGE-M3 local' }))

      await waitFor(() => {
        expect(settingsSetMock).toHaveBeenCalledWith('local_embedding_model_dir', '')
        expect(embeddingDownloadModelMock).toHaveBeenCalled()
      })
      // R15: the provider changes only through "Guardar cambios".
      expect(settingsSetMock).not.toHaveBeenCalledWith('embedding_provider', 'local')
    }
  )

  it.runIf(LOCAL_ML)(
    'keeps the local BGE-M3 directory setting empty when using the AppData default',
    async () => {
      settingsGetMock.mockImplementation(async (key: string) => {
        if (key === 'embedding_provider') return 'local'
        if (key === 'local_embedding_model_dir') return 'resources/models/embeddings/bge-m3'
        if (key === 'openrouter_embedding_model') return 'baai/bge-m3'
        if (key === 'llm_mode') return 'openrouter'
        if (key === 'stt_mode') return 'assemblyai'
        if (key === 'language') return 'es'
        return null
      })

      render(SettingsView)
      await openTab('Modelos locales')

      const localPathInput = await screen.findByLabelText('Carpeta del modelo local BGE-M3')
      expect(localPathInput).toHaveValue('')
      expect(
        await screen.findByText(
          'C:/Users/test/AppData/Roaming/com.entropia.pro.desktop/models/embeddings/bge-m3'
        )
      ).toBeInTheDocument()

      await fireEvent.click(screen.getByRole('button', { name: 'Guardar cambios' }))

      await waitFor(() => {
        expect(settingsSetMock).toHaveBeenCalledWith('local_embedding_model_dir', '')
      })
    }
  )

  it.runIf(LOCAL_ML)('opens the local BGE-M3 embeddings folder from Settings', async () => {
    render(SettingsView)

    await screen.findByText(/sk-o\*\*\*\*\.\.\.\*\*\*\*-key/)
    await openTab('Modelos locales')
    await fireEvent.click(screen.getByRole('button', { name: 'Abrir carpeta BGE-M3' }))

    await waitFor(() => {
      expect(embeddingOpenModelsDirMock).toHaveBeenCalled()
    })
  })

  it.runIf(LOCAL_ML)('prefills the local Gemma download source from backend defaults', async () => {
    llmIsAvailableMock.mockResolvedValue(false)
    llmLocalModelInfoMock.mockResolvedValue({
      exists: false,
      available: true,
      can_auto_download: true,
      disabled_reason: null,
      path: '/home/test/.local/share/com.entropia.pro.desktop/models/gemma-4-E2B-it-Q4_K_M.gguf',
      size_bytes: null,
      filename: 'gemma-4-E2B-it-Q4_K_M.gguf',
      source_url:
        'https://huggingface.co/unsloth/gemma-4-E2B-it-GGUF/resolve/main/gemma-4-E2B-it-Q4_K_M.gguf?download=true',
    })

    render(SettingsView)
    await openTab('Modelos locales')

    const sourceInput = await screen.findByLabelText('Fuente de descarga')
    expect(await screen.findByText('Listo para descargar desde la app')).toBeInTheDocument()
    expect(sourceInput).toHaveValue(
      'https://huggingface.co/unsloth/gemma-4-E2B-it-GGUF/resolve/main/gemma-4-E2B-it-Q4_K_M.gguf?download=true'
    )
    expect(screen.getByLabelText('Nombre de archivo esperado')).toHaveValue(
      'gemma-4-E2B-it-Q4_K_M.gguf'
    )

    await fireEvent.click(screen.getByRole('button', { name: 'Descargar modelo' }))

    await waitFor(() => {
      expect(settingsSetMock).toHaveBeenCalledWith(
        'local_model_source_url',
        'https://huggingface.co/unsloth/gemma-4-E2B-it-GGUF/resolve/main/gemma-4-E2B-it-Q4_K_M.gguf?download=true'
      )
      expect(settingsSetMock).toHaveBeenCalledWith(
        'local_model_filename',
        'gemma-4-E2B-it-Q4_K_M.gguf'
      )
      expect(llmDownloadModelMock).toHaveBeenCalled()
    })
  })

  it.runIf(LOCAL_ML)(
    'names the configured local model file in the card title, never a fixed one',
    async () => {
      llmLocalModelInfoMock.mockResolvedValue({
        exists: true,
        available: true,
        can_auto_download: false,
        disabled_reason: null,
        path: '/home/test/.local/share/com.entropia.pro.desktop/models/otro-modelo.gguf',
        size_bytes: 2_500_000_000,
        filename: 'otro-modelo.gguf',
        source_url: 'https://example.com/models/otro-modelo.gguf',
      })
      render(SettingsView)
      await openTab('Modelos locales')

      expect(
        await screen.findByRole('heading', { name: 'Modelo local (otro-modelo.gguf)' })
      ).toBeInTheDocument()
      expect(screen.queryByText(/Gemma/)).toBeNull()
    }
  )

  it.runIf(LOCAL_ML)(
    'shows a specific error and does not start a download for an unsafe model filename',
    async () => {
      llmIsAvailableMock.mockResolvedValue(false)
      llmLocalModelInfoMock.mockResolvedValue({
        exists: false,
        available: true,
        can_auto_download: true,
        disabled_reason: null,
        path: '/home/test/.local/share/com.entropia.pro.desktop/models/gemma-model.gguf',
        size_bytes: null,
        filename: 'gemma-model.gguf',
        source_url: 'https://example.com/models/gemma-model.gguf',
      })
      render(SettingsView)
      await openTab('Modelos locales')

      await fireEvent.input(await screen.findByLabelText('Nombre de archivo esperado'), {
        target: { value: '../payload.gguf' },
      })
      await fireEvent.click(screen.getByRole('button', { name: 'Descargar modelo' }))

      expect(await screen.findByText(/nombre.*\.gguf.*(?:ruta|separador)/i)).toBeInTheDocument()
      expect(settingsSetMock).not.toHaveBeenCalledWith('local_model_filename', '../payload.gguf')
      expect(llmDownloadModelMock).not.toHaveBeenCalled()
    }
  )

  it.runIf(LOCAL_ML)(
    'shows a specific error and does not start a download for an invalid model URL',
    async () => {
      llmIsAvailableMock.mockResolvedValue(false)
      llmLocalModelInfoMock.mockResolvedValue({
        exists: false,
        available: true,
        can_auto_download: true,
        disabled_reason: null,
        path: '/home/test/.local/share/com.entropia.pro.desktop/models/gemma-model.gguf',
        size_bytes: null,
        filename: 'gemma-model.gguf',
        source_url: 'https://example.com/models/gemma-model.gguf',
      })
      render(SettingsView)
      await openTab('Modelos locales')

      await fireEvent.input(await screen.findByLabelText('Fuente de descarga'), {
        target: { value: 'http://example.com/models/gemma-model.gguf' },
      })
      await fireEvent.click(screen.getByRole('button', { name: 'Descargar modelo' }))

      expect(await screen.findByText(/URL https válida/i)).toBeInTheDocument()
      expect(settingsSetMock).not.toHaveBeenCalledWith(
        'local_model_source_url',
        'http://example.com/models/gemma-model.gguf'
      )
      expect(llmDownloadModelMock).not.toHaveBeenCalled()
    }
  )

  it.runIf(LOCAL_ML)(
    'shows a specific error and does not start a download for a whitespace-padded model filename',
    async () => {
      llmIsAvailableMock.mockResolvedValue(false)
      llmLocalModelInfoMock.mockResolvedValue({
        exists: false,
        available: true,
        can_auto_download: true,
        disabled_reason: null,
        path: '/home/test/.local/share/com.entropia.pro.desktop/models/gemma-model.gguf',
        size_bytes: null,
        filename: 'gemma-model.gguf',
        source_url: 'https://example.com/models/gemma-model.gguf',
      })
      render(SettingsView)
      await openTab('Modelos locales')

      await fireEvent.input(await screen.findByLabelText('Nombre de archivo esperado'), {
        target: { value: ' gemma-model.gguf ' },
      })
      await fireEvent.click(screen.getByRole('button', { name: 'Descargar modelo' }))

      expect(
        await screen.findByText('Usá un nombre terminado en .gguf, sin rutas ni separadores.')
      ).toBeInTheDocument()
      expect(settingsSetMock).not.toHaveBeenCalledWith('local_model_filename', expect.anything())
      expect(settingsSetMock).not.toHaveBeenCalledWith('local_model_source_url', expect.anything())
      expect(llmDownloadModelMock).not.toHaveBeenCalled()
    }
  )

  describe('before the saved settings arrive', () => {
    function holdSettingsLoad() {
      let release: () => void = () => {}
      const gate = new Promise<void>((resolve) => {
        release = resolve
      })
      const backend = settingsGetMock.getMockImplementation()
      settingsGetMock.mockImplementation(async (key: string) => {
        await gate
        return backend?.(key) ?? null
      })
      return () => release()
    }

    it('shows no settings values and cannot save until they load', async () => {
      const release = holdSettingsLoad()
      render(SettingsView)
      await openTab(DEFAULT_TAB)

      expect(await screen.findByText('Cargando la configuración…')).toBeInTheDocument()
      expect(screen.queryByText('Modelo no encontrado')).not.toBeInTheDocument()
      expect(screen.queryByText('Disponible')).not.toBeInTheDocument()
      const save = screen.getByRole('button', { name: 'Guardar cambios' })
      expect(save).toBeDisabled()
      await fireEvent.click(save)
      expect(settingsSetMock).not.toHaveBeenCalled()

      release()

      await waitFor(() => expect(save).toBeEnabled())
      expect(screen.queryByText('Cargando la configuración…')).not.toBeInTheDocument()
      if (LOCAL_ML) {
        expect(await screen.findByText('Disponible')).toBeInTheDocument()
        expect(screen.queryByText('Modelo no encontrado')).not.toBeInTheDocument()
      }
    })

    it('offers to retry when the load fails, without showing default values', async () => {
      settingsGetAllMock.mockReset().mockRejectedValueOnce(new Error('db locked'))
      render(SettingsView)
      await openTab(DEFAULT_TAB)

      expect(
        await screen.findByText('No se pudo cargar la configuración guardada: db locked')
      ).toBeInTheDocument()
      expect(screen.queryByText('Modelo no encontrado')).not.toBeInTheDocument()
      expect(screen.getByRole('button', { name: 'Guardar cambios' })).toBeDisabled()

      settingsGetAllMock.mockResolvedValue([])
      await fireEvent.click(screen.getByRole('button', { name: 'Reintentar carga' }))

      await waitFor(() =>
        expect(screen.getByRole('button', { name: 'Guardar cambios' })).toBeEnabled()
      )
      expect(
        screen.queryByText('No se pudo cargar la configuración guardada: db locked')
      ).not.toBeInTheDocument()
      if (LOCAL_ML) expect(await screen.findByText('Disponible')).toBeInTheDocument()
    })
  })

  describe.runIf(LOCAL_ML)('Dependencias de IA tab activation', () => {
    const inventory = (ready: boolean) => ({
      localMl: true,
      components: [
        {
          id: 'paddle_vl',
          label: 'PaddleOCR-VL local',
          ready,
          detail: ready
            ? 'Archivos de PaddleOCR-VL instalados.'
            : 'Faltan los archivos de PaddleOCR-VL.',
          enables: 'OCR local',
        },
      ],
    })
    const readInventory = vi.fn()

    beforeEach(() => {
      readInventory.mockReset().mockResolvedValue(inventory(true))
      invokeMock.mockImplementation(async (command: string) => {
        switch (command) {
          case 'deps_check_all':
            return [{ id: 'Python', status: { type: 'installed' }, version: null }]
          case 'deps_get_uv_status':
            return { uv_ready: true, release_runtime_ready: true }
          case 'runtime_get_status':
            return { state: 'healthy', summary: 'Runtime listo', activeOperation: null }
          case 'local_setup_status':
            return readInventory()
          case 'paddle_vl_local_info':
            return visionInfo({ download_bytes: 1_817_539_616 })
          case 'paddle_vl_delete_models':
            return 1_817_539_616
        }
      })
    })

    it('shows the previous checks immediately and does not run them again on return', async () => {
      // A second inventory request would still be in flight on reactivation.
      readInventory.mockResolvedValueOnce(inventory(true)).mockReturnValue(new Promise(() => {}))
      await renderLoadedSettingsView()
      expect(readInventory).not.toHaveBeenCalled()
      await openTab('Dependencias de IA')
      expect(await screen.findByText('PaddleOCR-VL local')).toBeVisible()
      expect(screen.getByText('Python 3.11')).toBeVisible()
      await waitFor(() => expect(invokeMock).toHaveBeenCalledWith('runtime_get_gpu_offer'))
      const checks = [
        'deps_check_all',
        'deps_get_uv_status',
        'runtime_get_status',
        'local_setup_status',
        'runtime_get_gpu_offer',
      ]

      await openTab('Motores')
      const inactiveModel = screen.queryByText('PaddleOCR-VL local')
      if (inactiveModel) expect(inactiveModel).not.toBeVisible()
      await openTab('Dependencias de IA')

      expect.soft(screen.queryByText('Revisando dependencias…')).not.toBeInTheDocument()
      expect.soft(screen.queryByText('Revisando los modelos instalados…')).not.toBeInTheDocument()
      expect.soft(screen.queryByText('Python 3.11')).toBeVisible()
      expect.soft(screen.queryByText('PaddleOCR-VL local')).toBeVisible()
      for (const command of checks) {
        expect.soft(invokeMock.mock.calls.filter(([name]) => name === command)).toHaveLength(1)
      }
    })

    it('refreshes only the inventory after a deletion and keeps the old list visible while it waits', async () => {
      let finishRefresh!: (result: ReturnType<typeof inventory>) => void
      const refresh = new Promise<ReturnType<typeof inventory>>((resolve) => {
        finishRefresh = resolve
      })
      readInventory.mockResolvedValueOnce(inventory(true)).mockReturnValue(refresh)
      try {
        await renderLoadedSettingsView()
        await openTab('Dependencias de IA')
        expect(await screen.findByText('Archivos de PaddleOCR-VL instalados.')).toBeVisible()
        await openTab('Modelos locales')
        await fireEvent.click(screen.getByRole('button', { name: 'Borrar modelos' }))
        const dialog = await screen.findByRole('dialog')
        await fireEvent.click(within(dialog).getByRole('button', { name: 'Borrar modelos' }))
        await waitFor(() => expect(screen.queryByRole('dialog')).not.toBeInTheDocument())
        expect.soft(readInventory).toHaveBeenCalledTimes(2)

        await openTab('Dependencias de IA')
        expect.soft(screen.queryByText('Archivos de PaddleOCR-VL instalados.')).toBeVisible()
        expect.soft(screen.queryByText('Revisando los modelos instalados…')).not.toBeInTheDocument()
        expect
          .soft(invokeMock.mock.calls.filter(([name]) => name === 'deps_check_all'))
          .toHaveLength(1)
        finishRefresh(inventory(false))
        expect(await screen.findByText('Faltan los archivos de PaddleOCR-VL.')).toBeVisible()
        expect(readInventory).toHaveBeenCalledTimes(2)
      } finally {
        finishRefresh(inventory(false))
      }
    })

    it('refreshes the inventory after saving settings that can change model locations', async () => {
      readInventory.mockResolvedValueOnce(inventory(true)).mockResolvedValue(inventory(false))
      await renderLoadedSettingsView()
      await openTab('Dependencias de IA')
      expect(await screen.findByText('Archivos de PaddleOCR-VL instalados.')).toBeVisible()
      await openTab('Motores')
      await fireEvent.click(screen.getByRole('button', { name: 'Guardar cambios' }))
      await waitFor(() =>
        expect(settingsSetMock).toHaveBeenCalledWith('local_embedding_model_dir', '')
      )
      await waitFor(() => expect(readInventory).toHaveBeenCalledTimes(2))
      await openTab('Dependencias de IA')
      expect(screen.getByText('Faltan los archivos de PaddleOCR-VL.')).toBeVisible()
      expect(invokeMock.mock.calls.filter(([name]) => name === 'deps_check_all')).toHaveLength(1)
    })

    it('shows an inventory error instead of spinning indefinitely', async () => {
      readInventory.mockRejectedValue(new Error('inventory unavailable'))
      await renderLoadedSettingsView()
      await openTab('Dependencias de IA')
      expect(await screen.findByText(/inventory unavailable/)).toBeVisible()
      expect(screen.getByText('Python 3.11')).toBeVisible()
      expect(screen.queryByText('Revisando los modelos instalados…')).not.toBeInTheDocument()
    })
  })

  // S1/S2: Motores renders from the single bulk read while the model
  // probes are still pending; Save, dirty tracking and badges wait for the
  // full load, and the values shown never flip from a default.
  describe.runIf(LOCAL_ML)('engines tab progressive load', () => {
    function holdProbes() {
      let release!: () => void
      const gate = new Promise<null>((resolve) => {
        release = () => resolve(null)
      })
      llmLocalModelInfoMock.mockImplementation(() => gate)
      return release
    }

    it('renders the stored engines values while probes hang; Save stays off and nothing is dirty', async () => {
      settingsGetMock.mockImplementation(async (key: string) => {
        if (key === 'llm_mode') return 'auto'
        if (key === 'stt_mode') return 'local'
        if (key === 'stt_local_engine') return 'whisper'
        if (key === 'ocrh_mode') return 'local'
        if (key === 'ocrh_local_engine') return 'paddle_vl'
        if (key === 'ocrl_engine') return 'v5_latin'
        if (key === 'ocr_layout_threshold') return '0.35'
        return null
      })
      const releaseProbes = holdProbes()
      try {
        render(SettingsView)
        await openTab('Motores')

        // One bulk read, not serialized single reads.
        await waitFor(() => expect(settingsGetManyMock).toHaveBeenCalledTimes(1))
        const bulkKeys = settingsGetManyMock.mock.calls[0]?.[0]
        // 25 base keys plus the ENT-004b coexistence keys (two switches, one
        // pin per flow) plus the 15 writing-agent prompt keys.
        expect(bulkKeys).toHaveLength(52)
        expect(bulkKeys).toEqual(
          expect.arrayContaining([
            'llm_mode',
            'ocr_layout_threshold',
            'stt_local_engine',
            'stt_live_dictation',
            'stt_live_dictation_local',
          ])
        )

        // The panel renders from the bulk read alone: stored values, no
        // loading veil, no probe badge yet (neither found nor missing).
        expect(
          await screen.findByRole('spinbutton', { name: 'Umbral de detección de cajas' })
        ).toHaveValue(0.35)
        expect(screen.getByRole('radio', { name: 'Whisper' })).toBeChecked()
        expect(screen.queryByText('Cargando la configuración…')).not.toBeInTheDocument()
        expect(screen.queryByText('Modelo no encontrado')).not.toBeInTheDocument()
        expect(screen.queryByText('Disponible')).not.toBeInTheDocument()

        // Saving stays off until the full load lands.
        const save = screen.getByRole('button', { name: 'Guardar cambios' })
        expect(save).toBeDisabled()
        await fireEvent.click(save)
        expect(settingsSetMock).not.toHaveBeenCalled()

        releaseProbes()

        // The full load lands without flipping a value and without marking
        // the early render as an edit.
        await waitFor(() => expect(save).toBeEnabled())
        expect(
          screen.getByRole('spinbutton', { name: 'Umbral de detección de cajas' })
        ).toHaveValue(0.35)
        expect(screen.getByRole('radio', { name: 'Whisper' })).toBeChecked()
        expect(screen.queryByText('Cargando la configuración…')).not.toBeInTheDocument()
        expect(screen.queryByText('Cambios sin guardar')).not.toBeInTheDocument()
        expect(settingsSetMock).not.toHaveBeenCalled()
      } finally {
        releaseProbes()
      }
    })

    it('renders the engine cards again immediately without repeating any reads or probes', async () => {
      const releaseProbes = holdProbes()
      try {
        render(SettingsView)
        await openTab('Motores')
        await screen.findByRole('radiogroup', { name: 'Modo LLM' })
        await openTab('APIs remotas')
        expect(screen.queryByRole('radiogroup', { name: 'Modo LLM' })).not.toBeInTheDocument()

        const priorInvokes = invokeMock.mock.calls.slice()
        expect(llmLocalModelInfoMock).toHaveBeenCalledTimes(1)
        await openTab('Motores')

        for (const name of ['Modo LLM', 'Embeddings BGE-M3', 'Modo STT', 'Modo OCRH']) {
          expect(screen.getByRole('radiogroup', { name })).toBeVisible()
        }
        expect(
          screen.getByRole('spinbutton', { name: 'Umbral de detección de cajas' })
        ).toBeVisible()
        expect(screen.queryByText('Cargando la configuración…')).not.toBeInTheDocument()
        expect(settingsGetManyMock).toHaveBeenCalledTimes(1)
        expect(settingsGetAllMock).not.toHaveBeenCalled()
        expect(llmLocalModelInfoMock).toHaveBeenCalledTimes(1)
        expect(embeddingLocalModelInfoMock).toHaveBeenCalledTimes(1)
        expect(rerankerLocalModelInfoMock).toHaveBeenCalledTimes(1)
        expect(invokeMock.mock.calls).toEqual(priorInvokes)
      } finally {
        releaseProbes()
      }
    })

    it('keeps an edit made while probes hang out of the saved baseline', async () => {
      settingsGetMock.mockImplementation(async (key: string) => {
        if (key === 'llm_mode') return 'openrouter'
        if (key === 'ocr_layout_threshold') return '0.4'
        return null
      })
      const releaseProbes = holdProbes()
      try {
        render(SettingsView)
        await openTab('Motores')

        // Edit the stored values while the probes are still pending.
        const threshold = await screen.findByRole('spinbutton', {
          name: 'Umbral de detección de cajas',
        })
        const llmGroup = screen.getByRole('radiogroup', { name: 'Modo LLM' })
        await fireEvent.click(within(llmGroup).getByRole('radio', { name: 'Local' }))
        await fireEvent.input(threshold, { target: { value: '0.5' } })

        releaseProbes()

        // The in-flight edit reads as an edit, never as already saved.
        const save = screen.getByRole('button', { name: 'Guardar cambios' })
        await waitFor(() => expect(save).toBeEnabled())
        expect(await screen.findByText('Cambios sin guardar')).toBeInTheDocument()

        // …and saving persists the edited values, not the stored ones.
        await fireEvent.click(save)
        await waitFor(() => expect(settingsSetMock).toHaveBeenCalledWith('llm_mode', 'local'))
        expect(settingsSetMock).toHaveBeenCalledWith('ocr_layout_threshold', '0.5')
      } finally {
        releaseProbes()
      }
    })

    it('prompts before leaving when an engine value changed while probes hang', async () => {
      settingsGetMock.mockImplementation(async (key: string) => {
        if (key === 'llm_mode') return 'openrouter'
        return null
      })
      const releaseProbes = holdProbes()
      const backSpy = vi.spyOn(workspace.activeNavigation, 'back').mockImplementation(() => {})
      const cleanupKeyboard = setupKeyboardShortcuts()
      try {
        render(SettingsView)
        await openTab('Motores')
        await screen.findByRole('spinbutton', { name: 'Umbral de detección de cajas' })

        // No edit yet: leaving goes straight back, with no prompt.
        await fireEvent.keyDown(window, { key: 'Escape' })
        expect(backSpy).toHaveBeenCalledTimes(1)
        expect(screen.queryByRole('dialog')).not.toBeInTheDocument()

        // An edit during phase 2 counts as dirty, so leaving prompts
        // instead of silently discarding it.
        const llmGroup = screen.getByRole('radiogroup', { name: 'Modo LLM' })
        await fireEvent.click(within(llmGroup).getByRole('radio', { name: 'Local' }))
        expect(await screen.findByText('Cambios sin guardar')).toBeInTheDocument()

        await fireEvent.keyDown(window, { key: 'Escape' })
        expect(backSpy).toHaveBeenCalledTimes(1)
        expect(await screen.findByRole('dialog')).toBeInTheDocument()
      } finally {
        cleanupKeyboard()
        backSpy.mockRestore()
        releaseProbes()
      }
    })
    it('is clean again after saving an engine change made once loaded', async () => {
      settingsGetMock.mockImplementation(async (key: string) => {
        if (key === 'llm_mode') return 'openrouter'
        return null
      })
      render(SettingsView)
      await openTab('Motores')
      await waitFor(() =>
        expect(screen.getByRole('button', { name: 'Guardar cambios' })).toBeInTheDocument()
      )
      // Full load done: the phase-1 baseline must no longer count edits.
      const llmGroup = await screen.findByRole('radiogroup', { name: 'Modo LLM' })
      await waitFor(() =>
        expect(screen.getByRole('button', { name: 'Guardar cambios' })).toBeEnabled()
      )
      await fireEvent.click(within(llmGroup).getByRole('radio', { name: 'Local' }))
      expect(await screen.findByText('Cambios sin guardar')).toBeInTheDocument()

      await fireEvent.click(screen.getByRole('button', { name: 'Guardar cambios' }))
      await waitFor(() => expect(settingsSetMock).toHaveBeenCalledWith('llm_mode', 'local'))
      await waitFor(() => expect(screen.queryByText('Cambios sin guardar')).toBeNull())
    })
  })

  describe('Zotero Web API key card', () => {
    const FULL_ACCESS = {
      state: 'valid',
      user_id: 4242,
      username: 'agus',
      personal_library: true,
      personal_write: true,
      groups: [
        { id: 'all', library: true, write: false },
        { id: '12', library: true, write: false, name: null },
        { id: '777', library: true, write: true, name: 'prueba' },
      ],
    }

    function storedZoteroKey() {
      settingsGetMock.mockImplementation(async (key: string) => {
        if (key === 'zotero_api_key') return 'secret_ref:zotero_api_key'
        if (key === 'openrouter_model') return 'anthropic/claude-3.7-sonnet'
        if (key === 'openrouter_embedding_model') return 'baai/bge-m3'
        return null
      })
    }

    async function clickVerify() {
      const verify = await screen.findByRole('button', { name: 'Verificar clave' })
      await waitFor(() => expect(verify).toBeEnabled())
      await fireEvent.click(verify)
    }

    it('says Web API changes reach the local Zotero after Zotero syncs', async () => {
      render(SettingsView)
      expect(await screen.findByText(/cuando Zotero sincroniza/)).toBeInTheDocument()
    })

    it('keeps the verify action off until there is a key', async () => {
      render(SettingsView)
      const verify = await screen.findByRole('button', { name: 'Verificar clave' })
      expect(verify).toBeDisabled()
    })

    it('verifies the stored key without retyping it and shows the account and access', async () => {
      storedZoteroKey()
      verifyZoteroKeyMock.mockResolvedValue(FULL_ACCESS)
      render(SettingsView)

      await clickVerify()

      expect(verifyZoteroKeyMock).toHaveBeenCalledWith('')
      expect(await screen.findByText('Cuenta de Zotero: agus · id 4242')).toBeInTheDocument()
      expect(screen.getByText('Biblioteca personal: lectura y escritura')).toBeInTheDocument()
      expect(screen.getByText('Todos tus grupos: solo lectura')).toBeInTheDocument()
      // The name when Zotero gave one, the numeric id when it did not.
      expect(screen.getByText('Grupo prueba: lectura y escritura')).toBeInTheDocument()
      expect(screen.getByText('Grupo 12: solo lectura')).toBeInTheDocument()
    })

    it('reports a read-only key with no group access', async () => {
      storedZoteroKey()
      verifyZoteroKeyMock.mockResolvedValue({
        state: 'valid',
        user_id: 1,
        username: '',
        personal_library: true,
        personal_write: false,
        groups: [],
      })
      render(SettingsView)

      await clickVerify()

      expect(await screen.findByText('Cuenta de Zotero · id 1')).toBeInTheDocument()
      expect(screen.getByText('Biblioteca personal: solo lectura')).toBeInTheDocument()
      expect(screen.getByText('Grupos: sin acceso')).toBeInTheDocument()
    })

    it('says so when Zotero does not know the key', async () => {
      storedZoteroKey()
      verifyZoteroKeyMock.mockResolvedValue({ state: 'invalid_key' })
      render(SettingsView)

      await clickVerify()

      expect(await screen.findByText(/Zotero no reconoce esta clave/)).toBeInTheDocument()
    })

    it('says so when Zotero cannot be reached', async () => {
      storedZoteroKey()
      verifyZoteroKeyMock.mockResolvedValue({ state: 'unreachable' })
      render(SettingsView)

      await clickVerify()

      expect(await screen.findByText(/No se pudo contactar a Zotero/)).toBeInTheDocument()
    })

    it('shows a command failure instead of swallowing it', async () => {
      storedZoteroKey()
      verifyZoteroKeyMock.mockRejectedValue(new Error('Zotero answered HTTP 500'))
      render(SettingsView)

      await clickVerify()

      expect(await screen.findByText('Zotero answered HTTP 500')).toBeInTheDocument()
    })

    it('verifies a typed key as typed, before it is saved', async () => {
      render(SettingsView)

      const input = await screen.findByLabelText('API key de Zotero')
      await fireEvent.input(input, { target: { value: ' TypedKey123 ' } })
      await fireEvent.click(screen.getByRole('button', { name: 'Verificar clave' }))

      expect(verifyZoteroKeyMock).toHaveBeenCalledWith('TypedKey123')
      expect(settingsSetMock).not.toHaveBeenCalledWith('zotero_api_key', expect.anything())
    })

    it('saves the key as a protected setting, masks it, and records the account', async () => {
      verifyZoteroKeyMock.mockResolvedValue(FULL_ACCESS)
      render(SettingsView)

      const input = await screen.findByLabelText('API key de Zotero')
      await fireEvent.input(input, { target: { value: 'TypedKey123' } })
      await fireEvent.click(screen.getByRole('button', { name: 'Guardar cambios' }))

      await waitFor(() =>
        expect(settingsSetMock).toHaveBeenCalledWith('zotero_api_key', 'TypedKey123')
      )
      await waitFor(() => expect(input).toHaveValue(''))
      // Saving forgets the cached account; checking the stored key learns it again.
      await waitFor(() => expect(verifyZoteroKeyMock).toHaveBeenCalledWith(''))
    })
  })

  describe('switching a provider off without deleting its key', () => {
    it('writes only the switched provider and keeps the key', async () => {
      render(SettingsView)

      await screen.findByText(/sk-o\*\*\*\*\.\.\.\*\*\*\*-key/)
      const switches = screen.getAllByRole('checkbox', { name: /Usar esta API/ })
      // OpenRouter, Vercel, AssemblyAI, GLM-OCR and Zotero.
      expect(switches).toHaveLength(5)
      for (const box of switches) expect(box).toBeChecked()

      await fireEvent.click(switches[0]!)
      expect(
        await screen.findByText(/Desactivada: EntropIA no envía nada a OpenRouter/)
      ).toBeInTheDocument()
      await fireEvent.click(screen.getByRole('button', { name: 'Guardar cambios' }))

      await waitFor(() =>
        expect(settingsSetMock).toHaveBeenCalledWith('openrouter_api_key_disabled', '1')
      )
      const switched = settingsSetMock.mock.calls.filter(([key]) =>
        String(key).endsWith('_disabled')
      )
      expect(switched).toEqual([['openrouter_api_key_disabled', '1']])
      expect(settingsDeleteMock).not.toHaveBeenCalledWith('openrouter_api_key')
    })

    it('loads a switched-off provider unticked', async () => {
      settingsGetAllMock.mockResolvedValue([{ key: 'assemblyai_api_key_disabled', value: '1' }])
      render(SettingsView)

      const box = await screen.findByRole('checkbox', { name: /Usar esta API.*AssemblyAI/ })
      await waitFor(() => expect(box).not.toBeChecked())
    })
  })

  // Before this, the UI only wrote a key when the field was non-empty, so a
  // stored key could be replaced but never removed. Each service now carries
  // an icon-only clear button behind a destructive confirmation.
  describe('API key clearing', () => {
    it('offers an icon-only clear-key button only where a key is stored', async () => {
      render(SettingsView)

      // The default backend stores OpenRouter + AssemblyAI only.
      const clearOpenRouter = await screen.findByRole('button', {
        name: 'Quitar clave de OpenRouter',
      })
      expect(clearOpenRouter.textContent?.trim()).toBe('')
      expect(clearOpenRouter.querySelector('svg')).not.toBeNull()
      expect(clearOpenRouter).toHaveAttribute('data-tooltip', 'Quitar clave de OpenRouter')
      expect(screen.getByRole('button', { name: 'Quitar clave de AssemblyAI' })).toBeInTheDocument()
      expect(
        screen.queryByRole('button', { name: 'Quitar clave de GLM-OCR' })
      ).not.toBeInTheDocument()
      expect(
        screen.queryByRole('button', { name: 'Quitar clave de Zotero' })
      ).not.toBeInTheDocument()
    })

    it('asks for confirmation, deletes the stored key, and resets the field state', async () => {
      render(SettingsView)

      const clear = await screen.findByRole('button', { name: 'Quitar clave de OpenRouter' })
      await fireEvent.click(clear)

      const dialog = await screen.findByRole('dialog')
      expect(
        within(dialog).getByRole('heading', { name: '¿Quitar la clave de OpenRouter?' })
      ).toBeInTheDocument()
      await fireEvent.click(within(dialog).getByRole('button', { name: 'Quitar clave' }))

      await waitFor(() => expect(settingsDeleteMock).toHaveBeenCalledWith('openrouter_api_key'))
      // Masked value cleared: the status no longer claims a loaded key…
      await waitFor(() =>
        expect(screen.queryByText('Clave cargada: sk-o****...****-key')).not.toBeInTheDocument()
      )
      // …and it reports the key as not configured instead.
      expect(screen.getAllByText('Sin clave guardada').length).toBeGreaterThanOrEqual(1)
      expect(
        screen.queryByRole('button', { name: 'Quitar clave de OpenRouter' })
      ).not.toBeInTheDocument()
      // Dependent features behave like a fresh profile: the connection test
      // for this service is disabled again.
      const row = screen.getByPlaceholderText('sk-or-v1-...').closest('.settings__input-row')
      expect(row).not.toBeNull()
      expect(
        within(row as HTMLElement).getByRole('button', { name: 'Probar conexión' })
      ).toBeDisabled()
    })

    it('cancelling the confirmation keeps the stored key untouched', async () => {
      render(SettingsView)

      const clear = await screen.findByRole('button', { name: 'Quitar clave de OpenRouter' })
      await fireEvent.click(clear)

      const dialog = await screen.findByRole('dialog')
      await fireEvent.click(within(dialog).getByRole('button', { name: 'Cancelar' }))

      await waitFor(() => expect(screen.queryByRole('dialog')).not.toBeInTheDocument())
      expect(settingsDeleteMock).not.toHaveBeenCalled()
      expect(screen.getByRole('button', { name: 'Quitar clave de OpenRouter' })).toBeInTheDocument()
    })

    it('keeps the dialog open and shows the notice when the deletion fails', async () => {
      settingsDeleteMock.mockRejectedValueOnce(new Error('credential store unavailable'))
      render(SettingsView)

      const clear = await screen.findByRole('button', { name: 'Quitar clave de OpenRouter' })
      await fireEvent.click(clear)
      const dialog = await screen.findByRole('dialog')
      await fireEvent.click(within(dialog).getByRole('button', { name: 'Quitar clave' }))

      await waitFor(() => expect(settingsDeleteMock).toHaveBeenCalledWith('openrouter_api_key'))
      const alert = await within(dialog).findByRole('alert')
      expect(alert).toHaveTextContent('credential store unavailable')
      expect(screen.getByRole('dialog')).toBeInTheDocument()
      expect(screen.getByRole('button', { name: 'Quitar clave de OpenRouter' })).toBeInTheDocument()
    })

    it('deletes exactly the setting that belongs to each service', async () => {
      settingsGetMock.mockImplementation(async (key: string) => {
        if (key === 'openrouter_api_key') return 'sk-or-v1-test-key'
        if (key === 'assemblyai_api_key') return 'aai-orig-test-1234'
        if (key === 'glm_ocr_api_key') return 'glm-ocr-test-1234'
        if (key === 'zotero_api_key') return 'zotero-test-1234'
        return null
      })
      const cases: Array<[string, string]> = [
        ['Quitar clave de OpenRouter', 'openrouter_api_key'],
        ['Quitar clave de AssemblyAI', 'assemblyai_api_key'],
        ['Quitar clave de GLM-OCR', 'glm_ocr_api_key'],
        ['Quitar clave de Zotero', 'zotero_api_key'],
      ]
      for (const [buttonName, settingKey] of cases) {
        settingsDeleteMock.mockClear()
        requestSettingsTab('api')
        const view = render(SettingsView)
        const clear = await screen.findByRole('button', { name: buttonName })
        await fireEvent.click(clear)
        const dialog = await screen.findByRole('dialog')
        await fireEvent.click(within(dialog).getByRole('button', { name: 'Quitar clave' }))
        await waitFor(() => expect(settingsDeleteMock).toHaveBeenCalledWith(settingKey))
        view.unmount()
      }
    })
  })

  describe('the prompt and parameter tabs draw their fields with the design system', () => {
    it('renders each prompt as a Textarea named by its label', async () => {
      await renderLoadedSettingsView()

      await fireEvent.click(await screen.findByRole('tab', { name: 'Prompts' }))
      for (const name of [
        'OCR correction prompt',
        'Summary prompt',
        'NER prompt',
        'Triplets prompt',
      ]) {
        expect(screen.getByLabelText(name).closest('.textarea-field')).not.toBeNull()
      }
    })

    it('renders each flow’s stop sequences as a Textarea with its hint', async () => {
      await renderLoadedSettingsView()

      await fireEvent.click(await screen.findByRole('tab', { name: 'Model Params' }))
      const fields = screen.getAllByLabelText('stopSequences')
      expect(fields.length).toBeGreaterThan(0)
      for (const field of fields) {
        expect(field.closest('.textarea-field')).not.toBeNull()
        expect(field).toHaveAttribute('aria-describedby')
      }
    })
  })

  describe('the remote APIs tab draws its controls with the design system', () => {
    it('gives each key field its reveal and clear actions as IconButtons', async () => {
      render(SettingsView)

      const clear = await screen.findByRole('button', { name: 'Quitar clave de OpenRouter' })
      expect(clear).toHaveClass('icon-button')
      const reveals = screen.getAllByRole('button', { name: 'Mostrar API key' })
      expect(reveals).toHaveLength(4)
      for (const reveal of reveals) expect(reveal).toHaveClass('icon-button')
    })

    it('renders every key as an Input field, still named by its own label', async () => {
      render(SettingsView)

      const keys = await screen.findAllByLabelText('API Key')
      expect(keys).toHaveLength(3)
      for (const key of keys) {
        expect(key.closest('.input-field')).not.toBeNull()
        // A key is read character by character: it keeps the mono face.
        expect(key).toHaveClass('input-field__input--mono')
      }
      expect(screen.getByLabelText('API key de Zotero').closest('.input-field')).not.toBeNull()
      expect(
        screen.getByPlaceholderText('http://127.0.0.1:11434').closest('.input-field')
      ).not.toBeNull()
    })

    it.runIf(LOCAL_ML)('draws every mode choice as a RadioCard with its description', async () => {
      render(SettingsView)
      await openTab('Motores')

      await waitFor(() => expect(screen.getAllByRole('radio')).toHaveLength(13))
      for (const radio of screen.getAllByRole('radio')) {
        expect(radio.closest('.radio-card')).not.toBeNull()
        expect(radio.closest('[role="radiogroup"]')).not.toBeNull()
      }
      const onnx = screen.getByRole('radio', { name: 'Local ONNX' })
      expect(onnx).toHaveAccessibleDescription(/S/)
    })

    it('opens the speaker-label choice from a SelectTrigger', async () => {
      render(SettingsView)

      const trigger = await screen.findByRole('button', {
        name: 'Identificación de hablantes en audio de colección Activado',
      })
      expect(trigger).toHaveClass('select-trigger')
    })

    it.runIf(LOCAL_ML)('reports a model download as a progressbar', async () => {
      llmIsAvailableMock.mockResolvedValue(false)
      llmLocalModelInfoMock.mockResolvedValue({
        exists: false,
        available: true,
        can_auto_download: true,
        disabled_reason: null,
        path: '/home/test/models/gemma-model.gguf',
        size_bytes: null,
        filename: 'gemma-model.gguf',
        source_url: 'https://example.com/models/gemma-model.gguf',
      })
      llmDownloadModelMock.mockReturnValue(new Promise(() => {}))
      render(SettingsView)
      await openTab('Modelos locales')

      await screen.findByLabelText('Fuente de descarga')
      await fireEvent.click(screen.getByRole('button', { name: 'Descargar modelo' }))

      const bar = await screen.findByRole('progressbar', { name: 'Descargando modelo…' })
      expect(bar).toHaveAttribute('aria-valuenow', '0')
    })
  })
})

describe('settings dirty detection helpers', () => {
  const baseInput: SettingsSnapshotInput = {
    apiKey: '',
    model: 'anthropic/claude-3.7-sonnet',
    embeddingModel: 'baai/bge-m3',
    embeddingProvider: 'api',
    localEmbeddingModelDir: '',
    openaiCompatibleBaseUrl: '',
    llmMode: 'local',
    sttMode: 'local',
    sttLocalEngine: 'parakeet',
    sttLocalDiarize: false,
    ocrhMode: 'local',
    ocrhLocalEngine: 'auto',
    ocrlEngine: 'tiny',
    libraryOcrEngine: 'ocrh',
    ocrLayoutThreshold: '0.4',
    localModelSourceUrl: '',
    localModelFilename: '',
    assemblyAiApiKey: '',
    assemblyAiCollectionSpeakerLabels: true,
    liveDictation: false,
    liveDictationLocal: false,
    glmOcrApiKey: '',
    zoteroApiKey: '',
    enabledApis: { openrouter: true, assemblyai: true, glmOcr: true, zotero: true },
    ocrCorrectionPrompt: 'Correct {text}',
    summaryPrompt: 'Summarize {text}',
    nerPrompt: 'NER {text}',
    tripletsPrompt: 'Triples {text}',
    schemaPrompt: 'Extract records',
    writingAgentRules: 'Rules',
    writingAgentInstructions: { shorten: 'Shorten' },
    modelParamsByFlow: {
      summary: { temperature: '0.2', maxTokens: '' },
    },
    ragModel: 'anthropic/claude-3.7-sonnet',
    ragRerankerModel: 'cohere/rerank-4-fast',
    ragParams: { topK: '6', temperature: '0.2' },
    agentParams: { values: { max_tokens_salida: '16384' }, maxConsultas: { general: '20' } },
    helpParams: {
      model: 'anthropic/claude-3.7-sonnet',
      contextChars: '24000',
      maxTokens: '1500',
      temperature: '0.2',
      historyTurns: '6',
      maxRounds: '8',
      localAnswers: true,
    },
  }

  it('is clean when the current snapshot matches the saved baseline', () => {
    const saved = buildSettingsSnapshot(baseInput)
    expect(hasUnsavedSettingsChanges(saved, buildSettingsSnapshot({ ...baseInput }))).toBe(false)
  })

  it('flags top-level and nested model param changes as dirty', () => {
    const saved = buildSettingsSnapshot(baseInput)

    expect(
      hasUnsavedSettingsChanges(
        saved,
        buildSettingsSnapshot({ ...baseInput, model: 'openai/gpt-test' })
      )
    ).toBe(true)
    expect(
      hasUnsavedSettingsChanges(
        saved,
        buildSettingsSnapshot({ ...baseInput, llmMode: 'openrouter' })
      )
    ).toBe(true)
    expect(
      hasUnsavedSettingsChanges(
        saved,
        buildSettingsSnapshot({ ...baseInput, summaryPrompt: 'Edited {text}' })
      )
    ).toBe(true)
    expect(
      hasUnsavedSettingsChanges(
        saved,
        buildSettingsSnapshot({
          ...baseInput,
          modelParamsByFlow: { summary: { temperature: '0.9', maxTokens: '' } },
        })
      )
    ).toBe(true)
    expect(
      hasUnsavedSettingsChanges(
        saved,
        buildSettingsSnapshot({ ...baseInput, ragParams: { topK: '12', temperature: '0.2' } })
      )
    ).toBe(true)
    expect(
      hasUnsavedSettingsChanges(
        saved,
        buildSettingsSnapshot({
          ...baseInput,
          helpParams: { ...baseInput.helpParams, maxTokens: '800' },
        })
      )
    ).toBe(true)
    expect(
      hasUnsavedSettingsChanges(
        saved,
        buildSettingsSnapshot({ ...baseInput, ragModel: 'openai/gpt-test' })
      )
    ).toBe(true)
    expect(
      hasUnsavedSettingsChanges(
        saved,
        buildSettingsSnapshot({ ...baseInput, ragRerankerModel: 'cohere/rerank-3.5' })
      )
    ).toBe(true)
  })

  it('never reports dirty before a baseline snapshot exists', () => {
    expect(hasUnsavedSettingsChanges(null, buildSettingsSnapshot(baseInput))).toBe(false)
  })
})

describe('SettingsView Escape behavior', () => {
  beforeEach(() => {
    locale.set('es')
    invokeMock.mockReset()
    invokeMock.mockImplementation(async (command: string) => {
      if (command === 'llm_model_catalog') return settingsCatalog()
      if (command === 'llm_local_model_ids') {
        return { generation: 'gemma-4-local', ocrCorrection: 'qwen-2.5-local' }
      }
      return undefined
    })
    settingsGetMock.mockReset()
    settingsGetManyMock.mockReset().mockImplementation(async (keys: string[]) => {
      const out: Record<string, string | null> = {}
      for (const key of keys) out[key] = await settingsGetMock(key)
      return out
    })
    settingsGetAllMock.mockReset().mockResolvedValue([])
    settingsSetMock.mockReset().mockResolvedValue(undefined)
    llmLocalModelInfoMock.mockReset().mockResolvedValue(null)
    embeddingLocalModelInfoMock.mockReset().mockResolvedValue(null)
    settingsGetMock.mockImplementation(async (key: string) => {
      if (key === 'openrouter_api_key') return 'sk-or-v1-test-key'
      if (key === 'openrouter_model') return 'anthropic/claude-3.7-sonnet'
      if (key === 'openrouter_embedding_model') return 'baai/bge-m3'
      if (key === 'assemblyai_api_key') return 'aai-orig-test-1234'
      if (key === 'llm_mode') return 'openrouter'
      return null
    })
  })

  async function renderLoadedSettings() {
    render(SettingsView)
    await screen.findByText(/sk-o\*\*\*\*\.\.\.\*\*\*\*-key/)
  }

  it('lets Escape navigate back when settings have no unsaved changes', async () => {
    const backSpy = vi.spyOn(workspace.activeNavigation, 'back').mockImplementation(() => {})
    const cleanupKeyboard = setupKeyboardShortcuts()

    try {
      await renderLoadedSettings()

      await fireEvent.keyDown(window, { key: 'Escape' })

      expect(backSpy).toHaveBeenCalledTimes(1)
      expect(screen.queryByRole('dialog')).not.toBeInTheDocument()
    } finally {
      cleanupKeyboard()
      backSpy.mockRestore()
    }
  })

  it('asks before discarding unsaved changes on Escape and navigates only after confirming', async () => {
    const backSpy = vi.spyOn(workspace.activeNavigation, 'back').mockImplementation(() => {})
    const cleanupKeyboard = setupKeyboardShortcuts()

    try {
      await renderLoadedSettings()

      await chooseModel(screen.getByRole('combobox', { name: 'Modelo generativo' }), 'gpt-test')

      await fireEvent.keyDown(window, { key: 'Escape' })

      expect(backSpy).not.toHaveBeenCalled()
      expect(await screen.findByRole('dialog')).toBeInTheDocument()
      expect(screen.getByText('Descartar cambios')).toBeInTheDocument()

      // Keep editing → dialog closes, still on settings.
      await fireEvent.click(screen.getByRole('button', { name: 'Seguir editando' }))
      await waitFor(() => {
        expect(screen.queryByRole('dialog')).not.toBeInTheDocument()
      })
      expect(backSpy).not.toHaveBeenCalled()

      // Escape again and confirm the discard → now it navigates back.
      await fireEvent.keyDown(window, { key: 'Escape' })
      await fireEvent.click(await screen.findByRole('button', { name: 'Descartar' }))

      expect(backSpy).toHaveBeenCalledTimes(1)
      await waitFor(() => {
        expect(screen.queryByRole('dialog')).not.toBeInTheDocument()
      })
    } finally {
      cleanupKeyboard()
      backSpy.mockRestore()
    }
  })

  it('asks before leaving through another section with unsaved changes', async () => {
    const navigation = workspace.activeNavigation
    navigation.navigate({ name: 'settings' })
    await renderLoadedSettings()

    await chooseModel(screen.getByRole('combobox', { name: 'Modelo generativo' }), 'gpt-test')
    // The pending change is marked next to the save button.
    expect(screen.getByRole('status')).toHaveTextContent('Cambios sin guardar')

    navigation.openRootSection({ name: 'rag-chat' })
    expect(navigation.current).toEqual({ name: 'settings' })
    expect(await screen.findByRole('dialog')).toBeInTheDocument()

    await fireEvent.click(screen.getByRole('button', { name: 'Seguir editando' }))
    expect(navigation.current).toEqual({ name: 'settings' })

    navigation.openRootSection({ name: 'rag-chat' })
    await fireEvent.click(await screen.findByRole('button', { name: 'Descartar' }))
    expect(navigation.current).toEqual({ name: 'rag-chat' })
    navigation.setLeaveGuard(null)
  })

  it('does not prompt on Escape after saving the edited settings', async () => {
    const backSpy = vi.spyOn(workspace.activeNavigation, 'back').mockImplementation(() => {})
    const cleanupKeyboard = setupKeyboardShortcuts()

    try {
      await renderLoadedSettings()

      await chooseModel(screen.getByRole('combobox', { name: 'Modelo generativo' }), 'gpt-test')
      await fireEvent.click(screen.getByRole('button', { name: 'Guardar cambios' }))
      await screen.findByText(
        'Configuración guardada. Ya podés usar esta preferencia en toda la app.'
      )

      await fireEvent.keyDown(window, { key: 'Escape' })

      expect(backSpy).toHaveBeenCalledTimes(1)
      expect(screen.queryByRole('dialog')).not.toBeInTheDocument()
    } finally {
      cleanupKeyboard()
      backSpy.mockRestore()
    }
  })
})

/**
 * The tab's density is layout, and the test environment performs none: every
 * card it renders is zero pixels wide. What it can check is the rule that
 * decides the columns, and the markup that had to change for that rule to be
 * worth anything.
 */
describe('the remote APIs tab packs its providers by width', () => {
  function ruleFor(selector: string): string {
    const stripped = settingsViewSource.replace(/\/\*[\s\S]*?\*\//g, '')
    const at = stripped.indexOf(selector)
    expect(at, `${selector} is no longer in the stylesheet`).toBeGreaterThan(-1)
    const rule = stripped.slice(at)
    return rule.slice(0, rule.indexOf('}'))
  }

  it('sizes the provider columns from the grid, not from a column count', () => {
    const grid = ruleFor('.settings__provider-grid {')

    // A fixed count renders fine and stops reflowing, which is exactly the
    // regression no rendering test would catch. `min(100%, …)` is what keeps
    // the track floor from exceeding the track in the one-column case.
    expect(grid).toMatch(
      /grid-template-columns:\s*repeat\(auto-fit,\s*minmax\(min\(100%,\s*\d+px\),\s*1fr\)\)/
    )
    // Without this a short card is stretched to a tall neighbour's height —
    // the artificial height this redesign set out to remove.
    expect(grid).toMatch(/align-items:\s*start/)
  })

  it('lets a long key ellipse rather than push its buttons onto another line', () => {
    const input = ruleFor('.settings__key-field {')

    // min-width is the one dropped as redundant and is not: a flex item
    // refuses to shrink below its content without it.
    expect(input).toMatch(/min-width:\s*0/)
  })

  it('leaves no native select in the tab for the system to draw', async () => {
    const { container } = render(SettingsView)
    await screen.findByRole('button', { name: /Identificación de hablantes/ })

    expect(container.querySelector('select')).toBeNull()
  })

  it('names each provider link for anyone who cannot see which card it is in', async () => {
    render(SettingsView)

    // All three read "Obtener API key" on screen; only the label tells them
    // apart.
    const link = await screen.findByRole('link', { name: 'Obtener API key en OpenRouter' })
    expect(link).toHaveTextContent('Obtener API key')
  })

  it('withholds the tick from a key still sitting in plaintext', async () => {
    settingsGetMock.mockImplementation(async (key: string) => {
      if (key === 'openrouter_api_key') return 'legacy_ref:openrouter_api_key'
      return null
    })
    render(SettingsView)

    // A key in the old plaintext format is a warning, not a receipt: it asks
    // to be saved again, so it must not read as a confirmation.
    const warning = await screen.findByText(/formato anterior/)
    expect(warning.closest('p')).toHaveClass('settings__key-status--warn')
  })
})

/** Comments stripped: these rules are documented in prose naming the very
 *  queries under test, and a check its own documentation can satisfy proves
 *  nothing. */
function stylesOf(source: string): string {
  return source.replace(/\/\*[\s\S]*?\*\//g, '')
}

/** The whole `@container ...` block starting at `query`, matched by brace
 *  depth rather than by counting a fixed number of `}` — these blocks nest
 *  several rules. */
function containerBlock(styles: string, query: string): string {
  const at = styles.indexOf(query)
  expect(at, `${query} is missing`).toBeGreaterThan(-1)
  const open = styles.indexOf('{', at)
  let depth = 0
  let end = -1
  for (let i = open; i < styles.length; i++) {
    if (styles[i] === '{') depth++
    else if (styles[i] === '}') {
      depth--
      if (depth === 0) {
        end = i
        break
      }
    }
  }
  return styles.slice(at, end + 1)
}

/**
 * Settings used to repaint the shared Card, Input and Button for the whole
 * view, so its controls never looked like the rest of the app (audit G1).
 */
describe('the settings stylesheet leaves the design-system components alone', () => {
  it('restyles no Card, Input or Button through :global', () => {
    const styles = stylesOf(settingsViewSource)
    expect(styles).not.toMatch(/:global\(\.(card|input-field|btn)/)
  })

  it('writes no colour literal and no hand-made highlight', () => {
    const styles = stylesOf(settingsViewSource)
    expect(styles).not.toMatch(/rgba?\(/)
    expect(styles).not.toMatch(/inset 0 1px 0/)
  })
})

/**
 * The prompt/params/param-card grids collapse at the pane's own width, not
 * the window's — a split pane is rarely the window's width, so a plain
 * `@media` query never fired there and these grids kept their two-column
 * tracks past the point a narrow pane had room for them.
 */
describe('the settings grids collapse at the pane width, not the window width', () => {
  it('keys the collapse to the pane container instead of the viewport', () => {
    const stripped = stylesOf(settingsViewSource)
    expect(stripped).not.toMatch(/@media \(max-width: 760px\)/)
    const block = containerBlock(stripped, '@container pane (max-width: 760px)')

    expect(block).toContain('.settings__prompt-grid')
    expect(block).toContain('.settings__params-grid--flows')
    expect(block).toContain('.settings__param-card-grid')
    expect(block).toMatch(/grid-template-columns:\s*1fr/)
  })
})

/**
 * The same holds for the toolbars that stretch to full width below 720px:
 * keyed to the window, a narrow split pane never stretched them, and keyed
 * to the window a wide window never let them wrap inside a narrow pane.
 * Same 720px breakpoint, so a single pane behaves exactly as before.
 */
describe('toolbars stretch at the pane width, not the window width', () => {
  it.each([
    ['SettingsView', settingsViewSource, '.settings-view__toolbar'],
    ['CollectionsView', collectionsViewSource, '.collections-controls'],
    ['CollectionView', collectionViewSource, '.collection-toolbar'],
  ])('%s keys its 720px toolbar rules to the pane container', (_view, source, toolbar) => {
    const styles = stylesOf(source)
    expect(styles).not.toMatch(/@media \(max-width: 720px\)/)
    const block = containerBlock(styles, '@container pane (max-width: 720px)')
    expect(block).toContain(toolbar)
    expect(block).toMatch(/width:\s*100%/)
  })
})

describe('Model Params extraction', () => {
  it('renders every flow through the shared ModelParamsCard', async () => {
    const source = settingsViewSource
    expect(source).toContain('ModelParamsCard')
    expect(source).toContain('MODEL_PARAM_FLOWS')
    // One card per flow, bound to the same state the save path writes.
    expect(source).toContain('bind:params={modelParamsByFlow[flow.id]}')
    expect(source).toContain('onReset={() => resetModelParams(flow.id)}')
    // The shared helpers live in lib, not in the view.
    expect(source).toContain("from '$lib/model-params'")
  })

  it('keeps the writing-agent flow on its own keys and range', async () => {
    const { MODEL_PARAM_KEYS, maxTokensRange } = await import('../lib/model-params')
    const { SETTINGS_KEYS } = await import('$lib/settings')
    expect(MODEL_PARAM_KEYS.writingAgent.model).toBe(SETTINGS_KEYS.LLM_WRITING_AGENT_MODEL)
    expect(MODEL_PARAM_KEYS.writingAgent.temperature).toBe(
      SETTINGS_KEYS.LLM_WRITING_AGENT_TEMPERATURE
    )
    expect(maxTokensRange('writingAgent')).toEqual([1024, 131072])
  })
})
