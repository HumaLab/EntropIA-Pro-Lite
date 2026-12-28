<script lang="ts">
  /**
   * Why an acronym may stand for a full name (T3 of
   * `odd/tasks/organization-initials.md`, S1): what each factor counted and
   * added, and what else the acronym may mean. It merges nothing: the owner
   * reviews the names in the merge dialog, or discards the match.
   */
  import { Button } from '@entropia/ui'
  import type { AcronymCandidate, AcronymExplanation } from '$lib/entity-acronym'
  import { formatNumber, t } from '$lib/i18n'

  type Props = {
    candidate: AcronymCandidate
    /** Something is being saved: no other change can start. */
    busy: boolean
    onreview: () => void
    ondiscard: () => void
  }

  let { candidate, busy, onreview, ondiscard }: Props = $props()

  function effectOf({ count, points }: AcronymExplanation): 'unknown' | 'for' | 'against' | 'none' {
    // What is not known counts neither for nor against.
    if (count === null) return 'unknown'
    if (points === 0) return 'none'
    return points > 0 ? 'for' : 'against'
  }

  const factors = $derived(
    candidate.explanations.map((entry) => ({ ...entry, effect: effectOf(entry) }))
  )
</script>

<div class="acronym" role="group" aria-label={`${candidate.acronym} · ${candidate.expansion}`}>
  <p>{t('entityAcronym.description')}</p>

  <ul>
    {#each factors as { factor, count, points, effect } (factor)}
      <li data-testid="entity-acronym-factor-{factor}" data-effect={effect}>
        {#if effect === 'unknown'}
          <span>{t('entityAcronym.unknown')}</span>
        {:else}
          <span class="acronym__factor">{t(`entityAcronym.${factor}`, { count: count ?? 0 })}</span>
          <span class="acronym__points">
            {formatNumber(points, { signDisplay: 'exceptZero' })}
          </span>
        {/if}
      </li>
    {/each}
  </ul>

  {#if candidate.competing.length > 0}
    <p class="acronym__notice">
      {t('entityAcronym.alternatives', { names: candidate.competing.join(' · ') })}
    </p>
  {/if}
  {#if candidate.bothReferences}
    <p class="acronym__notice">{t('entityAcronym.reference')}</p>
  {/if}

  <div class="acronym__actions">
    <Button variant="secondary" size="sm" disabled={busy} onclick={onreview}>
      {t('entityAcronym.review')}
    </Button>
    <Button variant="ghost" size="sm" disabled={busy} onclick={ondiscard}>
      {t('entityAcronym.discard')}
    </Button>
  </div>
</div>

<style>
  .acronym {
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
    min-width: 0;
    font-family: var(--font-ui);
    font-size: var(--font-size-xs);
    color: var(--color-text-secondary);
  }

  p {
    max-width: 72ch;
    margin: 0;
    overflow-wrap: anywhere;
  }

  .acronym__notice,
  .acronym__factor,
  .acronym__points {
    color: var(--color-text-primary);
  }

  ul {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(min(100%, 16rem), 1fr));
    column-gap: var(--space-5);
    margin: 0;
    padding: 0;
    list-style: none;
  }

  li {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: var(--space-3);
    padding-block: var(--space-1);
    border-block-end: 1px solid var(--border-subtle);
  }

  .acronym__factor {
    min-width: 0;
    overflow-wrap: anywhere;
  }

  .acronym__points {
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }

  li[data-effect='for'] .acronym__points {
    color: var(--color-success);
  }

  li[data-effect='against'] .acronym__points {
    color: var(--color-danger);
  }

  .acronym__actions {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-2);
  }
</style>
