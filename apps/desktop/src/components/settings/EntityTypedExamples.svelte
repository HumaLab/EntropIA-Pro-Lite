<script lang="ts">
  /** Which written forms of a date or time count as the same one, by example. */
  import { parseTemporal } from '$lib/entity-temporal'
  import { TEMPORAL_EXAMPLES, type TemporalViewKind } from '$lib/entity-typed-ui'
  import { t } from '$lib/i18n'

  let { kind }: { kind: TemporalViewKind } = $props()

  const examples = $derived(TEMPORAL_EXAMPLES[kind])
  /** The forms under the name the parser gives them, so this never misleads. */
  const groups = $derived.by(() => {
    const byCanonical: Record<string, string[]> = {}
    for (const form of examples.forms) {
      const canonical = parseTemporal(form)?.canonical
      if (canonical) (byCanonical[canonical] ??= []).push(form)
    }
    return Object.entries(byCanonical)
  })
</script>

<div class="typed-examples">
  <p>{t('entityTyped.examples.description')}</p>
  <dl>
    {#each groups as [canonical, forms] (canonical)}
      <div>
        <dt>{canonical}</dt>
        <dd>{forms.join(' · ')}</dd>
      </div>
    {/each}
    <div>
      <dt class="typed-examples__unresolved">{t('entityTyped.examples.unresolved')}</dt>
      <dd>{examples.ambiguous}</dd>
    </div>
  </dl>
</div>

<style>
  .typed-examples {
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
    font-family: var(--font-ui);
    font-size: var(--font-size-sm);
    color: var(--color-text-secondary);
  }

  p,
  dl,
  dd {
    margin: 0;
  }

  dl > div {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-1) var(--space-4);
    padding-block: var(--space-2);
    border-block-start: 1px solid var(--border-subtle);
  }

  dt {
    flex: 0 1 14rem;
    color: var(--color-text-primary);
    font-weight: var(--font-weight-medium);
  }

  .typed-examples__unresolved {
    color: var(--color-text-secondary);
    font-weight: var(--font-weight-normal);
  }

  dd {
    flex: 1 1 14rem;
    min-width: 0;
    overflow-wrap: anywhere;
  }
</style>
