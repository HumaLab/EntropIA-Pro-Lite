/** @vitest-environment jsdom */

import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/svelte'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { locale } from '$lib/i18n'
import type { ModelInfo } from '$lib/settings'

const { listSchemasMock, saveSchemaMock, testOpenrouterConnectionMock } = vi.hoisted(() => ({
  listSchemasMock: vi.fn(),
  saveSchemaMock: vi.fn(),
  testOpenrouterConnectionMock: vi.fn(),
}))

const { invokeMock, settingsGetMock, settingsSetMock } = vi.hoisted(() => ({
  invokeMock: vi.fn(),
  settingsGetMock: vi.fn(),
  settingsSetMock: vi.fn(),
}))

vi.mock('@tauri-apps/api/core', () => ({
  invoke: invokeMock,
}))

vi.mock('$lib/extraction-schemas', () => ({
  listSchemas: listSchemasMock,
  saveSchema: saveSchemaMock,
  deleteSchema: vi.fn(),
  listRecords: vi.fn(),
  cellText: vi.fn(() => ''),
  recordsCsv: vi.fn(() => ''),
}))

vi.mock('$lib/settings', async () => {
  const actual = await vi.importActual<typeof import('$lib/settings')>('$lib/settings')
  return {
    ...actual,
    testOpenrouterConnection: testOpenrouterConnectionMock,
    settingsGet: settingsGetMock,
    settingsSet: settingsSetMock,
  }
})

import BatchSchemaPanel from './BatchSchemaPanel.svelte'

const LUNA = 'openai/gpt-5.6-luna-pro'

function catalog(): ModelInfo[] {
  const filler = Array.from({ length: 20 }, (_, index) => ({
    id: `meta-llama/llama-filler-${index + 1}`,
    name: `Llama Filler ${index + 1}`,
    context_length: 131072,
  }))
  return [
    ...filler,
    { id: 'qwen/qwen-2.5-7b', name: 'Qwen 2.5 7B', context_length: 32768 },
    { id: LUNA, name: 'GPT Luna Pro', context_length: 1048576 },
  ]
}

beforeEach(() => {
  locale.set('es')
  listSchemasMock.mockReset()
  listSchemasMock.mockResolvedValue([])
  saveSchemaMock.mockReset()
  saveSchemaMock.mockImplementation(async (schema: { name: string; model: string }) => ({
    ...schema,
    id: 'schema-1',
  }))
  testOpenrouterConnectionMock.mockReset()
  testOpenrouterConnectionMock.mockResolvedValue(catalog())
  settingsGetMock.mockReset().mockResolvedValue(null)
  settingsSetMock.mockReset().mockResolvedValue(undefined)
  invokeMock.mockReset()
  invokeMock.mockImplementation(async (command: string) => {
    if (command === 'llm_model_catalog') return catalog()
    if (command === 'llm_local_model_ids') {
      return { generation: 'gemma-local', ocrCorrection: 'qwen-local' }
    }
    throw new Error(`unexpected invoke ${command}`)
  })
})

afterEach(() => {
  cleanup()
})

describe('BatchSchemaPanel schema picker', () => {
  it('draws the schema choice with the shared SelectTrigger', async () => {
    render(BatchSchemaPanel)

    const trigger = await screen.findByRole('button', { name: 'Esquema propio Ninguno' })
    expect(trigger).toHaveClass('select-trigger')
    expect(trigger).toHaveAttribute('aria-haspopup', 'menu')
  })
})

describe('BatchSchemaPanel custom-server slot (S3, S4)', () => {
  function customBackend() {
    settingsGetMock.mockImplementation(async (key: string) => {
      if (key === 'llm_mode') return 'openrouter'
      if (key === 'openai_compatible_base_url') return 'http://127.0.0.1:11434'
      if (key === 'extraction_schema_model_custom_server:schema-1') return 'acme/custom-x'
      return null
    })
  }

  it('guarda el modelo del servidor propio en su propia clave sin tocar la columna', async () => {
    customBackend()
    render(BatchSchemaPanel)

    await fireEvent.click(screen.getByRole('button', { name: /Nuevo esquema/ }))

    const model = screen.getByRole('combobox', { name: 'Modelo' }) as HTMLInputElement
    await waitFor(() =>
      expect(invokeMock).toHaveBeenCalledWith('llm_model_catalog', {
        source: 'custom',
        baseUrl: 'http://127.0.0.1:11434',
      })
    )
    await waitFor(() => expect(model).toBeEnabled())

    // La columna OpenRouter queda vacía: el slot propio viaja a su clave.
    await fireEvent.focus(model)
    await fireEvent.input(model, { target: { value: 'luna' } })
    await fireEvent.keyDown(model, { key: 'Enter' })
    expect(model.value).toBe(LUNA)

    await fireEvent.input(screen.getByRole('textbox', { name: 'Nombre del esquema' }), {
      target: { value: 'Ficha de barco' },
    })
    await fireEvent.click(screen.getByRole('button', { name: /Guardar esquema/ }))

    await waitFor(() => expect(saveSchemaMock).toHaveBeenCalledTimes(1))
    expect(saveSchemaMock).toHaveBeenCalledWith(expect.objectContaining({ model: '' }))
    await waitFor(() =>
      expect(settingsSetMock).toHaveBeenCalledWith(
        'extraction_schema_model_custom_server:schema-1',
        LUNA
      )
    )
    // The pick wrote the provider pin together with the slot.
    expect(settingsSetMock).toHaveBeenCalledWith('schema_provider', 'custom')
  })

  it('picking an OpenRouter row pins the flow back and keeps the column', async () => {
    customBackend()
    render(BatchSchemaPanel)

    await fireEvent.click(screen.getByRole('button', { name: /Nuevo esquema/ }))

    const model = screen.getByRole('combobox', { name: 'Modelo' }) as HTMLInputElement
    await waitFor(() => expect(model).toBeEnabled())
    // The legacy route is custom, so its rows lead; scroll past them to the
    // OpenRouter row with the same id and choose that one instead.
    await fireEvent.focus(model)
    await waitFor(() => expect(screen.getByRole('listbox')).toBeInTheDocument())
    const openrouterRow = screen
      .getAllByRole('option')
      .find(
        (option) =>
          (option.textContent ?? '').includes(LUNA) &&
          (option.textContent ?? '').includes('OpenRouter')
      )
    expect(openrouterRow).toBeDefined()
    await fireEvent.click(openrouterRow!)
    expect(model.value).toBe(LUNA)

    await fireEvent.input(screen.getByRole('textbox', { name: 'Nombre del esquema' }), {
      target: { value: 'Ficha de barco' },
    })
    await fireEvent.click(screen.getByRole('button', { name: /Guardar esquema/ }))

    // The column carries the id; the pin names OpenRouter.
    await waitFor(() => expect(saveSchemaMock).toHaveBeenCalledTimes(1))
    expect(saveSchemaMock).toHaveBeenCalledWith(expect.objectContaining({ model: LUNA }))
    await waitFor(() =>
      expect(settingsSetMock).toHaveBeenCalledWith('schema_provider', 'openrouter')
    )
  })

  it('shows the translated sentence for a routing failure', async () => {
    customBackend()
    saveSchemaMock.mockRejectedValueOnce(
      new Error('provider_disabled: the custom provider is disabled')
    )
    render(BatchSchemaPanel)

    await fireEvent.click(screen.getByRole('button', { name: /Nuevo esquema/ }))
    await fireEvent.input(screen.getByRole('textbox', { name: 'Nombre del esquema' }), {
      target: { value: 'Ficha de barco' },
    })
    await fireEvent.click(screen.getByRole('button', { name: /Guardar esquema/ }))

    expect(
      await screen.findByText(
        'Proveedor deshabilitado: habilitalo en Configuración para volver a usarlo, sin perder tus modelos.'
      )
    ).toBeInTheDocument()
  })

  it('muestra el slot propio guardado y avisa si ya no está en el servidor', async () => {
    customBackend()
    listSchemasMock.mockResolvedValue([
      { id: 'schema-1', name: 'Ficha', model: 'openai/gpt-general', fields: [] },
    ])
    render(BatchSchemaPanel, { props: { schemaId: 'schema-1' } })

    await fireEvent.click(await screen.findByRole('button', { name: /Editar/ }))

    const model = screen.getByRole('combobox', { name: 'Modelo' }) as HTMLInputElement
    await waitFor(() => expect(model).toHaveValue('acme/custom-x'))
    expect(
      screen.getByText('«acme/custom-x» no está en el catálogo: se mantiene hasta que elijas otro.')
    ).toBeInTheDocument()
  })
})

describe('BatchSchemaPanel model field', () => {
  it('guarda el modelo elegido con el esquema', async () => {
    render(BatchSchemaPanel)

    await fireEvent.click(screen.getByRole('button', { name: /Nuevo esquema/ }))

    const model = screen.getByRole('combobox', { name: 'Modelo' }) as HTMLInputElement
    await waitFor(() =>
      expect(invokeMock).toHaveBeenCalledWith('llm_model_catalog', {
        source: 'openrouter',
        baseUrl: '',
      })
    )

    await fireEvent.focus(model)
    await fireEvent.input(model, { target: { value: 'luna' } })
    await fireEvent.keyDown(model, { key: 'Enter' })
    expect(model.value).toBe(LUNA)

    await fireEvent.input(screen.getByRole('textbox', { name: 'Nombre del esquema' }), {
      target: { value: 'Ficha de barco' },
    })
    await fireEvent.click(screen.getByRole('button', { name: /Guardar esquema/ }))

    await waitFor(() => expect(saveSchemaMock).toHaveBeenCalledTimes(1))
    expect(saveSchemaMock).toHaveBeenCalledWith(
      expect.objectContaining({ name: 'Ficha de barco', model: LUNA })
    )
  })
})
