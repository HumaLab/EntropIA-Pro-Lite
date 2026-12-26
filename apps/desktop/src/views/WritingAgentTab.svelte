<script module lang="ts">
  /** Auto-opens the params panel once per session when configuration is needed. */
  let paramsAutoOpened = false

  /** Test-only reset for the once-per-session auto-open. */
  export function __resetAgentParamsAutoOpenForTests(): void {
    paramsAutoOpened = false
  }
</script>

<script lang="ts">
  import { fromAction } from 'svelte/attachments'
  import { onDestroy, onMount, tick } from 'svelte'
  import {
    floatingPopup,
    scrollOptionIntoView,
    tooltip,
    ActionIcon,
    Button,
    IconButton,
    Input,
    Panel,
  } from '@entropia/ui'
  import { t, type I18nKey } from '$lib/i18n'
  import { writingAgent, isResolution, type SuggestionRow } from '$lib/writing-agent'
  import ModelParamsCard from '../components/ModelParamsCard.svelte'
  import {
    MODEL_PARAM_KEYS,
    normalizedNumericText,
    readModelParamsFromSettings,
    validateModelParamsForFlow,
    type EditableModelParams,
  } from '$lib/model-params'
  import {
    DEFAULT_MODEL_PARAMS_BY_FLOW,
    SETTINGS_KEYS,
    llmModelReasoningSupport,
    settingsGetMany,
    settingsSet,
    type ReasoningSupport,
  } from '$lib/settings'
  import { parseFlowProvider, providerKeyFor, type ModelRoute } from '$lib/model-fields'
  import { hashSourceText } from '$lib/source-selection'
  import {
    evidencePieces,
    needsEvidence,
    needsNotes,
    notePieces,
    retrieveNotes,
    retrievePassages,
  } from '$lib/writing-retrieval'
  import { writingNotes } from '$lib/writing-notes'
  import { getStore } from '$lib/db'
  import { foldText } from '$lib/text-fold'
  import { requestSettingsTab } from '$lib/settings-tab-request'
  import { workspace } from '$lib/workspace'
  import {
    buildContext,
    pieceIdentity,
    type BuiltContext,
    type ContextPiece,
  } from '$lib/agent-context'
  import WritingAgentContextChips from './WritingAgentContextChips.svelte'

  /**
   * The Agente tab of the research panel (plan-editor.md §6.3, §14).
   *
   * # What this panel promises
   *
   * §14.2 opens with the rule it exists to keep: the agent never silently
   * changes the text. Every proposal is shown with what it would replace, what
   * it rests on and which model wrote it, and nothing happens to the manuscript
   * until one of the three actions is pressed.
   *
   * # Why unavailable actions are still listed
   *
   * Unit 7 asks for the capability matrix to be published *before* actions are
   * offered, and for what cannot run to be shown as such. Hiding it would leave
   * a writer wondering where a feature went; offering it and failing at the
   * moment of use is worse still, because by then they have chosen a passage
   * and formed an intention. And none of it blocks writing: the manuscript is
   * written by a person and the agent is an accessory to that.
   */

  interface Props {
    documentId?: string | null
    /** Whether a chat model is configured. A question for the settings. */
    hasChat?: boolean
    /** Whether corpus retrieval works here. A question about the agent crate. */
    hasRetrieval?: boolean
    /**
     * The passage the agent would be asked about: a pull function the view
     * reads from the editor, through no store and no event.
     */
    selection?: () => string
    /** Citations inside that passage: the agent does not receive them. */
    selectionCitations?: () => number
    /**
     * Bumped by the editor on every selection change, so the chips follow the
     * current selection without any typing or focus in this panel.
     *
     * A new `selection` closure would not do: the view passes one stable
     * function, and recomputing from a value whose identity never changes
     * while its answer does is not something Svelte can see.
     */
    selectionVersion?: number
    /** The revision the proposal is made against, recorded with it. */
    sourceRevision?: number
    /**
     * Whether a proposal's target is still in the manuscript, word for word.
     *
     * Asked of the editor rather than decided here: §14.2 wants the target
     * verified before anything is written, and only the document knows.
     */
    passagePresent?: (passage: string) => boolean
    /** Applies a proposal's text, once the backend has said it may be applied. */
    onapply?: (suggestion: SuggestionRow, text: string, below: boolean) => void
  }

  let {
    documentId = null,
    hasChat = false,
    hasRetrieval = false,
    selection,
    selectionCitations,
    selectionVersion = 0,
    sourceRevision = 0,
    passagePresent,
    onapply,
  }: Props = $props()

  const store = writingAgent
  let snapshot = $state(store.snapshot)
  const unsubscribe = store.subscribe((value) => {
    snapshot = value
  })

  /** A failure that belongs to one suggestion, shown beside it. */
  let trouble = $state<{ id: string; code: string } | null>(null)
  /** A proposal that only repeats the passage: nothing was inserted. */
  let echoRow = $state<string | null>(null)
  /** Why the last request produced no proposal, if it produced none. */
  let asked = $state<string | null>(null)
  /** Where evidence is being looked for, before the model is asked anything. */
  let searching = $state<'corpus' | 'notes' | null>(null)

  /**
   * The writing-agent Model Params, inline (no modal, no navigation).
   *
   * The same card Settings shows last under Model Params, reading and
   * writing the same keys through the settings API — a change in one
   * place shows in the other. Settings saves everything with its global
   * Save; here the panel owns an explicit Save with dirty state.
   */
  let paramsOpen = $state(false)
  let paramsLoading = $state(true)
  let paramsError = $state<string | null>(null)
  let agentParams = $state<EditableModelParams>({
    ...DEFAULT_MODEL_PARAMS_BY_FLOW.writingAgent,
  })
  let agentCustom = $state('')
  let agentProvider = $state<ModelRoute>('openrouter')
  let agentEnabledProviders = $state<ModelRoute[]>(['openrouter', 'custom'])
  let agentCustomUrl = $state('')
  let agentReasoningSupport = $state<ReasoningSupport | null>(null)
  let paramsBaseline = $state<string | null>(null)
  let savingParams = $state(false)
  let paramsFeedback = $state<{ tone: 'success' | 'error'; text: string } | null>(null)
  /** Set once a valid model is saved here, so the actions enable without a reload. */
  let savedValidModel = $state(false)
  /** Effective availability: the prop, or a model just saved in this panel. */
  const effectiveChat = $derived(hasChat || savedValidModel)
  const needsConfig = $derived(!effectiveChat)
  const paramsDirty = $derived(
    paramsBaseline !== null &&
      paramsBaseline !==
        JSON.stringify({ params: agentParams, custom: agentCustom, provider: agentProvider })
  )

  function toggleParams(): void {
    paramsOpen = !paramsOpen
  }

  function openWritingAgentPrompts(): void {
    requestSettingsTab('prompts', 'writing-agent')
    workspace.navigateActive({ name: 'settings' })
  }

  /**
   * The remainder of an insert-below proposal after a leading echo.
   *
   * Mirrors `stripLeadingEcho` in `apply-suggestion.ts` (the canonical
   * strip, applied where the text is written), compared block-wise through the
   * same canonical blocks as capture and locate: a multi-block echo with
   * different line-break runs or trailing spaces per block still strips.
   * Kept local because the UI package barrel does not export the helper and
   * this tab must decide the «repite el pasaje» notice before calling `onapply`.
   */
  function echoRemainder(passage: string, proposal: string): string {
    const passageParts = passage
      .trim()
      .split(/[^\S\n]*\n+[^\S\n]*/)
      .map((block) => block.trimEnd())
      .filter(Boolean)
    if (passageParts.length === 0) return proposal
    const proposalParts = proposal
      .trim()
      .split(/[^\S\n]*\n+[^\S\n]*/)
      .map((block) => block.trimEnd())
      .filter(Boolean)
    if (proposalParts.length < passageParts.length) return proposal
    for (let i = 0; i < passageParts.length; i += 1) {
      if (proposalParts[i] !== passageParts[i]) return proposal
    }
    return proposalParts.slice(passageParts.length).join('\n\n')
  }

  function parseEnabledSwitch(raw: string | null | undefined): boolean {
    const normalized = raw?.trim().toLowerCase()
    if (!normalized) return true
    return (
      normalized !== '0' && normalized !== 'false' && normalized !== 'no' && normalized !== 'off'
    )
  }

  async function loadAgentParams(): Promise<void> {
    paramsLoading = true
    paramsError = null
    try {
      const stored = await settingsGetMany([
        SETTINGS_KEYS.LLM_WRITING_AGENT_MODEL,
        SETTINGS_KEYS.LLM_WRITING_AGENT_MODEL_CUSTOM_SERVER,
        SETTINGS_KEYS.LLM_WRITING_AGENT_TEMPERATURE,
        SETTINGS_KEYS.LLM_WRITING_AGENT_MAX_TOKENS,
        SETTINGS_KEYS.LLM_WRITING_AGENT_REASONING,
        providerKeyFor('writingAgent'),
        SETTINGS_KEYS.OPENAI_COMPATIBLE_BASE_URL,
        SETTINGS_KEYS.OPENROUTER_ENABLED,
        SETTINGS_KEYS.OPENAI_COMPATIBLE_ENABLED,
      ])
      const map = new Map(
        Object.entries(stored ?? {}).filter((entry): entry is [string, string] => entry[1] != null)
      )
      agentParams = readModelParamsFromSettings(map, 'writingAgent', null)
      agentCustom = map.get(SETTINGS_KEYS.LLM_WRITING_AGENT_MODEL_CUSTOM_SERVER)?.trim() ?? ''
      agentProvider =
        parseFlowProvider(map.get(providerKeyFor('writingAgent')) ?? null) ?? 'openrouter'
      agentCustomUrl = map.get(SETTINGS_KEYS.OPENAI_COMPATIBLE_BASE_URL)?.trim() ?? ''
      const next: ModelRoute[] = [
        ...(parseEnabledSwitch(map.get(SETTINGS_KEYS.OPENROUTER_ENABLED) ?? null)
          ? (['openrouter'] as const)
          : []),
        ...(parseEnabledSwitch(map.get(SETTINGS_KEYS.OPENAI_COMPATIBLE_ENABLED) ?? null)
          ? (['custom'] as const)
          : []),
      ]
      agentEnabledProviders = next.length > 0 ? next : ['openrouter']
      paramsBaseline = JSON.stringify({
        params: agentParams,
        custom: agentCustom,
        provider: agentProvider,
      })
      // No-model state: open the panel once per session so the model can
      // be configured right here instead of navigating to Settings.
      if (!paramsAutoOpened && !hasChat && !savedValidModel) {
        paramsAutoOpened = true
        paramsOpen = true
      }
    } catch (error) {
      paramsError = error instanceof Error ? error.message : String(error)
    } finally {
      paramsLoading = false
    }
  }

  function chooseAgentModel(selection: { provider: ModelRoute; modelId: string }): void {
    agentProvider = selection.provider
    if (selection.provider === 'custom') agentCustom = selection.modelId
    else if (selection.provider === 'openrouter') agentParams.model = selection.modelId
  }

  function resetAgentParams(): void {
    agentParams = { ...DEFAULT_MODEL_PARAMS_BY_FLOW.writingAgent }
    paramsFeedback = null
  }

  async function saveAgentParams(): Promise<void> {
    if (savingParams) return
    savingParams = true
    paramsFeedback = null
    try {
      const invalid = validateModelParamsForFlow('writingAgent', agentParams)
      if (invalid) {
        paramsFeedback = {
          tone: 'error',
          text: t('settings.modelParams.invalidParam', {
            flow: t('settings.modelParams.flow.writingAgent'),
            param: invalid,
          }),
        }
        return
      }
      const keys = MODEL_PARAM_KEYS.writingAgent
      await settingsSet(keys.model, agentParams.model.trim())
      await settingsSet(keys.temperature, normalizedNumericText(agentParams.temperature))
      await settingsSet(keys.maxTokens, normalizedNumericText(agentParams.maxTokens))
      await settingsSet(keys.reasoning, agentParams.reasoning)
      if (keys.custom) await settingsSet(keys.custom, agentCustom.trim())
      await settingsSet(providerKeyFor('writingAgent'), agentProvider)
      paramsBaseline = JSON.stringify({
        params: agentParams,
        custom: agentCustom,
        provider: agentProvider,
      })
      paramsFeedback = { tone: 'success', text: t('settings.saved') }
      if (agentParams.model.trim()) savedValidModel = true
    } catch (error) {
      paramsFeedback = {
        tone: 'error',
        text: error instanceof Error ? error.message : String(error),
      }
    } finally {
      savingParams = false
    }
  }

  /**
   * The explicit context (F05): what the writer typed, attached and kept.
   *
   * The selection is automatic, the instruction is typed, and @ attaches
   * notes and corpus passages. A removed piece stays removed for the next
   * send only — both lists reset when the send settles — because the
   * auto-retrieved evidence below is re-derived per request and would
   * otherwise linger beside pieces that are gone.
   */
  let instruction = $state('')
  let attached: ContextPiece[] = $state([])
  let removedKeys: string[] = $state([])
  /** Bumped to recompute the preview without the writer changing anything. */
  let refreshToken = $state(0)
  let inputEl: HTMLInputElement | undefined = $state()

  /** The @ mention picker: open state, query, and where the @ sits. */
  let mentionOpen = $state(false)
  let mentionQuery = $state('')
  let mentionAnchorEl = $state<HTMLDivElement | undefined>()
  const mentionPopupOptions = {
    anchor: () => mentionAnchorEl ?? null,
    maxHeight: 192,
    onOutside: closeMention,
  }
  let mentionAnchor = $state(0)
  let mentionHighlight = $state(-1)
  let mentionLoading = $state(false)
  let mentionOptions: MentionOption[] = $state([])
  /** An IME commit is text, not a shortcut: while it lasts, @ stays shut. */
  let composing = $state(false)
  let mentionTimer: ReturnType<typeof setTimeout> | undefined
  let mentionToken = 0

  interface MentionOption {
    key: string
    group: 'note' | 'corpus'
    label: string
    detail: string
    piece: ContextPiece
  }

  /**
   * The matrix is loaded whenever the answers change, not once on mount.
   *
   * Both come from a settings read the view starts asynchronously, so a panel
   * opened before it resolves would ask with `false, false` and publish a
   * matrix where nothing is available — and never ask again. The failure is
   * silent and looks exactly like a build without a credential.
   */
  $effect(() => {
    void store.loadActions(effectiveChat, hasRetrieval)
  })

  // The reasoning badge of the panel's ModelPicker, asked of the server
  // the writing agent will use (the custom endpoint only when pinned to
  // it, OpenRouter otherwise). Debounced like the Settings card.
  $effect(() => {
    if (!paramsOpen) return
    const model = (agentProvider === 'custom' ? agentCustom : agentParams.model).trim()
    const base = agentProvider === 'custom' ? agentCustomUrl : ''
    const timer = setTimeout(() => {
      agentReasoningSupport = null
      llmModelReasoningSupport(model, base)
        .catch((): ReasoningSupport => 'unknown')
        .then((support) => {
          if (
            (agentProvider === 'custom' ? agentCustom : agentParams.model).trim() === model &&
            (agentProvider === 'custom' ? agentCustomUrl : '') === base
          ) {
            agentReasoningSupport = support
          }
        })
    }, 400)
    return () => clearTimeout(timer)
  })

  onMount(() => {
    if (documentId) void store.loadPending(documentId)
    void loadAgentParams()
  })

  onDestroy(() => {
    unsubscribe()
    if (mentionTimer) clearTimeout(mentionTimer)
  })

  function evidenceOfRow(row: SuggestionRow): string {
    try {
      const evidence = JSON.parse(row.evidence_json) as Record<string, unknown>
      const parts: string[] = []
      for (const [key, value] of Object.entries(evidence)) {
        if (!Array.isArray(value) || value.length === 0) continue
        // `sent` is the record of what was actually sent (§14.3), not evidence
        // the proposal rests on: it reads as a localized phrase, never as raw
        // `sent: N`.
        if (key === 'sent') {
          const count = value.length
          parts.push(
            count === 1
              ? t('writing.agentSentCount.one')
              : t('writing.agentSentCount.other', { count: String(count) })
          )
        } else {
          parts.push(`${key}: ${value.length}`)
        }
      }
      return parts.join(' · ')
    } catch {
      return ''
    }
  }

  /**
   * The pieces the next send will carry from explicit context: the typed
   * instruction, the current selection, and whatever @ attached, minus
   * whatever × removed — through the same builder and the same identity the
   * send uses, so the chips above the input cannot describe anything else.
   *
   * The selection is read fresh on every recompute, and the editor reports
   * its changes through the version it bumps: the preview refreshes when the
   * writer types, attaches, removes, focuses the input, settles a send, or
   * moves the selection — not on every keystroke elsewhere.
   */
  function explicitPieces(): ContextPiece[] {
    // Dependencies with no other use: focusing the input and settling a send
    // both recompute the preview without the writer changing the text, and
    // the version is the editor's own word — it moves on every selection
    // change, which neither typing here nor focusing this panel can report.
    void refreshToken
    void selectionVersion
    const pieces: ContextPiece[] = []
    const directive = instruction.trim()
    if (directive) {
      pieces.push({
        kind: 'instruction',
        label: t('writing.agentContext.inputLabel'),
        text: directive,
      })
    }
    const passage = selection?.() ?? ''
    if (passage.trim()) {
      pieces.push({ kind: 'selection', label: t('writing.agentWillSend'), text: passage })
    }
    pieces.push(...attached)
    if (removedKeys.length === 0) return pieces
    const removed = new Set(removedKeys)
    return pieces.filter((piece) => !removed.has(pieceIdentity(piece)))
  }

  /** The preview, built — never a second count beside the send. */
  let preview: BuiltContext = $derived(buildContext(explicitPieces()))

  let citationsLeftOut = $derived.by(() => {
    void selectionVersion
    return preview.pieces.some((piece) => piece.kind === 'selection')
      ? (selectionCitations?.() ?? 0)
      : 0
  })

  function resetExplicit(): void {
    attached = []
    removedKeys = []
    refreshToken += 1
  }

  function removeExplicit(piece: ContextPiece): void {
    removedKeys = [...removedKeys, pieceIdentity(piece)]
  }

  /**
   * Which document a retrieved piece belongs to, for the builder's `covered`
   * rule: a note arrives whole, a corpus hit arrives as one slice. The piece
   * builders in writing-retrieval cannot say it — they keep only the identity
   * the record needs — so the tab, which holds the raw hits, tags it here,
   * at every site that turns a hit into a piece.
   */
  function withDocument(
    piece: ContextPiece,
    documentId: string | null,
    span: 'whole' | 'fragment'
  ): ContextPiece {
    return { ...piece, documentId, span }
  }

  /**
   * Asks the agent for one action over the current selection (§14).
   *
   * The context is assembled and sent in one step, and stays on screen
   * afterwards: what the writer sees under "Esto es lo que se va a enviar" is
   * the very object the request carried (§14.4).
   */
  async function ask(actionId: string) {
    if (!documentId) return
    trouble = null
    asked = null
    const passage = selection?.() ?? ''
    if (!passage.trim()) {
      store.prepare([])
      resetExplicit()
      return
    }

    // The same list the chips preview: instruction, selection and attached,
    // minus removals. What the evidence actions add below is re-derived per
    // request, which is why only the explicit part is previewed and reset.
    const pieces: ContextPiece[] = explicitPieces()

    try {
      // The three corpus evidence actions of §14.1 are the only ones that reach
      // into the corpus. The rest are about the passage itself, and retrieving
      // for them would send the writer's sources to a provider for no purpose.
      if (needsEvidence(actionId)) {
        searching = 'corpus'
        try {
          const found = await retrievePassages(passage)
          pieces.push(
            ...evidencePieces(found).map((piece, index) =>
              withDocument(piece, found[index]?.item_id ?? null, 'fragment')
            )
          )
        } finally {
          searching = null
        }
      }

      // Relating a passage to notes needs notes. With none to give, the model
      // would invent the relation, so it is not asked at all.
      if (needsNotes(actionId)) {
        const scope = writingNotes.snapshot.scope
        searching = 'notes'
        try {
          const notes = await retrieveNotes(passage, scope.length > 0 ? scope : undefined)
          if (notes.length === 0) {
            asked = 'agent_no_related_notes'
            return
          }
          pieces.push(
            ...notePieces(notes).map((piece, index) =>
              withDocument(piece, notes[index]?.itemId ?? null, 'whole')
            )
          )
        } catch (error) {
          asked = error instanceof Error ? error.message : String(error)
          return
        } finally {
          searching = null
        }
      }

      const out = await store.ask(pieces, {
        documentId,
        actionType: actionId,
        selection: passage,
        selectionAnchorJson: null,
        sourceRevision,
        // The same hash function that will be used to check the target when
        // the proposal is resolved, so the two comparisons are of like values.
        selectedContentHash: (await hashSourceText(passage)) ?? '',
      })
      if (!('id' in out)) asked = out.code
    } finally {
      // One send, one explicit context: attachments and removals applied to
      // the request that just settled, whichever way it settled — and the
      // instruction with them, so the next send starts from a clean input
      // instead of repeating an order that was already carried out.
      resetExplicit()
      instruction = ''
    }
  }

  /**
   * The hash of a proposal's target **as it stands now**.
   *
   * Sending back the hash that was stored would compare a value against itself
   * and the guard would never fire — which is precisely the bug this replaces.
   * A target that is gone, or that now occurs twice, hashes to nothing, and the
   * backend refuses to apply it.
   */
  async function currentHashOf(row: SuggestionRow): Promise<string> {
    const passage = row.original_text ?? ''
    if (!passage || !passagePresent?.(passage)) return ''
    return (await hashSourceText(passage)) ?? ''
  }

  async function resolve(row: SuggestionRow, status: 'accepted' | 'inserted_below' | 'discarded') {
    trouble = null
    echoRow = null
    const current = status === 'discarded' ? null : await currentHashOf(row)
    const out = await store.resolve(row.id, status, current)

    if (!isResolution(out)) {
      trouble = { id: row.id, code: out.code }
      return
    }
    // Only the resolution that actually changed the status carries text, which
    // is what keeps a second click from inserting the paragraph twice.
    if (out.apply && out.suggested_text) {
      if (status === 'inserted_below') {
        // «Insertar debajo» keeps the original: a proposal that starts with
        // the exact passage would duplicate it on screen, so only the
        // remainder is inserted — and a proposal that only repeats the
        // passage inserts nothing, saying so in the notice style.
        // «Aceptar/Reemplazar» stays verbatim: it swaps the passage.
        const remainder = echoRemainder(row.original_text ?? '', out.suggested_text)
        if (!remainder.trim()) {
          echoRow = row.id
        } else {
          onapply?.(row, remainder, true)
        }
      } else {
        onapply?.(row, out.suggested_text, false)
      }
    } else if (!out.apply) {
      trouble = { id: row.id, code: 'suggestion_already_resolved' }
    }
    // Applying moves the caret and discarding answers the proposal: either way
    // the editor selection is not what it was, so the chips reread it instead
    // of standing on the passage the send was about.
    refreshToken += 1
  }
  /**
   * What @ can attach (F05): the two kinds the contract models that this
   * tab can already reach — notes through the existing notes store, corpus
   * passages through the existing retrieval command. Citations and Zotero
   * metadata have no piece builder and no data in reach without new wiring,
   * so they stay out rather than arrive half-modelled.
   */
  function closeMention(): void {
    if (mentionTimer) clearTimeout(mentionTimer)
    mentionTimer = undefined
    mentionOpen = false
    mentionHighlight = -1
    mentionLoading = false
    mentionOptions = []
  }

  async function loadMentionOptions(query: string): Promise<void> {
    const token = (mentionToken += 1)
    try {
      const scope = writingNotes.snapshot.scope
      const hits = await getStore().notes.search({
        query: query || undefined,
        collectionIds: scope.length > 0 ? scope : undefined,
        limit: 8,
      })
      if (token !== mentionToken) return
      // Accent-insensitive, over label and text: «prod» finds «Producción».
      // Notes are the writer's own words, so a substring over what is already
      // in memory is the whole filter — no second backend pass.
      const folded = foldText(query).trim()
      // notePieces only reads id, title and content; the matched count below
      // orders the recall flow and never reaches the piece.
      const blanks = hits.map((hit) => ({ ...hit, matchedTerms: 1 }))
      const found = notePieces(blanks)
      const notes: MentionOption[] = found
        .map((piece, index) => ({ piece, hit: hits[index] }))
        .filter(
          ({ piece }) =>
            !folded ||
            foldText(piece.label).includes(folded) ||
            foldText(piece.text).includes(folded)
        )
        .map(({ piece, hit }) => ({
          key: `note:${piece.sourceId}`,
          group: 'note' as const,
          label: piece.label,
          detail: piece.text.slice(0, 80),
          piece: withDocument(piece, hit?.itemId ?? null, 'whole'),
        }))
      // Corpus passages arrive ranked by the retrieval itself; refiltering
      // them by substring would hide exactly the semantic hits they are for.
      // An empty query lists no corpus: the button seeds with notes and
      // typing narrows both.
      const retrieved = query.trim() ? await retrievePassages(query, 5) : []
      const corpus: MentionOption[] = evidencePieces(retrieved).map((piece, index) => ({
        // The fragment, not the asset: two slices of one asset share the
        // asset id, and keying by it alone throws each_key_duplicate the
        // moment both reach the list. The start offset tells them apart;
        // the rank keeps the key unique when the backend sends none.
        key: `corpus:${piece.sourceId}:${retrieved[index]?.start_char ?? index}`,
        group: 'corpus' as const,
        label: piece.label,
        detail: piece.text.slice(0, 80),
        piece: withDocument(piece, retrieved[index]?.item_id ?? null, 'fragment'),
      }))
      if (token !== mentionToken) return
      mentionOptions = [...notes, ...corpus]
    } catch {
      // Best effort: attaching is optional, and a failed search must read as
      // "nothing found", never as a broken input.
      if (token !== mentionToken) return
      mentionOptions = []
    } finally {
      if (token === mentionToken) mentionLoading = false
    }
  }

  function openMention(query: string, anchor: number): void {
    mentionAnchor = anchor
    mentionQuery = query
    mentionOpen = true
    mentionHighlight = -1
    mentionLoading = true
    if (mentionTimer) clearTimeout(mentionTimer)
    mentionTimer = setTimeout(() => void loadMentionOptions(query), 120)
  }

  /**
   * The @ query before the caret, if the caret sits in one. The match is
   * anchored at the caret rather than anywhere in the line, so an @ in
   * already-written prose never opens the list from afar.
   */
  function mentionAt(value: string, cursor: number): { query: string; anchor: number } | null {
    const match = value.slice(0, cursor).match(/@([^\s@]*)$/)
    if (!match) return null
    return { query: match[1] ?? '', anchor: cursor - match[0].length }
  }

  function onInstructionInput(event: Event): void {
    const el = event.currentTarget as HTMLInputElement
    instruction = el.value
    // An IME commit is text, not a shortcut: while it lasts, @ stays shut.
    if (composing) {
      closeMention()
      return
    }
    const found = mentionAt(el.value, el.selectionStart ?? el.value.length)
    if (!found) {
      closeMention()
      return
    }
    openMention(found.query, found.anchor)
  }

  function moveMention(delta: 1 | -1): void {
    if (mentionOptions.length === 0) return
    const next = mentionHighlight + delta
    mentionHighlight = (next + mentionOptions.length) % mentionOptions.length
    scrollOptionIntoView(
      document.getElementById(`writing-agent-mention-option-${mentionHighlight}`)
    )
  }

  function onInstructionKeydown(event: KeyboardEvent): void {
    // isComposing is the browser's word; `composing` is this input's, kept
    // because the synthetic events tests dispatch do not always carry the flag.
    // Either way an IME commit is text, not a shortcut: Enter stays a commit.
    if (event.isComposing || composing) return
    if (mentionOpen) {
      if (event.key === 'ArrowDown') {
        event.preventDefault()
        moveMention(1)
      } else if (event.key === 'ArrowUp') {
        event.preventDefault()
        moveMention(-1)
      } else if (event.key === 'Enter') {
        // Enter picks the highlighted option, never the first by surprise. With
        // nothing highlighted it only closes the list; the text stays.
        event.preventDefault()
        const option = mentionHighlight >= 0 ? mentionOptions[mentionHighlight] : undefined
        if (option) chooseMention(option)
        else closeMention()
      } else if (event.key === 'Escape') {
        event.preventDefault()
        closeMention()
        inputEl?.focus()
      }
      return
    }
    /**
     * The list is closed: Enter moves focus to the first action that can run.
     *
     * The input takes an optional instruction, never an order — there is no
     * send button and the agent returns a proposal, not an answer. So Enter
     * must not silently do nothing, and must never run an action by surprise:
     * it puts focus where the choice is made. With nothing runnable (no
     * model, no document) there is nowhere to go, and the notice above
     * already says why — focus stays in the input.
     */
    if (event.key === 'Enter') {
      event.preventDefault()
      const buttons = inputEl?.closest('.agent')?.querySelectorAll('.agent__actions button') ?? []
      for (const button of buttons) {
        if (button instanceof HTMLButtonElement && !button.disabled) {
          button.focus()
          return
        }
      }
    }
  }

  /**
   * Selecting inserts a chip, not text: the @query is removed and the rest
   * of the instruction stays where it was, with the caret where the query
   * was. Attaching twice attaches once — the builder would dedupe it
   * anyway, and the chips should not promise two pieces.
   */
  function chooseMention(option: MentionOption): void {
    const identity = pieceIdentity(option.piece)
    if (!attached.some((piece) => pieceIdentity(piece) === identity)) {
      attached = [...attached, option.piece]
    }
    const before = instruction.slice(0, mentionAnchor)
    const after = instruction.slice(mentionAnchor + 1 + mentionQuery.length)
    instruction = `${before}${after}`
    closeMention()
    inputEl?.focus()
    const caret = before.length
    const el = inputEl
    if (el) void tick().then(() => el.setSelectionRange(caret, caret))
  }

  /**
   * The mouse equivalent of typing @: the list opens seeded with the
   * writer's notes, and typing from there narrows both sources alike.
   */
  function openMentionFromButton(): void {
    const el = inputEl
    if (!el) {
      openMention('', instruction.length)
      return
    }
    el.focus()
    const cursor = el.selectionStart ?? instruction.length
    mentionAnchor = cursor
    instruction = `${instruction.slice(0, cursor)}@${instruction.slice(cursor)}`
    void tick().then(() => el.setSelectionRange(cursor + 1, cursor + 1))
    openMention('', cursor)
  }

  /**
   * The button shows a one-word face; the full phrasing is what a writer reads
   * on hover. An unavailable action says so there too, because a disabled
   * button receives no pointer events and cannot carry its own title.
   *
   * The long name is deliberately NOT set as an aria-label: the accessible name
   * would then be "Buscar evidencia en contra" while the visible label reads
   * "Contraevidencia", and an accessible name that does not contain its visible
   * label breaks WCAG 2.5.3. The visible text stays the accessible name.
   */
  function actionTitle(action: { id: string; available: boolean }): string {
    const full = t(`writing.agentAction.${action.id}` as I18nKey)
    return action.available ? full : `${full} · ${t('writing.agentUnavailable')}`
  }
</script>

<div class="agent">
  <!-- Model Params, inline: the gear toggles the writing-agent card from
       Configuración › Model Params, in place. No modal, no navigation. -->
  <div class="agent__topbar">
    <span class="agent__gear">
      <IconButton
        size="sm"
        variant="ghost"
        label={t('writing.agentModelParams')}
        title={t('writing.agentModelParams')}
        active={paramsOpen}
        aria-expanded={paramsOpen}
        aria-controls="writing-agent-params-panel"
        onclick={toggleParams}
      >
        <ActionIcon name="settings" size={14} />
      </IconButton>
      {#if needsConfig}
        <span class="agent__dot" data-testid="agent-params-dot" aria-hidden="true"></span>
      {/if}
    </span>
  </div>

  {#if paramsOpen}
    <section
      id="writing-agent-params-panel"
      class="agent__params"
      aria-label={t('writing.agentModelParams')}
    >
      {#if paramsLoading}
        <p class="agent__notice" role="status">{t('settings.loading')}</p>
      {:else}
        {#if paramsError}
          <p class="agent__warning" role="alert">
            {t('settings.loadError', { error: paramsError })}
          </p>
        {/if}
        <ModelParamsCard
          flow="writingAgent"
          bind:params={agentParams}
          bind:custom={agentCustom}
          provider={agentProvider}
          enabledProviders={agentEnabledProviders}
          localOffered={false}
          customUrl={agentCustomUrl}
          showAutoNote={false}
          reasoningSupport={agentReasoningSupport}
          idSuffix="agent"
          onModelPick={chooseAgentModel}
          onReset={resetAgentParams}
        />
        {#if paramsFeedback}
          <p
            class={['agent__notice', { agent__warning: paramsFeedback.tone === 'error' }]}
            role={paramsFeedback.tone === 'error' ? 'alert' : 'status'}
          >
            {paramsFeedback.text}
          </p>
        {/if}
        <div class="agent__params-actions">
          <Button
            variant="primary"
            size="sm"
            disabled={!paramsDirty || savingParams || paramsLoading}
            onclick={() => void saveAgentParams()}
          >
            {t('settings.save')}
          </Button>
          <Button variant="secondary" size="sm" onclick={openWritingAgentPrompts}>
            {t('writing.agentEditPrompts')}
          </Button>
        </div>
      {/if}
    </section>
  {/if}

  {#if !effectiveChat}
    <p class="agent__notice" role="status">{t('writing.agentNoModel')}</p>
  {:else if !hasRetrieval}
    <p class="agent__notice" role="status">{t('writing.agentNoRetrieval')}</p>
  {/if}

  {#if snapshot.error}
    <p class="agent__error" role="alert">{snapshot.error}</p>
  {/if}

  <!-- F05: the explicit context, above the input it qualifies. The chips are
       the preview — the pieces of the same buildContext output the next send
       will carry — and the input takes an optional instruction plus @ for
       attaching sources. What the model actually received stays below, in
       the record section, which is a different moment and stays untouched. -->
  <div class="agent__context-edit">
    <WritingAgentContextChips
      built={preview}
      onremove={removeExplicit}
      onempty={() => inputEl?.focus()}
    />
    <div class="agent__input-row" bind:this={mentionAnchorEl}>
      <div class="agent__input-field">
        <Input
          bind:element={inputEl}
          value={instruction}
          label={t('writing.agentContext.inputLabel')}
          placeholder={t('writing.agentContext.inputPlaceholder')}
          role="combobox"
          aria-expanded={mentionOpen}
          aria-controls="writing-agent-mention-listbox"
          aria-autocomplete="list"
          aria-activedescendant={mentionOpen && mentionHighlight >= 0
            ? `writing-agent-mention-option-${mentionHighlight}`
            : undefined}
          oninput={onInstructionInput}
          onkeydown={onInstructionKeydown}
          oncompositionstart={() => {
            composing = true
            closeMention()
          }}
          oncompositionend={() => {
            composing = false
          }}
          onfocus={() => {
            refreshToken += 1
          }}
        />
      </div>
      <Button variant="secondary" size="sm" onclick={openMentionFromButton}>
        {t('writing.agentContext.attach')}
      </Button>
    </div>
    {#if mentionOpen}
      <div class="agent__mention" {@attach fromAction(floatingPopup, () => mentionPopupOptions)}>
        <div
          id="writing-agent-mention-listbox"
          role="listbox"
          aria-label={t('writing.agentContext.sources')}
        >
          {#each mentionOptions as option, index (option.key)}
            <button
              type="button"
              role="option"
              id="writing-agent-mention-option-{index}"
              aria-selected={index === mentionHighlight}
              class={[
                'agent__mention-option',
                { 'agent__mention-option--active': index === mentionHighlight },
              ]}
              onmousedown={(event) => event.preventDefault()}
              onclick={() => chooseMention(option)}
            >
              <span class="agent__mention-kind">
                {option.group === 'note'
                  ? t('writing.agentContext.sourceNotes')
                  : t('writing.agentContext.sourceCorpus')}
              </span>
              <span class="agent__mention-label">{option.label}</span>
              <span class="agent__mention-detail">{option.detail}</span>
            </button>
          {/each}
        </div>
        {#if !mentionLoading && mentionOptions.length === 0}
          <p class="agent__notice">
            {mentionQuery
              ? t('writing.agentContext.noMatches', { query: mentionQuery })
              : t('writing.agentContext.typeToFilter')}
          </p>
        {/if}
      </div>
    {/if}
  </div>

  {#if snapshot.actions.length > 0}
    <!-- The model in one line, under the input it qualifies and above the
         buttons it sends to: the input only instructs, an action asks. -->
    <p class="agent__hint">{t('writing.agentContext.actionHint')}</p>
    <p class="agent__label">{t('writing.agentActions')}</p>
    <!-- Listed whether or not they can run. What cannot is disabled and says
         so, rather than hidden: a writer who loses a feature without being told
         goes looking for it. -->
    <ul class="agent__actions">
      {#each snapshot.actions as action (action.id)}
        <li class="agent__action" {@attach fromAction(tooltip, () => actionTitle(action))}>
          <Button
            variant="secondary"
            size="sm"
            wrap
            disabled={!action.available || snapshot.busy || searching !== null || !documentId}
            onclick={() => ask(action.id)}
          >
            {t(`writing.agentActionShort.${action.id}` as I18nKey)}
          </Button>
          {#if !action.available}
            <span class="agent__off">{t('writing.agentUnavailable')}</span>
          {/if}
        </li>
      {/each}
    </ul>
  {/if}

  <!-- Below the buttons: it comes and goes with the selection, and above them
       it would move the action the writer is about to press. -->
  {#if citationsLeftOut > 0}
    <p class="agent__notice" role="status">
      {t(
        citationsLeftOut === 1
          ? 'writing.agentCitationsLeftOut.one'
          : 'writing.agentCitationsLeftOut',
        { count: citationsLeftOut }
      )}
    </p>
  {/if}

  {#if searching}
    <!-- Named separately from the model call: looking through the corpus and
         waiting on a provider fail differently and take different amounts of
         time, and a single "working…" hides which one is happening. -->
    <p class="agent__notice" role="status">
      {t(searching === 'notes' ? 'writing.agentSearchingNotes' : 'writing.agentSearching')}
    </p>
  {:else if snapshot.busy}
    <p class="agent__notice" role="status">{t('writing.agentAsking')}</p>
  {/if}

  {#if asked}
    <p class="agent__warning" role="alert">
      {asked === 'agent_no_credential'
        ? t('writing.agentNoCredential')
        : asked === 'agent_no_related_notes'
          ? t('writing.agentNoRelatedNotes')
          : t('writing.agentFailed', { message: snapshot.error ?? asked })}
    </p>
  {/if}

  {#if snapshot.context}
    {#if snapshot.context.pieces.length === 0}
      <p class="agent__notice">{t('writing.agentNoSelection')}</p>
    {:else}
      <!-- The same object the request carried, not a description of it: §14.3
           asks for a record of what was sent, and a record assembled
           separately is a record of what someone believed was sent.

           It reads as a record rather than as a promise because an action
           prepares and sends in one press. There was a button here to look
           first; it went because the context is exactly the passage the writer
           had just selected and could see highlighted, so it previewed
           something already on screen. The day the context grows past the
           selection — corpus evidence, notes — looking before sending becomes
           worth a control again. -->
      <p class="agent__label">{t('writing.agentSent')}</p>
      <ul class="agent__context">
        {#each snapshot.context.pieces as piece (piece.kind + piece.label + piece.text)}
          <li class="agent__piece">
            <span class="agent__piece-kind">{piece.label}</span>
            <span class="agent__piece-text">{piece.text}</span>
          </li>
        {/each}
      </ul>
      <p class="agent__notice">
        {t('writing.agentChars', {
          chars: String(snapshot.context.chars),
          pieces: String(snapshot.context.pieces.length),
        })}
      </p>
      {#if snapshot.context.omitted.length > 0}
        <p class="agent__notice">
          {t('writing.agentOmitted', { count: String(snapshot.context.omitted.length) })}
        </p>
      {/if}
    {/if}
  {/if}

  <p class="agent__label">{t('writing.agentPending')}</p>
  {#if echoRow}
    <p class="agent__notice" role="status">{t('writing.agentEchoRepeat')}</p>
  {/if}
  {#if snapshot.pending.length === 0}
    <p class="agent__notice">{t('writing.agentNonePending')}</p>
  {:else}
    {#each snapshot.pending as row (row.id)}
      <Panel padding="md">
        <div class="agent__suggestion">
          {#if row.original_text}
            <p class="agent__label">{t('writing.agentOriginal')}</p>
            <blockquote class="agent__quote">{row.original_text}</blockquote>
          {/if}

          <p class="agent__label">{t('writing.agentProposed')}</p>
          <blockquote class="agent__quote agent__quote--proposed">
            {row.suggested_text}
          </blockquote>

          {#if row.rationale}
            <p class="agent__label">{t('writing.agentRationale')}</p>
            <p class="agent__notice">{row.rationale}</p>
          {/if}

          <p class="agent__label">{t('writing.agentEvidence')}</p>
          <p class="agent__notice">
            {evidenceOfRow(row) || t('writing.agentNoEvidence')}
          </p>

          {#if row.provider || row.model}
            <p class="agent__notice">
              {t('writing.agentModel', {
                provider: row.provider ?? '',
                model: row.model ?? '',
              })}
            </p>
          {/if}

          {#if trouble?.id === row.id}
            <p class="agent__warning" role="alert">
              {trouble.code === 'suggestion_target_changed'
                ? t('writing.agentTargetChanged')
                : t('writing.agentAlreadyResolved')}
            </p>
          {/if}

          <!-- The three actions §14.2 names, and no fourth that applies
               anything without being asked. -->
          <div class="agent__buttons">
            <Button
              variant="secondary"
              size="sm"
              disabled={snapshot.busy}
              onclick={() => resolve(row, 'accepted')}
            >
              {t('writing.agentReplace')}
            </Button>
            <Button
              variant="secondary"
              size="sm"
              disabled={snapshot.busy}
              onclick={() => resolve(row, 'inserted_below')}
            >
              {t('writing.agentInsertBelow')}
            </Button>
            <Button
              variant="ghost"
              size="sm"
              disabled={snapshot.busy}
              onclick={() => resolve(row, 'discarded')}
            >
              {t('writing.agentDiscard')}
            </Button>
          </div>
        </div>
      </Panel>
    {/each}
  {/if}
</div>

<style>
  .agent {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
    min-height: 0;
  }

  .agent__label {
    margin: 0;
    color: var(--color-text-muted);
    font-size: var(--font-size-2xs);
    text-transform: uppercase;
    letter-spacing: var(--letter-spacing-caps);
  }

  .agent__context {
    display: flex;
    flex-direction: column;
    gap: 2px;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  /* Commands, not cards: a dense grid of real buttons that reflows with the
     panel it lives in.

     The 120px floor is set against the panel's OWN range rather than one
     window: RESEARCH_BOUNDS is drag-resizable 200–560 with a 280 default, and
     across that the floor steps 1 / 2 / 3 columns. A 150px floor would leave a
     single column at the default width, which is the one width most writers
     never change. At 280 the two cells come out 128px wide — enough for the
     longest label, `Buscar evidencia en contra`, over two lines.

     auto-fit rather than auto-fill: a short action list should fill the row it
     is given rather than leave phantom columns beside it. */
  .agent__actions {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(120px, 1fr));
    gap: var(--space-2);
    margin: 0;
    padding: 0;
    list-style: none;
  }

  /* Grid items stretch to their row, and the button fills its item, so one
     two-line label lifts its whole row instead of leaving neighbours short. */
  .agent__action {
    display: grid;
    min-width: 0;
  }

  /* Kept for a screen reader. The same words reach a sighted reader as the
     cell's where they cannot break the grid's uniform rows — a
     disabled button does not receive pointer events, so the title belongs on
     the item around it. */
  .agent__off {
    position: absolute;
    width: 1px;
    height: 1px;
    padding: 0;
    margin: -1px;
    overflow: hidden;
    clip: rect(0, 0, 0, 0);
    clip-path: inset(50%);
    white-space: nowrap;
    border: 0;
  }

  .agent__piece {
    display: grid;
    grid-template-columns: max-content minmax(0, 1fr);
    gap: var(--space-2);
    padding: 2px var(--space-2);
    font-size: var(--font-size-2xs);
    color: var(--color-text-secondary);
  }

  .agent__piece-kind {
    color: var(--color-text-muted);
    white-space: nowrap;
  }

  .agent__piece-text {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  /* F05: the explicit context editor. Chips above, instruction input with @
     below them, actions after — the order the send is assembled in. Local
     chrome only, tokens only, no motion of its own. */
  .agent__context-edit {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
  }

  .agent__input-row {
    display: flex;
    gap: var(--space-2);
    align-items: end;
  }

  .agent__input-field {
    flex: 1;
    min-width: 0;
  }

  .agent__mention {
    z-index: var(--z-dropdown);
    box-sizing: border-box;
    width: max-content;
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-control);
    background: var(--surface-overlay);
    max-height: 12rem;
    overflow-y: auto;
    padding: var(--space-1);
  }

  .agent__mention-option {
    display: flex;
    gap: var(--space-2);
    align-items: baseline;
    width: 100%;
    padding: var(--space-1) var(--space-2);
    border: 0;
    border-radius: var(--radius-control);
    background: transparent;
    color: var(--color-text-secondary);
    font-size: var(--font-size-xs);
    line-height: var(--line-height-base);
    text-align: start;
    cursor: pointer;
  }

  .agent__mention-option--active {
    background: var(--surface-card);
    color: var(--color-text-primary);
  }

  .agent__mention-option:focus-visible {
    outline: none;
    box-shadow: var(--focus-ring);
  }

  .agent__mention-kind {
    flex: 0 0 auto;
    color: var(--color-text-muted);
    font-size: var(--font-size-2xs);
    text-transform: uppercase;
    letter-spacing: var(--letter-spacing-caps);
  }

  .agent__mention-label {
    flex: 0 1 auto;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .agent__mention-detail {
    flex: 1 1 auto;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--color-text-muted);
  }

  .agent__suggestion {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
  }

  .agent__quote {
    margin: 0;
    padding-left: var(--space-3);
    border-left: 2px solid var(--border-subtle);
    color: var(--color-text-secondary);
    /* The captured passage keeps its paragraph breaks (canonical `\n\n`):
       without pre-wrap the card collapses them into one run-on paragraph,
       which is exactly the owner report. */
    white-space: pre-wrap;
    /* Larger than the chrome around it, and deliberately so. Everything else in
       this panel is a label to be glanced at; these two blocks are prose to be
       read word by word and compared against each other, which is the whole
       decision the panel exists for. At the manuscript's own 16px they were
       12px — subordinate to the point of being squinted at. */
    font-size: var(--font-size-sm);
    line-height: var(--line-height-base);
  }

  /* Inside a suggestion everything steps up one rung, so the block reads as one
     piece of writing to judge rather than as a quotation with fine print under
     it. The rationale and what it rests on are part of the decision — §14.2
     asks for them to be *shown beside* the proposal — and at 12px they were
     read as a caption and skipped.

     Scoped to the suggestion on purpose: the same classes carry the panel's own
     notices, which are chrome and stay small. */
  .agent__suggestion .agent__notice {
    font-size: var(--font-size-sm);
  }

  .agent__suggestion .agent__label {
    font-size: var(--font-size-xs);
  }

  .agent__quote--proposed {
    border-left-color: var(--color-accent);
    color: var(--color-text-primary);
  }

  .agent__buttons {
    display: flex;
    gap: var(--space-2);
    flex-wrap: wrap;
    padding-top: var(--space-1);
  }

  .agent__notice,
  .agent__warning,
  .agent__error,
  .agent__hint {
    margin: 0;
    font-size: var(--font-size-xs);
    line-height: var(--line-height-base);
  }

  /* The interaction model in one line: the input instructs, the buttons ask.
     Muted like a notice, because it is chrome, not content. */
  .agent__hint {
    color: var(--color-text-muted);
  }

  .agent__notice {
    color: var(--color-text-muted);
  }

  .agent__warning {
    color: var(--color-warning);
  }

  .agent__error {
    color: var(--color-danger);
  }

  /* Model Params, inline: the gear sits at the head of the tab, above the
     context it qualifies. Tokens only, no motion of its own. */
  .agent__topbar {
    display: flex;
    justify-content: flex-end;
  }

  .agent__gear {
    position: relative;
    display: inline-flex;
  }

  /* Attention dot: configuration is needed before the agent can propose. */
  .agent__dot {
    position: absolute;
    top: 2px;
    right: 2px;
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--color-warning);
    pointer-events: none;
  }

  .agent__params {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
  }

  .agent__params-actions {
    display: flex;
    flex-wrap: wrap;
    justify-content: flex-end;
    align-items: stretch;
    gap: var(--space-2);
  }
</style>
