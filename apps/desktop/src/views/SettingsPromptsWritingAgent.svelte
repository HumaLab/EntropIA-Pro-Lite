<script lang="ts">
  import { Button, Textarea } from '@entropia/ui'
  import { t, type I18nKey } from '$lib/i18n'
  import {
    DEFAULT_WRITING_AGENT_INSTRUCTIONS,
    DEFAULT_WRITING_AGENT_RULES,
    WRITING_AGENT_ACTION_IDS,
    WRITING_AGENT_OUTPUT_FORMAT,
    type WritingAgentActionId,
  } from '$lib/prompts'

  type ValidationFeedback = { tone: 'success' | 'error'; text: string } | null

  let {
    rules = $bindable(''),
    instructions = $bindable({} as Record<WritingAgentActionId, string>),
    validation = {},
    onValidate,
    onReset,
  }: {
    rules: string
    instructions: Record<WritingAgentActionId, string>
    validation: Record<string, ValidationFeedback>
    onValidate: (key: string) => void
    onReset: (key: string) => void
  } = $props()

  function isModified(value: string, def: string): boolean {
    return value !== def
  }
</script>

<section
  id="prompts-writing-agent"
  data-testid="prompts-writing-agent"
  tabindex="-1"
  aria-label={t('settings.prompts.writingAgent.title')}
  class="settings__writing-agent"
>
  <div class="settings-card-section__copy">
    <h3>{t('settings.prompts.writingAgent.title')}</h3>
    <p>{t('settings.prompts.writingAgent.description')}</p>
    <p class="settings__hint" data-testid="writing-agent-output-format">
      {t('settings.prompts.writingAgent.outputFormatNote')}
      <code>{WRITING_AGENT_OUTPUT_FORMAT}</code>
    </p>
  </div>

  <div class="settings__prompt-grid">
    <div class="settings__field settings__field--stacked settings__prompt-card">
      <Textarea
        label={t('settings.prompts.writingAgent.rulesLabel')}
        font="mono"
        rows={10}
        bind:value={rules}
      />
      {#if isModified(rules, DEFAULT_WRITING_AGENT_RULES)}
        <p class="settings__modified" data-testid="modified-writingAgentRules">
          {t('settings.prompts.modified')}
        </p>
      {/if}
      {#if validation['writingAgentRules']}
        <p
          class="settings__validation"
          class:settings__validation--error={validation['writingAgentRules']?.tone === 'error'}
        >
          {validation['writingAgentRules']?.text}
        </p>
      {/if}
      <div class="settings__button-row">
        <Button variant="secondary" size="sm" onclick={() => onValidate('writingAgentRules')}>
          {t('settings.prompts.validate')}
        </Button>
        <Button variant="secondary" size="sm" onclick={() => onReset('writingAgentRules')}>
          {t('settings.prompts.restoreDefault')}
        </Button>
      </div>
    </div>

    {#each WRITING_AGENT_ACTION_IDS as actionId (actionId)}
      <div class="settings__field settings__field--stacked settings__prompt-card">
        <Textarea
          label={t(`writing.agentActionShort.${actionId}` as I18nKey)}
          font="mono"
          rows={4}
          bind:value={instructions[actionId]}
        />
        {#if isModified(instructions[actionId] ?? '', DEFAULT_WRITING_AGENT_INSTRUCTIONS[actionId])}
          <p class="settings__modified" data-testid={`modified-writingAgent-${actionId}`}>
            {t('settings.prompts.modified')}
          </p>
        {/if}
        {#if validation[`writingAgent-${actionId}`]}
          <p
            class="settings__validation"
            class:settings__validation--error={validation[`writingAgent-${actionId}`]?.tone ===
              'error'}
          >
            {validation[`writingAgent-${actionId}`]?.text}
          </p>
        {/if}
        <div class="settings__button-row">
          <Button
            variant="secondary"
            size="sm"
            onclick={() => onValidate(`writingAgent-${actionId}`)}
          >
            {t('settings.prompts.validate')}
          </Button>
          <Button variant="secondary" size="sm" onclick={() => onReset(`writingAgent-${actionId}`)}>
            {t('settings.prompts.restoreDefault')}
          </Button>
        </div>
      </div>
    {/each}
  </div>
</section>

<style>
  .settings__writing-agent {
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
    margin-top: var(--space-4);
  }

  .settings__modified {
    margin: 0;
    font-size: var(--font-size-xs);
    color: var(--color-warning);
  }
</style>
