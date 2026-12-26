/** @vitest-environment jsdom */

import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/svelte'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { TooltipLayer } from '@entropia/ui'
import { locale } from '$lib/i18n'
import ComposerControls from './ComposerControls.svelte'

const invoke = vi.hoisted(() => vi.fn())
vi.mock('@tauri-apps/api/core', () => ({ invoke }))

const props = {
  provider: 'openrouter',
  modelId: 'vendor/current',
  reasoning: 'medium',
  onmodel: vi.fn(),
  onreasoning: vi.fn(),
} as const

beforeEach(() => {
  locale.set('es')
  vi.clearAllMocks()
  invoke.mockImplementation(async (command, args) => {
    if (command === 'settings_get') return 'https://custom.invalid/v1'
    if (command === 'llm_model_reasoning_support') return args.baseUrl ? 'toggle' : 'levels'
    if (command === 'llm_model_catalog') {
      return [
        { id: 'vendor/current', name: 'Current', context_length: 200000 },
        { id: 'vendor/other', name: 'Other', context_length: 100000 },
      ]
    }
    throw new Error(command)
  })
})

afterEach(cleanup)

it('selects an active-provider model and reasoning level without saving settings', async () => {
  render(ComposerControls, props)
  await fireEvent.click(screen.getByRole('button', { name: /vendor\/current/ }))
  await fireEvent.click(await screen.findByRole('option', { name: /vendor\/other/ }))
  expect(props.onmodel).toHaveBeenCalledWith('vendor/other')
  await fireEvent.click(screen.getByRole('button', { name: /Razonamiento.*Medio/ }))
  await fireEvent.click(await screen.findByRole('menuitemradio', { name: 'Alto' }))
  expect(props.onreasoning).toHaveBeenCalledWith('high')
  expect(
    invoke.mock.calls.every(([cmd]) =>
      ['llm_model_catalog', 'llm_model_reasoning_support'].includes(cmd)
    )
  ).toBe(true)
})

it('uses only the custom endpoint for the picker, window and toggle support', async () => {
  render(ComposerControls, { ...props, provider: 'custom' })
  await fireEvent.click(await screen.findByRole('button', { name: /vendor\/current/ }))
  await screen.findByRole('option', { name: /vendor\/other/ })
  const baseUrl = 'https://custom.invalid/v1'
  expect(invoke).toHaveBeenCalledWith('llm_model_reasoning_support', {
    model: props.modelId,
    baseUrl,
  })
  expect(
    invoke.mock.calls.filter(([cmd]) => cmd === 'llm_model_catalog').map(([, args]) => args)
  ).toEqual(expect.arrayContaining([{ source: 'custom', baseUrl }]))
  expect(invoke.mock.calls.some(([, args]) => args.source === 'openrouter')).toBe(false)
  await fireEvent.click(screen.getByRole('button', { name: /Razonamiento/ }))
  expect(await screen.findAllByRole('menuitemradio')).toHaveLength(3)
})

it('routes explicit merged picks through the provider callback but checks only active support', async () => {
  const onproviderpick = vi.fn()
  render(ComposerControls, {
    ...props,
    enabledProviders: ['openrouter', 'custom'],
    onproviderpick,
    emptyLabel: 'Heredar',
  })
  await fireEvent.click(await screen.findByRole('button', { name: /vendor\/current/ }))
  await fireEvent.click(
    await screen.findByRole('option', { name: /vendor\/other.*Servidor propio/ })
  )
  expect(onproviderpick).toHaveBeenCalledWith({ provider: 'custom', modelId: 'vendor/other' })
  expect(invoke).toHaveBeenCalledWith('llm_model_catalog', {
    source: 'custom',
    baseUrl: 'https://custom.invalid/v1',
  })
  expect(invoke.mock.calls.filter(([cmd]) => cmd === 'llm_model_reasoning_support')).toEqual([
    ['llm_model_reasoning_support', { model: props.modelId, baseUrl: '' }],
  ])
  const trigger = screen.getByRole('button', { name: /vendor\/current/ })
  expect(document.activeElement).toBe(trigger)
  await fireEvent.click(trigger)
  await fireEvent.click(await screen.findByRole('option', { name: /Heredar/ }))
  expect(onproviderpick).toHaveBeenLastCalledWith({ provider: 'openrouter', modelId: '' })
  expect(props.onmodel).not.toHaveBeenCalled()
})

it('stays open when the browser blurs the trigger it replaces', async () => {
  render(ComposerControls, props)
  const trigger = screen.getByRole('button', { name: /vendor\/current/ })
  trigger.focus()
  trigger.click()
  // A browser fires focusout on a focused element it removes; jsdom does not.
  trigger.dispatchEvent(new FocusEvent('focusout', { bubbles: true }))
  const input = await screen.findByRole('combobox')
  await waitFor(() => expect(document.activeElement).toBe(input))
})

it('keeps the Escape that closes the picker from reaching the panel around it', async () => {
  const onWindowKeydown = vi.fn()
  window.addEventListener('keydown', onWindowKeydown)
  render(ComposerControls, props)
  await fireEvent.click(screen.getByRole('button', { name: /vendor\/current/ }))
  await fireEvent.keyDown(screen.getByRole('combobox'), { key: 'Escape' })
  window.removeEventListener('keydown', onWindowKeydown)
  expect(screen.queryByRole('combobox')).toBeNull()
  expect(onWindowKeydown).not.toHaveBeenCalled()
})

it('discards uncommitted picker input on Escape and blur', async () => {
  render(ComposerControls, props)
  const trigger = () => screen.getByRole('button', { name: /vendor\/current/ })
  await fireEvent.click(trigger())
  const input = screen.getByRole('combobox')
  await fireEvent.input(input, { target: { value: 'free text' } })
  await fireEvent.keyDown(input, { key: 'Escape' })
  expect(document.activeElement).toBe(trigger())
  await fireEvent.click(trigger())
  screen.getByRole('combobox').blur()
  await waitFor(() => expect(trigger()).toBeTruthy())
  expect(props.onmodel).not.toHaveBeenCalled()
})

it('shows disabled labels without looking up a provider or presenting fallback values', () => {
  render(ComposerControls, {
    ...props,
    provider: null,
    enabledProviders: ['openrouter', 'custom'],
    onproviderpick: vi.fn(),
  })
  expect(screen.getByText('Modelo').closest('button')?.disabled).toBe(true)
  expect(screen.getByText('Razonamiento').closest('button')?.disabled).toBe(true)
  expect(screen.getByRole('img').getAttribute('aria-label')).not.toContain(props.modelId)
  expect(invoke).not.toHaveBeenCalled()
})

it('keeps local model and unsupported reasoning read-only without probing a remote provider', () => {
  render(ComposerControls, { ...props, provider: 'local', modelId: 'on-device' })
  expect(screen.getByText('on-device').closest('button')?.disabled).toBe(true)
  expect(screen.getByText('No razona').closest('button')?.disabled).toBe(true)
  expect(invoke).not.toHaveBeenCalled()
})

it('shows measured input and the exact last model window, even after changing the selection', async () => {
  render(ComposerControls, {
    ...props,
    modelId: 'vendor/other',
    disabled: true,
    usage: { modelId: props.modelId, inputTokens: 64000 },
  })
  render(TooltipLayer)
  const meter = screen.getByRole('img')
  await waitFor(() => expect(meter.getAttribute('style')).toContain('--used: 32%'))
  expect(meter.textContent).toBe('')
  const details = meter.getAttribute('aria-label')
  expect(details).toContain('Última llamada · vendor/current')
  expect(details).toContain('Ventana de contexto: 200.000 tokens (Catálogo)')
  expect(details).toContain('Usados: 64.000 tokens (32%)')
  expect(details).toContain('Disponibles: 136.000 tokens')
  await fireEvent.pointerEnter(meter)
  expect((await screen.findByRole('tooltip')).textContent).toBe(details)
  await fireEvent.pointerLeave(meter)
  expect(screen.queryByRole('tooltip')).toBeNull()
  expect(screen.getAllByRole('button').every((button) => button.hasAttribute('disabled'))).toBe(
    true
  )
})

it('prefers a reported window and does not round small positive usage to zero', () => {
  render(ComposerControls, {
    ...props,
    usage: { modelId: props.modelId, inputTokens: 1, contextLimit: 5000 },
  })
  const details = screen.getByRole('img').getAttribute('aria-label')
  expect(details).toContain('Usados: 1 tokens (<1%)')
  expect(details).toContain('Disponibles: 4.999 tokens')
})

it.each([
  [69, 'low'],
  [70, 'high'],
  [90, 'full'],
])('colours the ring by how full the window is (%i%% → %s)', (inputTokens, level) => {
  render(ComposerControls, {
    ...props,
    usage: { modelId: props.modelId, inputTokens, contextLimit: 100 },
  })
  expect(screen.getByRole('img').className).toContain(`context--${level}`)
})

it('never infers a window from a similar model id', async () => {
  render(ComposerControls, { ...props, usage: { modelId: 'vendor/CURRENT', inputTokens: 64000 } })
  await waitFor(() => expect(invoke).toHaveBeenCalledWith('llm_model_catalog', expect.anything()))
  const meter = screen.getByRole('img')
  expect(meter.getAttribute('aria-label')).toContain('Usados: 64.000 tokens')
  expect(meter.getAttribute('aria-label')).toContain('Disponibles: —')
})

it.each([null, { modelId: props.modelId, inputTokens: null }])(
  'shows only a known window without input telemetry (%j)',
  async (usage) => {
    render(ComposerControls, { ...props, usage, draft: 'A draft is not a measurement' })
    const meter = screen.getByRole('img')
    await waitFor(() =>
      expect(meter.getAttribute('aria-label')).toContain('Ventana de contexto: 200.000 tokens')
    )
    expect(meter.getAttribute('aria-label')).toContain('Usados: —')
    expect(meter.getAttribute('aria-label')).toContain('Disponibles: —')
  }
)
