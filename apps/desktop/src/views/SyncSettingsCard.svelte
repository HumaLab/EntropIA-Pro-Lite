<script lang="ts">
  /**
   * Cloud sync settings card (DESIGN §11). Lives in the SettingsView `api` tab.
   * Binds EXCLUSIVELY to the `sync_*` commands (DESIGN §11): it NEVER calls
   * `settingsGet`/`settingsSet` — sync config lives only in `sync_meta` + the
   * keyring. The device token never crosses this boundary (DESIGN §8).
   *
   * Surface: fixed EntropIA Cloud endpoint, email/password with Registrar/Iniciar
   * sesión/Cerrar sesión, device list with revoke (ConfirmDialog),
   * what the account syncs, auto-sync toggle + interval, "Sincronizar ahora",
   * storage usage, compact conflicts summary + logs notification, "Liberar espacio
   * en la nube" and "Borrar mis datos del servidor" (password ConfirmDialog),
   * "Re-verificar archivos", and a first-sync preflight confirm when pending blob
   * bytes exceed 500 MB.
   */
  import { onMount, onDestroy } from 'svelte'
  import { formatDateTime, formatNumber, locale, t } from '$lib/i18n'
  import {
    DEFAULT_SYNC_SERVER_URL,
    accountSpaceWarning,
    describeSyncError,
    syncAckAllConflicts,
    syncDeleteAccount,
    syncFreeLibrary,
    syncFullResync,
    syncGetUsage,
    syncLibraryMissing,
    syncListConflicts,
    syncListDevices,
    syncListPlans,
    syncLogin,
    syncLogout,
    syncRegisterAccount,
    syncRequestPlanChange,
    syncReverifyBlobs,
    syncRevokeDevice,
    syncGetAuto,
    syncSetAuto,
    syncGetScope,
    syncSetScope,
    syncCheckSpace,
    type LibraryMissing,
    type PlanCatalogItem,
    type SyncConflict,
    type SyncDevice,
    type SyncScope,
    type SyncSpaceCheck,
    type SyncStatus,
    type SyncUsage,
  } from '$lib/sync'
  import { syncAndWait, syncStore } from '$lib/sync-store'
  import { writing } from '$lib/writing'
  import { appendLog } from '$lib/logs'
  import { isInflight, trackInflight, whenInflightSettles } from '$lib/inflight.svelte'
  import {
    ActionIcon,
    Button,
    Card,
    Checkbox,
    ConfirmDialog,
    IconButton,
    Input,
    NumberField,
    RadioCard,
    RadioGroup,
    SelectTrigger,
    StatusBadge,
    Textarea,
    ToolbarMenu,
    type ToolbarMenuItem,
  } from '@entropia/ui'

  // First-sync preflight threshold (DESIGN §11): 500 MB of pending blob bytes.
  const PREFLIGHT_THRESHOLD_BYTES = 500 * 1024 * 1024

  const currentLocale = locale

  // ── Live status (from the module-level store) ──
  let status = $state<SyncStatus>(syncStore.status)
  const unsubscribe = syncStore.subscribe((next) => {
    const synced = next.last_sync_at && next.last_sync_at !== status.last_sync_at
    status = next
    // The pass may have brought a choice made on another device.
    if (synced) {
      void refreshScope()
      refreshRoom()
    }
  })

  const loggedIn = $derived(status.state !== 'disabled')
  /** The isolated dev profile has sync off for good: the backend says so in the status. */
  const devProfile = $derived(
    status.state === 'disabled' &&
      Boolean(status.message?.startsWith('sync_disabled_in_dev_profile'))
  )

  const disabledStatus: SyncStatus = {
    state: 'disabled',
    last_sync_at: null,
    pending: 0,
    blobs_pending: 0,
    pending_blob_bytes: 0,
    conflicts: 0,
    clock_warning: false,
  }

  // ── Session form ──
  let email = $state('')
  let password = $state('')
  let showPassword = $state(false)

  // ── What the account syncs ──
  let scope = $state<SyncScope>('writings')
  /** With writings only, a full account (507) arrives as the cycle's error, worded
   * by `classify_error` (src-tauri/src/sync/engine.rs), without a file count. */
  const writingsDoNotFit = $derived(
    scope === 'writings' && status.message === 'El almacenamiento del servidor está lleno.'
  )
  /** «Todo» is marked but waits for its confirmation. */
  let showScopeAll = $state(false)

  // ── Room in the account for each choice ──
  let space = $state<SyncSpaceCheck | null>(null)
  let checkingSpace = $state(false)
  const freeSpace = $derived(space ? Math.max(space.quota_bytes - space.used_bytes, 0) : 0)
  /** The first check decides whether «Todo» can be chosen; the server settles it if it fails. */
  const allBlocked = $derived(scope === 'writings' && (space ? !space.all.fits : checkingSpace))
  const noRoom = $derived.by(() => {
    if (!space || scope !== 'writings') return null
    if (!space.writings.fits) return 'Writings' as const
    return space.all.fits ? null : ('All' as const)
  })

  /** The account is running out of space; once files are left out, that notice replaces it. */
  const spaceWarning = $derived(
    status.storage_full || writingsDoNotFit ? null : accountSpaceWarning(status)
  )

  // ── Auto-sync ──
  let autoEnabled = $state(true)
  // The stepper writes numbers back (and null once cleared); normalize at use.
  let autoInterval: string | number | null = $state('5')

  // ── Remote data ──
  let devices = $state<SyncDevice[]>([])
  let usage = $state<SyncUsage | null>(null)
  let conflicts = $state<SyncConflict[]>([])
  // The real unacknowledged total (DESIGN §11 status payload), NOT a count over
  // `conflicts` — that list is only the newest page (see refreshConflicts), so
  // counting it undercounts once there are more conflicts than one page holds.
  let pendingConflictCount = $derived(status.conflicts)
  const loggedConflictIds = new Set<string>()

  // ── Async / feedback flags ──
  let busy = $state<
    'register' | 'login' | 'logout' | 'sync' | 'reverify' | 'fullResync' | 'auto' | null
  >(null)
  let feedback = $state<{ tone: 'success' | 'error'; text: string } | null>(null)

  // ── Dialog state ──
  let deviceToRevoke = $state<SyncDevice | null>(null)
  let revoking = $state(false)
  let showDeleteAccount = $state(false)
  let showFreeLibrary = $state(false)
  // Shared by the two password dialogs, never open at once.
  let deletePassword = $state('')
  let deleting = $state(false)
  let passwordDialogError = $state<string | null>(null)
  /** Read each time the free dialog opens; null until it answers. */
  let libraryMissing = $state<LibraryMissing | null>(null)
  // A full resync keeps running after the user leaves Configuración: coming
  // back reopens its dialog, still confirming, until it ends.
  const FULL_RESYNC_KEY = 'sync:full-resync'
  let showFullResync = $state(isInflight(FULL_RESYNC_KEY))
  void whenInflightSettles(FULL_RESYNC_KEY)?.then(() => {
    showFullResync = false
    void syncStore.refresh()
  })
  let ownFullResyncing = $state(false)
  const fullResyncing = $derived(ownFullResyncing || isInflight(FULL_RESYNC_KEY))
  let pendingPreflightBytes = $state<number | null>(null)

  // ── Plan change request (NOTIFICATIONS.md §1) ──
  let showPlanModal = $state(false)
  let plans = $state<PlanCatalogItem[]>([])
  let plansLoading = $state(false)
  let plansError = $state<string | null>(null)
  let selectedPlanId = $state('')
  let planNote = $state('')
  let planMenuOpen = $state(false)
  let requestingPlan = $state(false)
  let planRequestError = $state<string | null>(null)
  // Locally-tracked pending request (seeds from usage, then updates on submit/409).
  let pendingPlanRequest = $state<string | null>(null)

  // Target plans = catalogue minus the current plan; server already sorts ASC.
  const targetPlans = $derived(plans.filter((p) => !p.is_current))
  const currentPlanName = $derived(plans.find((p) => p.is_current)?.name ?? usage?.plan_name ?? '—')

  // ── Validation ──
  const passwordValid = $derived(password.length >= 10)
  const canRegister = $derived(
    Boolean(email.trim() && passwordValid) && busy === null && !devProfile
  )
  const canLogin = $derived(Boolean(email.trim() && password) && busy === null && !devProfile)

  onMount(() => {
    void syncStore.initialize()
    if (loggedIn) {
      void refreshAll()
    }
  })

  onDestroy(() => {
    unsubscribe()
  })

  function setError(error: unknown) {
    feedback = { tone: 'error', text: describeSyncError(error) }
  }

  function setSuccess(text: string) {
    feedback = { tone: 'success', text }
  }

  function formatBytes(bytes: number): string {
    if (bytes <= 0) return '0 B'
    const units = ['B', 'KB', 'MB', 'GB', 'TB']
    const exp = Math.min(Math.floor(Math.log(bytes) / Math.log(1024)), units.length - 1)
    const value = bytes / 1024 ** exp
    return `${formatNumber(value, { minimumFractionDigits: exp === 0 ? 0 : 1, maximumFractionDigits: exp === 0 ? 0 : 1 })} ${units[exp]}`
  }

  function formatWhen(ms: number): string {
    if (!ms) return '—'
    return formatDateTime(ms)
  }

  async function refreshAll() {
    await Promise.all([
      refreshDevices(),
      refreshUsage(),
      refreshConflicts(),
      refreshScope(),
      refreshAuto(),
      refreshSpace(),
    ])
  }

  async function refreshSpace() {
    checkingSpace = true
    try {
      space = (await syncCheckSpace()) ?? null
    } catch {
      // Unknown room: the sizes are not shown, and saving «Todo» checks again.
      space = null
    } finally {
      checkingSpace = false
    }
  }

  function refreshRoom() {
    void refreshUsage()
    void refreshSpace()
  }

  /** The option's text, with what it still has to upload from here. */
  function scopeDescription(text: string, bytes: number | undefined): string {
    if (bytes === undefined) return text
    return `${text} ${t('sync.card.spaceToUpload', { size: formatBytes(bytes) })}`
  }

  async function refreshScope() {
    try {
      const stored = await syncGetScope()
      if (!showScopeAll) scope = stored
    } catch (error) {
      setError(error)
    }
  }

  /** The toggle shows what is stored, not its default. */
  async function refreshAuto() {
    try {
      const auto = await syncGetAuto()
      autoEnabled = auto.enabled
      autoInterval = String(auto.interval_min)
    } catch {
      // An older backend: keep the defaults the card always showed.
    }
  }

  async function refreshDevices() {
    try {
      devices = collapseDevices(await syncListDevices())
    } catch (error) {
      setError(error)
    }
  }

  /**
   * Collapses historical duplicate device rows down to a single current state per
   * physical device. Repeated logout/login cycles can produce different device ids
   * with the same visible identity (name + platform); the UI should show the best
   * representative instead of the whole session history.
   */
  function collapseDevices(rows: SyncDevice[]): SyncDevice[] {
    const normalize = (value: string | null | undefined): string =>
      (value ?? '').trim().toLowerCase()
    const keyOf = (device: SyncDevice): string => {
      const name = normalize(device.name)
      const platform = normalize(device.platform)
      return name || platform ? `${name}|${platform}` : `id:${device.id}`
    }
    const priority = (device: SyncDevice): number => {
      if (device.current) return 2
      if (!device.revoked) return 1
      return 0
    }
    const newer = (a: SyncDevice, b: SyncDevice): SyncDevice => {
      if (a.last_seen_at !== b.last_seen_at) return a.last_seen_at > b.last_seen_at ? a : b
      return a.created_at >= b.created_at ? a : b
    }

    const groups = new Map<string, SyncDevice>()
    for (const row of rows) {
      const key = keyOf(row)
      const existing = groups.get(key)
      if (!existing) {
        groups.set(key, row)
        continue
      }

      const incomingPriority = priority(row)
      const existingPriority = priority(existing)
      if (incomingPriority > existingPriority) {
        groups.set(key, row)
      } else if (incomingPriority === existingPriority) {
        groups.set(key, newer(row, existing))
      }
    }

    return Array.from(groups.values())
  }

  async function refreshUsage() {
    try {
      usage = await syncGetUsage()
      // Seed the persistent "request under review" banner from usage (§1).
      pendingPlanRequest = usage.pending_plan_request ?? null
    } catch (error) {
      setError(error)
    }
  }

  async function refreshConflicts() {
    try {
      conflicts = await syncListConflicts(50, 0)
      await notifyConflictsInLogs(conflicts)
    } catch (error) {
      setError(error)
    }
  }

  function conflictLogMessage(conflict: SyncConflict): string {
    const header = t('sync.card.conflictLogMessage', {
      reason: conflict.reason,
      table: conflict.table_name,
      row: conflict.row_id,
    })
    const details = [conflict.winner_summary, conflict.loser_payload].filter(Boolean).join('\n\n')
    return details ? `${header}\n${details}` : header
  }

  async function notifyConflictsInLogs(rows: SyncConflict[]) {
    const pending = rows.filter((conflict) => !conflict.acknowledged)
    for (const conflict of pending) {
      if (loggedConflictIds.has(conflict.id)) continue
      loggedConflictIds.add(conflict.id)
      try {
        await appendLog('warn', 'sync/conflicts', conflictLogMessage(conflict))
      } catch {
        // Logging is diagnostic only; conflict refresh must not fail because Logs are unavailable.
      }
    }
  }

  async function handleRegister() {
    if (!canRegister) return
    busy = 'register'
    feedback = null
    try {
      await syncRegisterAccount(DEFAULT_SYNC_SERVER_URL, email.trim(), password)
      setSuccess(t('sync.card.registered'))
    } catch (error) {
      setError(error)
    } finally {
      busy = null
    }
  }

  async function handleLogin() {
    if (!canLogin) return
    busy = 'login'
    feedback = null
    try {
      await syncLogin(DEFAULT_SYNC_SERVER_URL, email.trim(), password)
      password = ''
      syncStore.setStatus({ ...status, state: 'idle' })
      await refreshAll()
      setSuccess(t('sync.card.loggedInAs', { email: email.trim() }))
    } catch (error) {
      setError(error)
    } finally {
      busy = null
    }
  }

  async function handleLogout() {
    busy = 'logout'
    feedback = null
    try {
      await syncLogout()
      devices = []
      usage = null
      space = null
      conflicts = []
      syncStore.setStatus(disabledStatus)
    } catch (error) {
      setError(error)
    } finally {
      busy = null
    }
  }

  /**
   * Manual sync. On a first sync with a large pending-blob estimate (> 500 MB),
   * pops the preflight confirm BEFORE kicking off the run (DESIGN §11). Once the
   * user confirms (or the estimate is below the threshold) the run proceeds.
   *
   * W-GUARD1: before `syncNow`, the open writing editor is flushed exactly once
   * so the run captures the latest canonical save. This guards ONLY manual sync
   * requests; automatic Rust Tick cycles cannot be protected by a frontend flush.
   */
  async function handleSyncNow(skipPreflight = false) {
    if (
      !skipPreflight &&
      !status.last_sync_at &&
      status.pending_blob_bytes > PREFLIGHT_THRESHOLD_BYTES
    ) {
      pendingPreflightBytes = status.pending_blob_bytes
      return
    }
    pendingPreflightBytes = null
    busy = 'sync'
    feedback = null
    try {
      // W-GUARD1: flush the open writing editor first (canonical save). A flush
      // failure surfaces through `setError` below and never reaches `syncNow`.
      await writing.flush()
      // `syncNow` only queues the pass; wait for it so the button stays on
      // «Sincronizando…» while it runs and the result can be reported.
      await syncAndWait()
      setSuccess(t('sync.card.syncDone'))
    } catch (error) {
      setError(error)
    } finally {
      busy = null
    }
  }

  function cancelPreflight() {
    pendingPreflightBytes = null
  }

  async function confirmPreflight() {
    await handleSyncNow(true)
  }

  /** «Todo» makes every device upload and download, so it is confirmed first. */
  function handleScopeChange(next: SyncScope) {
    scope = next
    if (next === 'all') showScopeAll = true
    else void saveScope(next, 'all')
  }

  function cancelScopeAll() {
    showScopeAll = false
    scope = 'writings'
    // Another device may have chosen «Todo» while the dialog was open.
    void refreshScope()
  }

  function confirmScopeAll() {
    showScopeAll = false
    void saveScope('all', 'writings')
  }

  /** Leaves `busy` alone: the choice can change at any time, also mid-sync. */
  async function saveScope(next: SyncScope, previous: SyncScope) {
    feedback = null
    try {
      await syncSetScope(next)
      // A pass that ended before the save has put the old choice back.
      await refreshScope()
      await syncStore.refresh()
    } catch (error) {
      scope = previous
      setError(error)
      void refreshSpace()
    }
  }

  async function handleAutoSyncChange() {
    busy = 'auto'
    feedback = null
    // A step or a cleared field writes a number or null back; an empty
    // writeback falls back to the default instead of crashing on `.trim()`.
    const raw = String(autoInterval ?? '').trim()
    const interval = Number(raw || '5')
    try {
      await syncSetAuto(autoEnabled, Number.isFinite(interval) && interval >= 1 ? interval : 5)
    } catch (error) {
      setError(error)
    } finally {
      busy = null
    }
  }

  function requestRevoke(device: SyncDevice) {
    deviceToRevoke = device
  }

  async function confirmRevoke() {
    if (!deviceToRevoke) return
    revoking = true
    try {
      await syncRevokeDevice(deviceToRevoke.id)
      deviceToRevoke = null
      await refreshDevices()
    } catch (error) {
      setError(error)
    } finally {
      revoking = false
    }
  }

  async function handleAckAllConflicts() {
    try {
      await syncAckAllConflicts()
      await refreshConflicts()
      await syncStore.refresh()
    } catch (error) {
      setError(error)
    }
  }

  async function handleReverify() {
    busy = 'reverify'
    feedback = null
    try {
      await syncReverifyBlobs()
      setSuccess(t('sync.card.reverifyDone'))
    } catch (error) {
      setError(error)
    } finally {
      busy = null
    }
  }

  function requestFullResync() {
    showFullResync = true
  }

  function cancelFullResync() {
    showFullResync = false
  }

  async function confirmFullResync() {
    ownFullResyncing = true
    try {
      await trackInflight(FULL_RESYNC_KEY, syncFullResync)
      await syncStore.refresh()
      showFullResync = false
      setSuccess(t('sync.card.fullResyncDone'))
    } catch (error) {
      setError(error)
    } finally {
      ownFullResyncing = false
    }
  }

  async function confirmDeleteAccount() {
    if (!deletePassword) return
    deleting = true
    passwordDialogError = null
    try {
      await syncDeleteAccount(deletePassword)
      showDeleteAccount = false
      deletePassword = ''
      devices = []
      usage = null
      space = null
      conflicts = []
      await syncStore.refresh()
      setSuccess(t('sync.card.deleteAccountDone'))
    } catch (error) {
      passwordDialogError = describeSyncError(error)
    } finally {
      deleting = false
    }
  }

  function cancelDeleteAccount() {
    showDeleteAccount = false
    deletePassword = ''
    passwordDialogError = null
  }

  async function openFreeLibrary() {
    showFreeLibrary = true
    libraryMissing = null
    try {
      libraryMissing = await syncLibraryMissing()
    } catch {
      // Unknown: warn as if the download had not finished.
      libraryMissing = { files: 0, complete: false }
    }
  }

  async function confirmFreeLibrary() {
    if (!deletePassword) return
    deleting = true
    passwordDialogError = null
    try {
      const { freed_bytes } = await syncFreeLibrary(deletePassword)
      cancelFreeLibrary()
      setSuccess(t('sync.card.freeLibraryDone', { size: formatBytes(freed_bytes) }))
      await Promise.all([refreshUsage(), refreshSpace(), syncStore.refresh()])
    } catch (error) {
      passwordDialogError = describeSyncError(error)
      // Another device put the account on «Todo».
      if (String(error).includes('scope_not_writings')) void refreshScope()
    } finally {
      deleting = false
    }
  }

  function cancelFreeLibrary() {
    showFreeLibrary = false
    deletePassword = ''
    passwordDialogError = null
  }

  // ── Plan change request ──

  type PlanLabel = { name: string; quota: string; bytes: number }

  const FREE_PLAN_LABEL: PlanLabel = { name: 'Free', quota: '100 MB', bytes: 100 * 1024 ** 2 }

  const PLAN_LABELS: PlanLabel[] = [
    FREE_PLAN_LABEL,
    { name: 'Go', quota: '5 GB', bytes: 5 * 1024 ** 3 },
    { name: 'Pro 1', quota: '10 GB', bytes: 10 * 1024 ** 3 },
    { name: 'Pro 2', quota: '20 GB', bytes: 20 * 1024 ** 3 },
    { name: 'Max 1', quota: '50 GB', bytes: 50 * 1024 ** 3 },
    { name: 'Max 2', quota: '100 GB', bytes: 100 * 1024 ** 3 },
  ]

  function canonicalPlanLabel(plan: Pick<PlanCatalogItem, 'name' | 'quota_bytes' | 'price_cents'>) {
    if (plan.price_cents === 0 || plan.name.toLowerCase() === 'free') return FREE_PLAN_LABEL
    const match = PLAN_LABELS.find((label) => {
      const delta = Math.abs(plan.quota_bytes - label.bytes)
      return delta / label.bytes < 0.05
    })
    return (
      match ?? { name: plan.name, quota: formatBytes(plan.quota_bytes), bytes: plan.quota_bytes }
    )
  }

  /** Builds the human label for a target plan option: "Go · 5 GB" / "Pro 1 · 10 GB". */
  function planOptionLabel(plan: PlanCatalogItem): string {
    const label = canonicalPlanLabel(plan)
    return t('sync.upgrade.planOption', { name: label.name, quota: label.quota })
  }

  /** The plan picker: the canonical radio pattern (a ToolbarMenu whose checked
   *  entry is the selection), never a native select. */
  const planMenuItems = $derived<ToolbarMenuItem[]>(
    targetPlans.map((plan) => ({
      kind: 'radio' as const,
      id: plan.id,
      label: planOptionLabel(plan),
      checked: plan.id === selectedPlanId,
      onselect: () => {
        selectedPlanId = plan.id
      },
    }))
  )
  const selectedPlanLabel = $derived.by(() => {
    const plan = targetPlans.find((candidate) => candidate.id === selectedPlanId)
    return plan ? planOptionLabel(plan) : t('sync.upgrade.targetPlanPlaceholder')
  })

  async function openPlanModal() {
    showPlanModal = true
    planRequestError = null
    plansError = null
    selectedPlanId = ''
    planNote = ''
    plansLoading = true
    try {
      plans = await syncListPlans()
    } catch {
      plansError = t('sync.upgrade.loadPlansError')
    } finally {
      plansLoading = false
    }
  }

  function closePlanModal() {
    showPlanModal = false
  }

  async function submitPlanRequest() {
    if (!selectedPlanId || requestingPlan) return
    requestingPlan = true
    planRequestError = null
    const note = planNote.trim()
    try {
      await syncRequestPlanChange(selectedPlanId, note || undefined)
      pendingPlanRequest = plans.find((p) => p.id === selectedPlanId)?.name ?? selectedPlanId
      showPlanModal = false
    } catch (error) {
      // A 409 means a request is already in review: surface the message AND flip the
      // persistent banner so the button is disabled (the request already exists).
      const message = describeSyncError(error)
      const raw = typeof error === 'string' ? error : error instanceof Error ? error.message : ''
      if (raw.toLowerCase().includes('plan_request_pending') || raw.includes('409')) {
        pendingPlanRequest =
          plans.find((p) => p.id === selectedPlanId)?.name ?? pendingPlanRequest ?? selectedPlanId
        showPlanModal = false
      } else {
        planRequestError = message
      }
    } finally {
      requestingPlan = false
    }
  }
</script>

<Card>
  <section class="settings-card-section settings-card-section--vertical sync-card">
    <div class="settings-card-section__copy">
      <h2>{$currentLocale ? t('sync.card.title') : 'Sincronización en la nube'}</h2>
      <p>{t('sync.card.description')}</p>
    </div>

    {#if feedback}
      <p
        class={[
          'surface-message settings__feedback',
          {
            'surface-message--error': feedback.tone === 'error',
            'surface-message--success': feedback.tone === 'success',
          },
        ]}
        role={feedback.tone === 'error' ? 'alert' : 'status'}
      >
        {feedback.text}
      </p>
    {/if}

    {#if devProfile}
      <p class="surface-message settings__feedback" role="status">
        {$currentLocale ? t('sync.card.devProfile') : ''}
      </p>
    {/if}

    {#if !loggedIn}
      <!-- ── Session form (logged out) ── -->
      <div class="sync-card__form">
        <Input
          label={t('sync.card.emailLabel')}
          type="email"
          bind:value={email}
          placeholder={t('sync.card.emailPlaceholder')}
        />

        <Input
          label={t('sync.card.passwordLabel')}
          type={showPassword ? 'text' : 'password'}
          bind:value={password}
          placeholder={t('sync.card.passwordPlaceholder')}
        >
          {#snippet trailing()}
            <IconButton
              size="xs"
              onclick={() => (showPassword = !showPassword)}
              label={showPassword ? t('settings.hideApiKey') : t('settings.showApiKey')}
              title={showPassword ? t('settings.hideApiKey') : t('settings.showApiKey')}
            >
              <ActionIcon name={showPassword ? 'eye-off' : 'eye'} size={12} />
            </IconButton>
          {/snippet}
        </Input>
      </div>

      <div class="settings__button-row sync-card__actions">
        <Button variant="primary" onclick={handleLogin} disabled={!canLogin}>
          {busy === 'login' ? t('sync.card.loggingIn') : t('sync.card.login')}
        </Button>
        <Button variant="secondary" onclick={handleRegister} disabled={!canRegister}>
          {busy === 'register' ? t('sync.card.registering') : t('sync.card.register')}
        </Button>
      </div>
    {:else}
      <div class="sync-card__grid">
        <!-- ── Session block (logged in) ── -->
        <div class="sync-card__block">
          <h3>{t('sync.card.sessionTitle')}</h3>
          <div class="settings__button-row sync-card__actions">
            <Button variant="primary" onclick={() => handleSyncNow()} disabled={busy !== null}>
              {busy === 'sync' || status.state === 'syncing'
                ? t('sync.card.syncing')
                : t('sync.card.syncNow')}
            </Button>
            <Button variant="secondary" onclick={handleLogout} disabled={busy !== null}>
              {busy === 'logout' ? t('sync.card.loggingOut') : t('sync.card.logout')}
            </Button>
          </div>
          <p class="settings__hint">
            {status.last_sync_at
              ? t('sync.statusbar.lastSync', {
                  when: formatDateTime(status.last_sync_at),
                })
              : t('sync.card.neverSynced')}
          </p>
        </div>

        <!-- ── What the account syncs ── -->
        <div class="sync-card__block">
          <h3>{t('sync.card.scopeTitle')}</h3>
          <RadioGroup
            bind:value={() => scope, (next) => handleScopeChange(next as SyncScope)}
            label={t('sync.card.scopeTitle')}
            hideLabel
            columnMin="100%"
          >
            <RadioCard
              value="writings"
              label={t('sync.card.scopeWritings')}
              description={scopeDescription(
                t('sync.card.scopeWritingsDescription'),
                space?.writings.bytes
              )}
              wrapDescription
            />
            <RadioCard
              value="all"
              label={t('sync.card.scopeAll')}
              description={scopeDescription(t('sync.card.scopeAllDescription'), space?.all.bytes)}
              disabled={allBlocked}
              wrapDescription
            />
          </RadioGroup>
          {#if space && space.quota_bytes > 0}
            <p class="settings__hint">
              {t('sync.card.spaceFree', {
                free: formatBytes(freeSpace),
                total: formatBytes(space.quota_bytes),
              })}
            </p>
          {:else if checkingSpace && !space}
            <p class="settings__hint" role="status">{t('sync.card.spaceChecking')}</p>
          {/if}
          <p class="settings__hint">{t('sync.card.scopeHint')}</p>
        </div>

        <!-- ── The account has no room for a choice, before anything is uploaded ── -->
        {#if space && noRoom && !status.storage_full && !writingsDoNotFit}
          <div
            class="sync-card__conflict-summary sync-card__full-row"
            data-testid="sync-no-room-notice"
          >
            <div>
              <strong>{t(`sync.card.noRoom${noRoom}Title`)}</strong>
              <p class="settings__hint">
                {t(`sync.card.noRoom${noRoom}Body`, {
                  size: formatBytes(noRoom === 'All' ? space.all.bytes : space.writings.bytes),
                  free: formatBytes(freeSpace),
                })}
              </p>
            </div>
            {#if !pendingPlanRequest}
              <div class="sync-card__conflict-actions">
                <Button
                  variant="primary"
                  size="sm"
                  onclick={openPlanModal}
                  disabled={busy !== null}
                >
                  {t('sync.card.storageFullAction')}
                </Button>
              </div>
            {/if}
          </div>
        {/if}

        <!-- ── The account is running out of space: everything still syncs ── -->
        {#if spaceWarning}
          <div
            class="sync-card__conflict-summary sync-card__full-row"
            data-testid="sync-space-warning"
          >
            <div>
              <strong>{t(`sync.card.space.${spaceWarning.level}Title`)}</strong>
              <p class="settings__hint">
                {t('sync.card.space.body', {
                  used: formatBytes(spaceWarning.used),
                  total: formatBytes(spaceWarning.total),
                  percent: spaceWarning.percent,
                })}
                {#if scope === 'writings'}
                  {t('sync.card.storageFullFree')}
                {/if}
              </p>
            </div>
            <!-- The notice above, when shown, already has this button. -->
            {#if !pendingPlanRequest && !noRoom}
              <div class="sync-card__conflict-actions">
                <Button
                  variant="primary"
                  size="sm"
                  onclick={openPlanModal}
                  disabled={busy !== null}
                >
                  {t('sync.card.storageFullAction')}
                </Button>
              </div>
            {/if}
          </div>
        {/if}

        <!-- ── Account storage full: files left out of the last push (507) ── -->
        {#if status.storage_full || writingsDoNotFit}
          <div
            class="sync-card__conflict-summary sync-card__full-row"
            data-testid="sync-storage-full-notice"
          >
            <div>
              <strong>{t('sync.card.storageFullTitle')}</strong>
              <p class="settings__hint">
                {status.storage_full
                  ? t('sync.card.storageFullBody', {
                      count: status.storage_full.files,
                      size: formatBytes(status.storage_full.bytes),
                    })
                  : t('sync.card.storageFullWritings')}
                {#if scope === 'writings'}
                  {t('sync.card.storageFullFree')}
                {/if}
              </p>
            </div>
            <!-- A request already in review has its own banner next to the usage. -->
            {#if !pendingPlanRequest}
              <div class="sync-card__conflict-actions">
                <Button
                  variant="primary"
                  size="sm"
                  onclick={openPlanModal}
                  disabled={busy !== null}
                >
                  {t('sync.card.storageFullAction')}
                </Button>
              </div>
            {/if}
          </div>
        {/if}

        <!-- ── Auto-sync ── -->
        <div class="sync-card__block">
          <h3>{t('sync.card.autoSyncTitle')}</h3>
          <div class="sync-card__check">
            <Checkbox bind:checked={autoEnabled} onchange={handleAutoSyncChange}>
              {t('sync.card.autoSyncToggle')}
            </Checkbox>
          </div>
          <div class="sync-card__interval">
            <label class="sync-card__label number-field-label" for="sync-auto-interval">
              {t('sync.card.autoSyncInterval')}
            </label>
            <NumberField
              id="sync-auto-interval"
              min="1"
              bind:value={autoInterval}
              onchange={handleAutoSyncChange}
              decrementLabel={t('numberField.decrease')}
              incrementLabel={t('numberField.increase')}
            />
          </div>
        </div>

        <!-- ── Devices ── -->
        <div class="sync-card__block">
          <div class="sync-card__block-head">
            <h3>{t('sync.card.devicesTitle')}</h3>
            <Button variant="secondary" size="sm" onclick={refreshDevices}>
              {t('sync.card.refreshDevices')}
            </Button>
          </div>
          {#if devices.length === 0}
            <p class="settings__hint">{t('sync.card.devicesEmpty')}</p>
          {:else}
            <ul class="sync-card__list">
              {#each devices as device (device.id)}
                <li class="sync-card__device">
                  <div class="sync-card__device-info">
                    <span class="sync-card__device-name">
                      {device.name || device.platform}
                      {#if device.current}
                        <StatusBadge variant="info" size="xs">
                          {t('sync.card.deviceCurrent')}
                        </StatusBadge>
                      {/if}
                      {#if device.revoked}
                        <StatusBadge variant="neutral" size="xs">
                          {t('sync.card.deviceRevoked')}
                        </StatusBadge>
                      {/if}
                    </span>
                    <span class="settings__hint">
                      {t('sync.card.deviceLastSeen', { when: formatWhen(device.last_seen_at) })}
                    </span>
                  </div>
                  {#if !device.current && !device.revoked}
                    <Button variant="secondary" size="sm" onclick={() => requestRevoke(device)}>
                      {t('sync.card.deviceRevoke')}
                    </Button>
                  {/if}
                </li>
              {/each}
            </ul>
          {/if}
        </div>

        <!-- ── Storage usage ── -->
        <div class="sync-card__block">
          <div class="sync-card__block-head">
            <h3>{t('sync.card.usageTitle')}</h3>
            <Button variant="secondary" size="sm" onclick={refreshRoom}>
              {t('sync.card.refreshUsage')}
            </Button>
          </div>
          {#if usage}
            <ul class="sync-card__usage">
              {#if usage.plan_name}
                <li>{t('sync.card.usagePlan', { plan: usage.plan_name })}</li>
              {/if}
              <li>{t('sync.card.usageRows', { count: usage.rows })}</li>
              <li>
                {t('sync.card.usageBlobs', {
                  count: usage.blobs_count,
                  size: formatBytes(usage.blobs_bytes),
                })}
              </li>
              <li>
                {usage.quota_bytes > 0
                  ? t('sync.card.usageQuota', {
                      used: formatBytes(usage.blobs_bytes),
                      total: formatBytes(usage.quota_bytes),
                    })
                  : t('sync.card.usageUnlimited', { used: formatBytes(usage.blobs_bytes) })}
              </li>
            </ul>
          {/if}

          <!-- Plan change: a REQUEST (reviewed by an operator), not a checkout (§1). -->
          <div class="sync-card__plan-action">
            {#if pendingPlanRequest}
              <p class="surface-message sync-card__plan-pending" role="status">
                {t('sync.upgrade.pendingPlan', { plan: pendingPlanRequest })}
              </p>
              <Button variant="secondary" size="sm" disabled>
                {t('sync.upgrade.pending')}
              </Button>
            {:else}
              <Button
                variant="secondary"
                size="sm"
                onclick={openPlanModal}
                disabled={busy !== null}
              >
                {t('sync.upgrade.button')}
              </Button>
            {/if}
          </div>
        </div>

        <!-- ── Conflicts: compact summary, details are emitted to Logs ── -->
        <div class="sync-card__conflict-summary" aria-live="polite">
          <div>
            <strong>{t('sync.card.conflictsTitle')}</strong>
            <p class="settings__hint">
              {pendingConflictCount === 0
                ? t('sync.card.conflictsEmpty')
                : t('sync.card.conflictsSummary', {
                    count: pendingConflictCount,
                  })}
            </p>
          </div>
          <div class="sync-card__conflict-actions">
            <Button variant="secondary" size="sm" onclick={refreshConflicts}>
              {t('sync.card.refreshConflicts')}
            </Button>
            {#if pendingConflictCount > 0}
              <Button variant="secondary" size="sm" onclick={handleAckAllConflicts}>
                {t('sync.card.conflictAckAll')}
              </Button>
            {/if}
          </div>
        </div>
      </div>

      <!-- ── Oversized file: the server refuses one file as too large (S1) ── -->
      {#if status.oversized_blob}
        {const oversized = $derived(status.oversized_blob)}
        <div class="sync-card__conflict-summary" data-testid="sync-oversized-notice">
          <div>
            <strong>{t('sync.card.oversizedTitle')}</strong>
            <p class="settings__hint">
              {oversized.limit_mb === null || oversized.limit_mb === undefined
                ? t('sync.card.oversizedBodyUnknownLimit', {
                    file: oversized.file_name,
                    size: formatBytes(oversized.size_bytes),
                  })
                : t('sync.card.oversizedBody', {
                    file: oversized.file_name,
                    size: formatBytes(oversized.size_bytes),
                    limit: `${oversized.limit_mb} MB`,
                  })}
            </p>
          </div>
        </div>
      {/if}

      <!-- ── Danger zone ── -->
      <div class="sync-card__block sync-card__block--danger">
        <h3>{t('sync.card.dangerTitle')}</h3>
        <div
          class={['sync-card__danger-row', { 'sync-card__danger-row--four': scope === 'writings' }]}
        >
          <div class="settings__field--stacked">
            <Button variant="secondary" onclick={handleReverify} disabled={busy !== null}>
              {t('sync.card.reverifyBlobs')}
            </Button>
            <p class="settings__hint">{t('sync.card.reverifyBlobsHint')}</p>
          </div>
          <div class="settings__field--stacked">
            <Button variant="secondary" onclick={requestFullResync} disabled={busy !== null}>
              {t('sync.card.fullResync')}
            </Button>
            <p class="settings__hint">{t('sync.card.fullResyncHint')}</p>
          </div>
          {#if scope === 'writings'}
            <div class="settings__field--stacked">
              <Button variant="secondary" onclick={openFreeLibrary} disabled={busy !== null}>
                {t('sync.card.freeLibrary')}
              </Button>
              <p class="settings__hint">{t('sync.card.freeLibraryHint')}</p>
            </div>
          {/if}
          <div class="settings__field--stacked">
            <Button
              variant="secondary"
              onclick={() => (showDeleteAccount = true)}
              disabled={busy !== null}
            >
              {t('sync.card.deleteAccount')}
            </Button>
            <p class="settings__hint">{t('sync.card.deleteAccountHint')}</p>
          </div>
        </div>
      </div>
    {/if}
  </section>
</Card>

{#if deviceToRevoke}
  <ConfirmDialog
    title={t('sync.card.revokeDeviceTitle')}
    titleId="sync-revoke-device-title"
    message={t('sync.card.revokeDeviceMessage', {
      name: deviceToRevoke.name || deviceToRevoke.platform,
    })}
    cancelLabel={t('sync.card.revokeDeviceCancel')}
    confirmLabel={t('sync.card.revokeDeviceConfirm')}
    variant="destructive"
    confirming={revoking}
    oncancel={() => (deviceToRevoke = null)}
    onconfirm={confirmRevoke}
  />
{/if}

{#if showDeleteAccount}
  <ConfirmDialog
    title={t('sync.card.deleteAccountTitle')}
    titleId="sync-delete-account-title"
    message={t('sync.card.deleteAccountMessage')}
    cancelLabel={t('sync.card.deleteAccountCancel')}
    confirmLabel={t('sync.card.deleteAccountConfirm')}
    variant="destructive"
    confirming={deleting}
    confirmDisabled={!deletePassword}
    error={passwordDialogError}
    oncancel={cancelDeleteAccount}
    onconfirm={confirmDeleteAccount}
  >
    <Input
      label={t('sync.card.passwordLabel')}
      type="password"
      bind:value={deletePassword}
      placeholder={t('sync.card.passwordPlaceholder')}
    />
  </ConfirmDialog>
{/if}

{#if showFreeLibrary}
  <ConfirmDialog
    title={t('sync.card.freeLibraryTitle')}
    titleId="sync-free-library-title"
    message={t('sync.card.freeLibraryMessage')}
    cancelLabel={t('sync.card.deleteAccountCancel')}
    confirmLabel={t('sync.card.freeLibraryConfirm')}
    variant="destructive"
    confirming={deleting}
    confirmDisabled={!deletePassword || !libraryMissing}
    error={passwordDialogError}
    oncancel={cancelFreeLibrary}
    onconfirm={confirmFreeLibrary}
  >
    {#if libraryMissing && (libraryMissing.files > 0 || !libraryMissing.complete)}
      <p class="surface-message" role="status">
        {#if libraryMissing.files > 0}
          {t(
            libraryMissing.files === 1
              ? 'sync.card.freeLibraryMissing.one'
              : 'sync.card.freeLibraryMissing.other',
            { count: libraryMissing.files }
          )}
        {:else}
          {t('sync.card.freeLibraryIncomplete')}
        {/if}
      </p>
    {/if}
    <Input
      label={t('sync.card.passwordLabel')}
      type="password"
      bind:value={deletePassword}
      placeholder={t('sync.card.passwordPlaceholder')}
    />
  </ConfirmDialog>
{/if}

{#if showScopeAll}
  <ConfirmDialog
    title={t('sync.card.scopeAllTitle')}
    titleId="sync-scope-all-title"
    message={t('sync.card.scopeAllMessage')}
    cancelLabel={t('sync.preflight.cancel')}
    confirmLabel={t('sync.card.scopeAllConfirm')}
    oncancel={cancelScopeAll}
    onconfirm={confirmScopeAll}
  />
{/if}

{#if showFullResync}
  <ConfirmDialog
    title={t('sync.card.fullResyncTitle')}
    titleId="sync-full-resync-title"
    message={t('sync.card.fullResyncMessage')}
    cancelLabel={t('sync.card.fullResyncCancel')}
    confirmLabel={t('sync.card.fullResyncConfirm')}
    confirming={fullResyncing}
    oncancel={cancelFullResync}
    onconfirm={confirmFullResync}
  />
{/if}

{#if pendingPreflightBytes !== null}
  <ConfirmDialog
    title={t('sync.preflight.title')}
    titleId="sync-preflight-title"
    message={t('sync.preflight.message', { size: formatBytes(pendingPreflightBytes) })}
    cancelLabel={t('sync.preflight.cancel')}
    confirmLabel={t('sync.preflight.confirm')}
    oncancel={cancelPreflight}
    onconfirm={confirmPreflight}
  />
{/if}

{#if showPlanModal}
  <ConfirmDialog
    title={t('sync.upgrade.title')}
    titleId="sync-plan-change-title"
    message={t('sync.upgrade.currentPlanLabel') + ': ' + currentPlanName}
    cancelLabel={t('sync.upgrade.cancel')}
    confirmLabel={requestingPlan ? t('sync.upgrade.submitting') : t('sync.upgrade.submit')}
    confirmDisabled={!selectedPlanId || plansLoading}
    confirming={requestingPlan}
    error={planRequestError ?? plansError}
    oncancel={closePlanModal}
    onconfirm={submitPlanRequest}
  >
    <div class="sync-plan-modal">
      <div class="sync-plan-modal__field">
        <span class="sync-card__label" id="sync-plan-target-label">
          {t('sync.upgrade.targetPlanLabel')}
        </span>
        <!-- The app's themed choice menu: the operating system must never draw
             this control. -->
        <ToolbarMenu
          label={t('sync.upgrade.targetPlanLabel')}
          items={planMenuItems}
          bind:open={planMenuOpen}
        >
          {#snippet trigger(props, { open })}
            <!-- A grid cell, so the trigger takes the field's whole width. It is
                 named by the visible label and its own value: it lists itself
                 in aria-labelledby. -->
            <div class="sync-plan-modal__trigger">
              <SelectTrigger
                {...props}
                id="sync-plan-target"
                {open}
                label={selectedPlanLabel}
                aria-labelledby="sync-plan-target-label sync-plan-target"
                disabled={plansLoading || targetPlans.length === 0}
              />
            </div>
          {/snippet}
        </ToolbarMenu>
      </div>

      <Textarea
        label={t('sync.upgrade.noteLabel')}
        bind:value={planNote}
        placeholder={t('sync.upgrade.notePlaceholder')}
        rows={3}
      />

      <p class="sync-plan-modal__disclaimer">{t('sync.upgrade.disclaimer')}</p>
    </div>
  </ConfirmDialog>
{/if}

<style>
  /* Self-sufficient layout: SyncSettingsCard is a separate component, so the
     `settings-*` classes scoped to SettingsView do NOT reach it. Re-declare the
     layout/typography it relies on here, using the shared design tokens, so the
     card matches the rest of the Settings surface regardless of where it mounts.
     Form fields are the @entropia/ui components, drawn as they are anywhere. */
  .sync-card {
    display: flex;
    flex-direction: column;
    gap: var(--space-5);
  }

  .settings-card-section__copy {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
  }

  .settings-card-section__copy h2 {
    margin: 0;
    font-size: var(--font-size-base);
    font-weight: var(--font-weight-semibold);
  }

  .settings-card-section__copy p {
    margin: 0;
    font-size: var(--font-size-sm);
    color: var(--color-text-secondary);
    line-height: var(--line-height-reading);
  }

  .settings__feedback {
    margin: 0;
  }

  .settings__hint {
    margin: 0;
    font-size: var(--font-size-sm);
    color: var(--color-text-secondary);
    line-height: var(--line-height-reading);
  }

  .settings__button-row {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-2);
  }

  .settings__field--stacked {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
  }

  .sync-card__form {
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
  }

  /* The label of the interval field and of the plan choice, in Input's
     label type. */
  .sync-card__label {
    display: block;
    margin-bottom: var(--space-2);
    font-family: var(--font-ui);
    font-size: var(--font-size-xs);
    font-weight: var(--font-weight-medium);
    color: var(--color-text-secondary);
  }

  .sync-card__grid {
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
    gap: var(--space-4) var(--space-5);
    align-items: start;
  }

  /* Between two rows of the grid: half a row would leave a hole. */
  .sync-card__full-row {
    grid-column: 1 / -1;
  }

  .sync-card__block {
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
    padding-top: var(--space-3);
    border-top: 1px solid color-mix(in srgb, var(--color-hairline) 60%, transparent);
  }

  .sync-card__block h3 {
    margin: 0;
    font-size: var(--font-size-sm);
    font-weight: var(--font-weight-semibold);
  }

  .sync-card__block-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-3);
  }

  .sync-card__actions {
    margin-top: 0;
  }

  /* The control itself is the shared Checkbox, which inherits its type: this
     wrapper sets it. */
  .sync-card__check {
    font-size: var(--font-size-sm);
    color: var(--color-text-secondary);
  }

  .sync-card__interval {
    max-width: 240px;
  }

  .sync-card__list {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .sync-card__device,
  .sync-card__conflict-summary {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-3);
  }

  .sync-card__device-info {
    display: flex;
    flex-direction: column;
    gap: var(--space-0-5);
    min-width: 0;
  }

  .sync-card__device-name {
    display: inline-flex;
    align-items: center;
    gap: var(--space-2);
    font-size: var(--font-size-sm);
    color: var(--color-text-primary);
  }

  .sync-card__usage {
    display: flex;
    flex-direction: column;
    gap: var(--space-0-5);
    margin: 0;
    padding-left: var(--space-4);
    font-size: var(--font-size-sm);
    color: var(--color-text-secondary);
  }

  .sync-card__conflict-summary {
    padding: var(--space-3) 0;
    border-top: 1px solid color-mix(in srgb, var(--color-hairline) 58%, transparent);
    border-bottom: 1px solid color-mix(in srgb, var(--color-hairline) 58%, transparent);
  }

  .sync-card__conflict-summary strong,
  .sync-card__conflict-summary p {
    margin: 0;
  }

  .sync-card__conflict-actions {
    display: flex;
    gap: var(--space-2);
    flex-shrink: 0;
  }

  .sync-card__plan-action {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
    align-items: flex-start;
    margin-top: var(--space-2);
  }

  .sync-card__plan-pending {
    margin: 0;
  }

  .sync-plan-modal {
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
  }

  .sync-plan-modal__field {
    display: flex;
    flex-direction: column;
  }

  /* A grid item stretches: the plan trigger fills the field's width. */
  .sync-plan-modal__trigger {
    display: grid;
  }

  .sync-plan-modal__disclaimer {
    margin: 0;
    padding: var(--space-2) var(--space-3);
    border-radius: var(--radius-sm);
    background: color-mix(in srgb, var(--color-accent) 8%, transparent);
    color: var(--color-text-secondary);
    font-size: var(--font-size-xs);
    line-height: var(--line-height-base);
  }

  .sync-card__block--danger {
    border-top-color: color-mix(in srgb, var(--color-danger) 30%, transparent);
  }

  .sync-card__danger-row {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(240px, 1fr));
    gap: var(--space-4);
  }

  /* Four actions go two by two (or in one column), never three and one. */
  .sync-card__danger-row--four {
    grid-template-columns: repeat(auto-fit, minmax(max(240px, 34%), 1fr));
  }

  @container pane (max-width: 860px) {
    .sync-card__grid {
      grid-template-columns: 1fr;
    }

    .sync-card__conflict-summary {
      align-items: flex-start;
      flex-direction: column;
    }
  }
</style>
