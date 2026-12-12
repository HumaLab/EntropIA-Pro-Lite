/** @vitest-environment jsdom */

import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/svelte'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { locale } from '$lib/i18n'
import type { ModelInfo } from '$lib/settings'

const { invokeMock } = vi.hoisted(() => ({ invokeMock: vi.fn() }))

vi.mock('@tauri-apps/api/core', () => ({
  invoke: invokeMock,
}))

import ModelPicker from './ModelPicker.svelte'

const SUGGESTED = [
  'openai/gpt-6-luna',
  'anthropic/claude-haiku-5.5',
  'google/gemini-2.5-flash-lite',
]
const OTHER = 'qwen/qwen-2.5-7b'

function catalog(): ModelInfo[] {
  return [
    { id: OTHER, name: 'Qwen 2.5 7B', context_length: 32768 },
    { id: 'openai/gpt-6-luna', name: 'GPT Luna', context_length: 1048576 },
    { id: 'anthropic/claude-haiku-5.5', name: 'Claude Haiku', context_length: 200000 },
    { id: 'google/gemini-2.5-flash-lite', name: 'Gemini Flash Lite', context_length: 1048576 },
    { id: 'acme/absent-1', name: 'Absent 1', context_length: 8000 },
  ]
}

function openrouterPicker(props: Record<string, unknown> = {}) {
  const onchoose = vi.fn()
  render(ModelPicker, {
    props: { route: 'openrouter', value: '', onchoose, label: 'Modelo', ...props },
  })
  return { onchoose }
}

function box(): HTMLInputElement {
  return screen.getByRole('combobox', { name: 'Modelo' }) as HTMLInputElement
}

function optionNames(): string[] {
  return screen.getAllByRole('option').map((option) => option.textContent?.trim() ?? '')
}

async function type(value: string) {
  await fireEvent.input(box(), { target: { value } })
}

beforeEach(() => {
  locale.set('es')
  invokeMock.mockReset()
  invokeMock.mockImplementation(async (command: string, args?: Record<string, string>) => {
    if (command === 'llm_model_catalog') {
      if (args?.source === 'custom' && args?.baseUrl === 'http://down') {
        throw new Error('catalog_unreachable: connection refused')
      }
      return catalog()
    }
    if (command === 'llm_local_model_ids') {
      return { generation: 'gemma-4-local', ocrCorrection: 'qwen-local' }
    }
    throw new Error(`unexpected invoke ${command}`)
  })
})

afterEach(() => {
  cleanup()
  document.querySelectorAll('[data-model-picker-test-card]').forEach((card) => card.remove())
})

describe('ModelPicker openrouter route (S5, S6)', () => {
  it('muestra el valor actual en el combobox', async () => {
    openrouterPicker({ value: OTHER })
    await waitFor(() => expect(invokeMock).toHaveBeenCalled())
    expect(box().value).toBe(OTHER)
  })

  it('con la consulta vacía ofrece las sugerencias presentes primero y luego el resto', async () => {
    openrouterPicker()
    await waitFor(() => expect(invokeMock).toHaveBeenCalled())

    await fireEvent.focus(box())

    await waitFor(() => expect(screen.getByRole('listbox')).toBeInTheDocument())
    const names = optionNames()
    expect(names.slice(0, 3)).toEqual(SUGGESTED.map((id) => expect.stringContaining(id)))
    // z-ai y minimax no están en este catálogo: no se inventan.
    expect(names.some((name) => name.includes('z-ai'))).toBe(false)
    // El resto del catálogo sigue después de las sugerencias.
    expect(names[names.length - 1]).toContain('acme/absent-1')
    expect(names.indexOf(names.find((name) => name.includes(OTHER))!)).toBeGreaterThan(2)
  })

  it('portals the list outside a clipping card and applies fixed viewport geometry', async () => {
    const card = document.createElement('div')
    card.className = 'card'
    card.dataset.modelPickerTestCard = ''
    document.body.append(card)
    render(ModelPicker, {
      target: card,
      props: { route: 'openrouter', value: '', onchoose: vi.fn(), label: 'Modelo' },
    })
    await waitFor(() => expect(invokeMock).toHaveBeenCalled())
    await fireEvent.focus(box())

    const popup = await screen
      .findByRole('listbox')
      .then((listbox) => listbox.closest('.model-picker__dropdown') as HTMLElement | null)
    expect(popup).not.toBeNull()
    expect(card.contains(popup)).toBe(false)
    expect(popup).toHaveStyle({ position: 'fixed' })
    expect(popup?.style.maxHeight).toMatch(/px$/)
    expect(popup?.style.width).toMatch(/px$/)
  })

  it('closes the portalled list on an outside pointer press', async () => {
    openrouterPicker()
    await waitFor(() => expect(invokeMock).toHaveBeenCalled())
    await fireEvent.focus(box())
    await screen.findByRole('listbox')

    const outside = document.createElement('button')
    document.body.append(outside)
    await fireEvent.pointerDown(outside)

    expect(screen.queryByRole('listbox')).not.toBeInTheDocument()
    outside.remove()
  })

  it('scrolls the keyboard-active option into view', async () => {
    const original = Object.getOwnPropertyDescriptor(HTMLElement.prototype, 'scrollIntoView')
    const scrollIntoView = vi.fn()
    Object.defineProperty(HTMLElement.prototype, 'scrollIntoView', {
      configurable: true,
      value: scrollIntoView,
    })

    try {
      openrouterPicker()
      await waitFor(() => expect(invokeMock).toHaveBeenCalled())
      await fireEvent.focus(box())
      await screen.findByRole('listbox')
      await fireEvent.keyDown(box(), { key: 'ArrowDown' })
      expect(scrollIntoView).toHaveBeenCalledWith({ block: 'nearest' })
    } finally {
      if (original) Object.defineProperty(HTMLElement.prototype, 'scrollIntoView', original)
      else Reflect.deleteProperty(HTMLElement.prototype, 'scrollIntoView')
    }
  })

  it('typing searches the whole catalog, not just the suggestions', async () => {
    openrouterPicker()
    await waitFor(() => expect(invokeMock).toHaveBeenCalled())

    await type('acme')
    await waitFor(() => {
      expect(optionNames()).toEqual(['acme/absent-1 · 8k'])
    })

    await type('qwen')
    await waitFor(() => {
      expect(optionNames()).toEqual([`${OTHER} · 32k`])
    })
  })

  it('caps the list at fifty rows and announces the remainder', async () => {
    const many: ModelInfo[] = Array.from({ length: 60 }, (_, index) => ({
      id: `qwen/qwen-filler-${index + 1}`,
      name: `Qwen Filler ${index + 1}`,
      context_length: 32768,
    }))
    invokeMock.mockImplementation(async (command: string) => {
      if (command === 'llm_model_catalog') return many
      throw new Error(`unexpected invoke ${command}`)
    })
    openrouterPicker()
    await waitFor(() => expect(invokeMock).toHaveBeenCalled())

    await type('qwen')

    expect(screen.getAllByRole('option')).toHaveLength(50)
    expect(screen.getByText('10 más: seguí escribiendo para acotar')).toBeInTheDocument()
  })

  it('solo se pueden elegir entradas del catálogo: el texto libre no viaja', async () => {
    const { onchoose } = openrouterPicker({ value: OTHER })
    await waitFor(() => expect(invokeMock).toHaveBeenCalled())

    await type('acme/fantasma-1')
    await waitFor(() => expect(screen.queryByRole('listbox')).not.toBeInTheDocument())
    await fireEvent.keyDown(box(), { key: 'Enter' })
    await fireEvent.blur(box())

    expect(onchoose).not.toHaveBeenCalled()
    expect(box().value).toBe(OTHER)
  })

  it('Enter elige el primer resultado y el mouse el que se toca', async () => {
    const { onchoose } = openrouterPicker()
    await waitFor(() => expect(invokeMock).toHaveBeenCalled())

    await type('luna')
    await waitFor(() => expect(screen.getByRole('listbox')).toBeInTheDocument())
    await fireEvent.keyDown(box(), { key: 'Enter' })

    expect(onchoose).toHaveBeenCalledTimes(1)
    expect(onchoose).toHaveBeenCalledWith('openai/gpt-6-luna')
  })

  it('avisa cuando el valor guardado no está en el catálogo y no lo reemplaza', async () => {
    const { onchoose } = openrouterPicker({ value: 'retirado/fuera-1' })
    await waitFor(() => expect(invokeMock).toHaveBeenCalled())

    expect(
      screen.getByText(
        '«retirado/fuera-1» no está en el catálogo: se mantiene hasta que elijas otro.'
      )
    ).toBeInTheDocument()
    expect(box().value).toBe('retirado/fuera-1')
    expect(onchoose).not.toHaveBeenCalled()
  })

  it('con allowEmpty la opción vacía hereda y Enter la elige', async () => {
    const { onchoose } = openrouterPicker({
      value: OTHER,
      allowEmpty: true,
      emptyLabel: 'Heredar general',
    })
    await waitFor(() => expect(invokeMock).toHaveBeenCalled())

    await fireEvent.focus(box())
    await waitFor(() => expect(screen.getByRole('listbox')).toBeInTheDocument())
    expect(optionNames()[0]).toBe('Heredar general')

    await type('')
    await fireEvent.keyDown(box(), { key: 'Enter' })
    expect(onchoose).toHaveBeenCalledWith('')
  })

  it('ante un error del catálogo lo informa y no acepta selección nueva', async () => {
    invokeMock.mockRejectedValueOnce(new Error('catalog_unreachable: boom'))
    const { onchoose } = openrouterPicker()
    await waitFor(() => {
      expect(
        screen.getByText(/No se pudo cargar el catálogo: catalog_unreachable: boom/)
      ).toBeInTheDocument()
    })

    expect(box()).toBeDisabled()
    await fireEvent.keyDown(box(), { key: 'Enter' })
    expect(onchoose).not.toHaveBeenCalled()
  })

  it('sin contexto publicado muestra solo el identificador, nunca NaN', async () => {
    invokeMock.mockImplementation(async (command: string) => {
      if (command === 'llm_model_catalog') return [{ id: 'qwen3:8b', name: 'qwen3:8b' }]
      if (command === 'llm_local_model_ids') return { generation: 'g', ocrCorrection: 'o' }
      throw new Error(`unexpected invoke ${command}`)
    })
    openrouterPicker()
    const input = await screen.findByRole('combobox')
    await waitFor(() => expect(input).toBeEnabled())
    await fireEvent.focus(input)
    await fireEvent.keyDown(input, { key: 'ArrowDown' })
    expect(await screen.findByRole('option', { name: 'qwen3:8b' })).toBeInTheDocument()
    expect(screen.queryByText(/NaN/)).toBeNull()
  })

  it('la nota de modo automático nombra el modelo local configurado, no uno fijo', async () => {
    invokeMock.mockImplementation(async (command: string) => {
      if (command === 'llm_model_catalog') return catalog()
      if (command === 'llm_local_model_ids') {
        return { generation: 'otro-modelo.gguf', ocrCorrection: 'qwen-local' }
      }
      throw new Error(`unexpected invoke ${command}`)
    })
    openrouterPicker({ autoNote: true })
    expect(
      await screen.findByText(
        'Modo automático: el modelo local (otro-modelo.gguf) responde primero; este campo edita el modelo remoto.'
      )
    ).toBeInTheDocument()
    expect(screen.queryByText(/Gemma/)).toBeNull()
  })

  it('la nota de modo automático de la corrección OCR nombra su modelo local', async () => {
    openrouterPicker({ autoNote: true, localSlot: 'ocrCorrection' })
    expect(
      await screen.findByText(
        'Modo automático: el modelo local (qwen-local) responde primero; este campo edita el modelo remoto.'
      )
    ).toBeInTheDocument()
  })

  it('mantiene el comportamiento de teclado: flechas, Escape y Tab', async () => {
    const onchoose = vi.fn()
    const view = render(ModelPicker, {
      props: { route: 'openrouter', value: '', onchoose, label: 'Modelo' },
    })
    await waitFor(() => expect(invokeMock).toHaveBeenCalled())

    await type('luna')
    await waitFor(() => expect(screen.getAllByRole('option')).toHaveLength(1))
    await fireEvent.keyDown(box(), { key: 'ArrowDown' })
    await fireEvent.keyDown(box(), { key: 'Enter' })
    expect(onchoose).toHaveBeenCalledWith('openai/gpt-6-luna')

    // El padre adopta lo elegido y el campo lo sigue: Escape restaura ese valor.
    await view.rerender({
      route: 'openrouter',
      value: 'openai/gpt-6-luna',
      onchoose,
      label: 'Modelo',
    })
    await type('otro-texto')
    await fireEvent.keyDown(box(), { key: 'Escape' })
    expect(box().value).toBe('openai/gpt-6-luna')
    expect(onchoose).toHaveBeenCalledTimes(1)
  })
})

describe('ModelPicker custom route (S4, S5)', () => {
  function customPicker(props: Record<string, unknown> = {}) {
    const onchoose = vi.fn()
    render(ModelPicker, {
      props: {
        route: 'custom',
        value: '',
        onchoose,
        label: 'Modelo',
        customUrl: 'http://127.0.0.1:11434',
        ...props,
      },
    })
    return { onchoose }
  }

  it('lista todo el catálogo sin sugerencias', async () => {
    customPicker()
    await waitFor(() => expect(screen.getByRole('combobox')).toBeInTheDocument())
    await fireEvent.focus(box())

    await waitFor(() => expect(screen.getByRole('listbox')).toBeInTheDocument())
    // Sin sugerencias: el catálogo tal cual viene.
    expect(optionNames()[0]).toContain(OTHER)
  })

  it('con un único modelo y el slot vacío lo selecciona automáticamente', async () => {
    invokeMock.mockImplementation(async (command: string) => {
      if (command === 'llm_model_catalog') {
        return [{ id: 'solo/unico', name: 'Único', context_length: 8000 }]
      }
      throw new Error(`unexpected invoke ${command}`)
    })
    const { onchoose } = customPicker()
    await waitFor(() => expect(onchoose).toHaveBeenCalledWith('solo/unico'))
  })

  it('no reemplaza un valor guardado ausente del catálogo y lo reporta', async () => {
    const { onchoose } = customPicker({ value: 'viejo/ausente' })
    await waitFor(() => expect(invokeMock).toHaveBeenCalled())

    expect(
      screen.getByText('«viejo/ausente» no está en el catálogo: se mantiene hasta que elijas otro.')
    ).toBeInTheDocument()
    expect(box().value).toBe('viejo/ausente')
    expect(onchoose).not.toHaveBeenCalled()
  })

  it('el error del servidor se muestra y no deja elegir', async () => {
    const { onchoose } = customPicker({ customUrl: 'http://down' })
    await waitFor(() => {
      expect(
        screen.getByText(/No se pudo cargar el catálogo: catalog_unreachable: connection refused/)
      ).toBeInTheDocument()
    })
    expect(box()).toBeDisabled()
    expect(onchoose).not.toHaveBeenCalled()
  })
})

describe('ModelPicker local route (S2)', () => {
  it('muestra el id de generación en solo lectura, sin combobox', async () => {
    render(ModelPicker, {
      props: {
        route: 'local',
        value: 'openai/gpt-6-luna',
        onchoose: vi.fn(),
        label: 'Modelo',
        localSlot: 'generation',
      },
    })

    await waitFor(() => expect(invokeMock).toHaveBeenCalledWith('llm_local_model_ids'))
    expect(screen.queryByRole('combobox')).not.toBeInTheDocument()
    expect(screen.getByText('gemma-4-local')).toBeInTheDocument()
    expect(screen.getByText('Lo ejecuta el motor local (solo lectura).')).toBeInTheDocument()
  })

  it('la corrección OCR muestra su propio id local', async () => {
    render(ModelPicker, {
      props: {
        route: 'local',
        value: '',
        onchoose: vi.fn(),
        label: 'Modelo',
        localSlot: 'ocrCorrection',
      },
    })

    await waitFor(() => expect(screen.getByText('qwen-local')).toBeInTheDocument())
  })
})

describe('ModelPicker merged mode (ENT-004b)', () => {
  function mergedPicker(props: Record<string, unknown> = {}) {
    const onpick = vi.fn()
    const onchoose = vi.fn()
    render(ModelPicker, {
      props: {
        route: 'openrouter',
        provider: 'openrouter',
        enabledProviders: ['openrouter', 'custom'],
        value: '',
        onchoose,
        onpick,
        label: 'Modelo',
        customUrl: 'http://127.0.0.1:11434',
        ...props,
      },
    })
    return { onpick, onchoose }
  }

  async function openList() {
    await waitFor(() => expect(screen.getByRole('combobox')).toBeEnabled())
    await fireEvent.focus(box())
    await waitFor(() => expect(screen.getByRole('listbox')).toBeInTheDocument())
  }

  it('fusiona los catálogos habilitados con insignia de procedencia', async () => {
    mergedPicker()
    await openList()

    const options = screen.getAllByRole('option')
    const texts = options.map((option) => option.textContent ?? '')
    // OpenRouter suggestions first, then the rest; every row names its provider.
    expect(texts.some((text) => text.includes(OTHER) && text.includes('OpenRouter'))).toBe(true)
    expect(texts.some((text) => text.includes(OTHER) && text.includes('Servidor propio'))).toBe(
      true
    )
    // Same id from both catalogs: two rows, one per provider — identity is
    // the pair, never the bare string.
    expect(texts.filter((text) => text.includes(OTHER))).toHaveLength(2)
    expect(texts.filter((text) => text.includes('acme/absent-1'))).toHaveLength(2)
  })

  it('la fila del proveedor actual lidera cuando ambos catálogos listan el mismo id', async () => {
    const { onpick } = mergedPicker({ provider: 'custom' })
    await openList()

    await type('luna')
    await waitFor(() => expect(screen.getAllByRole('option')).toHaveLength(2))
    // Custom leads: Enter keeps editing the custom slot, not the OpenRouter one.
    await fireEvent.keyDown(box(), { key: 'Enter' })
    expect(onpick).toHaveBeenCalledWith({
      provider: 'custom',
      modelId: 'openai/gpt-6-luna',
    })
  })

  it('las filas del servidor propio llevan su insignia y escriben proveedor y modelo juntos', async () => {
    invokeMock.mockImplementation(async (command: string, args?: Record<string, string>) => {
      if (command === 'llm_model_catalog') {
        if (args?.source === 'custom') return [{ id: 'acme/server-9', name: 'Server 9' }]
        return catalog()
      }
      if (command === 'llm_local_model_ids') {
        return { generation: 'gemma-4-local', ocrCorrection: 'qwen-local' }
      }
      throw new Error(`unexpected invoke ${command}`)
    })
    const { onpick, onchoose } = mergedPicker()
    await openList()

    const options = screen.getAllByRole('option')
    const custom = options.find((option) => (option.textContent ?? '').includes('acme/server-9'))
    expect(custom?.textContent).toContain('Servidor propio')
    await fireEvent.click(custom!)
    expect(onpick).toHaveBeenCalledTimes(1)
    expect(onpick).toHaveBeenCalledWith({ provider: 'custom', modelId: 'acme/server-9' })
    // Legacy callback stays silent: one commit, one shape.
    expect(onchoose).not.toHaveBeenCalled()
  })

  it('una fila OpenRouter escribe el proveedor openrouter con su slot', async () => {
    const { onpick } = mergedPicker({ value: '' })
    await openList()

    await type('luna')
    await waitFor(() => expect(screen.getAllByRole('option')).toHaveLength(2))
    // Both providers list it: the OpenRouter row comes first.
    await fireEvent.keyDown(box(), { key: 'Enter' })
    expect(onpick).toHaveBeenCalledWith({
      provider: 'openrouter',
      modelId: 'openai/gpt-6-luna',
    })
  })

  it('filtra por habilitados: sin el servidor propio no hay filas custom', async () => {
    mergedPicker({ enabledProviders: ['openrouter'] })
    await openList()

    const calls = invokeMock.mock.calls.filter(([command]) => command === 'llm_model_catalog')
    expect(calls.every(([, args]) => (args as Record<string, string>)?.source !== 'custom')).toBe(
      true
    )
    const texts = screen.getAllByRole('option').map((option) => option.textContent ?? '')
    expect(texts.some((text) => text.includes('Servidor propio'))).toBe(false)
  })

  it('un proveedor caído solo quita sus filas, el otro sigue elegible', async () => {
    invokeMock.mockImplementation(async (command: string, args?: Record<string, string>) => {
      if (command === 'llm_model_catalog') {
        if (args?.source === 'custom') throw new Error('catalog_unreachable: down')
        return catalog()
      }
      if (command === 'llm_local_model_ids') {
        return { generation: 'gemma-4-local', ocrCorrection: 'qwen-local' }
      }
      throw new Error(`unexpected invoke ${command}`)
    })
    const { onpick } = mergedPicker()
    await waitFor(() => expect(screen.getByRole('combobox')).toBeEnabled())
    await waitFor(() =>
      expect(screen.getByText(/No se pudo cargar el catálogo/)).toBeInTheDocument()
    )

    await fireEvent.focus(box())
    await waitFor(() => expect(screen.getByRole('listbox')).toBeInTheDocument())
    await type('luna')
    await fireEvent.keyDown(box(), { key: 'Enter' })
    expect(onpick).toHaveBeenCalledWith({
      provider: 'openrouter',
      modelId: 'openai/gpt-6-luna',
    })
  })

  it('dos flujos eligen proveedores distintos sin mezclarse', async () => {
    const first = mergedPicker({
      provider: 'custom',
      enabledProviders: ['openrouter', 'custom'],
      value: 'acme/server-2',
    })
    expect(box().value).toBe('acme/server-2')
    cleanup()
    invokeMock.mockImplementation(async (command: string) => {
      if (command === 'llm_model_catalog') return catalog()
      if (command === 'llm_local_model_ids') {
        return { generation: 'gemma-4-local', ocrCorrection: 'qwen-local' }
      }
      throw new Error(`unexpected invoke ${command}`)
    })
    const second = mergedPicker({ provider: 'openrouter', value: OTHER })
    expect(box().value).toBe(OTHER)
    expect(first.onpick).not.toHaveBeenCalled()
    expect(second.onpick).not.toHaveBeenCalled()
  })

  it('sin local ofrecido nunca aparece la insignia Local', async () => {
    mergedPicker({ localOffered: false })
    await openList()

    const texts = screen.getAllByRole('option').map((option) => option.textContent ?? '')
    expect(texts.some((text) => text.includes('Local'))).toBe(false)
    expect(invokeMock.mock.calls.some(([command]) => command === 'llm_local_model_ids')).toBe(false)
  })

  it('con local ofrecido la fila local escribe el proveedor local', async () => {
    const { onpick } = mergedPicker({ localOffered: true })
    await openList()

    const options = screen.getAllByRole('option')
    const local = options.find((option) => (option.textContent ?? '').includes('gemma-4-local'))
    expect(local?.textContent).toContain('Local')
    await fireEvent.click(local!)
    expect(onpick).toHaveBeenCalledWith({ provider: 'local', modelId: 'gemma-4-local' })
  })

  it('un valor guardado ausente del catálogo se reporta y no se reemplaza', async () => {
    const { onpick } = mergedPicker({ provider: 'custom', value: 'viejo/ausente' })
    await waitFor(() =>
      expect(
        screen.getByText(
          '«viejo/ausente» no está en el catálogo: se mantiene hasta que elijas otro.'
        )
      ).toBeInTheDocument()
    )
    expect(box().value).toBe('viejo/ausente')
    expect(onpick).not.toHaveBeenCalled()
  })

  it('no cambia de proveedor implícitamente: con pin custom y un solo row OpenRouter no adopta', async () => {
    invokeMock.mockImplementation(async (command: string, args?: Record<string, string>) => {
      if (command === 'llm_model_catalog') {
        if (args?.source === 'custom') return []
        return [{ id: 'google/gemma-4-26b-a4b-it', name: 'Gemma', context_length: 131072 }]
      }
      if (command === 'llm_local_model_ids') {
        return { generation: 'gemma-4-local', ocrCorrection: 'qwen-local' }
      }
      throw new Error(`unexpected invoke ${command}`)
    })
    const { onpick } = mergedPicker({ route: 'custom', provider: 'custom', value: '' })
    await waitFor(() =>
      expect(
        invokeMock.mock.calls.filter(([command]) => command === 'llm_model_catalog').length
      ).toBeGreaterThanOrEqual(2)
    )
    await new Promise((resolve) => setTimeout(resolve, 100))
    expect(box().value).toBe('')
    expect(onpick).not.toHaveBeenCalled()
    // Un pick deliberado sigue permitido: escribir y Enter sí viaja.
    await fireEvent.focus(box())
    await waitFor(() => expect(screen.getByRole('listbox')).toBeInTheDocument())
    await type('gemma')
    await waitFor(() => expect(screen.getByRole('option', { name: /gemma/ })).toBeInTheDocument())
    await fireEvent.keyDown(box(), { key: 'Enter' })
    expect(onpick).toHaveBeenCalledWith({
      provider: 'openrouter',
      modelId: 'google/gemma-4-26b-a4b-it',
    })
  })

  it('con allowEmpty el vacío intencional no se rellena aunque haya un solo row', async () => {
    invokeMock.mockImplementation(async (command: string, args?: Record<string, string>) => {
      if (command === 'llm_model_catalog') {
        if (args?.source === 'custom') return []
        return [{ id: 'google/gemma-4-26b-a4b-it', name: 'Gemma', context_length: 131072 }]
      }
      if (command === 'llm_local_model_ids') {
        return { generation: 'gemma-4-local', ocrCorrection: 'qwen-local' }
      }
      throw new Error(`unexpected invoke ${command}`)
    })
    const { onpick } = mergedPicker({
      provider: 'openrouter',
      value: '',
      allowEmpty: true,
      emptyLabel: 'Heredar general',
    })
    await waitFor(() =>
      expect(
        invokeMock.mock.calls.filter(([command]) => command === 'llm_model_catalog').length
      ).toBeGreaterThanOrEqual(2)
    )
    await new Promise((resolve) => setTimeout(resolve, 100))
    expect(box().value).toBe('')
    expect(onpick).not.toHaveBeenCalled()
  })

  it('con el único row del proveedor asignado y sin allowEmpty sí adopta', async () => {
    invokeMock.mockImplementation(async (command: string, args?: Record<string, string>) => {
      if (command === 'llm_model_catalog') {
        if (args?.source === 'custom') return []
        return [{ id: 'google/gemma-4-26b-a4b-it', name: 'Gemma', context_length: 131072 }]
      }
      if (command === 'llm_local_model_ids') {
        return { generation: 'gemma-4-local', ocrCorrection: 'qwen-local' }
      }
      throw new Error(`unexpected invoke ${command}`)
    })
    const { onpick } = mergedPicker({ provider: 'openrouter', value: '' })
    await waitFor(() =>
      expect(onpick).toHaveBeenCalledWith({
        provider: 'openrouter',
        modelId: 'google/gemma-4-26b-a4b-it',
      })
    )
  })
})
