<script lang="ts">
  import { fromAction } from 'svelte/attachments'
  import { onDestroy, onMount } from 'svelte'
  import { getCurrentWebview, type DragDropEvent } from '@tauri-apps/api/webview'
  import {
    ActionIcon,
    Button,
    ConfirmDialog,
    IconButton,
    Input,
    Panel,
    StatusBadge,
    WritingEditor,
    outlineDepth,
    outlineFromDocument,
  } from '@entropia/ui'
  import type { CanonicalDocument, StatusBadgeVariant } from '@entropia/ui'
  import type { SuggestionRow } from '$lib/writing-agent'
  import { apiKeyState, settingsGet, settingsSet, SETTINGS_KEYS } from '$lib/settings'
  // Shared with the exporter on purpose: two copies of this mapping would let
  // the manuscript on screen and the exported file cite the same works
  // differently, with nothing reporting it.
  import { clusterOf } from '$lib/citation-clusters'
  import { plainTextOf } from '$lib/note-text'
  import { readPageText } from '$lib/page-text'
  import { getAssetUrl } from '$lib/file-import'
  import { pickWritingImage } from '$lib/writing-image-picker'
  import { handleWritingImageDrop } from '$lib/writing-image-drop'
  import { importWritingImage } from '$lib/writing-images'
  import { imageSize } from '$lib/image-dimensions'
  import WritingDownloadMenu from './WritingDownloadMenu.svelte'
  import WritingTrash from './WritingTrash.svelte'
  import WritingShareMenu, { type ShareMode } from './WritingShareMenu.svelte'
  import WritingSharePanel from './WritingSharePanel.svelte'
  import WritingHistoryPanel from './WritingHistoryPanel.svelte'
  import { articleHtml, listWritingShares } from '$lib/writing-publish'
  import WritingExportNotice from './WritingExportNotice.svelte'
  import {
    exportPreferences,
    loadExportPreferences,
    setExportPreferences,
  } from '$lib/export-preferences'
  import type { ExportFormat } from '$lib/export-fidelity'
  import { downloadExport, type DownloadOutcome } from '$lib/writing-export'
  import {
    ResizeHandle,
    EDITOR_MIN_WIDTH,
    OUTLINE_BOUNDS,
    RESEARCH_BOUNDS,
    readPanelWidth,
  } from '@entropia/ui'
  import { formatDateTime, t } from '$lib/i18n'
  import { writingLayout, watchPaneWidth } from '$lib/writing-layout'
  import { writingEditorLabels } from '$lib/writing-editor-labels'
  import { appendLog, type AppLogLevel } from '$lib/logs'
  import { transcribeDictation } from '$lib/transcription'
  import type { View } from '$lib/navigation'
  import { getNavigation, getPaneId } from '$lib/pane-context'
  import { workspace } from '$lib/workspace'
  import { dictationHelp } from '$lib/dictation-help'
  import { resolveDropPaneId } from '$lib/pane-drop-target'
  import { currentPaneRects } from '$lib/pane-rects'
  import {
    loadWritingSyncNotices,
    selectWritingSyncNotices,
    writing,
    type SaveStatus,
    type WritingDocumentRow,
    type WritingSyncNoticeView,
  } from '$lib/writing'
  import { getStore } from '$lib/db'
  import { syncAndWait, syncStore } from '$lib/sync-store'
  import { describeSyncError, syncGetAuto, type SyncState } from '$lib/sync'
  import { createSyncCompletedWatcher } from '$lib/writing-sync-refresh'
  import { resolveCitationTarget, type CitationTarget } from '$lib/citation-target'
  import { writingNotes } from '$lib/writing-notes'
  import { resolveNoteLink, type NoteLinkState } from '$lib/note-link'
  import type {
    CitationDraft,
    CitationEditSession,
    CitationWork,
  } from './WritingCitationEditor.svelte'
  import { DEFAULT_STYLE, isCslError, renderDocument } from '$lib/writing-csl'
  import { tooltip, worksOf } from '@entropia/ui'
  import WritingResearchPanel, { type ResearchTab } from './WritingResearchPanel.svelte'

  const navigation = getNavigation()
  const paneId = getPaneId()

  const store = writing
  let snapshot = $state(store.snapshot)
  const unsubscribe = store.subscribe((value) => {
    snapshot = value
  })

  // `subscribe` fires synchronously, so this is populated before first use.
  let navSnapshot = $state<{ current: View; canGoBack: boolean } | null>(null)
  const unsubscribeNav = navigation.subscribe((value) => {
    navSnapshot = value
  })

  /**
   * The one place the store's open document is decided.
   *
   * Every route into this section — a card, the Back button, the section
   * crumb, the top-bar icon — changes navigation and nothing else. This
   * reconciles the store to it. Anything that also mutated the store directly
   * would race against this and lose.
   */
  let reconciling = false
  $effect(() => {
    const view = navSnapshot?.current
    const requested = view?.name === 'writing' ? (view.documentId ?? null) : null
    const openId = snapshot.open?.id ?? null
    if (!snapshot.ready || reconciling) return
    if (requested === openId) return

    reconciling = true
    void (async () => {
      try {
        if (requested) {
          // A different document may be open and dirty — a Home pane
          // redirecting "new document"/a recent writing row to this owner
          // tab reaches here with `requested !== openId` too. `openDocument`
          // cancels the autosave timer and replaces `content` outright, so
          // an edit younger than the journal debounce would otherwise be
          // lost with no save in flight to catch it. `flush()` is a no-op
          // when nothing is open or nothing is pending.
          if (openId) await store.flush()
          await store.openDocument(requested)
        } else {
          // Same hazard on the way back to the list: `closeDocument` also
          // cancels the timer and drops `content`, and the section crumb or
          // the pane's Back reach here without the in-view back button's
          // own flush.
          if (openId) await store.flush()
          store.closeDocument()
          await store.listDocuments()
        }
      } finally {
        reconciling = false
      }
    })()
  })

  /**
   * Whether the agent can be asked anything at all (§14.1).
   *
   * One question, answered from the settings: is there a credential. Anything
   * more — whether the model is reachable, whether it has quota — cannot be
   * known without spending a request, and guessing would mean offering actions
   * that fail once the writer has already chosen a passage.
   */
  let hasChatModel = $state(false)

  /**
   * Whether corpus retrieval can run, for §14.1's four evidence actions.
   *
   * The same credential, and that is the whole of it: G9's limit is that
   * `ClienteEmbeddings` and `ClienteRerank` are concrete types bound to
   * OpenRouter, so the *provider* cannot be swapped the way the chat model's
   * can — not that retrieval is unavailable. With the credential present it
   * runs, which is the same path Chat/RAG already takes.
   *
   * It was left hardcoded false when the panel was first wired, so the four
   * actions sat greyed out on machines where retrieval worked.
   */
  const hasRetrieval = $derived(hasChatModel)

  // `onMount` awaits the store and the settings before it subscribes, and
  // `onDragDropEvent` settles only after several IPC round-trips while Rust
  // already delivers events. A view destroyed in either window must neither
  // subscribe late nor keep a handler bound to its dead editor (drop-dup fix).
  let destroyed = false

  /** The sync-completion refresh; created per mount, released on destroy. */
  let unsubscribeSync: (() => void) | null = null

  /** Documents shared with another account, marked in the list (T-33). */
  let sharedIds = $state(new Set<string>())

  /** The sync button here mirrors «Sincronizar ahora» in Settings. */
  let syncState = $state<SyncState>(syncStore.status.state)
  let syncing = $state(false)
  let syncError = $state<string | null>(null)
  let unsubscribeSyncState: (() => void) | null = null
  /** Settings › Sincronización › «Sincronizar automáticamente», read on mount. */
  let autoSync = $state(false)

  /** Pause after a save before sending it, so a burst of typing goes once. */
  const PUSH_DELAY_MS = 5_000
  /** How often an open Escritura looks for the other side's changes. */
  const PULL_EVERY_MS = 30_000

  /**
   * Sends local changes and brings the other side's. Flushes first, like the
   * Settings button (W-GUARD1), then waits for the pass to actually run —
   * `sync_now` only queues it. The list refresh is the completion watcher's;
   * the open manuscript takes the new content in place.
   */
  async function syncHere() {
    if (syncing) return
    syncing = true
    syncError = null
    try {
      await store.flush()
      await syncAndWait()
      await store.refreshOpen()
    } catch (error) {
      syncError = describeSyncError(error)
    } finally {
      syncing = false
    }
  }

  const autoOn = $derived(autoSync && syncState !== 'disabled')

  // Pull: every so often, unless something local is in flight.
  $effect(() => {
    if (!autoOn) return
    const timer = setInterval(() => {
      if (!syncing && snapshot.status === 'saved') void syncHere()
    }, PULL_EVERY_MS)
    return () => clearInterval(timer)
  })

  // Push: a local save ends in saving -> saved; a pass that brought the other
  // side's content goes saved -> saved and must not echo back as a push.
  let lastStatus: string = 'saved'
  let pushTimer: ReturnType<typeof setTimeout> | undefined
  $effect(() => {
    const status = snapshot.status
    const was = lastStatus
    lastStatus = status
    if (!autoOn || was !== 'saving' || status !== 'saved') return
    clearTimeout(pushTimer)
    pushTimer = setTimeout(() => void syncHere(), PUSH_DELAY_MS)
  })

  onMount(async () => {
    // Idempotent: the store memoizes its own bootstrap + listener attach.
    void syncStore.initialize()
    // Best effort: without sync or on an older server nothing is marked.
    listWritingShares()
      .then((shares) => (sharedIds = new Set((shares ?? []).map((s) => s.document_id))))
      .catch(() => {})

    // The sync store pushes its current snapshot synchronously to a fresh
    // subscriber, so the watcher's first snapshot is a baseline, not a
    // change: only a completed sync pass (a new `last_sync_at`) re-reads the
    // manuscript list and its notices, never an intermediate status tick
    // (e.g. idle -> syncing). The watcher is created here so each mount
    // starts a fresh guard.
    unsubscribeSync = syncStore.subscribe(
      createSyncCompletedWatcher(() => {
        if (destroyed) return
        // Refreshing behind an open manuscript is safe: `listDocuments`
        // patches `documents`/`loading`/`error` onto the snapshot (writing.ts
        // `#set` merges patches) and never touches `open`/`content`, so the
        // list and the notices move while the editor stays exactly as it is.
        void store.listDocuments()
        void refreshSyncNotices()
      })
    )
    unsubscribeSyncState = syncStore.subscribe((status) => (syncState = status.state))
    syncGetAuto()
      .then((auto) => (autoSync = auto.enabled))
      .catch(() => {})

    // Only the gate and the list. Which document is open is the effect's
    // business, including on a remount that arrives with one still held: the
    // store is a module singleton and outlives this view.
    if (await store.init()) await store.listDocuments()
    await Promise.all([loadPanelWidths(), loadExportPreferences(), refreshSyncNotices()])
    try {
      // A key switched off in Configuración counts as none.
      hasChatModel = (await apiKeyState(SETTINGS_KEYS.OPENROUTER_API_KEY)) === 'usable'
    } catch {
      // A settings read that failed is not a credential. The panel says the
      // agent is unavailable, and writing by hand carries on untouched.
      hasChatModel = false
    }
    if (destroyed) return

    getCurrentWebview()
      .onDragDropEvent((event: { payload: DragDropEvent }) => {
        if (destroyed) return
        void handleDragDropEvent(event)
      })
      .then((unlisten: () => void) => {
        if (destroyed) unlisten()
        else unlistenDragDrop = unlisten
      })
  })

  onDestroy(() => {
    destroyed = true
    unsubscribe()
    unsubscribeNav()
    unsubscribeSync?.()
    unsubscribeSyncState?.()
    clearTimeout(pushTimer)
    unlistenDragDrop?.()
    // Persist whatever is pending. The document stays open in the store on
    // purpose: navigating away and back should return to it, and onMount
    // reconciles against navigation. The timer is not released here: flush
    // already cancelled the one it found, and by the time it settles a newer
    // view (split toggle, tab switch, hand-off) may have armed its own.
    void store.flush()
  })

  const STATUS_LABEL: Record<SaveStatus, string> = {
    saved: 'writing.status.saved',
    saving: 'writing.status.saving',
    pending: 'writing.status.pending',
    error: 'writing.status.error',
    'recovery-available': 'writing.status.recovery',
  }

  function statusVariant(status: SaveStatus): StatusBadgeVariant {
    if (status === 'saved') return 'success'
    if (status === 'error') return 'danger'
    if (status === 'pending' || status === 'recovery-available') return 'warning'
    return 'neutral'
  }

  async function createDocument() {
    const id = await store.createDocument(t('writing.newDocumentTitle'))
    if (id) open(id)
  }

  /**
   * Opening is a navigation, nothing else.
   *
   * The reconciling effect below owns the store: if this also called
   * `openDocument` the two would race — the store would change first, the
   * effect would see a route with no document yet and close it again.
   *
   * Pushed, not replaced: the list has to stay in history so the shell's Back
   * button returns to it instead of leaving the section entirely.
   */
  function open(id: string) {
    editingCitation = null
    exportOutcome = null
    navigation.navigate({
      name: 'writing',
      documentId: id,
      documentTitle: documents.find((d) => d.id === id)?.title ?? null,
    })
  }

  async function backToList() {
    editingCitation = null
    exportOutcome = null
    await store.flush()
    // The list re-reads the sync state on its way back: autosave may have
    // queued work while the manuscript was open.
    await refreshSyncNotices()
    if (navigationCanGoBack()) {
      navigation.back()
    } else {
      // No history to pop (the document is the root screen): there is
      // nothing to return to but the list, so replace rather than push.
      navigation.replace({ name: 'writing', documentId: null, documentTitle: null })
    }
  }

  function navigationCanGoBack(): boolean {
    return navSnapshot?.canGoBack ?? false
  }

  async function commitTitle(value: string) {
    const current = snapshot.open
    if (!current || value.trim() === current.title) return
    await store.renameDocument(current.id, value)
    // A rename is a title update on the same screen, not a new one to
    // return to: replace, not push.
    navigation.replace({
      name: 'writing',
      documentId: current.id,
      documentTitle: snapshot.open?.title ?? null,
    })
  }

  function onTitleKeydown(event: KeyboardEvent & { currentTarget: HTMLInputElement }) {
    if (event.key === 'Enter') {
      event.preventDefault()
      event.currentTarget.blur()
    }
    if (event.key === 'Escape') {
      event.currentTarget.value = snapshot.open?.title ?? ''
      event.currentTarget.blur()
    }
  }

  function onEditorChange(next: CanonicalDocument) {
    store.applyEdit(next)
  }

  /**
   * The editor's strings, dictation included, in the current language.
   * Derived, so the toolbar follows a change of language while the manuscript
   * stays open: nothing remounts the view when the language changes.
   */
  const editorLabels = $derived(writingEditorLabels())

  function logDictation(level: AppLogLevel, message: string) {
    void appendLog(level, 'dictation', message).catch((error) => {
      console.error('[WritingView] Failed to append dictation diagnostic log:', error)
    })
  }

  /**
   * The toolbar's picker. The dialog, the import and the size read all live
   * in writing-image-picker.ts, unit-testable against the mocked Tauri seam
   * the same way transcription.ts is; this is only the wiring, exactly like
   * `ondictate={transcribeDictation}` above.
   */
  async function insertWritingImageFromPicker() {
    const attrs = await pickWritingImage()
    if (attrs) editorRef?.insertImage(attrs)
  }

  /**
   * An OS file drag never reaches WritingEditor's own paste/drop plugin —
   * Tauri v2's `dragDropEnabled` (on by default, and left on: turning it off
   * would break CollectionView's own working file drop, which relies on the
   * same default) suppresses the webview's HTML5 drop and re-emits the drag
   * as this event instead, carrying file *paths*, never `File` objects
   * (extensions.ts's removed `handleDrop` has the full account). This is
   * that event, scoped to the manuscript the same way CollectionView scopes
   * its own: registered once for the view's lifetime, deciding what to do
   * at call time from whatever is actually open.
   *
   * The decision itself — is a document open, did the drop land on the
   * manuscript surface, where does it land — is `handleWritingImageDrop`
   * (writing-image-drop.ts), kept out of this component for the same reason
   * the toolbar picker is: a plain function is unit-testable, this view
   * wired to the store and to Tauri is not.
   */
  let unlistenDragDrop: (() => void) | null = null

  async function handleDragDropEvent(event: { payload: DragDropEvent }) {
    if (event.payload.type !== 'drop') return
    // Tauri's drag-drop event is webview-wide: every mounted pane's
    // WritingView receives every drop. Attribute it to the pane whose rect
    // actually contains the drop position, falling back to the active pane
    // (spec, Hazards) — otherwise a drop over one pane could import an
    // image into the manuscript open in the other.
    if (
      resolveDropPaneId(
        event.payload.position,
        currentPaneRects(),
        workspace.activeTabId,
        window.devicePixelRatio || 1
      ) !== paneId
    ) {
      return
    }
    await handleWritingImageDrop(
      editorRef ?? null,
      event.payload.paths,
      event.payload.position,
      window.devicePixelRatio || 1
    )
  }

  /**
   * The bytes-to-attrs adapter the paste/drop plugin calls (Task 7). Same two
   * steps as the picker above — import into managed storage, then read the
   * intrinsic size — just entered from a `ClipboardEvent`/`DataTransfer`
   * instead of a file dialog. No second storage path: both call
   * `importWritingImage` in writing-images.ts.
   *
   * `width` is always null and `height` is `number | null` — exactly
   * `pickWritingImage`'s own shape (I4: this used to answer an undecodable
   * size with `0` for width while the picker answered `null` for the
   * identical failure, and unconditionally carried the intrinsic pixel width
   * besides, which C1 established is not "the author's chosen width" the
   * schema's `width` attribute means. Both entry-path adapters report the
   * same thing the same way now: an image arrives with no chosen width, and
   * `height` only for the aspect-ratio math a resize later preserves).
   */
  async function importWritingImageBytes(
    bytes: Uint8Array
  ): Promise<{ path: string; width: number | null; height: number | null } | null> {
    const imported = await importWritingImage(bytes)
    if (!imported) return null
    const size = imageSize(bytes)
    return { path: imported.path, width: null, height: size?.height ?? null }
  }

  function formatDate(ms: number): string {
    return formatDateTime(ms)
  }

  let editorRef = $state<
    | {
        goToPosition: (position: number) => void
        renameOutlineSection: (childIndex: number, title: string) => boolean
        deleteOutlineSection: (childIndex: number) => boolean
        moveOutlineSection: (childIndex: number, direction: 1 | -1) => boolean
        addSectionAfter: (childIndex: number, title?: string) => boolean
        weighSection: (childIndex: number) => { words: number; headings: number }
        insertCitation: (attrs: Record<string, unknown>) => string | null
        insertImage: (
          attrs: {
            src: string
            alt?: string | null
            title?: string | null
            width?: number | null
            height?: number | null
            align?: 'left' | 'center' | 'right'
          },
          at?: number
        ) => boolean
        containsPoint: (x: number, y: number) => boolean
        posAtCoords: (x: number, y: number) => number | null
        selectedText: () => string
        selectedCitations: () => number
        insertNoteText: (text: string) => boolean
        insertNoteLink: (attrs: Record<string, unknown>) => string | null
        insertZoteroCitation: (attrs: Record<string, unknown>) => string | null
        zoteroCitations: () => { id: string; attrs: Record<string, unknown> }[]
        updateZoteroCitation: (id: string, attrs: Record<string, unknown>) => boolean
        passageStillThere: (passage: string) => boolean
        replaceWithSuggestion: (passage: string, proposal: string) => boolean
        insertSuggestionBelow: (passage: string, proposal: string) => boolean
      }
    | undefined
  >(undefined)

  /**
   * Following a note link back to its note (§13).
   *
   * Two things happen, in this order. First the link is checked against the
   * note as it stands now, because a writer about to read a note should be
   * told if it no longer says what their manuscript quotes. Then the item is
   * opened with that note showing.
   *
   * The manuscript is never touched. §13 forbids a diverged note overwriting
   * the article, and §13.1 forbids a deleted one removing the text or the
   * snapshot — so the new text is *shown*, never applied.
   */
  let noteNotice = $state<{ state: NoteLinkState; attrs: Record<string, unknown> } | null>(null)

  /**
   * Exporting (§17): the download button asks for a format and exports at
   * once, with the preferences set in the Export tab. What the export has to
   * say stays under the bar until dismissed, since the menu that started it
   * has already closed. A cancelled file dialog says nothing.
   */
  let downloading = $state(false)
  let exportOutcome = $state<Exclude<DownloadOutcome, { kind: 'cancelled' }> | null>(null)

  let shareMode = $state<ShareMode | null>(null)
  let historyPanelOpen = $state(false)

  /** What "Enviar a hlab.com.ar" sends: what is on screen, as in `download`. */
  function currentArticleHtml(): Promise<string> {
    const content = snapshot.content
    if (!content) return Promise.reject(new Error(t('writing.untitled')))
    return articleHtml(
      content.doc,
      $exportPreferences,
      DEFAULT_STYLE,
      t('writing.exportBibliography'),
      t('writing.exportSources')
    )
  }

  async function download(format: ExportFormat) {
    // Reads `snapshot.content`, which every keystroke already updates, so the
    // export is of what is on screen rather than of the last save.
    const content = snapshot.content
    if (!content || downloading) return
    downloading = true
    exportOutcome = null
    try {
      const outcome = await downloadExport(content.doc, format, $exportPreferences, {
        title: openDocument?.title ?? '',
        fileName: openDocument?.title || t('writing.untitled'),
        style: DEFAULT_STYLE,
        bibliographyHeading: t('writing.exportBibliography'),
        sourcesHeading: t('writing.exportSources'),
      })
      exportOutcome = outcome.kind === 'cancelled' ? null : outcome
    } finally {
      downloading = false
    }
  }

  /**
   * How wide each side panel is (§18: "paneles redimensionables y plegables").
   *
   * Folding was already a button; this is the other half. It matters most at the
   * sizes the window actually reaches — 900px is its floor and the zoom ceiling
   * is 125%, which leaves about 720 CSS pixels for three columns — because that
   * is where the manuscript ends up narrower than the panels beside it. Fixed
   * widths made that the layout's decision; now it is the writer's.
   *
   * Persisted, because a width someone chose and has to choose again every
   * session is not a setting, it is a chore.
   */
  let outlineWidth = $state(OUTLINE_BOUNDS.initial)
  let researchWidth = $state(RESEARCH_BOUNDS.initial)

  async function loadPanelWidths() {
    try {
      const [outline, research] = await Promise.all([
        settingsGet(SETTINGS_KEYS.WRITING_OUTLINE_WIDTH),
        settingsGet(SETTINGS_KEYS.WRITING_RESEARCH_WIDTH),
      ])
      outlineWidth = readPanelWidth(outline, OUTLINE_BOUNDS)
      researchWidth = readPanelWidth(research, RESEARCH_BOUNDS)
    } catch {
      // A settings read that failed is not a reason to show no panels. They
      // open at their usual width and the session works as it always did.
    }
  }

  function persistWidth(key: string, width: number) {
    // Not awaited: the panel has already moved, and a write that loses a race
    // with the next drag costs a remembered width, not the width on screen.
    void settingsSet(key, String(width)).catch(() => {})
  }

  async function followNoteLink(attrs: Record<string, unknown>) {
    const noteId = readString(attrs.noteId)
    const today = noteId ? await writingNotes.readNote(noteId) : { exists: false, content: null }

    const state = await resolveNoteLink(
      {
        noteId,
        contentSnapshot: readString(attrs.contentSnapshot),
        contentHash: readString(attrs.contentHash),
      },
      today
    )

    if (state.integrity !== 'valid') noteNotice = { state, attrs }
    // A note that is gone has nowhere to take the writer, so the notice is all
    // there is. Every other outcome still opens it.
    if (state.integrity === 'source_missing') return

    const itemId = readString(attrs.itemId)
    if (!itemId || !noteId) return
    const item = await getStore().items.findById(itemId)
    if (!item) return

    await store.flush()
    navigation.navigate({
      name: 'item',
      collectionId: item.collectionId,
      collectionName: '',
      itemId,
      itemTitle: item.title,
      noteId,
    })
  }

  /**
   * The citation being adjusted, held by identity rather than by position.
   *
   * A position would be stale the moment anything above it changed, and the
   * panel stays open while the writer keeps typing.
   */
  let editingCitation = $state<CitationEditSession | null>(null)

  function citationIdentity(
    item: Record<string, unknown>
  ): Partial<
    Pick<
      CitationWork,
      'sourceOrigin' | 'sourceInstanceId' | 'libraryType' | 'libraryId' | 'itemVersion'
    >
  > {
    const identity: Partial<
      Pick<
        CitationWork,
        'sourceOrigin' | 'sourceInstanceId' | 'libraryType' | 'libraryId' | 'itemVersion'
      >
    > = {}
    if (typeof item.sourceOrigin === 'string') identity.sourceOrigin = item.sourceOrigin
    if (item.sourceInstanceId === null || typeof item.sourceInstanceId === 'string') {
      identity.sourceInstanceId = item.sourceInstanceId
    }
    if (typeof item.libraryType === 'string') identity.libraryType = item.libraryType
    if (typeof item.libraryId === 'string') identity.libraryId = item.libraryId
    if (item.itemVersion === null || typeof item.itemVersion === 'number') {
      identity.itemVersion = item.itemVersion
    }
    return identity
  }

  /** The cluster's works, in a shape the dialog can edit one by one. */
  function citationItems(attrs: Record<string, unknown>) {
    return worksOf({ attrs }).map((raw) => {
      const item = (raw ?? {}) as Record<string, unknown>
      return {
        ...citationIdentity(item),
        itemKey: readString(item.itemKey) ?? '',
        title: readString((item.metadataTitle ?? '') as string) ?? '',
        snapshot:
          typeof item.metadataSnapshot === 'string'
            ? item.metadataSnapshot
            : JSON.stringify(item.metadataSnapshot ?? {}),
        locator: readString(item.locator) ?? '',
        locatorType: readString(item.locatorType) ?? 'page',
        suppressAuthor: item.suppressAuthor === true,
      }
    })
  }

  function citationAffixes(attrs: Record<string, unknown>) {
    return {
      prefix: readString(attrs.prefix) ?? '',
      suffix: readString(attrs.suffix) ?? '',
    }
  }

  function openCitationEditor(id: string, attrs: Record<string, unknown>) {
    editingCitation = {
      id,
      items: citationItems(attrs),
      affixes: citationAffixes(attrs),
    }
    researchTab = 'zotero'
    researchOpen = true
    writePanelPreference(RESEARCH_PREFERENCE, true)
  }

  function changeCitationDraft(draft: CitationDraft) {
    if (!editingCitation) return
    editingCitation = { id: editingCitation.id, ...draft }
  }

  function applyCitation(attrs: Record<string, unknown>) {
    if (!editingCitation) return
    editorRef?.updateZoteroCitation(editingCitation.id, attrs)
    editingCitation = null
    void renderAllCitations()
  }

  /**
   * Renders every citation in the manuscript, together (§11.5, §11.6).
   *
   * Together is not an optimisation, it is the requirement. Disambiguation is a
   * property of the document — which of two works by one author in one year
   * reads `2015a` depends on all the others — so a citation rendered on its own
   * can only ever say `2015`, twice.
   *
   * It is also what a change of style means: each citation's text is derived
   * from its stored CSL data, so re-deriving is the whole operation. Had the
   * rendering been the stored truth, the old strings would simply stay.
   */
  let renderingCitations = false
  let rerenderCitations = false
  async function renderAllCitations() {
    // Coalesce overlapping requests into one fresh pass after the active one.
    // Dropping them would let an older response overwrite newly applied CSL data.
    if (renderingCitations) {
      rerenderCitations = true
      return
    }
    const citations = editorRef?.zoteroCitations() ?? []
    if (citations.length === 0) return

    renderingCitations = true
    try {
      const rendered = await renderDocument(
        citations.map((citation) => clusterOf(citation.attrs)),
        DEFAULT_STYLE
      )
      // A manuscript that will not render keeps whatever it was showing.
      // Blanking it would turn a style problem into a document that looks
      // damaged.
      if (isCslError(rendered)) return
      citations.forEach((citation, index) => {
        const text = rendered[index]?.text
        if (text) editorRef?.updateZoteroCitation(citation.id, { renderedText: text })
      })
    } finally {
      renderingCitations = false
      if (rerenderCitations) {
        rerenderCitations = false
        void renderAllCitations()
      }
    }
  }

  /**
   * Puts a bibliographic citation in and records where it came from (§11.5).
   *
   * The snapshot travels on the node, which is what lets §11.3 render the
   * citation with Zotero closed and what survives the work being deleted from
   * the library.
   */
  function citeZotero(attrs: Record<string, unknown>): string | null {
    const citationNodeId = editorRef?.insertZoteroCitation(attrs) ?? null
    if (!citationNodeId) return null
    store.queueProvenance({
      id: crypto.randomUUID(),
      origin_type: 'zotero',
      operation_type: 'insert',
      range_anchor_json: JSON.stringify({ citationNodeId }),
      source_reference_json: JSON.stringify({ itemKey: attrs.itemKey ?? null }),
      model_provider: null,
      model_name: null,
    })
    const inserted = editorRef?.zoteroCitations().find((citation) => citation.id === citationNodeId)
    openCitationEditor(citationNodeId, inserted?.attrs ?? attrs)
    // Adding a work can change how every citation in the manuscript reads.
    void renderAllCitations()
    return citationNodeId
  }

  function editCitation(attrs: Record<string, unknown>) {
    const id = typeof attrs.citationNodeId === 'string' ? attrs.citationNodeId : null
    if (id) openCitationEditor(id, attrs)
  }

  /**
   * The two ways a note can enter the manuscript (§13).
   *
   * Copying records no provenance event, and that is not an oversight: the
   * text becomes the writer's own and has no relationship to the note. Linking
   * records one, because a link is a live relationship that can later diverge.
   */
  function copyNoteText(text: string): boolean {
    return editorRef?.insertNoteText(text) ?? false
  }

  /**
   * Putting an accepted agent proposal into the manuscript (§14.2, §14.5).
   *
   * The order matters and is not interchangeable. The backend has already
   * decided that this acceptance is the one that applies — a second click
   * arrives here with nothing to apply — so by the time this runs the record
   * says the suggestion is resolved. What is left is to write the text and to
   * record where it came from.
   *
   * The provenance event is what §14.5 asks for: a reader of the manuscript
   * should be able to ask which passages were written with the agent, with
   * which model, and on what evidence. So the event carries the provider, the
   * model and the suggestion's identity, and `source_reference_json` points at
   * the suggestion row rather than copying its evidence — the row is the
   * record, and two copies of it would eventually disagree.
   *
   * If the text could not be written — the target moved between the check and
   * the write — no event is recorded. A provenance log that claims an edit that
   * never happened is worse than none.
   */
  function applySuggestion(suggestion: SuggestionRow, text: string, below: boolean) {
    const passage = suggestion.original_text ?? ''
    const written = below
      ? (editorRef?.insertSuggestionBelow(passage, text) ?? false)
      : (editorRef?.replaceWithSuggestion(passage, text) ?? false)
    if (!written) return

    store.queueProvenance({
      id: crypto.randomUUID(),
      origin_type: 'agent',
      operation_type: below ? 'insert' : 'replace',
      range_anchor_json: suggestion.selection_anchor_json,
      source_reference_json: JSON.stringify({
        suggestionId: suggestion.id,
        actionType: suggestion.action_type,
        sourceRevision: suggestion.source_revision,
      }),
      model_provider: suggestion.provider,
      model_name: suggestion.model,
    })
  }

  function linkNote(attrs: Record<string, unknown>): string | null {
    const noteLinkNodeId = editorRef?.insertNoteLink(attrs) ?? null
    if (!noteLinkNodeId) return null
    store.queueProvenance({
      id: crypto.randomUUID(),
      origin_type: 'note',
      operation_type: 'insert',
      range_anchor_json: JSON.stringify({ noteLinkNodeId }),
      source_reference_json: JSON.stringify({
        noteId: attrs.noteId ?? null,
        itemId: attrs.itemId ?? null,
        contentHash: attrs.contentHash ?? null,
      }),
      model_provider: null,
      model_name: null,
    })
    return noteLinkNodeId
  }

  /**
   * Following a citation back to its source (§10.2).
   *
   * The five steps in order: resolve the asset, open the viewer, go to the
   * page, highlight the range, and — when the anchor no longer resolves — show
   * the fragment and the metadata the citation recorded instead.
   *
   * Nothing here ever removes or rewrites the citation. §10.3 is explicit that
   * a citation outlives its source, which is why its corpus ids are snapshots
   * with no foreign key behind them.
   */
  let sourceNotice = $state<{ target: CitationTarget; attrs: Record<string, unknown> } | null>(null)

  function readString(value: unknown): string | null {
    return typeof value === 'string' && value.length > 0 ? value : null
  }

  function readNumber(value: unknown): number | null {
    return typeof value === 'number' && Number.isFinite(value) ? value : null
  }

  async function followCitation(attrs: Record<string, unknown>) {
    const assetId = readString(attrs.assetId)
    const store$ = getStore()

    let assetExists = false
    let extractedText: string | null = null
    if (assetId) {
      const asset = await store$.assets.findById(assetId)
      assetExists = asset !== null
      if (assetExists) {
        // The same text the Corpus tab quoted from, OCR or transcription.
        extractedText = await readPageText(store$, assetId)
      }
    }

    const target = await resolveCitationTarget(
      {
        assetId,
        pageNumber: readNumber(attrs.pageNumber),
        startChar: readNumber(attrs.startChar),
        endChar: readNumber(attrs.endChar),
        quotedText: readString(attrs.quotedText),
        sourceTextHash: readString(attrs.sourceTextHash),
      },
      { assetExists, extractedText }
    )

    // A source that is gone, or one that no longer says what was cited, is
    // reported rather than navigated to: opening a page to show the wrong
    // sentence is worse than saying so.
    if (!target.canOpen || target.integrity !== 'valid') {
      sourceNotice = { target, attrs }
      if (!target.canOpen) return
    }

    const itemId = readString(attrs.itemId)
    const collectionId = readString(attrs.collectionId)
    if (!itemId || !collectionId || !target.assetId) return
    const item = await store$.items.findById(itemId)
    if (!item) return

    await store.flush()
    navigation.navigate({
      name: 'item',
      collectionId,
      collectionName: '',
      itemId,
      itemTitle: item.title,
      assetId: target.assetId,
      citationRange:
        target.canHighlight && target.start !== null && target.end !== null
          ? {
              start: target.start,
              end: target.end,
              text: readString(attrs.quotedText) ?? '',
            }
          : null,
    })
  }

  /**
   * Puts a corpus citation in the manuscript and records where it came from.
   *
   * The node and the provenance event are raised together but committed
   * together too: the event only waits in the store until the save that carries
   * the edit commits both in one transaction (§8.4, §10.1). Nothing is written
   * here, so a failure leaves the draft and the error rather than a half-
   * confirmed citation.
   *
   * The range anchor stores the citation's identity, not a document position.
   * Spike S2 measured that a persisted `{from, to}` points at a different
   * paragraph after a reload, while identity resolves correctly.
   */
  function insertCorpusCitation(attrs: Record<string, unknown>): string | null {
    const citationNodeId = editorRef?.insertCitation(attrs) ?? null
    if (!citationNodeId) return null
    store.queueProvenance({
      id: crypto.randomUUID(),
      origin_type: 'corpus',
      // The operation is an insertion; that it came from the corpus is what
      // `origin_type` says. Both are constrained by a CHECK in the migration.
      operation_type: 'insert',
      range_anchor_json: JSON.stringify({ citationNodeId }),
      source_reference_json: JSON.stringify({
        collectionId: attrs.collectionId ?? null,
        itemId: attrs.itemId ?? null,
        assetId: attrs.assetId ?? null,
        pageNumber: attrs.pageNumber ?? null,
        startChar: attrs.startChar ?? null,
        endChar: attrs.endChar ?? null,
        sourceTextHash: attrs.sourceTextHash ?? null,
      }),
      model_provider: null,
      model_name: null,
    })
    return citationNodeId
  }

  /**
   * The section a delete was asked for, held until it is confirmed.
   *
   * Moves and renames are not confirmed: they are visible the instant they
   * happen, so a mistake announces itself. A delete does the opposite — the
   * outline closes over the gap and the writing continues, and by the time the
   * loss is noticed the undo history has moved on and autosave has persisted
   * it. This is the one that needs asking.
   */
  let pendingSectionDelete = $state<{ title: string; childIndex: number } | null>(null)
  let pendingSectionWeight = $state({ words: 0, headings: 0 })

  function askDeleteSection(childIndex: number, title: string) {
    pendingSectionWeight = editorRef?.weighSection(childIndex) ?? { words: 0, headings: 0 }
    pendingSectionDelete = { childIndex, title }
  }

  function confirmDeleteSection() {
    const target = pendingSectionDelete
    pendingSectionDelete = null
    if (target) editorRef?.deleteOutlineSection(target.childIndex)
  }

  /**
   * Which outline entry is being renamed, by its child index.
   *
   * None of the section operations asks for confirmation: each is a single
   * transaction, so Ctrl+Z undoes it whole, and a dialog in front of an
   * undoable action only slows down the person who meant it.
   */
  let renamingSection = $state<number | null>(null)

  function commitSectionName(childIndex: number, title: string) {
    renamingSection = null
    editorRef?.renameOutlineSection(childIndex, title.trim())
  }

  function onSectionNameKeydown(event: KeyboardEvent, childIndex: number) {
    if (event.key === 'Enter') {
      event.preventDefault()
      commitSectionName(
        childIndex,
        event.currentTarget instanceof HTMLInputElement ? event.currentTarget.value : ''
      )
    }
    if (event.key === 'Escape') {
      event.preventDefault()
      renamingSection = null
    }
  }
  /**
   * Which side panels are showing. §6.3 asks for both to be foldable so the
   * editor can take the full width for a concentrated session, so the two are
   * remembered the same way rather than one being a special case.
   */
  const OUTLINE_PREFERENCE = 'entropia-writing-outline'
  const RESEARCH_PREFERENCE = 'entropia-writing-research'

  function readPanelPreference(key: string): boolean {
    try {
      return localStorage.getItem(key) !== 'closed'
    } catch {
      // A blocked storage is not a reason to hide a panel.
      return true
    }
  }

  function writePanelPreference(key: string, open: boolean) {
    try {
      localStorage.setItem(key, open ? 'open' : 'closed')
    } catch {
      // Nor is it a reason to refuse the toggle.
    }
  }

  let outlineOpen = $state(readPanelPreference(OUTLINE_PREFERENCE))
  let researchOpen = $state(readPanelPreference(RESEARCH_PREFERENCE))
  let researchTab = $state<ResearchTab>('corpus')

  /**
   * Ticked by the editor on every selection change, so the agent tab's chips
   * follow the current selection. A counter rather than the text: the text
   * is read through `selection` at recompute time, and what the tab needs is
   * to know that it moved.
   */
  let agentSelectionVersion = $state(0)

  /**
   * The Writing view's own rendered width — never the split ratio and never
   * the window's, both of which a split pane routinely disagrees with (see
   * writing-layout.ts). `Infinity` until the first measurement lands, so a
   * pane whose real width has not been read yet renders as if there were
   * room, rather than flashing a forced collapse on mount.
   */
  let paneWidth = $state(Number.POSITIVE_INFINITY)
  let writingRootEl: HTMLElement | undefined = $state()

  $effect(() => {
    if (!writingRootEl) return
    return watchPaneWidth(writingRootEl, (width) => {
      paneWidth = width
    })
  })

  /**
   * Whether the outline fits, and how far the research panel may be
   * squeezed — recomputed on every width change, from what this pane
   * actually renders (§18, forced-collapse addendum). `outlineOpen` above
   * stays the user's own saved preference throughout: this never writes to
   * it, so widening the pane back out returns the outline to whatever the
   * user last chose, never to "open" unconditionally.
   */
  const layout = $derived(writingLayout(paneWidth, outlineOpen, researchOpen))

  /** Derived from the document, never kept as a second copy (§6.1). */
  const outline = $derived(outlineFromDocument(snapshot.content))

  function toggleOutline() {
    outlineOpen = !outlineOpen
    writePanelPreference(OUTLINE_PREFERENCE, outlineOpen)
  }

  function toggleResearch() {
    researchOpen = !researchOpen
    writePanelPreference(RESEARCH_PREFERENCE, researchOpen)
  }

  /** The document a discard was asked for, held until it is confirmed. */
  let pendingDiscard = $state<WritingDocumentRow | null>(null)

  async function confirmDiscard() {
    const target = pendingDiscard
    if (!target) return
    pendingDiscard = null
    await store.trashDocument(target.id)
    await refreshSyncNotices()
  }

  /** Recomputed from the snapshot so it tracks every status change. */
  const canRetrySave = $derived(snapshot.status === 'error' && store.canRetrySave)

  const openDocument = $derived(snapshot.open)
  const documents = $derived(snapshot.documents as WritingDocumentRow[])

  /**
   * What the manuscript list should say about writing sync, keyed by document
   * id. Read-only notices: conflict copies stay ordinary openable documents,
   * and a quiet sync state selects nothing — no cue, no banner.
   */
  let syncNotices = $state<Map<string, WritingSyncNoticeView>>(new Map())

  async function refreshSyncNotices() {
    syncNotices = selectWritingSyncNotices(await loadWritingSyncNotices())
  }

  /** Banner rows, limited to documents the list actually shows. */
  const syncNoticeSummaries = $derived(
    documents.flatMap((doc) => {
      const view = syncNotices.get(doc.id)
      return view ? [{ id: doc.id, title: doc.title, lines: view.lines }] : []
    })
  )
</script>

{#snippet syncButton(size: 'sm' | 'md')}
  {#if syncState !== 'disabled'}
    {const busy = $derived(syncing || syncState === 'syncing')}
    <IconButton
      {size}
      variant="ghost"
      class={busy ? 'writing__sync--spinning' : ''}
      label={busy ? t('sync.statusbar.syncing') : t('sync.card.syncNow')}
      title={busy ? t('sync.statusbar.syncing') : t('sync.card.syncNow')}
      disabled={busy}
      onclick={() => void syncHere()}
    >
      <ActionIcon name="refresh" size={size === 'sm' ? 14 : 20} />
    </IconButton>
  {/if}
{/snippet}

{#snippet syncErrorPanel()}
  {#if syncError}
    <Panel padding="md">
      <p class="writing__error" role="alert">{syncError}</p>
    </Panel>
  {/if}
{/snippet}

<section class="writing" bind:this={writingRootEl}>
  {#if !snapshot.ready}
    <Panel padding="lg">
      <p class="writing__notice" role="status">{t('writing.notReady')}</p>
    </Panel>
  {:else if openDocument && (snapshot.content || snapshot.refusal)}
    <header class="writing__bar">
      <Button variant="ghost" size="sm" onclick={backToList}>
        <ActionIcon name="chevron-left" size={14} />
        {t('writing.backToList')}
      </Button>
      <input
        class="writing__doc-title"
        type="text"
        value={openDocument.title}
        aria-label={t('writing.titleLabel')}
        placeholder={t('writing.newDocumentTitle')}
        onblur={(event) => commitTitle(event.currentTarget.value)}
        onkeydown={onTitleKeydown}
      />
      <IconButton
        size="sm"
        variant="ghost"
        label={t('writing.toggleOutline')}
        title={layout.forceOutlineCollapse ? t('writing.outlineNoRoom') : undefined}
        active={layout.effectiveOutlineOpen}
        disabled={layout.forceOutlineCollapse}
        onclick={toggleOutline}
      >
        <ActionIcon name="list" size={14} />
      </IconButton>
      <IconButton
        size="sm"
        variant="ghost"
        label={t('writing.toggleResearch')}
        active={researchOpen}
        onclick={toggleResearch}
      >
        <ActionIcon name="search" size={14} />
      </IconButton>
      {#if snapshot.content}
        <WritingDownloadMenu ondownload={download} busy={downloading} />
        <WritingShareMenu mode={shareMode} onselect={(mode) => (shareMode = mode)} />
      {/if}
      {#if snapshot.content}
        <IconButton
          size="sm"
          variant="ghost"
          label={t('writing.historyTitle')}
          title={t('writing.historyTitle')}
          active={historyPanelOpen}
          onclick={() => (historyPanelOpen = !historyPanelOpen)}
        >
          <ActionIcon name="history" size={14} />
        </IconButton>
      {/if}
      {@render syncButton('sm')}
      <div class="writing__bar-end">
        <span class="writing__revision">
          {t('writing.revision', { revision: String(snapshot.revision) })}
        </span>
        <StatusBadge variant={statusVariant(snapshot.status)}>
          {t(STATUS_LABEL[snapshot.status])}
        </StatusBadge>
      </div>
    </header>

    {@render syncErrorPanel()}

    {#if historyPanelOpen && openDocument}
      {#key openDocument.id}
        <WritingHistoryPanel onclose={() => (historyPanelOpen = false)} />
      {/key}
    {/if}

    {#if shareMode && openDocument}
      {#key `${openDocument.id}:${shareMode}`}
        <WritingSharePanel
          mode={shareMode}
          documentId={openDocument.id}
          title={openDocument.title || t('writing.untitled')}
          articleHtml={currentArticleHtml}
          onclose={() => (shareMode = null)}
          onmode={(mode) => (shareMode = mode)}
        />
      {/key}
    {/if}

    {#if exportOutcome}
      <WritingExportNotice outcome={exportOutcome} ondismiss={() => (exportOutcome = null)} />
    {/if}

    {#if noteNotice}
      <Panel padding="md">
        <div class="writing__source-notice" role="status">
          <div>
            <p class="writing__source-title">
              {noteNotice.state.integrity === 'source_missing'
                ? t('writing.noteMissingTitle')
                : noteNotice.state.integrity === 'source_modified'
                  ? t('writing.noteChangedTitle')
                  : t('writing.noteUnverifiable')}
            </p>
            {#if noteNotice.state.integrity !== 'unverifiable'}
              <p class="writing__source-body">
                {noteNotice.state.integrity === 'source_missing'
                  ? t('writing.noteMissingBody')
                  : t('writing.noteChangedBody')}
              </p>
            {/if}
            <blockquote class="writing__source-quote">
              <!-- `current` is the note as it is stored, which is markup. The
                   snapshot beside it has already been through the same
                   extraction, so both sides of the comparison read alike. -->
              {plainTextOf(
                noteNotice.state.current ?? String(noteNotice.attrs.contentSnapshot ?? '')
              )}
            </blockquote>
          </div>
          <Button variant="ghost" size="sm" onclick={() => (noteNotice = null)}>
            {t('writing.noteDismiss')}
          </Button>
        </div>
      </Panel>
    {/if}

    {#if sourceNotice}
      <Panel padding="md">
        <div class="writing__source-notice" role="status">
          <div>
            <p class="writing__source-title">
              {sourceNotice.target.integrity === 'source_missing'
                ? t('writing.sourceMissingTitle')
                : sourceNotice.target.integrity === 'source_modified'
                  ? t('writing.sourceModifiedTitle')
                  : t('writing.sourceUnverifiable')}
            </p>
            <p class="writing__source-body">
              {sourceNotice.target.integrity === 'source_missing'
                ? t('writing.sourceMissingBody')
                : t('writing.sourceModifiedBody')}
            </p>
            {#if typeof sourceNotice.attrs.quotedText === 'string'}
              <blockquote class="writing__source-quote">
                {sourceNotice.attrs.quotedText}
              </blockquote>
            {/if}
          </div>
          <Button variant="ghost" size="sm" onclick={() => (sourceNotice = null)}>
            {t('writing.sourceDismiss')}
          </Button>
        </div>
      </Panel>
    {/if}

    {#if snapshot.status === 'error' && snapshot.error}
      <Panel padding="md">
        <div class="writing__save-error" role="alert">
          <p class="writing__error">
            {canRetrySave
              ? t('writing.saveFailed', { message: snapshot.error.message })
              : t('writing.saveConflict')}
          </p>
          {#if canRetrySave}
            <Button variant="secondary" size="sm" onclick={() => void store.retrySave()}>
              <ActionIcon name="refresh" size={14} />
              {t('writing.retrySave')}
            </Button>
          {/if}
        </div>
      </Panel>
    {/if}

    {#if snapshot.repair}
      <Panel padding="md">
        <div class="writing__notice-row">
          <p class="writing__notice" role="status">
            {t('writing.repaired', {
              count: String(snapshot.repair.orphanFootnoteReferences),
            })}
          </p>
          <IconButton
            size="sm"
            variant="ghost"
            label={t('writing.repairedDismiss')}
            title={t('writing.repairedDismiss')}
            onclick={() => writing.dismissRepair()}
          >
            <ActionIcon name="close" size={14} />
          </IconButton>
        </div>
      </Panel>
    {/if}

    <div class="writing__workspace">
      {#if layout.effectiveOutlineOpen}
        <nav
          class="writing__outline"
          id="writing-outline-panel-{paneId}"
          style:flex-basis="{outlineWidth}px"
          style:min-width="{OUTLINE_BOUNDS.squeeze}px"
          aria-label={t('writing.outline')}
        >
          <p class="writing__outline-title">{t('writing.outline')}</p>
          {#if outline.length === 0}
            <p class="writing__outline-empty">{t('writing.outlineEmpty')}</p>
          {:else}
            <ul class="writing__outline-list">
              {#each outline as entry (entry.index)}
                <li class="writing__outline-row">
                  {#if renamingSection === entry.childIndex}
                    <Input
                      size="sm"
                      value={entry.text}
                      aria-label={t('writing.sectionRename')}
                      onkeydown={(event) => onSectionNameKeydown(event, entry.childIndex)}
                      onblur={(event) =>
                        commitSectionName(entry.childIndex, event.currentTarget.value)}
                      {@attach (node) => node.focus()}
                    />
                  {:else}
                    <!-- The outline narrows to 120px when the window forces
                         it, and a heading that no longer fits is truncated with
                         an ellipsis. A screen reader still reads the whole
                         thing — CSS truncation does not change the text — but
                         someone looking at it has nothing, so the full heading
                         is here to be hovered. -->
                    <button
                      type="button"
                      class="writing__outline-item"
                      {@attach fromAction(
                        tooltip,
                        () => entry.text || t('writing.outlineUntitled')
                      )}
                      style:padding-left="calc(var(--space-2) + {outlineDepth(outline, entry)} * var(--space-3))"
                      onclick={() => editorRef?.goToPosition(entry.position)}
                      ondblclick={() => (renamingSection = entry.childIndex)}
                    >
                      {entry.text || t('writing.outlineUntitled')}
                    </button>
                    <span
                      class="writing__outline-actions"
                      role="group"
                      aria-label={t('writing.sectionActions')}
                    >
                      <IconButton
                        size="sm"
                        variant="ghost"
                        label={t('writing.sectionUp')}
                        onclick={() => editorRef?.moveOutlineSection(entry.childIndex, -1)}
                      >
                        <ActionIcon name="chevron-up" size={12} />
                      </IconButton>
                      <IconButton
                        size="sm"
                        variant="ghost"
                        label={t('writing.sectionDown')}
                        onclick={() => editorRef?.moveOutlineSection(entry.childIndex, 1)}
                      >
                        <ActionIcon name="chevron-down" size={12} />
                      </IconButton>
                      <IconButton
                        size="sm"
                        variant="ghost"
                        label={t('writing.sectionRename')}
                        onclick={() => (renamingSection = entry.childIndex)}
                      >
                        <ActionIcon name="edit" size={12} />
                      </IconButton>
                      <IconButton
                        size="sm"
                        variant="ghost"
                        label={t('writing.sectionAdd')}
                        onclick={() => editorRef?.addSectionAfter(entry.childIndex)}
                      >
                        <ActionIcon name="add" size={12} />
                      </IconButton>
                      <IconButton
                        size="sm"
                        variant="ghost"
                        label={t('writing.sectionDelete')}
                        onclick={() =>
                          askDeleteSection(
                            entry.childIndex,
                            entry.text || t('writing.outlineUntitled')
                          )}
                      >
                        <ActionIcon name="delete" size={12} />
                      </IconButton>
                    </span>
                  {/if}
                </li>
              {/each}
            </ul>
          {/if}
        </nav>
        <ResizeHandle
          width={outlineWidth}
          bounds={OUTLINE_BOUNDS}
          side="start"
          label={t('writing.outlineWidth')}
          controls="writing-outline-panel-{paneId}"
          onresize={(width) => (outlineWidth = width)}
          oncommit={(width) => persistWidth(SETTINGS_KEYS.WRITING_OUTLINE_WIDTH, width)}
        />
      {/if}

      <div class="writing__editor" style:min-width="{EDITOR_MIN_WIDTH}px">
        {#if snapshot.content}
          <WritingEditor
            bind:this={editorRef}
            document={snapshot.content}
            onchange={onEditorChange}
            oncitation={followCitation}
            onnotelink={followNoteLink}
            onzoterocitation={editCitation}
            placeholder={t('writing.placeholder')}
            resolveImage={getAssetUrl}
            oninsertimage={insertWritingImageFromPicker}
            importImage={importWritingImageBytes}
            ondictate={transcribeDictation}
            ondictationlog={logDictation}
            ondictationhelp={dictationHelp}
            onselectionchange={() => {
              agentSelectionVersion += 1
            }}
            labels={editorLabels}
          />
        {:else if snapshot.refusal}
          <WritingEditor
            document={{ schemaVersion: 1, doc: { type: 'doc' } }}
            toolbar={false}
            labels={editorLabels}
          />
        {/if}
      </div>

      {#if researchOpen}
        <ResizeHandle
          width={researchWidth}
          bounds={RESEARCH_BOUNDS}
          side="end"
          label={t('writing.researchWidth')}
          controls="writing-research-panel-{paneId}"
          onresize={(width) => (researchWidth = width)}
          oncommit={(width) => persistWidth(SETTINGS_KEYS.WRITING_RESEARCH_WIDTH, width)}
        />
        <aside
          class="writing__research"
          id="writing-research-panel-{paneId}"
          style:flex-basis="{researchWidth}px"
          style:min-width="{layout.researchMinWidth}px"
        >
          <WritingResearchPanel
            bind:tab={researchTab}
            oninsertcitation={insertCorpusCitation}
            oncopynote={copyNoteText}
            onlinknote={linkNote}
            selection={() => editorRef?.selectedText() ?? ''}
            selectionCitations={() => editorRef?.selectedCitations() ?? 0}
            selectionVersion={agentSelectionVersion}
            oncitezotero={citeZotero}
            citationDraft={editingCitation}
            oncitationdraftchange={changeCitationDraft}
            onapplycitation={applyCitation}
            oncancelcitation={() => (editingCitation = null)}
            documentId={openDocument?.id ?? null}
            hasChat={hasChatModel}
            {hasRetrieval}
            sourceRevision={snapshot.revision}
            passagePresent={(passage) => editorRef?.passageStillThere(passage) ?? false}
            onapplysuggestion={applySuggestion}
            exportPreferences={$exportPreferences}
            onexportpreferences={(next) => void setExportPreferences(next)}
            manuscript={snapshot.content?.doc ?? null}
          />
        </aside>
      {/if}
    </div>
  {:else}
    <header class="writing__header">
      <div>
        <p class="writing__eyebrow">{t('writing.eyebrow')}</p>
        <h1 class="writing__title">{t('writing.title')}</h1>
        <p class="writing__subtitle">{t('writing.subtitle')}</p>
      </div>
      <div class="writing__header-actions">
        {@render syncButton('md')}
        <Button
          variant="primary"
          size="md"
          iconOnly
          aria-label={t('writing.newDocument')}
          title={t('writing.newDocument')}
          onclick={createDocument}
        >
          <ActionIcon name="file-plus" size={20} />
        </Button>
      </div>
    </header>

    {@render syncErrorPanel()}

    {#if snapshot.error}
      <Panel padding="md">
        <p class="writing__error" role="alert">{snapshot.error.message}</p>
      </Panel>
    {/if}

    {#if syncNoticeSummaries.length > 0}
      <Panel padding="md">
        <div class="writing__sync-notice" role="status">
          <p class="writing__sync-title">{t('writing.sync.title')}</p>
          <ul class="writing__sync-list">
            {#each syncNoticeSummaries as summary (summary.id)}
              <li class="writing__sync-item">
                <span class="writing__sync-doc" {@attach fromAction(tooltip, () => summary.title)}>
                  {summary.title}
                </span>
                {#each summary.lines as line (line.key)}
                  <p class="writing__sync-line">{t(line.key, line.params)}</p>
                {/each}
              </li>
            {/each}
          </ul>
        </div>
      </Panel>
    {/if}

    {#if documents.length === 0}
      <Panel padding="lg">
        <p class="writing__notice">{t('writing.empty')}</p>
      </Panel>
    {:else}
      <ul class="writing__list">
        {#each documents as doc (doc.id)}
          {const notice = $derived(syncNotices.get(doc.id))}
          <li class="writing__row">
            <button type="button" class="writing__card" onclick={() => open(doc.id)}>
              <span class="writing__card-title" {@attach fromAction(tooltip, () => doc.title)}>
                {doc.title}
              </span>
              <span class="writing__card-meta">{formatDate(doc.updated_at)}</span>
              {#if sharedIds.has(doc.id)}
                <span class="writing__card-cue">{t('writing.shared')}</span>
              {/if}
              {#if notice?.cue}
                <span class="writing__card-cue">{t(notice.cue)}</span>
              {/if}
            </button>
            <IconButton
              class="writing__card-discard"
              size="sm"
              variant="ghost"
              label={t('writing.discard', { title: doc.title })}
              onclick={() => (pendingDiscard = doc)}
            >
              <ActionIcon name="delete" size={14} />
            </IconButton>
          </li>
        {/each}
      </ul>
    {/if}
    <WritingTrash
      listTrashed={() => store.listTrashedDocuments()}
      onRestore={(id) => store.restoreDocument(id)}
      listed={documents}
    />
  {/if}
</section>

{#if pendingSectionDelete}
  <ConfirmDialog
    variant="destructive"
    title={t('writing.sectionDeleteTitle')}
    message={t('writing.sectionDeleteMessage', {
      title: pendingSectionDelete.title,
      words: String(pendingSectionWeight.words),
      headings: String(pendingSectionWeight.headings),
    })}
    confirmLabel={t('writing.sectionDeleteConfirm')}
    cancelLabel={t('writing.sectionDeleteCancel')}
    onconfirm={confirmDeleteSection}
    oncancel={() => (pendingSectionDelete = null)}
  />
{/if}

{#if pendingDiscard}
  <ConfirmDialog
    variant="destructive"
    title={t('writing.discardTitle')}
    message={t('writing.discardMessage', { title: pendingDiscard.title })}
    confirmLabel={t('writing.discardConfirm')}
    cancelLabel={t('writing.discardCancel')}
    onconfirm={confirmDiscard}
    oncancel={() => (pendingDiscard = null)}
  />
{/if}

<style>
  .writing {
    display: flex;
    flex-direction: column;
    gap: var(--space-4);
    min-height: 0;
    height: 100%;
    padding: var(--space-5);
  }

  .writing__header {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: var(--space-4);
    flex-wrap: wrap;
  }

  :global(.writing__sync--spinning svg) {
    animation: writing-sync-spin var(--duration-spin) linear infinite;
  }

  @keyframes writing-sync-spin {
    to {
      transform: rotate(360deg);
    }
  }

  @media (prefers-reduced-motion: reduce) {
    :global(.writing__sync--spinning svg) {
      animation: none;
    }
  }

  .writing__header-actions {
    display: flex;
    align-items: center;
    gap: var(--space-2);
  }

  .writing__eyebrow {
    margin: 0;
    color: var(--color-text-muted);
    font-size: var(--font-size-2xs);
    letter-spacing: var(--letter-spacing-caps);
    text-transform: uppercase;
  }

  .writing__title {
    margin: var(--space-1) 0 0;
    font-family: var(--font-ui);
    font-size: var(--font-size-xl);
  }

  .writing__subtitle {
    margin: var(--space-1) 0 0;
    color: var(--color-text-secondary);
    font-size: var(--font-size-sm);
  }

  .writing__bar {
    display: flex;
    align-items: center;
    gap: var(--space-3);
    flex-wrap: wrap;
  }

  /* Reads as the heading it replaces until you put the caret in it.
     The 14rem basis is what lets `.writing__bar` wrap: with `flex: 1` (a zero
     basis) the bar never had a reason to, and in a 640px split pane the six
     header icons, the revision and the badge squeezed the title to «I…». */
  .writing__doc-title {
    flex: 1 1 14rem;
    min-width: 0;
    min-height: 32px;
    margin: 0;
    padding: 0 var(--space-2);
    border: 1px solid transparent;
    border-radius: var(--radius-control);
    background: transparent;
    color: var(--color-text-primary);
    font-family: var(--font-ui);
    font-size: var(--font-size-lg);
    font-weight: var(--font-weight-semibold);
    text-overflow: ellipsis;
  }

  .writing__doc-title:hover {
    border-color: var(--border-subtle);
  }

  .writing__doc-title:focus {
    outline: none;
    border-color: var(--border-focus);
    background: var(--color-surface-raised);
  }

  .writing__doc-title:focus-visible {
    box-shadow: var(--focus-ring);
  }

  .writing__bar-end {
    display: flex;
    align-items: center;
    gap: var(--space-2);
  }

  .writing__revision {
    color: var(--color-text-muted);
    font-size: var(--font-size-2xs);
    font-variant-numeric: tabular-nums;
  }

  .writing__workspace {
    display: flex;
    flex: 1;
    min-height: 0;
    gap: var(--space-3);
  }

  .writing__editor {
    flex: 1;
    /* The floor is set inline from `EDITOR_MIN_WIDTH`, beside the bounds the
       resizer clamps to, so the two cannot drift apart. It is deliberately not
       zero: `min-width: 0` is how a flex child is normally told it may take the
       leftover room, but it also makes the manuscript the *first* thing
       flexbox squeezes, so the panels never reach the floor that would have
       made them give way. What that produced was a list of headings holding
       two thirds of the window while the prose wrapped one word per line. */
    min-height: 0;
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-surface);
    overflow: hidden;
  }

  /* Mirrors the outline's fixed column. With both folded away the editor
     panel takes the whole width; the text column inside it stays at its own
     measure, because a 200-character line is not a wider editor, it is an
     unreadable one. */
  .writing__research {
    display: flex;
    flex-direction: column;
    /* Its own container, named separately from `pane` (WorkPane.svelte): the
       research panel's tabs and search must reflow off HOW MUCH ROOM THIS
       PANEL ITSELF actually has, not off the outer split pane's width — the
       two differ the moment the outline is open and the researchWidth drag
       narrows this box further than the pane alone would. */
    container-type: inline-size;
    container-name: research-panel;
    /* The basis is set inline from the persisted width, and the floor with it,
       from the same bounds module the resizer uses — so the numbers live in one
       place rather than in a stylesheet and a module that drift apart. The
       floor here is `squeeze`, not `min`: `min` is what a *drag* may not go
       past, and this is the window forcing the issue, where the alternative is
       not a narrower panel but the horizontal overflow §18 forbids.

       It shrinks but never grows: the spare room belongs to the manuscript. And
       it has to shrink, because the chosen width is the writer's and the window
       is not — dragged to its widest at a 900px window it would otherwise push
       the text column out of the viewport, which is the overflow §18 forbids.
       Yielding down to the floor is what makes "resizable" safe. */
    flex: 0 1 auto;
    min-height: 0;
    padding: var(--space-3) var(--space-2);
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-surface);
    background: var(--surface-panel);
    /* The active tab body owns scrolling so the tab row never leaves view. */
    overflow: hidden;
  }

  .writing__outline {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
    flex: 0 1 auto;
    min-height: 0;
    padding: var(--space-3) var(--space-2);
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-surface);
    background: var(--surface-panel);
    overflow-y: auto;
  }

  /* The controls only appear on hover or keyboard focus. Five buttons beside
     every heading would turn the outline into a toolbar and bury the one thing
     it is for, which is reading the shape of the manuscript.

     They are laid over the row rather than beside it. An invisible button still
     takes its width, so in the flow they were stealing a third of the column
     from every title — the headings read as truncated at all times, with the
     space they needed sitting empty next to them. */
  .writing__outline-row {
    position: relative;
    display: flex;
    align-items: center;
  }

  .writing__outline-actions {
    position: absolute;
    inset-inline-end: 0;
    display: flex;
    align-items: center;
    gap: var(--space-0-5);
    /* Opaque: it covers the end of a long title while it is showing, and a
       half-legible word under a row of icons is worse than a clean cut. */
    padding-inline-start: var(--space-3);
    background: var(--surface-panel);
    opacity: 0;
    pointer-events: none;
    transition: opacity var(--transition-base);
  }

  .writing__outline-row:hover .writing__outline-actions,
  .writing__outline-row:focus-within .writing__outline-actions {
    opacity: 1;
    pointer-events: auto;
  }

  .writing__outline-title {
    margin: 0 0 0 var(--space-2);
    color: var(--color-text-muted);
    font-size: var(--font-size-2xs);
    letter-spacing: var(--letter-spacing-caps);
    text-transform: uppercase;
  }

  .writing__outline-empty {
    margin: 0 var(--space-2);
    color: var(--color-text-muted);
    font-size: var(--font-size-sm);
  }

  .writing__outline-list {
    display: flex;
    flex-direction: column;
    gap: var(--space-0-5);
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .writing__outline-item {
    flex: 1;
    min-width: 0;
    display: block;
    width: 100%;
    min-height: var(--control-height-xs);
    padding: var(--space-1) var(--space-2);
    border: 1px solid transparent;
    border-radius: var(--radius-control);
    background: transparent;
    color: var(--color-text-secondary);
    font: inherit;
    font-size: var(--font-size-sm);
    text-align: left;
    cursor: pointer;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .writing__outline-item:hover {
    background: var(--state-hover-row);
    color: var(--color-text-primary);
  }

  .writing__outline-item:focus-visible {
    outline: none;
    box-shadow: var(--focus-ring);
  }

  .writing__notice,
  .writing__error {
    margin: 0;
    color: var(--color-text-secondary);
    font-size: var(--font-size-sm);
  }

  .writing__error {
    color: var(--color-danger);
  }

  /* The document list is the Colecciones grid adapted to documents: the same
     track function and gap, with a 320px floor. The floor is chosen for what it
     yields rather than by analogy — across the Escritura panel it steps
     5 / 4 / 3 / 2 / 1 cards per row as the window narrows. A 280px floor fits
     six across, one more than a list meant to be read wants.

     `auto-fill`, not `auto-fit`: with two documents open, auto-fit would stretch
     each across half the screen. auto-fill keeps a card the size of a card. The
     two behave identically once there are more documents than columns.

     The track function measures the grid's OWN box, so the cards already follow
     the width of the Escritura panel — a container query would restate it. */
  .writing__list {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(320px, 1fr));
    gap: var(--space-3);
    align-content: start;
    margin: 0;
    padding: 0;
    list-style: none;
    overflow-y: auto;
  }

  .writing__source-notice {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: var(--space-3);
    flex-wrap: wrap;
  }

  .writing__source-title {
    margin: 0 0 var(--space-1);
    font-size: var(--font-size-sm);
    font-weight: var(--font-weight-medium);
    color: var(--color-text-primary);
  }

  .writing__source-body {
    margin: 0;
    max-width: 68ch;
    color: var(--color-text-secondary);
    font-size: var(--font-size-xs);
    line-height: var(--line-height-base);
  }

  .writing__source-quote {
    margin: var(--space-2) 0 0;
    padding-left: var(--space-3);
    border-left: 2px solid var(--border-subtle);
    color: var(--color-text-secondary);
    font-size: var(--font-size-xs);
    font-style: italic;
  }

  /* The message takes the room; the dismiss control keeps its own width at the
     end of the row and does not move as the count changes. */
  .writing__notice-row {
    display: flex;
    align-items: start;
    justify-content: space-between;
    gap: var(--space-3);
  }

  .writing__notice-row .writing__notice {
    min-width: 0;
  }

  .writing__save-error {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-3);
    flex-wrap: wrap;
  }

  /* The delete control stays a SIBLING of the card, never a child: a button
     nested in a button is invalid, and the browser would give the outer one the
     click either way. So the row is the positioning context and the control is
     laid over the corner the card reserves for it — it reads as part of the
     card while remaining an independent target that cannot open the document. */
  .writing__row {
    position: relative;
    display: flex;
    min-width: 0;
  }

  .writing__row :global(.writing__card-discard) {
    position: absolute;
    top: var(--space-2);
    right: var(--space-2);
  }

  .writing__card {
    display: flex;
    flex-direction: column;
    align-items: stretch;
    justify-content: space-between;
    gap: var(--space-2);
    flex: 1;
    min-width: 0;
    min-height: 44px;
    /* The right inset is the delete control's seat. Without it a long title
       runs under the button instead of ellipsing before it. sm is a 28px
       container, plus a gap on each side. */
    padding: var(--space-3) calc(var(--space-2) + 28px + var(--space-2)) var(--space-3)
      var(--space-3);
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-surface);
    background: var(--color-surface-raised);
    color: var(--color-text-primary);
    font: inherit;
    text-align: left;
    cursor: pointer;
    transition:
      background var(--transition-base),
      border-color var(--transition-base);
  }

  .writing__card:hover {
    background: var(--color-surface-elevated);
    border-color: var(--color-border-strong);
  }

  .writing__card:focus-visible {
    outline: none;
    box-shadow: var(--focus-ring);
  }

  /* `align-items: stretch` above is what lets this ellipse: a column flex item
     that shrink-wraps its text has no width to overflow. */
  .writing__card-title {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-weight: var(--font-weight-medium);
  }

  .writing__card-meta {
    color: var(--color-text-muted);
    font-size: var(--font-size-2xs);
    font-variant-numeric: tabular-nums;
  }

  /* The compact row cue: one short line under the date, so a conflict copy or
     pending transfer reads at a glance without opening the document. */
  .writing__card-cue {
    color: var(--color-text-secondary);
    font-size: var(--font-size-2xs);
    font-weight: var(--font-weight-medium);
  }

  .writing__sync-notice {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
  }

  .writing__sync-title {
    margin: 0;
    font-size: var(--font-size-sm);
    font-weight: var(--font-weight-semibold);
    color: var(--color-text-primary);
  }

  .writing__sync-list {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .writing__sync-doc {
    display: block;
    font-size: var(--font-size-xs);
    font-weight: var(--font-weight-medium);
    color: var(--color-text-primary);
  }

  .writing__sync-line {
    margin: 0;
    color: var(--color-text-secondary);
    font-size: var(--font-size-xs);
    line-height: var(--line-height-base);
  }
</style>
