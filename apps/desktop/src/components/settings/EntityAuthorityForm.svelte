<script lang="ts">
  /**
   * Name and years of proven activity of one authority, new or existing. A name
   * already in the list is saved only once the owner says it is someone else.
   */
  import { Button, Input, NumberField } from '@entropia/ui'
  import { AuthorityError, type Authority, type AuthorityDraft } from '$lib/entity-authorities'
  import { t } from '$lib/i18n'
  import EntityAuthorityError from './EntityAuthorityError.svelte'

  type Props = {
    /** The authority being edited; without it the form adds a new one. */
    authority?: Authority
    /** Saves the draft; a rejection keeps the form as typed. */
    onsave: (
      draft: Pick<AuthorityDraft, 'name' | 'activity'>,
      options: { allowHomonym: boolean }
    ) => Promise<void>
    oncancel?: () => void
  }

  let { authority, onsave, oncancel }: Props = $props()

  const uid = $props.id()
  // The form starts from it and then holds what the owner types.
  // svelte-ignore state_referenced_locally
  const initial = authority
  let name = $state(initial?.name ?? '')
  let from = $state<number | string | null>(initial?.activity?.from ?? null)
  let to = $state<number | string | null>(initial?.activity?.to ?? null)
  let saving = $state(false)
  let error = $state.raw<unknown>(null)

  const ambiguous = $derived(error instanceof AuthorityError && error.code === 'ambiguous_name')

  /** A field left empty is not a year, so one year alone is refused. */
  function year(value: number | string | null): number {
    return value === null || value === '' ? NaN : Number(value)
  }

  async function save(allowHomonym: boolean): Promise<void> {
    if (saving) return
    saving = true
    error = null
    const activity = { from: year(from), to: year(to) }
    const known = !Number.isNaN(activity.from) || !Number.isNaN(activity.to)
    try {
      await onsave({ name, activity: known ? activity : undefined }, { allowHomonym })
      if (!initial) {
        name = ''
        from = null
        to = null
      }
    } catch (failure) {
      error = failure
    } finally {
      saving = false
    }
  }
</script>

<form
  class="authority-form"
  novalidate
  aria-label={initial
    ? t('entityAuthorities.editAria', { name: initial.name })
    : t('entityAuthorities.newTitle')}
  oninput={() => (error = null)}
  onsubmit={(event) => {
    event.preventDefault()
    void save(false)
  }}
>
  <div class="authority-form__fields">
    <div class="authority-form__name">
      <Input
        label={t('entityAuthorities.name')}
        autocomplete="off"
        disabled={saving}
        bind:value={name}
      />
    </div>
    <div class="authority-form__year">
      <label class="number-field-label" for="{uid}-from">{t('entityAuthorities.from')}</label>
      <NumberField
        id="{uid}-from"
        min={1}
        max={9999}
        disabled={saving}
        bind:value={from}
        decrementLabel={t('numberField.decrease')}
        incrementLabel={t('numberField.increase')}
      />
    </div>
    <div class="authority-form__year">
      <label class="number-field-label" for="{uid}-to">{t('entityAuthorities.to')}</label>
      <NumberField
        id="{uid}-to"
        min={1}
        max={9999}
        disabled={saving}
        bind:value={to}
        decrementLabel={t('numberField.decrease')}
        incrementLabel={t('numberField.increase')}
      />
    </div>
  </div>
  <p class="authority-form__hint">{t('entityAuthorities.yearsHint')}</p>

  {#if error}
    <EntityAuthorityError {error} />
  {/if}

  <div class="authority-form__actions">
    <Button type="submit" size="sm" disabled={saving}>
      {initial ? t('entityAuthorities.save') : t('entityAuthorities.add')}
    </Button>
    {#if ambiguous}
      <Button variant="secondary" size="sm" wrap disabled={saving} onclick={() => void save(true)}>
        {t('entityAuthorities.saveHomonym')}
      </Button>
    {/if}
    {#if oncancel}
      <Button variant="secondary" size="sm" disabled={saving} onclick={oncancel}>
        {t('entityAuthorities.cancel')}
      </Button>
    {/if}
  </div>
</form>

<style>
  .authority-form {
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
    width: 100%;
    min-width: 0;
    font-family: var(--font-ui);
  }

  .authority-form__fields {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-end;
    gap: var(--space-3);
  }

  .authority-form__name {
    flex: 3 1 14rem;
    min-width: 0;
  }

  .authority-form__year {
    display: flex;
    flex: 1 1 9rem;
    flex-direction: column;
    gap: var(--space-2);
    min-width: 0;
  }

  .authority-form__year label {
    font-size: var(--font-size-xs);
    font-weight: var(--font-weight-medium);
    color: var(--color-text-secondary);
  }

  .authority-form__hint {
    margin: 0;
    font-size: var(--font-size-xs);
    color: var(--color-text-secondary);
  }

  .authority-form__actions {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-2);
  }
</style>
