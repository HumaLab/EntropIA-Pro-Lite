import { fireEvent, render, screen, waitFor, within } from '@testing-library/svelte'
import { afterEach, beforeEach, describe, expect, it, vi, type MockInstance } from 'vitest'
import { invoke } from '@tauri-apps/api/core'
import SyncSettingsCard from './SyncSettingsCard.svelte'
import { formatDateTime, locale } from '$lib/i18n'
import { writing } from '$lib/writing'
import {
  DEFAULT_SYNC_SERVER_URL,
  type SyncConflict,
  type SyncDevice,
  type SyncStatus,
  type SyncUsage,
  type PlanCatalogItem,
} from '$lib/sync'

const mockInvoke = vi.mocked(invoke)

function usage(overrides: Partial<SyncUsage> = {}): SyncUsage {
  return {
    rows: 0,
    blobs_count: 0,
    blobs_bytes: 0,
    quota_bytes: 5_000_000_000,
    plan_name: 'Free',
    expires_at: null,
    unread_notifications: 0,
    pending_plan_request: null,
    ...overrides,
  }
}

const PLANS: PlanCatalogItem[] = [
  {
    id: 'free',
    name: 'Free',
    quota_bytes: 100 * 1024 ** 2,
    price_cents: 0,
    currency: 'ARS',
    period: 'month',
    description: null,
    is_current: true,
  },
  {
    id: 'gb5',
    name: '5 GB',
    quota_bytes: 5 * 1024 ** 3,
    price_cents: 1000,
    currency: 'ARS',
    period: 'month',
    description: null,
    is_current: false,
  },
  {
    id: 'gb10',
    name: '10 GB',
    quota_bytes: 10 * 1024 ** 3,
    price_cents: 1800,
    currency: 'ARS',
    period: 'month',
    description: null,
    is_current: false,
  },
  {
    id: 'gb20',
    name: '20 GB',
    quota_bytes: 20 * 1024 ** 3,
    price_cents: 2600,
    currency: 'ARS',
    period: 'month',
    description: null,
    is_current: false,
  },
  {
    id: 'gb50',
    name: '50 GB',
    quota_bytes: 50 * 1024 ** 3,
    price_cents: 4000,
    currency: 'ARS',
    period: 'month',
    description: null,
    is_current: false,
  },
  {
    id: 'gb100',
    name: '100 GB',
    quota_bytes: 100 * 1024 ** 3,
    price_cents: 7000,
    currency: 'ARS',
    period: 'month',
    description: null,
    is_current: false,
  },
]

// ── sync-store mock: report an active (idle) session so the logged-in surface renders.
const { syncStoreMock, setSyncState } = vi.hoisted(() => {
  let current: SyncStatus = {
    state: 'idle',
    last_sync_at: null,
    pending: 0,
    blobs_pending: 0,
    pending_blob_bytes: 0,
    conflicts: 0,
    clock_warning: false,
  }
  const subs = new Set<(v: SyncStatus) => void>()
  return {
    syncStoreMock: {
      get status() {
        return current
      },
      subscribe(run: (v: SyncStatus) => void) {
        subs.add(run)
        run(current)
        return () => subs.delete(run)
      },
      initialize: vi.fn().mockResolvedValue(undefined),
      refresh: vi.fn().mockResolvedValue(undefined),
      setStatus: vi.fn((next: SyncStatus) => {
        current = next
        subs.forEach((run) => run(current))
      }),
    },
    setSyncState(next: SyncStatus) {
      current = next
      subs.forEach((run) => run(current))
    },
  }
})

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

function conflict(overrides: Partial<SyncConflict> = {}): SyncConflict {
  return {
    id: 'cf-1',
    table_name: 'items',
    row_id: 'item-1',
    reason: 'lww_lost',
    loser_payload: 'server_seq=42',
    winner_summary: 'local wins',
    created_at: 1_700_000_000_000,
    acknowledged: false,
    ...overrides,
  }
}

vi.mock('$lib/sync-store', () => ({
  syncStore: syncStoreMock,
  syncAndWait: () => fakeSyncAndWait(),
}))

/** `syncAndWait` over the mocked store: asks for a pass, resolves on a new `last_sync_at`. */
function fakeSyncAndWait(): Promise<SyncStatus> {
  const before = syncStoreMock.status.last_sync_at
  return new Promise((resolve, reject) => {
    const unsubscribe = syncStoreMock.subscribe((next) => {
      if (next.last_sync_at !== before) {
        unsubscribe()
        resolve(next)
      }
    })
    Promise.resolve(invoke('sync_now')).catch(reject)
  })
}

/** Routes invoke calls by command name; defaults cover the card's refreshAll fan-out. */
function routeInvoke(handlers: Partial<Record<string, (args?: unknown) => unknown>> = {}) {
  mockInvoke.mockImplementation((cmd: string, args?: unknown) => {
    const handler = handlers[cmd]
    if (handler) return Promise.resolve(handler(args))
    switch (cmd) {
      case 'sync_list_devices':
        return Promise.resolve([])
      case 'sync_list_conflicts':
        return Promise.resolve([])
      case 'sync_get_usage':
        return Promise.resolve(usage())
      case 'sync_list_plans':
        return Promise.resolve(PLANS)
      case 'sync_get_scope':
        return Promise.resolve('writings')
      case 'sync_library_missing':
        return Promise.resolve({ files: 0, complete: true })
      default:
        return Promise.resolve(undefined)
    }
  })
}

describe('SyncSettingsCard — plan change request', () => {
  beforeEach(() => {
    locale.set('es')
    mockInvoke.mockReset()
    setSyncState(status())
    routeInvoke()
  })

  afterEach(() => {
    mockInvoke.mockReset()
  })

  /** Opens the plan picker's themed radio menu once the catalog has loaded. */
  async function openPlanMenu() {
    const trigger = await screen.findByRole('button', { name: /^Plan al que querés cambiar/ })
    await waitFor(() => expect(trigger).toBeEnabled())
    await fireEvent.click(trigger)
  }

  it('builds the plan form on SelectTrigger and Textarea', async () => {
    render(SyncSettingsCard)
    await fireEvent.click(await screen.findByText('Solicitar cambio de plan'))

    const trigger = await screen.findByRole('button', { name: /^Plan al que querés cambiar/ })
    expect(trigger).toHaveClass('select-trigger')
    const note = screen.getByLabelText('¿Para qué lo necesitás? (opcional)')
    expect(note.closest('.textarea-field')).not.toBeNull()
  })

  it('opens the plan modal and renders the target-plan menu (current excluded)', async () => {
    render(SyncSettingsCard)
    // Wait for the upgrade button to appear (usage resolved → plan action block).
    const button = await screen.findByText('Solicitar cambio de plan')
    await fireEvent.click(button)

    // Modal title + current plan (read-only) + disclaimer.
    expect(
      await screen.findByText('Solicitar cambio de plan', { selector: 'h3' })
    ).toBeInTheDocument()
    expect(screen.getByText(/Plan actual/)).toBeInTheDocument()
    expect(screen.getByText(/Esto es una SOLICITUD/)).toBeInTheDocument()

    // The themed radio menu offers the non-current plans using the commercial
    // names, not Free (is_current) — never a native select.
    await openPlanMenu()
    await waitFor(() => {
      const entries = screen.getAllByRole('menuitemradio')
      const labels = entries.map((entry) => entry.textContent?.trim())
      expect(labels).toContain('Go · 5 GB')
      expect(labels).toContain('Pro 1 · 10 GB')
      expect(labels).toContain('Pro 2 · 20 GB')
      expect(labels).toContain('Max 1 · 50 GB')
      expect(labels).toContain('Max 2 · 100 GB')
      expect(labels.some((l) => l === 'Free' || l?.startsWith('Free ·'))).toBe(false)
    })
  })

  it('submits a plan change request with the selected plan id (camelCase wire arg)', async () => {
    const requestSpy = vi.fn().mockReturnValue({
      id: 'req-1',
      current_plan_id: 'free',
      requested_plan_id: 'gb5',
      note: null,
      status: 'pending',
      created_at: 1,
    })
    routeInvoke({ sync_request_plan_change: (args) => requestSpy(args) })

    render(SyncSettingsCard)
    await fireEvent.click(await screen.findByText('Solicitar cambio de plan'))

    await openPlanMenu()
    await fireEvent.click(await screen.findByRole('menuitemradio', { name: 'Go · 5 GB' }))

    await fireEvent.click(screen.getByText('Enviar solicitud'))

    await waitFor(() =>
      expect(requestSpy).toHaveBeenCalledWith({ requestedPlanId: 'gb5', note: undefined })
    )
    // Success flips the persistent "en revisión" banner.
    expect(await screen.findByText(/Solicitud en revisión: 5 GB/)).toBeInTheDocument()
  })

  it('shows the persistent "en revisión" state when usage reports a pending request', async () => {
    routeInvoke({ sync_get_usage: () => usage({ pending_plan_request: '10 GB' }) })

    render(SyncSettingsCard)
    expect(await screen.findByText(/Solicitud en revisión: 10 GB/)).toBeInTheDocument()
    // The request button is replaced by a disabled "en revisión" button.
    expect(screen.queryByText('Solicitar cambio de plan')).not.toBeInTheDocument()
  })

  it('treats a 409 (plan_request_pending) as "already in review"', async () => {
    mockInvoke.mockImplementation((cmd: string) => {
      switch (cmd) {
        case 'sync_list_devices':
        case 'sync_list_conflicts':
          return Promise.resolve([])
        case 'sync_get_usage':
          return Promise.resolve(usage())
        case 'sync_list_plans':
          return Promise.resolve(PLANS)
        case 'sync_request_plan_change':
          return Promise.reject('api error 409 (plan_request_pending): in review')
        default:
          return Promise.resolve(undefined)
      }
    })

    render(SyncSettingsCard)
    await fireEvent.click(await screen.findByText('Solicitar cambio de plan'))

    await openPlanMenu()
    await fireEvent.click(await screen.findByRole('menuitemradio', { name: 'Go · 5 GB' }))
    await fireEvent.click(screen.getByText('Enviar solicitud'))

    // The persistent banner appears (text + disabled button both carry the phrase).
    await waitFor(() => expect(screen.getByText(/Solicitud en revisión: 5 GB/)).toBeInTheDocument())
  })
})

function device(overrides: Partial<SyncDevice> = {}): SyncDevice {
  return {
    id: 'd-1',
    name: 'DESKTOP-BJV5O0U',
    platform: 'windows',
    created_at: 1_700_000_000_000,
    last_seen_at: 1_700_000_000_000,
    revoked: false,
    current: false,
    ...overrides,
  }
}

describe('SyncSettingsCard — conflicts summary', () => {
  beforeEach(() => {
    locale.set('es')
    mockInvoke.mockReset()
    setSyncState(status({ conflicts: 1 }))
    routeInvoke({ sync_list_conflicts: () => [conflict()] })
  })

  afterEach(() => {
    mockInvoke.mockReset()
    setSyncState(status())
  })

  it('renders a compact conflict summary and emits details to Logs', async () => {
    render(SyncSettingsCard)

    expect(await screen.findByText('Conflictos')).toBeInTheDocument()
    expect(screen.getByText(/1 conflictos pendientes/)).toBeInTheDocument()
    expect(screen.queryByText('Ver detalle')).not.toBeInTheDocument()
    expect(screen.queryByText('Motivo: lww_lost')).not.toBeInTheDocument()

    await waitFor(() =>
      expect(mockInvoke).toHaveBeenCalledWith('logs_append', {
        level: 'warn',
        source: 'sync/conflicts',
        message: expect.stringContaining('Conflicto de sincronización: lww_lost en items · item-1'),
      })
    )
  })

  it('shows the real unacknowledged total even when only one page of conflicts was loaded, and "Marcar vistos" acks them all in one call', async () => {
    // 87 unacknowledged conflicts server-side (the authoritative status count),
    // but the journal list only ever loads a page of 50.
    const loadedPage = Array.from({ length: 50 }, (_, i) => conflict({ id: `cf-${i}` }))
    setSyncState(status({ conflicts: 87 }))
    const ackAllSpy = vi.fn().mockResolvedValue(87)
    routeInvoke({
      sync_list_conflicts: () => loadedPage,
      sync_ack_all_conflicts: () => ackAllSpy(),
    })

    render(SyncSettingsCard)

    expect(await screen.findByText(/87 conflictos pendientes/)).toBeInTheDocument()
    const ackAllButton = screen.getByText('Marcar vistos')
    expect(ackAllButton).toBeInTheDocument()

    await fireEvent.click(ackAllButton)

    await waitFor(() => expect(ackAllSpy).toHaveBeenCalledTimes(1))
    expect(mockInvoke).toHaveBeenCalledWith('sync_ack_all_conflicts')
    expect(mockInvoke).not.toHaveBeenCalledWith('sync_ack_conflict', expect.anything())
  })
})

describe('SyncSettingsCard — oversized file notice (S1)', () => {
  beforeEach(() => {
    locale.set('es')
    mockInvoke.mockReset()
    setSyncState(
      status({
        conflicts: 1,
        oversized_blob: {
          file_name: 'CNE 1933.pdf',
          size_bytes: 261_000_000,
          limit_mb: 200,
        },
      })
    )
    routeInvoke()
  })

  afterEach(() => {
    mockInvoke.mockReset()
    setSyncState(status())
  })

  it('names the file and the server limit and tells what to do', async () => {
    render(SyncSettingsCard)

    expect(await screen.findByText('Un archivo no se puede sincronizar')).toBeInTheDocument()
    expect(screen.getByText(/CNE 1933\.pdf/)).toBeInTheDocument()
    expect(screen.getByText(/200 MB/)).toBeInTheDocument()
    expect(screen.getByText(/administrador del servidor/)).toBeInTheDocument()
  })

  it('tells how many files were left out when the storage is full', async () => {
    setSyncState(status({ storage_full: { files: 176, bytes: 10 * 1024 ** 2 } }))
    render(SyncSettingsCard)

    expect(await screen.findByText('Te quedaste sin espacio en la nube')).toBeInTheDocument()
    expect(screen.getByText(/Archivos sin subir: 176 \(10,0 MB\)/)).toBeInTheDocument()

    // The way out is right there: the button opens the plan request.
    await fireEvent.click(screen.getByRole('button', { name: 'Pedir más espacio' }))
    expect(
      await screen.findByText('Solicitar cambio de plan', { selector: 'h3' })
    ).toBeInTheDocument()
  })

  it.each([
    [80, 'Te queda poco espacio en la nube'],
    [95, 'Tu espacio en la nube está casi lleno'],
  ])('warns when %i % of the account is used', async (used, title) => {
    const account_space = { used_bytes: used * 1024 ** 2, quota_bytes: 100 * 1024 ** 2 }
    setSyncState(status({ account_space }))
    render(SyncSettingsCard)

    const notice = await screen.findByTestId('sync-space-warning')
    expect(notice).toHaveTextContent(title)
    expect(notice).toHaveTextContent(`${used},0 MB de 100,0 MB (${used} %)`)
    await fireEvent.click(screen.getByRole('button', { name: 'Pedir más espacio' }))
    expect(
      await screen.findByText('Solicitar cambio de plan', { selector: 'h3' })
    ).toBeInTheDocument()
  })

  it('reads the usage again after a pass, so it agrees with the warning', async () => {
    setSyncState(status({ last_sync_at: 1 }))
    render(SyncSettingsCard)
    const reads = () => mockInvoke.mock.calls.filter(([command]) => command === 'sync_get_usage')
    await waitFor(() => expect(reads()).toHaveLength(1))

    setSyncState(status({ last_sync_at: 2 }))
    await waitFor(() => expect(reads()).toHaveLength(2))
  })

  it('replaces the space warning once files are left out', async () => {
    const account_space = { used_bytes: 99, quota_bytes: 100 }
    setSyncState(status({ account_space, storage_full: { files: 2, bytes: 1024 } }))
    render(SyncSettingsCard)

    expect(await screen.findByTestId('sync-storage-full-notice')).toBeInTheDocument()
    expect(screen.queryByTestId('sync-space-warning')).not.toBeInTheDocument()
  })

  it.each([
    ['writings', true],
    ['all', false],
  ])('with the storage full and scope %s, suggests freeing space: %s', async (scope, suggested) => {
    routeInvoke({ sync_get_scope: () => scope })
    setSyncState(status({ storage_full: { files: 2, bytes: 1024 } }))
    render(SyncSettingsCard)
    await waitFor(() =>
      expect(
        screen.getByRole('radio', { name: scope === 'all' ? 'Todo' : 'Solo escritos' })
      ).toBeChecked()
    )

    const notice = screen.getByTestId('sync-storage-full-notice')
    expect(/También podés liberar espacio en la nube/.test(notice.textContent ?? '')).toBe(
      suggested
    )
  })

  it('offers both ways out when the writings themselves do not fit', async () => {
    setSyncState(status({ state: 'error', message: 'El almacenamiento del servidor está lleno.' }))
    render(SyncSettingsCard)

    const notice = await screen.findByTestId('sync-storage-full-notice')
    expect(notice).toHaveTextContent('Hay escritos con imágenes que no se pudieron subir.')
    expect(notice).toHaveTextContent('También podés liberar espacio en la nube')
    expect(within(notice).getByRole('button', { name: 'Pedir más espacio' })).toBeEnabled()
  })

  it('explains an unknown server limit without naming a number', async () => {
    setSyncState(
      status({
        conflicts: 1,
        oversized_blob: { file_name: 'CNE 1933.pdf', size_bytes: 261_000_000, limit_mb: null },
      })
    )
    render(SyncSettingsCard)

    expect(await screen.findByText('Un archivo no se puede sincronizar')).toBeInTheDocument()
    expect(screen.getByText(/CNE 1933\.pdf/)).toBeInTheDocument()
  })
})

describe('SyncSettingsCard — device list deduping', () => {
  beforeEach(() => {
    locale.set('es')
    mockInvoke.mockReset()
    setSyncState(status())
    routeInvoke()
  })

  afterEach(() => {
    mockInvoke.mockReset()
  })

  it('tags the current device with a StatusBadge', async () => {
    routeInvoke({ sync_list_devices: () => [device({ id: 'current', current: true })] })
    render(SyncSettingsCard)

    expect(await screen.findByText('Este dispositivo')).toHaveClass('status-badge')
  })

  it('collapses repeated sessions for the same physical device to the current row', async () => {
    routeInvoke({
      sync_list_devices: () => [
        device({ id: 'old-1', last_seen_at: 1, revoked: false }),
        device({ id: 'old-2', last_seen_at: 2, revoked: true }),
        device({ id: 'old-3', last_seen_at: 3, revoked: true }),
        device({ id: 'old-4', last_seen_at: 4, revoked: true }),
        device({ id: 'current', last_seen_at: 5, current: true }),
      ],
    })

    render(SyncSettingsCard)

    await waitFor(() => expect(screen.getAllByText('DESKTOP-BJV5O0U')).toHaveLength(1))
    expect(screen.getByText('Este dispositivo')).toBeInTheDocument()
    expect(screen.queryByText('Desconectado')).not.toBeInTheDocument()
    expect(screen.queryByText('Revocado')).not.toBeInTheDocument()
  })

  it('shows disconnected copy for a revoked device that is not duplicated', async () => {
    routeInvoke({
      sync_list_devices: () => [
        device({ id: 'current', current: true }),
        device({ id: 'phone', name: 'Teléfono', platform: 'android', revoked: true }),
      ],
    })

    render(SyncSettingsCard)

    await waitFor(() => expect(screen.getByText('Desconectado')).toBeInTheDocument())
    expect(screen.queryByText('Revocado')).not.toBeInTheDocument()
  })

  it('preserves the active chosen row id for revoke actions', async () => {
    const revokeSpy = vi.fn().mockResolvedValue(undefined)
    routeInvoke({
      sync_list_devices: () => [
        device({ id: 'old', revoked: true }),
        device({ id: 'active', revoked: false }),
      ],
      sync_revoke_device: (args) => revokeSpy(args),
    })

    render(SyncSettingsCard)

    await fireEvent.click(await screen.findByRole('button', { name: 'Revocar' }))
    const dialog = await screen.findByRole('dialog')
    await fireEvent.click(within(dialog).getByRole('button', { name: 'Revocar' }))

    await waitFor(() => expect(revokeSpy).toHaveBeenCalledWith({ deviceId: 'active' }))
  })
})

describe('SyncSettingsCard — full resync', () => {
  beforeEach(() => {
    locale.set('es')
    mockInvoke.mockReset()
    setSyncState(status())
    routeInvoke()
  })

  afterEach(() => {
    mockInvoke.mockReset()
    setSyncState(status())
  })

  it('shows the "Rehacer sincronización completa" button in the danger zone when logged in', async () => {
    render(SyncSettingsCard)
    expect(
      await screen.findByRole('button', { name: 'Rehacer sincronización completa' })
    ).toBeInTheDocument()
  })

  it('invokes sync_full_resync exactly once on confirm', async () => {
    const fullResyncSpy = vi.fn().mockResolvedValue(status())
    routeInvoke({ sync_full_resync: () => fullResyncSpy() })

    render(SyncSettingsCard)
    await fireEvent.click(
      await screen.findByRole('button', { name: 'Rehacer sincronización completa' })
    )

    const dialog = await screen.findByRole('dialog')
    await fireEvent.click(within(dialog).getByRole('button', { name: 'Rehacer sincronización' }))

    await waitFor(() => expect(fullResyncSpy).toHaveBeenCalledTimes(1))
    expect(mockInvoke).toHaveBeenCalledWith('sync_full_resync')
  })

  // Audit item 17: the resync keeps running after the user leaves the card.
  it('keeps a full resync in progress after leaving and coming back, until it ends', async () => {
    let finishResync: (value: unknown) => void = () => {}
    routeInvoke({
      sync_full_resync: () =>
        new Promise((resolve) => {
          finishResync = resolve
        }),
    })

    const first = render(SyncSettingsCard)
    await fireEvent.click(
      await screen.findByRole('button', { name: 'Rehacer sincronización completa' })
    )
    const dialog = await screen.findByRole('dialog')
    await fireEvent.click(within(dialog).getByRole('button', { name: 'Rehacer sincronización' }))
    await waitFor(() => expect(mockInvoke).toHaveBeenCalledWith('sync_full_resync'))
    first.unmount()

    render(SyncSettingsCard)
    const again = await screen.findByRole('dialog')
    expect(within(again).getByRole('button', { name: /Rehacer sincronización/ })).toBeDisabled()

    finishResync(status())
    await waitFor(() => expect(screen.queryByRole('dialog')).not.toBeInTheDocument())
  })

  it('invokes nothing when the confirm dialog is cancelled', async () => {
    const fullResyncSpy = vi.fn().mockResolvedValue(status())
    routeInvoke({ sync_full_resync: () => fullResyncSpy() })

    render(SyncSettingsCard)
    await fireEvent.click(
      await screen.findByRole('button', { name: 'Rehacer sincronización completa' })
    )

    const dialog = await screen.findByRole('dialog')
    await fireEvent.click(within(dialog).getByRole('button', { name: 'Cancelar' }))

    expect(screen.queryByRole('dialog')).not.toBeInTheDocument()
    expect(fullResyncSpy).not.toHaveBeenCalled()
    expect(mockInvoke).not.toHaveBeenCalledWith('sync_full_resync')
  })
})

describe('SyncSettingsCard — fixed cloud endpoint', () => {
  beforeEach(() => {
    locale.set('es')
    mockInvoke.mockReset()
    setSyncState(status({ state: 'disabled' }))
    routeInvoke()
  })

  afterEach(() => {
    mockInvoke.mockReset()
    setSyncState(status())
  })

  it('puts the password reveal inside the Input as an IconButton', async () => {
    render(SyncSettingsCard)

    const reveal = await screen.findByRole('button', { name: 'Mostrar API key' })
    expect(reveal).toHaveClass('icon-button')
    expect(reveal.closest('.input-field')).toBe(
      screen.getByLabelText('Contraseña').closest('.input-field')
    )
  })

  it('hides the server URL field and logs in against the default cloud endpoint', async () => {
    const loginSpy = vi.fn().mockResolvedValue(undefined)
    routeInvoke({ sync_login: (args) => loginSpy(args) })

    render(SyncSettingsCard)

    expect(screen.queryByLabelText('URL del servidor')).not.toBeInTheDocument()
    await fireEvent.input(screen.getByLabelText('Email'), { target: { value: 'ana@ejemplo.com' } })
    await fireEvent.input(screen.getByLabelText('Contraseña'), {
      target: { value: 'contraseña-larga' },
    })
    await fireEvent.click(screen.getByRole('button', { name: 'Iniciar sesión' }))

    await waitFor(() =>
      expect(loginSpy).toHaveBeenCalledWith({
        serverUrl: DEFAULT_SYNC_SERVER_URL,
        email: 'ana@ejemplo.com',
        password: 'contraseña-larga',
      })
    )
    expect(await screen.findByText('Sincronizar ahora')).toBeInTheDocument()
  })

  it('returns to the login form after logout', async () => {
    const logoutSpy = vi.fn().mockResolvedValue(undefined)
    routeInvoke({ sync_logout: () => logoutSpy() })
    setSyncState(status({ state: 'idle' }))

    render(SyncSettingsCard)

    await fireEvent.click(await screen.findByRole('button', { name: 'Cerrar sesión' }))

    await waitFor(() => expect(logoutSpy).toHaveBeenCalledTimes(1))
    expect(await screen.findByLabelText('Email')).toBeInTheDocument()
    expect(screen.queryByText('Sincronizar ahora')).not.toBeInTheDocument()
  })

  it('registers accounts against the default cloud endpoint', async () => {
    const registerSpy = vi.fn().mockResolvedValue('acc-1')
    routeInvoke({ sync_register_account: (args) => registerSpy(args) })

    render(SyncSettingsCard)

    await fireEvent.input(screen.getByLabelText('Email'), { target: { value: 'ana@ejemplo.com' } })
    await fireEvent.input(screen.getByLabelText('Contraseña'), {
      target: { value: 'contraseña-larga' },
    })
    await fireEvent.click(screen.getByRole('button', { name: 'Registrar cuenta' }))

    await waitFor(() =>
      expect(registerSpy).toHaveBeenCalledWith({
        serverUrl: DEFAULT_SYNC_SERVER_URL,
        email: 'ana@ejemplo.com',
        password: 'contraseña-larga',
      })
    )
  })
})

describe('SyncSettingsCard — manual sync flushes the writing editor (W-GUARD1)', () => {
  let flushSpy: MockInstance<() => Promise<void>> | null = null

  beforeEach(() => {
    locale.set('es')
    mockInvoke.mockReset()
    setSyncState(status())
  })

  afterEach(() => {
    flushSpy?.mockRestore()
    flushSpy = null
    mockInvoke.mockReset()
  })

  it('awaits writing.flush() to resolve exactly once before invoking sync_now', async () => {
    const order: string[] = []
    let resolveFlush!: () => void
    flushSpy = vi.spyOn(writing, 'flush').mockImplementation(
      () =>
        new Promise<void>((resolve) => {
          order.push('flush')
          resolveFlush = resolve
        })
    )
    routeInvoke({
      sync_now: () => {
        order.push('sync_now')
        return status()
      },
    })

    render(SyncSettingsCard)

    await fireEvent.click(await screen.findByRole('button', { name: 'Sincronizar ahora' }))

    await waitFor(() => expect(flushSpy).toHaveBeenCalledTimes(1))
    // The sync run must not start while the flush is still pending.
    expect(order).toEqual(['flush'])

    resolveFlush()

    await waitFor(() => expect(order).toEqual(['flush', 'sync_now']))
    expect(flushSpy).toHaveBeenCalledTimes(1)
  })

  it('surfaces a flush failure and never invokes sync_now', async () => {
    flushSpy = vi.spyOn(writing, 'flush').mockRejectedValue(new Error('flush failed'))
    routeInvoke({ sync_now: () => status() })

    render(SyncSettingsCard)

    await fireEvent.click(await screen.findByRole('button', { name: 'Sincronizar ahora' }))

    const alert = await screen.findByRole('alert')
    expect(alert).toHaveTextContent('flush failed')
    expect(flushSpy).toHaveBeenCalledTimes(1)
    expect(mockInvoke.mock.calls.filter(([command]) => command === 'sync_now')).toHaveLength(0)
  })
})

describe('SyncSettingsCard — manual sync feedback (finding 21)', () => {
  beforeEach(() => {
    locale.set('es')
    mockInvoke.mockReset()
    setSyncState(status())
    routeInvoke({ sync_now: () => status() })
  })

  afterEach(() => {
    mockInvoke.mockReset()
  })

  it('stays on «Sincronizando…» until the pass ends, then says it finished and when', async () => {
    render(SyncSettingsCard)
    expect(await screen.findByText('Todavía no se sincronizó')).toBeInTheDocument()

    await fireEvent.click(await screen.findByRole('button', { name: 'Sincronizar ahora' }))
    const running = await screen.findByRole('button', { name: 'Sincronizando…' })
    expect(running).toBeDisabled()

    const when = Date.UTC(2026, 10, 21, 15, 30)
    setSyncState(status({ last_sync_at: when }))

    expect(await screen.findByRole('button', { name: 'Sincronizar ahora' })).toBeEnabled()
    expect(await screen.findByText('Sincronización completa.')).toBeInTheDocument()
    expect(screen.getByText(`Última sincronización: ${formatDateTime(when)}`)).toBeInTheDocument()
  })
})

describe('SyncSettingsCard — isolated dev profile', () => {
  const devProfileStatus = () =>
    status({
      state: 'disabled',
      message:
        'sync_disabled_in_dev_profile: la sincronización está desactivada en el perfil de desarrollo',
    })

  beforeEach(() => {
    locale.set('es')
    mockInvoke.mockReset()
    routeInvoke()
  })

  afterEach(() => {
    mockInvoke.mockReset()
    setSyncState(status())
  })

  it('says sync is off and offers no way to sign in or register', async () => {
    setSyncState(devProfileStatus())
    render(SyncSettingsCard)

    expect(
      await screen.findByText(/desactivada en el perfil de desarrollo aislado: esta copia/)
    ).toBeInTheDocument()
    await fireEvent.input(screen.getByLabelText('Email'), { target: { value: 'a@b.co' } })
    await fireEvent.input(screen.getByLabelText('Contraseña'), {
      target: { value: 'correct horse battery' },
    })
    expect(screen.getByRole('button', { name: 'Iniciar sesión' })).toBeDisabled()
    expect(screen.getByRole('button', { name: 'Registrar cuenta' })).toBeDisabled()
  })

  it('shows nothing extra when sync is simply not signed in', async () => {
    setSyncState(status({ state: 'disabled' }))
    render(SyncSettingsCard)

    await screen.findByRole('button', { name: 'Iniciar sesión' })
    expect(screen.queryByText(/perfil de desarrollo/)).not.toBeInTheDocument()
  })
})

describe('SyncSettingsCard — what to sync (S1, S2)', () => {
  /** The account's choice, as the backend keeps it. */
  let stored: string
  const scopeRoutes = {
    sync_get_scope: () => stored,
    sync_set_scope: (args?: unknown) => {
      stored = (args as { scope: string }).scope
    },
  }

  beforeEach(() => {
    locale.set('es')
    mockInvoke.mockReset()
    setSyncState(status())
    stored = 'writings'
    routeInvoke(scopeRoutes)
  })

  afterEach(() => {
    mockInvoke.mockReset()
  })

  const option = (name: string) => screen.findByRole('radio', { name })

  it('offers both options with «Solo escritos» marked by default', async () => {
    render(SyncSettingsCard)

    expect(
      await screen.findByRole('radiogroup', { name: '¿Qué querés sincronizar?' })
    ).toBeInTheDocument()
    expect(await option('Solo escritos')).toBeChecked()
    expect(await option('Todo')).not.toBeChecked()
    expect(mockInvoke).not.toHaveBeenCalledWith('sync_set_scope', expect.anything())
  })

  it('marks the stored choice', async () => {
    stored = 'all'
    render(SyncSettingsCard)

    await waitFor(async () => expect(await option('Todo')).toBeChecked())
    expect(await option('Solo escritos')).not.toBeChecked()
  })

  const setCalls = () => mockInvoke.mock.calls.filter(([command]) => command === 'sync_set_scope')

  /** Marks «Todo» once the stored choice is loaded, and returns its confirmation. */
  async function chooseAll() {
    await waitFor(() => expect(mockInvoke).toHaveBeenCalledWith('sync_get_scope'))
    await fireEvent.click(await option('Todo'))
    return screen.findByRole('dialog', { name: '¿Sincronizar todo?' })
  }

  it('asks before «Todo», then saves it and refreshes the sync status', async () => {
    render(SyncSettingsCard)
    const dialog = await chooseAll()
    expect(dialog).toHaveTextContent(
      'Todos tus equipos van a subir sus colecciones, fotos y archivos, y a bajar los de los demás. Puede ocupar mucho espacio y tardar.'
    )
    expect(setCalls()).toHaveLength(0)
    syncStoreMock.refresh.mockClear()

    await fireEvent.click(within(dialog).getByRole('button', { name: 'Sincronizar todo' }))

    await waitFor(() => expect(syncStoreMock.refresh).toHaveBeenCalledTimes(1))
    expect(setCalls()).toEqual([['sync_set_scope', { scope: 'all' }]])
    expect(screen.queryByRole('dialog')).not.toBeInTheDocument()
    expect(await option('Todo')).toBeChecked()
  })

  it.each([
    [
      'Cancelar',
      (dialog: HTMLElement) =>
        fireEvent.click(within(dialog).getByRole('button', { name: 'Cancelar' })),
    ],
    ['Escape', (dialog: HTMLElement) => fireEvent.keyDown(dialog, { key: 'Escape' })],
  ])('keeps «Solo escritos» and saves nothing on %s', async (_how, dismiss) => {
    render(SyncSettingsCard)
    await dismiss(await chooseAll())

    await waitFor(() => expect(screen.queryByRole('dialog')).not.toBeInTheDocument())
    expect(await option('Solo escritos')).toBeChecked()
    expect(await option('Todo')).not.toBeChecked()
    expect(setCalls()).toHaveLength(0)
  })

  const MB = 1024 * 1024
  const room = (writings: number, all: number, used = 0, quota = 100 * MB) => ({
    used_bytes: used,
    quota_bytes: quota,
    writings: { files: 1, bytes: writings, fits: quota === 0 || used + writings <= quota },
    all: { files: 9, bytes: all, fits: quota === 0 || used + all <= quota },
  })
  const noRoomNotice = () => screen.queryByTestId('sync-no-room-notice')

  it('shows what each choice would upload and the free storage', async () => {
    routeInvoke({ ...scopeRoutes, sync_check_space: () => room(2 * MB, 30 * MB, 10 * MB) })
    render(SyncSettingsCard)

    expect(await screen.findByText(/Por subir desde este equipo: 2,0 MB/)).toBeInTheDocument()
    expect(screen.getByText(/Por subir desde este equipo: 30,0 MB/)).toBeInTheDocument()
    expect(screen.getByText('Espacio libre en la nube: 90,0 MB de 100,0 MB.')).toBeInTheDocument()
    expect(await option('Todo')).toBeEnabled()
    expect(noRoomNotice()).not.toBeInTheDocument()
  })

  it('blocks «Todo» when it does not fit, says why and offers more space', async () => {
    routeInvoke({ ...scopeRoutes, sync_check_space: () => room(2 * MB, 300 * MB) })
    render(SyncSettingsCard)

    const notice = await screen.findByTestId('sync-no-room-notice')
    expect(notice).toHaveTextContent('«Todo» no entra en tu plan')
    expect(notice).toHaveTextContent('300,0 MB para subir y quedan 100,0 MB libres')
    expect(await option('Todo')).toBeDisabled()
    expect(await option('Solo escritos')).toBeEnabled()

    await fireEvent.click(within(notice).getByRole('button', { name: 'Pedir más espacio' }))
    expect(
      await screen.findByText('Solicitar cambio de plan', { selector: 'h3' })
    ).toBeInTheDocument()
  })

  it('keeps «Todo» blocked until the first check ends', async () => {
    let finish: (check: unknown) => void = () => {}
    routeInvoke({
      ...scopeRoutes,
      sync_check_space: () => new Promise((resolve) => (finish = resolve)),
    })
    render(SyncSettingsCard)

    expect(await screen.findByText('Calculando cuánto ocupa…')).toBeInTheDocument()
    expect(await option('Todo')).toBeDisabled()

    finish(room(0, MB))
    await waitFor(async () => expect(await option('Todo')).toBeEnabled())
  })

  it('warns when not even the writings fit', async () => {
    routeInvoke({ ...scopeRoutes, sync_check_space: () => room(120 * MB, 300 * MB) })
    render(SyncSettingsCard)

    expect(await screen.findByTestId('sync-no-room-notice')).toHaveTextContent(
      'Tus escritos no entran en tu plan'
    )
  })

  it('never blocks an account that already syncs everything', async () => {
    stored = 'all'
    routeInvoke({ ...scopeRoutes, sync_check_space: () => room(2 * MB, 300 * MB) })
    render(SyncSettingsCard)

    await screen.findByText(/Por subir desde este equipo: 300,0 MB/)
    await waitFor(async () => expect(await option('Todo')).toBeChecked())
    expect(await option('Todo')).toBeEnabled()
    expect(noRoomNotice()).not.toBeInTheDocument()
  })

  it('leaves «Todo» available when the room is unknown, and explains a refusal', async () => {
    routeInvoke({
      ...scopeRoutes,
      sync_check_space: () => Promise.reject('sin conexión'),
      sync_set_scope: () =>
        Promise.reject('sync_scope_without_room: 5074260 bytes to upload, 0 of 100 used'),
    })
    render(SyncSettingsCard)
    await waitFor(async () => expect(await option('Todo')).toBeEnabled())
    const dialog = await chooseAll()
    await fireEvent.click(within(dialog).getByRole('button', { name: 'Sincronizar todo' }))

    expect(await screen.findByRole('alert')).toHaveTextContent(
      'No hay espacio en la nube para sincronizar todo'
    )
    expect(await option('Solo escritos')).toBeChecked()
  })

  it('goes back to «Solo escritos» at once, without asking', async () => {
    stored = 'all'
    render(SyncSettingsCard)
    await waitFor(async () => expect(await option('Todo')).toBeChecked())

    await fireEvent.click(await option('Solo escritos'))

    await waitFor(() => expect(setCalls()).toEqual([['sync_set_scope', { scope: 'writings' }]]))
    expect(screen.queryByRole('dialog')).not.toBeInTheDocument()
    expect(await option('Solo escritos')).toBeChecked()
  })

  it('goes back to the previous choice and shows the error when saving fails', async () => {
    routeInvoke({ sync_set_scope: () => Promise.reject('no se pudo guardar') })
    render(SyncSettingsCard)
    const dialog = await chooseAll()
    await fireEvent.click(within(dialog).getByRole('button', { name: 'Sincronizar todo' }))

    expect(await screen.findByRole('alert')).toHaveTextContent('no se pudo guardar')
    expect(await option('Solo escritos')).toBeChecked()
    expect(await option('Todo')).not.toBeChecked()
  })

  it('shows the choice made on another device once a sync brings it', async () => {
    render(SyncSettingsCard)
    expect(await option('Solo escritos')).toBeChecked()
    await waitFor(() => expect(mockInvoke).toHaveBeenCalledWith('sync_get_scope'))

    stored = 'all'
    setSyncState(status({ last_sync_at: 2 }))

    await waitFor(async () => expect(await option('Todo')).toBeChecked())
    expect(screen.queryByRole('dialog')).not.toBeInTheDocument()
  })

  it('stays on «Todo» when a sync ends before the choice is saved', async () => {
    let finishSave: () => void = () => {}
    routeInvoke({
      ...scopeRoutes,
      sync_set_scope: (args) =>
        new Promise<void>((resolve) => {
          finishSave = () => {
            scopeRoutes.sync_set_scope(args)
            resolve()
          }
        }),
    })
    render(SyncSettingsCard)
    const dialog = await chooseAll()
    await fireEvent.click(within(dialog).getByRole('button', { name: 'Sincronizar todo' }))
    await waitFor(() => expect(setCalls()).toHaveLength(1))

    // The pass that was running ends and the card reads the old choice.
    setSyncState(status({ last_sync_at: 2 }))
    await waitFor(async () => expect(await option('Solo escritos')).toBeChecked())
    finishSave()

    await waitFor(async () => expect(await option('Todo')).toBeChecked())
  })

  it('shows «Todo» after cancelling when another device chose it meanwhile', async () => {
    render(SyncSettingsCard)
    const dialog = await chooseAll()
    stored = 'all'
    setSyncState(status({ last_sync_at: 2 }))
    // That read is over before the person cancels.
    await new Promise((resolve) => setTimeout(resolve))

    await fireEvent.click(within(dialog).getByRole('button', { name: 'Cancelar' }))
    await waitFor(() => expect(screen.queryByRole('dialog')).not.toBeInTheDocument())

    await waitFor(async () => expect(await option('Todo')).toBeChecked())
    expect(setCalls()).toHaveLength(0)
  })
})

describe('SyncSettingsCard — free cloud space (S6)', () => {
  const freeSpy = vi.fn()

  beforeEach(() => {
    locale.set('es')
    mockInvoke.mockReset()
    freeSpy.mockReset().mockReturnValue({ freed_bytes: 1.5 * 1024 ** 2 })
    setSyncState(status())
    routeInvoke({ sync_free_library: (args) => freeSpy(args) })
  })

  afterEach(() => {
    mockInvoke.mockReset()
  })

  const usageReads = () =>
    mockInvoke.mock.calls.filter(([command]) => command === 'sync_get_usage').length

  async function openDialog() {
    await fireEvent.click(await screen.findByRole('button', { name: 'Liberar espacio en la nube' }))
    return screen.findByRole('dialog', { name: '¿Liberar espacio en la nube?' })
  }
  const typePassword = (dialog: HTMLElement) =>
    fireEvent.input(within(dialog).getByLabelText('Contraseña'), {
      target: { value: 'contraseña-larga' },
    })
  const confirmButton = (dialog: HTMLElement) =>
    within(dialog).getByRole('button', { name: 'Liberar espacio' })

  it('is not offered while the account syncs everything', async () => {
    routeInvoke({ sync_get_scope: () => 'all' })
    render(SyncSettingsCard)

    await waitFor(() => expect(screen.getByRole('radio', { name: 'Todo' })).toBeChecked())
    expect(
      screen.queryByRole('button', { name: 'Liberar espacio en la nube' })
    ).not.toBeInTheDocument()
  })

  it('asks for the password, says how much was freed and refreshes usage and status', async () => {
    render(SyncSettingsCard)
    const dialog = await openDialog()
    expect(dialog).toHaveTextContent('lo que esté solo en la nube se pierde')
    expect(confirmButton(dialog)).toBeDisabled()
    await typePassword(dialog)
    const readsBefore = usageReads()
    syncStoreMock.refresh.mockClear()

    await fireEvent.click(confirmButton(dialog))

    expect(
      await screen.findByText(
        'Se liberaron 1,5 MB. Lo que se subió en la última hora puede seguir en la nube: si hace falta, repetí la operación más tarde.'
      )
    ).toBeInTheDocument()
    expect(freeSpy.mock.calls).toEqual([[{ password: 'contraseña-larga' }]])
    expect(usageReads()).toBe(readsBefore + 1)
    expect(syncStoreMock.refresh).toHaveBeenCalledTimes(1)
    expect(screen.queryByRole('dialog')).not.toBeInTheDocument()
    expect(within(await openDialog()).getByLabelText('Contraseña')).toHaveValue('')
  })

  it('shows the error and keeps the dialog open when the server refuses', async () => {
    freeSpy.mockImplementation(() => Promise.reject('contraseña incorrecta'))
    render(SyncSettingsCard)
    const dialog = await openDialog()
    await typePassword(dialog)
    const readsBefore = usageReads()

    await fireEvent.click(confirmButton(dialog))

    expect(await within(dialog).findByRole('alert')).toHaveTextContent('contraseña incorrecta')
    expect(screen.getByRole('dialog')).toBeInTheDocument()
    expect(usageReads()).toBe(readsBefore)

    // The error belongs to that attempt: a new dialog starts clean.
    await fireEvent.click(within(dialog).getByRole('button', { name: 'Cancelar' }))
    expect(within(await openDialog()).queryByRole('alert')).not.toBeInTheDocument()
  })

  it('shows a failed server-data deletion inside its dialog', async () => {
    routeInvoke({ sync_delete_account: () => Promise.reject('contraseña incorrecta') })
    render(SyncSettingsCard)
    await fireEvent.click(
      await screen.findByRole('button', { name: 'Borrar mis datos del servidor' })
    )
    const dialog = await screen.findByRole('dialog', { name: 'Borrar datos del servidor' })
    await typePassword(dialog)
    await fireEvent.click(within(dialog).getByRole('button', { name: 'Borrar todo' }))

    expect(await within(dialog).findByRole('alert')).toHaveTextContent('contraseña incorrecta')
  })

  it.each([
    [
      'several files are missing',
      () => ({ files: 12, complete: true }),
      'A este equipo le faltan bajar 12 archivos: si liberás ahora y no están en otro equipo, se pierden.',
    ],
    [
      'one file is missing',
      () => ({ files: 1, complete: false }),
      'A este equipo le falta bajar 1 archivo: si liberás ahora y no está en otro equipo, se pierde.',
    ],
    [
      'the library never finished downloading',
      () => ({ files: 0, complete: false }),
      'Este equipo todavía no terminó de bajar tu biblioteca: si liberás ahora, lo que falte y no esté en otro equipo se pierde.',
    ],
    [
      'it cannot be known',
      () => Promise.reject('sin respuesta'),
      'Este equipo todavía no terminó de bajar tu biblioteca: si liberás ahora, lo que falte y no esté en otro equipo se pierde.',
    ],
  ])('warns before freeing when %s, and still allows it', async (_case, missing, warning) => {
    routeInvoke({ sync_library_missing: missing })
    render(SyncSettingsCard)
    const dialog = await openDialog()

    expect(await within(dialog).findByText(warning)).toBeInTheDocument()
    await typePassword(dialog)
    expect(confirmButton(dialog)).toBeEnabled()
  })

  it('cannot be confirmed before knowing what this device lacks', async () => {
    let answer: (value: unknown) => void = () => {}
    routeInvoke({ sync_library_missing: () => new Promise((resolve) => (answer = resolve)) })
    render(SyncSettingsCard)
    const dialog = await openDialog()
    await typePassword(dialog)
    expect(confirmButton(dialog)).toBeDisabled()

    answer({ files: 0, complete: true })
    await waitFor(() => expect(confirmButton(dialog)).toBeEnabled())
  })

  it('warns of nothing when this device has the whole library', async () => {
    render(SyncSettingsCard)
    const dialog = await openDialog()
    await waitFor(() => expect(mockInvoke).toHaveBeenCalledWith('sync_library_missing'))
    await new Promise((resolve) => setTimeout(resolve))

    expect(within(dialog).queryByRole('status')).not.toBeInTheDocument()
  })

  it('explains a refusal because the account is on «Todo» and rereads the choice', async () => {
    let stored = 'writings'
    routeInvoke({
      sync_get_scope: () => stored,
      sync_free_library: () => {
        stored = 'all'
        return Promise.reject('api error 409 (scope_not_writings): m')
      },
    })
    render(SyncSettingsCard)
    const dialog = await openDialog()
    await typePassword(dialog)
    await fireEvent.click(confirmButton(dialog))

    expect(await within(dialog).findByRole('alert')).toHaveTextContent(
      'La cuenta está en «Todo». Elegí «Solo escritos» antes de liberar espacio.'
    )
    await waitFor(() =>
      expect(screen.getByRole('radio', { name: 'Todo', hidden: true })).toBeChecked()
    )
  })

  it('frees nothing when cancelled, and forgets the password', async () => {
    render(SyncSettingsCard)
    const dialog = await openDialog()
    await typePassword(dialog)
    await fireEvent.click(within(dialog).getByRole('button', { name: 'Cancelar' }))

    expect(screen.queryByRole('dialog')).not.toBeInTheDocument()
    expect(freeSpy).not.toHaveBeenCalled()
    expect(within(await openDialog()).getByLabelText('Contraseña')).toHaveValue('')
  })
})

describe('SyncSettingsCard — auto-sync interval stepper', () => {
  beforeEach(() => {
    locale.set('es')
    mockInvoke.mockReset()
    setSyncState(status())
    routeInvoke()
  })

  afterEach(() => {
    mockInvoke.mockReset()
    setSyncState(status())
  })

  function intervalStepper() {
    const field = screen.getByRole('spinbutton', {
      name: 'Intervalo (minutos)',
    }) as HTMLInputElement
    const buttons = within(field.closest('.number-field') as HTMLElement)
    return {
      field,
      decrease: buttons.getByRole('button', { name: 'Disminuir' }),
      increase: buttons.getByRole('button', { name: 'Aumentar' }),
    }
  }

  it('steps the interval and saves the numeric writeback', async () => {
    render(SyncSettingsCard)
    const { field, increase } = await waitFor(() => intervalStepper())
    await waitFor(() => expect(field).toHaveValue(5))

    // The stepper writes a number back: the old `.trim()` on the raw value
    // crashed there and the save never reached the backend.
    await fireEvent.click(increase)
    await waitFor(() =>
      expect(mockInvoke).toHaveBeenCalledWith('sync_set_auto', {
        enabled: true,
        intervalMin: 6,
      })
    )
    expect(field).toHaveValue(6)
  })

  it('falls back to the default when the field is cleared', async () => {
    render(SyncSettingsCard)
    const { field } = await waitFor(() => intervalStepper())
    await waitFor(() => expect(field).toHaveValue(5))

    await fireEvent.input(field, { target: { value: '' } })
    await fireEvent.change(field)
    await waitFor(() =>
      expect(mockInvoke).toHaveBeenCalledWith('sync_set_auto', {
        enabled: true,
        intervalMin: 5,
      })
    )
  })

  it('keeps a typed value and disables the decrease at the one-minute minimum', async () => {
    render(SyncSettingsCard)
    const { field, decrease } = await waitFor(() => intervalStepper())
    await waitFor(() => expect(field).toHaveValue(5))

    await fireEvent.input(field, { target: { value: '15' } })
    expect(field.value).toBe('15')
    await fireEvent.change(field)
    await waitFor(() =>
      expect(mockInvoke).toHaveBeenCalledWith('sync_set_auto', {
        enabled: true,
        intervalMin: 15,
      })
    )

    for (let i = 0; i < 14; i++) await fireEvent.click(decrease)
    await waitFor(() => expect(field).toHaveValue(1))
    await waitFor(() => expect(decrease).toHaveAttribute('aria-disabled', 'true'))
  })
})
