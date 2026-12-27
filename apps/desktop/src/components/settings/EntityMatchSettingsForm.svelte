<script lang="ts">
  /** Weights and thresholds of the disambiguation score (S6). */
  import { Button, NumberField } from '@entropia/ui'
  import {
    DEFAULT_MATCH_SETTINGS,
    isMatchSettings,
    type MatchFactorName,
    type MatchSettings,
  } from '$lib/entity-match-score'
  import { saveMatchSettings } from '$lib/entity-match-settings'
  import { t } from '$lib/i18n'

  type Props = {
    settings: MatchSettings
    /** Called with the criteria once they are saved. */
    onsettings: (next: MatchSettings) => void
  }

  let { settings, onsettings }: Props = $props()

  const uid = $props.id()
  const FACTORS: MatchFactorName[] = ['name', 'relations', 'time', 'places', 'documents']

  // Edited in place until saved; new stored criteria replace the draft.
  let draft = $derived(settings)
  let saving = $state(false)
  let saved = $state(false)
  let error = $state<{ key: string; detail?: string } | null>(null)

  function edit(next: MatchSettings): void {
    draft = next
    saved = false
    error = null
  }

  /** An empty field is no number: the draft stays invalid until it is filled. */
  function numeric(value: number | string | null | undefined): number {
    return value === null || value === undefined || value === '' ? NaN : Number(value)
  }

  function shown(value: number): number | null {
    return Number.isNaN(value) ? null : value
  }

  async function save(): Promise<void> {
    if (saving) return
    saved = false
    error = null
    if (!isMatchSettings(draft)) {
      error = { key: 'entityMatch.settings.invalid' }
      return
    }
    saving = true
    try {
      onsettings(await saveMatchSettings(draft))
      saved = true
    } catch (failure) {
      const detail = failure instanceof Error ? failure.message : String(failure)
      error = { key: 'entityMatch.settings.saveError', detail }
    } finally {
      saving = false
    }
  }
</script>

{#snippet field(
  id: string,
  label: string,
  value: number,
  min: number,
  max: number,
  onvalue: (next: number) => void,
  hint?: string
)}
  <div class="match-settings__field">
    <label class="number-field-label" for="{uid}-{id}">{label}</label>
    <NumberField
      id="{uid}-{id}"
      {min}
      {max}
      disabled={saving}
      aria-describedby={hint ? `${uid}-${id}-hint` : undefined}
      bind:value={() => shown(value), (next) => onvalue(numeric(next))}
      decrementLabel={t('numberField.decrease')}
      incrementLabel={t('numberField.increase')}
    />
    {#if hint}
      <p id="{uid}-{id}-hint" class="match-settings__hint">{hint}</p>
    {/if}
  </div>
{/snippet}

<form
  class="match-settings"
  novalidate
  aria-labelledby="{uid}-title"
  onsubmit={(event) => {
    event.preventDefault()
    void save()
  }}
>
  <h2 id="{uid}-title">{t('entityMatch.settings.title')}</h2>
  <p>{t('entityMatch.settings.description')}</p>

  <fieldset>
    <legend>{t('entityMatch.settings.weights')}</legend>
    <p class="match-settings__hint">{t('entityMatch.settings.weightsHint')}</p>
    <div class="match-settings__grid">
      {#each FACTORS as factor (factor)}
        {@render field(
          factor,
          t(`entityMatch.factor.${factor}`),
          draft.weights[factor],
          factor === 'name' ? 1 : 0,
          100,
          (next) => edit({ ...draft, weights: { ...draft.weights, [factor]: next } })
        )}
      {/each}
    </div>
  </fieldset>

  <fieldset>
    <legend>{t('entityMatch.settings.thresholds')}</legend>
    <div class="match-settings__grid match-settings__grid--wide">
      {@render field(
        'min-score',
        t('entityMatch.settings.minScore'),
        draft.minScore,
        0,
        100,
        (next) => edit({ ...draft, minScore: next }),
        t('entityMatch.settings.minScoreHint')
      )}
      {@render field(
        'max-gap',
        t('entityMatch.settings.maxGap'),
        draft.maxActivityGapYears,
        0,
        1000,
        (next) => edit({ ...draft, maxActivityGapYears: next }),
        t('entityMatch.settings.maxGapHint')
      )}
    </div>
  </fieldset>

  {#if error}
    <p class="surface-message surface-message--error" role="alert">
      {t(error.key, { error: error.detail ?? '' })}
    </p>
  {/if}

  <div class="match-settings__actions">
    <Button type="submit" size="sm" disabled={saving}>{t('entityMatch.settings.save')}</Button>
    <Button
      variant="secondary"
      size="sm"
      disabled={saving}
      onclick={() => edit(DEFAULT_MATCH_SETTINGS)}
    >
      {t('entityMatch.settings.restoreDefaults')}
    </Button>
    <span role="status">{saved ? t('entityMatch.settings.saved') : ''}</span>
  </div>
</form>

<style>
  .match-settings {
    display: flex;
    flex-direction: column;
    gap: var(--space-4);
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

  fieldset {
    min-width: 0;
    margin: 0;
    padding: var(--space-4) 0 0;
    border: 0;
    border-top: 1px solid var(--color-hairline);
  }

  legend {
    padding: 0;
    font-size: var(--font-size-xs);
    font-weight: var(--font-weight-medium);
    letter-spacing: var(--letter-spacing-caps);
    text-transform: uppercase;
    color: var(--color-text-muted);
  }

  .match-settings__grid {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(min(100%, 9rem), 1fr));
    gap: var(--space-4);
    align-items: start;
    margin-top: var(--space-3);
  }

  .match-settings__grid--wide {
    grid-template-columns: repeat(auto-fit, minmax(min(100%, 15rem), 1fr));
  }

  .match-settings__field {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
    min-width: 0;
  }

  .match-settings__field label {
    font-size: var(--font-size-xs);
    font-weight: var(--font-weight-medium);
  }

  .match-settings__hint {
    font-size: var(--font-size-xs);
  }

  .match-settings__actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-2);
  }
</style>
