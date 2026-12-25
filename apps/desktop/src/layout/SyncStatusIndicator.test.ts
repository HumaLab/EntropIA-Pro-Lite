import { fireEvent, render, screen, waitFor } from '@testing-library/svelte'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import SyncStatusIndicator from './SyncStatusIndicator.svelte'
import { locale } from '$lib/i18n'
import type { SyncStatus } from '$lib/sync'
import { onSettingsTabRequest } from '$lib/settings-tab-request'

function status(overrides: Partial<SyncStatus> = {}): SyncStatus {
  return {
    state: 'idle',
    last_sync_at: null,
    pending: 0,
    blobs_pending: 0,
    pending_blob_bytes: 0,
    conflicts: 0,
    clock_warning: false,
    ...overrides,
  }
}

const { syncStoreMock, setSyncState, initializeMock, navigateActiveMock } = vi.hoisted(() => {
  let current: SyncStatus = {
    state: 'disabled',
    last_sync_at: null,
    pending: 0,
    blobs_pending: 0,
    pending_blob_bytes: 0,
    conflicts: 0,
    clock_warning: false,
  }
  const subscribers = new Set<(value: SyncStatus) => void>()
  return {
    initializeMock: vi.fn().mockResolvedValue(undefined),
    navigateActiveMock: vi.fn(),
    syncStoreMock: {
      get status() {
        return current
      },
      subscribe(run: (value: SyncStatus) => void) {
        subscribers.add(run)
        run(current)
        return () => subscribers.delete(run)
      },
      initialize: (...args: unknown[]) => initializeMock(...args),
    },
    setSyncState(value: SyncStatus) {
      current = value
      subscribers.forEach((run) => run(current))
    },
  }
})

vi.mock('$lib/sync-store', async () => {
  const actual = await vi.importActual<typeof import('$lib/sync-store')>('$lib/sync-store')
  return {
    badgeVariantForState: actual.badgeVariantForState,
    syncStore: syncStoreMock,
  }
})

vi.mock('$lib/workspace', () => ({
  workspace: {
    navigateActive: navigateActiveMock,
  },
}))

describe('SyncStatusIndicator', () => {
  beforeEach(() => {
    locale.set('es')
    initializeMock.mockClear()
    navigateActiveMock.mockClear()
    setSyncState(status({ state: 'disabled' }))
  })

  afterEach(() => {
    setSyncState(status({ state: 'disabled' }))
  })

  it('renders nothing while sync is disabled (opt-in footer stays intact)', () => {
    render(SyncStatusIndicator)
    expect(screen.queryByRole('button')).not.toBeInTheDocument()
  })

  it('bootstraps the store on mount', () => {
    render(SyncStatusIndicator)
    expect(initializeMock).toHaveBeenCalled()
  })

  it('shows the idle label when up to date', async () => {
    render(SyncStatusIndicator)
    setSyncState(status({ state: 'idle' }))
    await waitFor(() => {
      expect(screen.getByText('Sincronización al día')).toBeInTheDocument()
    })
  })

  it('shows the syncing label and motion class while syncing', async () => {
    render(SyncStatusIndicator)
    setSyncState(status({ state: 'syncing' }))
    await waitFor(() => {
      expect(screen.getByText('Sincronizando…')).toBeInTheDocument()
    })
    expect(document.querySelector('.sync-indicator--syncing')).not.toBeNull()
  })

  it('shows the offline label', async () => {
    render(SyncStatusIndicator)
    setSyncState(status({ state: 'offline' }))
    await waitFor(() => {
      expect(screen.getByText('Sin conexión')).toBeInTheDocument()
    })
  })

  it('shows the error label', async () => {
    render(SyncStatusIndicator)
    setSyncState(status({ state: 'error', message: 'boom' }))
    await waitFor(() => {
      expect(screen.getByText('Error de sincronización')).toBeInTheDocument()
    })
    expect(screen.getByText('Error de sincronización')).toHaveClass('status-badge--danger')
  })

  it('shows the clock warning for a clock-skew error and uses warning styling', async () => {
    render(SyncStatusIndicator)
    setSyncState(
      status({
        state: 'error',
        message: 'Revisá el reloj del dispositivo: la hora está demasiado desfasada.',
      })
    )
    await waitFor(() => {
      expect(screen.getByText('Revisá el reloj del dispositivo')).toBeInTheDocument()
    })

    expect(screen.queryByText('Error de sincronización')).not.toBeInTheDocument()
    expect(screen.getByText('Revisá el reloj del dispositivo')).toHaveClass('status-badge--warning')
    expect(screen.getByRole('button').getAttribute('data-tooltip')).toContain(
      'Revisá el reloj del dispositivo'
    )
  })

  it('shows the clock warning flag as a non-blocking warning', async () => {
    render(SyncStatusIndicator)
    setSyncState(status({ state: 'idle', clock_warning: true }))
    await waitFor(() => {
      expect(screen.getByText('Revisá el reloj del dispositivo')).toBeInTheDocument()
    })

    expect(screen.getByText('Revisá el reloj del dispositivo')).toHaveClass('status-badge--warning')
  })

  it('prioritizes the conflicts label even over a clock warning', async () => {
    render(SyncStatusIndicator)
    setSyncState(
      status({
        state: 'error',
        conflicts: 2,
        clock_warning: true,
        message: 'Revisá el reloj del dispositivo: la hora está demasiado desfasada.',
      })
    )
    await waitFor(() => {
      expect(screen.getByText('2 conflictos sin resolver')).toBeInTheDocument()
    })

    expect(screen.queryByText('Revisá el reloj del dispositivo')).not.toBeInTheDocument()
    expect(screen.getByText('2 conflictos sin resolver')).toHaveClass('status-badge--danger')
  })

  it('names the oversized file and the server limit instead of going offline', async () => {
    render(SyncStatusIndicator)
    setSyncState(
      status({
        state: 'idle',
        conflicts: 1,
        oversized_blob: { file_name: 'CNE 1933.pdf', size_bytes: 261_000_000, limit_mb: 200 },
      })
    )
    // The badge counts the rejection as a conflict — never "Sin conexión".
    await waitFor(() => {
      expect(screen.getByText('1 conflictos sin resolver')).toBeInTheDocument()
    })
    expect(screen.queryByText('Sin conexión')).not.toBeInTheDocument()
    const tooltip = screen.getByRole('button').getAttribute('data-tooltip') ?? ''
    expect(tooltip).toContain('CNE 1933.pdf')
    expect(tooltip).toContain('200')
  })

  it('says the cloud storage is full and how many files were left out', async () => {
    render(SyncStatusIndicator)
    setSyncState(status({ state: 'idle', storage_full: { files: 176, bytes: 10 * 1024 ** 2 } }))
    await waitFor(() => {
      expect(screen.getByText('Sin espacio en la nube')).toHaveClass('status-badge--warning')
    })
    expect(screen.queryByText('Sincronización al día')).not.toBeInTheDocument()
    expect(screen.getByRole('button').getAttribute('data-tooltip')).toContain('176 (10,0 MB)')
  })

  it.each([
    [80, 'Poco espacio en la nube (80 %)'],
    [95, 'Nube casi llena (95 %)'],
  ])('warns when %i % of the account is used', async (used, label) => {
    render(SyncStatusIndicator)
    const account_space = { used_bytes: used * 1024 ** 2, quota_bytes: 100 * 1024 ** 2 }
    setSyncState(status({ state: 'idle', account_space }))
    await waitFor(() => {
      expect(screen.getByText(label)).toHaveClass('status-badge--warning')
    })
    expect(screen.getByRole('button').getAttribute('data-tooltip')).toContain(
      `${used},0 MB de 100,0 MB (${used} %)`
    )

    // Once files are left out, that is what the badge says.
    setSyncState(status({ state: 'idle', account_space, storage_full: { files: 1, bytes: 10 } }))
    await waitFor(() => expect(screen.getByText('Sin espacio en la nube')).toBeInTheDocument())
  })

  it('opens the sync settings section on click', async () => {
    render(SyncStatusIndicator)
    setSyncState(status({ state: 'idle' }))
    await waitFor(() => screen.getByRole('button'))

    await fireEvent.click(screen.getByRole('button'))
    expect(navigateActiveMock).toHaveBeenCalledWith({ name: 'settings' })
    // On the Sincronización tab, not whatever Settings opens by default.
    const requested: string[] = []
    onSettingsTabRequest((tab) => requested.push(tab))()
    expect(requested).toEqual(['sync'])
  })

  it('explains a missing system keyring in the tooltip instead of the DBus error', async () => {
    render(SyncStatusIndicator)
    setSyncState(
      status({
        state: 'error',
        message:
          'credential_store_unavailable: [sync] failed to read device token in keyring: Platform secure storage failure: DBus error',
      })
    )
    await waitFor(() => screen.getByRole('button'))

    const tooltip = screen.getByRole('button').getAttribute('data-tooltip') ?? ''
    expect(tooltip).toContain('La sincronización necesita el llavero del sistema')
    expect(tooltip).not.toContain('DBus')
  })

  it('builds a tooltip with last sync, pending, and conflicts', async () => {
    render(SyncStatusIndicator)
    setSyncState(
      status({
        state: 'idle',
        last_sync_at: 1_700_000_000_000,
        pending: 4,
        blobs_pending: 1,
        conflicts: 1,
      })
    )
    await waitFor(() => screen.getByRole('button'))

    const tooltip = screen.getByRole('button').getAttribute('data-tooltip') ?? ''
    expect(tooltip).toContain('Cambios pendientes: 4')
    expect(tooltip).toContain('Archivos pendientes: 1')
    expect(tooltip).toContain('Conflictos: 1')
  })

  it('translates labels when the locale changes', async () => {
    render(SyncStatusIndicator)
    setSyncState(status({ state: 'idle' }))
    await waitFor(() => screen.getByText('Sincronización al día'))

    locale.set('en')
    await waitFor(() => {
      expect(screen.getByText('Sync up to date')).toBeInTheDocument()
    })
  })
})
