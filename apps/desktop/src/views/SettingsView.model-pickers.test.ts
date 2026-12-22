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
      '',
    ])

    await openTab('RAG Params')
    expect(screen.getByRole('combobox', { name: 'model' })).toHaveValue('openai/rag-remote')

    await openTab('Ayuda')
    expect(screen.getByRole('combobox', { name: 'Modelo' })).toHaveValue('openai/help-remote')
  })

  it('offers the S6 suggestions first on an empty dropdown, then the rest', async () => {
    // Pinned to OpenRouter with the URL set: both catalogs load and the
    // OpenRouter suggestions still lead the merged list.
    backend(baseStored({ openai_compatible_base_url: CUSTOM_URL, general_provider: 'openrouter' }))
    await renderLoadedSettingsView()

    await fireEvent.focus(generalBox())
    await waitFor(() => expect(screen.getByRole('listbox')).toBeInTheDocument())

    // Every row carries its provenance badge; the OpenRouter suggestions
    // still lead the merged list.
    const names = screen.getAllByRole('option').map((option) => option.textContent?.trim() ?? '')
    for (const id of [
      'openai/gpt-6-luna · 1024k',
      'anthropic/claude-haiku-5.5 · 195k',
      'google/gemini-2.5-flash-lite · 1024k',
      'z-ai/glm-5.3-flash · 128k',
      'minimax/minimax-m3.1-flash · 128k',
    ]) {
      expect(
        names.slice(0, 5).some((name) => name.includes(id) && name.includes('OpenRouter'))
      ).toBe(true)
    }
    expect(names.some((name) => name.includes('acme/server-2'))).toBe(true)
    // The custom rows carry their own badge even when OpenRouter leads.
    expect(
      names.some((name) => name.includes('acme/server-2') && name.includes('Servidor propio'))
    ).toBe(true)
  })

  it('searches the full catalog once the user types', async () => {
    backend(baseStored())
    await renderLoadedSettingsView()

    await chooseModel(generalBox(), 'server-2')

    expect(generalBox().value).toBe('acme/server-2')
  })

  it.runIf(LOCAL_ML)(
    'switching to local shows the engine id editable and back keeps the draft',
    async () => {
      backend(baseStored({ llm_ocr_correction_model: REMOTE_OCR }))
      await renderLoadedSettingsView()
      expect(generalBox()).toHaveValue(REMOTE_GENERAL)

      await openTab('Motores')
      const llmGroup = screen.getByRole('radiogroup', { name: 'Modo LLM' })
      await fireEvent.click(within(llmGroup).getByRole('radio', { name: 'Local' }))

      await openTab('APIs remotas')
      // ENT-004b: the field stays a merged picker; the local engine id is
      // the shown value and remote rows stay one keystroke away.
      await waitFor(() => expect(generalBox()).toHaveValue('gemma-4-local'))
      expect(generalBox()).toBeEnabled()

      await openTab('Model Params')
      const ocr = (screen.getAllByRole('combobox', { name: 'model' }) as HTMLInputElement[])[0]!
      expect(ocr.value).toBe('qwen-2.5-local')

      // Choosing a remote row from the local view writes the provider pin
      // and the slot together, still unsaved.
      await openTab('APIs remotas')
      await chooseModel(generalBox(), 'luna')
      expect(generalBox().value).toBe('openai/gpt-6-luna')

      // Back to OpenRouter mode: the draft (pin + slot) persists.
      await openTab('Motores')
      await fireEvent.click(
        within(screen.getByRole('radiogroup', { name: 'Modo LLM' })).getByRole('radio', {
          name: 'OpenRouter',
        })
      )
      await openTab('APIs remotas')
      expect(generalBox()).toHaveValue('openai/gpt-6-luna')

      expect(settingsSetMock).not.toHaveBeenCalled()
    }
  )

  it('the URL no longer swaps the slot: picking writes provider and slot together', async () => {
    backend(
      baseStored({
        openai_compatible_base_url: CUSTOM_URL,
        openrouter_model_custom_server: CUSTOM_GENERAL,
      })
    )
    await renderLoadedSettingsView()

    // Reload lands on the custom slot through the legacy route (no pin yet).
    expect(generalBox()).toHaveValue(CUSTOM_GENERAL)

    // Picking an OpenRouter row writes the pin and the slot together.
    await fireEvent.focus(generalBox())
    await waitFor(() => expect(screen.getByRole('listbox')).toBeInTheDocument())
    const openrouterRow = screen
      .getAllByRole('option')
      .find(
        (option) =>
          (option.textContent ?? '').includes('openai/gpt-6-luna') &&
          (option.textContent ?? '').includes('OpenRouter')
      )
    expect(openrouterRow).toBeDefined()
    await fireEvent.click(openrouterRow!)
    expect(generalBox()).toHaveValue('openai/gpt-6-luna')

    // With the pin written, editing the URL no longer swaps the slot.
    const url = screen.getByRole('textbox', { name: /Servidor OpenAI-compatible/i })
    await fireEvent.input(url, { target: { value: '' } })
    expect(generalBox()).toHaveValue('openai/gpt-6-luna')
    await fireEvent.input(url, { target: { value: CUSTOM_URL } })
    expect(generalBox()).toHaveValue('openai/gpt-6-luna')

    await fireEvent.click(screen.getByRole('button', { name: 'Guardar cambios' }))
    await waitFor(() =>
      expect(settingsSetMock).toHaveBeenCalledWith('general_provider', 'openrouter')
    )
    expect(settingsSetMock).toHaveBeenCalledWith('openrouter_model', 'openai/gpt-6-luna')
    // The custom slot persists untouched.
    expect(settingsSetMock).toHaveBeenCalledWith('openrouter_model_custom_server', CUSTOM_GENERAL)
  })

  it('save writes the picked provider with both slots without clearing the other', async () => {
    backend(
      baseStored({
        openai_compatible_base_url: CUSTOM_URL,
        openrouter_model_custom_server: CUSTOM_GENERAL,
        llm_ocr_correction_model: REMOTE_OCR,
        llm_ocr_correction_model_custom_server: 'acme/server-2',
      })
    )
    await renderLoadedSettingsView()

    // Reload lands on the custom slot through the legacy route.
    expect(generalBox()).toHaveValue(CUSTOM_GENERAL)

    // Edit the OpenRouter slot: pick its row from the merged list.
    await fireEvent.focus(generalBox())
    await waitFor(() => expect(screen.getByRole('listbox')).toBeInTheDocument())
    const openrouterRow = screen
      .getAllByRole('option')
      .find(
        (option) =>
          (option.textContent ?? '').includes('openai/gpt-remote') &&
          (option.textContent ?? '').includes('OpenRouter')
      )
    expect(openrouterRow).toBeDefined()
    await fireEvent.click(openrouterRow!)
    expect(generalBox()).toHaveValue(REMOTE_GENERAL)

    await fireEvent.click(screen.getByRole('button', { name: 'Guardar cambios' }))

    // The pick wrote the provider pin and the OpenRouter slot together.
    await waitFor(() =>
      expect(settingsSetMock).toHaveBeenCalledWith('general_provider', 'openrouter')
    )
    expect(settingsSetMock).toHaveBeenCalledWith('openrouter_model', REMOTE_GENERAL)
    // The untouched OpenRouter flow slot persists as stored.
    expect(settingsSetMock).toHaveBeenCalledWith('llm_ocr_correction_model', REMOTE_OCR)
    expect(settingsSetMock).toHaveBeenCalledWith(
      'llm_ocr_correction_model_custom_server',
      'acme/server-2'
    )
    // The custom general slot persists untouched.
    expect(settingsSetMock).toHaveBeenCalledWith('openrouter_model_custom_server', CUSTOM_GENERAL)
  })

  it('a lone custom model fills the empty slot when OpenRouter is off', async () => {
    backend(
      baseStored({
        openai_compatible_base_url: CUSTOM_URL,
        openrouter_enabled: '0',
      }),
      {
        catalog: [{ id: 'solo/unico', name: 'Único', context_length: 8000 }],
      }
    )
    await renderLoadedSettingsView()

    // Only the custom catalog is listed, with a single row: it adopts the
    // slot and the provider together.
    await waitFor(() => expect(generalBox()).toHaveValue('solo/unico'))

    await fireEvent.click(screen.getByRole('button', { name: 'Guardar cambios' }))
    await waitFor(() =>
      expect(settingsSetMock).toHaveBeenCalledWith('openrouter_model_custom_server', 'solo/unico')
    )
    expect(settingsSetMock).toHaveBeenCalledWith('general_provider', 'custom')
    expect(settingsSetMock).toHaveBeenCalledWith('openrouter_model', REMOTE_GENERAL)
  })

  it('clears the schema model within the custom server without changing its OpenRouter slot', async () => {
    backend(
      baseStored({
        openai_compatible_base_url: CUSTOM_URL,
        schema_provider: 'custom',
        llm_schema_model: REMOTE_OCR,
        llm_schema_model_custom_server: 'acme/server-2',
      })
    )
    await renderLoadedSettingsView()
    await openTab('Model Params')
    const schema = screen.getByPlaceholderText('El modelo general')
    expect(schema).toHaveValue('acme/server-2')
    await fireEvent.input(schema, { target: { value: '' } })
    await fireEvent.click(await screen.findByRole('option', { name: /El modelo general/ }))
    await fireEvent.click(screen.getByRole('button', { name: 'Guardar cambios' }))
    await waitFor(() => expect(settingsSetMock).toHaveBeenCalledWith('schema_provider', 'custom'))
    expect(settingsSetMock).toHaveBeenCalledWith('llm_schema_model_custom_server', '')
    expect(settingsSetMock).toHaveBeenCalledWith('llm_schema_model', REMOTE_OCR)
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
        'Esquemas',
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

  it.runIf(LOCAL_ML)(
    'a catalog failure reports the error but the local engine stays eligible',
    async () => {
      backend(baseStored({ openai_compatible_base_url: CUSTOM_URL }), {
        catalogError: 'catalog_unreachable: connection refused',
      })
      await renderLoadedSettingsView()

      // Both remote catalogs failed, so the error is loud; the field stays
      // usable because the local engine answered.
      expect(
        screen.getByText(/No se pudo cargar el catálogo: catalog_unreachable: connection refused/)
      ).toBeInTheDocument()
      await waitFor(() => expect(generalBox()).toBeEnabled())

      await fireEvent.focus(generalBox())
      await waitFor(() => expect(screen.getByRole('listbox')).toBeInTheDocument())
      const localRow = screen
        .getAllByRole('option')
        .find((option) => (option.textContent ?? '').includes('gemma-4-local'))
      expect(localRow?.textContent).toContain('Local')
      await fireEvent.click(localRow!)

      await fireEvent.click(screen.getByRole('button', { name: 'Guardar cambios' }))
      await waitFor(() => expect(settingsSetMock).toHaveBeenCalledWith('general_provider', 'local'))
    }
  )

  it.runIf(!LOCAL_ML)('a catalog failure disables the field when no source answers', async () => {
    backend(baseStored({ openai_compatible_base_url: CUSTOM_URL }), {
      catalogError: 'catalog_unreachable: connection refused',
    })
    await renderLoadedSettingsView()

    expect(
      screen.getByText(/No se pudo cargar el catálogo: catalog_unreachable: connection refused/)
    ).toBeInTheDocument()
    expect(generalBox()).toBeDisabled()
  })

  it('rag follows its provider pin; help answers locally but keeps the OpenRouter picker', async () => {
    backend(
      baseStored({
        openai_compatible_base_url: CUSTOM_URL,
        rag_model: 'openai/rag-remote',
        help_model: 'openai/help-remote',
        rag_provider: 'custom',
        rag_model_custom_server: 'acme/rag-server',
      })
    )
    await renderLoadedSettingsView()

    // The rag pin selects the custom slot, even though the legacy rule
    // would keep it on OpenRouter.
    await openTab('RAG Params')
    expect(screen.getByRole('combobox', { name: 'model' })).toHaveValue('acme/rag-server')

    await openTab('Ayuda')
    expect(screen.getByRole('combobox', { name: 'Modelo' })).toHaveValue('openai/help-remote')
  })

  it.runIf(LOCAL_ML)('rag shows the engine id in local mode and help stays read-only', async () => {
    backend(
      baseStored({
        llm_mode: 'local',
        rag_model: 'openai/rag-remote',
        help_model: 'openai/help-remote',
      })
    )
    await renderLoadedSettingsView()

    await openTab('RAG Params')
    await waitFor(() =>
      expect(screen.getByRole('combobox', { name: 'model' })).toHaveValue('gemma-4-local')
    )

    await openTab('Ayuda')
    expect(screen.queryByRole('combobox', { name: 'Modelo' })).toBeNull()
    expect(screen.getByText('gemma-4-local')).toBeInTheDocument()
  })

  it.runIf(!LOCAL_ML)('Lite never offers the local engine', async () => {
    backend(baseStored({ openai_compatible_base_url: CUSTOM_URL }))
    await renderLoadedSettingsView()

    await fireEvent.focus(generalBox())
    await waitFor(() => expect(screen.getByRole('listbox')).toBeInTheDocument())
    const names = screen.getAllByRole('option').map((option) => option.textContent ?? '')
    expect(names.some((name) => name.includes('Local'))).toBe(false)
    expect(invokeMock.mock.calls.some(([command]) => command === 'llm_local_model_ids')).toBe(false)
  })
})

describe('SettingsView provider coexistence (ENT-004b)', () => {
  it('disabling the custom server keeps its URL and models, writing only the switch', async () => {
    backend(
      baseStored({
        openai_compatible_base_url: CUSTOM_URL,
        openrouter_model_custom_server: CUSTOM_GENERAL,
      })
    )
    await renderLoadedSettingsView()

    expect(generalBox()).toHaveValue(CUSTOM_GENERAL)

    // Two independent provider blocks: OpenRouter first, the custom server second.
    const switches = screen.getAllByRole('checkbox', { name: /Usar este proveedor/ })
    expect(switches).toHaveLength(2)
    await fireEvent.click(switches[1]!)

    // Disabling never clears: the slot the picker shows is untouched.
    expect(generalBox()).toHaveValue(CUSTOM_GENERAL)

    await fireEvent.click(screen.getByRole('button', { name: 'Guardar cambios' }))
    await waitFor(() =>
      expect(settingsSetMock).toHaveBeenCalledWith('openai_compatible_enabled', '0')
    )
    expect(settingsSetMock).toHaveBeenCalledWith('openai_compatible_base_url', CUSTOM_URL)
    expect(settingsSetMock).toHaveBeenCalledWith('openrouter_model_custom_server', CUSTOM_GENERAL)
  })

  it('disabling OpenRouter keeps its key and models, writing only the switch', async () => {
    backend(baseStored())
    await renderLoadedSettingsView()

    const switches = screen.getAllByRole('checkbox', { name: /Usar este proveedor/ })
    await fireEvent.click(switches[0]!)

    await fireEvent.click(screen.getByRole('button', { name: 'Guardar cambios' }))
    await waitFor(() => expect(settingsSetMock).toHaveBeenCalledWith('openrouter_enabled', '0'))
    expect(settingsSetMock).toHaveBeenCalledWith('openrouter_model', REMOTE_GENERAL)
  })

  it('two flows use different providers in the same run', async () => {
    backend(
      baseStored({
        openai_compatible_base_url: CUSTOM_URL,
        llm_ocr_correction_model: REMOTE_OCR,
      })
    )
    await renderLoadedSettingsView()
    await openTab('Model Params')

    const flows = screen.getAllByRole('combobox', { name: 'model' }) as HTMLInputElement[]
    // OCR correction takes the custom row that leads its merged list.
    await fireEvent.input(flows[0]!, { target: { value: 'server-2' } })
    await waitFor(() => expect(screen.getByRole('listbox')).toBeInTheDocument())
    await fireEvent.keyDown(flows[0]!, { key: 'Enter' })
    expect(flows[0]!.value).toBe('acme/server-2')

    // Summary takes an OpenRouter row instead.
    await fireEvent.focus(flows[1]!)
    await waitFor(() => expect(screen.getByRole('listbox')).toBeInTheDocument())
    const openrouterRow = screen
      .getAllByRole('option')
      .find(
        (option) =>
          (option.textContent ?? '').includes('openai/gpt-remote') &&
          (option.textContent ?? '').includes('OpenRouter')
      )
    expect(openrouterRow).toBeDefined()
    await fireEvent.click(openrouterRow!)
    expect(flows[1]!.value).toBe(REMOTE_GENERAL)

    await fireEvent.click(screen.getByRole('button', { name: 'Guardar cambios' }))
    await waitFor(() =>
      expect(settingsSetMock).toHaveBeenCalledWith('ocrCorrection_provider', 'custom')
    )
    expect(settingsSetMock).toHaveBeenCalledWith(
      'llm_ocr_correction_model_custom_server',
      'acme/server-2'
    )
    expect(settingsSetMock).toHaveBeenCalledWith('summary_provider', 'openrouter')
    expect(settingsSetMock).toHaveBeenCalledWith('llm_summary_model', REMOTE_GENERAL)
  })

  it('a help pick survives the global save and a reload', async () => {
    const stored = baseStored({
      openai_compatible_base_url: CUSTOM_URL,
      help_provider: 'openrouter',
      help_model: 'vendor/help-model',
    })
    backend(stored)
    // The bulk-read mock lives in the sibling describe's beforeEach, so a
    // filtered run would load nothing: answer it from the per-key backend.
    settingsGetManyMock.mockImplementation(async (keys: string[]) => {
      const out: Record<string, string | null> = {}
      for (const key of keys) out[key] = await settingsGetMock(key)
      return out
    })
    // Same for the local-model probes: without a resolved value the load
    // throws on `undefined.catch` and the save button never enables.
    llmLocalModelInfoMock.mockReset().mockResolvedValue(null)
    embeddingLocalModelInfoMock.mockReset().mockResolvedValue(null)
    rerankerLocalModelInfoMock.mockReset().mockResolvedValue(null)
    settingsSetMock.mockReset().mockResolvedValue(undefined)
    // Split the catalogs per provider: the custom server alone lists the
    // Help row, so typing it can only match the custom slot. The shared
    // `backend()` answers both catalogs identically, where the OpenRouter
    // row always wins and the custom path stays unexercised.
    invokeMock.mockImplementation(async (command: string, args?: Record<string, string>) => {
      if (command === 'llm_model_catalog') {
        if (args?.source === 'custom') {
          if (!args?.baseUrl?.trim())
            throw new Error('catalog_unreachable: the custom server URL is empty')
          return [{ id: 'acme/help-9', name: 'Help 9', context_length: 32768 }]
        }
        return catalog()
      }
      if (command === 'llm_local_model_ids') return { ...LOCAL_IDS }
      return undefined
    })
    const first = render(SettingsView)
    await waitFor(() =>
      expect(screen.getByRole('button', { name: 'Guardar cambios' })).toBeEnabled()
    )

    await openTab('Ayuda')
    const helpBox = screen.getByRole('combobox', { name: 'Modelo' }) as HTMLInputElement
    expect(helpBox).toHaveValue('vendor/help-model')
    // Scope the write assertions to this test: earlier tests saved already.
    settingsSetMock.mockClear()

    // Pick the custom-server row: a draft until the global save lands.
    await fireEvent.focus(helpBox)
    await waitFor(() => expect(screen.getByRole('listbox')).toBeInTheDocument())
    await fireEvent.input(helpBox, { target: { value: 'help-9' } })
    await fireEvent.keyDown(helpBox, { key: 'Enter' })
    expect(helpBox.value).toBe('acme/help-9')
    // One persistence path: the pick alone writes nothing.
    expect(settingsSetMock).not.toHaveBeenCalled()

    await fireEvent.click(screen.getByRole('button', { name: 'Guardar cambios' }))
    await waitFor(() => expect(settingsSetMock).toHaveBeenCalledWith('help_provider', 'custom'))
    expect(settingsSetMock).toHaveBeenCalledWith('help_model_custom_server', 'acme/help-9')
    // The OpenRouter slot persists untouched.
    expect(settingsSetMock).toHaveBeenCalledWith('help_model', 'vendor/help-model')
    // No stale snapshot overwrite: the load-time pin never comes back.
    expect(settingsSetMock).not.toHaveBeenCalledWith('help_provider', 'openrouter')

    // Reopening with the saved rows shows the pick, not the stale snapshot.
    for (const [key, value] of settingsSetMock.mock.calls) stored[key as string] = value as string
    settingsSetMock.mockClear()
    first.unmount()
    backend(stored)
    await renderLoadedSettingsView()

    await openTab('Ayuda')
    await waitFor(() =>
      expect(screen.getByRole('combobox', { name: 'Modelo' })).toHaveValue('acme/help-9')
    )
  })
})
