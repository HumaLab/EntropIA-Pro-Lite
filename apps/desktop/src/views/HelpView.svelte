<script lang="ts">
  import { fromAction } from 'svelte/attachments'
  import ComposerControls from '../components/ComposerControls.svelte'
  import ComposerStopButton from '../components/ComposerStopButton.svelte'
  import DraftDictation from '../components/DraftDictation.svelte'
  import { onMount } from 'svelte'
  import { getNavigation, getPaneId } from '$lib/pane-context'
  import { copyLocale, locale, t } from '$lib/i18n'
  import { llmLocalModelIds, type ReasoningChoice } from '$lib/settings'
  import { renderMarkdown } from '$lib/markdown'
  import { followBottom } from '$lib/follow-bottom'
  import {
    HELP_HISTORY_MAX_TURNS,
    describeHelpStep,
    formatHistoryDate,
    helpAsk,
    helpDiagnosticsPreview,
    helpFaqList,
    helpHistoryAppend,
    helpHistoryClear,
    helpHistoryDelete,
    helpHistoryGet,
    helpHistoryList,
    helpStatus,
    helpStop,
    isLocalModelMissingError,
    isNoKeyError,
    listenHelpApproval,
    listenHelpApprovalOutcome,
    listenHelpSteps,
    newHelpConversationId,
    newHelpRequestId,
    openHelpManual,
    type HelpAnswer,
    type HelpApprovalOutcome,
    type HelpStatus,
    type HelpApprovalRequest,
    type HelpDocument,
    type HelpHistoryItem,
    type HelpHistoryMessage,
    type HelpSource,
    type HelpStep,
    type HelpTurn,
  } from '$lib/help'
  import { ActionIcon, Button, Checkbox, ConfirmDialog, Textarea, tooltip } from '@entropia/ui'
  import { captureScreenContext } from '$lib/help-screen-context'
  import { workspace } from '$lib/workspace'
  import HelpApprovalDialog from '../components/HelpApprovalDialog.svelte'

  const navigation = getNavigation()
  const paneId = getPaneId()
  const currentLocale = locale

  /**
   * Compact mode for the floating panel (T15): the panel header replaces the
   * full-page header card, and the view fills the panel body with its own
   * scrolling middle and fixed footer. Standalone use keeps the header card.
   * `maximized` (S21) centres the conversation in one column: the panel owns
   * the state (HelpBubble) and the view only renders the contract.
   */
  let {
    embedded = false,
    maximized = false,
    open = true,
  }: { embedded?: boolean; maximized?: boolean; open?: boolean } = $props()

  /** One decided MCP approval following an answer (T26): how it ended
   * and the backend's clear Spanish message naming the target. */
  type HelpOutcomeNotice = {
    approvalId: string
    status: 'approved' | 'rejected' | 'expired' | 'failed'
    message: string
  }

  type HelpMessage = {
    role: 'user' | 'assistant'
    content: string
    /** Disclosure state for the collapsed «Fuentes y pasos» metadata (S20): UI-only, never stored. */
    metaOpen?: boolean
    sources?: HelpSource[]
    /** True when the backend answered from the bundled FAQ, with no network call (S10). */
    local?: boolean
    /** Titles of the user's documents the agent read for this question (T22). */
    documents?: HelpDocument[]
    /** Every tool call the agent made, in order (T22, T26). */
    steps?: HelpStep[]
    /** True when the round cap forced the final answer (T22). */
    roundLimitReached?: boolean
    /** True when the provider rejected tool use and the answer is plain (T22). */
    toolsUnavailable?: boolean
    /** True when the local Gemma wrote it from the manual only (R22). */
    localModel?: boolean
    /** Decided MCP approvals that followed this answer (T26). */
    notices?: HelpOutcomeNotice[]
  }

  // The conversation lives in component memory only: nothing is stored (D4).
  let status = $state<'loading' | 'no-key' | 'ready'>('loading')
  let messages = $state<HelpMessage[]>([])
  let draft = $state('')
  let dictationPreview = $state('')
  let dictationField = $state<HTMLTextAreaElement>()
  let sending = $state(false)
  // The run in flight (T24): its frontend-generated id keys the live
  // `help://step` events and `helpStop`. Steps accumulate here as they
  // arrive and are replaced by the answer's final list at the end.
  let liveSteps = $state<HelpStep[]>([])
  // Bumped when the reader starts or opens a conversation: the messages
  // region re-pins to its end even if it was scrolled up before.
  let scrollPin = $state(0)
  const hasMessages = $derived(messages.length > 0)

  function followConversation(node: HTMLElement) {
    if (!hasMessages) {
      if (open) node.scrollTop = 0
      return
    }
    const follow = followBottom(node)
    $effect(() => follow.update({ pin: scrollPin }))
    return follow.destroy
  }

  let currentRequestId = $state<string | null>(null)
  let stopping = $state(false)
  let error = $state<string | null>(null)
  // Opt-in per question, off by default (S5, D3).
  let includeDiagnostics = $state(false)
  // Opt-in per question, off by default (S12); same reset-after-send pattern.
  let includeDocuments = $state(false)
  // Where questions go (R22): the local Gemma when `llm_mode = local` in Pro,
  // else the remote agent. `useRemote` sends one question to that agent
  // anyway; same reset-after-send pattern as the other opt-ins.
  let localEngine = $state(false)
  let localModelReady = $state(true)
  /** The configured local text model the help answers name (never a fixed one). */
  let localModelName = $state<string | null>(null)
  let hasOpenrouterKey = $state(false)
  let provider = $state<HelpStatus['provider']>()
  let remoteModel = $state('')
  let selectedModel = $state('')
  let reasoning = $state<ReasoningChoice>('model')
  let usage = $state<HelpAnswer['usage']>()
  let answeringProvider = $state<HelpStatus['provider']>()
  const modelId = $derived(selectedModel || remoteModel)
  let useRemote = $state(false)
  // The local engine cannot use tools, so documents need OpenRouter.
  const documentsAvailable = $derived(!localEngine || useRemote)
  // The checkbox that asks the remote agent. An own server needs no key.
  const remoteOffered = $derived(
    localEngine && (provider === 'custom' || (hasOpenrouterKey && provider !== 'local'))
  )
  const localComposerModel = $derived(localEngine && !useRemote ? localModelName : null)
  const remoteProvider = $derived(
    documentsAvailable && provider !== 'local' && modelId ? provider : null
  )
  let preview = $state<string | null>(null)
  let previewOpen = $state(false)
  let previewLoading = $state(false)
  // Starter buttons from the bundled FAQ (S10); built-in suggestions while
  // the list loads or when it fails.
  let starters = $state<string[]>([])

  const canSend = $derived(status !== 'loading' && !sending && draft.trim().length > 0)

  /** The opt-in that sends one question out of the local model. */
  function remoteServiceLabel(): string {
    return provider === 'custom' ? t('settings.modelPicker.provider.custom') : t('help.useRemote')
  }

  function useRemoteHint(): string {
    return provider === 'custom'
      ? t('help.useRemoteHintCustom', { model: modelId })
      : t('help.useRemoteHint', { model: modelId })
  }

  // Both hints say where the data goes, so they follow the provider that answers.
  function diagnosticsHint(): string {
    if (!documentsAvailable) return t('help.diagnosticsHintLocal', { model: localModelName ?? '' })
    return provider === 'custom' ? t('help.diagnosticsHintCustom') : t('help.diagnosticsHint')
  }

  function documentsHint(): string {
    if (!documentsAvailable) {
      const model = localModelName ?? ''
      return remoteOffered
        ? t('help.documentsNeedRemote', { model, service: remoteServiceLabel() })
        : t('help.documentsNeedSetup', { model })
    }
    return provider === 'custom' ? t('help.documentsHintCustom') : t('help.documentsHint')
  }

  /** The built-in suggestions, used until the faq list loads or when it fails. */
  function fallbackStarters(): string[] {
    return [t('help.suggestion1'), t('help.suggestion2'), t('help.suggestion3')]
  }

  /** One stored turn back into a panel message (S19): user turns stay
   * plain; assistant turns recover the sources, documents, steps and
   * flags stored in their meta. Notices (T26) and approval lines (T27)
   * were stored as plain assistant text and render as such. */
  function historyMessageToMessage(entry: HelpHistoryMessage): HelpMessage {
    if (entry.role === 'user') return { role: 'user', content: entry.content }
    const meta = (entry.meta ?? {}) as Record<string, unknown>
    const sources = Array.isArray(meta['sources']) ? (meta['sources'] as HelpSource[]) : []
    const documents = Array.isArray(meta['documents']) ? (meta['documents'] as HelpDocument[]) : []
    const steps = Array.isArray(meta['steps']) ? (meta['steps'] as HelpStep[]) : []
    return {
      role: 'assistant',
      content: entry.content,
      sources,
      documents,
      steps,
      local: meta['local'] === true,
      roundLimitReached: meta['roundLimitReached'] === true,
      toolsUnavailable: meta['toolsUnavailable'] === true,
      localModel: meta['localModel'] === true,
    }
  }

  // The live inline approval (T27, D12): the `help://approval` payload the
  // backend waits on. Rendered as a modal HelpApprovalDialog, never as a
  // card in the conversation; answering adds a short line instead.
  let pendingApproval = $state<HelpApprovalRequest | null>(null)
  let destroyed = false

  /** One decided inline approval (T27): the dialog closes and a short line
   * stays in the conversation («Aprobaste: …» / «Rechazaste: …»). */
  function handleApprovalDecided(decision: {
    id: string
    approved: boolean
    summary: string
  }): void {
    pendingApproval = null
    const line = decision.approved
      ? t('help.approvalApproved', { summary: decision.summary })
      : t('help.approvalRejected', { summary: decision.summary })
    messages = [...messages, { role: 'assistant', content: line }]
    // T27: the line joins the stored conversation while the run is still
    // in flight, so a reopened conversation keeps it (S19).
    if (conversationId) {
      helpHistoryAppend(conversationId, 'assistant', line).catch(() => {
        error = t('help.historyError')
      })
    }
  }

  /** The mark shown before an outcome notice, in the UI language. */
  function outcomeMark(status: HelpOutcomeNotice['status']): string {
    if (status === 'approved') return $currentLocale && t('help.approvalOutcomeApproved')
    if (status === 'rejected') return $currentLocale && t('help.approvalOutcomeRejected')
    if (status === 'expired') return $currentLocale && t('help.approvalOutcomeExpired')
    return $currentLocale && t('help.approvalOutcomeFailed')
  }

  /** Entries hidden behind the collapsed «Fuentes y pasos» disclosure (S20):
   * manual/screen-map sources plus the user's documents plus the agent steps. */
  function metaCount(message: HelpMessage): number {
    return (
      (message.sources?.length ?? 0) +
      (message.documents?.length ?? 0) +
      (message.steps?.length ?? 0)
    )
  }

  /** Flips one answer's metadata disclosure (S20). */
  function toggleMeta(index: number): void {
    messages = messages.map((message, at) =>
      at === index ? { ...message, metaOpen: !message.metaOpen } : message
    )
  }

  /** Applies one decided MCP approval (T26): the notice goes right after
   * the answer that requested it — found by the step carrying its
   * approval id — and that step flips from pending to its final state.
   * The original answer text stays (it was true when written); the notice
   * makes the final state clear. An outcome for no known answer is
   * ignored, never pinned to the wrong one. */
  function applyApprovalOutcome(outcome: HelpApprovalOutcome): void {
    const stepStatus: HelpStep['status'] =
      outcome.status === 'approved'
        ? 'ok'
        : outcome.status === 'rejected'
          ? 'denied'
          : outcome.status === 'expired'
            ? 'expired'
            : 'failed'
    let changed = false
    messages = messages.map((message) => {
      if (message.role !== 'assistant' || !message.steps) return message
      const index = message.steps.findIndex((step) => step.approvalId === outcome.approvalId)
      if (index === -1) return message
      if (message.notices?.some((notice) => notice.approvalId === outcome.approvalId)) {
        return message
      }
      const steps = message.steps.map((step, at) =>
        at === index ? { ...step, status: stepStatus } : step
      )
      changed = true
      return {
        ...message,
        steps,
        notices: [
          ...(message.notices ?? []),
          { approvalId: outcome.approvalId, status: outcome.status, message: outcome.message },
        ],
      }
    })
    if (!changed) return
  }

  // The stored conversation (S19, D17): created with the first
  // question, continued by every following one. Null until the first
  // send; «Nueva conversación» clears it back to null.
  let conversationId = $state<string | null>(null)
  let blankConversation = $state(0)
  // «Historial» (S19): collapsed by default, never persisted open —
  // every mount starts collapsed.
  let historyOpen = $state(false)
  let conversations = $state<HelpHistoryItem[]>([])
  let historyLoading = $state(false)
  let historyError = $state<string | null>(null)
  let clearingHistory = $state(false)

  /** Reloads the «Historial» list, silently: the count on the toggle
   * stays current after every answer and every deletion. */
  async function refreshHistory(): Promise<void> {
    try {
      conversations = (await helpHistoryList()) ?? []
    } catch {
      conversations = []
      historyError = t('help.historyError')
    }
  }

  /** Loads a stored conversation into the panel (S19): following
   * questions continue it. The list collapses once it is open. */
  async function openConversation(id: string): Promise<void> {
    if (sending) return
    historyLoading = true
    historyError = null
    try {
      const detail = await helpHistoryGet(id)
      usage = undefined
      conversationId = detail.id
      messages = (detail.messages ?? []).map(historyMessageToMessage)
      scrollPin += 1
      error = null
      historyOpen = false
    } catch {
      historyError = t('help.historyError')
    } finally {
      historyLoading = false
    }
  }

  /** Starts an empty conversation (S19): the next question creates it. */
  function startNewConversation(): void {
    if (sending) return
    messages = []
    usage = undefined
    blankConversation++
    conversationId = null
    error = null
  }

  /** Soft-deletes one stored conversation (S19); deleting the open one
   * clears the panel. */
  async function deleteConversation(id: string): Promise<void> {
    if (sending) return
    try {
      await helpHistoryDelete(id)
      if (id === conversationId) {
        messages = []
        usage = undefined
        conversationId = null
      }
      await refreshHistory()
    } catch {
      historyError = t('help.historyError')
    }
  }

  /** Soft-deletes every stored conversation (S19), after confirmation. */
  async function confirmClearHistory(): Promise<void> {
    clearingHistory = false
    try {
      await helpHistoryClear()
      messages = []
      usage = undefined
      conversationId = null
      error = null
      await refreshHistory()
    } catch {
      historyError = t('help.historyError')
    }
  }

  onMount(() => {
    let unlisten: (() => void) | null = null
    let unlistenSteps: (() => void) | null = null
    let unlistenOutcomes: (() => void) | null = null
    void listenHelpApproval((request) => {
      pendingApproval = request
    }).then((stop) => {
      if (destroyed) stop()
      else unlisten = stop
    })
    // Live agent steps (T24, T26): only the run in flight renders them;
    // a late step from a settled run is ignored. A pending step already
    // carries its human target and approval id.
    void listenHelpSteps((step) => {
      if (currentRequestId && step.requestId === currentRequestId) {
        liveSteps = [
          ...liveSteps,
          {
            tool: step.tool,
            args: step.args,
            status: step.status,
            ...(step.target === undefined ? {} : { target: step.target }),
            ...(step.approvalId === undefined ? {} : { approvalId: step.approvalId }),
          },
        ]
      }
    }).then((stopSteps) => {
      if (destroyed) stopSteps()
      else unlistenSteps = stopSteps
    })
    // Decided MCP approvals (T26): the backend follows them after the
    // answer and reports each outcome once.
    void listenHelpApprovalOutcome((outcome) => {
      applyApprovalOutcome(outcome)
    }).then((stopOutcomes) => {
      if (destroyed) stopOutcomes()
      else unlistenOutcomes = stopOutcomes
    })
    void helpStatus().then(
      (result) => {
        hasOpenrouterKey = result.hasOpenrouterKey
        provider = result.provider
        remoteModel = result.model ?? ''
        localEngine = result.localEngine === true
        localModelReady = result.localModelReady !== false
        // The local Gemma needs no key (R22): only the OpenRouter agent does.
        status =
          result.hasOpenrouterKey || localEngine || provider === 'custom' ? 'ready' : 'no-key'
      },
      () => {
        // A failed check is not a missing key: let the user ask, and let
        // help_ask report the real cause (it switches to the no-key page on
        // help_no_openrouter_key).
        status = 'ready'
      }
    )
    // The name the local sentences show (R22): the configured generation
    // model, never a fixed one. Until it loads those sentences stay hidden.
    void llmLocalModelIds().then(
      (ids) => {
        if (ids) localModelName = ids.generation
      },
      () => {}
    )
    // Starter buttons need no key: the bundled FAQ answers locally (S10).
    starters = fallbackStarters()
    void refreshHistory()
    void helpFaqList($currentLocale).then(
      (items) => {
        const firstSteps = items.filter((item) => item.firstSteps).map((item) => item.question)
        if (firstSteps.length > 0) starters = firstSteps
      },
      () => {
        starters = fallbackStarters()
      }
    )
    return () => {
      destroyed = true
      unlisten?.()
      unlistenSteps?.()
      unlistenOutcomes?.()
    }
  })

  /**
   * Sends the composer's draft, or `direct` when a starter button asks its
   * question at once (S18): then the draft the user was typing is left alone.
   */
  async function send(direct?: string): Promise<void> {
    const fromDraft = direct === undefined
    const question = (direct ?? draft).trim()
    // The input stays usable with no key (S6, S10): local answers still
    // work, and help_ask reports the key rejection for the rest.
    if (!question || sending || status === 'loading') return
    usage = undefined
    answeringProvider = remoteProvider
    sending = true
    error = null
    // S19: the conversation is created with the first question; every
    // following question continues it.
    if (conversationId === null) conversationId = newHelpConversationId()
    // One id per question (T24): the live steps and `helpStop` belong to it.
    const requestId = newHelpRequestId()
    currentRequestId = requestId
    liveSteps = []
    stopping = false
    let diagnostics: string | null = null
    if (includeDiagnostics) {
      // Read once, then back off: every send starts unsubscribed again (S5).
      includeDiagnostics = false
      try {
        diagnostics = preview ?? (await helpDiagnosticsPreview())
        preview = diagnostics
      } catch {
        error = t('help.diagnosticsError')
        sending = false
        return
      }
    }
    // An answer built from the user's documents (S12) never travels again as
    // history: its consent covered that one question only.
    const history: HelpTurn[] = messages
      .filter((message) => !(message.documents && message.documents.length > 0))
      .slice(-HELP_HISTORY_MAX_TURNS)
      .map((message) => ({ role: message.role, content: message.content }))
    messages = [...messages, { role: 'user', content: question }]
    scrollPin += 1
    if (fromDraft) draft = ''
    // Same pattern as diagnostics (S5): every send starts unsubscribed again.
    const withDocuments = includeDocuments && documentsAvailable
    includeDocuments = false
    const composer =
      remoteProvider && (selectedModel || reasoning !== 'model')
        ? { provider: remoteProvider, modelId, reasoning }
        : undefined
    const remote = localEngine && useRemote
    useRemote = false
    const screenContext = captureScreenContext(workspace.activeNavigation.current)
    try {
      const answer = await helpAsk(question, history, diagnostics, {
        ...(withDocuments ? { documents: true as const } : {}),
        ...(remote ? { remote: true as const } : {}),
        ...(composer ? { composer } : {}),
        requestId,
        conversationId,
        locale: $currentLocale,
        screenContext,
      })
      if (answer.conversationId) conversationId = answer.conversationId
      usage = answer.usage
      messages = [
        ...messages,
        {
          role: 'assistant',
          content: answer.answer,
          sources: answer.sources,
          local: answer.local,
          documents: answer.documents ?? [],
          steps: answer.steps ?? [],
          roundLimitReached: answer.roundLimitReached ?? false,
          toolsUnavailable: answer.toolsUnavailable ?? false,
          localModel: answer.localModel ?? false,
        },
      ]
      void refreshHistory()
    } catch (sendError) {
      if (isNoKeyError(sendError)) {
        // No local answer and no key: show the key message (S6) instead of
        // a generic error. The input stays for a local question.
        error = t('help.noKeyBody')
        if (fromDraft) draft = question
        return
      }
      if (isLocalModelMissingError(sendError)) {
        localModelReady = false
        error = t('help.engineLocalMissing', { model: localModelName ?? '' })
        if (fromDraft) draft = question
        return
      }
      error = t('help.sendError')
      if (fromDraft) draft = question
    } finally {
      sending = false
      stopping = false
      // The answer's final steps replace the live list (same content).
      currentRequestId = null
      liveSteps = []
      // The run settled while an inline approval was still open («Detener»
      // or the request timing out): the dialog disappears with the run, and
      // the answer above («Detenido.» or the denial) says what happened.
      pendingApproval = null
    }
  }

  /** «Detener» (T24): ends the run in flight; its answer keeps the steps
   * done so far. The button stays put until the run settles. */
  async function stop(): Promise<void> {
    const requestId = currentRequestId
    if (!requestId || !sending || stopping) return
    stopping = true
    try {
      await helpStop(requestId)
    } catch {
      stopping = false
      error = t('help.sendError')
    }
  }

  async function togglePreview(): Promise<void> {
    previewOpen = !previewOpen
    if (previewOpen && preview === null && !previewLoading) {
      previewLoading = true
      try {
        preview = await helpDiagnosticsPreview()
      } catch {
        previewOpen = false
        error = t('help.diagnosticsError')
      } finally {
        previewLoading = false
      }
    }
  }

  function handleComposerKeydown(event: KeyboardEvent) {
    // keyCode 229 cubre WKWebView, donde isComposing puede no reportarse durante IME.
    if (event.key === 'Enter' && !event.shiftKey && !event.isComposing && event.keyCode !== 229) {
      event.preventDefault()
      void send()
    }
  }
</script>

<div
  class={[
    'help-view page-shell',
    { 'help-view--embedded': embedded, 'help-view--maximized': maximized },
  ]}
>
  <!-- The exchange (S21): one snippet rendered straight into the messages
    region when floating, or inside the centred maximized column, so the
    markup is never duplicated. -->
  {#snippet conversation()}
    {#if messages.length === 0 && !sending}
      <div class="help-view__empty">
        <p class="help-view__empty-text">{$currentLocale && t('help.emptyState')}</p>
        <div class="help-view__suggestions">
          <p class="help-view__suggestions-label">
            {$currentLocale && t('help.suggestionsLabel')}
          </p>
          <div class="help-view__suggestions-list">
            {#each starters as starter (starter)}
              <Button variant="secondary" size="sm" wrap onclick={() => void send(starter)}>
                {starter}
              </Button>
            {/each}
          </div>
        </div>
      </div>
    {/if}

    {#each messages as message, index (index)}
      {#if message.role === 'user'}
        <p class="help-view__bubble help-view__bubble--user">{message.content}</p>
      {:else}
        <article class="help-view__bubble help-view__bubble--assistant">
          <div class="help-view__markdown">
            <!-- markdown: renderMarkdown escapes all HTML before emitting tags -->
            <!-- eslint-disable-next-line svelte/no-at-html-tags -->
            {@html renderMarkdown(message.content)}
          </div>
          {#if message.local}
            <p class="help-view__local">{$currentLocale && t('help.localAnswer')}</p>
          {/if}
          {#if message.localModel && localModelName}
            <p class="help-view__local">
              {$currentLocale && t('help.localModelAnswer', { model: localModelName ?? '' })}
            </p>
          {/if}
          {#if metaCount(message) > 0}
            {const metaId = $derived(`help-meta-${paneId}-${index}`)}
            <div class="help-view__meta">
              <button
                type="button"
                class="help-view__meta-toggle"
                aria-expanded={message.metaOpen === true}
                onclick={() => toggleMeta(index)}
              >
                <span class="help-view__meta-marker" aria-hidden="true"></span>
                {$currentLocale && t('help.metaToggle', { count: metaCount(message) })}
              </button>
              {#if message.metaOpen}
                <div
                  class="help-view__meta-details"
                  id={metaId}
                  role="group"
                  aria-label={$currentLocale && t('help.metaDetails')}
                >
                  {#if message.sources && message.sources.length > 0}
                    <ul
                      class="help-view__sources"
                      aria-label={$currentLocale && t('help.sourcesLabel')}
                    >
                      {#each message.sources as source (source.chapter + source.title)}
                        <li>
                          {$currentLocale &&
                            (source.kind === 'screenMap'
                              ? t('help.sourceScreenMap')
                              : t('help.sourceManual'))}: {source.chapter} › {source.title}
                        </li>
                      {/each}
                    </ul>
                  {/if}
                  {#if message.documents && message.documents.length > 0}
                    <p class="help-view__doc-titles">
                      {$currentLocale && t('help.documentsLabel')}: {message.documents
                        .map((document) => document.title)
                        .join('; ')}
                    </p>
                  {/if}
                  {#if message.steps && message.steps.length > 0}
                    <p class="help-view__steps">
                      {$currentLocale && t('help.stepsUsed')}: {message.steps
                        .map((step) => describeHelpStep(step, copyLocale($currentLocale)))
                        .join(', ')}
                    </p>
                  {/if}
                </div>
              {/if}
            </div>
          {/if}
          {#if message.notices && message.notices.length > 0}
            <ul class="help-view__notices" aria-live="polite">
              {#each message.notices as notice (notice.approvalId)}
                <li class="help-view__notice help-view__notice--{notice.status}">
                  <span class="help-view__notice-mark">{outcomeMark(notice.status)}</span>
                  <span>{notice.message}</span>
                </li>
              {/each}
            </ul>
          {/if}
          {#if message.roundLimitReached}
            <p class="help-view__note">{$currentLocale && t('help.roundLimitReached')}</p>
          {/if}
          {#if message.toolsUnavailable}
            <p class="help-view__note">{$currentLocale && t('help.toolsUnavailable')}</p>
          {/if}
        </article>
      {/if}
    {/each}

    {#if sending}
      <p class="help-view__state" role="status">{$currentLocale && t('help.thinking')}</p>
      {#if liveSteps.length > 0}
        <ul class="help-view__live-steps" aria-label={$currentLocale && t('help.stepsUsed')}>
          {#each liveSteps as liveStep, index (index)}
            <li>{describeHelpStep(liveStep, copyLocale($currentLocale))}</li>
          {/each}
        </ul>
      {/if}
    {/if}

    {#if previewOpen}
      {#if previewLoading}
        <p class="help-view__state" role="status">
          {$currentLocale && t('help.diagnosticsLoading')}
        </p>
      {:else if preview !== null}
        <pre class="help-view__preview">{preview}</pre>
      {/if}
    {/if}
  {/snippet}
  {#if !embedded}
    <section class="page-header help-view__header" aria-labelledby="help-title-{paneId}">
      <div class="page-header__content">
        <h1 id="help-title-{paneId}">{$currentLocale && t('help.title')}</h1>
        <p>{$currentLocale && t('help.subtitle')}</p>
      </div>
    </section>
  {/if}

  {#if status === 'loading'}
    <p class="help-view__state" role="status">{$currentLocale && t('help.statusLoading')}</p>
  {:else}
    {#if status === 'no-key'}
      <section class="help-view__no-key" aria-label={$currentLocale && t('help.noKeyTitle')}>
        <p class="help-view__no-key-title">{$currentLocale && t('help.noKeyTitle')}</p>
        <p class="help-view__no-key-body">{$currentLocale && t('help.noKeyBody')}</p>
        <div class="help-view__no-key-actions">
          <Button
            variant="primary"
            onclick={() => navigation.openRootSection({ name: 'settings' })}
          >
            {$currentLocale && t('help.openSettings')}
          </Button>
          <Button variant="secondary" onclick={() => void openHelpManual()}>
            <ActionIcon name="external-link" size={16} />
            {$currentLocale && t('help.openManual')}
          </Button>
        </div>
      </section>
    {/if}
    <!-- Stored conversations (S19, D17): collapsed by default, never
      persisted open; opening one loads it into the panel and the next
      questions continue it. -->
    <div class="help-view__history">
      <div class="help-view__history-row">
        <Button
          variant="secondary"
          size="sm"
          aria-expanded={historyOpen}
          onclick={() => (historyOpen = !historyOpen)}
        >
          <ActionIcon name="history" size={14} />
          {$currentLocale && t('help.historyCount', { count: conversations.length })}
        </Button>
        <Button variant="secondary" size="sm" onclick={() => startNewConversation()}>
          {$currentLocale && t('help.newConversation')}
        </Button>
      </div>
      {#if historyOpen}
        {#if historyLoading}
          <p class="help-view__state" role="status">
            {$currentLocale && t('help.historyLoading')}
          </p>
        {:else if historyError}
          <p class="help-view__error" role="alert">{historyError}</p>
        {:else if conversations.length === 0}
          <p class="help-view__state">{$currentLocale && t('help.historyEmpty')}</p>
        {:else}
          <ul class="help-view__history-list">
            {#each conversations as conv (conv.id)}
              <li class="help-view__history-item">
                <button
                  type="button"
                  class={[
                    'help-view__history-open',
                    { 'help-view__history-open--current': conv.id === conversationId },
                  ]}
                  aria-current={conv.id === conversationId ? 'true' : undefined}
                  onclick={() => void openConversation(conv.id)}
                >
                  <span class="help-view__history-title">{conv.title}</span>
                  <span class="help-view__history-date">
                    {formatHistoryDate(
                      conv.updatedAt,
                      $currentLocale,
                      $currentLocale && t('help.historyNow')
                    )}
                  </span>
                </button>
                <Button
                  variant="secondary"
                  iconOnly
                  size="sm"
                  aria-label={$currentLocale && t('help.deleteConversation')}
                  title={$currentLocale && t('help.deleteConversation')}
                  onclick={() => void deleteConversation(conv.id)}
                >
                  <ActionIcon name="delete" size={20} />
                </Button>
              </li>
            {/each}
          </ul>
          <Button variant="secondary" size="sm" onclick={() => (clearingHistory = true)}>
            {$currentLocale && t('help.clearHistory')}
          </Button>
        {/if}
      {/if}
    </div>
    <div
      class="help-view__messages"
      {@attach followConversation}
      role="log"
      aria-live="polite"
      aria-label={$currentLocale && t('help.title')}
    >
      {#if maximized}
        <!-- Maximized (S21): the whole exchange in one centred 70% column. -->
        <div class="help-view__column">
          {@render conversation()}
        </div>
      {:else}
        {@render conversation()}
      {/if}
    </div>

    {#if error}
      <p class="help-view__error" role="alert">{error}</p>
    {/if}

    <form
      class="help-view__composer"
      onsubmit={(event) => {
        event.preventDefault()
        void send()
      }}
    >
      <div class={['help-view__optins', { 'help-view__optins--compact': embedded && !maximized }]}>
        {#if remoteOffered}
          <div
            class="help-view__optin"
            {@attach fromAction(tooltip, () => $currentLocale && useRemoteHint())}
          >
            <Checkbox
              bind:checked={useRemote}
              disabled={sending}
              label={$currentLocale && remoteServiceLabel()}
            >
              {$currentLocale && remoteServiceLabel()}
            </Checkbox>
          </div>
        {/if}
        <div class="help-view__optin">
          <Checkbox
            bind:checked={includeDiagnostics}
            disabled={sending}
            label={$currentLocale && t('help.includeDiagnostics')}
          >
            {$currentLocale && t('help.includeDiagnostics')}
          </Checkbox>
          <button
            type="button"
            class="help-view__info"
            aria-label={$currentLocale && t('help.diagnosticsInfo')}
            aria-describedby="help-diagnostics-hint-{paneId}"
            {@attach fromAction(tooltip, () => $currentLocale && diagnosticsHint())}
          >
            <ActionIcon name="info" size={12} />
          </button>
          <span id="help-diagnostics-hint-{paneId}" class="help-view__visually-hidden">
            {$currentLocale && diagnosticsHint()}
          </span>
        </div>
        <div class="help-view__optin">
          <Checkbox
            bind:checked={includeDocuments}
            disabled={sending || !documentsAvailable}
            label={$currentLocale && t('help.includeDocuments')}
          >
            {$currentLocale && t('help.includeDocuments')}
          </Checkbox>
          <button
            type="button"
            class="help-view__info"
            aria-label={$currentLocale && t('help.documentsInfo')}
            aria-describedby="help-documents-hint-{paneId}"
            {@attach fromAction(tooltip, () => $currentLocale && documentsHint())}
          >
            <ActionIcon name="info" size={12} />
          </button>
          <span id="help-documents-hint-{paneId}" class="help-view__visually-hidden">
            {$currentLocale && documentsHint()}
          </span>
        </div>
        <button
          type="button"
          class="help-view__preview-toggle"
          onclick={() => void togglePreview()}
        >
          {$currentLocale && (previewOpen ? t('help.previewHide') : t('help.previewToggle'))}
        </button>
      </div>
      <div class="chat-composer">
        <Textarea
          rows={1}
          autosize
          maxRows={6}
          bind:element={dictationField}
          value={draft}
          oninput={(event) => (draft = event.currentTarget.value)}
          placeholder={dictationPreview ? undefined : $currentLocale && t('help.placeholder')}
          aria-label={$currentLocale && t('help.placeholder')}
          onkeydown={handleComposerKeydown}
          disabled={sending}
        />
        <div class="chat-composer__actions">
          <ComposerControls
            provider={localComposerModel ? 'local' : (remoteProvider ?? null)}
            modelId={localComposerModel || modelId}
            {reasoning}
            {usage}
            usageProvider={sending || usage ? answeringProvider : null}
            {draft}
            disabled={sending}
            onmodel={(id) => {
              selectedModel = id
              reasoning = 'model'
              usage = undefined
            }}
            onreasoning={(choice) => {
              reasoning = choice
              usage = undefined
            }}
          />
          {#if sending}
            <ComposerStopButton
              label={$currentLocale && t('help.stop')}
              {stopping}
              onstop={() => void stop()}
            />
          {:else}
            {#key conversationId ?? blankConversation}
              <DraftDictation
                bind:preview={dictationPreview}
                field={dictationField}
                value={draft}
                onchange={(value) => (draft = value)}
              />
            {/key}
            <Button
              variant="primary"
              iconOnly
              type="submit"
              aria-label={$currentLocale && t('help.send')}
              title={$currentLocale && t('help.send')}
              disabled={!canSend}
            >
              <ActionIcon name="arrow-up" size={20} />
            </Button>
          {/if}
        </div>
      </div>
      {#if localEngine && !useRemote && localModelName}
        <p class="help-view__note">
          {$currentLocale &&
            (localModelReady
              ? t('help.engineLocal', { model: localModelName ?? '' })
              : t('help.engineLocalMissing', { model: localModelName ?? '' }))}
        </p>
      {/if}
    </form>

    <!-- Inline LOCAL_WRITE approval (T27, D12): a modal dialog like the MCP
      one, portalled out of the panel so it shows even maximized. Answering
      adds a short line to the conversation above. -->
    <HelpApprovalDialog request={pendingApproval} onanswered={handleApprovalDecided} />

    <!-- «Borrar historial» (S19): soft-deletes every stored conversation,
      after confirmation. -->
    {#if clearingHistory}
      <ConfirmDialog
        title={$currentLocale && t('help.clearHistoryTitle')}
        message={$currentLocale && t('help.clearHistoryMessage')}
        cancelLabel={$currentLocale && t('help.cancel')}
        confirmLabel={$currentLocale && t('help.confirmDelete')}
        variant="destructive"
        oncancel={() => (clearingHistory = false)}
        onconfirm={() => void confirmClearHistory()}
      />
    {/if}
  {/if}
</div>

<style>
  .help-view {
    display: flex;
    flex-direction: column;
    height: 100%;
    min-height: 0;
  }

  /* Compact mode inside the floating panel (T15): the panel header replaces
     the full-page header card, so the view only needs a tighter gap here. */
  .help-view--embedded {
    gap: var(--space-2);
    padding-block-end: 0;
  }

  /* Conversation column when maximized (S21): the whole exchange — the
     empty state, bubbles, live steps, preview — lives in one centred
     column, 70% of the panel (15% margin each side), never narrower than
     the floating panel's content. Inside it the zig-zag: the user bubble
     docks at the column's right edge, the assistant at the left, each
     capped at 85% of the column so the alternation reads clearly. This
     replaces the T31 per-bubble ch cap. */
  .help-view--maximized .help-view__column {
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
    width: 70%;
    min-width: min(25rem, 100%);
    margin-inline: auto;
  }

  .help-view--maximized .help-view__column .help-view__bubble {
    max-width: 85%;
  }

  .help-view--maximized .help-view__column .help-view__bubble--user {
    align-self: flex-end;
  }

  .help-view--maximized .help-view__column .help-view__bubble--assistant {
    align-self: flex-start;
  }

  /* The composer follows the same column when maximized (one rule): the
     send row sits under the conversation instead of spanning the window. */
  .help-view--maximized .help-view__composer {
    width: 70%;
    min-width: min(25rem, 100%);
    margin-inline: auto;
  }

  .help-view__header {
    flex-shrink: 0;
  }

  .help-view__state {
    color: var(--color-text-secondary);
    font-size: var(--font-size-sm);
  }

  .help-view__no-key {
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
    max-width: 36rem;
  }

  .help-view__no-key-title {
    margin: 0;
    color: var(--color-text-primary);
    font-size: var(--font-size-md);
    font-weight: var(--font-weight-semibold);
  }

  .help-view__no-key-body {
    margin: 0;
    color: var(--color-text-secondary);
    font-size: var(--font-size-sm);
  }

  .help-view__no-key-actions {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-2);
  }

  .help-view__messages {
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    /* The bottom padding keeps the last bubble clear of the composer's top
       border once the region is scrolled to its end. */
    padding: var(--space-2) var(--space-1) var(--space-4);
    scroll-padding-block-end: var(--space-4);
  }

  /* The empty state (S20): one quiet card holding the invitation and the
     starters, instead of a loose paragraph above a wall of pills. */
  .help-view__empty {
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
    padding: var(--space-4);
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-dialog);
    background: var(--surface-panel);
  }

  .help-view__empty-text {
    margin: 0;
    color: var(--color-text-primary);
    font-size: var(--font-size-sm);
    font-weight: var(--font-weight-medium);
    line-height: var(--line-height-base);
  }

  .help-view__suggestions {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
  }

  .help-view__suggestions-label {
    margin: 0;
    color: var(--color-text-secondary);
    font-size: var(--font-size-xs);
  }

  /* Starters as a tidy list (S20): one column of full-width rows instead
     of wrapping pills. */
  .help-view__suggestions-list {
    display: flex;
    flex-direction: column;
    align-items: stretch;
    gap: var(--space-1);
  }

  /* Fit up to four questions in the available conversation width. */
  .help-view--maximized .help-view__suggestions-list {
    display: grid;
    grid-template-columns: repeat(
      auto-fit,
      minmax(min(100%, max(14rem, (100% - 3 * var(--space-1)) / 4)), 1fr)
    );
  }

  .help-view__bubble {
    max-width: 75%;
    min-width: 0;
    box-sizing: border-box;
    margin: 0;
    padding: var(--space-3) var(--space-4);
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-dialog);
    overflow-wrap: anywhere;
  }

  .help-view__bubble--user {
    align-self: flex-end;
    background: color-mix(in srgb, var(--color-accent) 14%, var(--color-surface-glass));
    border-color: color-mix(in srgb, var(--color-accent) 24%, var(--border-subtle));
    color: var(--color-text-primary);
    font-size: var(--font-size-sm);
    line-height: var(--line-height-base);
    white-space: pre-wrap;
  }

  /* The accent bar (S20) tells the assistant bubble apart from the user's
     tinted one at a glance, in both themes, without relying on tint alone. */
  .help-view__bubble--assistant {
    align-self: flex-start;
    background: var(--surface-panel);
    border-inline-start: 2px solid color-mix(in srgb, var(--color-accent) 45%, transparent);
    color: var(--color-text-primary);
    font-size: var(--font-size-sm);
    line-height: var(--line-height-base);
  }

  .help-view__markdown {
    white-space: normal;
    line-height: var(--line-height-base);
  }

  .help-view__markdown :global(p) {
    margin: 0;
  }

  .help-view__markdown :global(p + p),
  .help-view__markdown :global(p + ul),
  .help-view__markdown :global(p + ol),
  .help-view__markdown :global(ul + p),
  .help-view__markdown :global(ol + p) {
    margin-top: var(--space-2);
  }

  .help-view__markdown :global(ul),
  .help-view__markdown :global(ol) {
    margin: 0;
    padding-left: var(--space-4);
  }

  .help-view__markdown :global(li) {
    margin-block: var(--space-1);
  }

  .help-view__markdown :global(strong) {
    font-weight: var(--font-weight-semibold);
  }

  .help-view__markdown :global(em) {
    font-style: italic;
  }

  .help-view__markdown :global(code) {
    padding: 0.1em 0.35em;
    border-radius: var(--radius-sm);
    background: var(--surface-toolbar);
    font-family: var(--font-mono);
    font-size: var(--font-size-code-inline);
  }

  .help-view__markdown :global(a) {
    color: var(--color-accent);
    text-decoration: underline;
    text-underline-offset: 0.15em;
  }

  .help-view__sources {
    margin: 0;
    padding: 0;
    list-style: none;
    color: var(--color-text-secondary);
    font-size: var(--font-size-xs);
  }

  .help-view__local {
    margin: var(--space-2) 0 0;
    color: var(--color-text-secondary);
    font-size: var(--font-size-xs);
    font-style: italic;
  }

  .help-view__doc-titles {
    margin: 0;
    color: var(--color-text-secondary);
    font-size: var(--font-size-xs);
  }

  .help-view__steps {
    margin: 0;
    color: var(--color-text-secondary);
    font-size: var(--font-size-xs);
  }

  /* Collapsed answer metadata (S20): one quiet line carrying the count; the
     sources, documents and steps only render on demand inside the group. */
  .help-view__meta {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
    margin-top: var(--space-2);
  }

  .help-view__meta-toggle {
    display: inline-flex;
    align-items: center;
    gap: var(--space-1);
    min-height: 24px;
    padding: 0;
    border: none;
    background: none;
    color: var(--color-text-secondary);
    font: inherit;
    font-size: var(--font-size-xs);
    cursor: pointer;
  }

  .help-view__meta-toggle:hover {
    color: var(--color-text-primary);
    text-decoration: underline;
    text-underline-offset: 0.15em;
  }

  .help-view__meta-toggle:focus-visible {
    outline: none;
    border-radius: var(--radius-control);
    box-shadow: var(--focus-ring);
  }

  /* A text marker, not an icon: the disclosure state also lives on
     aria-expanded, so no motion (and no reduced-motion query) is needed. */
  .help-view__meta-marker::before {
    content: '▸';
  }

  .help-view__meta-toggle[aria-expanded='true'] .help-view__meta-marker::before {
    content: '▾';
  }

  .help-view__meta-details {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
  }

  .help-view__live-steps {
    margin: 0;
    padding-left: var(--space-4);
    color: var(--color-text-secondary);
    font-size: var(--font-size-xs);
  }

  .help-view__live-steps li {
    margin-block: var(--space-1);
  }

  .help-view__note {
    margin: var(--space-2) 0 0;
    color: var(--color-text-secondary);
    font-size: var(--font-size-xs);
    font-style: italic;
  }

  /* Decided MCP approvals (T26): one short assistant-side notice right
     after the answer that requested it, with a success/rejected/failed
     mark. The original answer text stays above. */
  .help-view__notices {
    margin: var(--space-2) 0 0;
    padding: 0;
    list-style: none;
  }

  .help-view__notices li + li {
    margin-top: var(--space-1);
  }

  .help-view__notice {
    color: var(--color-text-secondary);
    font-size: var(--font-size-xs);
  }

  .help-view__notice-mark {
    font-weight: var(--font-weight-semibold);
  }

  .help-view__notice--approved .help-view__notice-mark {
    color: var(--color-success);
  }

  .help-view__notice--rejected .help-view__notice-mark,
  .help-view__notice--failed .help-view__notice-mark {
    color: var(--color-danger);
  }

  .help-view__sources li + li {
    margin-top: var(--space-1);
  }

  .help-view__error {
    margin: 0;
    color: var(--color-danger);
    font-size: var(--font-size-sm);
  }

  .help-view__composer {
    display: flex;
    flex-shrink: 0;
    flex-direction: column;
    gap: var(--space-2);
    padding-top: var(--space-2);
    border-top: 1px solid var(--border-subtle);
  }

  /* Standalone and maximized views can wrap whole options. */
  .help-view__optins {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-1) var(--space-3);
  }

  .help-view__optin {
    display: flex;
    flex-shrink: 0;
    align-items: baseline;
    gap: var(--space-1);
    white-space: nowrap;
  }

  /* The engine note closes the composer, under the question box; the
     composer gap already spaces it. */
  .help-view__composer .help-view__note {
    margin: 0;
  }

  /* The small superscript hint (T28): the hint paragraph is gone and the
     sentence lives on this button's tooltip, its accessible name and the
     description below. Inline, so it never forces the row to wrap. A button
     (no action on press) so keyboard focus reaches it and shows the
     tooltip; the label beside it keeps the checkbox meaning.
     ENT-005: the glyph touches the label's last letter. The 24px target
     starts at the glyph and is pulled back over the checkbox's inline-end
     padding (--space-3) and the row gap (--space-1); the rest of the target
     extends after the glyph. */
  .help-view__info {
    display: inline-flex;
    align-items: center;
    justify-content: flex-start;
    flex-shrink: 0;
    margin-inline-start: calc(-1 * (var(--space-3) + var(--space-1)));
    min-width: 24px;
    min-height: 24px;
    padding: 0;
    border: none;
    background: none;
    font: inherit;
    vertical-align: super;
    color: var(--color-text-muted);
    cursor: help;
  }

  .help-view__info:focus-visible {
    outline: none;
    box-shadow: var(--focus-ring);
  }

  .help-view__visually-hidden {
    position: absolute;
    width: 1px;
    height: 1px;
    padding: 0;
    margin: -1px;
    overflow: hidden;
    clip: rect(0, 0, 0, 0);
    white-space: nowrap;
    border: 0;
  }

  .help-view__preview-toggle {
    padding: 0;
    border: none;
    background: none;
    color: var(--color-accent);
    font: inherit;
    font-size: var(--font-size-sm);
    text-decoration: underline;
    text-underline-offset: 0.15em;
    cursor: pointer;
  }

  /* Scale the four controls with the floating panel's usable width, not
     the viewport. Keep both 24px hint targets beside their labels. */
  .help-view__optins--compact {
    container-type: inline-size;
    flex-wrap: nowrap;
    white-space: nowrap;
    gap: 1%;
  }

  .help-view__optins--compact .help-view__optin {
    gap: 0;
  }

  .help-view__optins--compact :global(.checkbox),
  .help-view__optins--compact .help-view__preview-toggle {
    font-size: calc(3.5cqi - 2px);
  }

  .help-view__optins--compact :global(.checkbox) {
    padding: var(--space-1) 0;
    gap: 0.6cqi;
  }

  .help-view__optins--compact :global(.checkbox input) {
    inline-size: 3.3cqi;
    block-size: 3.3cqi;
  }

  .help-view__optins--compact .help-view__info {
    margin-inline-start: 0;
  }

  .help-view__preview-toggle:focus-visible {
    outline: none;
    border-radius: var(--radius-control);
    box-shadow: var(--focus-ring);
  }

  /* Bounded (T15): its own scroll, so a long dump scrolls inside the
     messages middle instead of pushing the footer out of the panel. */
  .help-view__preview {
    flex-shrink: 0;
    max-height: 12rem;
    overflow: auto;
    margin: 0;
    padding: var(--space-2) var(--space-3);
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-sm);
    background: var(--surface-input);
    color: var(--color-text-secondary);
    font-family: var(--font-mono);
    font-size: var(--font-size-xs);
    white-space: pre-wrap;
  }

  /* Stored conversations (S19): collapsed by default, above the
     conversation; the list scrolls on its own. */
  .help-view__history {
    display: flex;
    flex-shrink: 0;
    flex-direction: column;
    gap: var(--space-2);
  }

  .help-view__history-row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-2);
  }

  .help-view__history-list {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
    max-height: 12rem;
    margin: 0;
    padding: 0;
    overflow-y: auto;
    list-style: none;
  }

  .help-view__history-item {
    display: flex;
    align-items: center;
    gap: var(--space-1);
  }

  .help-view__history-open {
    display: flex;
    flex: 1;
    align-items: baseline;
    justify-content: space-between;
    gap: var(--space-2);
    min-width: 0;
    padding: var(--space-1) var(--space-2);
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-input);
    background: none;
    color: var(--color-text-primary);
    font: inherit;
    font-size: var(--font-size-sm);
    text-align: left;
    cursor: pointer;
  }

  .help-view__history-open--current {
    border-color: var(--color-accent);
  }

  .help-view__history-open:focus-visible {
    outline: none;
    border-color: var(--color-accent);
    box-shadow: var(--focus-ring);
  }

  .help-view__history-title {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .help-view__history-date {
    flex-shrink: 0;
    color: var(--color-text-secondary);
    font-size: var(--font-size-xs);
  }
</style>
