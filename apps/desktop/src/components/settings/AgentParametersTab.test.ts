import { fireEvent, render, screen } from '@testing-library/svelte'
import { beforeEach, describe, expect, it } from 'vitest'
import AgentParametersTab from './AgentParametersTab.svelte'
import { locale } from '$lib/i18n'
import { agentParametersForm, agentParametersJson } from '$lib/research'

// Every field of the engine contract, as `research_parameters_defaults` sends it.
const DEFAULTS = {
  max_tokens_salida: 16384,
  temperatura: 0.2,
  timeout_s: 120,
  esperas_reintento_s: [2, 8],
  lotes_archivo_bytes: [400000, 200000],
  fragmento_archivo_bytes: 60000,
  rerank_depth: 16,
  leg_k: 24,
  rrf_k: 60,
  snippet_max: 1600,
  ventana_cita: 600,
  preguntas_minimas: 3,
  paginas_sin_chunks: false,
  max_consultas: { general: 20 },
}

describe('AgentParametersTab', () => {
  beforeEach(() => {
    locale.set('es')
  })

  it('edits the pages-without-chunks engine flag with a switch, off by default', async () => {
    const form = agentParametersForm(DEFAULTS)
    render(AgentParametersTab, { props: { form, defaults: DEFAULTS } })

    const toggle = screen.getByRole('switch', { name: /paginas_sin_chunks/ })
    expect((toggle as HTMLInputElement).checked).toBe(false)
    expect(screen.getByText('Por defecto: desactivado')).toBeTruthy()
    // A boolean field is not a text box.
    expect(screen.queryByRole('textbox', { name: /paginas_sin_chunks/ })).toBeNull()

    await fireEvent.click(toggle)

    expect(form.values.paginas_sin_chunks).toBe('true')
    expect(agentParametersJson(form).paginas_sin_chunks).toBe(true)
  })

  it('shows a saved true value as an active switch', () => {
    const form = agentParametersForm(DEFAULTS, JSON.stringify({ paginas_sin_chunks: true }))
    render(AgentParametersTab, { props: { form, defaults: DEFAULTS } })

    const toggle = screen.getByRole('switch', { name: /paginas_sin_chunks/ })
    expect((toggle as HTMLInputElement).checked).toBe(true)
  })

  describe('reasoning', () => {
    const WITH_REASONING = { ...DEFAULTS, razonamiento: 'medium' }

    it('starts at the engine default and sends the picked effort', async () => {
      const form = agentParametersForm(WITH_REASONING)
      render(AgentParametersTab, {
        props: { form, defaults: WITH_REASONING, reasoningSupport: 'levels' },
      })

      const trigger = screen.getByRole('button', { name: /^Razonamiento — razonamiento/ })
      expect(trigger).toHaveTextContent('Medio')
      expect(screen.getByText('Por defecto: Medio')).toBeTruthy()
      await fireEvent.click(trigger)
      await fireEvent.click(screen.getByRole('menuitemradio', { name: 'Alto' }))

      expect(form.values.razonamiento).toBe('high')
      expect(agentParametersJson(form).razonamiento).toBe('high')
    })

    it('cannot be changed when the agent model does not reason', () => {
      const form = agentParametersForm(WITH_REASONING)
      render(AgentParametersTab, {
        props: { form, defaults: WITH_REASONING, reasoningSupport: 'none' },
      })

      const trigger = screen.getByRole('button', { name: /^Razonamiento — razonamiento/ })
      expect(trigger).toBeDisabled()
      expect(screen.getByText(/no hay nada que ajustar/)).toBeTruthy()
    })

    it('is hidden for an engine that does not know the field', () => {
      const form = agentParametersForm(DEFAULTS)
      render(AgentParametersTab, { props: { form, defaults: DEFAULTS } })

      expect(screen.queryByRole('button', { name: /razonamiento/ })).toBeNull()
      expect('razonamiento' in agentParametersJson(form)).toBe(false)
    })
  })
})
