import { fireEvent, render, screen, waitFor } from '@testing-library/svelte'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import HelpSettingsTab, {
  defaultHelpParams,
  type EditableHelpParams,
} from './HelpSettingsTab.svelte'
import { locale } from '$lib/i18n'
import type { ModelInfo } from '$lib/settings'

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

function renderTab(overrides: Partial<EditableHelpParams> = {}) {
  const form: EditableHelpParams = { ...defaultHelpParams('vendor/general-model'), ...overrides }
  const onrestore = vi.fn()
  render(HelpSettingsTab, {
    props: { form, inheritedModel: 'vendor/general-model', error: null, onrestore },
  })
  return { form, onrestore }
}

describe('HelpSettingsTab (S14)', () => {
  beforeEach(() => {
    locale.set('es')
    invokeMock.mockReset()
    invokeMock.mockImplementation(async (command: string) => {
      if (command === 'llm_model_catalog') return catalog()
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
        error: 'Parámetro de ayuda inválido: contextChars',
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
