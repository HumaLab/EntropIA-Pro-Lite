<script lang="ts">
  import { Button, Textarea } from '@entropia/ui'
  import { t } from '$lib/i18n'

  /**
   * One prompt card, as shown in Configuración › Prompts.
   *
   * SettingsView renders Resumen/NER/etc. through it and the writing-agent
   * section renders its 15 prompts through it: same bordered card, same
   * title, textarea, «modificado» indicator and button row, so the two
   * groups cannot drift. The card is controlled: it edits `value` in place
   * and reports validate/reset through callbacks.
   */

  type ValidationFeedback = { tone: 'success' | 'error'; text: string } | null

  let {
    label,
    value = $bindable(''),
    rows = 14,
    modified = false,
    modifiedTestId = null,
    validation = null,
    onValidate,
    onReset,
  }: {
    label: string
    value: string
    rows?: number
    modified?: boolean
    modifiedTestId?: string | null
    validation?: ValidationFeedback
    onValidate: () => void
    onReset: () => void
  } = $props()
</script>

<div class="settings__field settings__field--stacked settings__prompt-card">
  <Textarea {label} font="mono" {rows} bind:value />
  {#if modified}
    <p class="settings__modified" data-testid={modifiedTestId}>
      {t('settings.prompts.modified')}
    </p>
  {/if}
  {#if validation}
    <p
      class={[
        'settings__validation',
        { 'settings__validation--error': validation.tone === 'error' },
      ]}
    >
      {validation.text}
    </p>
  {/if}
  <div class="settings__button-row">
    <Button variant="secondary" size="sm" onclick={onValidate}>
      {t('settings.prompts.validate')}
    </Button>
    <Button variant="secondary" size="sm" onclick={onReset}>
      {t('settings.prompts.restoreDefault')}
    </Button>
  </div>
</div>

<style>
  .settings__field {
    margin-bottom: var(--space-1);
  }

  .settings__field--stacked {
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
  }

  .settings__prompt-card {
    min-height: 430px;
    margin-bottom: 0;
    padding: var(--space-4);
    border: 1px solid color-mix(in srgb, var(--color-hairline) 72%, transparent);
    border-radius: var(--radius-surface);
    background: color-mix(in srgb, var(--color-surface-glass) 70%, transparent);
  }

  .settings__modified {
    margin: 0;
    font-size: var(--font-size-xs);
    color: var(--color-warning);
  }

  .settings__validation {
    margin: 0;
    color: var(--color-success);
    font-size: var(--font-size-sm);
    line-height: var(--line-height-base);
  }

  .settings__validation--error {
    color: var(--color-danger);
  }

  .settings__button-row {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-start;
    gap: var(--space-2);
    margin-top: auto;
  }
</style>
