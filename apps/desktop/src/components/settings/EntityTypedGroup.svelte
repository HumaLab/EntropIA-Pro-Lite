<script lang="ts">
  /**
   * One open suggestion: its canonical name and what can be merged into it. A
   * name another type of entity uses is never merged, because aliases apply to
   * the whole archive. The names are checked while it is open, not beforehand:
   * there can be thousands of groups. The parent checks again before writing.
   */
  import { normalizeEntityAliasKey } from '@entropia/store'
  import { Button, SelectTrigger, ToolbarMenu, type ToolbarMenuItem } from '@entropia/ui'
  import type { EntityAliasSuggestion } from '$lib/entity-alias-suggestions'
  import { matchLabel } from '$lib/entity-match-labels'
  import type { TypedKind } from '$lib/entity-typed-match'
  import { checkTypedMerge } from '$lib/entity-typed-store'
  import { messageOf, type AliasGuard } from '$lib/entity-typed-ui'
  import { t } from '$lib/i18n'

  type Props = {
    kind: TypedKind
    group: EntityAliasSuggestion
    guard: AliasGuard
    /** Something is being saved: no other change can start. */
    busy: boolean
    /** This group is the one being merged. */
    accepting: boolean
    onaccept: (canonical: string, variants: string[]) => void
    ondiscard: () => void
    ondiscardname: (name: string) => void
  }

  let { kind, group, guard, busy, accepting, onaccept, ondiscard, ondiscardname }: Props = $props()

  const uid = $props.id()
  let chosen = $state<string | null>(null)
  /** Names other types use, or null until the archive was read. */
  let taken = $state.raw<ReadonlySet<string> | null>(null)
  let checkError = $state<string | null>(null)
  let lastCheck = 0

  const names = $derived([group.canonical, ...group.variants])
  const canonical = $derived(chosen && names.includes(chosen) ? chosen : group.canonical)
  const canonicalProblem = $derived(collision(canonical) ?? guard.canonicalProblem(canonical))
  const members = $derived(
    names
      .filter((name) => normalizeEntityAliasKey(name) !== normalizeEntityAliasKey(canonical))
      .map((name) => ({ name, problem: collision(name) ?? guard.variantProblem(name, canonical) }))
  )
  const mergeable = $derived(members.filter(({ problem }) => !problem).map(({ name }) => name))
  const blocked = $derived(taken === null || canonicalProblem !== null)

  const canonicalItems = $derived(
    names.map((name): ToolbarMenuItem => ({
      kind: 'radio',
      id: name,
      label: name,
      checked: name === canonical,
      onselect: () => (chosen = name),
    }))
  )

  // The names follow from what was last read, so each reload checks them again.
  $effect(() => {
    void check(names)
  })

  function collision(name: string): string | null {
    return taken?.has(name) ? t('entityTyped.collision', { name }) : null
  }

  async function check(toCheck: string[]): Promise<void> {
    const current = ++lastCheck
    taken = null
    checkError = null
    try {
      const found: string[] = []
      if (!(await checkTypedMerge(kind, toCheck))) {
        // Only now is it worth asking which of them it is.
        for (const name of toCheck) {
          if (!(await checkTypedMerge(kind, [name]))) found.push(name)
        }
      }
      if (current === lastCheck) taken = new Set(found)
    } catch (failure) {
      if (current === lastCheck) checkError = messageOf(failure)
    }
  }
</script>

<div class="typed-group">
  <div class="typed-group__canonical">
    <span class="typed-group__label">{t('entityAliases.suggestions.canonicalLabel')}</span>
    <ToolbarMenu label={t('entityAliases.suggestions.canonicalLabel')} items={canonicalItems}>
      {#snippet trigger(props, { open })}
        <SelectTrigger
          {...props}
          {open}
          label={canonical}
          aria-label={t('entityAliases.suggestions.canonicalAria', { canonical })}
          disabled={busy}
        />
      {/snippet}
    </ToolbarMenu>
    {#if canonicalProblem}
      <p id={`${uid}-problem`}>{canonicalProblem}</p>
    {/if}
  </div>

  <ul>
    {#each members as { name, problem } (name)}
      <li>
        <span class="typed-group__member">
          <span class="typed-group__name">{name}</span>
          {#if problem}
            <span>{problem}</span>
          {/if}
        </span>
        <span class="typed-group__actions">
          <Button
            variant="secondary"
            size="sm"
            aria-label={t('entityTyped.acceptNameAria', { name, canonical })}
            disabled={busy || blocked || problem !== null}
            onclick={() => onaccept(canonical, [name])}
          >
            {t('entityTyped.acceptName')}
          </Button>
          <Button
            variant="ghost"
            size="sm"
            aria-label={t('entityTyped.discardNameAria', { name, canonical })}
            disabled={busy}
            onclick={() => ondiscardname(name)}
          >
            {t('entityAliases.suggestions.discard')}
          </Button>
        </span>
      </li>
    {/each}
  </ul>

  <div class="typed-group__footer">
    {#if checkError}
      <p>{t('entityTyped.checkError', { error: checkError })}</p>
      <Button variant="secondary" size="sm" disabled={busy} onclick={() => void check(names)}>
        {matchLabel('retry')}
      </Button>
    {/if}
    <p role="status">
      {#if accepting}
        {t('entityAliases.suggestions.accepting')}
      {:else if taken === null && !checkError}
        {t('entityTyped.checking')}
      {:else if taken && (blocked || mergeable.length === 0)}
        {t('entityTyped.nothingToAccept')}
      {/if}
    </p>
    <div class="typed-group__actions">
      <Button
        variant="primary"
        size="sm"
        aria-label={t('entityAliases.suggestions.acceptAria', { canonical: group.canonical })}
        aria-describedby={canonicalProblem ? `${uid}-problem` : undefined}
        disabled={busy || blocked || mergeable.length === 0}
        onclick={() => onaccept(canonical, mergeable)}
      >
        {t('entityAliases.suggestions.accept')}
      </Button>
      <Button
        variant="secondary"
        size="sm"
        aria-label={t('entityAliases.suggestions.discardAria', { canonical: group.canonical })}
        disabled={busy}
        onclick={ondiscard}
      >
        {t('entityAliases.suggestions.discard')}
      </Button>
    </div>
  </div>
</div>

<style>
  .typed-group {
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
    padding-block-start: var(--space-3);
    border-block-start: 1px solid var(--border-subtle);
    font-family: var(--font-ui);
    font-size: var(--font-size-xs);
    color: var(--color-text-secondary);
  }

  .typed-group__canonical {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: var(--space-1);
    min-width: 0;
  }

  /* A long name is cut inside the selector instead of widening the page. */
  .typed-group__canonical > :global(.toolbar-menu__trigger) {
    max-width: 100%;
  }

  .typed-group__label {
    font-weight: var(--font-weight-medium);
  }

  p,
  ul {
    margin: 0;
    padding: 0;
    list-style: none;
    overflow-wrap: anywhere;
  }

  p:empty {
    display: none;
  }

  /* The buttons drop below the name when it is narrow. */
  li {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: flex-end;
    gap: var(--space-1) var(--space-2);
    padding-block: var(--space-1);
    border-block-start: 1px solid var(--border-subtle);
  }

  .typed-group__member {
    display: flex;
    flex: 1 1 12rem;
    flex-direction: column;
    min-width: 0;
    overflow-wrap: anywhere;
  }

  .typed-group__name {
    font-size: var(--font-size-sm);
    color: var(--color-text-primary);
  }

  .typed-group__footer {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: var(--space-2);
  }

  .typed-group__actions {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-2);
  }
</style>
