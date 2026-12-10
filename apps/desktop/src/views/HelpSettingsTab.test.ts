import { fireEvent, render, screen, waitFor } from '@testing-library/svelte'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import HelpSettingsTab, {
  defaultHelpParams,
  type EditableHelpParams,
} from './HelpSettingsTab.svelte'
import { locale } from '$lib/i18n'
import { LOCAL_ML } from '$lib/capabilities'
import type { ModelInfo } from '$lib/settings'
import type { ModelRoute } from '$lib/model-fields'

const { invokeMock } = vi.hoisted(() => ({ invokeMock: vi.fn() }))

vi.mock('@tauri-apps/api/core', () => ({
  invoke: invokeMock,
}))

function catalog(): ModelInfo[] {
  return [
    { id: 'vendor/general-model', name: 'General', context_length: 131072 },
    { id: 'vendor/help-model', name: 'Help', context_length: 131072 },
    { id: 'vendor/other-model', name: 'Other', context_length: 32768 },
  ]
}

/** The custom-server catalog, read from its URL. */
function customCatalog(): ModelInfo[] {
  return [{ id: 'acme/help-9', name: 'Help 9', context_length: 32768 }]
}

type HelpDraft = {
  provider?: ModelRoute
  customModel?: string
  customUrl?: string
  enabledProviders?: ModelRoute[]
  localOffered?: boolean
}

/**
 * Renders the tab the way SettingsView owns it: the provider draft lives
 * here (the harness plays the parent), the tab reports picks through
 * `onpick` and shows the slot it is given. The harness mimics the parent's
 * `chooseHelpModel`: an OpenRouter pick lands in `form.model`, a custom
 * pick in the custom draft, a local pick in neither.
 */
function renderTab(overrides: Partial<EditableHelpParams> = {}, draft: HelpDraft = {}) {
  const form: EditableHelpParams = { ...defaultHelpParams('vendor/general-model'), ...overrides }
  const onrestore = vi.fn()
  let provider: ModelRoute = draft.provider ?? 'openrouter'
  let customModel = draft.customModel ?? ''
  const onpick = vi.fn((selection: { provider: ModelRoute; modelId: string }) => {
    provider = selection.provider
    if (selection.provider === 'custom') customModel = selection.modelId
    else if (selection.provider === 'openrouter') form.model = selection.modelId
  })
  const displayedModel =
    provider === 'custom' ? customModel : provider === 'local' ? '' : form.model
  render(HelpSettingsTab, {
    props: {
      form,
      inheritedModel: 'vendor/general-model',
      route: provider,
      customUrl: draft.customUrl ?? '',
      enabledProviders: draft.enabledProviders ?? ['openrouter'],
      localOffered: draft.localOffered ?? false,
      displayedModel,
      error: null,
      onpick,
      onrestore,
    },
  })
  return { form, onrestore, onpick }
}

describe('HelpSettingsTab (S14)', () => {
  beforeEach(() => {
    locale.set('es')
    invokeMock.mockReset()
    invokeMock.mockImplementation(async (command: string, args?: Record<string, string>) => {
      if (command === 'llm_model_catalog')
        return args?.source === 'custom' ? customCatalog() : catalog()
      if (command === 'llm_local_model_ids') {
        return { generation: 'gemma-local', ocrCorrection: 'qwen-local' }
      }
      throw new Error(`unexpected invoke ${command}`)
    })
  })

  it('renders the model, budget and local-answer controls with their defaults', () => {
    renderTab()

    expect(screen.getByRole('heading', { name: 'Ayuda' })).toBeInTheDocument()
    expect(screen.getByLabelText('Modelo')).toHaveValue('vendor/general-model')
    expect(screen.getByLabelText('Modelo')).toHaveAttribute('placeholder', 'vendor/general-model')
    expect(
      screen.getByText('Modelo de la ayuda: vacío usa el modelo general de Configuración')
    ).toBeInTheDocument()
    expect(screen.getByLabelText('Contexto del manual (caracteres)')).toHaveValue(24000)
    expect(screen.getByLabelText('Largo máximo de la respuesta (tokens)')).toHaveValue(1500)
    expect(screen.getByLabelText('Temperatura')).toHaveValue(0.2)
    expect(screen.getByLabelText('Turnos de historial')).toHaveValue(6)
    expect(screen.getByRole('checkbox', { name: 'Respuestas locales' })).toBeChecked()
    expect(
      screen.getByText(
        'Las preguntas que van al modelo se cobran en tu cuenta de OpenRouter. El diagnóstico y tus documentos solo viajan si los activás en cada pregunta.'
      )
    ).toBeInTheDocument()
  })

  it('shows stored values instead of the defaults', () => {
    renderTab({
      model: 'vendor/help-model',
      contextChars: '12000',
      maxTokens: '800',
      temperature: '0.7',
      historyTurns: '2',
      localAnswers: false,
    })

    expect(screen.getByLabelText('Modelo')).toHaveValue('vendor/help-model')
    expect(screen.getByLabelText('Contexto del manual (caracteres)')).toHaveValue(12000)
    expect(screen.getByLabelText('Largo máximo de la respuesta (tokens)')).toHaveValue(800)
    expect(screen.getByLabelText('Temperatura')).toHaveValue(0.7)
    expect(screen.getByLabelText('Turnos de historial')).toHaveValue(2)
    expect(screen.getByRole('checkbox', { name: 'Respuestas locales' })).not.toBeChecked()
  })

  it('writes edits back to the bound form', async () => {
    const { form } = renderTab()
    await waitFor(() =>
      expect(invokeMock).toHaveBeenCalledWith('llm_model_catalog', {
        source: 'openrouter',
        baseUrl: '',
      })
    )

    // The model only travels as a catalog entry: typing filters, Enter chooses.
    const model = screen.getByRole('combobox', { name: 'Modelo' })
    await fireEvent.input(model, { target: { value: 'other' } })
    await fireEvent.keyDown(model, { key: 'Enter' })
    await fireEvent.input(screen.getByLabelText('Contexto del manual (caracteres)'), {
      target: { value: '8000' },
    })
    await fireEvent.click(screen.getByRole('checkbox', { name: 'Respuestas locales' }))

    expect(form.model).toBe('vendor/other-model')
    // NumberField escribe el valor nativo del input (número); el padre lo
    // fija a texto al validar y guardar.
    expect(form.contextChars).toBe(8000)
    expect(form.localAnswers).toBe(false)
  })

  it('asks the parent to restore defaults', async () => {
    const { onrestore } = renderTab()

    await fireEvent.click(screen.getByRole('button', { name: 'Restaurar defaults' }))

    expect(onrestore).toHaveBeenCalledOnce()
  })

  it('shows the validation error the parent reports', () => {
    const form = defaultHelpParams('vendor/general-model')
    render(HelpSettingsTab, {
      props: {
        form,
        inheritedModel: 'vendor/general-model',
        route: 'openrouter',
        customUrl: '',
        enabledProviders: ['openrouter'],
        localOffered: false,
        displayedModel: form.model,
        error: 'Parámetro de ayuda inválido: contextChars',
        onpick: vi.fn(),
        onrestore: vi.fn(),
      },
    })

    expect(screen.getByRole('alert')).toHaveTextContent('Parámetro de ayuda inválido: contextChars')
  })

  it('renders the agent rounds control with its default and paid hint', () => {
    renderTab()

    expect(screen.getByLabelText('Vueltas máximas del agente')).toHaveValue(8)
    expect(
      screen.getByText('Cada vuelta es una consulta paga a OpenRouter (1-20)')
    ).toBeInTheDocument()
  })

  it('shows a stored rounds value instead of the default', () => {
    renderTab({ maxRounds: '3' })

    expect(screen.getByLabelText('Vueltas máximas del agente')).toHaveValue(3)
  })
})

describe('HelpSettingsTab provider coexistence (ENT-004b)', () => {
  const CUSTOM_URL = 'http://127.0.0.1:11434'
  const both: ModelRoute[] = ['openrouter', 'custom']

  beforeEach(() => {
    locale.set('es')
    invokeMock.mockReset()
    invokeMock.mockImplementation(async (command: string, args?: Record<string, string>) => {
      if (command === 'llm_model_catalog')
        return args?.source === 'custom' ? customCatalog() : catalog()
      if (command === 'llm_local_model_ids') {
        return { generation: 'gemma-local', ocrCorrection: 'qwen-local' }
      }
      throw new Error(`unexpected invoke ${command}`)
    })
  })

  function modelBox(): HTMLInputElement {
    return screen.getByRole('combobox', { name: 'Modelo' }) as HTMLInputElement
  }

  /** Every settings write the tab performs itself: the single persistence
   * path leaves this empty — the parent save is the only writer. */
  function ownSettingsWrites(): unknown[][] {
    return invokeMock.mock.calls.filter(
      ([command]) => command === 'settings_set' || command === 'settings_get'
    )
  }

  it('lists both enabled providers merged with provenance badges', async () => {
    renderTab({}, { customUrl: CUSTOM_URL, enabledProviders: both })
    await waitFor(() => expect(modelBox()).toBeEnabled())

    await fireEvent.focus(modelBox())
    await waitFor(() => expect(screen.getByRole('listbox')).toBeInTheDocument())
    const names = screen.getAllByRole('option').map((o) => o.textContent ?? '')
    expect(names.some((n) => n.includes('vendor/help-model') && n.includes('OpenRouter'))).toBe(
      true
    )
    expect(names.some((n) => n.includes('acme/help-9') && n.includes('Servidor propio'))).toBe(true)
  })

  it('a custom pick reports the provider and the model together and writes nothing itself', async () => {
    const { form, onpick } = renderTab({}, { customUrl: CUSTOM_URL, enabledProviders: both })
    await waitFor(() => expect(modelBox()).toBeEnabled())

    // The merged catalogs load after mount; typing before they land would
    // restore the field instead of picking. Focusing waits for the list.
    await fireEvent.focus(modelBox())
    await waitFor(() => expect(screen.getByRole('listbox')).toBeInTheDocument())
    await fireEvent.input(modelBox(), { target: { value: 'help-9' } })
    await fireEvent.keyDown(modelBox(), { key: 'Enter' })

    expect(modelBox().value).toBe('acme/help-9')
    expect(onpick).toHaveBeenCalledWith({ provider: 'custom', modelId: 'acme/help-9' })
    // The OpenRouter slot is never mixed into a custom pick.
    expect(form.model).toBe('vendor/general-model')
    // One persistence path: the pick alone writes nothing.
    expect(ownSettingsWrites()).toHaveLength(0)
  })

  it('an OpenRouter pick reports the pin and the slot', async () => {
    const { form, onpick } = renderTab({}, { customUrl: CUSTOM_URL, enabledProviders: both })
    await waitFor(() => expect(modelBox()).toBeEnabled())

    await fireEvent.focus(modelBox())
    await waitFor(() => expect(screen.getByRole('listbox')).toBeInTheDocument())
    await fireEvent.input(modelBox(), { target: { value: 'other' } })
    await fireEvent.keyDown(modelBox(), { key: 'Enter' })

    expect(onpick).toHaveBeenCalledWith({
      provider: 'openrouter',
      modelId: 'vendor/other-model',
    })
    expect(form.model).toBe('vendor/other-model')
    expect(ownSettingsWrites()).toHaveLength(0)
  })

  it('a stored custom pin shows the custom slot without reading settings itself', async () => {
    renderTab(
      {},
      {
        provider: 'custom',
        customModel: 'acme/help-9',
        customUrl: CUSTOM_URL,
        enabledProviders: both,
      }
    )

    await waitFor(() => expect(modelBox().value).toBe('acme/help-9'))
    // The slot arrives through props (the parent load); the tab reads nothing.
    expect(ownSettingsWrites()).toHaveLength(0)
  })

  it.runIf(LOCAL_ML)('offers the local engine as a row that reports only the pin', async () => {
    const { form, onpick } = renderTab(
      {},
      { customUrl: CUSTOM_URL, enabledProviders: both, localOffered: true }
    )
    await waitFor(() => expect(modelBox()).toBeEnabled())

    await fireEvent.focus(modelBox())
    await waitFor(() => expect(screen.getByRole('listbox')).toBeInTheDocument())
    const localRow = screen
      .getAllByRole('option')
      .find((o) => (o.textContent ?? '').includes('gemma-local'))
    expect(localRow?.textContent).toContain('Local')
    await fireEvent.click(localRow!)

    expect(onpick).toHaveBeenCalledWith({ provider: 'local', modelId: 'gemma-local' })
    // A local pick names the engine id, which no slot owns.
    expect(form.model).toBe('vendor/general-model')
    expect(ownSettingsWrites()).toHaveLength(0)
  })

  it.runIf(!LOCAL_ML)('never offers the local engine on Lite', async () => {
    renderTab({}, { customUrl: CUSTOM_URL, enabledProviders: both, localOffered: false })
    await waitFor(() => expect(modelBox()).toBeEnabled())

    await fireEvent.focus(modelBox())
    await waitFor(() => expect(screen.getByRole('listbox')).toBeInTheDocument())
    const names = screen.getAllByRole('option').map((o) => o.textContent ?? '')
    expect(names.some((n) => n.includes('Local'))).toBe(false)
    expect(invokeMock.mock.calls.some(([command]) => command === 'llm_local_model_ids')).toBe(false)
  })
})
