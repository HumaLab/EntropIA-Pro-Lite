<script lang="ts">
  /**
   * Reference names, their import and the score criteria of the entity
   * disambiguation (T6, S1/S3/S5/S6/S8), folded until needed. A folded block
   * stays mounted, so what was typed in it is kept. Everything belongs to this device's
   * archive. Each change is saved over the stored state first and only then
   * handed to the parent, which owns the values shown here.
   */
  import { ActionIcon, ConfirmDialog, Disclosure, IconButton, StatusBadge } from '@entropia/ui'
  import {
    addAuthority,
    findHomonyms,
    removeAuthority,
    updateAuthority,
    updateAuthorityState,
    type Authority,
    type AuthorityState,
  } from '$lib/entity-authorities'
  import type { MatchSettings } from '$lib/entity-match-score'
  import { t } from '$lib/i18n'
  import EntityAuthorityError from './EntityAuthorityError.svelte'
  import EntityAuthorityForm from './EntityAuthorityForm.svelte'
  import EntityAuthorityImport from './EntityAuthorityImport.svelte'
  import EntityMatchSettingsForm from './EntityMatchSettingsForm.svelte'

  type Props = {
    state: AuthorityState
    settings: MatchSettings
    onstate: (next: AuthorityState) => void
    onsettings: (next: MatchSettings) => void
  }

  // Renamed: a local called `state` would shadow the `$state` rune.
  let { state: catalogue, settings, onstate, onsettings }: Props = $props()

  let editingId = $state<string | null>(null)
  let pendingRemoval = $state.raw<Authority | null>(null)
  let removing = $state(false)
  let error = $state.raw<unknown>(null)

  const sorted = $derived(
    catalogue.authorities
      .slice()
      .sort(
        (a, b) => a.name.localeCompare(b.name) || (a.activity?.from ?? 0) - (b.activity?.from ?? 0)
      )
  )
  const homonyms = $derived(findHomonyms(catalogue))
  const homonymIds = $derived(new Set(homonyms.flat().map(({ id }) => id)))

  async function apply(change: (state: AuthorityState) => AuthorityState): Promise<void> {
    onstate(await updateAuthorityState(change))
  }

  /** What tells one homonym from another, besides the name. */
  function details({ activity, places, relations }: Authority): string[] {
    const years = activity
      ? activity.from === activity.to
        ? String(activity.from)
        : `${activity.from}–${activity.to}`
      : t('entityAuthorities.noYears')
    return [
      years,
      ...(places ? [t('entityAuthorities.places', { list: places.join(', ') })] : []),
      ...(relations ? [t('entityAuthorities.relations', { list: relations.join(', ') })] : []),
    ]
  }

  async function confirmRemoval(): Promise<void> {
    const authority = pendingRemoval
    if (!authority || removing) return
    removing = true
    error = null
    try {
      await apply((state) => removeAuthority(state, authority.id))
    } catch (failure) {
      error = failure
    } finally {
      removing = false
      pendingRemoval = null
    }
  }
</script>

<div class="authority-blocks">
  <Disclosure variant="card" summary={t('entityAuthorities.title')}>
    <div class="authority-panel">
      <div class="authority-panel__copy">
        <p>{t('entityAuthorities.description')}</p>
        <p>{t('entityAuthorities.localOnly')}</p>
      </div>

      <EntityAuthorityForm
        onsave={(draft, options) => apply((state) => addAuthority(state, draft, options))}
      />

      {#if error}
        <EntityAuthorityError {error} />
      {/if}

      {#if homonyms.length > 0}
        <p class="authority-panel__homonyms">
          <ActionIcon name="triangle-alert" size={16} />
          <span>
            {t('entityAuthorities.homonyms', {
              names: homonyms.map((group) => group[0]!.name).join(', '),
            })}
          </span>
        </p>
      {/if}

      {#if sorted.length === 0}
        <p>{t('entityAuthorities.empty')}</p>
      {:else}
        <ul>
          {#each sorted as authority (authority.id)}
            <li>
              {#if editingId === authority.id}
                <EntityAuthorityForm
                  {authority}
                  onsave={async (draft, options) => {
                    await apply((state) => {
                      // The stored one, so details this form does not show are kept.
                      const stored = state.authorities.find(({ id }) => id === authority.id)
                      return updateAuthority(state, { ...(stored ?? authority), ...draft }, options)
                    })
                    editingId = null
                  }}
                  oncancel={() => (editingId = null)}
                />
              {:else}
                <span class="authority-panel__entry">
                  <span class="authority-panel__name">
                    <span>{authority.name}</span>
                    {#if homonymIds.has(authority.id)}
                      <StatusBadge variant="warning" size="xs">
                        {t('entityAuthorities.homonym')}
                      </StatusBadge>
                    {/if}
                  </span>
                  <span class="authority-panel__details">
                    {#each details(authority) as detail (detail)}
                      <span>{detail}</span>
                    {/each}
                  </span>
                </span>
                <span class="authority-panel__actions">
                  <IconButton
                    size="sm"
                    label={t('entityAuthorities.editAria', { name: authority.name })}
                    title={t('entityAuthorities.editAria', { name: authority.name })}
                    onclick={() => (editingId = authority.id)}
                  >
                    <ActionIcon name="edit" size={14} />
                  </IconButton>
                  <IconButton
                    size="sm"
                    label={t('entityAuthorities.removeAria', { name: authority.name })}
                    title={t('entityAuthorities.removeAria', { name: authority.name })}
                    onclick={() => (pendingRemoval = authority)}
                  >
                    <ActionIcon name="delete" size={14} />
                  </IconButton>
                </span>
              {/if}
            </li>
          {/each}
        </ul>
      {/if}
    </div>
  </Disclosure>

  <Disclosure variant="card" summary={t('entityAuthorities.import.title')}>
    <EntityAuthorityImport {apply} />
  </Disclosure>

  <Disclosure variant="card" summary={t('entityMatch.settings.title')}>
    <EntityMatchSettingsForm {settings} {onsettings} />
  </Disclosure>
</div>

{#if pendingRemoval}
  <ConfirmDialog
    title={t('entityAuthorities.removeTitle')}
    titleId="entity-authority-remove-title"
    message={t('entityAuthorities.removeMessage', { name: pendingRemoval.name })}
    cancelLabel={t('entityAuthorities.cancel')}
    confirmLabel={t('entityAuthorities.removeConfirm')}
    variant="destructive"
    confirming={removing}
    oncancel={() => (pendingRemoval = null)}
    onconfirm={() => void confirmRemoval()}
  />
{/if}

<style>
  .authority-blocks {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
    min-width: 0;
  }

  .authority-panel {
    display: flex;
    flex-direction: column;
    gap: var(--space-4);
    font-family: var(--font-ui);
    font-size: var(--font-size-sm);
    color: var(--color-text-secondary);
  }

  .authority-panel__copy {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
  }

  p {
    margin: 0;
  }

  .authority-panel__homonyms {
    display: flex;
    align-items: flex-start;
    gap: var(--space-2);
    overflow-wrap: anywhere;
  }

  ul {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
    max-height: 28rem;
    margin: 0;
    padding: 0;
    overflow-y: auto;
    list-style: none;
  }

  li {
    display: flex;
    flex: none;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-2);
    padding: var(--space-2);
    border: 1px solid var(--color-hairline);
    border-radius: var(--radius-control);
    background: var(--color-surface-raised);
  }

  .authority-panel__entry {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
    min-width: 0;
    overflow-wrap: anywhere;
  }

  .authority-panel__name,
  .authority-panel__details {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-1) var(--space-3);
  }

  .authority-panel__name {
    font-weight: var(--font-weight-medium);
    color: var(--color-text-primary);
  }

  .authority-panel__details {
    font-size: var(--font-size-xs);
  }

  .authority-panel__actions {
    display: inline-flex;
    flex: none;
    gap: var(--space-1);
  }
</style>
