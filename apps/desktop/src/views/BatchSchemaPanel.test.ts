/** @vitest-environment jsdom */

import { cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/svelte'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { locale } from '$lib/i18n'
import type { ModelInfo } from '$lib/settings'

const {
  listSchemasMock,
  saveSchemaMock,
  pageRecordsMock,
  listVersionsMock,
  testOpenrouterConnectionMock,
} = vi.hoisted(() => ({
  listSchemasMock: vi.fn(),
  saveSchemaMock: vi.fn(),
  pageRecordsMock: vi.fn(),
  listVersionsMock: vi.fn(),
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

vi.mock('$lib/extraction-schemas', async () => {
  const actual =
    await vi.importActual<typeof import('$lib/extraction-schemas')>('$lib/extraction-schemas')
  return {
    ...actual,
    listSchemas: listSchemasMock,
    saveSchema: saveSchemaMock,
    deleteSchema: vi.fn(),
    pageRecords: pageRecordsMock,
    listVersions: listVersionsMock,
  }
})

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
  pageRecordsMock.mockReset()
  pageRecordsMock.mockResolvedValue({ records: [], total: 0 })
  listVersionsMock.mockReset()
  listVersionsMock.mockResolvedValue([])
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

  it('al borrar el modelo propio hereda el de Esquemas sin cambiar de proveedor', async () => {
    customBackend()
    listSchemasMock.mockResolvedValue([
      { id: 'schema-1', name: 'Ficha', model: 'openai/gpt-general', fields: [] },
    ])
    render(BatchSchemaPanel, { props: { schemaId: 'schema-1' } })
    await fireEvent.click(await screen.findByRole('button', { name: /Editar/ }))
    const model = screen.getByRole('combobox', { name: 'Modelo' })
    await waitFor(() => expect(model).toHaveValue('acme/custom-x'))
    await fireEvent.focus(model)
    await fireEvent.click(
      await screen.findByRole('option', { name: /Modelo predeterminado de Esquemas/ })
    )
    expect(model).toHaveValue('')
    expect(model).toHaveAttribute('placeholder', 'Modelo predeterminado de Esquemas')
    await fireEvent.click(screen.getByRole('button', { name: /Guardar esquema/ }))

    await waitFor(() => expect(settingsSetMock).toHaveBeenCalledWith('schema_provider', 'custom'))
    expect(settingsSetMock).toHaveBeenCalledWith(
      'extraction_schema_model_custom_server:schema-1',
      ''
    )
    expect(saveSchemaMock).toHaveBeenCalledWith(
      expect.objectContaining({ model: 'openai/gpt-general' })
    )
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

async function keepFirstFields(count: number) {
  const buttons = screen.getAllByRole('button', { name: 'Eliminar campo' })
  for (const button of buttons.slice(count).reverse()) {
    await fireEvent.click(button)
  }
}

describe('BatchSchemaPanel schema guidance', () => {
  it('valida el ejemplo antes de guardar y conserva la guía al editar', async () => {
    render(BatchSchemaPanel)
    await fireEvent.click(screen.getByRole('button', { name: /Nuevo esquema/ }))
    await fireEvent.input(screen.getByLabelText('Nombre del esquema'), {
      target: { value: 'Ficha' },
    })
    await fireEvent.input(screen.getAllByLabelText('Campo')[0]!, { target: { value: ' barco ' } })
    const notes = 'No inferir nombres'
    await fireEvent.input(screen.getByLabelText(/Aclaraciones/), { target: { value: ' ' + notes } })
    const example = screen.getByLabelText(/Ejemplo de salida/)
    const save = screen.getByRole('button', { name: /Guardar esquema/ })
    for (const value of ['[', '{}', '[null]', '[{}]', '[{"otro":null}]', '[{"barco":[]}]']) {
      await fireEvent.input(example, { target: { value } })
      await fireEvent.click(save)
      expect(screen.getByRole('alert')).toHaveTextContent(/JSON/)
      expect(saveSchemaMock).not.toHaveBeenCalled()
      expect(settingsSetMock).not.toHaveBeenCalled()
    }

    const json = '[{"barco":"Luna"}]'
    await fireEvent.input(example, { target: { value: json + ' ' } })
    listSchemasMock.mockImplementation(async () => [
      { ...saveSchemaMock.mock.calls[0]![0], id: 'schema-1' },
    ])
    await fireEvent.click(save)
    expect(saveSchemaMock).toHaveBeenCalledWith(
      expect.objectContaining({ clarifications: notes, output_example_json: json })
    )
    await fireEvent.click(await screen.findByRole('button', { name: /Editar/ }))
    expect(screen.getByLabelText(/Aclaraciones/)).toHaveValue(notes)
    expect(screen.getByLabelText(/Ejemplo de salida/)).toHaveValue(json)
    for (const label of [/Aclaraciones/, /Ejemplo de salida/]) {
      await fireEvent.input(screen.getByLabelText(label), { target: { value: '  ' } })
    }
    await fireEvent.click(screen.getByRole('button', { name: /Guardar esquema/ }))
    expect(saveSchemaMock.mock.calls[1]![0]).not.toHaveProperty('clarifications')
    expect(saveSchemaMock.mock.calls[1]![0]).not.toHaveProperty('output_example_json')
  })
})

describe('BatchSchemaPanel field types (S-tipos)', () => {
  it('abre un esquema nuevo con tres campos de texto vacíos', async () => {
    render(BatchSchemaPanel)
    await fireEvent.click(screen.getByRole('button', { name: /Nuevo esquema/ }))

    const inputs = screen.getAllByRole('textbox', { name: 'Campo' })
    expect(inputs).toHaveLength(3)
    for (const input of inputs) expect(input).toHaveValue('')
    expect(screen.getAllByRole('button', { name: 'Tipo Texto' })).toHaveLength(3)
  })

  it('edita tipo, obligatoriedad y valores permitidos, y los guarda normalizados', async () => {
    render(BatchSchemaPanel)

    await fireEvent.click(screen.getByRole('button', { name: /Nuevo esquema/ }))

    await keepFirstFields(1)

    await fireEvent.input(screen.getByRole('textbox', { name: 'Campo' }), {
      target: { value: 'puerto' },
    })
    await fireEvent.input(
      screen.getByRole('textbox', { name: 'Valores permitidos (separados por comas)' }),
      { target: { value: ' Montevideo, Colonia,, ' } }
    )
    await fireEvent.click(screen.getByRole('checkbox', { name: 'Obligatorio' }))

    await fireEvent.input(screen.getByRole('textbox', { name: 'Nombre del esquema' }), {
      target: { value: 'Ficha' },
    })
    await fireEvent.click(screen.getByRole('button', { name: /Guardar esquema/ }))

    await waitFor(() => expect(saveSchemaMock).toHaveBeenCalledTimes(1))
    expect(saveSchemaMock).toHaveBeenCalledWith(
      expect.objectContaining({
        fields: [
          expect.objectContaining({
            name: 'puerto',
            type: 'text',
            required: true,
            allowed_values: ['Montevideo', 'Colonia'],
          }),
        ],
      })
    )
  })

  it('muestra los valores permitidos solo para campos de texto', async () => {
    listSchemasMock.mockResolvedValue([
      {
        id: 'schema-1',
        name: 'Ficha',
        model: '',
        fields: [{ name: 'cantidad', description: '', repeatable: false, type: 'number' }],
      },
    ])
    render(BatchSchemaPanel, { props: { schemaId: 'schema-1' } })

    await fireEvent.click(await screen.findByRole('button', { name: /Editar/ }))

    expect(screen.getByRole('button', { name: 'Tipo Número' })).toBeInTheDocument()
    expect(
      screen.queryByRole('textbox', { name: 'Valores permitidos (separados por comas)' })
    ).not.toBeInTheDocument()
  })
})

describe('BatchSchemaPanel record issues (S-avisos)', () => {
  it('marca la fila con un aviso accesible que nombra cada problema', async () => {
    listSchemasMock.mockResolvedValue([
      {
        id: 'schema-1',
        name: 'Ficha',
        model: '',
        fields: [
          { name: 'barco', description: '', repeatable: false },
          { name: 'carga', description: '', repeatable: true },
        ],
      },
    ])
    pageRecordsMock.mockResolvedValue({
      records: [
        {
          item_id: 'i1',
          item_title: 'Parte',
          asset_id: 'a1',
          record: {
            barco: 'X',
            carga: ['mal'],
            _issues: [{ field: 'carga', code: 'invalid_number' }],
          },
        },
        {
          item_id: 'i2',
          item_title: 'Otra',
          asset_id: 'a2',
          record: { barco: 'Y', carga: [] },
        },
      ],
      total: 2,
    })
    render(BatchSchemaPanel, { props: { schemaId: 'schema-1' } })

    await fireEvent.click(await screen.findByRole('button', { name: /Ver resultados/ }))

    const marker = await screen.findByRole('img', {
      name: 'Registro con observaciones: carga: número inválido',
    })
    expect(marker).toBeInTheDocument()
    // The clean row carries no marker.
    expect(screen.queryAllByRole('img')).toHaveLength(1)
  })
})

describe('BatchSchemaPanel field cards (reorder)', () => {
  async function openEditorWith(names: string[]) {
    render(BatchSchemaPanel)
    await fireEvent.click(screen.getByRole('button', { name: /Nuevo esquema/ }))
    await keepFirstFields(names.length)
    const inputs = screen.getAllByRole('textbox', { name: 'Campo' })
    expect(inputs).toHaveLength(names.length)
    for (let index = 0; index < names.length; index += 1) {
      await fireEvent.input(inputs[index]!, { target: { value: names[index]! } })
    }
  }

  function card(name: string) {
    return screen.getByRole('group', { name })
  }

  it('edita y duplica grupos sin compartir hijos ni perder el orden', async () => {
    await openEditorWith(['items'])
    await fireEvent.input(screen.getByLabelText('Nombre del esquema'), {
      target: { value: 'Ficha' },
    })
    await fireEvent.click(screen.getByRole('checkbox', { name: 'Puede repetirse' }))
    await fireEvent.click(screen.getByRole('button', { name: 'Tipo Texto' }))
    await fireEvent.click(await screen.findByText('Grupo'))
    expect(screen.getByRole('button', { name: 'Tipo Grupo' })).toBeDisabled()
    const save = screen.getByRole('button', { name: /Guardar esquema/ })
    await fireEvent.click(save)
    expect(screen.getByRole('alert')).toHaveTextContent(/grupo/)
    expect(saveSchemaMock).not.toHaveBeenCalled()
    const names = () => screen.getAllByLabelText('Campo')
    await fireEvent.input(names()[1]!, { target: { value: 'nombre' } })
    await fireEvent.input(screen.getByLabelText(/Valores permitidos/), {
      target: { value: 'a, b' },
    })
    await fireEvent.click(screen.getByRole('button', { name: 'Agregar campo hijo' }))
    await fireEvent.input(names()[2]!, { target: { value: 'cantidad' } })
    await fireEvent.click(within(card('Campo 2: cantidad')).getByRole('button', { name: 'Subir' }))
    await fireEvent.click(screen.getAllByRole('button', { name: 'Duplicar' })[0]!)
    await fireEvent.input(names()[4]!, { target: { value: 'otra' } })
    await fireEvent.click(screen.getAllByRole('button', { name: 'Eliminar campo' })[5]!)
    listSchemasMock.mockImplementation(async () => [
      { ...saveSchemaMock.mock.calls[0]![0], id: 'schema-1' },
    ])
    await fireEvent.click(save)
    const { fields } = saveSchemaMock.mock.calls[0]![0]
    expect(fields).toMatchObject([
      {
        type: 'group',
        repeatable: true,
        children: [{ name: 'cantidad' }, { name: 'nombre', allowed_values: ['a', 'b'] }],
      },
      { type: 'group', children: [{ name: 'otra' }] },
    ])
    expect(JSON.stringify(fields)).not.toContain('"key":')
    await fireEvent.click(await screen.findByRole('button', { name: /Editar/ }))
    expect(names().map((input) => (input as HTMLInputElement).value)).toEqual([
      'items',
      'cantidad',
      'nombre',
      fields[1].name,
      'otra',
    ])
  })

  it('mueve un campo hacia abajo con todos sus atributos y anuncia la posición', async () => {
    await openEditorWith(['sujeto', 'carga', 'destino'])

    const descriptions = screen.getAllByRole('textbox', { name: 'Qué es (ayuda al modelo)' })
    await fireEvent.input(descriptions[0]!, { target: { value: 'quién' } })
    await fireEvent.input(descriptions[1]!, { target: { value: 'qué' } })
    const required = screen.getAllByRole('checkbox', { name: 'Obligatorio' })
    await fireEvent.click(required[0]!)
    const repeatable = screen.getAllByRole('checkbox', { name: 'Puede repetirse' })
    await fireEvent.click(repeatable[1]!)
    const allowed = screen.getAllByRole('textbox', {
      name: 'Valores permitidos (separados por comas)',
    })
    await fireEvent.input(allowed[0]!, { target: { value: 'x, y' } })
    await fireEvent.input(allowed[1]!, { target: { value: 'z' } })

    const first = card('Campo 1: sujeto')
    await fireEvent.click(within(first).getByRole('button', { name: 'Bajar' }))

    // Order swapped, attributes traveled with their field.
    expect(card('Campo 1: carga')).toBeInTheDocument()
    expect(card('Campo 2: sujeto')).toBeInTheDocument()
    expect(card('Campo 3: destino')).toBeInTheDocument()
    const moved = card('Campo 2: sujeto')
    expect(within(moved).getByRole('textbox', { name: 'Qué es (ayuda al modelo)' })).toHaveValue(
      'quién'
    )
    expect(within(moved).getByRole('checkbox', { name: 'Obligatorio' })).toBeChecked()
    expect(within(moved).getByRole('checkbox', { name: 'Puede repetirse' })).not.toBeChecked()
    expect(
      within(moved).getByRole('textbox', { name: 'Valores permitidos (separados por comas)' })
    ).toHaveValue('x, y')
    const other = card('Campo 1: carga')
    expect(
      within(other).getByRole('textbox', { name: 'Valores permitidos (separados por comas)' })
    ).toHaveValue('z')

    // The moved card keeps focus on the same button, still enabled here.
    expect(document.activeElement).toBe(within(moved).getByRole('button', { name: 'Bajar' }))
    expect(screen.getByRole('status')).toHaveTextContent('sujeto movido a la posición 2 de 3')
  })

  it('mueve un campo hacia arriba y enfoca la tarjeta cuando el botón queda deshabilitado', async () => {
    await openEditorWith(['a', 'b'])
    const second = card('Campo 2: b')
    await fireEvent.click(within(second).getByRole('button', { name: 'Subir' }))
    const moved = card('Campo 1: b')
    expect(moved).toBeInTheDocument()
    expect(card('Campo 2: a')).toBeInTheDocument()
    // «Subir» is now disabled on the moved card: focus falls back to the card.
    expect(within(moved).getByRole('button', { name: 'Subir' })).toBeDisabled()
    expect(document.activeElement).toBe(moved)
    expect(screen.getByRole('status')).toHaveTextContent('b movido a la posición 1 de 2')
  })

  it('deshabilita Subir en la primera, Bajar en la última y Eliminar con un solo campo', async () => {
    await openEditorWith(['solo'])
    const only = card('Campo 1: solo')
    expect(within(only).getByRole('button', { name: 'Subir' })).toBeDisabled()
    expect(within(only).getByRole('button', { name: 'Bajar' })).toBeDisabled()
    expect(within(only).getByRole('button', { name: 'Eliminar campo' })).toBeDisabled()
    cleanup()

    await openEditorWith(['a', 'b'])
    const first = card('Campo 1: a')
    const second = card('Campo 2: b')
    expect(within(first).getByRole('button', { name: 'Subir' })).toBeDisabled()
    expect(within(first).getByRole('button', { name: 'Bajar' })).toBeEnabled()
    expect(within(second).getByRole('button', { name: 'Subir' })).toBeEnabled()
    expect(within(second).getByRole('button', { name: 'Bajar' })).toBeDisabled()
    expect(within(first).getByRole('button', { name: 'Eliminar campo' })).toBeEnabled()
  })

  it('mueve el tipo junto con el campo (número y texto)', async () => {
    listSchemasMock.mockResolvedValue([
      {
        id: 'schema-1',
        name: 'Ficha',
        model: '',
        fields: [
          { name: 'cantidad', description: '', repeatable: false, type: 'number' },
          { name: 'puerto', description: '', repeatable: false, type: 'text' },
        ],
      },
    ])
    render(BatchSchemaPanel, { props: { schemaId: 'schema-1' } })
    await fireEvent.click(await screen.findByRole('button', { name: /Editar/ }))
    await fireEvent.click(within(card('Campo 1: cantidad')).getByRole('button', { name: 'Bajar' }))
    const labels = screen
      .getAllByRole('button', { name: /Tipo/ })
      .map((button) => button.textContent?.trim())
    expect(card('Campo 1: puerto')).toBeInTheDocument()
    expect(card('Campo 2: cantidad')).toBeInTheDocument()
    expect(labels).toEqual(['Texto', 'Número'])
  })

  it('inserta un campo vacío debajo y enfoca su nombre', async () => {
    await openEditorWith(['a', 'b'])
    await fireEvent.click(
      within(card('Campo 1: a')).getByRole('button', { name: 'Insertar campo debajo' })
    )
    expect(card('Campo 1: a')).toBeInTheDocument()
    expect(card('Campo 2: Sin nombre')).toBeInTheDocument()
    expect(card('Campo 3: b')).toBeInTheDocument()
    const names = screen.getAllByRole('textbox', { name: 'Campo' })
    expect(names).toHaveLength(3)
    expect(names[1]).toHaveValue('')
    expect(document.activeElement).toBe(names[1])
  })

  it('agrega al final con foco en el nombre del campo nuevo', async () => {
    await openEditorWith(['a'])
    await fireEvent.click(screen.getByRole('button', { name: /Agregar campo/ }))
    const names = screen.getAllByRole('textbox', { name: 'Campo' })
    expect(names).toHaveLength(2)
    expect(document.activeElement).toBe(names[1])
  })

  it('duplica con el sufijo «(copia)» copiando todos los atributos', async () => {
    await openEditorWith(['sujeto'])
    await fireEvent.input(screen.getByRole('textbox', { name: 'Qué es (ayuda al modelo)' }), {
      target: { value: 'quién' },
    })
    await fireEvent.click(screen.getByRole('checkbox', { name: 'Obligatorio' }))
    await fireEvent.click(screen.getByRole('checkbox', { name: 'Puede repetirse' }))
    await fireEvent.input(
      screen.getByRole('textbox', { name: 'Valores permitidos (separados por comas)' }),
      { target: { value: 'x, y' } }
    )
    await fireEvent.click(within(card('Campo 1: sujeto')).getByRole('button', { name: 'Duplicar' }))
    const copy = card('Campo 2: sujeto (copia)')
    expect(copy).toBeInTheDocument()
    expect(within(copy).getByRole('textbox', { name: 'Campo' })).toHaveValue('sujeto (copia)')
    expect(within(copy).getByRole('textbox', { name: 'Qué es (ayuda al modelo)' })).toHaveValue(
      'quién'
    )
    expect(within(copy).getByRole('checkbox', { name: 'Obligatorio' })).toBeChecked()
    expect(within(copy).getByRole('checkbox', { name: 'Puede repetirse' })).toBeChecked()
    expect(
      within(copy).getByRole('textbox', { name: 'Valores permitidos (separados por comas)' })
    ).toHaveValue('x, y')
    expect(document.activeElement).toBe(within(copy).getByRole('textbox', { name: 'Campo' }))
  })

  it('elimina con foco en la tarjeta siguiente, o en la anterior si era la última', async () => {
    await openEditorWith(['a', 'b', 'c'])
    await fireEvent.click(
      within(card('Campo 2: b')).getByRole('button', { name: 'Eliminar campo' })
    )
    expect(screen.queryByRole('group', { name: 'Campo 2: b' })).not.toBeInTheDocument()
    const next = card('Campo 2: c')
    expect(document.activeElement).toBe(next)
    await fireEvent.click(within(next).getByRole('button', { name: 'Eliminar campo' }))
    const prev = card('Campo 1: a')
    expect(screen.queryByRole('group', { name: /c/ })).not.toBeInTheDocument()
    expect(document.activeElement).toBe(prev)
  })

  function mockCardRows(tops: number[], height = 40) {
    // jsdom no maqueta: cada tarjeta informa su banda vertical para que el
    // hueco de destino se calcule desde los puntos medios reales.
    const cards = screen
      .getAllByRole('group')
      .filter((element) => element.hasAttribute('data-field-key'))
    expect(cards).toHaveLength(tops.length)
    for (let index = 0; index < cards.length; index += 1) {
      const top = tops[index]!
      vi.spyOn(cards[index]!, 'getBoundingClientRect').mockReturnValue({
        x: 0,
        y: top,
        width: 400,
        height,
        top,
        right: 400,
        bottom: top + height,
        left: 0,
        toJSON: () => ({}),
      } as DOMRect)
    }
  }

  it('reordena con arrastre de puntero igual que con los botones', async () => {
    await openEditorWith(['sujeto', 'carga'])
    mockCardRows([0, 100])
    const source = card('Campo 1: sujeto')
    const sourceHandle = within(source).getByRole('button', {
      name: 'Arrastrar para reordenar',
    })
    await fireEvent.pointerDown(sourceHandle, { clientY: 20 })
    await fireEvent.pointerMove(sourceHandle, { clientY: 130 })
    // El indicador marca el hueco: después de la última tarjeta.
    const target = card('Campo 2: carga')
    expect(target.classList.contains('schema-field-card--drop-target')).toBe(true)
    expect(target.classList.contains('schema-field-card--drop-after')).toBe(true)
    await fireEvent.pointerUp(sourceHandle, { clientY: 130 })
    expect(card('Campo 1: carga')).toBeInTheDocument()
    expect(card('Campo 2: sujeto')).toBeInTheDocument()
    expect(screen.getByRole('status')).toHaveTextContent('sujeto movido a la posición 2 de 2')
    const movedHandle = within(card('Campo 2: sujeto')).getByRole('button', {
      name: 'Arrastrar para reordenar',
    })
    expect(document.activeElement).toBe(movedHandle)
  })

  it('el asa mueve el campo con el teclado (ArrowUp/ArrowDown)', async () => {
    await openEditorWith(['a', 'b'])
    const handle = within(card('Campo 2: b')).getByRole('button', {
      name: 'Arrastrar para reordenar',
    })
    await fireEvent.keyDown(handle, { key: 'ArrowUp' })
    expect(card('Campo 1: b')).toBeInTheDocument()
    expect(card('Campo 2: a')).toBeInTheDocument()
    expect(screen.getByRole('status')).toHaveTextContent('b movido a la posición 1 de 2')
  })

  it('Escape y pointercancel abortan el arrastre sin reordenar ni anunciar', async () => {
    await openEditorWith(['sujeto', 'carga'])
    mockCardRows([0, 100])
    const sourceHandle = within(card('Campo 1: sujeto')).getByRole('button', {
      name: 'Arrastrar para reordenar',
    })
    await fireEvent.pointerDown(sourceHandle, { clientY: 20 })
    await fireEvent.pointerMove(sourceHandle, { clientY: 130 })
    await fireEvent.keyDown(sourceHandle, { key: 'Escape' })
    await fireEvent.pointerUp(sourceHandle, { clientY: 130 })
    expect(card('Campo 1: sujeto')).toBeInTheDocument()
    expect(card('Campo 2: carga')).toBeInTheDocument()
    expect(screen.getByRole('status')).toHaveTextContent('')
    cleanup()

    await openEditorWith(['sujeto', 'carga'])
    mockCardRows([0, 100])
    const retryHandle = within(card('Campo 1: sujeto')).getByRole('button', {
      name: 'Arrastrar para reordenar',
    })
    await fireEvent.pointerDown(retryHandle, { clientY: 20 })
    await fireEvent.pointerMove(retryHandle, { clientY: 130 })
    await fireEvent.pointerCancel(retryHandle)
    await fireEvent.pointerUp(retryHandle, { clientY: 130 })
    expect(card('Campo 1: sujeto')).toBeInTheDocument()
    expect(card('Campo 2: carga')).toBeInTheDocument()
    expect(screen.getByRole('status')).toHaveTextContent('')
  })

  it('soltar en el mismo hueco no reordena ni anuncia', async () => {
    await openEditorWith(['sujeto', 'carga'])
    mockCardRows([0, 100])
    const sourceHandle = within(card('Campo 1: sujeto')).getByRole('button', {
      name: 'Arrastrar para reordenar',
    })
    await fireEvent.pointerDown(sourceHandle, { clientY: 20 })
    await fireEvent.pointerMove(sourceHandle, { clientY: 10 })
    await fireEvent.pointerUp(sourceHandle, { clientY: 10 })
    expect(card('Campo 1: sujeto')).toBeInTheDocument()
    expect(card('Campo 2: carga')).toBeInTheDocument()
    expect(screen.getByRole('status')).toHaveTextContent('')
  })

  it('las tarjetas compactas no muestran la cabecera «Campo N:» como texto', async () => {
    await openEditorWith(['sujeto'])
    // El grupo conserva el nombre accesible (posición + nombre)…
    expect(card('Campo 1: sujeto')).toBeInTheDocument()
    // …pero ya no hay una línea visible redundante con el nombre del input.
    expect(screen.queryByText('Campo 1: sujeto')).not.toBeInTheDocument()
    expect(screen.getByRole('textbox', { name: 'Campo' })).toHaveValue('sujeto')
  })

  it('guarda sin claves de cliente y en el orden nuevo', async () => {
    await openEditorWith(['sujeto', 'carga'])
    await fireEvent.input(
      screen.getAllByRole('textbox', { name: 'Valores permitidos (separados por comas)' })[0]!,
      { target: { value: 'x' } }
    )
    await fireEvent.click(within(card('Campo 1: sujeto')).getByRole('button', { name: 'Bajar' }))
    await fireEvent.input(screen.getByRole('textbox', { name: 'Nombre del esquema' }), {
      target: { value: 'Ficha' },
    })
    await fireEvent.click(screen.getByRole('button', { name: /Guardar esquema/ }))
    await waitFor(() => expect(saveSchemaMock).toHaveBeenCalledTimes(1))
    const payload = saveSchemaMock.mock.calls[0]![0] as { fields: unknown[] }
    expect(payload.fields).toEqual([
      expect.objectContaining({ name: 'carga', allowed_values: [] }),
      expect.objectContaining({ name: 'sujeto', allowed_values: ['x'] }),
    ])
    for (const field of payload.fields as Array<Record<string, unknown>>) {
      expect('key' in field).toBe(false)
    }
  })

  it('muestra las acciones en inglés con su etiqueta traducida', async () => {
    locale.set('en')
    try {
      render(BatchSchemaPanel)
      await fireEvent.click(screen.getByRole('button', { name: /New schema/ }))
      const first = within(screen.getByRole('group', { name: 'Field 1: Unnamed' }))
      for (const name of [
        'Move up',
        'Move down',
        'Insert field below',
        'Duplicate',
        'Delete field',
      ]) {
        expect(first.getByRole('button', { name })).toBeInTheDocument()
      }
      expect(first.getByRole('button', { name: 'Drag to reorder' })).toHaveAttribute(
        'data-tooltip',
        'Drag to reorder'
      )
    } finally {
      locale.set('es')
    }
  })
})

describe('BatchSchemaPanel trial (sample before the batch)', () => {
  const ficha = {
    id: 'schema-1',
    name: 'Ficha',
    model: '',
    fields: [{ name: 'barco', description: '', repeatable: false }],
  }

  it('offers the trial only once a saved schema is chosen', async () => {
    listSchemasMock.mockResolvedValue([ficha])
    render(BatchSchemaPanel, { props: { schemaId: '', collectionIds: ['c1'] } })
    await fireEvent.click(await screen.findByRole('button', { name: 'Esquema propio Ninguno' }))
    expect(screen.queryByText('Prueba con una muestra')).not.toBeInTheDocument()
    await fireEvent.click(await screen.findByRole('menuitemradio', { name: 'Ficha' }))
    expect(await screen.findByText('Prueba con una muestra')).toBeInTheDocument()
  })

  it('asks to save first while the editor is open', async () => {
    listSchemasMock.mockResolvedValue([ficha])
    render(BatchSchemaPanel, { props: { schemaId: 'schema-1', collectionIds: ['c1'] } })
    const start = await screen.findByRole('button', { name: 'Procesar muestra aleatoria' })
    expect(start).toBeEnabled()
    await fireEvent.click(screen.getByRole('button', { name: 'Editar' }))
    expect(start).toBeDisabled()
    expect(start).toHaveAccessibleDescription(/Guardá/)
    await fireEvent.click(screen.getByRole('button', { name: 'Cancelar' }))
    expect(start).toBeEnabled()
  })

  it('locks the schema controls while a trial runs', async () => {
    listSchemasMock.mockResolvedValue([ficha])
    let settle: (value: unknown) => void = () => {}
    invokeMock.mockImplementation(async (command: string) => {
      if (command === 'extraction_trial_sample_create')
        return {
          id: 't1',
          schema_id: 'schema-1',
          created_at: 1,
          assets: [{ asset_id: 'a1', item_id: 'i1', item_title: 'Parte' }],
          results: [],
        }
      if (command === 'extraction_trial_run_asset')
        return new Promise((resolve) => {
          settle = resolve
        })
      return undefined
    })
    render(BatchSchemaPanel, { props: { schemaId: 'schema-1', collectionIds: ['c1'] } })
    await fireEvent.click(await screen.findByRole('button', { name: 'Procesar muestra aleatoria' }))

    const controls = () => [
      screen.getByRole('button', { name: 'Esquema propio Ficha' }),
      screen.getByRole('button', { name: 'Nuevo esquema' }),
      screen.getByRole('button', { name: 'Editar' }),
      screen.getByRole('button', { name: 'Borrar el esquema y sus resultados' }),
    ]
    await waitFor(() =>
      expect(invokeMock).toHaveBeenCalledWith('extraction_trial_run_asset', {
        sampleId: 't1',
        assetId: 'a1',
        runNo: 1,
      })
    )
    for (const control of controls()) expect(control).toBeDisabled()

    settle({
      asset_id: 'a1',
      run_no: 1,
      schema_version_no: 1,
      provider: null,
      model_id: null,
      params: null,
      records: [],
      error: null,
      created_at: 1,
    })
    await waitFor(() => {
      for (const control of controls()) expect(control).toBeEnabled()
    })
  })
})

describe('BatchSchemaPanel schema trial', () => {
  it('keeps the schema locked while an asset left running settles', async () => {
    locale.set('es')
    let fail!: (reason: unknown) => void
    listSchemasMock.mockResolvedValue([{ id: 'lock', name: 'Ficha', model: '', fields: [] }])
    invokeMock.mockImplementation(async (command: string) => {
      if (command === 'extraction_trial_samples_list')
        return [
          {
            id: 'x',
            schema_id: 'lock',
            created_at: 1,
            results: [],
            assets: [{ asset_id: 'a', item_id: 'i', item_title: 'T' }],
          },
        ]
      if (command === 'extraction_trial_run_asset') return new Promise((_, no) => (fail = no))
      return undefined
    })
    listVersionsMock.mockResolvedValue([])
    const props = { schemaId: 'lock', collectionIds: ['c1'] }
    const first = render(BatchSchemaPanel, { props })
    await fireEvent.click(
      await screen.findByRole('button', { name: 'Volver a procesar esta muestra' })
    )
    await waitFor(() => expect(fail).toBeDefined())
    first.unmount()
    render(BatchSchemaPanel, { props })
    const edit = await screen.findByRole('button', { name: 'Editar' })
    await waitFor(() => expect(edit).toBeDisabled())
    fail('boom')
    await waitFor(() => expect(edit).toBeEnabled())
  })
})
