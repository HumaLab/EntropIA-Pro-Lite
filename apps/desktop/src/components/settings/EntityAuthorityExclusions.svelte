<script lang="ts">
  /** Discarded associations, each of which can be suggested again (S1). */
  import { Button, Card } from '@entropia/ui'
  import {
    restoreGroup,
    restorePair,
    type AuthorityState,
    type PairExclusion,
  } from '$lib/entity-authorities'
  import { t } from '$lib/i18n'
  import EntityAuthorityError from './EntityAuthorityError.svelte'
  import EntityPagedList from './EntityPagedList.svelte'

  type Props = {
    exclusions: PairExclusion[]
    /** Saves a change over the stored state and reports it to the parent. */
    apply: (change: (state: AuthorityState) => AuthorityState) => Promise<void>
  }

  let { exclusions, apply }: Props = $props()

  interface Discarded {
    key: string
    label: string
    group: boolean
    restore: (state: AuthorityState) => AuthorityState
  }

  let restoring = $state(false)
  let error = $state.raw<unknown>(null)

  const discarded = $derived.by((): Discarded[] => {
    const groups: Record<string, PairExclusion[]> = {}
    const pairs: Record<string, Discarded> = {}
    for (const pair of exclusions) {
      const { a, b, groupId } = pair
      if (groupId) {
        ;(groups[groupId] ??= []).push(pair)
        continue
      }
      const key = JSON.stringify([a, b])
      pairs[key] = {
        key,
        label: pairLabel(pair),
        group: false,
        restore: (state) => restorePair(state, a, b),
      }
    }
    return [
      ...Object.entries(groups).map(([groupId, members]) => ({
        key: groupId,
        label: groupLabel(members),
        group: true,
        restore: (state: AuthorityState) => restoreGroup(state, groupId),
      })),
      ...Object.values(pairs),
    ]
  })

  function pairLabel({ a, b }: PairExclusion): string {
    return `${a} ≠ ${b}`
  }

  /** The names, or the remaining pairs once one of them was restored alone. */
  function groupLabel(pairs: PairExclusion[]): string {
    const names = [...new Set(pairs.flatMap(({ a, b }) => [a, b]))]
    const complete = pairs.length === (names.length * (names.length - 1)) / 2
    return complete ? names.join(' · ') : pairs.map(pairLabel).join(', ')
  }

  async function restore(entry: Discarded): Promise<void> {
    if (restoring) return
    restoring = true
    error = null
    try {
      await apply(entry.restore)
    } catch (failure) {
      error = failure
    } finally {
      restoring = false
    }
  }
</script>

<Card>
  <section class="authority-exclusions" aria-labelledby="entity-authority-exclusions-title">
    <h2 id="entity-authority-exclusions-title">{t('entityAuthorities.exclusions.title')}</h2>
    <p>{t('entityAuthorities.exclusions.description')}</p>

    {#if error}
      <EntityAuthorityError {error} />
    {/if}

    {#if discarded.length === 0}
      <p>{t('entityAuthorities.exclusions.empty')}</p>
    {:else}
      <EntityPagedList
        kind="exclusions"
        items={discarded}
        text={(entry) => entry.label}
        flagged={(entry) => entry.group}
      >
        {#snippet children(page)}
          <ul>
            {#each page as entry (entry.key)}
              <li>
                <span class="authority-exclusions__entry">
                  <span class="authority-exclusions__kind">
                    {entry.group
                      ? t('entityAuthorities.exclusions.group')
                      : t('entityAuthorities.exclusions.pair')}
                  </span>
                  <span class="authority-exclusions__names">{entry.label}</span>
                </span>
                <Button
                  variant="secondary"
                  size="sm"
                  disabled={restoring}
                  aria-label={t('entityAuthorities.exclusions.restoreAria', { names: entry.label })}
                  onclick={() => void restore(entry)}
                >
                  {t('entityAuthorities.exclusions.restore')}
                </Button>
              </li>
            {/each}
          </ul>
        {/snippet}
      </EntityPagedList>
    {/if}
  </section>
</Card>

<style>
  .authority-exclusions {
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
    padding: var(--space-5);
    font-family: var(--font-ui);
    font-size: var(--font-size-sm);
    color: var(--color-text-secondary);
  }

  h2,
  p {
    margin: 0;
  }

  h2 {
    font-size: var(--font-size-lg);
    color: var(--color-text-primary);
  }

  /* As many columns as the window has room for. */
  ul {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(min(100%, 18rem), 1fr));
    gap: var(--space-2);
    margin: 0;
    padding: 0;
    list-style: none;
  }

  li {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-2);
    min-width: 0;
    padding: var(--space-2);
    border: 1px solid var(--color-hairline);
    border-radius: var(--radius-control);
    background: var(--color-surface-raised);
  }

  .authority-exclusions__entry {
    display: flex;
    flex: 1 1 10rem;
    flex-direction: column;
    min-width: 0;
  }

  .authority-exclusions__kind {
    font-size: var(--font-size-xs);
    color: var(--color-text-muted);
  }

  .authority-exclusions__names {
    color: var(--color-text-primary);
    overflow-wrap: anywhere;
  }
</style>
