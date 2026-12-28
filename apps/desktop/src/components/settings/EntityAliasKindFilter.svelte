<script lang="ts" generics="T extends { id: string; alias: string; canonical: string }">
  /**
   * Type filter of the saved aliases (T6 of `odd/tasks/laboratory-navigation.md`,
   * S4). It is independent of the type the screen shows: the alias list is one
   * for the whole archive. `children` draws the rows of the chosen type, and gets
   * the type too, so the list can go back to its first page when it changes.
   */
  import { Button, Select } from '@entropia/ui'
  import { untrack, type Snippet } from 'svelte'
  import { loadAliasKinds, type AliasKind } from '$lib/entity-alias-kinds'
  import type { DistinctReader } from '$lib/entity-distinct'
  import { matchLabel } from '$lib/entity-match-labels'
  import { ENTITY_VIEW_KINDS, messageOf } from '$lib/entity-typed-ui'
  import { t } from '$lib/i18n'

  type Props = {
    /** Every saved alias; a new array means they were read again. */
    rows: readonly T[]
    /**
     * Hands over the reads of the load that brought `rows`, at most once: any
     * later read, a retry included, gets none and reads the archive again.
     */
    takeReads?: () => DistinctReader | undefined
    refreshing?: boolean
    children: Snippet<[readonly T[], string]>
  }

  let { rows, takeReads, refreshing = false, children }: Props = $props()

  let chosen = $state('all')
  /** Types by row and names, so an edited alias does not keep its old ones. */
  let known = $state.raw<ReadonlyMap<string, ReadonlySet<string>> | null>(null)
  let failure = $state<string | null>(null)
  let attempt = $state(0)

  const options = $derived([
    { value: 'all', label: t('entityAliases.kinds.all') },
    ...ENTITY_VIEW_KINDS.map((kind) => ({ value: kind, label: t(`entityTyped.kind.${kind}`) })),
    { value: 'other' satisfies AliasKind, label: t('entityAliases.kinds.other') },
  ])
  const label = $derived(t('entityAliases.kinds.label'))
  const chosenLabel = $derived(options.find(({ value }) => value === chosen)?.label ?? '')

  /** A row whose types are not known stays: hiding it would misclassify it. */
  const matching = $derived(
    chosen === 'all' || !known
      ? rows
      : rows.filter((row) => known?.get(keyOf(row))?.has(chosen) ?? true)
  )

  function keyOf({ id, alias, canonical }: T): string {
    return JSON.stringify([id, alias, canonical])
  }

  async function read(asked: readonly T[], isCurrent: () => boolean): Promise<void> {
    try {
      const kinds = await loadAliasKinds(asked, takeReads?.())
      if (!isCurrent()) return
      known = new Map(
        asked.flatMap((row) => {
          const found = kinds.get(row.id)
          return found ? [[keyOf(row), found] as const] : []
        })
      )
      failure = null
    } catch (reason) {
      if (!isCurrent()) return
      known = null
      failure = messageOf(reason)
    }
  }

  // Follows the saved rows and archive revisions: neither the search nor the chosen type reads again.
  $effect(() => {
    if (refreshing) return
    void attempt
    const asked = rows
    let current = true
    untrack(() => void read(asked, () => current))
    return () => {
      current = false
    }
  })
</script>

<div class="kind-filter">
  <div class="kind-filter__control">
    <Select
      size="sm"
      {label}
      aria-label={t('entityAliases.kinds.current', { label, kind: chosenLabel })}
      {options}
      disabled={!known}
      bind:value={chosen}
    />
    {#if failure !== null}
      <p role="status">{t('entityAliases.kinds.error', { error: failure })}</p>
      <Button variant="secondary" size="sm" onclick={() => (attempt += 1)}>
        {matchLabel('retry')}
      </Button>
    {/if}
  </div>

  {@render children(matching, chosen)}
</div>

<style>
  .kind-filter {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
    min-width: 0;
    font-family: var(--font-ui);
  }

  .kind-filter__control {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-2);
    min-width: 0;
  }

  p {
    flex: 1 1 14rem;
    min-width: 0;
    margin: 0;
    font-size: var(--font-size-xs);
    color: var(--color-text-secondary);
    overflow-wrap: anywhere;
  }
</style>
