import { fireEvent, render, screen, within } from '@testing-library/svelte'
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

  describe('numeric steppers', () => {
    function stepper(name: string | RegExp) {
      const field = screen.getByRole('spinbutton', { name }) as HTMLInputElement
      const buttons = within(field.closest('.number-field') as HTMLElement)
      return {
        field,
        decrease: buttons.getByRole('button', { name: 'Disminuir' }),
        increase: buttons.getByRole('button', { name: 'Aumentar' }),
      }
    }

    it('renders every numeric engine field with the engine ranges', () => {
      const form = agentParametersForm(DEFAULTS)
      render(AgentParametersTab, { props: { form, defaults: DEFAULTS } })

      const expected: Array<[RegExp, string, string, string]> = [
        [/max_tokens_salida/, '1024', '131072', '1000'],
        [/temperatura/, '0', '2', '0.1'],
        [/timeout_s/, '1', '3600', '10'],
        [/fragmento_archivo_bytes/, '200', '1000000', '1000'],
        [/ventana_cita/, '100', '100000', '100'],
        [/preguntas_minimas/, '1', '8', '1'],
        [/rerank_depth/, '1', '200', '1'],
        [/leg_k/, '1', '1000', '1'],
        [/rrf_k/, '1', '10000', '1'],
        [/snippet_max/, '100', '100000', '100'],
      ]
      for (const [name, min, max, step] of expected) {
        const { field } = stepper(name)
        expect(field).toHaveAttribute('min', min)
        expect(field).toHaveAttribute('max', max)
        expect(field).toHaveAttribute('step', step)
      }
      // The per-profile quota steps 1 by 1 within 1–200.
      const quota = stepper('general')
      expect(quota.field).toHaveValue(20)
      expect(quota.field).toHaveAttribute('min', '1')
      expect(quota.field).toHaveAttribute('max', '200')
      expect(quota.field).toHaveAttribute('step', '1')
    })

    it('steps the value with the buttons and keeps the form text semantics', async () => {
      const form = agentParametersForm(DEFAULTS)
      render(AgentParametersTab, { props: { form, defaults: DEFAULTS } })

      const temp = stepper(/temperatura/)
      expect(temp.field).toHaveValue(0.2)
      await fireEvent.click(temp.increase)
      expect(temp.field).toHaveValue(0.3)
      expect(form.values.temperatura).toBe('0.3')
      expect(agentParametersJson(form).temperatura).toBe(0.3)
      await fireEvent.click(temp.decrease)
      await fireEvent.click(temp.decrease)
      expect(temp.field).toHaveValue(0.1)
      expect(form.values.temperatura).toBe('0.1')
    })

    it('disables the buttons at the bounds without changing the value', async () => {
      // Mounted at the bound (the engine default is mid-range): a press past
      // it is blocked and changes neither the form nor the sent value. The
      // live enabled→disabled flip is covered by the NumberField suite; the
      // tab only feeds it the engine ranges.
      const atMax = agentParametersForm(DEFAULTS, JSON.stringify({ preguntas_minimas: 8 }))
      const maxed = render(AgentParametersTab, { props: { form: atMax, defaults: DEFAULTS } })
      const top = stepper(/preguntas_minimas/)
      expect(top.field).toHaveValue(8)
      expect(top.increase).toHaveAttribute('aria-disabled', 'true')
      await fireEvent.click(top.increase)
      expect(atMax.values.preguntas_minimas).toBe('8')
      await fireEvent.click(top.decrease)
      expect(atMax.values.preguntas_minimas).toBe('7')
      expect(agentParametersJson(atMax).preguntas_minimas).toBe(7)
      maxed.unmount()

      const atMin = agentParametersForm(DEFAULTS, JSON.stringify({ preguntas_minimas: 1 }))
      render(AgentParametersTab, { props: { form: atMin, defaults: DEFAULTS } })
      const bottom = stepper(/preguntas_minimas/)
      expect(bottom.field).toHaveValue(1)
      expect(bottom.decrease).toHaveAttribute('aria-disabled', 'true')
      await fireEvent.click(bottom.decrease)
      expect(atMin.values.preguntas_minimas).toBe('1')
      expect(agentParametersJson(atMin).preguntas_minimas).toBe(1)
    })

    it('keeps a typed in-range value even when it is off the step', async () => {
      const form = agentParametersForm(DEFAULTS)
      render(AgentParametersTab, { props: { form, defaults: DEFAULTS } })

      const temp = stepper(/temperatura/)
      await fireEvent.input(temp.field, { target: { value: '0.15' } })
      expect(temp.field.value).toBe('0.15')
      expect(form.values.temperatura).toBe('0.15')
      expect(agentParametersJson(form).temperatura).toBe(0.15)
    })

    it('steps the per-profile quota and sends it as a number', async () => {
      const form = agentParametersForm(DEFAULTS)
      render(AgentParametersTab, { props: { form, defaults: DEFAULTS } })

      const quota = stepper('general')
      await fireEvent.click(quota.increase)
      expect(quota.field).toHaveValue(21)
      expect(form.maxConsultas.general).toBe('21')
      expect(agentParametersJson(form).max_consultas).toEqual({ general: 21 })
    })

    it('keeps the engine list fields as plain text inputs', () => {
      const form = agentParametersForm(DEFAULTS)
      render(AgentParametersTab, { props: { form, defaults: DEFAULTS } })

      expect(screen.getByRole('textbox', { name: /esperas_reintento_s/ })).toHaveValue('2, 8')
      expect(screen.getByRole('textbox', { name: /lotes_archivo_bytes/ })).toHaveValue(
        '400000, 200000'
      )
      // Nothing else on the tab is free text: every other scalar is a stepper.
      expect(screen.getAllByRole('textbox')).toHaveLength(2)
    })
  })
})
