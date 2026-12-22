/**
 * Data for the Inicio (home) view: the corpus-wide stats line and the merged
 * "recent activity" list across collections, writing documents and research
 * jobs (odd/tasks/home-view.md, T2).
 */

import { invoke } from '@tauri-apps/api/core'
import type { CorpusStats } from '@entropia/store'
import { getStore } from './db'
import { researchList } from './research'
import type { View } from './navigation'

export interface HomeCollectionSource {
  id: string
  name: string
  updatedAt: number
  itemCount: number
}

export interface HomeWritingDocumentSource {
  id: string
  title: string
  updated_at: number
  /** Returned with the document row — reused here for the Continuar word count (T3f). */
  current_content_json: string
}

export interface HomeResearchJobSource {
  id: string
  title: string
}

/** One row from `ItemRepo.findRecentActivity` — a document, not a workspace. */
export interface HomeRecentActivitySource {
  id: string
  title: string
  collectionId: string
  collectionName: string
  /** What happened last: an `asset_process_events.process` name. */
  process: string
  activityAt: number
}

export type HomeRecentEntryKind = 'collection' | 'writing' | 'research'

export interface HomeRecentEntry {
  kind: HomeRecentEntryKind
  id: string
  title: string
  /** Item count for a collection; `null` for writing documents and research jobs. */
  size: number | null
  /**
   * The word count for a writing document's manuscript, computed from its
   * already-loaded `current_content_json` (T3f). `null` for a collection or
   * research entry, and for a writing entry outside the top CONTINUAR_LIMIT slots shown in
   * Continuar — see {@link attachContinuarWordCounts}.
   */
  wordCount: number | null
  /**
   * `null` when the source carries no modified time at all — today, only
   * research jobs (`ResearchJobSummary` has no timestamp field; research.ts
   * is owned by another session and is not modified here). Entries with a
   * `null` timestamp always sort after every timestamped entry.
   */
  updatedAt: Date | null
  view: View
}

export interface HomeRecentSources {
  collections: HomeCollectionSource[]
  writing: HomeWritingDocumentSource[]
  research: HomeResearchJobSource[]
}

/**
 * Merges the three home-relevant sources into one list sorted by modified
 * time, most recent first. Pure and side-effect free so ordering, mixing,
 * missing timestamps and empty inputs can be tested directly.
 */
export function mergeRecentActivity(sources: HomeRecentSources): HomeRecentEntry[] {
  const collectionEntries: HomeRecentEntry[] = sources.collections.map((collection) => ({
    kind: 'collection',
    id: collection.id,
    title: collection.name,
    size: collection.itemCount,
    wordCount: null,
    updatedAt: new Date(collection.updatedAt),
    view: { name: 'collection', id: collection.id, collectionName: collection.name },
  }))

  // wordCount is computed later, and only for the entries that make it into
  // Continuar's top CONTINUAR_LIMIT (attachContinuarWordCounts) — never here, where every
  // writing document in the workspace would pay for the walk.
  const writingEntries: HomeRecentEntry[] = sources.writing.map((document) => ({
    kind: 'writing',
    id: document.id,
    title: document.title,
    size: null,
    wordCount: null,
    updatedAt: new Date(document.updated_at),
    view: { name: 'writing', documentId: document.id, documentTitle: document.title },
  }))

  const researchEntries: HomeRecentEntry[] = sources.research.map((job) => ({
    kind: 'research',
    id: job.id,
    title: job.title,
    size: null,
    wordCount: null,
    updatedAt: null,
    view: { name: 'investigation', jobId: job.id, title: job.title },
  }))

  return [...collectionEntries, ...writingEntries, ...researchEntries].sort((a, b) => {
    if (a.updatedAt && b.updatedAt) return b.updatedAt.getTime() - a.updatedAt.getTime()
    if (a.updatedAt && !b.updatedAt) return -1
    if (!a.updatedAt && b.updatedAt) return 1
    return 0
  })
}

/**
 * Counts words in a manuscript's canonical JSON — packages/ui's
 * `CanonicalDocument` envelope, `{ schemaVersion, doc }`, where `doc` is a
 * Tiptap/ProseMirror document tree (T3f).
 *
 * Pure and tolerant on purpose: this runs over `current_content_json` exactly
 * as stored, without going through `parseCanonical` (which validates against
 * the live Tiptap schema and is overkill for a display-only count). Invalid
 * JSON or an unrecognised shape yields `null` rather than throwing, so one
 * malformed manuscript never breaks the Continuar panel — that entry simply
 * shows no word-count datum.
 */
export function countManuscriptWords(input: unknown): number | null {
  let candidate: unknown = input
  if (typeof input === 'string') {
    try {
      candidate = JSON.parse(input)
    } catch {
      return null
    }
  }
  if (typeof candidate !== 'object' || candidate === null) return null

  let count = 0
  const walk = (node: unknown): void => {
    if (Array.isArray(node)) {
      for (const child of node) walk(child)
      return
    }
    if (typeof node !== 'object' || node === null) return
    const record = node as { text?: unknown; content?: unknown }
    if (typeof record.text === 'string') {
      count += record.text.split(/\s+/u).filter((word) => word.length > 0).length
    }
    if (Array.isArray(record.content)) walk(record.content)
  }

  const envelope = candidate as { doc?: unknown }
  walk(envelope.doc ?? candidate)
  return count
}

/**
 * Whether a writing document's *stored* title should be shown as untitled
 * (T3f). Moved to `$lib/writing` (this module already imports `writing` from
 * there, so the reverse import would be circular) and re-exported here so
 * every existing caller of `$lib/home`'s `isUntitledWritingTitle` keeps
 * working unchanged.
 */
export { isUntitledWritingTitle } from './writing'

/** How many entries Continuar shows; the word counts below follow it. */
export const CONTINUAR_LIMIT = 4

/**
 * Attaches a word-count datum to the writing entries that will actually be
 * shown in Continuar (the first `limit` slots of the already-sorted list),
 * leaving every other entry untouched. Kept separate from
 * {@link mergeRecentActivity} so the (comparatively expensive) manuscript
 * walk never runs for a writing document that Continuar will not display.
 */
export function attachContinuarWordCounts(
  entries: HomeRecentEntry[],
  writingSources: HomeWritingDocumentSource[],
  limit = CONTINUAR_LIMIT
): HomeRecentEntry[] {
  const contentById = new Map(writingSources.map((doc) => [doc.id, doc.current_content_json]))
  return entries.map((entry, index) => {
    if (index >= limit || entry.kind !== 'writing') return entry
    const json = contentById.get(entry.id)
    if (json === undefined) return entry
    return { ...entry, wordCount: countManuscriptWords(json) }
  })
}

/**
 * One entry in "Actividad reciente": a document recently imported or worked
 * on (OCR, transcription, a text or image edit). Kept as its own shape (not
 * folded into {@link HomeRecentEntry}) so the two panels can never
 * accidentally show the same kind of thing — Continuar resumes a workspace
 * (collection/writing/research), Actividad reciente reports what changed in
 * the corpus (documents).
 */
export interface HomeActivityEntry {
  id: string
  title: string
  collectionName: string
  process: string
  activityAt: Date
  view: View
}

/** Pure and side-effect free: the repository already returns newest first. */
export function mapRecentActivity(sources: HomeRecentActivitySource[]): HomeActivityEntry[] {
  return sources.map((source) => ({
    id: source.id,
    title: source.title,
    collectionName: source.collectionName,
    process: source.process,
    activityAt: new Date(source.activityAt),
    view: {
      name: 'item',
      collectionId: source.collectionId,
      collectionName: source.collectionName,
      itemId: source.id,
      itemTitle: source.title,
    },
  }))
}

/**
 * A source that fails to load reports its error here instead of the snapshot
 * rejecting outright (T3l): `stats` failing must not blank Continuar or
 * Actividad, and vice versa. `continuar` covers all three of Continuar's
 * inputs (collections, writing, research) as one panel-level error, since
 * they render as a single list. Absent keys mean that source loaded fine
 * (whether or not it had anything to contribute).
 */
export interface HomeSnapshotErrors {
  stats?: string
  continuar?: string
  activity?: string
}

export interface HomeSnapshot {
  /** `null` when the corpus-stats query failed — see {@link HomeSnapshotErrors.stats}. */
  stats: CorpusStats | null
  /** Up to 3 resumable workspaces — collections, writing documents, research. */
  continuar: HomeRecentEntry[]
  /** Up to 5 documents recently imported or worked on — never the same entities as Continuar. */
  activity: HomeActivityEntry[]
  isFirstRun: boolean
  errors: HomeSnapshotErrors
}

export interface HomePanels {
  stats: { stats: CorpusStats | null; error: string | null }
  continuar: { continuar: HomeRecentEntry[]; isFirstRun: boolean; error: string | null }
  activity: { activity: HomeActivityEntry[]; error: string | null }
}

type PanelHandlers = { [Panel in keyof HomePanels]?: (result: HomePanels[Panel]) => void }
type ProcessingHandlers = Pick<PanelHandlers, 'stats' | 'activity'>
type ContinuarProgress = (entries: HomeRecentEntry[]) => void

function errorMessage(caught: unknown): string {
  return caught instanceof Error ? caught.message : String(caught)
}

/** Never throws: a corpus-stats failure is reported, not thrown (T3l). */
async function loadCorpusStats(store: ReturnType<typeof getStore>): Promise<HomePanels['stats']> {
  try {
    return { stats: await store.items.getCorpusStats(), error: null }
  } catch (caught) {
    return { stats: null, error: errorMessage(caught) }
  }
}

/** Never throws: a collections-load failure is reported, not thrown (T3l). */
async function loadCollectionSources(
  store: ReturnType<typeof getStore>
): Promise<{ sources: HomeCollectionSource[]; error: string | null }> {
  try {
    const sources = await store.collections.findAllWithItemCounts()
    return { sources, error: null }
  } catch (caught) {
    return { sources: [], error: errorMessage(caught) }
  }
}

/** Never throws: a source that fails to load is treated as empty, error reported (T3l). */
async function loadWritingSources(): Promise<{
  sources: HomeWritingDocumentSource[]
  error: string | null
}> {
  try {
    // Read this request's active rows, not Writing's shared snapshot, which
    // can still hold old documents after a failed or overlapping read.
    const sources = await invoke<HomeWritingDocumentSource[]>('writing_list_documents', {
      statuses: ['active'],
    })
    return { sources, error: null }
  } catch (caught) {
    const error =
      caught && typeof caught === 'object' && 'message' in caught
        ? String(caught.message)
        : errorMessage(caught)
    return { sources: [], error }
  }
}

/** Never throws: a source that fails to load is treated as empty, error reported (T3l). */
async function loadResearchSources(): Promise<{
  sources: HomeResearchJobSource[]
  error: string | null
}> {
  try {
    const response = await researchList()
    return {
      sources: response.jobs.map((job) => ({ id: job.id, title: job.title })),
      error: null,
    }
  } catch (caught) {
    return { sources: [], error: errorMessage(caught) }
  }
}

/** Never throws: a source that fails to load is treated as empty, error reported (T3l). */
async function loadRecentActivity(
  store: ReturnType<typeof getStore>
): Promise<HomePanels['activity']> {
  try {
    return { activity: mapRecentActivity(await store.items.findRecentActivity(5)), error: null }
  } catch (caught) {
    return { activity: [], error: errorMessage(caught) }
  }
}

async function loadContinuar(
  store: ReturnType<typeof getStore>,
  onProgress?: ContinuarProgress
): Promise<HomePanels['continuar']> {
  const sources: HomeRecentSources = { collections: [], writing: [], research: [] }
  const entries = () => attachContinuarWordCounts(mergeRecentActivity(sources), sources.writing)
  let pending = 3
  function datedReady(added: number) {
    if (--pending > 0 && added > 0) onProgress?.(entries())
  }

  const [collectionsResult, writingResult, researchResult] = await Promise.all([
    loadCollectionSources(store).then((result) => {
      sources.collections = result.sources
      datedReady(result.sources.length)
      return result
    }),
    loadWritingSources().then((result) => {
      sources.writing = result.sources
      datedReady(result.sources.length)
      return result
    }),
    loadResearchSources().then((result) => {
      pending--
      return result
    }),
  ])

  // Undated research jobs belong only in the complete list, after dated rows.
  sources.research = researchResult.sources
  const continuar = entries()
  const error = collectionsResult.error ?? writingResult.error ?? researchResult.error
  // A failed source must never read as "the archive is empty" (T3l).
  return { continuar, isFirstRun: error === null && continuar.length === 0, error }
}

function loadProcessingPanels(store: ReturnType<typeof getStore>, handlers: ProcessingHandlers) {
  return Promise.all([
    loadCorpusStats(store).then((result) => {
      handlers.stats?.(result)
      return result
    }),
    loadRecentActivity(store).then((result) => {
      handlers.activity?.(result)
      return result
    }),
  ])
}

/** Processing changes affect the corpus totals and item activity, not the workspace list. */
export async function refreshHomeProcessing(handlers: ProcessingHandlers): Promise<void> {
  await loadProcessingPanels(getStore(), handlers)
}

/** Publishes settled panels and, on request, dated Continuar rows before completion. */
export async function loadHomeSnapshot(
  handlers: PanelHandlers & { continuarProgress?: ContinuarProgress } = {}
): Promise<HomeSnapshot> {
  const store = getStore()
  const continuarRead = loadContinuar(store, handlers.continuarProgress).then((result) => {
    handlers.continuar?.(result)
    return result
  })
  // Drizzle dispatches the collection query via a thenable. Let it enter the
  // shared UI connection queue before the raw scans, without awaiting its rows.
  await Promise.resolve()
  const [continuar, [stats, activity]] = await Promise.all([
    continuarRead,
    loadProcessingPanels(store, handlers),
  ])

  const errors: HomeSnapshotErrors = {}
  if (stats.error) errors.stats = stats.error
  if (continuar.error) errors.continuar = continuar.error
  if (activity.error) errors.activity = activity.error

  return {
    stats: stats.stats,
    continuar: continuar.continuar,
    activity: activity.activity,
    isFirstRun: continuar.isFirstRun,
    errors,
  }
}

/**
 * Re-evaluates the embedding units parked when the embedding configuration
 * changed (`pausedEmbeddings`) under the current configuration. They never
 * resume on their own: the new configuration may be a paid provider, so the
 * click is the consent. Resolves to how many units were requeued.
 */
export async function resumePausedEmbeddings(): Promise<number> {
  return invoke<number>('processing_resume_paused_embeddings')
}
