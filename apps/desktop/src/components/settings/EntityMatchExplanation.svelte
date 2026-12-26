<script lang="ts">
  /** Why a pair got its score: what each factor added, took away or lacked (S6). */
  import type { MatchFactor, scoreMatch } from '$lib/entity-match-score'
  import { formatNumber, t } from '$lib/i18n'

  let { result }: { result: ReturnType<typeof scoreMatch> } = $props()

  type Effect = 'for' | 'against' | 'none' | 'missing' | 'blocks' | 'notCounted'

  function effectOf({ factor, value, contribution }: MatchFactor): Effect {
    if (value === null) return 'missing'
    if (result.veto) return factor === 'time' ? 'blocks' : 'notCounted'
    if (contribution > 0) return 'for'
    return contribution < 0 ? 'against' : 'none'
  }

  const rows = $derived(result.factors.map((entry) => ({ ...entry, effect: effectOf(entry) })))
  const hasMissing = $derived(rows.some(({ effect }) => effect === 'missing'))

  function points(value: number): string {
    return formatNumber(value, { maximumFractionDigits: 1, signDisplay: 'exceptZero' })
  }
</script>

<div class="match-explanation">
  <p class="match-explanation__head">
    <strong>{t('entityMatch.explain.score', { score: Math.round(result.score) })}</strong>
    <span>
      {t('entityMatch.explain.coverage', { percent: Math.round(result.coverage * 100) })}
    </span>
  </p>

  {#if result.veto}
    <p class="match-explanation__veto">
      {t('entityMatch.explain.veto', { years: result.veto.gapYears })}
    </p>
  {:else if result.contradictory}
    <p>{t('entityMatch.explain.contradictory')}</p>
  {:else if !result.suggested}
    <p>{t('entityMatch.explain.belowMinimum')}</p>
  {/if}

  <ul>
    {#each rows as { factor, contribution, effect } (factor)}
      <li data-testid="entity-match-factor-{factor}" data-effect={effect}>
        <span class="match-explanation__factor">{t(`entityMatch.factor.${factor}`)}</span>
        <span class="match-explanation__effect">{t(`entityMatch.effect.${effect}`)}</span>
        {#if effect === 'for' || effect === 'against' || effect === 'none'}
          <span class="match-explanation__points">{points(contribution)}</span>
        {/if}
        <span class="match-explanation__bar" aria-hidden="true">
          <span style:inline-size="{Math.min(100, Math.abs(contribution))}%"></span>
        </span>
      </li>
    {/each}
  </ul>

  {#if hasMissing}
    <p class="match-explanation__note">{t('entityMatch.explain.missingNote')}</p>
  {/if}
</div>

<style>
  .match-explanation {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
    min-width: 0;
    font-family: var(--font-ui);
    font-size: var(--font-size-xs);
    color: var(--color-text-secondary);
  }

  p {
    margin: 0;
  }

  .match-explanation__head {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: var(--space-1) var(--space-3);
  }

  .match-explanation__head strong {
    font-size: var(--font-size-sm);
    color: var(--color-text-primary);
  }

  .match-explanation__veto {
    color: var(--color-danger);
  }

  ul {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(min(100%, 13rem), 1fr));
    gap: var(--space-2) var(--space-4);
    margin: 0;
    padding: 0;
    list-style: none;
  }

  li {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto auto;
    gap: var(--space-1) var(--space-2);
    align-items: baseline;
  }

  .match-explanation__factor {
    color: var(--color-text-primary);
    overflow-wrap: anywhere;
  }

  .match-explanation__points {
    min-width: 3ch;
    font-variant-numeric: tabular-nums;
    text-align: end;
    color: var(--color-text-primary);
  }

  .match-explanation__bar {
    grid-column: 1 / -1;
    height: 3px;
    overflow: hidden;
    border-radius: var(--radius-control);
    background: var(--color-hairline);
  }

  .match-explanation__bar span {
    display: block;
    height: 100%;
    background: var(--color-success);
  }

  li[data-effect='against'] .match-explanation__bar span {
    background: var(--color-danger);
  }

  li[data-effect='blocks'] .match-explanation__effect {
    color: var(--color-danger);
  }

  .match-explanation__note {
    color: var(--color-text-muted);
  }
</style>
