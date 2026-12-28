<script lang="ts">
  /**
   * One open suggestion: its canonical name and what can be merged into it. A
   * name another type of entity uses is never merged, because aliases apply to
   * the whole archive, but it can be the canonical one if its own type has it
   * too. The names are checked while it is open, not beforehand: there can be
   * thousands of groups. The parent checks again before writing.
   */
  import { normalizeEntityAliasKey } from '@entropia/store'
  import { Button, SelectTrigger, ToolbarMenu, type ToolbarMenuItem } from '@entropia/ui'
  import type { EntityAliasSuggestion } from '$lib/entity-alias-suggestions'
  import { matchLabel } from '$lib/entity-match-labels'
  import type { TypedKind } from '$lib/entity-typed-match'
  import { loadCollisionCheck, type CollisionCheck } from '$lib/entity-typed-store'
  import { messageOf, type AliasGuard } from '$lib/entity-typed-ui'
  import { t } from '$lib/i18n'
  import EntityGroupMembers, { actionScope } from './EntityGroupMembers.svelte'

  type Props = {
    kind: TypedKind
    group: EntityAliasSuggestion
    chosen?: string
    guard: AliasGuard
    /** Something is being saved: no other change can start. */
    busy: boolean
    /** This group is the one being merged. */
    accepting: boolean
    onaccept: (canonical: string, variants: string[]) => void
    ondiscard: () => void
    ondiscardname: (name: string) => void
    /** Merges it with other groups; missing for the types that cannot be. */
    onmerge?: () => void
  }

  let {
    kind,
    group,
    chosen = $bindable(),
    guard,
    busy,
    accepting,
    onaccept,
    ondiscard,
    ondiscardname,
    onmerge,
  }: Props = $props()

  const uid = $props.id()
  /** Finds the names other types use, or null until the archive was read. */
  let collides = $state.raw<CollisionCheck | null>(null)
  let checkError = $state<string | null>(null)
  let lastCheck = 0

  const names = $derived([group.canonical, ...group.variants])
  const canonical = $derived(chosen && names.includes(chosen) ? chosen : group.canonical)
  const canonicalProblem = $derived(
    collides?.(canonical, 'canonical')
      ? t('entityTyped.collisionCanonical', { name: canonical })
      : guard.canonicalProblem(canonical)
  )
  const members = $derived(
    names
      .filter((name) => normalizeEntityAliasKey(name) !== normalizeEntityAliasKey(canonical))
      .map((name) => ({
        name,
        problem: collides?.(name, 'variant')
          ? t('entityTyped.collision', { name })
          : guard.variantProblem(name, canonical),
      }))
  )
  const mergeable = $derived(members.filter(({ problem }) => !problem).map(({ name }) => name))
  const blocked = $derived(collides === null || canonicalProblem !== null)
  const acceptScope = $derived(actionScope(members.length, mergeable.length))
  const discardScope = $derived(actionScope(members.length))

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
    void names
    void check()
  })

  /** One read answers for every name, whichever is chosen as canonical. */
  async function check(): Promise<void> {
    const current = ++lastCheck
    collides = null
    checkError = null
    try {
      const next = await loadCollisionCheck(kind)
      if (current === lastCheck) collides = next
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

  <EntityGroupMembers {members} label={canonical}>
    {#snippet children({ name, problem })}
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
    {/snippet}
  </EntityGroupMembers>

  <div class="typed-group__footer">
    {#if checkError}
      <p>{t('entityTyped.checkError', { error: checkError })}</p>
      <Button variant="secondary" size="sm" disabled={busy} onclick={() => void check()}>
        {matchLabel('retry')}
      </Button>
    {/if}
    <p role="status">
      {#if accepting}
        {t('entityAliases.suggestions.accepting')}
      {:else if collides === null && !checkError}
        {t('entityTyped.checking')}
      {:else if collides && (blocked || mergeable.length === 0)}
        {t('entityTyped.nothingToAccept')}
      {/if}
    </p>
    <div class="typed-group__actions">
      <Button
        variant="primary"
        size="sm"
        aria-label={t('entityAliases.suggestions.acceptAria', { canonical: group.canonical }) +
          acceptScope}
        aria-describedby={canonicalProblem ? `${uid}-problem` : undefined}
        disabled={busy || blocked || mergeable.length === 0}
        onclick={() => onaccept(canonical, mergeable)}
      >
        {t('entityAliases.suggestions.accept')}{acceptScope}
      </Button>
      <Button
        variant="secondary"
        size="sm"
        aria-label={t('entityAliases.suggestions.discardAria', { canonical: group.canonical }) +
          discardScope}
        disabled={busy}
        onclick={ondiscard}
      >
        {t('entityAliases.suggestions.discard')}{discardScope}
      </Button>
      {#if onmerge}
        <Button
          variant="secondary"
          size="sm"
          aria-label={`${t('entityGroupMerge.open')}: ${group.canonical}`}
          aria-haspopup="dialog"
          disabled={busy}
          onclick={onmerge}
        >
          {t('entityGroupMerge.open')}
        </Button>
      {/if}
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

  p {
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
