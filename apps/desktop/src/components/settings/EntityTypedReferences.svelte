<script lang="ts">
  /**
   * The owner's canonical names for one type of entity, typed or pasted one per
   * line: places and organizations often carry commas, so columns are not read.
   */
  import { ActionIcon, Button, ConfirmDialog, IconButton, Textarea } from '@entropia/ui'
  import {
    importAuthorities,
    parseAuthorityList,
    removeAuthority,
    type Authority,
    type AuthorityImportResult,
    type AuthorityState,
  } from '$lib/entity-authorities'
  import { t } from '$lib/i18n'
  import EntityAuthorityError from './EntityAuthorityError.svelte'

  type Props = {
    authorities: readonly Authority[]
    /** Saves a change over the stored state and reports it to the parent. */
    apply: (change: (state: AuthorityState) => AuthorityState) => Promise<void>
  }

  let { authorities, apply }: Props = $props()

  const uid = $props.id()
  let text = $state('')
  let saving = $state(false)
  let error = $state.raw<unknown>(null)
  let report = $state<{ added: number; unchanged: number; skipped: number } | null>(null)
  let empty = $state(false)
  let pendingRemoval = $state.raw<Authority | null>(null)

  const sorted = $derived(authorities.slice().sort((a, b) => a.name.localeCompare(b.name)))

  /** Saves one change; on failure nothing changes and the reason is shown. */
  async function save(change: (state: AuthorityState) => AuthorityState): Promise<boolean> {
    saving = true
    error = null
    try {
      await apply(change)
      return true
    } catch (failure) {
      error = failure
      return false
    } finally {
      saving = false
    }
  }

  async function add(): Promise<void> {
    if (saving) return
    report = null
    const { entries } = parseAuthorityList(text, 'txt')
    empty = entries.length === 0
    if (empty) return
    let result: AuthorityImportResult | undefined
    const done = await save((state) => (result = importAuthorities(state, entries)).state)
    if (!done || !result) return
    report = {
      added: result.added.length,
      unchanged: result.unchanged.length,
      skipped: result.conflicts.length,
    }
    if (report.skipped === 0) text = ''
  }

  async function confirmRemoval(): Promise<void> {
    const authority = pendingRemoval
    if (!authority || saving) return
    report = null
    await save((state) => removeAuthority(state, authority.id))
    pendingRemoval = null
  }
</script>

<div class="typed-references">
  <p>{t('entityTyped.references.description')}</p>

  <form
    onsubmit={(event) => {
      event.preventDefault()
      void add()
    }}
  >
    <Textarea
      label={t('entityTyped.references.field')}
      hint={t('entityTyped.references.hint')}
      error={empty ? t('entityAuthorities.import.empty') : undefined}
      rows={4}
      disabled={saving}
      oninput={() => (empty = false)}
      bind:value={text}
    />
    <Button type="submit" size="sm" disabled={saving}>{t('entityAuthorities.add')}</Button>
  </form>

  {#if error}
    <EntityAuthorityError {error} />
  {/if}
  <p role="status" hidden={!report}>
    {report ? t('entityAuthorities.import.result', report) : ''}
  </p>

  {#if sorted.length === 0}
    <p>{t('entityAuthorities.empty')}</p>
  {:else}
    <ul>
      {#each sorted as authority (authority.id)}
        <li>
          <span>{authority.name}</span>
          <IconButton
            size="sm"
            label={t('entityAuthorities.removeAria', { name: authority.name })}
            title={t('entityAuthorities.removeAria', { name: authority.name })}
            disabled={saving}
            onclick={() => (pendingRemoval = authority)}
          >
            <ActionIcon name="delete" size={14} />
          </IconButton>
        </li>
      {/each}
    </ul>
  {/if}
</div>

{#if pendingRemoval}
  <ConfirmDialog
    title={t('entityAuthorities.removeTitle')}
    titleId={`${uid}-remove-title`}
    message={t('entityAuthorities.removeMessage', { name: pendingRemoval.name })}
    cancelLabel={t('entityAuthorities.cancel')}
    confirmLabel={t('entityAuthorities.removeConfirm')}
    variant="destructive"
    confirming={saving}
    oncancel={() => (pendingRemoval = null)}
    onconfirm={() => void confirmRemoval()}
  />
{/if}

<style>
  .typed-references,
  form {
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
    min-width: 0;
    font-family: var(--font-ui);
    font-size: var(--font-size-sm);
    color: var(--color-text-secondary);
  }

  form {
    align-items: flex-start;
    gap: var(--space-2);
  }

  form > :global(:first-child) {
    inline-size: 100%;
  }

  p {
    margin: 0;
  }

  ul {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(min(100%, 18rem), 1fr));
    gap: var(--space-1) var(--space-2);
    max-height: 20rem;
    margin: 0;
    padding: 0;
    overflow-y: auto;
    list-style: none;
  }

  li {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-2);
    min-width: 0;
    padding: var(--space-1) var(--space-2);
    border: 1px solid var(--color-hairline);
    border-radius: var(--radius-control);
    background: var(--color-surface-raised);
    color: var(--color-text-primary);
  }

  li > span {
    min-width: 0;
    overflow-wrap: anywhere;
  }
</style>
