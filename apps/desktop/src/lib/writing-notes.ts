import { getStore } from '$lib/db'
import { firstVisibleAsset } from './asset-visibility'
import type { Item, Note, NoteSearchHit } from '@entropia/store'

/**
 * The Notas tab's state (plan-editor.md §6.3, §13).
 *
 * Two things this holds that the note repository cannot. The first is scope:
 * the manuscript's own collections narrow the search, because a writer looking
 * for evidence for *this* article is not looking through the whole archive —
 * §13.1 says the associations "ayudarán a filtrar el selector, pero no
 * reemplazarán la identidad del item".
 *
 * The second is the live state of the links already in the manuscript. A note
 * that has moved on since it was linked has to be reported (§13), and only
 * something that can read both the note and the snapshot can notice.
 *
 * A plain class implementing the store contract by hand, like the other stores
 * here — testable without mounting anything.
 */

export interface NotesSnapshot {
  query: string
  searching: boolean
  results: NoteSearchHit[]
  /** The note being read in full, if any. */
  open: NoteSearchHit | null
  /** Collections the manuscript is associated with; empty means the whole corpus. */
  scope: string[]
  /** Items offered as a destination for a new note (§13.1). */
  targets: Item[]
  error: string | null
}

const EMPTY: NotesSnapshot = {
  query: '',
  searching: false,
  results: [],
  open: null,
  scope: [],
  targets: [],
  error: null,
}

type Subscriber = (value: NotesSnapshot) => void

function message(error: unknown): string {
  return error instanceof Error ? error.message : String(error)
}

export class WritingNotesStore {
  #state: NotesSnapshot = { ...EMPTY }
  #subscribers = new Set<Subscriber>()
  #store: () => ReturnType<typeof getStore>
  #searchToken = 0
  #dispatchedSearch = 0
  #targetsToken = 0

  constructor(store: () => ReturnType<typeof getStore> = getStore) {
    this.#store = store
  }

  subscribe(run: Subscriber): () => void {
    this.#subscribers.add(run)
    run(this.#state)
    return () => this.#subscribers.delete(run)
  }

  #set(patch: Partial<NotesSnapshot>) {
    this.#state = { ...this.#state, ...patch }
    for (const run of this.#subscribers) run(this.#state)
  }

  get snapshot(): NotesSnapshot {
    return this.#state
  }

  /**
   * A keystroke landed: the in-flight search no longer answers anything, so
   * its answer is dropped instead of published. The backend work itself
   * cannot be recalled; only its commit is withheld.
   */
  cancelSearch(): void {
    this.#searchToken += 1
  }

  /**
   * A keystroke landed in the destination picker: the in-flight offers no
   * longer answer anything, so they are dropped instead of published.
   */
  cancelTargets(): void {
    this.#targetsToken += 1
  }

  /**
   * Narrows future searches to the manuscript's collections.
   *
   * An empty list means the whole corpus rather than nothing, which is the
   * opposite of what the repository does with an empty array — and deliberately
   * so. There, an empty scope was asked for; here, a manuscript with no
   * associated collection has simply not narrowed anything.
   */
  setScope(collectionIds: string[]): void {
    this.#set({ scope: collectionIds })
  }

  async search(rawQuery: string): Promise<void> {
    const query = rawQuery.trim()
    this.#searchToken += 1
    const token = this.#searchToken
    this.#dispatchedSearch = token

    this.#set({ query: rawQuery, searching: true, error: null })
    try {
      const results = await this.#store().notes.search({
        query: query || undefined,
        collectionIds: this.#state.scope.length > 0 ? this.#state.scope : undefined,
      })
      if (token !== this.#searchToken) return
      this.#set({ searching: false, results })
    } catch (error) {
      if (token !== this.#searchToken) return
      this.#set({ searching: false, error: message(error) })
    }
  }

  /**
   * The tab unmounted while a search retired by a later keystroke was still
   * unresolved: nothing will ever commit for it, so stop reporting it as
   * loading. A still-live dispatch is left alone — its answer lands on the
   * singleton for the remount.
   */
  settleRetiredSearch(): void {
    if (this.#dispatchedSearch === this.#searchToken) return
    if (!this.#state.searching) return
    this.#set({ searching: false })
  }

  /**
   * Items a new note could belong to (§13.1).
   *
   * `notes.item_id` is `NOT NULL` and stays that way: §13.1 forbids relaxing it
   * and forbids minting a fictitious item to carry a manuscript-only note. So
   * creating a note means choosing a real one, and this is the search that
   * offers them.
   */
  async findTargets(query: string): Promise<void> {
    this.#targetsToken += 1
    const token = this.#targetsToken
    const trimmed = query.trim()
    if (!trimmed) {
      this.#set({ targets: [] })
      return
    }
    try {
      const found = await this.#store().items.searchGlobal(trimmed, 20)
      if (token !== this.#targetsToken) return
      // The manuscript's collections narrow the list without replacing the
      // item's identity, which is exactly the role §13.1 gives them.
      const scope = this.#state.scope
      this.#set({
        targets:
          scope.length > 0 ? found.filter((item) => scope.includes(item.collectionId)) : found,
        error: null,
      })
    } catch (error) {
      if (token !== this.#targetsToken) return
      this.#set({ targets: [], error: message(error) })
    }
  }

  /**
   * Creates a note from a passage of the manuscript, on a real item.
   *
   * Returns the note so the caller can decide what to do next. It deliberately
   * does **not** insert anything back into the document: writing a passage down
   * as a note is not the same as citing it, and doing both at once would take a
   * decision that is the writer's.
   */
  async createFromSelection(input: {
    text: string
    itemId: string
    assetId?: string | null
  }): Promise<Note | null> {
    const content = input.text.trim()
    if (!content || !input.itemId) return null
    try {
      const note = await this.#store().notes.create({
        itemId: input.itemId,
        assetId: input.assetId ?? (await this.#firstAssetOf(input.itemId)),
        content,
      })
      this.#set({ error: null })
      return note
    } catch (error) {
      this.#set({ error: message(error) })
      return null
    }
  }

  /**
   * The asset a note from the manuscript is filed against.
   *
   * A note with no asset is an item-level note, and `NoteRepo.findByAsset`
   * returns those for **every** asset of the item by design. That is right for
   * a note somebody wrote while looking at the item as a whole, and wrong here:
   * a passage filed against a forty-page scan appeared forty times, once under
   * each page.
   *
   * Filing it against the item's first asset is the closest thing to the truth
   * this flow can know. The writer chose the passage and the item; which of the
   * item's pages it belongs to is not a question they were asked, and asking it
   * would be asking for a decision they cannot make from inside the manuscript.
   *
   * An item with no assets keeps a null, which is not a fallback but the
   * accurate answer: there is nothing for the note to be repeated across.
   */
  async #firstAssetOf(itemId: string): Promise<string | null> {
    try {
      const assets = await this.#store().assets.findByItem(itemId)
      // Through the same rule the viewer applies, not just the head of the
      // list: a PDF arrives as one asset per page plus the container they came
      // from, and the container sorts ahead of its own pages by path. Filing
      // the note there wrote it to the one asset nobody is ever shown — saved,
      // confirmed, and visible on none of the pages.
      return firstVisibleAsset(assets)?.id ?? null
    } catch {
      // The note matters more than where it is filed. An item-level note is
      // still a note; refusing to write it because its assets could not be read
      // would lose the passage the writer just chose.
      return null
    }
  }

  openNote(noteId: string): void {
    const found = this.#state.results.find((note) => note.id === noteId) ?? null
    this.#set({ open: found })
  }

  closeNote(): void {
    this.#set({ open: null })
  }

  /** The note as it stands now, for checking a link against its snapshot. */
  async readNote(noteId: string): Promise<{ exists: boolean; content: string | null }> {
    try {
      const found = await this.#store().notes.findById(noteId)
      return found ? { exists: true, content: found.content } : { exists: false, content: null }
    } catch {
      // Not knowing is not the same as the note being gone. Reporting a
      // deletion because a read failed would be a claim this cannot make, and
      // `resolveNoteLink` turns a null content into `unverifiable`.
      return { exists: true, content: null }
    }
  }
}

export const writingNotes = new WritingNotesStore()
