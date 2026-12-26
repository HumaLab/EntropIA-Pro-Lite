import { invoke } from '@tauri-apps/api/core'
import type { ModelRoute } from './model-fields'
import type { ReasoningChoice } from './settings'

export interface RagSourceProvenance {
  retrievalUnit: string
  sourceKind: string
  sourceId: string
  chunkIds: string[]
  startChar: number
  endChar: number
}

export interface RagSource {
  /** 1-based index matching [n] citations in the answer text. */
  index: number
  assetId: string
  itemId: string
  itemTitle: string
  collectionId: string
  collectionName: string
  snippet: string
  score: number
  startSeconds: number | null
  endSeconds: number | null
  provenance: RagSourceProvenance | null
  /**
   * Present only for a passage of a Zotero library (Biblioteca scope). Absent
   * or null means a corpus source, which is also what every conversation
   * persisted before Biblioteca existed reads as.
   */
  bibliography?: RagBibliographySource | null
}

/** `pages` for a PDF, `paragraphs` for an HTML snapshot (it has no real pages). */
export interface RagBibliographyLocation {
  kind: 'pages' | 'paragraphs'
  from: number
  to: number
}

export interface RagBibliographySource {
  /** Reopens the passage on this device; the catalog is local-only. */
  chunkId: string
  itemKey: string
  libraryName: string
  libraryType: string
  libraryNativeId: string
  /** CSL family names, comma-separated; may be empty. */
  authors: string
  year: number | null
  location: RagBibliographyLocation | null
}

/** Where a question looks. Corpus is what the chat always did. */
export type RagScope = 'corpus' | 'biblioteca' | 'both'

/** One Zotero library as the backend names it (`user`/`group` + native id). */
export interface RagLibraryRef {
  libraryType: string
  libraryId: string
}

export interface RagAnswer {
  contextUsage?: {
    modelId: string
    inputTokens: number | null
    contextLimit?: number | null
  } | null
  answer: string
  sources: RagSource[]
  model: string
  /**
   * The engine that actually answered: `openrouter`, `custom` or `local`
   * (ENT-004b D3). `llm_mode=auto` may fall back to the local Gemma when
   * no remote provider is usable, so the UI reads what ran here instead
   * of inferring it from the settings. Wire name `engineUsed`.
   * Optional: answers from before the backend reported it carry none.
   */
  engineUsed?: string | null
  /**
   * Id real de la conversación persistida. `null` cuando la persistencia
   * falló después de una respuesta exitosa del LLM: la respuesta vale,
   * pero no hay id que adoptar.
   */
  conversationId: string | null
  /**
   * Why the Biblioteca leg contributed nothing (`no_library_synced`,
   * `no_embeddings`, `embedding_unavailable`, `failed`). Absent when it ran
   * normally or the scope did not ask for it.
   */
  bibliographyNotice?: string | null
  /** Short, key-free cause behind `failed` / `embedding_unavailable`. */
  bibliographyNoticeDetail?: string | null
  /**
   * What corpus retrieval gave up for this answer (e.g. `whole_pages_only`:
   * no resolvable embedding space, so whole pages were retrieved instead of
   * passages). Absent when retrieval ran complete. Not displayed yet (F4).
   */
  retrievalDegradation?: RagDegradation[]
}

export interface RagDegradation {
  code: string
  detail: string
}

export interface RagConversationSummary {
  id: string
  title: string
  createdAt: number
  updatedAt: number
  messageCount: number
}

export interface RagMessage {
  id: string
  role: 'user' | 'assistant'
  content: string
  sources: RagSource[]
  createdAt: number
}

export interface RagConversation {
  id: string
  title: string
  messages: RagMessage[]
}

export interface RagComposerRoute {
  endpointId?: string
  provider: ModelRoute
  modelId: string
  reasoning: ReasoningChoice
}

export function ragComposerRoute(): Promise<RagComposerRoute> {
  return invoke<RagComposerRoute>('rag_composer_route')
}

/** What `rag_ask` rejects with when the person cancelled the question. */
export const RAG_CANCELLED = 'rag_cancelled'

/**
 * Stops waiting for the question sent with this `requestId`. `false` when its
 * answer is already stored and about to arrive.
 */
export function ragCancel(requestId: string): Promise<boolean> {
  return invoke<boolean>('rag_cancel', { requestId })
}

export interface RagAskOptions {
  /** Names the question so {@link ragCancel} can stop it. */
  requestId?: string
  expectedProvider?: ModelRoute
  expectedEndpointId?: string
  modelOverride?: string
  reasoning?: ReasoningChoice
  scope?: RagScope
  /** Libraries to search; absent or empty means every synced one. */
  libraries?: RagLibraryRef[] | null
  /** Corpus collections to search; absent, null or empty means all of them. */
  collections?: string[] | null
}

export function ragAsk(
  question: string,
  conversationId?: string,
  topK?: number,
  options: RagAskOptions = {}
): Promise<RagAnswer> {
  return invoke<RagAnswer>('rag_ask', {
    question,
    conversationId,
    topK,
    ...(options.requestId ? { requestId: options.requestId } : {}),
    ...(options.expectedEndpointId ? { expectedEndpointId: options.expectedEndpointId } : {}),
    ...(options.expectedProvider ? { expectedProvider: options.expectedProvider } : {}),
    ...(options.modelOverride !== undefined ? { modelOverride: options.modelOverride } : {}),
    ...(options.reasoning !== undefined ? { reasoning: options.reasoning } : {}),
    scope: options.scope,
    libraries: options.libraries ?? undefined,
    collections: options.collections ?? undefined,
  })
}

/**
 * Documents with text on this device and how many of them have indexed
 * passages. The rest are retrieved as whole pages; passages are local to each
 * device, so coverage is too.
 */
export interface RagChunkCoverage {
  assetsWithText: number
  assetsWithChunks: number
}

export function ragChunkCoverage(): Promise<RagChunkCoverage> {
  return invoke<RagChunkCoverage>('rag_chunk_coverage')
}

/**
 * Documents whose passages are still waiting or being computed: their new text
 * is not found by passage yet. Reads only the processing queue, so it is cheap
 * to re-read while the queue works.
 */
export function ragEmbeddingQueue(): Promise<number> {
  return invoke<number>('rag_embedding_queue')
}

/** List persisted conversations ordered by updatedAt DESC. */
export function ragListConversations(): Promise<RagConversationSummary[]> {
  return invoke<RagConversationSummary[]>('rag_list_conversations')
}

/** Search persisted conversation titles and user/assistant message text. */
export function ragSearchConversations(query: string): Promise<RagConversationSummary[]> {
  return invoke<RagConversationSummary[]>('rag_search_conversations', {
    query: query.trim(),
  })
}

/** Fetch one conversation with its messages in order. */
export function ragGetConversation(conversationId: string): Promise<RagConversation> {
  return invoke<RagConversation>('rag_get_conversation', { conversationId })
}

export function ragDeleteConversation(conversationId: string): Promise<void> {
  return invoke<void>('rag_delete_conversation', { conversationId })
}

/**
 * Asks the backend to auto-title a freshly created conversation with the same
 * OpenRouter configuration the chat itself uses. Resolves to the persisted
 * title, or `null` when nothing was written (no API key, timeout, provider
 * error, invalid/generic title, or a title the user already owns). A `null`
 * result is the expected fallback path, not a failure.
 */
export function ragGenerateConversationTitle(conversationId: string): Promise<string | null> {
  return invoke<string | null>('rag_generate_conversation_title', { conversationId })
}

export function ragRenameConversation(conversationId: string, title: string): Promise<void> {
  return invoke<void>('rag_update_conversation_title', {
    conversationId,
    title: title.trim(),
  })
}
