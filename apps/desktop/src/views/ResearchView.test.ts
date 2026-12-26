/** @vitest-environment jsdom */

import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/svelte'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { locale } from '$lib/i18n'

const { invokeMock, navigateMock, forgetResearchMock } = vi.hoisted(() => ({
  invokeMock: vi.fn(),
  navigateMock: vi.fn(),
  forgetResearchMock: vi.fn(),
}))

vi.mock('@tauri-apps/api/core', () => ({
  invoke: invokeMock,
}))

vi.mock('$lib/pane-context', () => ({
  getNavigation: () => ({
    navigate: navigateMock,
  }),
  getPaneId: () => 'pane-test',
}))

vi.mock('$lib/workspace', () => ({
  workspace: {
    forgetResearch: forgetResearchMock,
  },
}))

vi.mock('@entropia/ui', async () => {
  const actual = await vi.importActual<typeof import('@entropia/ui')>('@entropia/ui')
  const MockButton = (await import('./__mocks__/MockButton.svelte')).default
  const MockActionIcon = (await import('./__mocks__/MockActionIcon.svelte')).default
  return {
    ...actual,
    Button: MockButton,
    IconButton: MockButton,
    ActionIcon: MockActionIcon,
  }
})

import { dictate } from '$lib/dictation-test'
import ResearchView from './ResearchView.svelte'

/** The collection scope is a Disclosure, collapsed until the person opens it. */
async function openCollections() {
  await fireEvent.click(await screen.findByRole('button', { name: 'Alcance de colecciones' }))
}

function listPayload() {
  return {
    jobs: [],
    collections: [
      {
        id: 'c-conflicto',
        name: 'Conflicto SOIP 1965-66',
        items: 148,
        items_with_chunks: 12,
        chunks: 40,
      },
      { id: 'c-voces', name: 'Voces', items: 12, items_with_chunks: 7, chunks: 709 },
    ],
    modalidades: [{ id: 'general', name: 'Informe general' }],
  }
}

afterEach(() => {
  cleanup()
  vi.useRealTimers()
})

describe('ResearchView', () => {
  beforeEach(() => {
    locale.set('es')
    invokeMock.mockReset()
    invokeMock.mockImplementation(async (command: string) => {
      if (command === 'settings_get') return null
      if (command === 'llm_model_catalog') return []
      return listPayload()
    })
  })

  it('el alcance de colecciones arranca plegado y se despliega', async () => {
    render(ResearchView)
    const header = await screen.findByRole('button', { name: 'Alcance de colecciones' })
    expect(header).toHaveAttribute('aria-expanded', 'false')
    expect(screen.queryByRole('checkbox', { name: /Voces/ })).not.toBeInTheDocument()

    await fireEvent.click(header)
    expect(header).toHaveAttribute('aria-expanded', 'true')
    expect(screen.getByRole('checkbox', { name: /Voces/ })).toBeInTheDocument()
  })

  it('arranca con las colecciones que tienen material procesado', async () => {
    render(ResearchView)
    await waitFor(() => {
      expect(screen.getByText('Conflicto SOIP 1965-66')).toBeInTheDocument()
    })
    await openCollections()
    const casillas = screen.getAllByRole('checkbox') as HTMLInputElement[]
    expect(casillas.every((c) => c.checked)).toBe(true)
  })

  it('deseleccionar todo sobrevive al refresco periódico', async () => {
    vi.useFakeTimers()
    render(ResearchView)

    await vi.advanceTimersByTimeAsync(0)
    await fireEvent.click(screen.getByRole('button', { name: 'Alcance de colecciones' }))
    const casillas = () => screen.getAllByRole('checkbox') as HTMLInputElement[]
    expect(casillas().every((c) => c.checked)).toBe(true)

    // El botón alterna: con todo seleccionado, deselecciona.
    await fireEvent.click(screen.getByRole('button', { name: 'Deseleccionar todas' }))
    expect(casillas().some((c) => c.checked)).toBe(false)

    // El polling corre cada 1,5 s y antes volvía a seleccionar todo: un
    // alcance vacío que el investigador eligió es una decisión, no un estado
    // a corregir.
    await vi.advanceTimersByTimeAsync(5000)
    expect(casillas().some((c) => c.checked)).toBe(false)
  })

  it('una colección que desaparece sale de la selección', async () => {
    vi.useFakeTimers()
    render(ResearchView)
    await vi.advanceTimersByTimeAsync(0)
    await fireEvent.click(screen.getByRole('button', { name: 'Alcance de colecciones' }))
    expect(screen.getByText('2 seleccionadas')).toBeInTheDocument()

    // Another device (or another tab) deletes «Voces»: the periodic refresh
    // brings the shorter list while every remaining collection is selected.
    const [conflicto] = listPayload().collections
    invokeMock.mockImplementation(async (command: string) => {
      if (command === 'settings_get') return null
      if (command === 'llm_model_catalog') return []
      return { ...listPayload(), collections: [conflicto] }
    })
    await vi.advanceTimersByTimeAsync(5000)

    expect(screen.getByText('1 seleccionada')).toBeInTheDocument()
    expect(screen.getByRole('button', { name: 'Deseleccionar todas' })).toBeInTheDocument()
  })

  it('el botón alterna entre seleccionar y deseleccionar', async () => {
    render(ResearchView)
    await openCollections()
    await waitFor(() => {
      expect(screen.getByRole('button', { name: 'Deseleccionar todas' })).toBeInTheDocument()
    })

    await fireEvent.click(screen.getByRole('button', { name: 'Deseleccionar todas' }))
    await waitFor(() => {
      expect(screen.getByRole('button', { name: 'Seleccionar todas' })).toBeInTheDocument()
    })

    await fireEvent.click(screen.getByRole('button', { name: 'Seleccionar todas' }))
    await waitFor(() => {
      expect(screen.getByRole('button', { name: 'Deseleccionar todas' })).toBeInTheDocument()
    })
  })
})

function jobFixture() {
  return {
    id: 'job-1',
    title: 'Pregunta de prueba',
    question: 'Pregunta de prueba',
    status: 'done' as const,
    phase: 'report' as const,
    llm_calls: 5,
    max_llm_calls: 40,
    cost: null,
    max_cost: null,
    close_reason: null,
  }
}

function listPayloadWithJob() {
  return { ...listPayload(), jobs: [jobFixture()] }
}

/**
 * Regression: `back()` could land on a deleted investigation's own screen
 * once it no longer existed. Only a successful delete prunes history — a
 * rejected one leaves it alone, matching that it also leaves the job listed.
 */
describe('ResearchView job deletion', () => {
  beforeEach(() => {
    locale.set('es')
    invokeMock.mockReset()
    navigateMock.mockReset()
    forgetResearchMock.mockReset()
  })

  async function openDeleteConfirm() {
    render(ResearchView)
    await waitFor(() => {
      expect(screen.getByText('Pregunta de prueba')).toBeInTheDocument()
    })
    await fireEvent.click(screen.getByRole('button', { name: 'Borrar la investigación' }))
    expect(screen.getByRole('dialog')).toBeInTheDocument()
  }

  it('names the investigation, holds the confirm while deleting, and closes when done', async () => {
    let finishDelete: () => void = () => {}
    invokeMock.mockImplementation(async (command: string, args?: unknown) => {
      const op = (args as { request?: { op?: string } } | undefined)?.request?.op
      if (command === 'research_request' && op === 'delete') {
        return new Promise((resolve) => {
          finishDelete = () => resolve({})
        })
      }
      if (command === 'settings_get') return null
      if (command === 'llm_model_catalog') return []
      return listPayloadWithJob()
    })

    await openDeleteConfirm()
    expect(screen.getByRole('dialog')).toHaveTextContent('«Pregunta de prueba»')

    await fireEvent.click(screen.getByRole('button', { name: 'Borrar' }))
    await waitFor(() => {
      expect(screen.getByRole('button', { name: 'Borrar' })).toBeDisabled()
    })

    finishDelete()
    await waitFor(() => {
      expect(screen.queryByRole('dialog')).not.toBeInTheDocument()
    })
  })

  it('prunes history for the job once the delete succeeds', async () => {
    invokeMock.mockImplementation(async (command: string, args?: unknown) => {
      const op = (args as { request?: { op?: string } } | undefined)?.request?.op
      if (command === 'research_request' && op === 'delete') return {}
      if (command === 'settings_get') return null
      if (command === 'llm_model_catalog') return []
      return listPayloadWithJob()
    })

    await openDeleteConfirm()
    await fireEvent.click(screen.getByRole('button', { name: 'Borrar' }))

    await waitFor(() => {
      expect(forgetResearchMock).toHaveBeenCalledWith('job-1')
    })
  })

  it('does not prune history when the delete fails', async () => {
    invokeMock.mockImplementation(async (command: string, args?: unknown) => {
      const op = (args as { request?: { op?: string } } | undefined)?.request?.op
      if (command === 'research_request' && op === 'delete') {
        throw new Error('backend unavailable')
      }
      if (command === 'settings_get') return null
      if (command === 'llm_model_catalog') return []
      return listPayloadWithJob()
    })

    await openDeleteConfirm()
    await fireEvent.click(screen.getByRole('button', { name: 'Borrar' }))

    await waitFor(() => {
      expect(screen.getByText('backend unavailable')).toBeInTheDocument()
    })
    expect(forgetResearchMock).not.toHaveBeenCalled()
  })
})

describe('ResearchView alcance de la investigación', () => {
  beforeEach(() => {
    locale.set('es')
    invokeMock.mockReset()
    navigateMock.mockReset()
  })

  const LIBRARIES = [
    { libraryType: 'user', libraryId: '0', name: 'Mi biblioteca', works: 12, passages: 340 },
    { libraryType: 'group', libraryId: '77', name: 'Grupo Anales', works: 4, passages: 90 },
  ]

  /** El backend de la vista: estado de bibliotecas + create + list. */
  function backend({ libraries = LIBRARIES }: { libraries?: typeof LIBRARIES } = {}) {
    invokeMock.mockImplementation(async (command: string, args?: unknown) => {
      const request = (args as { request?: { op?: string } } | undefined)?.request
      if (command === 'bibliography_library_status') {
        return { libraries, vectorReady: true }
      }
      if (command === 'settings_get') return null
      if (command === 'llm_model_catalog') return []
      if (command === 'research_request' && request?.op === 'create') {
        return { job: jobFixture() }
      }
      return listPayload()
    })
  }

  function questionBox() {
    return screen.getByPlaceholderText('¿Qué querés investigar?') as HTMLTextAreaElement
  }

  async function writeQuestion() {
    await fireEvent.input(questionBox(), { target: { value: '¿Qué pasó en el plenario?' } })
  }

  function createCalls() {
    return invokeMock.mock.calls.filter(
      ([command, args]) =>
        command === 'research_request' &&
        (args as { request?: { op?: string } } | undefined)?.request?.op === 'create'
    )
  }

  it('grows the question from one row to six before scrolling', async () => {
    backend()
    render(ResearchView)
    await screen.findByText('Conflicto SOIP 1965-66')
    const question = questionBox()
    expect(question.rows).toBe(1)

    // jsdom does not measure text, so supply the dimensions for each line.
    question.style.cssText = 'line-height: 20px; padding: 0; border: 0'
    Object.defineProperty(question, 'scrollHeight', {
      get: () => question.value.split('\n').length * 20,
    })
    await fireEvent.input(question, { target: { value: 'Primera\nSegunda' } })
    expect(question.style.height).toBe('40px')
    expect(question.style.overflowY).toBe('hidden')

    await fireEvent.input(question, { target: { value: '1\n2\n3\n4\n5\n6\n7' } })
    expect(question.style.height).toBe('120px')
    expect(question.style.overflowY).toBe('auto')
  })

  it('dictates only into the question, clearing validation without creating a job', async () => {
    backend()
    render(ResearchView)
    await screen.findByText('Conflicto SOIP 1965-66')
    const question = questionBox()
    const actions = question.closest('.chat-composer')?.querySelector('.chat-composer__actions')
    expect(actions).toContainElement(screen.getByRole('button', { name: 'Iniciar dictado' }))
    await fireEvent.submit(question.form!)
    const validation = screen.getByText(
      'Escribí una pregunta sobre material que ya esté en el archivo.'
    )
    expect(validation).toHaveAttribute('role', 'alert')
    await dictate('¿Qué pasó?')
    await waitFor(() => expect(question).toHaveValue('¿Qué pasó?'))
    expect(validation).not.toBeInTheDocument()
    expect(createCalls()).toHaveLength(0)
  })

  it('manda alcance y bibliotecas cuando el alcance es Biblioteca', async () => {
    backend()
    render(ResearchView)
    await waitFor(() => {
      expect(screen.getByText('Conflicto SOIP 1965-66')).toBeInTheDocument()
    })

    await fireEvent.click(screen.getByRole('tab', { name: 'Biblioteca' }))
    const trigger = await screen.findByRole('button', { name: /Todas las bibliotecas/ })

    // El menú de bibliotecas es el mismo ToolbarMenu del chat: se estrecha
    // desmarcando una, y las refs viajan como «user:0» / «group:77».
    await fireEvent.click(trigger)
    const grupo = await screen.findByRole('menuitemcheckbox', { name: /Grupo Anales/ })
    await fireEvent.click(grupo)
    await waitFor(() =>
      expect(screen.getByRole('button', { name: /1 de 2 bibliotecas/ })).toBeInTheDocument()
    )

    await writeQuestion()
    await fireEvent.click(screen.getByRole('button', { name: 'Investigar' }))

    await waitFor(() => expect(createCalls()).toHaveLength(1))
    expect(createCalls()[0]![1]).toEqual({
      request: expect.objectContaining({
        op: 'create',
        alcance: 'biblioteca',
        bibliotecas: ['user:0'],
      }),
    })
  })

  it('un alcance de corpus manda bibliotecas vacías y conserva las colecciones', async () => {
    backend()
    render(ResearchView)
    await waitFor(() => {
      expect(screen.getByText('Conflicto SOIP 1965-66')).toBeInTheDocument()
    })

    await writeQuestion()
    await fireEvent.click(screen.getByRole('button', { name: 'Investigar' }))

    await waitFor(() => expect(createCalls()).toHaveLength(1))
    expect(createCalls()[0]![1]).toEqual({
      request: expect.objectContaining({
        op: 'create',
        alcance: 'corpus',
        bibliotecas: [],
        collection_ids: ['c-conflicto', 'c-voces'],
        // Nothing chosen by hand: search everything, prepend no context.
        context_collection_ids: [],
      }),
    })
  })

  it('las colecciones elegidas a mano son las únicas que aportan contexto', async () => {
    backend()
    render(ResearchView)
    await waitFor(() => {
      expect(screen.getByText('Conflicto SOIP 1965-66')).toBeInTheDocument()
    })

    await openCollections()
    // Uncheck "Voces": the person now chose only the first collection.
    await fireEvent.click(screen.getByRole('checkbox', { name: /Voces/ }))
    await writeQuestion()
    await fireEvent.click(screen.getByRole('button', { name: 'Investigar' }))

    await waitFor(() => expect(createCalls()).toHaveLength(1))
    expect(createCalls()[0]![1]).toEqual({
      request: expect.objectContaining({
        collection_ids: ['c-conflicto'],
        context_collection_ids: ['c-conflicto'],
      }),
    })
  })

  it('sin bibliotecas sincronizadas el alcance bibliográfico no se envía', async () => {
    backend({ libraries: [] })
    render(ResearchView)
    await waitFor(() => {
      expect(screen.getByText('Conflicto SOIP 1965-66')).toBeInTheDocument()
    })

    await fireEvent.click(screen.getByRole('tab', { name: 'Ambos' }))
    await waitFor(() =>
      expect(
        screen.getByText(/Todavía no hay ninguna biblioteca de Zotero sincronizada/)
      ).toBeVisible()
    )

    await writeQuestion()
    const submit = screen.getByRole('button', { name: 'Investigar' })
    expect(submit).toBeDisabled()
    await fireEvent.click(submit)
    expect(createCalls()).toHaveLength(0)
  })
})

async function openModelPicker() {
  const trigger = await screen.findByRole('button', { name: /^Modelo:/ })
  await waitFor(() => expect(trigger).toBeEnabled())
  await fireEvent.click(trigger)
  await screen.findByRole('combobox', { name: 'Modelo' })
}

describe('ResearchView modelo de la investigación', () => {
  beforeEach(() => {
    locale.set('es')
    invokeMock.mockReset()
    navigateMock.mockReset()
  })

  /** El backend de la vista: ajustes de modelo, sugerencias, create y list. */
  function backend({
    ragModel = null,
    openrouterModel = null,
    models = [] as Array<{ id: string; name: string; context_length: number }>,
  }: {
    ragModel?: string | null
    openrouterModel?: string | null
    models?: Array<{ id: string; name: string; context_length: number }>
  } = {}) {
    invokeMock.mockImplementation(async (command: string, args?: unknown) => {
      const request = (args as { request?: { op?: string } } | undefined)?.request
      if (command === 'research_parameters_defaults') return { razonamiento: 'medium' }
      if (command === 'llm_model_reasoning_support') return 'levels'
      if (command === 'settings_get') {
        const key = (args as { key?: string } | undefined)?.key
        if (key === 'rag_model') return ragModel
        if (key === 'openrouter_model') return openrouterModel
        return null
      }
      if (command === 'test_openrouter_connection') return models
      if (command === 'llm_model_catalog') return models
      if (command === 'research_request' && request?.op === 'create') return { job: jobFixture() }
      return listPayload()
    })
  }

  /**
   * The model field: a combobox (the same one Configuración's suggestions
   * feed) whose accessible name is "Modelo" and whose text is the model.
   */
  function modelBox(): HTMLInputElement {
    return screen.getByRole('combobox', { name: 'Modelo' }) as HTMLInputElement
  }
  function modelValue() {
    return modelBox().value.trim()
  }

  /** Types into the model field the way a person does: focus, then keys. */
  async function typeModel(value: string) {
    await fireEvent.focus(modelBox())
    await fireEvent.input(modelBox(), { target: { value } })
  }

  async function writeQuestion() {
    await fireEvent.input(screen.getByPlaceholderText('¿Qué querés investigar?'), {
      target: { value: '¿Qué pasó en el plenario?' },
    })
  }

  function createCalls() {
    return invokeMock.mock.calls.filter(
      ([command, args]) =>
        command === 'research_request' &&
        (args as { request?: { op?: string } } | undefined)?.request?.op === 'create'
    )
  }

  function sentRequest() {
    return createCalls()[0]![1] as { request: Record<string, unknown> }
  }

  it('muestra los ajustes efectivos junto al dictado sin simular consumo al escribir', async () => {
    const gemma = { id: 'google/gemma-4-26b-a4b-it', name: 'Gemma', context_length: 131072 }
    backend({ ragModel: gemma.id, models: [gemma] })
    const { container } = render(ResearchView)
    const actions = container.querySelector('.chat-composer__actions')
    await waitFor(() => expect(actions).toHaveTextContent(gemma.id))
    expect(actions).toContainElement(screen.getByRole('button', { name: /Razonamiento.*Medio/ }))
    expect(actions).toContainElement(screen.getByRole('button', { name: 'Iniciar dictado' }))
    await writeQuestion()
    const meter = screen.getByRole('img', { name: /Ventana de contexto/ })
    await waitFor(() => expect(meter.getAttribute('aria-label')).toContain('Usados: —'))
    expect(meter.getAttribute('aria-label')).toContain('Disponibles: —')
    await fireEvent.click(screen.getByRole('button', { name: 'Investigar' }))
    await waitFor(() => expect(createCalls()).toHaveLength(1))
    expect(invokeMock.mock.calls.filter(([cmd]) => cmd === 'settings_set')).toEqual([])
    const { request } = sentRequest()
    expect(request.modelo).toBe(gemma.id)
    expect(request.razonamiento).toBeUndefined()
  })

  it('manda en el create el modelo efectivo por defecto', async () => {
    backend({ ragModel: 'google/gemma-4-26b-a4b-it' })
    render(ResearchView)
    await openModelPicker()
    await waitFor(() => expect(modelValue()).toBe('google/gemma-4-26b-a4b-it'))

    await writeQuestion()
    await fireEvent.click(screen.getByRole('button', { name: 'Investigar' }))

    await waitFor(() => expect(createCalls()).toHaveLength(1))
    expect(sentRequest().request).toEqual(
      expect.objectContaining({ op: 'create', modelo: 'google/gemma-4-26b-a4b-it' })
    )
  })

  it('sin rag_model el modelo efectivo es el general de OpenRouter', async () => {
    backend({ openrouterModel: 'openrouter/mistral-7b' })
    render(ResearchView)
    await openModelPicker()
    await waitFor(() => expect(modelValue()).toBe('openrouter/mistral-7b'))
  })

  it('el modelo editado viaja en el create', async () => {
    backend({
      ragModel: 'google/gemma-4-26b-a4b-it',
      models: [{ id: 'meta/llama-3.3-70b', name: 'Llama 3.3 70B', context_length: 131072 }],
    })
    render(ResearchView)
    await openModelPicker()
    await waitFor(() => expect(modelValue()).toBe('google/gemma-4-26b-a4b-it'))

    await waitFor(() => expect(screen.getByRole('combobox', { name: 'Modelo' })).toBeEnabled())
    await typeModel('llama')
    await waitFor(() =>
      expect(screen.getByRole('option', { name: /meta\/llama-3.3-70b/ })).toBeInTheDocument()
    )
    await fireEvent.keyDown(modelBox(), { key: 'Enter' })
    expect(screen.getByRole('button', { name: /^Modelo:/ })).toHaveTextContent('meta/llama-3.3-70b')

    await writeQuestion()
    await fireEvent.click(screen.getByRole('button', { name: 'Investigar' }))

    await waitFor(() => expect(createCalls()).toHaveLength(1))
    expect(sentRequest().request).toEqual(
      expect.objectContaining({ op: 'create', modelo: 'meta/llama-3.3-70b' })
    )
  })

  it('sin modelo escrito el create no manda ninguno y el backend resuelve', async () => {
    backend()
    render(ResearchView)
    await openModelPicker()
    await waitFor(() => expect(screen.getByText('Conflicto SOIP 1965-66')).toBeInTheDocument())
    expect(modelValue()).toBe('')
    // The field is empty because no model of its own is chosen: the blank
    // option says it uses the general model, never a fixed model id.
    expect(modelBox().placeholder).toBe('El modelo general de Configuración')

    await writeQuestion()
    await fireEvent.click(screen.getByRole('button', { name: 'Investigar' }))

    await waitFor(() => expect(createCalls()).toHaveLength(1))
    expect(sentRequest().request.modelo).toBeUndefined()
  })

  it('las sugerencias de OpenRouter se eligen de la misma lista de Configuración', async () => {
    backend({
      ragModel: 'google/gemma-4-26b-a4b-it',
      models: [
        { id: 'meta/llama-3.3-70b', name: 'Llama 3.3 70B', context_length: 131072 },
        { id: 'qwen/qwen-2.5-7b', name: 'Qwen 2.5 7B', context_length: 32768 },
      ],
    })
    render(ResearchView)
    await openModelPicker()
    await waitFor(() => expect(modelValue()).toBe('google/gemma-4-26b-a4b-it'))

    await fireEvent.focus(modelBox())
    await waitFor(() => expect(screen.getAllByRole('option')).toHaveLength(3))
    const options = screen.getAllByRole('option').map((o) => o.textContent?.trim())
    // Merged rows carry their provenance badge after the label.
    expect(options).toEqual([
      expect.stringContaining('El modelo general de Configuración'),
      expect.stringContaining('meta/llama-3.3-70b · 128k'),
      expect.stringContaining('qwen/qwen-2.5-7b · 32k'),
    ])
    expect(options.slice(1).every((o) => o?.includes('OpenRouter'))).toBe(true)

    await typeModel('qwen')
    await fireEvent.click(screen.getByRole('option', { name: /qwen\/qwen-2.5-7b/ }))
    expect(screen.getByRole('button', { name: /^Modelo:/ })).toHaveTextContent('qwen/qwen-2.5-7b')
  })
})

describe('ResearchView provider coexistence (ENT-004b)', () => {
  const CUSTOM_URL = 'http://127.0.0.1:11434'

  interface ProviderStored {
    savePin?: () => Promise<void>
    settings?: Record<string, string | null>
    openrouter?: Array<{ id: string; name: string; context_length: number }>
    custom?: Array<{ id: string; name: string; context_length: number }>
  }

  /** Backend with per-key settings and per-provider catalogs. */
  function providerBackend({
    savePin,
    settings = {},
    openrouter = [],
    custom = [],
  }: ProviderStored = {}) {
    invokeMock.mockImplementation(async (command: string, args?: unknown) => {
      const request = (args as { request?: { op?: string } } | undefined)?.request
      if (command === 'research_parameters_defaults') return { razonamiento: 'medium' }
      if (command === 'llm_model_reasoning_support') return 'levels'
      if (command === 'settings_get') {
        const key = (args as { key?: string } | undefined)?.key ?? ''
        return settings[key] ?? null
      }
      if (command === 'settings_set') return savePin?.()
      if (command === 'llm_model_catalog') {
        const source = (args as { source?: string } | undefined)?.source
        const baseUrl = (args as { baseUrl?: string } | undefined)?.baseUrl ?? ''
        if (source === 'custom') {
          if (!baseUrl.trim())
            throw new Error('catalog_unreachable: the custom server URL is empty')
          return custom
        }
        return openrouter
      }
      if (command === 'llm_local_model_ids') {
        return { generation: 'gemma-local', ocrCorrection: 'qwen-local' }
      }
      if (command === 'research_request' && request?.op === 'create') return { job: jobFixture() }
      return listPayload()
    })
  }

  function providerModelBox(): HTMLInputElement {
    return screen.getByRole('combobox', { name: 'Modelo' }) as HTMLInputElement
  }

  async function providerWriteQuestion() {
    await fireEvent.input(screen.getByPlaceholderText('¿Qué querés investigar?'), {
      target: { value: '¿Qué pasó en el plenario?' },
    })
  }

  function providerCreateCalls() {
    return invokeMock.mock.calls.filter(
      ([command, args]) =>
        command === 'research_request' &&
        (args as { request?: { op?: string } } | undefined)?.request?.op === 'create'
    )
  }

  function providerSettingsSets() {
    return invokeMock.mock.calls.filter(([command]) => command === 'settings_set')
  }

  beforeEach(() => {
    locale.set('es')
    invokeMock.mockReset()
    navigateMock.mockReset()
  })

  it('elige modelo y razonamiento solo para el trabajo sin cambiar de proveedor', async () => {
    const gemma = { id: 'google/gemma-4-26b-a4b-it', name: 'Gemma', context_length: 131072 }
    const llama = { id: 'meta/llama-3.3-70b', name: 'Llama', context_length: 131072 }
    const custom = { id: 'acme/research-9', name: 'Research 9', context_length: 32768 }
    providerBackend({
      settings: {
        rag_model: gemma.id,
        openai_compatible_enabled: 'off',
        research_agent_parameters: JSON.stringify({ razonamiento: 'low', temperatura: 0.9 }),
        openai_compatible_base_url: CUSTOM_URL,
      },
      openrouter: [gemma, llama],
      custom: [custom],
    })
    render(ResearchView)
    await fireEvent.click(await screen.findByRole('button', { name: /google\/gemma/ }))
    const option = await screen.findByRole('option', { name: /meta\/llama/ })
    expect(screen.queryByRole('option', { name: /acme/ })).toBeNull()
    await fireEvent.click(option)
    await fireEvent.click(await screen.findByRole('button', { name: /Razonamiento.*Bajo/ }))
    await fireEvent.click(await screen.findByRole('menuitemradio', { name: 'Alto' }))
    await providerWriteQuestion()
    await fireEvent.click(screen.getByRole('button', { name: 'Investigar' }))
    await waitFor(() => expect(providerCreateCalls()).toHaveLength(1))
    expect(providerSettingsSets()).toHaveLength(0)
    const { request } = providerCreateCalls()[0]![1] as { request: Record<string, unknown> }
    expect(request).toMatchObject({ op: 'create', modelo: llama.id, razonamiento: 'high' })
    expect(request.parameters).toBeUndefined()
  })

  it('blocks picks and sends while saving, keeps the old model on failure and retries', async () => {
    let fail!: () => void
    const pending = new Promise<void>((_, reject) => {
      fail = () => reject(new Error('locked'))
    })
    providerBackend({
      savePin: vi.fn().mockReturnValueOnce(pending).mockResolvedValue(undefined),
      settings: { rag_model: 'google/gemma', openai_compatible_base_url: CUSTOM_URL },
      openrouter: [{ id: 'google/gemma', name: 'Gemma', context_length: 131072 }],
      custom: [{ id: 'acme/research-9', name: 'Research 9', context_length: 32768 }],
    })
    render(ResearchView)
    await providerWriteQuestion()
    const pick = async () => {
      await openModelPicker()
      await screen.findByRole('option', { name: /research-9/ })
      await fireEvent.input(providerModelBox(), { target: { value: 'research-9' } })
      await fireEvent.keyDown(providerModelBox(), { key: 'Enter' })
    }
    await pick()
    const model = screen.getByRole('button', { name: /^Modelo:/ })
    const send = screen.getByRole('button', { name: 'Investigar' })
    expect(model).toBeDisabled()
    expect(send).toBeDisabled()
    await fireEvent.click(send)
    expect(providerCreateCalls()).toHaveLength(0)
    fail()
    expect(await screen.findByRole('alert')).toHaveTextContent(/No se pudo guardar/)
    expect(model).toHaveTextContent('google/gemma')
    expect(send).toBeEnabled()
    await pick()
    expect(providerSettingsSets()).toHaveLength(2)
    expect(screen.getByRole('button', { name: /^Modelo:/ })).toHaveTextContent('acme/research-9')
    expect(screen.queryByRole('alert')).toBeNull()
  })

  it('lists both enabled providers with badges and persists the pin on pick', async () => {
    providerBackend({
      settings: {
        rag_model: 'google/gemma-4-26b-a4b-it',
        openai_compatible_base_url: CUSTOM_URL,
      },
      openrouter: [{ id: 'google/gemma-4-26b-a4b-it', name: 'Gemma', context_length: 131072 }],
      custom: [{ id: 'acme/research-9', name: 'Research 9', context_length: 32768 }],
    })
    render(ResearchView)
    await openModelPicker()
    await waitFor(() => expect(providerModelBox().value).toBe('google/gemma-4-26b-a4b-it'))

    await fireEvent.focus(providerModelBox())
    await waitFor(() => expect(screen.getByRole('listbox')).toBeInTheDocument())
    const names = screen.getAllByRole('option').map((o) => o.textContent ?? '')
    expect(names.some((n) => n.includes('acme/research-9') && n.includes('Servidor propio'))).toBe(
      true
    )
    expect(
      names.some((n) => n.includes('google/gemma-4-26b-a4b-it') && n.includes('OpenRouter'))
    ).toBe(true)

    // Picking the custom row writes the research pin and keeps the id for
    // the create payload; the shared RAG slots are never touched.
    await fireEvent.input(providerModelBox(), { target: { value: 'research-9' } })
    await fireEvent.keyDown(providerModelBox(), { key: 'Enter' })
    expect(screen.getByRole('button', { name: /^Modelo:/ })).toHaveTextContent('acme/research-9')
    await waitFor(() =>
      expect(providerSettingsSets()).toContainEqual([
        'settings_set',
        { key: 'research_provider', value: 'custom' },
      ])
    )
    expect(
      providerSettingsSets().some(
        ([, args]) =>
          (args as { key?: string }).key === 'rag_model' ||
          (args as { key?: string }).key === 'rag_model_custom_server'
      )
    ).toBe(false)

    await providerWriteQuestion()
    await fireEvent.click(screen.getByRole('button', { name: 'Investigar' }))
    await waitFor(() => expect(providerCreateCalls()).toHaveLength(1))
    expect(providerCreateCalls()[0]![1]).toEqual({
      request: expect.objectContaining({ op: 'create', modelo: 'acme/research-9' }),
    })
  })

  it('a custom pin resolves the default from the custom slots', async () => {
    providerBackend({
      settings: {
        research_provider: 'custom',
        rag_model_custom_server: 'acme/research-9',
        openai_compatible_base_url: CUSTOM_URL,
      },
      openrouter: [{ id: 'google/gemma-4-26b-a4b-it', name: 'Gemma', context_length: 131072 }],
      custom: [{ id: 'acme/research-9', name: 'Research 9', context_length: 32768 }],
    })
    render(ResearchView)
    await openModelPicker()
    await waitFor(() => expect(providerModelBox().value).toBe('acme/research-9'))

    await providerWriteQuestion()
    await fireEvent.click(screen.getByRole('button', { name: 'Investigar' }))
    await waitFor(() => expect(providerCreateCalls()).toHaveLength(1))
    expect(providerCreateCalls()[0]![1]).toEqual({
      request: expect.objectContaining({ op: 'create', modelo: 'acme/research-9' }),
    })
  })

  it('an empty custom slot sends no model and the backend resolves or fails loudly', async () => {
    providerBackend({
      settings: {
        research_provider: 'custom',
        openai_compatible_base_url: CUSTOM_URL,
      },
      openrouter: [
        // Two rows: with a single remote row the picker would adopt it with
        // its provider (S4), which is not what this case exercises.
        { id: 'google/gemma-4-26b-a4b-it', name: 'Gemma', context_length: 131072 },
        { id: 'meta/llama-3.3-70b', name: 'Llama', context_length: 131072 },
      ],
      custom: [],
    })
    render(ResearchView)
    await openModelPicker()
    await waitFor(() => expect(screen.getByText('Conflicto SOIP 1965-66')).toBeInTheDocument())
    expect(providerModelBox().value).toBe('')

    await providerWriteQuestion()
    await fireEvent.click(screen.getByRole('button', { name: 'Investigar' }))
    await waitFor(() => expect(providerCreateCalls()).toHaveLength(1))
    expect(providerCreateCalls()[0]![1]).toEqual({
      request: expect.not.objectContaining({ modelo: expect.anything() }),
    })
  })

  it('an OpenRouter pick from a custom pin writes the pin back and sends the id', async () => {
    providerBackend({
      settings: {
        research_provider: 'custom',
        rag_model: 'google/gemma-4-26b-a4b-it',
        openai_compatible_base_url: CUSTOM_URL,
      },
      openrouter: [{ id: 'google/gemma-4-26b-a4b-it', name: 'Gemma', context_length: 131072 }],
      custom: [{ id: 'acme/research-9', name: 'Research 9', context_length: 32768 }],
    })
    render(ResearchView)
    await openModelPicker()
    await waitFor(() => expect(screen.getByText('Conflicto SOIP 1965-66')).toBeInTheDocument())

    // The merged catalogs load after mount; typing before they land would
    // restore the field instead of picking. Focusing waits for the list.
    await fireEvent.focus(providerModelBox())
    await waitFor(() => expect(screen.getByRole('listbox')).toBeInTheDocument())
    await fireEvent.input(providerModelBox(), { target: { value: 'gemma-4' } })
    await fireEvent.keyDown(providerModelBox(), { key: 'Enter' })
    expect(screen.getByRole('button', { name: /^Modelo:/ })).toHaveTextContent(
      'google/gemma-4-26b-a4b-it'
    )
    await waitFor(() =>
      expect(providerSettingsSets()).toContainEqual([
        'settings_set',
        { key: 'research_provider', value: 'openrouter' },
      ])
    )

    await providerWriteQuestion()
    await fireEvent.click(screen.getByRole('button', { name: 'Investigar' }))
    await waitFor(() => expect(providerCreateCalls()).toHaveLength(1))
    expect(providerCreateCalls()[0]![1]).toEqual({
      request: expect.objectContaining({ op: 'create', modelo: 'google/gemma-4-26b-a4b-it' }),
    })
  })

  it('con pin custom, modelo vacío y un solo row OpenRouter no escribe el pin y el pick deliberado sigue permitido', async () => {
    providerBackend({
      settings: {
        research_provider: 'custom',
        openai_compatible_base_url: CUSTOM_URL,
      },
      openrouter: [{ id: 'google/gemma-4-26b-a4b-it', name: 'Gemma', context_length: 131072 }],
      custom: [],
    })
    render(ResearchView)
    await openModelPicker()
    await waitFor(() => expect(screen.getByText('Conflicto SOIP 1965-66')).toBeInTheDocument())
    expect(providerModelBox().value).toBe('')
    await waitFor(() =>
      expect(
        invokeMock.mock.calls.filter(([command]) => command === 'llm_model_catalog').length
      ).toBeGreaterThanOrEqual(2)
    )
    await new Promise((resolve) => setTimeout(resolve, 100))
    // El auto-adopt no cambia el proveedor asignado: el pin custom queda
    // intacto y el slot vacío viaja sin modelo.
    expect(providerModelBox().value).toBe('')
    expect(
      providerSettingsSets().filter(
        ([, args]) => (args as { key?: string }).key === 'research_provider'
      )
    ).toHaveLength(0)

    await providerWriteQuestion()
    await fireEvent.click(screen.getByRole('button', { name: 'Investigar' }))
    await waitFor(() => expect(providerCreateCalls()).toHaveLength(1))
    expect(providerCreateCalls()[0]![1]).toEqual({
      request: expect.not.objectContaining({ modelo: expect.anything() }),
    })

    // Un pick deliberado sigue permitido: escribir y Enter sí escribe el pin.
    await openModelPicker()
    await fireEvent.focus(providerModelBox())
    await waitFor(() => expect(screen.getByRole('listbox')).toBeInTheDocument())
    await fireEvent.input(providerModelBox(), { target: { value: 'gemma' } })
    await fireEvent.keyDown(providerModelBox(), { key: 'Enter' })
    expect(screen.getByRole('button', { name: /^Modelo:/ })).toHaveTextContent(
      'google/gemma-4-26b-a4b-it'
    )
    await waitFor(() =>
      expect(providerSettingsSets()).toContainEqual([
        'settings_set',
        { key: 'research_provider', value: 'openrouter' },
      ])
    )
  })
})

describe('ResearchView opened from the chat', () => {
  it('keeps the collections the question was asked over', async () => {
    locale.set('es')
    invokeMock.mockReset()
    invokeMock.mockImplementation((command: string) =>
      Promise.resolve(command === 'settings_get' ? null : listPayload())
    )
    const { setResearchHandoff } = await import('$lib/research')
    setResearchHandoff({
      question: '¿Quién convocó la huelga?',
      project: '',
      context: null,
      scope: 'corpus',
      collectionIds: ['c-voces'],
    })

    render(ResearchView)
    await openCollections()

    expect(await screen.findByRole('checkbox', { name: /Voces/ })).toBeChecked()
    expect(screen.getByRole('checkbox', { name: /Conflicto SOIP/ })).not.toBeChecked()
  })
})
