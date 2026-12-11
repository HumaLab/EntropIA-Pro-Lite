<script lang="ts">
  import { t } from '$lib/i18n'
  import { onDestroy, onMount } from 'svelte'
  import {
    bibliographySearchPassages,
    bibliographyTab,
    type BibliographyPassage,
  } from '$lib/bibliography-search'
  import {
    locationText,
    locatorOf,
    passageHeading,
    passagesNoticeKey,
    withNoticeDetail,
  } from '$lib/rag-scope'
  import { FtsSearchController } from '$lib/item-view-search'
  import { searchPreferences } from '$lib/search-preferences'
  import PassageReaderDialog from '../components/PassageReaderDialog.svelte'
  import SearchFuzzyToggle from '../components/SearchFuzzyToggle.svelte'
  import SearchMatchLine from '../components/SearchMatchLine.svelte'
  import { ActionIcon, Button, IconButton, SearchBar } from '@entropia/ui'
  import WritingSearchStatus from './WritingSearchStatus.svelte'

  // The tab's state lives in a store so it survives leaving the tab.
  const kept = bibliographyTab.state
  let query = $state(kept.query)
  let searching = $state(false)
  let selectionEmpty = $state(false)
  let passageAnswer = $state(kept.passageAnswer)
  let passagesFailed = $state(kept.passagesFailed)
  let openedPassage = $state<BibliographyPassage | null>(null)
  let cited = $state(false)
  /** Whether close variants of the words are searched too (the shared preference). */
  let fuzzy = $state(true)
  void searchPreferences.fuzzyEnabled().then((enabled) => (fuzzy = enabled))

  // Latest request wins: bumped on every keystroke and dispatch, so a slow
  // answer can neither paint nor persist over newer input or unmount.
  let searchToken = 0
  // Query of the last dispatched search; the empty sentence shows only for it.
  let dispatchedQuery = $state(kept.query)
  // Query the visible answer belongs to; restored on unmount mid-flight.
  let answeredQuery = kept.query

  async function setFuzzy(enabled: boolean): Promise<void> {
    fuzzy = enabled
    try {
      await searchPreferences.setFuzzyEnabled(enabled)
    } catch {
      // The switch still applies to this session; only remembering it failed.
    }
    if (query.trim()) {
      searchController.cancel()
      await runSearch(query.trim())
    }
  }

  interface Props {
    /** Reads the manuscript selection for anchored search (E6a). */
    getSelection?: () => string
    /** Inserts a Zotero citation at the caret. Absent when no manuscript is open. */
    oncite?: (attrs: Record<string, unknown>) => string | null
  }

  let { getSelection, oncite }: Props = $props()

  let root: HTMLElement | undefined = $state()

  // The scroll box is the research panel around the tab. Its offset is kept
  // while the tab is open and put back when the tab returns.
  onMount(() => {
    const panel = root?.closest<HTMLElement>('[role="tabpanel"]')
    if (!panel) return
    const top = bibliographyTab.state.scrollTop
    if (top > 0) requestAnimationFrame(() => (panel.scrollTop = top))
    const keep = () => bibliographyTab.patch({ scrollTop: panel.scrollTop })
    panel.addEventListener('scroll', keep, { passive: true })
    return () => panel.removeEventListener('scroll', keep)
  })

  function clearSearch(): void {
    searchToken += 1
    query = ''
    dispatchedQuery = ''
    passageAnswer = null
    passagesFailed = false
    cited = false
    searching = false
    selectionEmpty = false
    bibliographyTab.reset()
  }

  function handleClear(): void {
    searchController.cancel()
    clearSearch()
  }

  // Shared search interaction: the SearchBar reports every keystroke and the
  // controller waits out a 300ms quiet period. Only dispatches persist.
  const searchController = new FtsSearchController({
    debounceMs: 300,
    getQuery: () => query,
    setQuery: (value) => {
      query = value
      selectionEmpty = false
      searchToken += 1
    },
    reset: () => clearSearch(),
    search: (value) => void runSearch(value.trim()),
  })

  onDestroy(() => {
    searchController.cancel()
    searchToken += 1
    if (searching) bibliographyTab.patch({ query: answeredQuery })
  })

  /** Passages grouped under their work, in the order each work first appears. */
  let passageGroups = $derived.by(() => {
    const groups = new Map<
      string,
      { first: BibliographyPassage; passages: BibliographyPassage[] }
    >()
    for (const passage of passageAnswer?.passages ?? []) {
      const group = groups.get(passage.itemId)
      if (group) group.passages.push(passage)
      else groups.set(passage.itemId, { first: passage, passages: [passage] })
    }
    return [...groups.values()]
  })
  let passagesNotice = $derived(
    passagesFailed ? passagesNoticeKey('failed') : passagesNoticeKey(passageAnswer?.notice)
  )
  function passagesNoticeText(): string {
    if (!passagesNotice) return ''
    const text = t(passagesNotice)
    if (passagesFailed) return text
    return withNoticeDetail(text, passageAnswer?.notice, passageAnswer?.noticeDetail)
  }

  // Previous results stay mounted while the replacement loads; the empty
  // sentence appears only once the visible query was actually searched.
  let statusMessage = $derived.by(() => {
    if (selectionEmpty) return t('bibliography.searchSelectionEmpty')
    if (searching) return t('writing.corpusSearching')
    if (passagesFailed) return passagesNoticeText()
    if (passagesNotice) return passagesNoticeText()
    if (passageGroups.length === 0 && query.trim() && query.trim() === dispatchedQuery)
      return t('bibliography.passagesEmpty')
    return ''
  })
  let statusError = $derived(selectionEmpty || passagesFailed)

  async function runSearch(text: string): Promise<void> {
    const trimmed = text.trim()
    if (!trimmed) return
    searchToken += 1
    const token = searchToken
    dispatchedQuery = trimmed
    searching = true
    cited = false
    selectionEmpty = false
    passagesFailed = false
    bibliographyTab.patch({ query: trimmed })
    try {
      const answer = await bibliographySearchPassages(trimmed, { fuzzy })
      if (token !== searchToken) return
      passageAnswer = answer
    } catch {
      if (token !== searchToken) return
      passagesFailed = true
    }
    if (token !== searchToken) return
    searching = false
    answeredQuery = trimmed
    bibliographyTab.patch({ query: trimmed, passageAnswer, passagesFailed })
  }

  // E6a: anchored search. The manuscript selection becomes the query
  // verbatim — no hidden expansion — and only on explicit click: the
  // click is the scoped consent, the visible query box is the scope.
  async function handleSearchSelection(): Promise<void> {
    const selected = getSelection?.() ?? ''
    if (!selected.trim()) {
      selectionEmpty = true
      return
    }
    selectionEmpty = false
    searchController.cancel()
    query = selected.trim()
    await runSearch(query)
  }

  function citePassage(passage: BibliographyPassage) {
    if (!oncite || !passage.cslJson) return
    cited =
      oncite({
        sourceOrigin: 'local',
        sourceInstanceId: null,
        itemKey: passage.itemKey,
        // The catalog does not keep Zotero's item version: unknown, not zero.
        itemVersion: null,
        libraryType: passage.libraryType,
        libraryId: passage.libraryNativeId,
        metadataSnapshot: passage.cslJson,
        ...(locatorOf(passage.location) ?? {}),
      }) !== null
  }
</script>

<div class="bib-search" bind:this={root}>
  <h3 class="bib-search__title">{t('bibliography.searchTitle')}</h3>
  <p class="bib-search__hint">{t('bibliography.searchHint')}</p>
  <div class="bib-search__form">
    <div class="bib-search__field">
      <SearchBar
        value={query}
        placeholder={t('bibliography.searchPlaceholder')}
        ariaLabel={t('bibliography.searchLabel')}
        clearAriaLabel={t('topbar.searchClear')}
        debounceMs={0}
        emitSearch={false}
        onvaluechange={(next) => searchController.handleInput(next)}
        onkeydown={(event) => searchController.handleKeydown(event)}
        onclear={handleClear}
      />
    </div>
    {#if getSelection}
      <Button variant="ghost" size="sm" type="button" onclick={handleSearchSelection}>
        {t('bibliography.searchFromSelection')}
      </Button>
    {/if}
  </div>
  <!-- One switch for every search in the app (search-preferences.ts). -->
  <SearchFuzzyToggle checked={fuzzy} onchange={(checked) => void setFuzzy(checked)} />
  <p class="bib-search__consent">{t('bibliography.searchConsent')}</p>
  <WritingSearchStatus message={statusMessage} error={statusError} />

  {#if passageAnswer || passagesFailed}
    <h4 class="bib-search__section">{t('bibliography.passagesTitle')}</h4>
    {#if passageGroups.length > 0}
      <div class="bib-search__groups">
        {#each passageGroups as group (group.first.itemId)}
          <div class="bib-search__group" role="group" aria-label={group.first.title}>
            <div class="bib-search__group-head">
              <span class="bib-search__group-title">{group.first.title}</span>
              <span class="bib-search__meta">
                {passageHeading(
                  {
                    authors: group.first.authors,
                    year: group.first.year,
                    libraryName: group.first.libraryName,
                  },
                  null
                )}
              </span>
            </div>
            <ul class="bib-search__passages">
              {#each group.passages as passage (passage.chunkId)}
                <li class="bib-search__passage">
                  <span class="bib-search__passage-body">
                    <span class="bib-search__snippet">{passage.snippet}</span>
                    {#if passage.location}
                      <span class="bib-search__meta">{locationText(passage.location)}</span>
                    {/if}
                    <SearchMatchLine kind={passage.matchKind} terms={passage.matchTerms} />
                  </span>
                  <span class="bib-search__row-actions">
                    <IconButton
                      size="sm"
                      label={t('bibliography.passageOpen')}
                      onclick={() => (openedPassage = passage)}
                    >
                      <ActionIcon name="eye" size={14} />
                    </IconButton>
                    <IconButton
                      size="sm"
                      label={t('bibliography.passageCite')}
                      disabled={!oncite || !passage.cslJson}
                      onclick={() => citePassage(passage)}
                    >
                      <ActionIcon name="text-quote" size={14} />
                    </IconButton>
                  </span>
                </li>
              {/each}
            </ul>
          </div>
        {/each}
      </div>
      <p class="bib-search__notice" role="status">
        {#if cited}
          {t('writing.zoteroCited')}
        {:else if !oncite}
          {t('writing.zoteroNoDocument')}
        {/if}
      </p>
    {/if}
  {/if}
</div>

{#if openedPassage}
  {#key openedPassage.chunkId}
    <PassageReaderDialog
      chunkId={openedPassage.chunkId}
      title={openedPassage.title}
      heading={passageHeading(openedPassage, openedPassage.location)}
      fallbackSnippet={openedPassage.snippet}
      onclose={() => (openedPassage = null)}
    />
  {/key}
{/if}

<style>
  .bib-search {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
    min-height: 0;
  }

  .bib-search__title,
  .bib-search__hint,
  .bib-search__consent {
    margin: 0;
  }

  .bib-search__form {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-2);
    align-items: center;
  }

  .bib-search__field {
    flex: 1 1 12rem;
    min-width: 0;
  }

  .bib-search__consent {
    color: var(--color-text-secondary);
    font-size: var(--font-size-2xs);
    line-height: var(--line-height-base);
  }

  .bib-search__notice {
    margin-bottom: var(--space-2);
  }

  .bib-search__meta {
    margin: 0;
    color: var(--color-text-secondary);
  }

  .bib-search__section {
    margin: var(--space-3) 0 var(--space-2);
  }

  .bib-search__groups {
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
  }

  .bib-search__group-head {
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: 0 var(--space-2);
  }

  .bib-search__group-title {
    color: var(--color-text-secondary);
    font-size: var(--font-size-xs);
    font-weight: var(--font-weight-medium);
    overflow-wrap: anywhere;
  }

  .bib-search__group-head .bib-search__meta {
    font-size: var(--font-size-2xs);
  }

  .bib-search__passages {
    display: flex;
    flex-direction: column;
    gap: 2px;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  /* The same row as the Zotero tab's: text on the left, eye + quote on the right. */
  .bib-search__passage {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-2);
    padding: var(--space-1) var(--space-2);
    border-radius: var(--radius-control);
  }

  .bib-search__passage:hover {
    background: var(--color-accent-faint);
  }

  .bib-search__passage-body {
    flex: 1;
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }

  .bib-search__snippet {
    display: -webkit-box;
    -webkit-line-clamp: 3;
    line-clamp: 3;
    -webkit-box-orient: vertical;
    overflow: hidden;
    color: var(--color-text-secondary);
    font-size: var(--font-size-xs);
    overflow-wrap: anywhere;
  }

  .bib-search__passage-body .bib-search__meta {
    font-size: var(--font-size-2xs);
  }

  .bib-search__row-actions {
    flex-shrink: 0;
    display: flex;
    align-items: center;
    gap: var(--space-1);
  }
</style>
