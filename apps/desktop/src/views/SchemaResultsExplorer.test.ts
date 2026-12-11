/** @vitest-environment jsdom */

import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/svelte'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { locale } from '$lib/i18n'
import type { ExtractionRecordRow, ExtractionSchema } from '$lib/extraction-schemas'

const {
  pageRecordsMock,
  listVersionsMock,
  fetchAllRecordsMock,
  saveMock,
  writeFileMock,
  revalidateRecordsMock,
} = vi.hoisted(() => ({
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
