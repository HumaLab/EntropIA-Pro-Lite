import { fireEvent, render, screen, waitFor, within } from '@testing-library/svelte'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import SettingsView from './SettingsView.svelte'
import { locale } from '$lib/i18n'
import { LOCAL_ML } from '$lib/capabilities'
import type { ModelInfo } from '$lib/settings'
import { requestSettingsTab } from '$lib/settings-tab-request'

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
  llmLocalModelInfoMock,
  embeddingLocalModelInfoMock,
  rerankerLocalModelInfoMock,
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
  llmLocalModelInfoMock: vi.fn(),
  embeddingLocalModelInfoMock: vi.fn(),
  rerankerLocalModelInfoMock: vi.fn(),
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
  llmLocalModelInfo: llmLocalModelInfoMock,
  llmOpenModelsDir: vi.fn(),
  llmDownloadModel: vi.fn(),
}))

vi.mock('$lib/embeddings', () => ({
  embeddingLocalModelInfo: embeddingLocalModelInfoMock,
  embeddingOpenModelsDir: vi.fn(),
  embeddingDownloadModel: vi.fn(),
}))

vi.mock('$lib/reranker', () => ({
  rerankerLocalModelInfo: rerankerLocalModelInfoMock,
  rerankerOpenModelsDir: vi.fn(),
  rerankerDownloadModel: vi.fn(),
}))

const { aliasesListMock } = vi.hoisted(() => ({ aliasesListMock: vi.fn() }))

vi.mock('$lib/db', () => ({
  getStore: () => ({
    entityAliases: {
      list: aliasesListMock,
      upsert: vi.fn(),
      delete: vi.fn(),
    },
  }),
}))

const REMOTE_GENERAL = 'openai/gpt-remote'
const REMOTE_OCR = 'openai/ocr-remote'
const CUSTOM_GENERAL = 'acme/server-1'
const CUSTOM_URL = 'http://127.0.0.1:11434'

/** The catalog the pickers read: every S6 suggestion plus custom-server ids. */
function catalog(): ModelInfo[] {
  return [
    { id: 'openai/gpt-6-luna', name: 'GPT Luna', context_length: 1048576 },
    { id: 'anthropic/claude-haiku-5.5', name: 'Claude Haiku', context_length: 200000 },
    { id: 'google/gemini-2.5-flash-lite', name: 'Gemini Flash Lite', context_length: 1048576 },
    { id: 'z-ai/glm-5.3-flash', name: 'GLM Flash', context_length: 131072 },
    { id: 'minimax/minimax-m3.1-flash', name: 'Minimax Flash', context_length: 131072 },
    { id: 'qwen/qwen-2.5-7b', name: 'Qwen 2.5 7B', context_length: 32768 },
    { id: REMOTE_GENERAL, name: 'Remote', context_length: 200000 },
    { id: REMOTE_OCR, name: 'OCR Remote', context_length: 200000 },
    { id: CUSTOM_GENERAL, name: 'Server 1', context_length: 8000 },
    { id: 'acme/server-2', name: 'Server 2', context_length: 8000 },
  ]
}

const LOCAL_IDS = { generation: 'gemma-4-local', ocrCorrection: 'qwen-2.5-local' }

function backend(
  stored: Record<string, string>,
  opts: { catalog?: ModelInfo[]; catalogError?: string } = {}
) {
  settingsGetMock.mockImplementation(async (key: string) => stored[key] ?? null)
  settingsGetAllMock.mockResolvedValue(
    Object.entries(stored).map(([key, value]) => ({ key, value }))
  )
  invokeMock.mockImplementation(async (command: string, args?: Record<string, string>) => {
    if (command === 'llm_model_catalog') {
      if (opts.catalogError) throw new Error(opts.catalogError)
      // Like the backend: a custom catalog is read from the URL it is given.
      if (args?.source === 'custom' && !args?.baseUrl?.trim()) {
        throw new Error('catalog_unreachable: the custom server URL is empty')
      }
      return opts.catalog ?? catalog()
    }
    if (command === 'llm_local_model_ids') return { ...LOCAL_IDS }
    return undefined
  })
}

function baseStored(extra: Record<string, string> = {}): Record<string, string> {
  return {
    openrouter_api_key: 'sk-or-v1-test-key',
    language: 'es',
    llm_mode: 'openrouter',
    openrouter_model: REMOTE_GENERAL,
    ...extra,
  }
}

async function openTab(name: string) {
  await fireEvent.click(await screen.findByRole('tab', { name }))
}

async function renderLoadedSettingsView() {
  render(SettingsView)
  await waitFor(() => expect(screen.getByRole('button', { name: 'Guardar cambios' })).toBeEnabled())
}

async function chooseModel(box: HTMLElement, query: string) {
  const input = box as HTMLInputElement
  await waitFor(() => expect(input).toBeEnabled())
  await fireEvent.input(input, { target: { value: query } })
  await fireEvent.keyDown(input, { key: 'Enter' })
}

function generalBox(): HTMLInputElement {
  return screen.getByRole('combobox', { name: 'Modelo generativo' }) as HTMLInputElement
}

beforeEach(() => {
  requestSettingsTab('api')
})

describe('SettingsView model pickers across engines (S8)', () => {
  beforeEach(() => {
    locale.set('es')
    invokeMock.mockReset()
    settingsGetMock.mockReset()
    settingsGetAllMock.mockReset().mockResolvedValue([])
    // S2: the view reads its settings through one bulk call; answer it from
    // the same per-key backend `backend()` installs on `settingsGetMock`.
    settingsGetManyMock.mockReset().mockImplementation(async (keys: string[]) => {
      const out: Record<string, string | null> = {}
      for (const key of keys) out[key] = await settingsGetMock(key)
      return out
    })
    settingsSetMock.mockReset().mockResolvedValue(undefined)
    settingsDeleteMock.mockReset().mockResolvedValue(undefined)
    testOpenrouterConnectionMock.mockReset()
    testAssemblyaiConnectionMock.mockReset().mockResolvedValue(undefined)
    testGlmOcrConnectionMock.mockReset().mockResolvedValue(undefined)
    verifyZoteroKeyMock.mockReset().mockResolvedValue({ state: 'invalid_key' })
    llmLocalModelInfoMock.mockReset().mockResolvedValue(null)
    embeddingLocalModelInfoMock.mockReset().mockResolvedValue(null)
    rerankerLocalModelInfoMock.mockReset().mockResolvedValue(null)
    aliasesListMock.mockReset().mockResolvedValue([])
  })

  it('shows the OpenRouter slot of every field under the remote engine', async () => {
    backend(
      baseStored({
        llm_ocr_correction_model: REMOTE_OCR,
        rag_model: 'openai/rag-remote',
        help_model: 'openai/help-remote',
      })
    )
    await renderLoadedSettingsView()

    expect(generalBox()).toHaveValue(REMOTE_GENERAL)

    await openTab('Model Params')
    const flows = screen.getAllByRole('combobox', { name: 'model' }) as HTMLInputElement[]
    expect(flows.map((input) => input.value)).toEqual([
      REMOTE_OCR,
      REMOTE_GENERAL,
      REMOTE_GENERAL,
      REMOTE_GENERAL,
      'anthropic/claude-sonnet-5.5',
    ])

    await openTab('RAG Params')
    expect(screen.getByRole('combobox', { name: 'model' })).toHaveValue('openai/rag-remote')

    await openTab('Ayuda')
    expect(screen.getByRole('combobox', { name: 'Modelo' })).toHaveValue('openai/help-remote')
  })

  it('offers the S6 suggestions first on an empty dropdown, then the rest', async () => {
    backend(baseStored())
    await renderLoadedSettingsView()

    await fireEvent.focus(generalBox())
    await waitFor(() => expect(screen.getByRole('listbox')).toBeInTheDocument())

    const names = screen.getAllByRole('option').map((option) => option.textContent?.trim() ?? '')
    expect(names.slice(0, 5)).toEqual([
      'openai/gpt-6-luna · 1024k',
      'anthropic/claude-haiku-5.5 · 195k',
      'google/gemini-2.5-flash-lite · 1024k',
      'z-ai/glm-5.3-flash · 128k',
      'minimax/minimax-m3.1-flash · 128k',
    ])
    expect(names[names.length - 1]).toContain('acme/server-2')
  })

  it('searches the full catalog once the user types', async () => {
    backend(baseStored())
    await renderLoadedSettingsView()

    await chooseModel(generalBox(), 'server-2')

    expect(generalBox().value).toBe('acme/server-2')
  })

  it.runIf(LOCAL_ML)(
    'switching to local shows the local ids and back restores the OpenRouter values',
    async () => {
      backend(baseStored({ llm_ocr_correction_model: REMOTE_OCR }))
      await renderLoadedSettingsView()
      expect(generalBox()).toHaveValue(REMOTE_GENERAL)

      await openTab('Motores')
      const llmGroup = screen.getByRole('radiogroup', { name: 'Modo LLM' })
      await fireEvent.click(within(llmGroup).getByRole('radio', { name: 'Local' }))

      await openTab('APIs remotas')
      // The general field is read-only now: Gemma, not the remote id.
      expect(screen.queryByRole('combobox', { name: 'Modelo generativo' })).toBeNull()
      expect(screen.getByText('gemma-4-local')).toBeInTheDocument()
      expect(screen.queryByText(REMOTE_GENERAL)).toBeNull()

      await openTab('Model Params')
      expect(screen.getByText('qwen-2.5-local')).toBeInTheDocument()

      // Back to OpenRouter: the stored values return, nothing incompatible lingers.
      await openTab('Motores')
      await fireEvent.click(
        within(screen.getByRole('radiogroup', { name: 'Modo LLM' })).getByRole('radio', {
          name: 'OpenRouter',
        })
      )
      await openTab('APIs remotas')
      expect(generalBox()).toHaveValue(REMOTE_GENERAL)

      await openTab('Model Params')
      expect(
        (screen.getAllByRole('combobox', { name: 'model' }) as HTMLInputElement[])[0]!.value
      ).toBe(REMOTE_OCR)
      expect(settingsSetMock).not.toHaveBeenCalled()
    }
  )

  it('openrouter ↔ custom swaps the shown slot without losing either', async () => {
    backend(
      baseStored({
        openai_compatible_base_url: CUSTOM_URL,
        openrouter_model_custom_server: CUSTOM_GENERAL,
      })
    )
    await renderLoadedSettingsView()

    // Reload lands on the custom slot.
    expect(generalBox()).toHaveValue(CUSTOM_GENERAL)

    // Dropping the URL shows the OpenRouter slot, untouched.
    const url = screen.getByLabelText(/Servidor OpenAI-compatible/i)
    await fireEvent.input(url, { target: { value: '' } })
    expect(generalBox()).toHaveValue(REMOTE_GENERAL)

    // Setting it again brings the custom slot back.
    await fireEvent.input(url, { target: { value: CUSTOM_URL } })
    expect(generalBox()).toHaveValue(CUSTOM_GENERAL)
  })

  it('save writes both slots without clearing the other', async () => {
    backend(
      baseStored({
        openai_compatible_base_url: CUSTOM_URL,
        openrouter_model_custom_server: CUSTOM_GENERAL,
        llm_ocr_correction_model: REMOTE_OCR,
        llm_ocr_correction_model_custom_server: 'acme/server-2',
      })
    )
    await renderLoadedSettingsView()

    // Edit the OpenRouter slot: clear the URL first so the picker shows it.
    await fireEvent.input(screen.getByLabelText(/Servidor OpenAI-compatible/i), {
      target: { value: '' },
    })
    await chooseModel(generalBox(), 'gpt-6-luna')

    // Edit the custom slot: set the URL again.
    await fireEvent.input(screen.getByLabelText(/Servidor OpenAI-compatible/i), {
      target: { value: CUSTOM_URL },
    })
    expect(generalBox()).toHaveValue(CUSTOM_GENERAL)
    await chooseModel(generalBox(), 'server-2')

    await fireEvent.click(screen.getByRole('button', { name: 'Guardar cambios' }))

    await waitFor(() =>
      expect(settingsSetMock).toHaveBeenCalledWith('openrouter_model', 'openai/gpt-6-luna')
    )
    expect(settingsSetMock).toHaveBeenCalledWith('openrouter_model_custom_server', 'acme/server-2')
    // The untouched OpenRouter flow slot persists as stored.
    expect(settingsSetMock).toHaveBeenCalledWith('llm_ocr_correction_model', REMOTE_OCR)
    expect(settingsSetMock).toHaveBeenCalledWith(
      'llm_ocr_correction_model_custom_server',
      'acme/server-2'
    )
  })

  it('a custom server with a single model fills the empty slot itself', async () => {
    backend(baseStored({ openai_compatible_base_url: CUSTOM_URL }), {
      catalog: [{ id: 'solo/unico', name: 'Único', context_length: 8000 }],
    })
    await renderLoadedSettingsView()

    await waitFor(() => expect(generalBox()).toHaveValue('solo/unico'))

    await fireEvent.click(screen.getByRole('button', { name: 'Guardar cambios' }))
    await waitFor(() =>
      expect(settingsSetMock).toHaveBeenCalledWith('openrouter_model_custom_server', 'solo/unico')
    )
    expect(settingsSetMock).toHaveBeenCalledWith('openrouter_model', REMOTE_GENERAL)
  })

  it('titles every Model Params card in the interface language', async () => {
    backend(baseStored())
    await renderLoadedSettingsView()
    await openTab('Model Params')

    expect(screen.getAllByRole('heading', { level: 3 }).map((h) => h.textContent?.trim())).toEqual(
      expect.arrayContaining([
        'Corrección OCR',
        'Resumen',
        'Entidades (NER)',
        'Tripletas',
        'Agente de escritura',
      ])
    )
    expect(screen.queryByRole('heading', { name: 'Writing agent' })).toBeNull()
  })

  it('asks the custom server catalog at the configured URL', async () => {
    backend(baseStored({ openai_compatible_base_url: CUSTOM_URL }))
    await renderLoadedSettingsView()

    await waitFor(() =>
      expect(invokeMock).toHaveBeenCalledWith('llm_model_catalog', {
        source: 'custom',
        baseUrl: CUSTOM_URL,
      })
    )
    expect(screen.queryByText(/the custom server URL is empty/)).toBeNull()
  })

  it('a stored custom model missing from the catalog warns and is kept', async () => {
    backend(
      baseStored({
        openai_compatible_base_url: CUSTOM_URL,
        openrouter_model_custom_server: 'viejo/ausente',
      }),
      {
        catalog: [{ id: 'acme/server-2', name: 'Server 2', context_length: 8000 }],
      }
    )
    await renderLoadedSettingsView()

    expect(
      screen.getByText('«viejo/ausente» no está en el catálogo: se mantiene hasta que elijas otro.')
    ).toBeInTheDocument()
    expect(generalBox()).toHaveValue('viejo/ausente')

    await fireEvent.click(screen.getByRole('button', { name: 'Guardar cambios' }))
    await waitFor(() =>
      expect(settingsSetMock).toHaveBeenCalledWith(
        'openrouter_model_custom_server',
        'viejo/ausente'
      )
    )
  })

  it('a catalog failure reports the error and disables new selection', async () => {
    backend(baseStored({ openai_compatible_base_url: CUSTOM_URL }), {
      catalogError: 'catalog_unreachable: connection refused',
    })
    await renderLoadedSettingsView()

    expect(
      screen.getByText(/No se pudo cargar el catálogo: catalog_unreachable: connection refused/)
    ).toBeInTheDocument()
    expect(generalBox()).toBeDisabled()
  })

  it('rag and help never route to the custom server', async () => {
    backend(
      baseStored({
        openai_compatible_base_url: CUSTOM_URL,
        rag_model: 'openai/rag-remote',
        help_model: 'openai/help-remote',
      })
    )
    await renderLoadedSettingsView()

    await openTab('RAG Params')
    expect(screen.getByRole('combobox', { name: 'model' })).toHaveValue('openai/rag-remote')

    await openTab('Ayuda')
    expect(screen.getByRole('combobox', { name: 'Modelo' })).toHaveValue('openai/help-remote')
  })

  it.runIf(LOCAL_ML)('rag and help follow the local engine read-only', async () => {
    backend(
      baseStored({
        llm_mode: 'local',
        rag_model: 'openai/rag-remote',
        help_model: 'openai/help-remote',
      })
    )
    await renderLoadedSettingsView()

    await openTab('RAG Params')
    expect(screen.queryByRole('combobox', { name: 'model' })).toBeNull()
    expect(screen.getByText('gemma-4-local')).toBeInTheDocument()

    await openTab('Ayuda')
    expect(screen.queryByRole('combobox', { name: 'Modelo' })).toBeNull()
  })
})
