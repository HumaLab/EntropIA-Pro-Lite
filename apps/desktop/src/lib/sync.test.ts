import { beforeEach, describe, expect, it, vi } from 'vitest'
import { invoke } from '@tauri-apps/api/core'
import { locale } from './i18n'
import {
  accountSpaceWarning,
  describeSyncError,
  ensureSyncCapture,
  SyncEventManager,
  syncAckAllConflicts,
  syncAckConflict,
  syncDeleteAccount,
  syncDeleteNotification,
  syncGetScope,
  syncGetUsage,
  syncLibraryMissing,
  syncListConflicts,
  syncListDevices,
  syncListNotifications,
  syncListPlans,
  syncLogin,
  syncLogout,
  syncFreeLibrary,
  syncFullResync,
  syncMarkNotificationRead,
  syncNow,
  syncRegisterAccount,
  syncRequestPlanChange,
  syncReverifyBlobs,
  syncRevokeDevice,
  syncSetAuto,
  syncSetScope,
  syncStatus,
  SYNC_STATUS_EVENT,
  type NotificationItem,
  type PlanCatalogItem,
  type SyncStatus,
} from './sync'

const mockInvoke = vi.mocked(invoke)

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

describe('accountSpaceWarning', () => {
  it.each([
    [79, 100, null],
    [799, 1000, null],
    [80, 100, { level: 'low', percent: 80 }],
    [94, 100, { level: 'low', percent: 94 }],
    [95, 100, { level: 'critical', percent: 95 }],
    [130, 100, { level: 'critical', percent: 100 }],
    [500, 0, null],
  ])('with %i of %i used', (used_bytes, quota_bytes, expected) => {
    const warning = accountSpaceWarning({ account_space: { used_bytes, quota_bytes } })
    expect(warning && { level: warning.level, percent: warning.percent }).toEqual(expected)
  })

  it('says nothing while the space is unknown', () => {
    expect(accountSpaceWarning({})).toBeNull()
  })
})

describe('sync.ts invoke wrappers', () => {
  beforeEach(() => {
    mockInvoke.mockReset().mockResolvedValue(undefined)
    locale.set('es')
  })

  it('maps camelCase args to the snake_case commands', async () => {
    mockInvoke.mockResolvedValue('acc-1')
    await ensureSyncCapture()
    expect(mockInvoke).toHaveBeenCalledWith('sync_ensure_capture')

    await syncRegisterAccount('https://sync.x', 'ana@x.com', 'supersecret1')
    expect(mockInvoke).toHaveBeenCalledWith('sync_register_account', {
      serverUrl: 'https://sync.x',
      email: 'ana@x.com',
      password: 'supersecret1',
    })

    await syncLogin('https://sync.x', 'ana@x.com', 'supersecret1')
    expect(mockInvoke).toHaveBeenCalledWith('sync_login', {
      serverUrl: 'https://sync.x',
      email: 'ana@x.com',
      password: 'supersecret1',
    })

    await syncLogout()
    expect(mockInvoke).toHaveBeenCalledWith('sync_logout')

    await syncStatus()
    expect(mockInvoke).toHaveBeenCalledWith('sync_status')

    await syncNow()
    expect(mockInvoke).toHaveBeenCalledWith('sync_now')

    await syncSetAuto(true, 7)
    expect(mockInvoke).toHaveBeenCalledWith('sync_set_auto', { enabled: true, intervalMin: 7 })

    mockInvoke.mockResolvedValueOnce('all')
    await expect(syncGetScope()).resolves.toBe('all')
    expect(mockInvoke).toHaveBeenCalledWith('sync_get_scope')

    await syncSetScope('writings')
    expect(mockInvoke).toHaveBeenCalledWith('sync_set_scope', { scope: 'writings' })

    await syncListDevices()
    expect(mockInvoke).toHaveBeenCalledWith('sync_list_devices')

    await syncRevokeDevice('dev-2')
    expect(mockInvoke).toHaveBeenCalledWith('sync_revoke_device', { deviceId: 'dev-2' })

    await syncListConflicts(25, 50)
    expect(mockInvoke).toHaveBeenCalledWith('sync_list_conflicts', { limit: 25, offset: 50 })

    await syncAckConflict('cf-1')
    expect(mockInvoke).toHaveBeenCalledWith('sync_ack_conflict', { conflictId: 'cf-1' })

    await syncAckAllConflicts()
    expect(mockInvoke).toHaveBeenCalledWith('sync_ack_all_conflicts')

    await syncGetUsage()
    expect(mockInvoke).toHaveBeenCalledWith('sync_get_usage')

    await syncDeleteAccount('supersecret1')
    expect(mockInvoke).toHaveBeenCalledWith('sync_delete_account', { password: 'supersecret1' })

    mockInvoke.mockResolvedValueOnce({ freed_bytes: 42 })
    await expect(syncFreeLibrary('supersecret1')).resolves.toEqual({ freed_bytes: 42 })
    expect(mockInvoke).toHaveBeenCalledWith('sync_free_library', { password: 'supersecret1' })

    mockInvoke.mockResolvedValueOnce({ files: 3, complete: true })
    await expect(syncLibraryMissing()).resolves.toEqual({ files: 3, complete: true })
    expect(mockInvoke).toHaveBeenCalledWith('sync_library_missing')

    await syncReverifyBlobs()
    expect(mockInvoke).toHaveBeenCalledWith('sync_reverify_blobs')

    await syncFullResync()
    expect(mockInvoke).toHaveBeenCalledWith('sync_full_resync')
  })

  it('maps the plan + notification commands (S2 contract)', async () => {
    mockInvoke.mockResolvedValue([])
    await syncListPlans()
    expect(mockInvoke).toHaveBeenCalledWith('sync_list_plans')

    mockInvoke.mockResolvedValue({
      id: 'req-1',
      current_plan_id: 'free',
      requested_plan_id: 'gb5',
      note: 'need space',
      status: 'pending',
      created_at: 1,
    })
    await syncRequestPlanChange('gb5', 'need space')
    // The argument crosses the wire as camelCase `requestedPlanId`.
    expect(mockInvoke).toHaveBeenCalledWith('sync_request_plan_change', {
      requestedPlanId: 'gb5',
      note: 'need space',
    })

    mockInvoke.mockResolvedValue([])
    await syncListNotifications('cursor-9', 50)
    expect(mockInvoke).toHaveBeenCalledWith('sync_list_notifications', {
      since: 'cursor-9',
      limit: 50,
    })

    mockInvoke.mockResolvedValue(undefined)
    await syncMarkNotificationRead('ntf-7')
    expect(mockInvoke).toHaveBeenCalledWith('sync_mark_notification_read', { id: 'ntf-7' })

    mockInvoke.mockResolvedValue(undefined)
    await syncDeleteNotification('ntf-7')
    expect(mockInvoke).toHaveBeenCalledWith('sync_delete_notification', { id: 'ntf-7' })
  })

  it('coerces non-array list returns to []', async () => {
    mockInvoke.mockResolvedValue(undefined)
    await expect(syncListPlans()).resolves.toEqual([])
    await expect(syncListNotifications()).resolves.toEqual([])
  })

  it('returns the plan catalogue and notification list verbatim', async () => {
    const plans: PlanCatalogItem[] = [
      {
        id: 'free',
        name: 'Free',
        quota_bytes: 0,
        price_cents: 0,
        currency: 'ARS',
        period: 'month',
        description: null,
        is_current: true,
      },
    ]
    mockInvoke.mockResolvedValue(plans)
    await expect(syncListPlans()).resolves.toEqual(plans)

    const notifs: NotificationItem[] = [
      {
        id: 'ntf-1',
        kind: 'plan',
        category: '',
        severity: 'info',
        title: 'Plan actualizado',
        body: 'Tu plan cambió.',
        created_at: 1_700_000_000,
        read_at: null,
      },
    ]
    mockInvoke.mockResolvedValue(notifs)
    await expect(syncListNotifications()).resolves.toEqual(notifs)
  })

  it('returns the account id from registration', async () => {
    mockInvoke.mockResolvedValue('acc-42')
    await expect(syncRegisterAccount('https://x', 'a@x', 'passwordpass')).resolves.toBe('acc-42')
  })

  it('returns the status snapshot from sync_now', async () => {
    const snapshot = status({ state: 'syncing', pending: 3 })
    mockInvoke.mockResolvedValue(snapshot)
    await expect(syncNow()).resolves.toEqual(snapshot)
  })

  it('returns the status snapshot from sync_full_resync', async () => {
    const snapshot = status({ state: 'syncing', pending: 3 })
    mockInvoke.mockResolvedValue(snapshot)
    await expect(syncFullResync()).resolves.toEqual(snapshot)
  })
})

describe('describeSyncError', () => {
  beforeEach(() => {
    locale.set('es')
  })

  it('shows a server message without its status prefix', () => {
    expect(describeSyncError('api error 400 (bad_request): No existe esa cuenta')).toBe(
      'No existe esa cuenta'
    )
  })

  it('explains why space cannot be freed while the account syncs everything', () => {
    expect(describeSyncError('api error 409 (scope_not_writings): m')).toBe(
      'La cuenta está en «Todo». Elegí «Solo escritos» antes de liberar espacio.'
    )
  })

  it('explains that the isolated dev profile has sync off', () => {
    const raw =
      'sync_disabled_in_dev_profile: la sincronización está desactivada en el perfil de desarrollo'
    expect(describeSyncError(raw)).toBe(
      'La sincronización está desactivada en el perfil de desarrollo aislado.'
    )
    locale.set('en')
    expect(describeSyncError(raw)).toBe('Sync is turned off in the isolated development profile.')
  })

  it('explains that a dev profile may only sync with its local server', () => {
    const raw =
      'sync_server_refused_in_dev_profile: un perfil de desarrollo solo puede sincronizar con el servidor local indicado'
    expect(describeSyncError(raw)).toBe(
      'El perfil de desarrollo solo puede sincronizar con el servidor local indicado en ENTROPIA_DEV_SYNC_SERVER.'
    )
    locale.set('en')
    expect(describeSyncError(raw)).toBe(
      'The development profile can only sync with the local server named in ENTROPIA_DEV_SYNC_SERVER.'
    )
  })

  it('maps the stable error codes/statuses to human messages', () => {
    expect(describeSyncError('api error 426 (schema_upgrade_required): old')).toBe(
      'Actualizá la app: el servidor pide un esquema más nuevo.'
    )
    expect(describeSyncError('api error 507 (insufficient_storage): full')).toBe(
      'Almacenamiento del servidor lleno.'
    )
    expect(describeSyncError('api error 400 (clock_skew): drift')).toBe(
      'Revisá el reloj del dispositivo.'
    )
    expect(describeSyncError('api error 403 (registration_closed): closed')).toBe(
      'El registro está cerrado en este servidor.'
    )
    expect(describeSyncError('api error 409 (email_taken): taken')).toBe(
      'Ya existe una cuenta con ese email.'
    )
    expect(describeSyncError('api error 409 (plan_request_pending): in review')).toBe(
      'Ya tenés una solicitud de cambio de plan en revisión.'
    )
    expect(describeSyncError('api error 401 (unauthorized): nope')).toBe(
      'Credenciales inválidas o sesión revocada.'
    )
    expect(describeSyncError('api error 403 (account_suspended): blocked')).toBe(
      'Tu cuenta está suspendida. Contactá al administrador para reactivarla.'
    )
    expect(describeSyncError('api error 403 (subscription_expired): lapsed')).toBe(
      'Tu suscripción venció. Podés seguir descargando, pero no vas a poder subir cambios hasta renovarla.'
    )
    expect(
      describeSyncError('api error 413 (blob_too_large): el blob supera el tamaño máximo permitido')
    ).toBe('Un archivo supera el tamaño máximo permitido por el servidor.')
  })

  it('maps in English too', () => {
    locale.set('en')
    expect(describeSyncError('api error 426 (schema_upgrade_required): old')).toBe(
      'Update the app: the server requires a newer schema.'
    )
    expect(describeSyncError('api error 403 (account_suspended): blocked')).toBe(
      'Your account is suspended. Contact the administrator to reactivate it.'
    )
    expect(describeSyncError('api error 403 (subscription_expired): lapsed')).toBe(
      'Your subscription has expired. You can still download, but you cannot upload changes until you renew.'
    )
  })

  it('explains a missing or empty system keyring instead of the DBus error', () => {
    // What Rust returns on Linux without a usable keyring (sync/session.rs).
    for (const raw of [
      'credential_store_unavailable: [sync] failed to store device token in keyring: Platform secure storage failure: DBus error: The name org.freedesktop.secrets was not provided by any .service files',
      "credential_store_unavailable: [sync] failed to read device token in keyring: Couldn't access platform secure storage: Secret Service: no result found",
    ]) {
      expect(describeSyncError(raw)).toBe(
        'La sincronización necesita el llavero del sistema y no hay ninguno disponible. En Linux, instalá gnome-keyring o KWallet y creá un llavero predeterminado (por ejemplo, con la app «Contraseñas y claves»); después volvé a iniciar sesión.'
      )
    }
  })

  it('falls back to the raw message, then a generic message', () => {
    expect(describeSyncError('network error: connection refused')).toBe(
      'network error: connection refused'
    )
    expect(describeSyncError('')).toBe('No se pudo completar la operación de sincronización.')
    expect(describeSyncError(new Error('boom'))).toBe('boom')
  })
})

describe('SyncEventManager', () => {
  it('forwards sync:status payloads and cleans up on stop', async () => {
    const received: SyncStatus[] = []
    const manager = new SyncEventManager((s) => received.push(s))

    const unlisten = vi.fn()
    let captured: ((e: { payload: unknown }) => void) | null = null
    const listen = vi.fn(async (event: string, cb: (e: { payload: unknown }) => void) => {
      expect(event).toBe(SYNC_STATUS_EVENT)
      captured = cb
      return unlisten
    })

    await manager.startListening(listen)
    expect(listen).toHaveBeenCalledTimes(1)

    captured!({ payload: status({ state: 'syncing' }) })
    expect(received).toHaveLength(1)
    expect(received.at(0)?.state).toBe('syncing')

    manager.stopListening()
    expect(unlisten).toHaveBeenCalledTimes(1)
  })

  it('unlistens a late registration if stopListening ran first (generation guard)', async () => {
    const manager = new SyncEventManager(() => {})
    const unlisten = vi.fn()

    // listen resolves only after we have already called stopListening.
    let resolveListen!: (fn: () => void) => void
    const listen = vi.fn(
      () =>
        new Promise<() => void>((resolve) => {
          resolveListen = resolve
        })
    )

    const startPromise = manager.startListening(listen)
    // Stop BEFORE the listen() promise resolves: the generation advances.
    manager.stopListening()
    resolveListen(unlisten)
    await startPromise

    // The late registration is unlistened immediately, not leaked.
    expect(unlisten).toHaveBeenCalledTimes(1)
  })
})
