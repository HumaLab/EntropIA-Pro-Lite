import { cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/svelte'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { invoke } from '@tauri-apps/api/core'
import { locale } from '$lib/i18n'
import type { ExtractionSchema, TrialResult, TrialSample } from '$lib/extraction-schemas'
import SchemaTrialPanel from './SchemaTrialPanel.svelte'

const mockInvoke = vi.mocked(invoke)

const schema: ExtractionSchema = {
  id: 's1',
  name: 'Ficha',
  model: '',
  fields: [
    { name: 'barco', description: '', repeatable: false },
    { name: 'carga', description: '', repeatable: true },
  ],
}

function result(assetId: string, runNo: number, over: Partial<TrialResult> = {}): TrialResult {
  return {
    asset_id: assetId,
    run_no: runNo,
    schema_version_no: runNo,
    provider: 'openrouter',
    model_id: `acme/model-${runNo}`,
    params: { max_tokens: 4096, temperature: 0, top_p: null, reasoning: null },
    records: [{ barco: `${assetId}-run${runNo}`, carga: ['trigo', 'maíz'] }],
    error: null,
    created_at: 1000 * runNo,
    ...over,
  }
}

function sample(id: string, count: number, results: TrialResult[] = []): TrialSample {
  return {
    id,
    schema_id: 's1',
    created_at: 1_700_000_000_000,
    assets: Array.from({ length: count }, (_, index) => ({
      asset_id: `${id}-a${index + 1}`,
      item_id: `${id}-i${index + 1}`,
      item_title: `Parte ${id}-${index + 1}`,
    })),
    results,
  }
}

type RunArgs = { sampleId: string; assetId: string; runNo: number }

let stored: TrialSample[] | undefined
let created: TrialSample[]
let runAsset: (args: RunArgs) => Promise<TrialResult>
let fail: Record<string, unknown>

beforeEach(() => {
  locale.set('es')
  stored = []
  created = [sample('n1', 2)]
  runAsset = async ({ assetId, runNo }) => result(assetId, runNo)
  fail = {}
  mockInvoke.mockReset().mockImplementation(async (command: string, args?: unknown) => {
    if (command in fail) throw fail[command]
    switch (command) {
      case 'extraction_trial_samples_list':
        return stored
      case 'extraction_trial_sample_create':
        return created.shift()
      case 'extraction_trial_run_asset':
        return runAsset(args as RunArgs)
      case 'extraction_schema_versions_list':
        return [
          { id: 'v1', version_no: 1, created_at: 1, record_count: 0, fields: schema.fields },
          { id: 'v2', version_no: 2, created_at: 2, record_count: 0, fields: schema.fields },
        ]
      default:
        return undefined
    }
  })
})

/** Answers a manual run still owes: a panel waits for the one left in flight. */
let owed: Array<() => void> = []

afterEach(async () => {
  cleanup()
  owed.forEach((settle) => settle())
  owed = []
  await Promise.resolve()
})

const calls = (command: string) =>
  mockInvoke.mock.calls.filter(([name]) => name === command).map(([, args]) => args)
const button = (name: string) => screen.getByRole('button', { name })
const NEW = 'Procesar muestra aleatoria'
const RERUN = 'Volver a procesar esta muestra'

async function mount(props: Record<string, unknown> = {}) {
  const view = render(SchemaTrialPanel, {
    props: { schema, collectionIds: ['c1', 'c2'], ...props },
  })
  await waitFor(() => expect(calls('extraction_trial_samples_list')).toHaveLength(1))
  return view
}

/** A run whose assets settle one by one, when the test says so. */
function manualRuns() {
  const pending: Array<() => void> = []
  runAsset = ({ assetId, runNo }) =>
    new Promise((resolve) => {
      const settle = () => resolve(result(assetId, runNo))
      pending.push(settle)
      owed.push(settle)
    })
  return pending
}

describe('SchemaTrialPanel new sample', () => {
  it('creates it with the schema, collections and size, then runs every asset as run 1', async () => {
    await mount()
    await fireEvent.click(button('Tamaño de la muestra 5'))
    const options = await screen.findAllByRole('menuitemradio')
    expect(options.map((option) => option.textContent?.trim())).toEqual(
      Array.from({ length: 10 }, (_, index) => String(index + 1))
    )
    await fireEvent.click(options[1]!)
    await fireEvent.click(await screen.findByRole('button', { name: NEW }))

    expect(await screen.findByText('n1-a2-run1')).toBeInTheDocument()
    expect(calls('extraction_trial_sample_create')).toEqual([
      { schemaId: 's1', collectionIds: ['c1', 'c2'], size: 2 },
    ])
    expect(calls('extraction_trial_run_asset')).toEqual([
      { sampleId: 'n1', assetId: 'n1-a1', runNo: 1 },
      { sampleId: 'n1', assetId: 'n1-a2', runNo: 1 },
    ])
    expect(screen.queryByText(/Pediste/)).not.toBeInTheDocument()
  })

  it('says why the sample came out smaller than asked', async () => {
    await mount()
    await fireEvent.click(button(NEW))
    expect(await screen.findByText(/Pediste 5 documentos y la muestra tiene 2/)).toBeInTheDocument()
  })

  it('leaves the earlier sample selectable', async () => {
    stored = [sample('old', 1, [result('old-a1', 1)])]
    await mount()
    expect(await screen.findByText('old-a1-run1')).toBeInTheDocument()
    await fireEvent.click(button(NEW))
    expect(await screen.findByText('n1-a2-run1')).toBeInTheDocument()
    expect(screen.queryByText('old-a1-run1')).not.toBeInTheDocument()

    await fireEvent.click(await screen.findByRole('button', { name: /^Muestra Muestra 2/ }))
    const options = await screen.findAllByRole('menuitemradio')
    expect(options.map((option) => option.textContent?.trim())).toEqual([
      expect.stringMatching(/^Muestra 2 · .* · 2 documentos$/),
      expect.stringMatching(/^Muestra 1 · .* · 1 documento$/),
    ])
    await fireEvent.click(options[1]!)
    expect(await screen.findByText('old-a1-run1')).toBeInTheDocument()
  })

  it('ignores a second click while one is starting', async () => {
    const pending = manualRuns()
    await mount()
    const start = button(NEW)
    start.click()
    start.click()
    await waitFor(() => expect(pending).toHaveLength(1))
    expect(calls('extraction_trial_sample_create')).toHaveLength(1)
  })

  it('tells to run OCR when no document has text', async () => {
    fail['extraction_trial_sample_create'] = 'trial_no_text_assets'
    await mount()
    await fireEvent.click(button(NEW))
    expect(await screen.findByRole('alert')).toHaveTextContent(/OCR/)
    expect(calls('extraction_trial_run_asset')).toHaveLength(0)
    expect(button(NEW)).toBeEnabled()
  })
})

describe('SchemaTrialPanel same sample', () => {
  it('runs the same assets as the next run and shows both side by side', async () => {
    stored = [sample('old', 2, [result('old-a1', 1), result('old-a2', 1)])]
    await mount({ collectionIds: [] })
    await fireEvent.click(await screen.findByRole('button', { name: RERUN }))
    expect(await screen.findByText('old-a2-run2')).toBeInTheDocument()

    expect(calls('extraction_trial_sample_create')).toHaveLength(0)
    expect(calls('extraction_trial_run_asset')).toEqual([
      { sampleId: 'old', assetId: 'old-a1', runNo: 2 },
      { sampleId: 'old', assetId: 'old-a2', runNo: 2 },
    ])
    const first = screen.getByRole('columnheader', { name: /Prueba 1/ })
    expect(first).toHaveTextContent('v1')
    expect(first).toHaveTextContent('acme/model-1')
    expect(first).toHaveTextContent('openrouter')
    expect(first).toHaveTextContent('Temperatura 0')
    expect(first).toHaveTextContent('4096')
    expect(screen.getByRole('columnheader', { name: /Prueba 2/ })).toHaveTextContent('acme/model-2')
    const row = screen.getByRole('row', { name: /Parte old-1/ })
    expect(within(row).getByText('old-a1-run1')).toBeInTheDocument()
    expect(within(row).getByText('old-a1-run2')).toBeInTheDocument()
    expect(within(row).getAllByText('trigo; maíz')).toHaveLength(2)
  })

  it('discards the sample and shows the one left', async () => {
    stored = [sample('new', 1, [result('new-a1', 1)]), sample('old', 1, [result('old-a1', 1)])]
    await mount()
    await fireEvent.click(await screen.findByRole('button', { name: 'Descartar muestra' }))
    expect(await screen.findByText('old-a1-run1')).toBeInTheDocument()
    expect(calls('extraction_trial_sample_delete')).toEqual([{ sampleId: 'new' }])
    expect(screen.queryByText('new-a1-run1')).not.toBeInTheDocument()
  })

  it('tolerates a backend that lists nothing', async () => {
    stored = undefined
    await mount()
    expect(button(NEW)).toBeEnabled()
    expect(screen.queryByRole('button', { name: RERUN })).not.toBeInTheDocument()
    expect(screen.queryByRole('alert')).not.toBeInTheDocument()
  })
})

describe('SchemaTrialPanel run loop', () => {
  it('stops before the next asset and reports the lock', async () => {
    const pending = manualRuns()
    const onrunning = vi.fn()
    await mount({ onrunning })
    await fireEvent.click(button(NEW))
    await waitFor(() => expect(pending).toHaveLength(1))
    expect(onrunning).toHaveBeenLastCalledWith(true)
    expect(screen.getByRole('status')).toHaveTextContent('0 de 2')
    expect(button(NEW)).toBeDisabled()
    expect(button(RERUN)).toBeDisabled()
    expect(button('Descartar muestra')).toBeDisabled()

    await fireEvent.click(button('Detener'))
    pending[0]!()
    expect(await screen.findByText('n1-a1-run1')).toBeInTheDocument()
    await waitFor(() => expect(button(NEW)).toBeEnabled())
    expect(calls('extraction_trial_run_asset')).toHaveLength(1)
    expect(onrunning).toHaveBeenLastCalledWith(false)
    // The asset that never ran reads as a dash.
    expect(
      within(screen.getByRole('row', { name: /Parte n1-2/ })).getByText('—')
    ).toBeInTheDocument()
  })

  it('stops before the next asset when it unmounts', async () => {
    const pending = manualRuns()
    const onrunning = vi.fn()
    const { unmount } = await mount({ onrunning })
    await fireEvent.click(button(NEW))
    await waitFor(() => expect(pending).toHaveLength(1))
    unmount()
    expect(onrunning).toHaveBeenLastCalledWith(false)
    pending[0]!()
    await new Promise((resolve) => setTimeout(resolve))
    expect(calls('extraction_trial_run_asset')).toHaveLength(1)
  })

  it('waits for the asset an earlier mount left running before offering a rerun', async () => {
    stored = [sample('old', 1)]
    const pending = manualRuns()
    const { unmount } = await mount()
    await fireEvent.click(await screen.findByRole('button', { name: RERUN }))
    await waitFor(() => expect(pending).toHaveLength(1))
    unmount()

    render(SchemaTrialPanel, { props: { schema, collectionIds: ['c1'] } })
    expect(button(NEW)).toBeDisabled()
    expect(screen.getByRole('status')).toHaveTextContent('Se detiene al terminar')
    stored = [sample('old', 1, [result('old-a1', 1)])]
    pending[0]!()
    await waitFor(() => expect(button(NEW)).toBeEnabled())
    await fireEvent.click(button(RERUN))
    await waitFor(() => expect(calls('extraction_trial_run_asset')).toHaveLength(2))
    expect(calls('extraction_trial_run_asset')[1]).toMatchObject({ runNo: 2 })
    pending[1]!()
  })

  it('tells an unreadable reply apart from one without records', async () => {
    stored = [
      sample('old', 2, [
        result('old-a1', 1, { records: null, error: 'unreadable_reply' }),
        result('old-a2', 1, { records: [] }),
      ]),
    ]
    await mount()
    const cut = await screen.findByRole('row', { name: /Parte old-1/ })
    expect(cut).toHaveTextContent(/no se pudo leer.*maxTokens en Model Params/)
    expect(cut).not.toHaveTextContent('Sin registros')
    expect(screen.getByRole('row', { name: /Parte old-2/ })).toHaveTextContent('Sin registros')
  })

  it('releases a returned panel, and its lock, when the asset left running fails', async () => {
    stored = [sample('old', 2)]
    let reject!: (reason: unknown) => void
    runAsset = () => new Promise((_, no) => (reject = no))
    const { unmount } = await mount()
    await fireEvent.click(await screen.findByRole('button', { name: RERUN }))
    await waitFor(() => expect(reject).toBeDefined())
    unmount()
    const onrunning = vi.fn()
    render(SchemaTrialPanel, { props: { schema, collectionIds: ['c1'], onrunning } })
    expect(button(NEW)).toBeDisabled()
    expect(onrunning.mock.calls).toEqual([[true]])
    reject('boom')
    await waitFor(() => expect(button(NEW)).toBeEnabled())
    expect(onrunning.mock.calls).toEqual([[true], [false]])
    expect(calls('extraction_trial_run_asset')).toHaveLength(1)
  })

  it('shows a model failure in its cell and goes on', async () => {
    created = [sample('n1', 3)]
    runAsset = async ({ assetId, runNo }) => {
      if (assetId === 'n1-a1')
        return result(assetId, runNo, {
          records: null,
          error: 'provider_disabled: off',
          model_id: null,
          provider: null,
          params: null,
          schema_version_no: null,
        })
      if (assetId === 'n1-a2')
        return result(assetId, runNo, { records: null, error: 'no_source_text' })
      return result(assetId, runNo, { records: [] })
    }
    await mount()
    await fireEvent.click(button(NEW))
    const last = await screen.findByRole('row', { name: /Parte n1-3/ })
    await waitFor(() => expect(last).toHaveTextContent('Sin registros'))
    expect(screen.getByRole('row', { name: /Parte n1-1/ })).toHaveTextContent(
      /Proveedor deshabilitado/
    )
    expect(screen.getByRole('row', { name: /Parte n1-2/ })).toHaveTextContent(/no tiene texto/)
    expect(calls('extraction_trial_run_asset')).toHaveLength(3)
  })

  it('stops the loop when the command itself fails', async () => {
    fail['extraction_trial_run_asset'] = 'trial_not_found'
    await mount()
    await fireEvent.click(button(NEW))
    expect(await screen.findByRole('alert')).toHaveTextContent(/ya no existe/)
    expect(calls('extraction_trial_run_asset')).toHaveLength(1)
  })
})

describe('SchemaTrialPanel disabled reasons', () => {
  beforeEach(() => {
    stored = [sample('old', 1, [result('old-a1', 1)])]
  })

  it('without collections only the new sample is off', async () => {
    await mount({ collectionIds: [] })
    expect(await screen.findByRole('button', { name: RERUN })).toBeEnabled()
    expect(button(NEW)).toBeDisabled()
    expect(button(NEW)).toHaveAccessibleDescription(/al menos una colección/)
  })

  it('with the schema editor open both are off and it says to save first', async () => {
    await mount({ editing: true })
    expect(await screen.findByRole('button', { name: RERUN })).toBeDisabled()
    expect(button(NEW)).toBeDisabled()
    expect(button(NEW)).toHaveAccessibleDescription(/Guardá/)
    expect(button(RERUN)).toHaveAccessibleDescription(/Guardá/)
  })

  it('with the engine blocked both are off and it shows the reason', async () => {
    await mount({ blockedReason: 'Falta la clave' })
    expect(await screen.findByRole('button', { name: RERUN })).toBeDisabled()
    expect(button(NEW)).toBeDisabled()
    expect(screen.getByText('Falta la clave')).toBeVisible()
  })
})

describe('SchemaTrialPanel records', () => {
  it('marks issues, counts groups and opens the record read-only', async () => {
    const grouped: ExtractionSchema = {
      ...schema,
      fields: [
        schema.fields[0]!,
        {
          name: 'personas',
          description: '',
          repeatable: true,
          type: 'group',
          children: [{ name: 'nombre', description: '', repeatable: false }],
        },
      ],
    }
    stored = [
      sample('old', 1, [
        result('old-a1', 9, {
          records: [
            {
              barco: 'Luna',
              personas: [{ nombre: 'Ana' }, { nombre: 'Juan' }],
              _issues: [{ field: 'barco', code: 'not_allowed' }],
            },
          ],
        }),
      ]),
    ]
    await mount({ schema: grouped })
    const row = await screen.findByRole('row', { name: /Parte old-1/ })
    expect(
      within(row).getByRole('img', {
        name: 'Registro con observaciones: barco: valor no permitido',
      })
    ).toBeInTheDocument()
    expect(within(row).getByText('2')).toBeInTheDocument()

    await fireEvent.click(within(row).getByRole('button', { name: /^Ver registro/ }))
    const dialog = await screen.findByRole('dialog')
    expect(dialog).toHaveTextContent('Juan')
    expect(within(dialog).queryByRole('button', { name: 'Editar' })).not.toBeInTheDocument()
  })
})
