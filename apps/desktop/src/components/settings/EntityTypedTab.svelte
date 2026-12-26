<script lang="ts">
  /**
   * What guides the suggestions of one type of entity that is not a person: its
   * reference names and the place catalogue, or the written forms that count as
   * the same date or time. The suggestions themselves are in the list all types
   * share (`EntitySuggestions`).
   *
   * The parent mounts one of these per type (`{#key kind}`).
   */
  import { Disclosure } from '@entropia/ui'
  import type { TypedKind } from '$lib/entity-typed-match'
  import type { TypedSuggestions } from '$lib/entity-typed-suggestions.svelte'
  import { isTemporalKind } from '$lib/entity-typed-ui'
  import { t } from '$lib/i18n'
  import EntityTypedCatalogue from './EntityTypedCatalogue.svelte'
  import EntityTypedExamples from './EntityTypedExamples.svelte'
  import EntityTypedReferences from './EntityTypedReferences.svelte'

  let { kind, typed }: { kind: TypedKind; typed: TypedSuggestions } = $props()

  let catalogueOpen = $state(false)
  const references = $derived(typed.stateOf(kind))
</script>

<div class="typed-tab">
  {#if isTemporalKind(kind)}
    <Disclosure variant="card" summary={t('entityTyped.examples.title')}>
      <EntityTypedExamples {kind} />
    </Disclosure>
  {:else if references}
    <Disclosure variant="card" summary={t('entityAuthorities.title')}>
      <EntityTypedReferences
        authorities={references.authorities}
        apply={(change) => typed.apply(kind, change)}
      />
    </Disclosure>
  {/if}
  {#if kind === 'place'}
    <Disclosure variant="card" summary={t('entityTyped.catalogue.title')} bind:open={catalogueOpen}>
      {#if typed.geo && catalogueOpen}
        <EntityTypedCatalogue entries={typed.geo} />
      {:else if catalogueOpen}
        <p>{typed.geoError ?? t('entityTyped.catalogue.loading')}</p>
      {/if}
    </Disclosure>
  {/if}
</div>

<style>
  .typed-tab {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
    min-width: 0;
    font-family: var(--font-ui);
  }

  p {
    margin: 0;
    font-size: var(--font-size-sm);
    color: var(--color-text-secondary);
    overflow-wrap: anywhere;
  }
</style>
