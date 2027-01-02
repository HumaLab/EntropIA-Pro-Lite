<script lang="ts">
  import { fromAction } from 'svelte/attachments'
  import DraftDictation from '../components/DraftDictation.svelte'
  import { tooltip } from '@entropia/ui'
  import { onDestroy, tick, untrack } from 'svelte'
  import { listen } from '@tauri-apps/api/event'
  import { getNavigation, getPaneId } from '$lib/pane-context'
  import { formatDate, locale, t, type I18nKey } from '$lib/i18n'
  import {
    bibliographyLibraryStatus,
    type BibliographyLibraryStatus,
  } from '$lib/bibliography-search'
  import PassageReaderDialog from '../components/PassageReaderDialog.svelte'
  import {
    ragChunkCoverage,
    ragEmbeddingQueue,
    ragSearchConversations,
    type RagChunkCoverage,
    type RagConversationSummary,
    type RagLibraryRef,
    type RagScope,
    type RagSource,
  } from '$lib/rag'
  import {
    allCollectionsChosen,
    bibliographyNoticeKey,
    isBibliographySource,
    libraryChoiceKey,
    locationText,
    noCollectionsChosen,
    passageHeading,
    selectedCollectionsAfterSelectAll,
    selectedCollectionsAfterToggle,
    selectedLibrariesAfterToggle,
    sourceScopeKey,
    withNoticeDetail,
    workLine,
  } from '$lib/rag-scope'
  import { downloadRagConversationPdf } from '$lib/rag-chat-export'
  import ComposerControls from '../components/ComposerControls.svelte'
  import ComposerStopButton from '../components/ComposerStopButton.svelte'
  import { ragChat, type UiMessage } from '$lib/rag-chat'
  import { formatWaitTime, ragProgressLabelKey } from '$lib/rag-progress'
  import { renderMarkdown } from '$lib/markdown'
  import { getStore } from '$lib/db'
  import { resolveRagCitation, type RagCitationTarget } from '$lib/rag-citation'
  import { setResearchHandoff } from '$lib/research'
  import {
    ActionIcon,
    Button,
    ConfirmDialog,
    IconButton,
    Input,
    Panel,
    SearchBar,
    SelectTrigger,
    TabButton,
    TabList,
    Textarea,
    ToolbarMenu,
    type ToolbarMenuItem,
  } from '@entropia/ui'

  const navigation = getNavigation()
  const paneId = getPaneId()

  let messagesEl = $state<HTMLDivElement | undefined>()
  let conversationSearchInput = $state<HTMLInputElement | undefined>()
  let conversationTitleInput = $state<HTMLInputElement | null | undefined>()
  let conversationEditButton = $state<HTMLButtonElement | undefined>()
  let editingConversationId = $state<string | null>(null)
  let editingConversationTitle = $state('')
  let savingConversationId = $state<string | null>(null)
  let conversationEditError = $state<string | null>(null)
  let pendingDeleteId = $state<string | null>(null)
  type ActionFeedback = 'success' | 'error'
  type DownloadFeedback = 'loading' | 'success' | 'error'

  let copyFeedback = $state<{ messageIndex: number; tone: ActionFeedback } | null>(null)
  let copyFeedbackTimer: ReturnType<typeof setTimeout> | null = null
  let copyAttemptGeneration = 0
  let conversationSearchOpen = $state(false)
  let conversationQuery = $state('')
  let conversationSearchResults = $state<RagConversationSummary[] | null>(null)
  let conversationSearchError = $state<string | null>(null)
  let conversationSearchLoading = $state(false)
  let conversationSearchTimer: ReturnType<typeof setTimeout> | null = null
  let conversationSearchRequest = 0
  let downloadFeedback = $state<Record<string, DownloadFeedback>>({})
  let downloadFeedbackTimers = new Map<string, ReturnType<typeof setTimeout>>()

  let visibleConversations = $derived(
    conversationQuery.trim()
      ? (conversationSearchResults ?? $ragChat.conversations).filter((conversation) =>
          $ragChat.conversations.some((canonical) => canonical.id === conversation.id)
        )
      : $ragChat.conversations
  )

  let hideDuplicateConversationError = $derived(
    conversationEditError !== null &&
      $ragChat.errorSource === 'rename' &&
      !conversationSearchLoading &&
      $ragChat.error === conversationEditError &&
      editingConversationId !== null &&
      visibleConversations.some((conversation) => conversation.id === editingConversationId)
  )

  const currentLocale = locale
  const canSend = $derived(
    !$ragChat.loading &&
      $ragChat.draft.trim().length > 0 &&
      !noCollectionsChosen($ragChat.scope, $ragChat.collections)
  )

  // ── Scope: Corpus / Biblioteca / Ambos ───────────────────────────────────
  const SCOPES: Array<{
    id: RagScope
    label: 'ragChat.scopeCorpus' | 'ragChat.scopeBiblioteca' | 'ragChat.scopeBoth'
  }> = [
    { id: 'corpus', label: 'ragChat.scopeCorpus' },
    { id: 'biblioteca', label: 'ragChat.scopeBiblioteca' },
    { id: 'both', label: 'ragChat.scopeBoth' },
  ]
  // A primitive derived value: the effect below reruns when the scope changes,
  // not on every store emission (each keystroke of the draft emits one).
  const scope = $derived($ragChat.scope)
  // Draft and loading updates must not retrigger metadata requests on the old server.
  const composerProvider = $derived($ragChat.composer?.provider)
  const composerModel = $derived($ragChat.composer?.modelId ?? '')
  let libraryStatus = $state<BibliographyLibraryStatus | null>(null)
  let libraryStatusLoading = $state(false)
  let libraryStatusFailed = $state(false)
  let libraryMenuOpen = $state(false)
  let libraryStatusRequest = 0

  async function loadLibraryStatus() {
    const request = ++libraryStatusRequest
    libraryStatusLoading = true
    libraryStatusFailed = false
    try {
      const status = await bibliographyLibraryStatus()
      if (request !== libraryStatusRequest) return
      libraryStatus = status
    } catch {
      if (request !== libraryStatusRequest) return
      libraryStatus = null
      libraryStatusFailed = true
    } finally {
      if (request === libraryStatusRequest) libraryStatusLoading = false
    }
  }

  // The catalog is only consulted once the user leaves the Corpus: the default
  // chat never touches it.
  $effect(() => {
    if (scope !== 'corpus') untrack(() => void loadLibraryStatus())
  })

  // Read once per view: it scans the whole corpus, and a half-indexed corpus
  // must not read as a search with no results. It is read again when the
  // embedding queue drains, since that is what changes it.
  let chunkCoverage = $state<RagChunkCoverage | null>(null)
  let chunkCoverageRequested = false
  function readChunkCoverage() {
    ragChunkCoverage()
      .then((coverage) => (chunkCoverage = coverage))
      .catch(() => (chunkCoverage = null))
  }

  // Documents whose passages are still coming: a freshly read page is not
  // found by passage until its embedding lands, and the chat says so.
  const QUEUE_REFRESH_DELAY_MS = 1000
  let embeddingQueued = $state(0)
  let queueRefreshTimer: ReturnType<typeof setTimeout> | null = null
  let queueRead = 0
  function readEmbeddingQueue() {
    const read = ++queueRead
    ragEmbeddingQueue()
      .then((queued) => {
        if (read !== queueRead) return
        const drained = embeddingQueued > 0 && queued === 0
        embeddingQueued = queued
        if (drained) readChunkCoverage()
      })
      .catch(() => {
        if (read === queueRead) embeddingQueued = 0
      })
  }

  $effect(() => {
    if (scope === 'biblioteca' || chunkCoverageRequested) return
    chunkCoverageRequested = true
    untrack(() => {
      readChunkCoverage()
      readEmbeddingQueue()
    })
  })

  // One `processing:changed` tick arrives per settled task. A busy queue sends
  // them every few hundred milliseconds without a pause, so the re-read is
  // throttled, not debounced: at most one per window, never postponed by the
  // next tick.
  let unlistenProcessing: (() => void) | null = null
  let viewDestroyed = false
  listen('processing:changed', () => {
    if (!chunkCoverageRequested || queueRefreshTimer) return
    queueRefreshTimer = setTimeout(() => {
      queueRefreshTimer = null
      readEmbeddingQueue()
    }, QUEUE_REFRESH_DELAY_MS)
  })
    .then((unlisten) => {
      if (viewDestroyed) unlisten()
      else unlistenProcessing = unlisten
    })
    .catch(() => {})

  // How long the pending answer has been waiting: a local one can take minutes
  // on CPU. The start and the stage live in the store, so leaving the chat and
  // coming back does not start them over.
  const askedAt = $derived($ragChat.askedAt)
  let now = $state(Date.now())
  const waitSeconds = $derived(
    askedAt === null ? 0 : Math.max(0, Math.floor((now - askedAt) / 1000))
  )

  $effect(() => {
    if (askedAt === null) return
    now = Date.now()
    const timer = setInterval(() => (now = Date.now()), 1000)
    return () => clearInterval(timer)
  })

  const chunkCoverageMessage = $derived.by(() => {
    if (scope === 'biblioteca' || !chunkCoverage) return null
    const { assetsWithText, assetsWithChunks } = chunkCoverage
    if (assetsWithText === 0 || assetsWithChunks >= assetsWithText) return null
    return t('ragChat.chunkCoveragePartial', {
      chunked: assetsWithChunks,
      total: assetsWithText,
    })
  })

  const embeddingQueueMessage = $derived.by(() => {
    if (scope === 'biblioteca' || embeddingQueued <= 0) return null
    return embeddingQueued === 1
      ? t('ragChat.embeddingQueueOne')
      : t('ragChat.embeddingQueueMany', { count: embeddingQueued })
  })

  const libraryRefs = $derived<RagLibraryRef[]>(
    (libraryStatus?.libraries ?? []).map((library) => ({
      libraryType: library.libraryType,
      libraryId: library.libraryId,
    }))
  )
  const checkedLibraryKeys = $derived(
    new Set(($ragChat.libraries ?? libraryRefs).map((ref) => libraryChoiceKey(ref)))
  )
  const librariesAllChecked = $derived(
    libraryRefs.length > 0 &&
      libraryRefs.every((ref) => checkedLibraryKeys.has(libraryChoiceKey(ref)))
  )
  const libraryTriggerLabel = $derived(
    $currentLocale &&
      (librariesAllChecked
        ? t('ragChat.librariesAll')
        : t('ragChat.librariesSome', {
            count: libraryRefs.filter((ref) => checkedLibraryKeys.has(libraryChoiceKey(ref)))
              .length,
            total: libraryRefs.length,
          }))
  )
  const libraryItems = $derived<ToolbarMenuItem[]>([
    {
      kind: 'radio',
      id: 'all',
      label: $currentLocale && t('ragChat.librariesAll'),
      checked: librariesAllChecked,
      onselect: () => keepLibraryMenuOpen(() => ragChat.setLibraries(null)),
    },
    ...(libraryStatus?.libraries ?? []).map((library) => {
      const ref = { libraryType: library.libraryType, libraryId: library.libraryId }
      return {
        kind: 'checkbox' as const,
        id: libraryChoiceKey(ref),
        label:
          $currentLocale &&
          `${library.name} · ${t('ragChat.libraryCounts', {
            works: library.works,
            passages: library.passages,
          })}`,
        checked: checkedLibraryKeys.has(libraryChoiceKey(ref)),
        onselect: () =>
          keepLibraryMenuOpen(() =>
            ragChat.setLibraries(selectedLibrariesAfterToggle($ragChat.libraries, libraryRefs, ref))
          ),
      }
    }),
  ])

  // A library choice is several clicks: the menu closes itself on every
  // selection, so it is reopened right after, until the user dismisses it.
  function keepLibraryMenuOpen(apply: () => void) {
    apply()
    libraryMenuOpen = true
  }

  // ── Corpus collections ──────────────────────────────────────────────────
  // Read once per view, the first time the scope includes the corpus. A
  // collection the user picked earlier in the session and has since been
  // deleted is dropped from the choice, so it never narrows to nothing.
  let corpusCollections = $state<Array<{ id: string; name: string; itemCount: number }>>([])
  let collectionMenuOpen = $state(false)
  let collectionsRequested = false

  async function loadCollections() {
    try {
      const store = getStore()
      const found = await store.collections.findAllWithItemCounts()
      corpusCollections = found
      const chosen = $ragChat.collections
      if (chosen) {
        const known = chosen.filter((id) => found.some((collection) => collection.id === id))
        if (known.length !== chosen.length) {
          ragChat.setCollections(known.length === found.length ? null : known)
        }
      }
    } catch {
      corpusCollections = []
    }
  }

  $effect(() => {
    if (scope === 'biblioteca' || collectionsRequested) return
    collectionsRequested = true
    untrack(() => void loadCollections())
  })

  const collectionIds = $derived(corpusCollections.map((collection) => collection.id))
  const checkedCollectionIds = $derived(new Set($ragChat.collections ?? collectionIds))
  const checkedCollectionCount = $derived(
    collectionIds.filter((id) => checkedCollectionIds.has(id)).length
  )
  const collectionsAllChecked = $derived(allCollectionsChosen($ragChat.collections, collectionIds))
  const noCollections = $derived(noCollectionsChosen($ragChat.scope, $ragChat.collections))
  const collectionTriggerLabel = $derived(
    $currentLocale &&
      (collectionsAllChecked
        ? t('ragChat.collectionsAll')
        : checkedCollectionCount === 0
          ? t('ragChat.collectionsNone')
          : t('ragChat.collectionsSome', {
              count: checkedCollectionCount,
              total: collectionIds.length,
            }))
  )
  const collectionItems = $derived<ToolbarMenuItem[]>([
    {
      kind: 'checkbox',
      id: 'all',
      label: $currentLocale && t('ragChat.collectionsAll'),
      checked: collectionsAllChecked,
      // The row toggles both ways: the same click checks every collection or
      // unchecks them all, as the owner asked.
      onselect: () =>
        keepCollectionMenuOpen(() =>
          ragChat.setCollections(
            selectedCollectionsAfterSelectAll($ragChat.collections, collectionIds)
          )
        ),
    },
    ...corpusCollections.map((collection) => ({
      kind: 'checkbox' as const,
      id: collection.id,
      label:
        $currentLocale &&
        `${collection.name} · ${t(
          collection.itemCount === 1 ? 'ragChat.collectionItemsOne' : 'ragChat.collectionItemsMany',
          { count: collection.itemCount }
        )}`,
      checked: checkedCollectionIds.has(collection.id),
      onselect: () =>
        keepCollectionMenuOpen(() =>
          ragChat.setCollections(
            selectedCollectionsAfterToggle($ragChat.collections, collectionIds, collection.id)
          )
        ),
    })),
  ])

  // Same as the library menu: several clicks, so it reopens after each one.
  function keepCollectionMenuOpen(apply: () => void) {
    apply()
    collectionMenuOpen = true
  }

  const libraryStatusMessage = $derived.by(() => {
    if (scope === 'corpus') return null
    if (libraryStatusLoading && !libraryStatus) return t('ragChat.libraryStatusLoading')
    if (libraryStatusFailed) return t('ragChat.libraryStatusError')
    if (!libraryStatus) return null
    if (libraryStatus.libraries.length === 0) return t('ragChat.libraryStatusNone')
    if (!libraryStatus.vectorReady) return t('ragChat.libraryStatusNoEmbeddings')
    return null
  })

  function chooseScope(next: RagScope) {
    ragChat.setScope(next)
  }

  function noticeText(message: UiMessage): string | null {
    const key = bibliographyNoticeKey(message.bibliographyNotice)
    return key
      ? withNoticeDetail(t(key), message.bibliographyNotice, message.bibliographyNoticeDetail)
      : null
  }

  /**
   * The provider badge label of the engine that answered (`engineUsed`,
   * ENT-004b D3): the same provenance words the model picker shows. An
   * unknown value renders raw instead of guessing; a message without an
   * engine (rehydrated history, older cached data) renders no note at all.
   */
  const ENGINE_LABEL_KEYS: Record<string, I18nKey> = {
    openrouter: 'settings.modelPicker.provider.openrouter',
    custom: 'settings.modelPicker.provider.custom',
    local: 'settings.modelPicker.provider.local',
  }

  function engineLabel(engine: string): string {
    const key = ENGINE_LABEL_KEYS[engine]
    return key ? t(key) : engine
  }

  // ── Passage reader (Biblioteca sources) ──────────────────────────────────
  // A bibliography source opens in the shared passage reader (see
  // PassageReaderDialog), never the item viewer: Zotero's storage is outside
  // the asset protocol's scope.
  let openedPassage = $state<RagSource | null>(null)

  function openPassage(source: RagSource) {
    if (source.bibliography?.chunkId) openedPassage = source
  }

  $effect(() => {
    void ragChat.initialize()
    void ragChat.refreshComposer()
  })
  const draftLimit = 4000
  let dictationPreview = $state('')
  let dictationField = $state<HTMLTextAreaElement>()
  let blankConversation = $state(0)
  let previousConversationId: string | null | undefined
  let previousMessageCount = -1

  $effect(() => {
    const conversationId = $ragChat.activeConversationId
    const messageCount = $ragChat.messages.length
    const contextChanged =
      (previousConversationId !== undefined && conversationId !== previousConversationId) ||
      (messageCount === 0 && previousMessageCount > 0)
    if (contextChanged) clearCopyFeedback()
    previousConversationId = conversationId
    previousMessageCount = messageCount
  })

  function formatTimestamp(seconds: number): string {
    const total = Math.max(0, Math.floor(seconds))
    const minutes = Math.floor(total / 60)
    const rest = total % 60
    return `${minutes}:${String(rest).padStart(2, '0')}`
  }

  function sourceTimestamp(source: RagSource): string | null {
    if (source.startSeconds == null) return null
    const start = formatTimestamp(source.startSeconds)
    if (source.endSeconds == null) return start
    return `${start}–${formatTimestamp(source.endSeconds)}`
  }

  function messageContent(message: UiMessage): string {
    const isEmptyAnswer =
      message.role === 'assistant' &&
      message.content.trim() === '' &&
      (message.sources?.length ?? 0) === 0
    return isEmptyAnswer ? t('ragChat.noResults') : message.content
  }

  function handleSend() {
    // With no collection checked the corpus has nothing to search: the
    // composer says so and Enter does nothing.
    if (noCollections) return
    void ragChat.send($ragChat.draft)
  }

  function deepenResearch() {
    const messages = $ragChat.messages
    const question = [...messages].reverse().find((message) => message.role === 'user')?.content
    if (!question || $ragChat.loading) return
    setResearchHandoff({
      question,
      project: $ragChat.activeConversationId ?? 'research',
      scope: scope === 'both' ? 'ambos' : scope,
      collectionIds: scope === 'biblioteca' ? null : $ragChat.collections,
      libraries: scope === 'corpus' ? null : $ragChat.libraries,
      context: messages.map((message) => ({
        role: message.role,
        content: message.content,
        sources: message.sources?.map((source) => ({ ...source, assetId: source.assetId ?? null })),
      })),
    })
    navigation.openRootSection({ name: 'research' })
  }

  function handleComposerKeydown(event: KeyboardEvent) {
    // keyCode 229 cubre WKWebView, donde isComposing puede no reportarse durante IME.
    if (event.key === 'Enter' && !event.shiftKey && !event.isComposing && event.keyCode !== 229) {
      event.preventDefault()
      handleSend()
    }
  }

  function handleDeleteConfirm() {
    const conversationId = pendingDeleteId
    pendingDeleteId = null
    if (conversationId) {
      void ragChat.remove(conversationId)
    }
  }

  // A corpus source opens its item at the cited fragment: the range is checked
  // against the text as it is today (see `resolveRagCitation`) and the item is
  // opened either way, so a re-extracted page or an old conversation without
  // provenance still opens, just without the mark.
  async function openSource(source: RagSource) {
    if (isBibliographySource(source)) {
      openPassage(source)
      return
    }
    let target: RagCitationTarget = {
      citationRange: null,
      citationSeconds: source.startSeconds ?? null,
    }
    try {
      target = await resolveRagCitation(getStore(), source)
    } catch {
      // Without the store the item still opens, only unmarked.
    }
    navigation.navigate({
      name: 'item',
      collectionId: source.collectionId,
      collectionName: source.collectionName,
      itemId: source.itemId,
      itemTitle: source.itemTitle,
      assetId: source.assetId,
      citationRange: target.citationRange,
      citationSeconds: target.citationSeconds,
    })
  }
  function clearCopyFeedback() {
    if (copyFeedbackTimer) clearTimeout(copyFeedbackTimer)
    copyFeedbackTimer = null
    copyFeedback = null
  }

  function showCopyFeedback(messageIndex: number, tone: ActionFeedback) {
    if (copyFeedbackTimer) clearTimeout(copyFeedbackTimer)
    copyFeedback = { messageIndex, tone }
    copyFeedbackTimer = setTimeout(() => {
      if (copyFeedback?.messageIndex === messageIndex) copyFeedback = null
      copyFeedbackTimer = null
    }, 1500)
  }

  function copiedResponseText(message: UiMessage): string {
    if (message.role !== 'assistant' || !message.sources?.length) return message.content

    const sourceLines = message.sources
      .map((source) => `[${source.index}] ${source.itemTitle}`)
      .join('\n')
    return `${message.content}\n\nFuentes:\n${sourceLines}`
  }

  async function copyResponse(message: UiMessage, messageIndex: number) {
    const copyAttempt = ++copyAttemptGeneration
    const copyContext = {
      conversationId: $ragChat.activeConversationId,
      message,
    }
    const isCurrentCopy = () =>
      copyAttempt === copyAttemptGeneration &&
      $ragChat.activeConversationId === copyContext.conversationId &&
      $ragChat.messages[messageIndex] === copyContext.message

    try {
      await navigator.clipboard.writeText(copiedResponseText(message))
      if (isCurrentCopy()) showCopyFeedback(messageIndex, 'success')
    } catch {
      if (isCurrentCopy()) showCopyFeedback(messageIndex, 'error')
    }
  }

  function reconcileConversationSearchResults(
    results: RagConversationSummary[] | null
  ): RagConversationSummary[] | null {
    if (results === null) return null

    const canonicalTitles = new Map(
      $ragChat.conversations.map((conversation) => [conversation.id, conversation.title])
    )
    return results.map((conversation) => {
      const canonicalTitle = canonicalTitles.get(conversation.id)
      return canonicalTitle === undefined
        ? conversation
        : { ...conversation, title: canonicalTitle }
    })
  }

  function scheduleConversationSearch(value: string) {
    conversationQuery = value
    conversationSearchError = null
    conversationSearchRequest += 1
    const request = conversationSearchRequest
    if (conversationSearchTimer) clearTimeout(conversationSearchTimer)

    if (!value.trim()) {
      conversationSearchResults = null
      conversationSearchLoading = false
      return
    }

    conversationSearchLoading = true
    conversationSearchTimer = setTimeout(async () => {
      conversationSearchTimer = null
      try {
        const results = await ragSearchConversations(value)
        if (request !== conversationSearchRequest) return
        conversationSearchResults = reconcileConversationSearchResults(results)
        conversationSearchLoading = false
      } catch {
        if (request !== conversationSearchRequest) return
        conversationSearchLoading = false
        conversationSearchError = t('ragChat.searchConversationsError')
      }
    }, 250)
  }

  function clearConversationSearch() {
    scheduleConversationSearch('')
  }

  async function openConversationSearch() {
    conversationSearchOpen = true
    await tick()
    conversationSearchInput?.focus()
  }

  function closeConversationSearch() {
    conversationSearchRequest += 1
    if (conversationSearchTimer) clearTimeout(conversationSearchTimer)
    conversationSearchTimer = null
    conversationSearchOpen = false
    conversationQuery = ''
    conversationSearchResults = null
    conversationSearchError = null
    conversationSearchLoading = false
  }

  function toggleConversationSearch() {
    if (conversationSearchOpen) closeConversationSearch()
    else void openConversationSearch()
  }

  async function focusConversationTitleInput() {
    await tick()
    conversationTitleInput?.focus()
    conversationTitleInput?.select()
  }

  async function focusConversationEditButton(button: HTMLButtonElement | undefined) {
    await tick()
    if (button?.isConnected) button.focus()
  }

  function startConversationEditing(
    conversation: RagConversationSummary,
    editButton: HTMLButtonElement
  ) {
    if (savingConversationId) return
    conversationEditButton = editButton
    if (editingConversationId === conversation.id) {
      void focusConversationTitleInput()
      return
    }
    editingConversationId = conversation.id
    editingConversationTitle = conversation.title
    conversationEditError = null
    void focusConversationTitleInput()
  }

  function cancelConversationEditing() {
    if (savingConversationId) return
    const editButton = conversationEditButton
    conversationEditButton = undefined
    editingConversationId = null
    editingConversationTitle = ''
    conversationEditError = null
    void focusConversationEditButton(editButton)
  }

  async function saveConversationTitle(conversationId: string) {
    if (savingConversationId) return

    const title = editingConversationTitle.trim()
    if (!title) {
      conversationEditError = t('ragChat.emptyConversationTitle')
      return
    }

    savingConversationId = conversationId
    conversationEditError = null
    try {
      await ragChat.rename(conversationId, title)
      conversationSearchResults = reconcileConversationSearchResults(conversationSearchResults)
      const editButton = conversationEditButton
      editingConversationId = null
      editingConversationTitle = ''
      conversationEditButton = undefined
      await focusConversationEditButton(editButton)
    } catch {
      conversationEditError = t('ragChat.updateConversationTitleError')
    } finally {
      savingConversationId = null
    }
  }

  async function downloadConversation(conversationId: string) {
    if (downloadFeedback[conversationId] === 'loading') return
    const previousTimer = downloadFeedbackTimers.get(conversationId)
    if (previousTimer) {
      clearTimeout(previousTimer)
      downloadFeedbackTimers.delete(conversationId)
    }
    downloadFeedback = { ...downloadFeedback, [conversationId]: 'loading' }
    try {
      await downloadRagConversationPdf(conversationId)
      downloadFeedback = { ...downloadFeedback, [conversationId]: 'success' }
    } catch {
      downloadFeedback = { ...downloadFeedback, [conversationId]: 'error' }
    }
    const timer = setTimeout(() => {
      const next = { ...downloadFeedback }
      delete next[conversationId]
      downloadFeedback = next
      downloadFeedbackTimers.delete(conversationId)
    }, 1800)
    downloadFeedbackTimers.set(conversationId, timer)
  }

  onDestroy(() => {
    viewDestroyed = true
    unlistenProcessing?.()
    if (queueRefreshTimer) clearTimeout(queueRefreshTimer)
    if (copyFeedbackTimer) clearTimeout(copyFeedbackTimer)
    if (conversationSearchTimer) clearTimeout(conversationSearchTimer)
    for (const timer of downloadFeedbackTimers.values()) clearTimeout(timer)
    downloadFeedbackTimers.clear()
  })

  // Tracking previo para el autoscroll: lets planas (no $state) porque solo
  // comparan entre ejecuciones del efecto, no disparan reactividad.
  let lastMessageCount = -1
  let lastLoading: boolean | null = null

  $effect(() => {
    const container = messagesEl
    const messageCount = $ragChat.messages.length
    const loading = $ragChat.loading
    // El store emite en cada tecleo del borrador: solo autoscrolleamos
    // cuando los mensajes o el loading cambiaron de verdad.
    const changed = messageCount !== lastMessageCount || loading !== lastLoading
    lastMessageCount = messageCount
    lastLoading = loading
    if (changed && container) {
      container.scrollTop = container.scrollHeight
    }
  })
</script>

<div class="rag-chat page-shell">
  <section class="page-header rag-chat__header" aria-labelledby="rag-chat-title-{paneId}">
    <div class="page-header__content">
      <h1 id="rag-chat-title-{paneId}">{$currentLocale && t('ragChat.title')}</h1>
      <p>{$currentLocale && t('ragChat.subtitle')}</p>
    </div>
    <div class="page-toolbar">
      <Button
        variant="secondary"
        disabled={$ragChat.loading || !$ragChat.messages.some((message) => message.role === 'user')}
        onclick={deepenResearch}
      >
        <ActionIcon name="search" size={16} />
        {$currentLocale && t('research.deepen')}
      </Button>
      <Button
        variant="ghost"
        iconOnly
        aria-label={$currentLocale && t('ragChat.clear')}
        title={$currentLocale && t('ragChat.clear')}
        onclick={() => {
          blankConversation++
          ragChat.startNew()
        }}
      >
        <ActionIcon name="message-circle-plus" size={20} />
      </Button>
    </div>
  </section>

  <div class="rag-chat__body">
    <div class="rag-chat__main">
      <div
        class="rag-chat__messages"
        bind:this={messagesEl}
        role="log"
        aria-live="polite"
        aria-label={$currentLocale && t('ragChat.title')}
      >
        {#if $ragChat.messages.length === 0 && !$ragChat.loading}
          <div class="rag-chat__message-row rag-chat__message-row--assistant">
            <p
              class="surface-message surface-message--center rag-chat__state-message rag-chat__empty"
            >
              {$currentLocale && t('ragChat.emptyState')}
            </p>
          </div>
        {/if}

        {#each $ragChat.messages as message, index (index)}
          <div
            class={[
              'rag-chat__message-row',
              {
                'rag-chat__message-row--user': message.role === 'user',
                'rag-chat__message-row--assistant': message.role === 'assistant',
              },
            ]}
          >
            <article
              class={[
                'rag-chat__bubble',
                {
                  'rag-chat__bubble--user': message.role === 'user',
                  'rag-chat__bubble--assistant': message.role === 'assistant',
                },
              ]}
            >
              {#if message.role === 'assistant'}
                <div class="rag-chat__content rag-chat__markdown">
                  <!-- markdown: renderMarkdown escapes all HTML before emitting tags -->
                  <!-- eslint-disable-next-line svelte/no-at-html-tags -->
                  {@html renderMarkdown($currentLocale && messageContent(message))}
                </div>
              {:else}
                <p class="rag-chat__content">{$currentLocale && messageContent(message)}</p>
              {/if}

              {#if message.role === 'assistant' && noticeText(message)}
                <p class="rag-chat__notice" role="status">
                  {$currentLocale && noticeText(message)}
                </p>
              {/if}

              {#if message.role === 'assistant' && message.engine}
                <p class="rag-chat__engine-note" role="status">
                  {$currentLocale &&
                    t('ragChat.engineNote', { engine: engineLabel(message.engine) })}
                </p>
              {/if}

              {#if message.sources && message.sources.length > 0}
                <section
                  class="rag-chat__sources"
                  aria-label={$currentLocale && t('ragChat.sources')}
                >
                  <h2 class="rag-chat__sources-title">{$currentLocale && t('ragChat.sources')}</h2>
                  <ul class="rag-chat__sources-list">
                    {#each message.sources as source (`${source.index}-${source.assetId}`)}
                      {const timestamp = $derived(sourceTimestamp(source))}
                      {const bibliography = $derived(source.bibliography)}
                      {const openLabel = $derived(
                        bibliography ? t('ragChat.openPassage') : t('ragChat.openSource')
                      )}
                      <li>
                        <button
                          type="button"
                          class="rag-chat__source"
                          onclick={() => openSource(source)}
                          aria-label={$currentLocale &&
                            `${openLabel}: [${source.index}] ${source.itemTitle}`}
                          {@attach fromAction(tooltip, () => $currentLocale && openLabel)}
                        >
                          <span class="rag-chat__source-heading">
                            <span class="rag-chat__source-ref">[{source.index}]</span>
                            <span class="rag-chat__source-scope">
                              {$currentLocale && t(sourceScopeKey(source))}
                            </span>
                            {#if bibliography}
                              <span class="rag-chat__source-name">{source.itemTitle}</span>
                              {#if bibliography.location}
                                <span class="rag-chat__source-time">
                                  {$currentLocale && locationText(bibliography.location)}
                                </span>
                              {/if}
                            {:else}
                              <span class="rag-chat__source-name">
                                {source.itemTitle} ({source.collectionName})
                              </span>
                              {#if timestamp}
                                <span class="rag-chat__source-time">{timestamp}</span>
                              {/if}
                            {/if}
                          </span>
                          {#if bibliography}
                            <span class="rag-chat__source-work">
                              {[workLine(bibliography), bibliography.libraryName]
                                .filter(Boolean)
                                .join(' · ')}
                            </span>
                          {/if}
                          <span class="rag-chat__source-snippet">{source.snippet}</span>
                        </button>
                      </li>
                    {/each}
                  </ul>
                </section>
              {/if}
              {#if message.role === 'assistant'}
                <div class="rag-chat__message-actions">
                  <IconButton
                    size="sm"
                    label={$currentLocale && t('ragChat.copyResponse')}
                    title={$currentLocale && t('ragChat.copyResponse')}
                    onclick={() => void copyResponse(message, index)}
                  >
                    <ActionIcon name="copy" size={14} />
                  </IconButton>
                  {#if copyFeedback?.messageIndex === index}
                    <span class="rag-chat__action-feedback" role="status">
                      {copyFeedback.tone === 'success'
                        ? $currentLocale && t('ragChat.copiedResponse')
                        : $currentLocale && t('ragChat.copyResponseError')}
                    </span>
                  {/if}
                </div>
              {/if}
            </article>
          </div>
        {/each}

        {#if $ragChat.loading}
          <div class="rag-chat__message-row rag-chat__message-row--assistant">
            <p class="rag-chat__state-message rag-chat__thinking" role="status">
              {$currentLocale && t(ragProgressLabelKey($ragChat.stage))}
              <span class="rag-chat__wait-time">{formatWaitTime(waitSeconds)}</span>
            </p>
          </div>
        {/if}
      </div>

      {#if $ragChat.error && !hideDuplicateConversationError}
        <div class="rag-chat__message-row rag-chat__message-row--assistant">
          <p class="surface-message surface-message--error rag-chat__state-message" role="alert">
            {$ragChat.error}
          </p>
        </div>
      {/if}

      <div class="rag-chat__composer-area">
        <div class="rag-chat__scope">
          <span class="rag-chat__scope-label">{$currentLocale && t('ragChat.scopeLabel')}</span>
          <TabList aria-label={$currentLocale && t('ragChat.scopeLabel')}>
            {#each SCOPES as entry (entry.id)}
              <TabButton active={scope === entry.id} onclick={() => chooseScope(entry.id)}>
                {$currentLocale && t(entry.label)}
              </TabButton>
            {/each}
          </TabList>
          {#if scope !== 'biblioteca' && corpusCollections.length > 0}
            <ToolbarMenu
              label={$currentLocale && t('ragChat.collectionsMenu')}
              items={collectionItems}
              bind:open={collectionMenuOpen}
            >
              {#snippet trigger(props, { open })}
                <SelectTrigger {...props} size="sm" {open} label={collectionTriggerLabel} />
              {/snippet}
            </ToolbarMenu>
          {/if}
          {#if scope !== 'corpus' && libraryStatus && libraryStatus.libraries.length > 0}
            <ToolbarMenu
              label={$currentLocale && t('ragChat.librariesMenu')}
              items={libraryItems}
              bind:open={libraryMenuOpen}
            >
              {#snippet trigger(props, { open })}
                <SelectTrigger {...props} size="sm" {open} label={libraryTriggerLabel} />
              {/snippet}
            </ToolbarMenu>
          {/if}
        </div>
        {#if libraryStatusMessage}
          <p class="rag-chat__scope-note" role="status">
            {$currentLocale && libraryStatusMessage}
          </p>
        {/if}
        <!-- Not while the menu is open: the line would push it, and the next
             click would land on the collection beside the one aimed at. -->
        {#if noCollections && !collectionMenuOpen}
          <p class="rag-chat__scope-note" role="status">
            {$currentLocale && t('ragChat.collectionsRequired')}
          </p>
        {/if}
        {#if chunkCoverageMessage}
          <p class="rag-chat__scope-note" role="status">
            {$currentLocale && chunkCoverageMessage}
          </p>
        {/if}
        {#if embeddingQueueMessage}
          <p class="rag-chat__scope-note" role="status">
            {$currentLocale && embeddingQueueMessage}
          </p>
        {/if}
        <form
          class="chat-composer"
          onsubmit={(event) => {
            event.preventDefault()
            handleSend()
          }}
        >
          <Textarea
            rows={1}
            autosize
            maxRows={6}
            maxlength={draftLimit}
            bind:element={dictationField}
            value={$ragChat.draft}
            oninput={(event) => ragChat.setDraft(event.currentTarget.value)}
            placeholder={dictationPreview ? undefined : $currentLocale && t('ragChat.placeholder')}
            aria-label={$currentLocale && t('ragChat.placeholder')}
            onkeydown={handleComposerKeydown}
            disabled={$ragChat.loading}
          />
          <div class="chat-composer__actions">
            {#key $ragChat.composer?.endpointId}
              <ComposerControls
                provider={composerProvider ?? null}
                modelId={composerModel}
                reasoning={$ragChat.composer?.reasoning ?? 'model'}
                draft={$ragChat.draft}
                usage={$ragChat.contextUsage}
                disabled={$ragChat.loading || !$ragChat.initialized}
                onmodel={(id) => ragChat.setModel(id)}
                onreasoning={(choice) => ragChat.setReasoning(choice)}
              />
            {/key}
            {#if !$ragChat.loading}
              {#key $ragChat.activeConversationId ?? blankConversation}
                <DraftDictation
                  bind:preview={dictationPreview}
                  field={dictationField}
                  value={$ragChat.draft}
                  maxlength={draftLimit}
                  onchange={(value) => ragChat.setDraft(value)}
                />
              {/key}
            {/if}
            {#if $ragChat.askedAt !== null}
              <ComposerStopButton
                label={$currentLocale && t('ragChat.stop')}
                stopping={$ragChat.cancelling}
                onstop={() => void ragChat.cancel()}
              />
            {:else}
              <Button
                variant="primary"
                iconOnly
                type="submit"
                aria-label={$currentLocale && t('ragChat.send')}
                title={$currentLocale && t('ragChat.send')}
                disabled={!canSend}
              >
                <ActionIcon name="arrow-up" size={20} />
              </Button>
            {/if}
          </div>
        </form>
      </div>
    </div>

    <Panel variant="default" padding="none" class="rag-chat__sidebar">
      <header class="rag-chat__sidebar-header">
        <div class="rag-chat__sidebar-heading">
          <h2 class="rag-chat__sidebar-title">{$currentLocale && t('ragChat.conversations')}</h2>
          <IconButton
            size="sm"
            active={conversationSearchOpen}
            label={$currentLocale && t('ragChat.searchConversations')}
            title={$currentLocale && t('ragChat.searchConversations')}
            onclick={toggleConversationSearch}
          >
            <ActionIcon name="search" size={16} />
          </IconButton>
        </div>
        {#if conversationSearchOpen}
          <div class="rag-chat__conversation-search-wrap">
            <SearchBar
              value={conversationQuery}
              placeholder={$currentLocale && t('ragChat.searchConversationsPlaceholder')}
              ariaLabel={$currentLocale && t('ragChat.searchConversations')}
              clearAriaLabel={$currentLocale && t('ragChat.searchClear')}
              emitSearch={false}
              inputRef={(element) => (conversationSearchInput = element)}
              onvaluechange={scheduleConversationSearch}
              onclear={clearConversationSearch}
              onkeydown={(event) => {
                if (event.key === 'Escape') {
                  event.preventDefault()
                  closeConversationSearch()
                }
              }}
            />
          </div>
        {/if}
      </header>

      {#if conversationSearchError}
        <p class="rag-chat__sidebar-empty" role="alert">{conversationSearchError}</p>
      {/if}
      {#if conversationSearchLoading}
        <p class="rag-chat__sidebar-empty" role="status">
          {$currentLocale && t('ragChat.searchingConversations')}
        </p>
      {:else if visibleConversations.length === 0 && conversationQuery.trim()}
        <p class="rag-chat__sidebar-empty">
          {$currentLocale && t('ragChat.noMatchingConversations')}
        </p>
      {:else if visibleConversations.length === 0}
        <p class="rag-chat__sidebar-empty">{$currentLocale && t('ragChat.noConversations')}</p>
      {:else}
        <ul class="rag-chat__conversations">
          {#each visibleConversations as conversation (conversation.id)}
            <li
              class={[
                'rag-chat__conversation',
                {
                  'rag-chat__conversation--active':
                    conversation.id === $ragChat.activeConversationId,
                },
              ]}
            >
              {#if editingConversationId === conversation.id}
                <div class="rag-chat__conversation-title-field">
                  <Input
                    bind:element={conversationTitleInput}
                    size="sm"
                    value={editingConversationTitle}
                    aria-label={$currentLocale && t('ragChat.editConversationName')}
                    error={conversationEditError ?? undefined}
                    disabled={savingConversationId === conversation.id}
                    oninput={(event) => {
                      editingConversationTitle = event.currentTarget.value
                      conversationEditError = null
                    }}
                    onkeydown={(event) => {
                      if (event.isComposing || event.keyCode === 229) return
                      if (event.key === 'Enter') {
                        event.preventDefault()
                        void saveConversationTitle(conversation.id)
                      } else if (event.key === 'Escape') {
                        event.preventDefault()
                        cancelConversationEditing()
                      }
                    }}
                  />
                </div>
              {:else}
                <button
                  type="button"
                  class="rag-chat__conversation-button"
                  aria-current={conversation.id === $ragChat.activeConversationId
                    ? 'true'
                    : undefined}
                  onclick={() => void ragChat.select(conversation.id)}
                >
                  <span class="rag-chat__conversation-title">{conversation.title}</span>
                </button>
              {/if}

              <div class="rag-chat__conversation-meta">
                <span class="rag-chat__conversation-date">
                  {$currentLocale && formatDate(conversation.updatedAt)}
                </span>
                <div class="rag-chat__conversation-actions">
                  <IconButton
                    size="sm"
                    label={$currentLocale && t('ragChat.editConversationName')}
                    title={$currentLocale && t('ragChat.editConversationName')}
                    aria-busy={savingConversationId === conversation.id ? 'true' : undefined}
                    onclick={(event) => startConversationEditing(conversation, event.currentTarget)}
                  >
                    <ActionIcon name="edit" size={14} />
                  </IconButton>
                  <IconButton
                    size="sm"
                    label={$currentLocale && t('ragChat.downloadConversation')}
                    title={$currentLocale && t('ragChat.downloadConversation')}
                    disabled={downloadFeedback[conversation.id] === 'loading'}
                    aria-busy={downloadFeedback[conversation.id] === 'loading' ? 'true' : undefined}
                    onclick={() => void downloadConversation(conversation.id)}
                  >
                    <ActionIcon name="download" size={14} />
                  </IconButton>
                  <IconButton
                    size="sm"
                    label={$currentLocale && t('ragChat.deleteConversation')}
                    title={$currentLocale && t('ragChat.deleteConversation')}
                    onclick={() => {
                      pendingDeleteId = conversation.id
                    }}
                  >
                    <ActionIcon name="delete" size={14} />
                  </IconButton>
                </div>
              </div>
              {#if downloadFeedback[conversation.id] && downloadFeedback[conversation.id] !== 'loading'}
                <span
                  class="rag-chat__action-feedback rag-chat__conversation-action-feedback"
                  role="status"
                >
                  {downloadFeedback[conversation.id] === 'success'
                    ? $currentLocale && t('ragChat.downloadedConversation')
                    : $currentLocale && t('ragChat.downloadConversationError')}
                </span>
              {/if}
            </li>
          {/each}
        </ul>
      {/if}
    </Panel>
  </div>

  {#if openedPassage?.bibliography}
    {#key openedPassage.bibliography.chunkId}
      <PassageReaderDialog
        chunkId={openedPassage.bibliography.chunkId}
        title={openedPassage.itemTitle}
        heading={passageHeading(openedPassage.bibliography, openedPassage.bibliography.location)}
        fallbackSnippet={openedPassage.snippet}
        onclose={() => (openedPassage = null)}
      />
    {/key}
  {/if}

  {#if pendingDeleteId}
    <ConfirmDialog
      title={$currentLocale && t('ragChat.deleteConversationTitle')}
      titleId="rag-chat-delete-conversation-title"
      message={$currentLocale && t('ragChat.deleteConversationMessage')}
      cancelLabel={$currentLocale && t('collections.cancel')}
      confirmLabel={$currentLocale && t('ragChat.confirmDelete')}
      variant="destructive"
      oncancel={() => {
        pendingDeleteId = null
      }}
      onconfirm={handleDeleteConfirm}
    />
  {/if}
</div>

<style>
  .rag-chat {
    height: 100%;
    min-height: 0;
  }

  .rag-chat__header {
    flex-shrink: 0;
  }

  .rag-chat__body {
    display: flex;
    gap: var(--space-3);
    flex: 1;
    min-height: 0;
  }

  .rag-chat__main {
    display: flex;
    flex-direction: column;
    flex: 1;
    min-width: 0;
    min-height: 0;
    container-type: inline-size;
  }

  .rag-chat :global(.rag-chat__sidebar) {
    display: flex;
    flex-direction: column;
    width: 280px;
    flex-shrink: 0;
    min-height: 0;
    overflow: hidden;
  }

  .rag-chat__sidebar-header {
    flex-shrink: 0;
    padding: var(--space-3) var(--space-4);
    border-bottom: 1px solid var(--border-subtle);
  }
  .rag-chat__sidebar-heading {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-2);
  }

  .rag-chat__conversation-search-wrap {
    margin-top: var(--space-2);
  }

  .rag-chat__sidebar-title {
    margin: 0;
    font-size: var(--font-size-xs);
    font-weight: var(--font-weight-medium);
    letter-spacing: var(--letter-spacing-caps);
    text-transform: uppercase;
    color: var(--color-text-muted);
  }

  .rag-chat__sidebar-empty {
    margin: 0;
    padding: var(--space-3);
    color: var(--color-text-secondary);
    font-size: var(--font-size-xs);
  }

  .rag-chat__conversations {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    margin: 0;
    padding: var(--space-2);
    list-style: none;
  }

  .rag-chat__conversation {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
    border: 1px solid transparent;
    border-radius: var(--radius-control);
    transition:
      background-color var(--transition-base),
      border-color var(--transition-base);
  }

  .rag-chat__conversation:hover {
    background: var(--surface-toolbar);
    border-color: var(--border-subtle);
  }

  .rag-chat__conversation--active {
    background: color-mix(in srgb, var(--color-accent) 14%, var(--color-surface-glass));
    border-color: color-mix(in srgb, var(--color-accent) 24%, var(--border-subtle));
  }

  .rag-chat__conversation-button {
    display: flex;
    flex-direction: column;
    width: 100%;
    min-width: 0;
    padding: var(--space-2) var(--space-2) 0;
    border: none;
    background: none;
    cursor: pointer;
    text-align: left;
    font-family: var(--font-ui);
  }

  .rag-chat__conversation-meta {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-2);
    min-width: 0;
    padding: 0 var(--space-2) var(--space-2);
  }

  /* Seats the rename field where the title button sits; Input draws the
     field, its focus ring and its error. */
  .rag-chat__conversation-title-field {
    min-width: 0;
    margin: var(--space-2) var(--space-2) 0;
  }

  .rag-chat__conversation-button:focus-visible {
    outline: none;
    box-shadow: var(--focus-ring);
    border-radius: var(--radius-control);
  }

  .rag-chat__conversation-title {
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
    color: var(--color-text-primary);
    font-size: var(--font-size-sm);
    overflow-wrap: anywhere;
  }

  .rag-chat__conversation-date {
    color: var(--color-text-muted);
    font-size: var(--font-size-xs);
    font-variant-numeric: tabular-nums;
  }

  .rag-chat__message-actions,
  .rag-chat__conversation-actions {
    display: flex;
    align-items: center;
    gap: var(--space-1);
  }

  .rag-chat__message-actions {
    align-self: flex-end;
  }

  .rag-chat__conversation-actions {
    flex-shrink: 0;
    justify-content: flex-end;
    min-width: 0;
    margin: 0;
  }

  .rag-chat__action-feedback {
    color: var(--color-text-secondary);
    font-size: var(--font-size-xs);
  }
  .rag-chat__conversation-action-feedback {
    display: block;
    align-self: stretch;
    min-width: 0;
    margin: 0 var(--space-2) var(--space-2);
    overflow-wrap: anywhere;
    text-align: right;
  }

  .rag-chat__messages {
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: var(--space-2) var(--space-1);
  }

  .rag-chat__empty {
    margin: 0;
  }

  .rag-chat__message-row {
    display: flex;
    width: 100%;
    min-width: 0;
  }

  .rag-chat__message-row--user {
    justify-content: flex-end;
  }

  .rag-chat__message-row--assistant {
    justify-content: flex-start;
  }

  .rag-chat__bubble {
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
    width: 75%;
    min-width: 0;
    box-sizing: border-box;
    padding: var(--space-3) var(--space-4);
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-dialog);
    overflow-wrap: anywhere;
  }

  .rag-chat__bubble--user {
    background: color-mix(in srgb, var(--color-accent) 14%, var(--color-surface-glass));
    border-color: color-mix(in srgb, var(--color-accent) 24%, var(--border-subtle));
  }

  .rag-chat__bubble--assistant {
    background: var(--surface-panel);
  }

  .rag-chat__state-message {
    width: 75%;
    min-width: 0;
    box-sizing: border-box;
    overflow-wrap: anywhere;
  }

  @container (max-width: 640px) {
    .rag-chat__bubble,
    .rag-chat__state-message {
      width: 100%;
    }
  }

  .rag-chat__content {
    margin: 0;
    color: var(--color-text-primary);
    font-size: var(--font-size-sm);
    line-height: var(--line-height-base);
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }

  .rag-chat__markdown {
    white-space: normal;
  }

  .rag-chat__markdown :global(p) {
    margin: 0;
  }

  .rag-chat__markdown :global(p + p),
  .rag-chat__markdown :global(p + ul),
  .rag-chat__markdown :global(p + ol),
  .rag-chat__markdown :global(ul + p),
  .rag-chat__markdown :global(ol + p) {
    margin-top: var(--space-2);
  }

  .rag-chat__markdown :global(ul),
  .rag-chat__markdown :global(ol) {
    margin: 0;
    padding-left: var(--space-4);
  }

  .rag-chat__markdown :global(li) {
    margin-block: var(--space-1);
  }

  .rag-chat__markdown :global(li::marker) {
    color: var(--color-text-muted);
  }

  .rag-chat__markdown :global(strong) {
    font-weight: var(--font-weight-semibold);
  }

  .rag-chat__markdown :global(em) {
    font-style: italic;
  }

  .rag-chat__markdown :global(code) {
    padding: var(--space-0-5) var(--space-1);
    border-radius: var(--radius-control);
    background: var(--surface-toolbar);
    font-family: var(--font-mono);
    font-size: var(--font-size-xs);
  }

  .rag-chat__markdown :global(a) {
    color: var(--color-accent);
    text-decoration: underline;
    text-underline-offset: 0.15em;
  }

  .rag-chat__markdown :global(a:hover) {
    text-decoration-thickness: 2px;
  }

  .rag-chat__markdown :global(h1),
  .rag-chat__markdown :global(h2),
  .rag-chat__markdown :global(h3) {
    margin: var(--space-2) 0 var(--space-1);
    font-weight: var(--font-weight-semibold);
    line-height: var(--line-height-tight);
  }

  .rag-chat__markdown :global(h1) {
    font-size: var(--font-size-md);
  }

  .rag-chat__markdown :global(h2) {
    font-size: var(--font-size-sm);
  }

  .rag-chat__markdown :global(h3) {
    font-size: var(--font-size-xs);
    text-transform: uppercase;
    letter-spacing: var(--letter-spacing-caps);
  }

  .rag-chat__sources {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
    padding-top: var(--space-2);
    border-top: 1px solid var(--border-subtle);
  }

  .rag-chat__sources-title {
    margin: 0;
    font-size: var(--font-size-xs);
    font-weight: var(--font-weight-medium);
    letter-spacing: var(--letter-spacing-caps);
    text-transform: uppercase;
    color: var(--color-text-muted);
  }

  .rag-chat__sources-list {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .rag-chat__source {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
    width: 100%;
    min-width: 0;
    box-sizing: border-box;
    padding: var(--space-2) var(--space-3);
    border: 1px solid transparent;
    border-radius: var(--radius-control);
    background: none;
    cursor: pointer;
    text-align: left;
    font-family: var(--font-ui);
    transition:
      background-color var(--transition-base),
      border-color var(--transition-base);
  }

  .rag-chat__source:hover {
    background: var(--surface-toolbar);
    border-color: var(--border-subtle);
  }

  .rag-chat__source:focus-visible {
    outline: none;
    box-shadow: var(--focus-ring);
  }

  .rag-chat__source-heading {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: var(--space-2);
  }

  .rag-chat__source-ref {
    color: var(--color-accent);
    font-size: var(--font-size-xs);
    font-weight: var(--font-weight-semibold);
  }

  .rag-chat__source-name {
    min-width: 0;
    color: var(--color-text-primary);
    font-size: var(--font-size-sm);
    font-weight: var(--font-weight-medium);
    overflow-wrap: anywhere;
  }

  .rag-chat__source-time {
    color: var(--color-text-muted);
    font-size: var(--font-size-xs);
    font-variant-numeric: tabular-nums;
  }

  .rag-chat__source-snippet {
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
    color: var(--color-text-secondary);
    font-size: var(--font-size-xs);
    overflow-wrap: anywhere;
  }

  .rag-chat__thinking {
    align-self: flex-start;
    margin: 0;
    padding: var(--space-2) var(--space-3);
    border-radius: var(--radius-control);
    background: var(--surface-toolbar);
    color: var(--color-text-secondary);
    font-size: var(--font-size-xs);
  }

  .rag-chat__wait-time {
    margin-inline-start: var(--space-2);
    color: var(--color-text-muted);
    font-variant-numeric: tabular-nums;
  }

  .chat-composer__actions :global(.composer-controls) {
    flex-wrap: nowrap;
  }

  /* The scope row and the composer share one hairline: the row sits inside the
     same band as the input it configures. */
  .rag-chat__composer-area {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
    flex-shrink: 0;
    padding-top: var(--space-2);
    border-top: 1px solid var(--border-subtle);
  }

  .rag-chat__scope {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-2);
  }

  .rag-chat__scope-label {
    color: var(--color-text-muted);
    font-size: var(--font-size-xs);
    font-weight: var(--font-weight-medium);
    letter-spacing: var(--letter-spacing-caps);
    text-transform: uppercase;
  }

  .rag-chat__scope-note {
    margin: 0;
    color: var(--color-text-secondary);
    font-size: var(--font-size-xs);
    overflow-wrap: anywhere;
  }

  .rag-chat__notice {
    margin: 0;
    color: var(--color-text-secondary);
    font-size: var(--font-size-xs);
  }

  /* Which engine answered (`engineUsed`, ENT-004b D3): the same muted
     status line as the bibliography notice, so an auto fallback to local
     reads as what it is instead of looking like the configured route. */
  .rag-chat__engine-note {
    margin: 0;
    color: var(--color-text-muted);
    font-size: var(--font-size-xs);
  }

  .rag-chat__source-scope {
    padding: 0 var(--space-1);
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-control);
    color: var(--color-text-muted);
    font-size: var(--font-size-xs);
  }

  .rag-chat__source-work {
    color: var(--color-text-muted);
    font-size: var(--font-size-xs);
    overflow-wrap: anywhere;
  }

  /* Keyed to this pane's own width, not the window's: in a narrow split pane
     a viewport query never fired, and the 280px conversation list squeezed
     the messages down to a few pixels. */
  @container pane (max-width: 720px) {
    .rag-chat__body {
      flex-direction: column;
    }

    .rag-chat :global(.rag-chat__sidebar) {
      width: 100%;
      max-height: 12rem;
    }
  }
</style>
