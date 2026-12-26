/**
 * RAG chat store for the desktop app.
 * Module-level state so the conversation survives navigation and unmounts:
 * in-flight answers land in the store, not in a destroyed component.
 * Mirrors the NavigationStore subscription idiom.
 */

import { listen } from '@tauri-apps/api/event'
import { t } from './i18n'
import {
  RAG_CANCELLED,
  ragAsk,
  ragCancel,
  ragComposerRoute,
  type RagComposerRoute,
  ragDeleteConversation,
  ragGenerateConversationTitle,
  ragRenameConversation,
  ragGetConversation,
  ragListConversations,
  type RagAnswer,
  type RagAskOptions,
  type RagConversationSummary,
  type RagLibraryRef,
  type RagMessage,
  type RagScope,
  type RagSource,
} from './rag'
import { RAG_PROGRESS_EVENT, type RagProgressPayload, type RagProgressStage } from './rag-progress'
import { noCollectionsChosen } from './rag-scope'
import {
  settingsDelete,
  settingsGet,
  settingsSet,
  SETTINGS_KEYS,
  type ReasoningChoice,
} from './settings'

export interface UiMessage {
  role: 'user' | 'assistant'
  content: string
  sources?: RagSource[]
  /**
   * The engine that answered this message (`openrouter`/`custom`/`local`,
   * from `RagAnswer.engineUsed`). Absent on rehydrated history and on
   * answers from before the backend reported it: the view then shows no
   * engine note, exactly like before.
   */
  engine?: string | null
  /** Why the Biblioteca leg found nothing for this answer, when it did not run. */
  bibliographyNotice?: string | null
  /** The short cause behind a `failed` / `embedding_unavailable` notice. */
  bibliographyNoticeDetail?: string | null
}

export interface RagChatSnapshot {
  composer: RagComposerRoute | null
  contextUsage: NonNullable<RagAnswer['contextUsage']> | null
  conversations: RagConversationSummary[]
  activeConversationId: string | null
  messages: UiMessage[]
  loading: boolean
  error: string | null
  errorSource: RagChatErrorSource | null
  draft: string
  initialized: boolean
  /** Where the next question looks. Kept for the whole session, not per conversation. */
  scope: RagScope
  /** Libraries to search; `null` is every synced one. */
  libraries: RagLibraryRef[] | null
  /** Corpus collections to search; `null` is all of them, an empty list none. */
  collections: string[] | null
  /** The stage the pending answer is in, as `rag_ask` reports it. */
  stage: RagProgressStage
  /** When the pending question was sent; `null` with no question pending. */
  askedAt: number | null
  /** The person asked to stop waiting and the backend has not confirmed yet. */
  cancelling: boolean
}

/** The question of an answer still pending, kept until it arrives: closing
 *  the app meanwhile would lose it, since only answered ones are stored. */
const PENDING_QUESTION_KEY = 'entropia.ragChat.pendingQuestion'

function rememberPendingQuestion(question: string | null): void {
  try {
    if (question === null) localStorage.removeItem(PENDING_QUESTION_KEY)
    else localStorage.setItem(PENDING_QUESTION_KEY, question)
  } catch {
    // Best effort: without storage the question is only lost on close.
  }
}

function takePendingQuestion(): string {
  try {
    const question = localStorage.getItem(PENDING_QUESTION_KEY) ?? ''
    localStorage.removeItem(PENDING_QUESTION_KEY)
    return question
  } catch {
    return ''
  }
}

type RagChatSubscriber = (snapshot: RagChatSnapshot) => void
type RagChatErrorSource = 'initialize' | 'send' | 'remove' | 'rename'
type ConversationTitleOverride = {
  title: string
  refreshSequenceAtRename: number
}

function describeError(error: unknown): string {
  if (typeof error === 'string' && error.trim()) return error
  if (error instanceof Error && error.message) return error.message
  return t('ragChat.errorGeneric')
}

function toUiMessage(message: RagMessage): UiMessage {
  return {
    role: message.role,
    content: message.content,
    sources: message.sources ?? [],
  }
}

export class RagChatStore {
  private _conversations: RagConversationSummary[] = []
  private _activeConversationId: string | null = null
  private _messages: UiMessage[] = []
  private _loading = false
  private _error: string | null = null
  private _errorSource: RagChatErrorSource | null = null
  private _draft = ''
  private _stage: RagProgressStage = 'understanding'
  private _askedAt: number | null = null
  private _cancelling = false
  /** The id of the question the backend is answering; `null` until it is sent. */
  private _askId: string | null = null
  /** Puts the pending question back in the composer. */
  private _undoSend: (() => void) | null = null
  private _progressListening = false
  private _stopProgress: (() => void) | null = null
  private _defaults: RagComposerRoute | null = null
  private _composerSequence = 0
  private _overrides: Pick<RagAskOptions, 'modelOverride' | 'reasoning'> = {}
  private _contextUsage: RagChatSnapshot['contextUsage'] = null
  private _initialized = false
  private _scope: RagScope = 'corpus'
  private _libraries: RagLibraryRef[] | null = null
  private _collections: string[] | null = null
  private _initPromise: Promise<void> | null = null
  private _conversationGeneration = 0
  private _conversationRefreshSequence = 0
  private _lastAppliedConversationRefreshSequence = 0
  private readonly _pendingConversationRefreshes = new Set<number>()
  private readonly _conversationTitleOverrides = new Map<string, ConversationTitleOverride>()
  private _requestId = 0
  private _autoTitlePromise: Promise<void> | null = null
  private readonly _subscribers = new Set<RagChatSubscriber>()

  subscribe(run: RagChatSubscriber): () => void {
    this._subscribers.add(run)
    run(this.snapshot())
    return () => {
      this._subscribers.delete(run)
    }
  }

  private snapshot(): RagChatSnapshot {
    return {
      conversations: [...this._conversations],
      activeConversationId: this._activeConversationId,
      messages: [...this._messages],
      loading: this._loading,
      error: this._error,
      errorSource: this._errorSource,
      draft: this._draft,
      composer: this._defaults && {
        ...this._defaults,
        modelId: this._overrides.modelOverride ?? this._defaults.modelId,
        reasoning: this._overrides.reasoning ?? this._defaults.reasoning,
      },
      contextUsage: this._contextUsage,
      initialized: this._initialized,
      scope: this._scope,
      libraries: this._libraries ? [...this._libraries] : null,
      collections: this._collections ? [...this._collections] : null,
      stage: this._stage,
      askedAt: this._loading ? this._askedAt : null,
      cancelling: this._cancelling,
    }
  }

  /** Follows the stages for the life of the app, whatever view is open. */
  private listenProgress(): void {
    if (this._progressListening) return
    this._progressListening = true
    listen<RagProgressPayload>(RAG_PROGRESS_EVENT, (event) => {
      if (this._askedAt === null) return
      this._stage = event.payload.stage
      this.emit()
    })
      .then((stop) => {
        this._stopProgress = stop
      })
      .catch(() => {
        this._progressListening = false
      })
  }

  private emit(): void {
    const snapshot = this.snapshot()
    this._subscribers.forEach((run) => run(snapshot))
  }

  /**
   * Idempotent bootstrap: loads the conversation list, restores the active
   * conversation id from settings (falling back to the most recent one) and
   * rehydrates its messages. Subsequent calls are no-ops.
   */
  initialize(): Promise<void> {
    if (!this._initPromise) {
      this.listenProgress()
      if (!this._draft) this._draft = takePendingQuestion()
      this._initPromise = this.doInitialize()
    }
    return this._initPromise
  }

  private async doInitialize(): Promise<void> {
    const conversationGeneration = this._conversationGeneration
    const refreshSequence = this.beginConversationRefresh()
    let conversations: RagConversationSummary[] | undefined
    try {
      try {
        conversations = await ragListConversations()
      } catch (error) {
        if (conversationGeneration !== this._conversationGeneration) return
        if (!this.canApplyConversationRefresh(conversationGeneration, refreshSequence)) {
          conversations = this._conversations
        } else {
          // Bootstrap fallido: no memoizamos la promesa para que el próximo
          // mount reintente en vez de quedar roto para siempre.
          this._conversations = []
          this._error = describeError(error)
          this._errorSource = 'initialize'
          this._initPromise = null
          this.emit()
          return
        }
      }

      if (conversations !== undefined) {
        this.applyConversationList(conversations, conversationGeneration, refreshSequence)
      }
    } finally {
      this.finishConversationRefresh(refreshSequence)
    }

    // Si el usuario ya interactuó (envío en vuelo o mensajes optimistas),
    // la rehidratación no debe pisar su estado: cerramos solo la carga del
    // listado y marcamos el bootstrap como hecho.
    if (this._loading || this._messages.length > 0) {
      this._initialized = true
      this.emit()
      return
    }

    const storedId = await settingsGet(SETTINGS_KEYS.RAG_ACTIVE_CONVERSATION).catch(() => null)
    if (conversationGeneration !== this._conversationGeneration) return

    const candidateId =
      storedId && this._conversations.some((conversation) => conversation.id === storedId)
        ? storedId
        : (this._conversations[0]?.id ?? null)

    if (candidateId) {
      try {
        const conversation = await ragGetConversation(candidateId)
        if (conversationGeneration !== this._conversationGeneration) return

        this._activeConversationId = candidateId
        this._messages = conversation.messages.map(toUiMessage)
        if (candidateId !== storedId) {
          await this.persistActiveConversation(candidateId)
        }
      } catch (error) {
        if (conversationGeneration !== this._conversationGeneration) return

        console.warn('[RagChatStore] Failed to rehydrate conversation:', error)
        this._activeConversationId = null
        this._messages = []
        await this.persistActiveConversation(null)
      }
    } else if (storedId) {
      // Lista vacía pero quedó un id guardado de una conversación que ya no
      // existe: limpiamos la clave para no arrastrarla para siempre.
      void this.persistActiveConversation(null)
    }

    if (conversationGeneration !== this._conversationGeneration) return

    this._initialized = true
    this.emit()
  }

  /**
   * Sends a question in the active conversation (or starts a new one when
   * none is active). The response is applied only if the conversation context
   * is still current when it arrives.
   */
  async send(rawQuestion: string): Promise<void> {
    const question = rawQuestion.trim()
    if (!question || this._loading) return
    // Defensive: the composer already blocks this, but an empty collection
    // choice means "search nothing" and must never reach the backend, where
    // an empty list means the whole corpus.
    if (noCollectionsChosen(this._scope, this._collections)) return

    // El bootstrap es barato (promesa memoizada) y cierra la carrera entre
    // la rehidratación y el primer envío: el id de conversación que
    // capturamos abajo ya es el definitivo.
    await this.initialize()
    if (this._loading) return

    const requestId = ++this._requestId
    const requestConversationId = this._activeConversationId

    const options = this.askOptions()
    this._error = null
    this._errorSource = null
    this._loading = true
    this._stage = 'understanding'
    this._askedAt = Date.now()
    // Shown before anything is awaited: the question must never look unsent.
    const previousMessages = this._messages
    this._messages = [...previousMessages, { role: 'user', content: question }]
    this._draft = ''
    this._undoSend = () => {
      this._messages = previousMessages
      this._draft = rawQuestion
    }
    rememberPendingQuestion(question)
    this.emit()

    try {
      // Settings can change in another pane while this composer stays mounted.
      if (this._defaults) {
        await this.refreshComposer()
        if (!this.isRequestCurrent(requestId, requestConversationId)) return
        if (
          options.expectedProvider !== this._defaults?.provider ||
          options.expectedEndpointId !== this._defaults?.endpointId
        ) {
          // Not sent: the question goes back to the composer.
          this._undoSend?.()
          throw new Error(t('ragChat.providerChanged'))
        }
      }
      const askId = crypto.randomUUID()
      this._askId = askId
      const response = await ragAsk(question, requestConversationId ?? undefined, undefined, {
        ...options,
        requestId: askId,
      })
      if (!this.isRequestCurrent(requestId, requestConversationId)) {
        // La respuesta llegó tarde para esta vista, pero la base SÍ cambió:
        // refrescamos el listado para no mostrar conversaciones fantasma.
        void this.refreshConversations()
        return
      }

      // conversationId null = la persistencia falló después de una respuesta
      // exitosa del LLM: mostramos la respuesta igual y no adoptamos ningún id.
      if (response.conversationId) {
        this._activeConversationId = response.conversationId
      }
      // An alias or fallback can resolve to a different model than the one requested.
      this._contextUsage = response.contextUsage ?? null
      this._messages = [
        ...this._messages,
        {
          role: 'assistant',
          content: response.answer,
          sources: response.sources,
          // The engine that actually ran (ENT-004b D3): only when the
          // backend reported one, so older payloads keep no `engine` key.
          ...(response.engineUsed ? { engine: response.engineUsed } : {}),
          ...(response.bibliographyNotice
            ? { bibliographyNotice: response.bibliographyNotice }
            : {}),
          ...(response.bibliographyNoticeDetail
            ? { bibliographyNoticeDetail: response.bibliographyNoticeDetail }
            : {}),
        },
      ]
      this.emit()
      if (response.conversationId) {
        await this.persistActiveConversation(response.conversationId)
      }
      await this.refreshConversations()
      // Solo el primer intercambio crea la conversación: ahí y solo ahí vale
      // la pena pedir un título. Se dispara DESPUÉS de refrescar el listado
      // para que el refresco no pise el título recién aplicado.
      if (requestConversationId === null && response.conversationId) {
        this.scheduleAutoTitle(response.conversationId)
      }
    } catch (error) {
      if (!this.isRequestCurrent(requestId, requestConversationId)) return
      if (error === RAG_CANCELLED) {
        this._undoSend?.()
      } else {
        this._error = describeError(error)
        this._errorSource = 'send'
      }
      this.emit()
    } finally {
      // El reset de loading está desacoplado de aplicar la respuesta: si
      // ningún request más nuevo tomó posesión del loading (select/startNew
      // hacen su propio reset), lo soltamos acá aunque la respuesta se haya
      // descartado.
      if (this._requestId === requestId) {
        this.endSend()
      }
    }
  }

  private endSend(): void {
    this._loading = false
    this.forgetAsk()
    rememberPendingQuestion(null)
    this.emit()
  }

  private forgetAsk(): void {
    this._askedAt = null
    this._askId = null
    this._undoSend = null
    this._cancelling = false
  }

  /**
   * Stops waiting for the pending answer: nothing is stored and the question
   * goes back to the composer. An answer that was already stored still arrives.
   */
  async cancel(): Promise<void> {
    if (!this._loading || this._askedAt === null || this._cancelling) return
    if (this._askId === null) {
      // Not sent yet: moving on is enough, `send` checks before asking.
      this._requestId++
      this._undoSend?.()
      this.endSend()
      return
    }

    const requestId = this._requestId
    this._cancelling = true
    this.emit()
    const stopped = await ragCancel(this._askId).catch(() => false)
    // Stopped: `send` finishes when its question is rejected.
    if (stopped || this._requestId !== requestId) return
    this._cancelling = false
    this.emit()
  }

  /** Loads a past conversation and makes it the active one. */
  async select(conversationId: string): Promise<void> {
    if (conversationId === this._activeConversationId) return

    const requestId = ++this._requestId
    this.clearComposerChoices()
    this.forgetAsk()
    this._loading = true
    this._error = null
    this._errorSource = null
    this.emit()

    try {
      const conversation = await ragGetConversation(conversationId)
      if (requestId !== this._requestId) return

      this._activeConversationId = conversationId
      this._messages = conversation.messages.map(toUiMessage)
      this._loading = false
      this.emit()
      await this.persistActiveConversation(conversationId)
    } catch (error) {
      if (requestId !== this._requestId) return

      console.warn('[RagChatStore] Failed to load conversation:', error)
      this._activeConversationId = null
      this._messages = []
      this._loading = false
      this.emit()
      await this.persistActiveConversation(null)
      await this.refreshConversations()
    }
  }

  /**
   * Clears the active conversation. No DB row is created here — the backend
   * creates one on the first send.
   */
  startNew(): void {
    this.clearComposerChoices()
    this._requestId++
    this._activeConversationId = null
    this._messages = []
    this._error = null
    this._errorSource = null
    this._draft = ''
    this._loading = false
    this.forgetAsk()
    this.emit()
    void this.persistActiveConversation(null)
  }

  /** Deletes a conversation; if it was active, behaves like startNew(). */
  async remove(conversationId: string): Promise<void> {
    try {
      await ragDeleteConversation(conversationId)
    } catch (error) {
      this._error = describeError(error)
      this._errorSource = 'remove'
      this.emit()
      return
    }

    this._conversationTitleOverrides.delete(conversationId)
    if (this._activeConversationId === conversationId) {
      this.startNew()
    }
    await this.refreshConversations()
  }

  /** Persists a title and updates only the matching local conversation summary. */
  async rename(conversationId: string, title: string): Promise<void> {
    const normalizedTitle = title.trim()
    if (!normalizedTitle) {
      const error = t('ragChat.emptyConversationTitle')
      this._error = error
      this._errorSource = 'rename'
      this.emit()
      throw new Error(error)
    }

    try {
      await ragRenameConversation(conversationId, normalizedTitle)
    } catch (error) {
      if (this._error === null || this._errorSource === 'rename') {
        this._error = describeError(error)
        this._errorSource = 'rename'
        this.emit()
      }
      throw error
    }

    this._conversations = this._conversations.map((conversation) =>
      conversation.id === conversationId
        ? { ...conversation, title: normalizedTitle }
        : conversation
    )
    this._conversationTitleOverrides.set(conversationId, {
      title: normalizedTitle,
      refreshSequenceAtRename: this._conversationRefreshSequence,
    })
    this.cleanupConversationTitleOverrides()
    if (this._errorSource === 'rename') {
      this._error = null
      this._errorSource = null
    }
    this.emit()
  }

  /**
   * Chooses where the next question looks. The choice belongs to the session,
   * not to a conversation (conversations persist no settings of their own),
   * and starting a new conversation keeps it.
   */
  setScope(scope: RagScope): void {
    if (scope === this._scope) return
    this._scope = scope
    this.emit()
  }

  /** `null` means every synced library. */
  setLibraries(libraries: RagLibraryRef[] | null): void {
    this._libraries = libraries && libraries.length > 0 ? [...libraries] : null
    this.emit()
  }

  /**
   * `null` means every corpus collection. An empty list means none: the menu
   * lets the user uncheck them all, and the chat then asks for at least one.
   */
  setCollections(collections: string[] | null): void {
    this._collections = collections ? [...collections] : null
    this.emit()
  }

  private clearComposerChoices(): void {
    this._overrides = {}
    this._contextUsage = null
  }

  async refreshComposer(): Promise<void> {
    const sequence = ++this._composerSequence
    const defaults = await ragComposerRoute().catch(() => null)
    if (sequence !== this._composerSequence) return
    if (
      defaults?.provider !== this._defaults?.provider ||
      defaults?.endpointId !== this._defaults?.endpointId
    )
      this.clearComposerChoices()
    if (!this._overrides.modelOverride && defaults?.modelId !== this._defaults?.modelId) {
      this._contextUsage = null
    }
    this._defaults = defaults
    this.emit()
  }

  setModel(modelId: string): void {
    if (!this._defaults || this._defaults.provider === 'local' || this._loading) return
    this._overrides.modelOverride = modelId
    this._contextUsage = null
    this.emit()
  }

  setReasoning(reasoning: ReasoningChoice): void {
    if (!this._defaults || this._defaults.provider === 'local' || this._loading) return
    this._overrides.reasoning = reasoning
    this.emit()
  }

  /**
   * What the question carries besides its text: only the choices that apply
   * to the scope. Libraries mean nothing on the corpus, collections nothing
   * on the Biblioteca.
   */
  private askOptions(): RagAskOptions {
    const collections = this._scope === 'biblioteca' ? null : this._collections
    const options: RagAskOptions =
      this._scope === 'corpus'
        ? { ...this._overrides }
        : { ...this._overrides, scope: this._scope, libraries: this._libraries }
    options.expectedProvider = this._defaults?.provider
    options.expectedEndpointId = this._defaults?.endpointId
    // An empty list is never sent: the backend reads it as the whole corpus.
    return collections && collections.length > 0 ? { ...options, collections } : options
  }

  /** Keeps the composer draft at module scope so it survives navigation. */
  setDraft(value: string): void {
    this._draft = value
    this.emit()
  }

  /** Test-only: awaits the fire-and-forget auto-title started by `send`. */
  autoTitleSettled(): Promise<void> {
    return this._autoTitlePromise ?? Promise.resolve()
  }

  /** Test-only: restore pristine state so suites can isolate the singleton. */
  reset(): void {
    this._composerSequence++
    this._defaults = null
    this.clearComposerChoices()
    this._conversationGeneration += 1
    this._requestId++
    this._pendingConversationRefreshes.clear()
    this._conversationTitleOverrides.clear()
    this._conversations = []
    this._activeConversationId = null
    this._messages = []
    this._loading = false
    this.forgetAsk()
    this._stage = 'understanding'
    this._stopProgress?.()
    this._stopProgress = null
    this._progressListening = false
    rememberPendingQuestion(null)
    this._error = null
    this._errorSource = null
    this._draft = ''
    this._scope = 'corpus'
    this._libraries = null
    this._collections = null
    this._initialized = false
    this._initPromise = null
    this._autoTitlePromise = null
    this.emit()
  }

  private isRequestCurrent(requestId: number, requestConversationId: string | null): boolean {
    return requestId === this._requestId && this._activeConversationId === requestConversationId
  }
  private beginConversationRefresh(): number {
    const refreshSequence = ++this._conversationRefreshSequence
    this._pendingConversationRefreshes.add(refreshSequence)
    return refreshSequence
  }

  private canApplyConversationRefresh(
    conversationGeneration: number,
    refreshSequence: number
  ): boolean {
    return (
      conversationGeneration === this._conversationGeneration &&
      refreshSequence > this._lastAppliedConversationRefreshSequence
    )
  }

  private applyConversationList(
    conversations: RagConversationSummary[],
    conversationGeneration: number,
    refreshSequence: number
  ): boolean {
    if (!this.canApplyConversationRefresh(conversationGeneration, refreshSequence)) return false
    this._conversations = this.mergeConversationTitles(conversations, refreshSequence)
    this._lastAppliedConversationRefreshSequence = refreshSequence
    return true
  }

  private finishConversationRefresh(refreshSequence: number): void {
    this._pendingConversationRefreshes.delete(refreshSequence)
    this.cleanupConversationTitleOverrides()
  }

  private cleanupConversationTitleOverrides(): void {
    for (const [conversationId, override] of this._conversationTitleOverrides) {
      let hasPreRenamePendingRefresh = false
      for (const refreshSequence of this._pendingConversationRefreshes) {
        if (refreshSequence <= override.refreshSequenceAtRename) {
          hasPreRenamePendingRefresh = true
          break
        }
      }
      if (!hasPreRenamePendingRefresh) {
        this._conversationTitleOverrides.delete(conversationId)
      }
    }
  }

  private async persistActiveConversation(conversationId: string | null): Promise<void> {
    try {
      if (conversationId) {
        await settingsSet(SETTINGS_KEYS.RAG_ACTIVE_CONVERSATION, conversationId)
      } else {
        await settingsDelete(SETTINGS_KEYS.RAG_ACTIVE_CONVERSATION)
      }
    } catch (error) {
      console.warn('[RagChatStore] Failed to persist active conversation:', error)
    }
  }

  /**
   * Fire-and-forget auto-titling of a just-created conversation.
   *
   * Deliberately NOT awaited by `send`: the answer is already rendered and the
   * composer must not stay disabled while OpenRouter thinks. Every failure is
   * swallowed — the default title derived from the question is the fallback.
   *
   * The local patch mirrors the backend's conditional UPDATE: it only applies
   * when the on-screen title is still the exact one this call was scheduled
   * against. A manual rename landing in that window therefore wins on both
   * sides, and we never show a title the database does not hold.
   */
  private scheduleAutoTitle(conversationId: string): void {
    const conversationGeneration = this._conversationGeneration
    const expectedTitle = this.titleOf(conversationId)
    this._autoTitlePromise = (async () => {
      try {
        const title = await ragGenerateConversationTitle(conversationId)
        if (!title) return
        if (conversationGeneration !== this._conversationGeneration) return
        if (this.titleOf(conversationId) !== expectedTitle) return
        this._conversations = this._conversations.map((conversation) =>
          conversation.id === conversationId ? { ...conversation, title } : conversation
        )
        this.emit()
      } catch (error) {
        console.warn('[RagChatStore] Failed to auto-title conversation:', error)
      }
    })()
  }

  private titleOf(conversationId: string): string | undefined {
    return this._conversations.find((conversation) => conversation.id === conversationId)?.title
  }

  private async refreshConversations(): Promise<void> {
    const conversationGeneration = this._conversationGeneration
    const refreshSequence = this.beginConversationRefresh()
    try {
      const conversations = await ragListConversations()
      if (!this.applyConversationList(conversations, conversationGeneration, refreshSequence))
        return
      this.emit()
    } catch (error) {
      console.warn('[RagChatStore] Failed to refresh conversations:', error)
    } finally {
      this.finishConversationRefresh(refreshSequence)
    }
  }

  private mergeConversationTitles(
    conversations: RagConversationSummary[],
    refreshSequence: number
  ): RagConversationSummary[] {
    const returnedIds = new Set(conversations.map((conversation) => conversation.id))
    const merged = conversations.map((conversation) => {
      const override = this._conversationTitleOverrides.get(conversation.id)
      if (override === undefined) return conversation
      if (refreshSequence <= override.refreshSequenceAtRename) {
        return conversation.title === override.title
          ? conversation
          : { ...conversation, title: override.title }
      }

      this._conversationTitleOverrides.delete(conversation.id)
      return conversation
    })

    for (const [conversationId, override] of this._conversationTitleOverrides) {
      if (!returnedIds.has(conversationId) && refreshSequence > override.refreshSequenceAtRename) {
        this._conversationTitleOverrides.delete(conversationId)
      }
    }
    return merged
  }
}

export const ragChat = new RagChatStore()
