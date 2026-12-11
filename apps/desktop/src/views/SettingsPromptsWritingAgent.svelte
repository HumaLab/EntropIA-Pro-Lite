<script lang="ts">
  import { t, type I18nKey } from '$lib/i18n'
  import {
    DEFAULT_WRITING_AGENT_INSTRUCTIONS,
    DEFAULT_WRITING_AGENT_RULES,
    WRITING_AGENT_ACTION_IDS,
    WRITING_AGENT_OUTPUT_FORMAT,
    type WritingAgentActionId,
  } from '$lib/prompts'
  import PromptCard from '../components/PromptCard.svelte'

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
    <p class="surface-message writing-agent__format" data-testid="writing-agent-output-format">
      <span>{t('settings.prompts.writingAgent.outputFormatNote')}</span>
      <code>{WRITING_AGENT_OUTPUT_FORMAT}</code>
    </p>
  </div>

  <div class="settings__prompt-grid">
    <PromptCard
      label={t('settings.prompts.writingAgent.rulesLabel')}
      bind:value={rules}
      rows={14}
      modified={isModified(rules, DEFAULT_WRITING_AGENT_RULES)}
      modifiedTestId="modified-writingAgentRules"
      validation={validation['writingAgentRules']}
      onValidate={() => onValidate('writingAgentRules')}
      onReset={() => onReset('writingAgentRules')}
    />

    {#each WRITING_AGENT_ACTION_IDS as actionId (actionId)}
      <PromptCard
        label={t(`writing.agentActionShort.${actionId}` as I18nKey)}
        bind:value={instructions[actionId]}
        rows={14}
        modified={isModified(
          instructions[actionId] ?? '',
          DEFAULT_WRITING_AGENT_INSTRUCTIONS[actionId]
        )}
        modifiedTestId={`modified-writingAgent-${actionId}`}
        validation={validation[`writingAgent-${actionId}`]}
        onValidate={() => onValidate(`writingAgent-${actionId}`)}
        onReset={() => onReset(`writingAgent-${actionId}`)}
      />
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

  .settings-card-section__copy {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
  }

  .settings-card-section__copy h3 {
    margin: 0;
    font-size: var(--font-size-base);
    font-weight: var(--font-weight-semibold);
  }

  .settings-card-section__copy p {
    font-size: var(--font-size-sm);
    color: var(--color-text-secondary);
    line-height: var(--line-height-reading);
    margin: 0;
  }

  .writing-agent__format {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
  }

  .writing-agent__format code {
    font-family: var(--font-mono);
    font-size: var(--font-size-xs);
    white-space: normal;
    overflow-wrap: anywhere;
    word-break: break-word;
  }

  .settings__prompt-grid {
    display: grid;
    gap: var(--space-4);
    grid-template-columns: repeat(2, minmax(0, 1fr));
    align-items: stretch;
  }

  @container pane (max-width: 760px) {
    .settings__prompt-grid {
      grid-template-columns: 1fr;
    }
  }
</style>
