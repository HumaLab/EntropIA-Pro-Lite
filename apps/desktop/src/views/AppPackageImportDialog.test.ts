/** @vitest-environment jsdom */

import { fireEvent, render, screen, waitFor } from '@testing-library/svelte'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { locale } from '$lib/i18n'
import type { AppPackageItemLine, AppPackageSummary } from '$lib/app-package'
import AppPackageImportDialog from './AppPackageImportDialog.svelte'

const { packageRef } = vi.hoisted(() => ({
  packageRef: {
    pickAppPackage: vi.fn(),
    inspectAppPackage: vi.fn(),
    importAppPackage: vi.fn(),
  },
}))

vi.mock('$lib/app-package', async () => {
  const actual = await vi.importActual<typeof import('$lib/app-package')>('$lib/app-package')
  return { ...actual, ...packageRef }
})

const PATH = 'C:/paquetes/lote.entropia.zip'

function line(patch: Partial<AppPackageItemLine>): AppPackageItemLine {
  return {
    id: 'doc01',
    title: 'Acta de fundación',
    kind: 'document',
    revision: 1,
    outcome: 'new',
    code: null,
    detail: null,
    consent: null,
    allowCloudStorage: null,
    allowTranscriptionService: null,
    removedPages: 0,
    itemId: null,
    ...patch,
  }
}

function summary(patch: Partial<AppPackageSummary> = {}): AppPackageSummary {
  return {
    fingerprint: 'dff94b51',
    batchId: 'lote-1',
    batchName: 'Puerto e inmigración',
    collectionId: null,
    packageErrors: [],
    items: [
      line({}),
      line({
        id: 'ent01',
        title: 'Entrevista 1',
        kind: 'interview',
        consent: 'granted',
        allowCloudStorage: false,
        allowTranscriptionService: false,
      }),
      line({
        id: 'ent02',
        title: 'Entrevista 2',
        kind: 'interview',
        outcome: 'skipped',
        code: 'no_consent',
        consent: 'pending',
      }),
    ],
    missing: [],
    ack: '6408fdc5',
    ...patch,
  }
}

describe('AppPackageImportDialog', () => {
  const onClose = vi.fn()
  const onImported = vi.fn()

  beforeEach(() => {
    locale.set('es')
    onClose.mockReset()
    onImported.mockReset()
    packageRef.pickAppPackage.mockReset().mockResolvedValue(PATH)
    packageRef.inspectAppPackage.mockReset().mockResolvedValue(summary())
    packageRef.importAppPackage
      .mockReset()
      .mockResolvedValue(summary({ collectionId: 'col-1', items: summary().items }))
  })

  async function chooseAndInspect() {
    render(AppPackageImportDialog, { props: { onClose, onImported } })
    await fireEvent.click(screen.getByRole('button', { name: 'Elegir paquete' }))
    await screen.findByTestId('app-package-fingerprint')
  }

  it('shows the fingerprint and the plan before writing anything', async () => {
    await chooseAndInspect()

    expect(packageRef.inspectAppPackage).toHaveBeenCalledWith(PATH)
    expect(screen.getByTestId('app-package-fingerprint')).toHaveTextContent('dff94b51')
    expect(screen.getByText('Puerto e inmigración')).toBeInTheDocument()
    expect(screen.getByText('Acta de fundación')).toBeInTheDocument()
    expect(
      screen.getByText('Entrevista sin consentimiento otorgado (pendiente): no se importa.')
    ).toBeInTheDocument()
    expect(packageRef.importAppPackage).not.toHaveBeenCalled()
  })

  it('explains what the interview consent keeps local', async () => {
    await chooseAndInspect()

    expect(
      screen.getByText(/queda solo en esta computadora y no se sincroniza/)
    ).toBeInTheDocument()
    expect(screen.getByText(/solo se puede transcribir con un motor local/)).toBeInTheDocument()
  })

  it('imports with the fingerprint it showed, then shows the summary and the ack', async () => {
    await chooseAndInspect()
    await fireEvent.click(screen.getByRole('button', { name: 'Importar' }))

    expect(packageRef.importAppPackage).toHaveBeenCalledWith(PATH, 'dff94b51')
    expect(await screen.findByTestId('app-package-ack')).toHaveTextContent('6408fdc5')
    expect(screen.getByText('Resultado de la importación')).toBeInTheDocument()

    await fireEvent.click(screen.getByRole('button', { name: 'Ir a la colección' }))
    expect(onImported).toHaveBeenCalledWith('col-1')
  })

  it('shows the ack again when every item is already imported', async () => {
    packageRef.inspectAppPackage.mockResolvedValue(
      summary({
        items: [line({ outcome: 'unchanged' }), line({ id: 'doc02', outcome: 'unchanged' })],
      })
    )
    await chooseAndInspect()

    expect(screen.getByTestId('app-package-ack')).toHaveTextContent('6408fdc5')
    expect(screen.queryByRole('button', { name: 'Importar' })).toBeNull()
    expect(packageRef.importAppPackage).not.toHaveBeenCalled()
    expect(screen.getByText('Ya está todo importado')).toBeInTheDocument()
    expect(screen.queryByText('Qué se va a importar')).toBeNull()
    expect(screen.getByRole('button', { name: 'Cerrar' })).toBeInTheDocument()
    expect(screen.queryByRole('button', { name: 'Cancelar' })).toBeNull()
  })

  it('keeps the ack hidden while there is something to import', async () => {
    await chooseAndInspect()

    expect(screen.queryByTestId('app-package-ack')).toBeNull()
    expect(screen.getByText('Qué se va a importar')).toBeInTheDocument()
    expect(screen.getByRole('button', { name: 'Cancelar' })).toBeInTheDocument()
  })

  it('offers no import for a rejected package and lists why', async () => {
    packageRef.inspectAppPackage.mockResolvedValue(
      summary({
        items: [],
        ack: null,
        packageErrors: [{ code: 'checksum_mismatch', detail: 'data/items/doc01/page-001.jpg' }],
      })
    )
    await chooseAndInspect()

    expect(screen.getByRole('alert')).toHaveTextContent(
      'El paquete no se puede importar. No se escribió nada.'
    )
    expect(screen.getByText('checksum_mismatch')).toBeInTheDocument()
    expect(screen.queryByRole('button', { name: 'Importar' })).toBeNull()
  })

  it('stays as it was when the file picker is cancelled', async () => {
    packageRef.pickAppPackage.mockResolvedValue(null)
    render(AppPackageImportDialog, { props: { onClose, onImported } })
    await fireEvent.click(screen.getByRole('button', { name: 'Elegir paquete' }))

    await waitFor(() => expect(packageRef.pickAppPackage).toHaveBeenCalled())
    expect(packageRef.inspectAppPackage).not.toHaveBeenCalled()
    expect(screen.getByRole('button', { name: 'Elegir paquete' })).toBeInTheDocument()
  })

  it('asks to choose again when the package changed since it was checked', async () => {
    packageRef.importAppPackage.mockRejectedValue('package_changed: not the inspected package')
    await chooseAndInspect()
    await fireEvent.click(screen.getByRole('button', { name: 'Importar' }))

    expect(
      await screen.findByText('El paquete cambió desde que se revisó. Volvé a elegirlo.')
    ).toBeInTheDocument()
    expect(screen.getByRole('button', { name: 'Elegir paquete' })).toBeInTheDocument()
  })
})
