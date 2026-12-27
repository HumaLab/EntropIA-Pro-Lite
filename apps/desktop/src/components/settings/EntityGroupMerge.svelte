<script lang="ts">
  /**
   * Merges several groups of one type by hand (S3 of
   * `odd/tasks/alias-merge-direction.md`): the owner looks for the groups, picks
   * the canonical name and sees exactly which names become its aliases and which
   * stay out, before anything is saved. It starts with the group it was opened
   * from and those of `related`; the canonical name is never picked beforehand.
   * The archive is read on opening and again before writing.
   */
  import { Button, Dialog, RadioCard, RadioGroup, SearchBar } from '@entropia/ui'
  import { onMount } from 'svelte'
  import { SvelteSet } from 'svelte/reactivity'
  import {
    isChosen,
    loadMergeSnapshot,
    matchesGroup,
    planMerge,
    type MergeKind,
    type MergeSnapshot,
  } from '$lib/entity-group-merge'
  import { matchLabel } from '$lib/entity-match-labels'
  import { keyOf, type MergeGroup } from '$lib/entity-typed-match'
  import type { TypedSuggestions } from '$lib/entity-typed-suggestions.svelte'
  import { messageOf } from '$lib/entity-typed-ui'
  import { t } from '$lib/i18n'

  type Props = {
    kind: MergeKind
    /** A name of the group it was opened from. */
    start: string
    /** Names whose groups are chosen too when it opens. */
    related?: readonly string[]
    typed: TypedSuggestions
    /** Something is being saved: no other change can start. */
    busy: boolean
    /** A revision may close the preview before the save reports its result. */
    onclose: (saved: boolean, problem?: string) => void
  }

  let { kind, start, related = [], typed, busy, onclose }: Props = $props()

  const PAGE_SIZE = 10
  const uid = $props.id()

  let snapshot = $state.raw<MergeSnapshot | null>(null)
  let checking = $state(true)
  let checkError = $state<string | null>(null)
  /** Why the merge was refused. */
  let error = $state<string | null>(null)
  let saving = $state(false)
  let disposed = false
  let query = $state('')
  let limit = $state(PAGE_SIZE)
  let picked = $state<string | null>(null)
  /** A name of each chosen group, so the choice outlives the search and a new read. */
  // Only what it opens with; the owner chooses the rest.
  // svelte-ignore state_referenced_locally
  const selected = new SvelteSet([start, ...related].map(keyOf))
  let searchInput: HTMLInputElement | undefined

  const chosen = $derived(snapshot?.groups.filter((group) => isChosen(group, selected)) ?? [])
  const available = $derived(
    snapshot?.groups.filter((group) => !isChosen(group, selected) && matchesGroup(group, query)) ??
      []
  )
  const names = $derived(chosen.flatMap((group) => group.names))
  const canonical = $derived(picked !== null && names.includes(picked) ? picked : null)
  const plan = $derived(
    snapshot && canonical !== null ? planMerge(snapshot, selected, canonical) : null
  )

  /** Reads the archive again, keeping what is on screen meanwhile. */
  async function check(): Promise<void> {
    checking = true
    checkError = null
    try {
      snapshot = await loadMergeSnapshot(kind)
    } catch (failure) {
      snapshot = null
      checkError = messageOf(failure)
    } finally {
      checking = false
    }
  }

  function searchFor(next: string): void {
    query = next
    limit = PAGE_SIZE
  }

  function add(group: MergeGroup): void {
    error = null
    selected.add(keyOf(group.names[0]!))
    // The button just used is gone: the next step is another search.
    searchInput?.focus()
  }

  function remove(group: MergeGroup): void {
    error = null
    for (const name of group.names) selected.delete(keyOf(name))
    searchInput?.focus()
  }

  async function confirm(): Promise<void> {
    if (!plan?.bridges || busy || checking) return
    saving = true
    error = null
    const problem = await typed.mergeGroups(kind, plan, selected)
    saving = false
    if (problem === null || disposed) {
      onclose(problem === null, problem ?? undefined)
      return
    }
    error = problem
    await check()
  }

  function mentionsOf({ mentions: count }: MergeGroup): string {
    return t(`entityAliases.suggestions.mentions.${count === 1 ? 'one' : 'other'}`, { count })
  }

  onMount(() => {
    void check()
    return () => {
      disposed = true
    }
  })
</script>

{#snippet groupRow(group: MergeGroup, action: 'add' | 'remove', run: (group: MergeGroup) => void)}
  {const [first, ...rest] = $derived(group.names)}
  <li class="merge__group">
    <span class="merge__names">
      <span class="merge__name">{first}</span>
      <span>{[...rest, mentionsOf(group)].join(' · ')}</span>
    </span>
    <Button
      variant={action === 'add' ? 'secondary' : 'ghost'}
      size="sm"
      aria-label={`${t(`entityGroupMerge.${action}`)} ${first}`}
      disabled={busy}
      onclick={() => run(group)}
    >
      {t(`entityGroupMerge.${action}`)}
    </Button>
  </li>
{/snippet}

<Dialog
  size="lg"
  title={t('entityGroupMerge.title')}
  description={t('entityGroupMerge.description')}
  eyebrow={t(`entityTyped.kind.${kind}`)}
  dismissible={!saving}
  dismissOnBackdrop={false}
  onclose={() => onclose(false)}
>
  <div class="merge">
    {#if error}
      <p class="surface-message surface-message--error" role="alert">{error}</p>
    {/if}
    {#if checkError}
      <p class="surface-message surface-message--error" role="alert">
        {t('entityTyped.checkError', { error: checkError })}
      </p>
      <div>
        <Button variant="secondary" size="sm" disabled={busy} onclick={() => void check()}>
          {matchLabel('retry')}
        </Button>
      </div>
    {/if}

    <div class="merge__columns">
      <section aria-labelledby={`${uid}-available`}>
        <h4 id={`${uid}-available`}>{t('entityGroupMerge.available')}</h4>
        <SearchBar
          size="sm"
          value={query}
          emitSearch={false}
          autocomplete="off"
          spellcheck={false}
          ariaLabel={t('entityGroupMerge.search')}
          placeholder={t('entityGroupMerge.search')}
          clearAriaLabel={t('entityAliases.list.clear', { list: t('entityGroupMerge.available') })}
          inputRef={(element) => (searchInput = element)}
          onvaluechange={searchFor}
          onclear={() => searchFor('')}
        />
        {#if snapshot && available.length === 0}
          <p role="status">{t('entityGroupMerge.empty')}</p>
        {/if}
        <ul>
          {#each available.slice(0, limit) as group (group.names[0])}
            {@render groupRow(group, 'add', add)}
          {/each}
        </ul>
        {#if available.length > limit}
          <div>
            <Button variant="ghost" size="sm" onclick={() => (limit += PAGE_SIZE)}>
              {t('entityGroupMerge.more')}
            </Button>
          </div>
        {/if}
      </section>

      <div class="merge__choice">
        <section aria-labelledby={`${uid}-selected`}>
          <h4 id={`${uid}-selected`}>{t('entityGroupMerge.selected')}</h4>
          <ul>
            {#each chosen as group (group.names[0])}
              {@render groupRow(group, 'remove', remove)}
            {/each}
          </ul>
        </section>

        {#if names.length > 0}
          <RadioGroup
            variant="list"
            label={t('entityGroupMerge.canonical')}
            disabled={busy}
            bind:value={
              () => canonical ?? undefined,
              (next) => {
                error = null
                picked = next ?? null
              }
            }
          >
            {#each names as name (name)}
              <RadioCard value={name} label={name} />
            {/each}
          </RadioGroup>
        {/if}

        {#if plan?.canonicalProblem}
          <p id={`${uid}-problem`}>{plan.canonicalProblem}</p>
        {/if}
        {#if plan && plan.eligible.length > 0}
          <section aria-labelledby={`${uid}-eligible`}>
            <h4 id={`${uid}-eligible`}>{t('entityGroupMerge.eligible')}</h4>
            <ul>
              {#each plan.eligible as name (name)}
                <li class="merge__edge">
                  <span class="merge__name">{name}</span>
                  <span aria-hidden="true">→</span>
                  <span>{plan.canonical}</span>
                </li>
              {/each}
            </ul>
          </section>
        {/if}
        {#if plan && !plan.canonicalProblem && plan.pending.length > 0}
          <section aria-labelledby={`${uid}-pending`}>
            <h4 id={`${uid}-pending`}>{t('entityGroupMerge.pending')}</h4>
            <ul>
              {#each plan.pending as { name, problem } (name)}
                <li class="merge__names">
                  <span class="merge__name">{name}</span>
                  <span>{problem}</span>
                </li>
              {/each}
            </ul>
          </section>
        {/if}
      </div>
    </div>
  </div>

  {#snippet footer()}
    <p class="merge__status" role="status">
      {#if saving}
        {t('entityAliases.suggestions.accepting')}
      {:else if checking}
        {t('entityGroupMerge.checking')}
      {:else if plan && !plan.canonicalProblem && !plan.bridges}
        {t('entityGroupMerge.noBridge')}
      {/if}
    </p>
    <Button variant="secondary" disabled={saving} onclick={() => onclose(false)}>
      {t('entityGroupMerge.cancel')}
    </Button>
    <Button
      variant="primary"
      aria-describedby={plan?.canonicalProblem ? `${uid}-problem` : undefined}
      disabled={busy || checking || !plan?.bridges}
      onclick={() => void confirm()}
    >
      {t('entityGroupMerge.confirm')}
    </Button>
  {/snippet}
</Dialog>

<style>
  .merge,
  section,
  .merge__choice {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
    min-width: 0;
  }

  .merge {
    gap: var(--space-3);
    font-size: var(--font-size-xs);
    color: var(--color-text-secondary);
  }

  /* Side by side when each keeps a readable width, stacked otherwise. */
  .merge__columns {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(min(100%, 20rem), 1fr));
    align-items: start;
    gap: var(--space-5);
  }

  .merge__choice {
    gap: var(--space-4);
  }

  h4,
  p,
  ul {
    margin: 0;
    padding: 0;
    list-style: none;
    overflow-wrap: anywhere;
  }

  h4 {
    font-size: var(--font-size-xs);
    font-weight: var(--font-weight-medium);
    letter-spacing: normal;
    color: var(--color-text-secondary);
  }

  li {
    padding-block: var(--space-1);
    border-block-start: 1px solid var(--border-subtle);
  }

  .merge__group {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-2);
  }

  .merge__names {
    display: flex;
    flex-direction: column;
    min-width: 0;
    overflow-wrap: anywhere;
  }

  .merge__name {
    font-size: var(--font-size-sm);
    color: var(--color-text-primary);
  }

  .merge__edge {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: var(--space-1) var(--space-2);
    overflow-wrap: anywhere;
  }

  .merge__status {
    flex: 1 1 12rem;
    align-self: center;
    font-size: var(--font-size-xs);
    color: var(--color-text-secondary);
  }
</style>
