import { getStore } from '$lib/db'
import { readPageSource } from './page-text'
import { visibleAssets } from './asset-visibility'
import { getAssetPathLabel } from './item-metadata'
import { getHighlightTerms, type HighlightSegment } from './item-view-search'
import { fetchSearchSnippets } from './search-snippets'
import { SearchPreferences, searchPreferences } from './search-preferences'

/**
 * The Corpus tab's state (plan-editor.md §6.3, §10.1).
 *
 * # What this is not
 *
 * It is not a retrieval engine. Unit 4 is explicit that a second one must not
 * be written, so every search here goes through `store.fts` — the same index,
 * the same sanitising and the same strict-then-relaxed strategy the item view
 * already uses. What this store adds is only what Escritura needs on top:
 * hydrating a hit into something citable, and walking down to the page whose
 * text a citation will quote.
 *
 * # Why the walk goes item, then page
 *
 * `fts_items` is indexed per item and is contentless — the text lives in
 * `extractions`, one row per asset. And an asset *is* a page: migration 0024
 * gives `assets.page_number`, so a PDF arrives already split. So a hit names an
 * item, the item offers its pages, and the page carries the text. That chain is
 * also exactly the anchor a citation stores, which is why the panel is built
 * along it rather than flattening it.
 *
 * A plain class implementing the store contract by hand, like `WritingStore`
 * and the other global stores here — deliberately not a `.svelte.ts`, so it is
 * testable without mounting anything.
 */

const SEARCH_LIMIT = 20

/** One search hit, hydrated into something a writer can act on. */
export interface CorpusHit {
  itemId: string
  title: string
  /** Not nullable: `items.collection_id` is `NOT NULL` in the schema. */
  collectionId: string
  rank: number
  /**
   * Set only when the search did not find the words as typed: the close
   * variants this document holds instead (an OCR misreading, or the spelling
   * a typo was corrected to). Shown so the writer knows why it is here.
   */
  foundAs?: string[]
  /**
   * The passage around the first match, matched words marked, so the writer
   * can choose what to cite without opening each document. Absent when the
   * passage could not be read.
   */
  snippet?: HighlightSegment[]
}

/** Reads the passage each hit matched; `fetchSearchSnippets` in the app. */
export type CorpusSnippetReader = (
  itemIds: string[],
  terms: string[]
) => Promise<Map<string, HighlightSegment[]>>

/** One page of an open item. The asset is the page (migration 0024). */
export interface CorpusPage {
  assetId: string
  pageNumber: number | null
  /** `assets.type`: 'image' | 'pdf' | 'audio'. */
  type: string
  /** The file's name, which is what names a page that has no number. */
  name: string
  /** Where the file is, for the regions the rendered OCR crops out of it. */
  path: string
}

export interface CorpusOpenItem {
  itemId: string
  title: string
  collectionId: string
  /**
   * What a citation keeps so the export can name the archive the document is
   * in. Null when the collection could not be read: the citation still works,
   * it only names less.
   */
  collectionName: string | null
}

export interface CorpusSnapshot {
  query: string
  searching: boolean
  results: CorpusHit[]
  openItem: CorpusOpenItem | null
  pages: CorpusPage[]
  openPageId: string | null
  /** The extracted text of the open page. Empty when there is none to quote. */
  pageText: string
  /**
   * Where the page text came from. OCR output is rendered; a transcription is
   * shown as it is. Null when there is no text.
   */
  pageTextKind: 'extraction' | 'transcription' | null
  error: string | null
  /** Whether close variants are searched too (the shared preference). */
  fuzzy: boolean
  /**
   * Words to mark in the open page: the ones searched for, plus the variants
   * this document was found as — so an approximate find shows where
   * `crocitto` is, not only that it is somewhere.
   */
  highlight: string[]
}

const EMPTY: CorpusSnapshot = {
  query: '',
  searching: false,
  results: [],
  openItem: null,
  pages: [],
  openPageId: null,
  pageText: '',
  pageTextKind: null,
  error: null,
  fuzzy: true,
  highlight: [],
}

type Subscriber = (value: CorpusSnapshot) => void

function message(error: unknown): string {
  return error instanceof Error ? error.message : String(error)
}

export class WritingCorpusStore {
  #state: CorpusSnapshot = { ...EMPTY }
  #subscribers = new Set<Subscriber>()
  #store: () => ReturnType<typeof getStore>
  /**
   * Which search is the current one. Typing fast starts several; without this
   * the slowest wins and the panel shows results for a query the writer has
   * already moved on from.
   */
  #searchToken = 0
  /**
   * The token of the last dispatched search. A newer input bumps #searchToken
   * without dispatching (the debounce gap), so a live token below it means
   * the in-flight search was retired and will never land.
   */
  #liveToken = 0
  #prefs: SearchPreferences
  /** Read once, on the first search: after that the state is the truth. */
  #prefsLoaded: Promise<void> | null = null
  #snippets: CorpusSnippetReader

  constructor(
    store: () => ReturnType<typeof getStore> = getStore,
    prefs: SearchPreferences = searchPreferences,
    snippets: CorpusSnippetReader = fetchSearchSnippets
  ) {
    this.#store = store
    this.#prefs = prefs
    this.#snippets = snippets
  }

  /** Reads the saved switch, once, so the panel shows it before any search. */
  loadPreferences(): Promise<void> {
    this.#prefsLoaded ??= this.#prefs.fuzzyEnabled().then((fuzzy) => this.#set({ fuzzy }))
    return this.#prefsLoaded
  }

  /** Turns approximate search on or off, remembers it, and searches again. */
  async setFuzzy(fuzzy: boolean): Promise<void> {
    await this.loadPreferences()
    this.#set({ fuzzy })
    try {
      await this.#prefs.setFuzzyEnabled(fuzzy)
    } catch (error) {
      // The switch still applies to this session; only remembering it failed.
      this.#set({ error: message(error) })
    }
    await this.search(this.#state.query)
  }

  subscribe(run: Subscriber): () => void {
    this.#subscribers.add(run)
    run(this.#state)
    return () => this.#subscribers.delete(run)
  }

  #set(patch: Partial<CorpusSnapshot>) {
    this.#state = { ...this.#state, ...patch }
    for (const run of this.#subscribers) run(this.#state)
  }

  get snapshot(): CorpusSnapshot {
    return this.#state
  }

  /**
   * Retires the in-flight search the moment the query moves on.
   *
   * The controller debounces keystrokes, so a new input arrives long before
   * its search is dispatched — and incrementing the token only at dispatch
   * leaves that gap unguarded: a slow search answering the previous query
   * would still commit while the box already shows the next one. Bumping the
   * token here, and nothing else, makes that late completion land on a
   * retired token and get discarded. The next dispatched search bumps again
   * and proceeds normally; clearing does too, so a cleared panel stays empty.
   */
  invalidateInflightSearch(): void {
    this.#searchToken += 1
  }

  /**
   * Settles a loading flag whose search can no longer land: the tab unmounted
   * with debounced input still pending, so the pending dispatch was dropped
   * and the retired in-flight search was discarded. A no-op unless the last
   * dispatch was retired after it — a live search still owns the flag and a
   * settled panel has nothing to settle.
   */
  abandonRetiredSearch(): void {
    if (!this.#state.searching) return
    if (this.#liveToken === this.#searchToken) return
    this.#set({ searching: false })
  }

  async search(rawQuery: string): Promise<void> {
    const query = rawQuery.trim()
    this.#searchToken += 1
    this.#liveToken = this.#searchToken
    const token = this.#searchToken

    if (!query) {
      this.#set({ query: rawQuery, searching: false, results: [], error: null })
      return
    }

    this.#set({ query: rawQuery, searching: true, error: null })
    try {
      await this.loadPreferences()
      const store = this.#store()
      // Only documents with text: one nothing was read from has nothing to
      // quote, and would otherwise match by its title alone.
      const hits = await store.fts.search(query, SEARCH_LIMIT, {
        withTextOnly: true,
        fuzzy: this.#state.fuzzy,
      })
      const hydrated = await Promise.all(
        hits.map(async (hit) => {
          const item = await store.items.findById(hit.itemId)
          // A hit whose item is gone is dropped rather than rendered as a blank
          // row: the index can outlive what it points at.
          if (!item) return null
          return {
            itemId: hit.itemId,
            title: item.title,
            collectionId: item.collectionId,
            rank: hit.rank,
            ...(hit.approximate ? { foundAs: hit.variants ?? [] } : {}),
          } satisfies CorpusHit
        })
      )
      if (token !== this.#searchToken) return
      const results = hydrated.filter((hit): hit is CorpusHit => hit !== null)
      // The same passages the item view's search shows. Variants count as
      // terms: an approximate hit holds the variant, not the word typed.
      const terms = [
        ...new Set([...getHighlightTerms(query), ...results.flatMap((hit) => hit.foundAs ?? [])]),
      ]
      const snippets = await this.#snippets(
        results.map((hit) => hit.itemId),
        terms
      )
      if (token !== this.#searchToken) return
      this.#set({
        searching: false,
        results: results.map((hit) => {
          const snippet = snippets.get(hit.itemId)
          return snippet ? { ...hit, snippet } : hit
        }),
      })
    } catch (error) {
      if (token !== this.#searchToken) return
      this.#set({ searching: false, error: message(error) })
    }
  }

  /** Opens an item and lists the pages a citation could point at. */
  async openItem(itemId: string): Promise<void> {
    try {
      const store = this.#store()
      const item = await store.items.findById(itemId)
      if (!item) {
        this.#set({ error: `no item ${itemId}` })
        return
      }
      // Only what the viewer shows: a split PDF also holds the container its
      // pages came from, which has no text of its own (asset-visibility.ts).
      const assets = visibleAssets(await store.assets.findByItem(itemId))
      const pages = assets
        .map((asset) => ({
          assetId: asset.id,
          pageNumber: asset.pageNumber ?? null,
          type: asset.type,
          // As imported: without the prefix storage adds to keep names unique.
          name: getAssetPathLabel(asset.path),
          path: asset.path,
        }))
        .sort((a, b) => (a.pageNumber ?? 0) - (b.pageNumber ?? 0))

      const collectionName = await store.collections
        .findById(item.collectionId)
        .then((collection) => collection?.name ?? null)
        .catch(() => null)

      const hit = this.#state.results.find((result) => result.itemId === itemId)
      this.#set({
        highlight: [...getHighlightTerms(this.#state.query), ...(hit?.foundAs ?? [])],
        openItem: {
          itemId,
          title: item.title,
          collectionId: item.collectionId,
          collectionName,
        },
        pages,
        openPageId: null,
        pageText: '',
        pageTextKind: null,
        error: null,
      })
      // Most items are one scan or one recording: there is nothing to choose,
      // so the text is shown at once instead of behind a single button.
      const only = pages.length === 1 ? pages[0] : undefined
      if (only) await this.openPage(only.assetId)
    } catch (error) {
      this.#set({ error: message(error) })
    }
  }

  /**
   * Reads the page's text — what a citation quotes and anchors into. OCR for a
   * page, the transcription for an audio: the same rule the citation check
   * follows later (see page-text.ts).
   */
  async openPage(assetId: string): Promise<void> {
    try {
      const source = await readPageSource(this.#store(), assetId)
      // A page with no text is not a failure. It has simply never been read,
      // and there is nothing to quote from it yet.
      this.#set({
        openPageId: assetId,
        pageText: source?.text ?? '',
        pageTextKind: source?.kind ?? null,
        error: null,
      })
    } catch (error) {
      this.#set({ openPageId: assetId, pageText: '', pageTextKind: null, error: message(error) })
    }
  }

  closeItem(): void {
    this.#set({
      openItem: null,
      pages: [],
      openPageId: null,
      pageText: '',
      pageTextKind: null,
      highlight: [],
    })
  }
}

export const writingCorpus = new WritingCorpusStore()

type Translate = (key: string, params?: Record<string, string>) => string

/**
 * How a page is named in the Corpus tab: by its number when it has one, and
 * otherwise by its file — a scan, a photo or a recording is better known by
 * its name than by "no page number", which reads like something is missing.
 */
export function corpusPageLabel(page: CorpusPage, t: Translate): string {
  if (page.pageNumber !== null) return t('writing.corpusPage', { page: String(page.pageNumber) })
  return page.name || t('writing.corpusPageUnnumbered')
}
