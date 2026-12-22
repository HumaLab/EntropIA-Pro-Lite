/** @vitest-environment jsdom */

import { cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/svelte'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { locale, t } from '$lib/i18n'
import type { ExtractionRecordRow, ExtractionSchema } from '$lib/extraction-schemas'

const {
  editMock,
  restoreMock,
  pageRecordsMock,
  listVersionsMock,
  fetchAllRecordsMock,
  saveMock,
  writeFileMock,
  revalidateRecordsMock,
} = vi.hoisted(() => ({
  editMock: vi.fn(),
  restoreMock: vi.fn(),
  pageRecordsMock: vi.fn(),
  listVersionsMock: vi.fn(),
  fetchAllRecordsMock: vi.fn(),
  saveMock: vi.fn(),
  writeFileMock: vi.fn(),
  revalidateRecordsMock: vi.fn(),
}))

vi.mock('@tauri-apps/plugin-dialog', () => ({ save: saveMock }))
vi.mock('@tauri-apps/plugin-fs', () => ({ writeFile: writeFileMock }))

vi.mock('$lib/extraction-schemas', async () => {
  const actual =
    await vi.importActual<typeof import('$lib/extraction-schemas')>('$lib/extraction-schemas')
  return {
    ...actual,
    editExtractionRecord: editMock,
    restoreExtractionRecord: restoreMock,
    pageRecords: pageRecordsMock,
    listVersions: listVersionsMock,
    fetchAllRecords: fetchAllRecordsMock,
    revalidateRecords: revalidateRecordsMock,
  }
})

import SchemaResultsExplorer from './SchemaResultsExplorer.svelte'

const schema: ExtractionSchema = {
  id: 's1',
  name: 'Ficha',
  model: '',
  fields: [
    { name: 'barco', description: '', repeatable: false },
    { name: 'carga', description: '', repeatable: true },
  ],
}

function row(title: string, overrides: Partial<ExtractionRecordRow> = {}): ExtractionRecordRow {
  return {
    item_id: `i-${title}`,
    item_title: title,
    asset_id: `a-${title}`,
    // The field value differs from the title on purpose: both paint as
    // cells, so a shared text would match twice in the table.
    record: { barco: `${title}-barco`, carga: [] },
    version_no: 2,
    run_created_at: 1000,
    ...overrides,
  }
}

beforeEach(() => {
  locale.set('es')
  editMock.mockReset()
  restoreMock.mockReset()
  pageRecordsMock.mockReset()
  listVersionsMock.mockReset()
  fetchAllRecordsMock.mockReset()
  revalidateRecordsMock.mockReset()
  saveMock.mockReset()
  writeFileMock.mockReset()
  listVersionsMock.mockResolvedValue([
    { id: 'v1', version_no: 1, created_at: 100, record_count: 3 },
    { id: 'v2', version_no: 2, created_at: 200, record_count: 5 },
  ])
  pageRecordsMock.mockResolvedValue({ records: [], total: 0 })
})

afterEach(() => {
  cleanup()
})

describe('SchemaResultsExplorer table', () => {
  it('shows one row per record with the version column and the issue marker', async () => {
    pageRecordsMock.mockResolvedValue({
      records: [
        row('Parte', {
          record: {
            barco: 'X',
            carga: ['mal'],
            _issues: [{ field: 'carga', code: 'invalid_number' }],
          },
        }),
        row('Otra', { version_no: null, run_created_at: null }),
      ],
      total: 2,
    })
    render(SchemaResultsExplorer, { props: { schema } })

    expect(await screen.findByText('Parte')).toBeInTheDocument()
    expect(screen.getByText('Otra')).toBeInTheDocument()
    // The version column names the content version, or a dash for legacy.
    expect(screen.getByRole('columnheader', { name: 'Versión' })).toBeInTheDocument()
    expect(screen.getAllByText('2')).toHaveLength(1)
    expect(screen.getByText('—')).toBeInTheDocument()
    const marker = screen.getByRole('img', {
      name: 'Registro con observaciones: carga: número inválido',
    })
    expect(marker).toBeInTheDocument()
    expect(screen.getByText('2 filas')).toBeInTheDocument()
  })

  it('shows the filtered empty state with a button that clears the filters', async () => {
    pageRecordsMock.mockResolvedValue({ records: [], total: 0 })
    render(SchemaResultsExplorer, { props: { schema } })

    await fireEvent.click(screen.getByRole('checkbox', { name: 'Solo con problemas' }))

    expect(
      await screen.findByText('Ningún resultado coincide con los filtros: ajustalos o limpialos.')
    ).toBeInTheDocument()
    await fireEvent.click(screen.getByRole('button', { name: 'Limpiar filtros' }))
    await waitFor(() => expect(pageRecordsMock).toHaveBeenLastCalledWith('s1', 0, 50, {}))
  })
})

describe('SchemaResultsExplorer filters', () => {
  it('searches through the shared SearchBar debounce', async () => {
    pageRecordsMock.mockResolvedValue({ records: [], total: 0 })
    render(SchemaResultsExplorer, { props: { schema } })

    await fireEvent.input(screen.getByRole('searchbox', { name: 'Buscar en los resultados' }), {
      target: { value: 'yerba' },
    })

    await waitFor(
      () => expect(pageRecordsMock).toHaveBeenCalledWith('s1', 0, 50, { query: 'yerba' }),
      { timeout: 2000 }
    )
  })

  it('toggles issues-only and resets to the first page', async () => {
    pageRecordsMock.mockResolvedValue({
      records: [row('Décima')],
      total: 120,
    })
    render(SchemaResultsExplorer, { props: { schema } })
    await screen.findByText('Décima')

    await fireEvent.click(screen.getByRole('button', { name: 'Página siguiente' }))
    expect(pageRecordsMock).toHaveBeenLastCalledWith('s1', 50, 50, {})

    await fireEvent.click(screen.getByRole('checkbox', { name: 'Solo con problemas' }))
    await waitFor(() =>
      expect(pageRecordsMock).toHaveBeenLastCalledWith('s1', 0, 50, { issues_only: true })
    )
  })

  it('filters by version, including legacy rows', async () => {
    pageRecordsMock.mockResolvedValue({ records: [], total: 0 })
    render(SchemaResultsExplorer, { props: { schema } })
    await waitFor(() => expect(pageRecordsMock).toHaveBeenCalled())

    await fireEvent.click(screen.getByRole('button', { name: 'Versión Todas las versiones' }))
    await fireEvent.click(
      await screen.findByRole('menuitemradio', { name: 'Sin versión (legado)' })
    )

    await waitFor(() =>
      expect(pageRecordsMock).toHaveBeenLastCalledWith('s1', 0, 50, { version: 'legacy' })
    )
  })

  it('discards a stale page that resolves after the filters changed', async () => {
    const fresh = row('Fresco')
    const stale = row('Viejo')
    let resolveFirst!: (value: { records: ExtractionRecordRow[]; total: number }) => void
    pageRecordsMock.mockImplementationOnce(
      () => new Promise((resolve) => void (resolveFirst = resolve))
    )
    pageRecordsMock.mockResolvedValue({ records: [fresh], total: 1 })
    render(SchemaResultsExplorer, { props: { schema } })
    await waitFor(() => expect(pageRecordsMock).toHaveBeenCalledTimes(1))

    // The filters change while the first page is still in flight.
    await fireEvent.click(screen.getByRole('checkbox', { name: 'Solo con problemas' }))
    await screen.findByText('Fresco')

    // The late first page must never paint over the current filters.
    resolveFirst({ records: [stale], total: 99 })
    await waitFor(() => expect(screen.getByText('1 filas')).toBeInTheDocument())
    expect(screen.queryByText('Viejo')).not.toBeInTheDocument()
    expect(screen.getByText('Fresco')).toBeInTheDocument()
  })
})

describe('SchemaResultsExplorer exports', () => {
  it('downloads JSON for every filtered record keeping _issues and the version', async () => {
    const records = [
      row('Parte', {
        record: {
          barco: 'X',
          carga: ['mal'],
          _issues: [{ field: 'carga', code: 'invalid_number' }],
        },
      }),
    ]
    pageRecordsMock.mockResolvedValue({ records, total: 1 })
    fetchAllRecordsMock.mockResolvedValue(records)
    saveMock.mockResolvedValue('/tmp/ficha.json')
    render(SchemaResultsExplorer, { props: { schema } })
    await screen.findByText('Parte')

    await fireEvent.click(screen.getByRole('button', { name: 'Descargar JSON' }))

    await waitFor(() => expect(fetchAllRecordsMock).toHaveBeenCalledWith('s1', {}))
    expect(saveMock).toHaveBeenCalledWith({
      defaultPath: 'Ficha.json',
      filters: [{ name: 'JSON', extensions: ['json'] }],
    })
    await waitFor(() => expect(writeFileMock).toHaveBeenCalledTimes(1))
    const written = new TextDecoder().decode(writeFileMock.mock.calls[0]![1] as Uint8Array)
    expect(JSON.parse(written)).toEqual([
      {
        document: 'Parte',
        version_no: 2,
        record: {
          barco: 'X',
          carga: ['mal'],
          _issues: [{ field: 'carga', code: 'invalid_number' }],
        },
      },
    ])
  })

  it('downloads JSONL through the same dialog with its own extension', async () => {
    pageRecordsMock.mockResolvedValue({ records: [row('Parte')], total: 1 })
    fetchAllRecordsMock.mockResolvedValue([row('Parte')])
    saveMock.mockResolvedValue('/tmp/ficha.jsonl')
    render(SchemaResultsExplorer, { props: { schema } })
    await screen.findByText('Parte')

    await fireEvent.click(screen.getByRole('button', { name: 'Descargar JSONL' }))

    expect(saveMock).toHaveBeenCalledWith({
      defaultPath: 'Ficha.jsonl',
      filters: [{ name: 'JSONL', extensions: ['jsonl'] }],
    })
    await waitFor(() => expect(writeFileMock).toHaveBeenCalledTimes(1))
  })
})

const historical = row('Histórico', {
  id: 'r1',
  edited: true,
  record: {
    lotes: [{ origen: { lugar: 'Córdoba' } }, { origen: null }],
    _issues: [{ field: 'lotes', code: 'missing_required' }],
  },
})

async function openRecord(record = historical) {
  listVersionsMock.mockResolvedValue([
    {
      version_no: 2,
      fields: [
        {
          name: 'lotes',
          type: 'group',
          repeatable: true,
          children: [
            {
              name: 'origen',
              type: 'group',
              repeatable: false,
              children: [{ name: 'lugar', repeatable: false }],
            },
          ],
        },
      ],
    },
  ])
  pageRecordsMock.mockResolvedValue({ records: [record], total: 1 })
  render(SchemaResultsExplorer, { props: { schema } })
  await fireEvent.click(await screen.findByRole('button', { name: t('batch.schemaRecordDetails') }))
  return within(screen.getByRole('dialog'))
}

describe('SchemaResultsExplorer nested records', () => {
  it('uses the producing version, keeps the draft on failure and only saves explicit changes', async () => {
    const dialog = await openRecord()
    expect(dialog.getByText('Córdoba')).toBeInTheDocument()
    await fireEvent.click(dialog.getByText('Editar'))
    await fireEvent.input(dialog.getByLabelText('lugar'), { target: { value: 'Rosario' } })
    await fireEvent.click(
      within(dialog.getByRole('group', { name: 'lotes 2' })).getByText(
        t('batch.schemaRecordRemove')
      )
    )
    await fireEvent.click(dialog.getByText(t('batch.schemaRecordAdd', { field: 'lotes' })))
    await fireEvent.click(
      within(dialog.getByRole('group', { name: 'lotes 2' })).getByText(
        t('batch.schemaRecordAdd', { field: 'origen' })
      )
    )
    await fireEvent.input(dialog.getAllByLabelText('lugar')[1]!, { target: { value: 'Salta' } })
    expect(editMock).not.toHaveBeenCalled()
    editMock.mockRejectedValueOnce(new Error('conflicto'))
    await fireEvent.click(dialog.getByText('Guardar'))
    expect(await dialog.findByRole('alert')).toHaveTextContent('conflicto')
    expect(dialog.getByDisplayValue('Rosario')).toBeInTheDocument()
    expect(editMock).toHaveBeenCalledWith('r1', historical.record, {
      lotes: [{ origen: { lugar: 'Rosario' } }, { origen: { lugar: 'Salta' } }],
    })
    expect(historical.record.lotes).toEqual([{ origen: { lugar: 'Córdoba' } }, { origen: null }])
    await fireEvent.click(dialog.getByText('Guardar'))
    await waitFor(() => expect(screen.queryByRole('dialog')).not.toBeInTheDocument())
    expect(pageRecordsMock).toHaveBeenCalledTimes(2)
  })

  it('requires confirmation to release the correction', async () => {
    const dialog = await openRecord()
    const restore = t('batch.schemaRecordRestore')
    await fireEvent.click(dialog.getByText(restore))
    expect(restoreMock).not.toHaveBeenCalled()
    expect(dialog.getByText(t('batch.schemaRecordRestoreWarning'))).toBeInTheDocument()
    await fireEvent.click(dialog.getByText(restore))
    expect(restoreMock).toHaveBeenCalledWith('r1', historical.record)
    expect(pageRecordsMock).toHaveBeenCalledTimes(2)
  })

  it.each([null, 99])('shows unknown version %s without edit or restore', async (version_no) => {
    const dialog = await openRecord({ ...historical, version_no })
    expect(dialog.getByText('Córdoba')).toBeInTheDocument()
    expect(dialog.queryByText('Editar')).not.toBeInTheDocument()
    expect(dialog.queryByText(t('batch.schemaRecordRestore'))).not.toBeInTheDocument()
  })

  it('keeps a flat download as a CSV', async () => {
    pageRecordsMock.mockResolvedValue({ records: [row('Parte')], total: 1 })
    fetchAllRecordsMock.mockResolvedValue([row('Parte')])
    saveMock.mockResolvedValue('/tmp/Ficha.csv')
    render(SchemaResultsExplorer, { props: { schema } })
    await screen.findByText('Parte')
    await fireEvent.click(screen.getByText('Descargar CSV'))
    await waitFor(() => expect(writeFileMock).toHaveBeenCalledTimes(1))
    expect(saveMock).toHaveBeenCalledWith({
      defaultPath: 'Ficha.csv',
      filters: [{ name: 'CSV', extensions: ['csv'] }],
    })
    expect(new TextDecoder().decode(writeFileMock.mock.calls[0]![1])).toContain(
      '"Parte","Parte-barco",""'
    )
  })

  it('returns to the previous filtered page when a correction clears its last issue', async () => {
    listVersionsMock.mockResolvedValue([{ version_no: 2, fields: schema.fields }])
    pageRecordsMock.mockResolvedValue({ records: [row('Parte', { id: 'r1' })], total: 51 })
    render(SchemaResultsExplorer, { props: { schema } })
    await screen.findByText('Parte')
    await fireEvent.click(screen.getByRole('checkbox', { name: 'Solo con problemas' }))
    await fireEvent.click(screen.getByRole('button', { name: 'Página siguiente' }))
    await fireEvent.click(screen.getByText(t('batch.schemaRecordDetails')))
    await fireEvent.click(screen.getByText('Editar'))
    await fireEvent.input(screen.getByLabelText('barco'), { target: { value: 'X' } })
    pageRecordsMock
      .mockResolvedValueOnce({ records: [], total: 50 })
      .mockResolvedValue({ records: [row('Anterior')], total: 50 })
    await fireEvent.click(screen.getByText('Guardar'))
    expect(await screen.findByText('Anterior')).toBeInTheDocument()
    expect(pageRecordsMock).toHaveBeenLastCalledWith('s1', 0, 50, { issues_only: true })
  })

  it('checks off-page matches before choosing CSV or ZIP', async () => {
    pageRecordsMock.mockResolvedValue({ records: [row('Parte')], total: 51 })
    fetchAllRecordsMock.mockResolvedValue([row('Parte'), historical])
    saveMock.mockResolvedValue('/tmp/Ficha.zip')
    render(SchemaResultsExplorer, { props: { schema } })
    await screen.findByText('Parte')
    await fireEvent.click(screen.getByRole('checkbox', { name: 'Solo con problemas' }))
    await fireEvent.click(screen.getByText('Descargar CSV'))
    await waitFor(() => expect(writeFileMock).toHaveBeenCalledTimes(1))
    expect(fetchAllRecordsMock).toHaveBeenCalledWith('s1', { issues_only: true })
    expect(saveMock).toHaveBeenCalledWith({
      defaultPath: 'Ficha.zip',
      filters: [{ name: 'ZIP', extensions: ['zip'] }],
    })
    expect(Array.from(writeFileMock.mock.calls[0]![1].slice(0, 2))).toEqual([80, 75])
  })
})

describe('SchemaResultsExplorer revalidation', () => {
  it('revalidates the stored records, shows the counts and reloads the page', async () => {
    pageRecordsMock.mockResolvedValue({ records: [row('Parte')], total: 1 })
    revalidateRecordsMock.mockResolvedValue({ checked: 3, with_issues: 1 })
    render(SchemaResultsExplorer, { props: { schema } })
    await screen.findByText('Parte')
    const initialCalls = pageRecordsMock.mock.calls.length

    await fireEvent.click(screen.getByRole('button', { name: 'Revalidar con las reglas actuales' }))

    await waitFor(() => expect(revalidateRecordsMock).toHaveBeenCalledWith('s1'))
    expect(await screen.findByRole('status')).toHaveTextContent(
      'Se revisaron 3 filas; 1 con problemas'
    )
    // The current page reloads with the same filters, so «Solo con
    // problemas» reflects the recomputed issues.
    await waitFor(() => expect(pageRecordsMock).toHaveBeenCalledTimes(initialCalls + 1))
    expect(pageRecordsMock).toHaveBeenLastCalledWith('s1', 0, 50, {})
  })

  it('disables the button while revalidating and shows backend errors', async () => {
    let release!: (value: { checked: number; with_issues: number }) => void
    pageRecordsMock.mockResolvedValue({ records: [row('Parte')], total: 1 })
    revalidateRecordsMock.mockImplementationOnce(
      () =>
        new Promise((resolve) => {
          release = resolve
        })
    )
    render(SchemaResultsExplorer, { props: { schema } })
    const button = await screen.findByRole('button', {
      name: 'Revalidar con las reglas actuales',
    })
    expect(button).toHaveAccessibleName('Revalidar con las reglas actuales')
    // The hint travels as the Button `title`, rendered by the shared
    // tooltip action as `data-tooltip`.
    expect(button).toHaveAttribute(
      'data-tooltip',
      'Vuelve a revisar los resultados guardados con las reglas de la versión actual, sin usar el modelo'
    )
    expect(button).not.toBeDisabled()

    await fireEvent.click(button)
    await waitFor(() => expect(button).toBeDisabled())
    release({ checked: 0, with_issues: 0 })
    await waitFor(() => expect(button).not.toBeDisabled())

    revalidateRecordsMock.mockRejectedValueOnce(new Error('falla el backend'))
    await fireEvent.click(button)
    expect(await screen.findByRole('alert')).toHaveTextContent('falla el backend')
  })
})
