<script lang="ts">
  import { Button, NumberField, SelectTrigger, Textarea, ToolbarMenu } from '@entropia/ui'
  import type { ToolbarMenuItem } from '@entropia/ui'
  import { t } from '$lib/i18n'
  import ModelPicker from './ModelPicker.svelte'
  import {
    MODEL_PARAM_RANGES,
    maxTokensRange,
    type EditableModelParams,
    type ModelParamFlow,
  } from '$lib/model-params'
  import type { ModelRoute } from '$lib/model-fields'
  import type { ReasoningSupport } from '$lib/settings'
  import { reasoningHintText, reasoningMenuItems, reasoningValueText } from '$lib/reasoning-menu'

  /**
   * One Model Params card, as shown in Configuración › Model Params.
   *
   * SettingsView renders one per flow; the writing-agent tab reuses the
   * `writingAgent` card. Same controls, ranges, help texts and validation —
   * no duplication. The card is controlled: it edits `params`/`custom` in
   * place and reports the model pick and the reset through callbacks. Saving
   * stays with the host (global Save in Settings, explicit Save in the agent
   * panel).
   */

  let {
    flow,
    params = $bindable(),
    custom = $bindable(''),
    provider,
    enabledProviders,
    localOffered,
    customUrl,
    showAutoNote = false,
    reasoningSupport = null,
    idSuffix,
    onModelPick,
    onReset,
  }: {
    flow: ModelParamFlow
    params: EditableModelParams
    custom: string
    provider: ModelRoute
    enabledProviders: ModelRoute[]
    localOffered: boolean
    customUrl: string
    showAutoNote?: boolean
    reasoningSupport?: ReasoningSupport | null
    idSuffix: string
    onModelPick: (selection: { provider: ModelRoute; modelId: string }) => void
    onReset: () => void
  } = $props()

  const isAgent = $derived(flow === 'writingAgent')
  const tokenRange = $derived(maxTokensRange(flow))
  const flowTitle = $derived(t(`settings.modelParams.flow.${flow}`))

  function currentModel(): string {
    return provider === 'custom' ? custom : provider === 'local' ? '' : params.model
  }

  const items = $derived<ToolbarMenuItem[]>(
    reasoningMenuItems(reasoningSupport, params.reasoning, (choice) => {
      params.reasoning = choice
    })
  )
  const valueLabel = $derived(reasoningValueText(reasoningSupport, params.reasoning))
  const hint = $derived(reasoningHintText(reasoningSupport))
</script>

<div class="settings__field settings__field--stacked settings__param-card">
  <h3>{flowTitle}</h3>
  <div class="settings__param-card-grid">
    <div class="settings__field--wide">
      <ModelPicker
        {provider}
        {enabledProviders}
        {localOffered}
        route={provider}
        {customUrl}
        value={currentModel()}
        onpick={onModelPick}
        label="model"
        allowEmpty={flow === 'schema'}
        emptyLabel={flow === 'schema' ? t('batch.schemaModelPlaceholder') : ''}
        emptyProvider={flow === 'schema' && provider === 'custom' ? 'custom' : 'openrouter'}
        localSlot={flow === 'ocrCorrection' ? 'ocrCorrection' : 'generation'}
        hint={t('settings.modelParams.hint.model')}
        autoNote={showAutoNote && !isAgent}
      />
    </div>
    <!-- Numeric params keep travelling as text: the number↔string conversion
         lives at this binding edge, so validation, the dirty snapshot and the
         save path see the same strings. -->
    <div class="settings__field settings__field--stacked">
      <label
        class="settings__label number-field-label"
        for="model-param-temperature-{flow}-{idSuffix}"
      >
        temperature (0-2)
      </label>
      <NumberField
        id="model-param-temperature-{flow}-{idSuffix}"
        min={MODEL_PARAM_RANGES.temperature.min}
        max={MODEL_PARAM_RANGES.temperature.max}
        step={MODEL_PARAM_RANGES.temperature.step}
        bind:value={
          () => params.temperature,
          (next) => (params.temperature = next === null || next === undefined ? '' : String(next))
        }
        decrementLabel={t('numberField.decrease')}
        incrementLabel={t('numberField.increase')}
      />
      <p class="settings__hint">{t('settings.modelParams.hint.temperature')}</p>
    </div>
    <div class="settings__field settings__field--stacked">
      <label
        class="settings__label number-field-label"
        for="model-param-maxTokens-{flow}-{idSuffix}"
      >
        maxTokens ({tokenRange[0]}-{tokenRange[1]})
      </label>
      <NumberField
        id="model-param-maxTokens-{flow}-{idSuffix}"
        min={tokenRange[0]}
        max={tokenRange[1]}
        step={flow === 'writingAgent' ? 1000 : 100}
        bind:value={
          () => params.maxTokens,
          (next) => (params.maxTokens = next === null || next === undefined ? '' : String(next))
        }
        decrementLabel={t('numberField.decrease')}
        incrementLabel={t('numberField.increase')}
      />
      <p class="settings__hint">{t('settings.modelParams.hint.maxTokens')}</p>
    </div>
    {#if !isAgent}
      <div class="settings__field settings__field--stacked">
        <label class="settings__label number-field-label" for="model-param-topP-{flow}-{idSuffix}">
          topP (0-1)
        </label>
        <NumberField
          id="model-param-topP-{flow}-{idSuffix}"
          min={MODEL_PARAM_RANGES.topP.min}
          max={MODEL_PARAM_RANGES.topP.max}
          step={MODEL_PARAM_RANGES.topP.step}
          bind:value={
            () => params.topP,
            (next) => (params.topP = next === null || next === undefined ? '' : String(next))
          }
          decrementLabel={t('numberField.decrease')}
          incrementLabel={t('numberField.increase')}
        />
        <p class="settings__hint">{t('settings.modelParams.hint.topP')}</p>
      </div>
      <div class="settings__field settings__field--stacked">
        <label class="settings__label number-field-label" for="model-param-topK-{flow}-{idSuffix}">
          topK (0-1000)
        </label>
        <NumberField
          id="model-param-topK-{flow}-{idSuffix}"
          min={MODEL_PARAM_RANGES.topK.min}
          max={MODEL_PARAM_RANGES.topK.max}
          step={MODEL_PARAM_RANGES.topK.step}
          bind:value={
            () => params.topK,
            (next) => (params.topK = next === null || next === undefined ? '' : String(next))
          }
          decrementLabel={t('numberField.decrease')}
          incrementLabel={t('numberField.increase')}
        />
        <p class="settings__hint">{t('settings.modelParams.hint.topK')}</p>
      </div>
      <div class="settings__field settings__field--stacked">
        <label
          class="settings__label number-field-label"
          for="model-param-presencePenalty-{flow}-{idSuffix}"
        >
          presencePenalty (-2 a 2)
        </label>
        <NumberField
          id="model-param-presencePenalty-{flow}-{idSuffix}"
          min={MODEL_PARAM_RANGES.presencePenalty.min}
          max={MODEL_PARAM_RANGES.presencePenalty.max}
          step={MODEL_PARAM_RANGES.presencePenalty.step}
          bind:value={
            () => params.presencePenalty,
            (next) =>
              (params.presencePenalty = next === null || next === undefined ? '' : String(next))
          }
          decrementLabel={t('numberField.decrease')}
          incrementLabel={t('numberField.increase')}
        />
        <p class="settings__hint">
          {t('settings.modelParams.hint.presencePenalty')}
        </p>
      </div>
      <div class="settings__field settings__field--stacked">
        <label
          class="settings__label number-field-label"
          for="model-param-frequencyPenalty-{flow}-{idSuffix}"
        >
          frequencyPenalty (-2 a 2)
        </label>
        <NumberField
          id="model-param-frequencyPenalty-{flow}-{idSuffix}"
          min={MODEL_PARAM_RANGES.frequencyPenalty.min}
          max={MODEL_PARAM_RANGES.frequencyPenalty.max}
          step={MODEL_PARAM_RANGES.frequencyPenalty.step}
          bind:value={
            () => params.frequencyPenalty,
            (next) =>
              (params.frequencyPenalty = next === null || next === undefined ? '' : String(next))
          }
          decrementLabel={t('numberField.decrease')}
          incrementLabel={t('numberField.increase')}
        />
        <p class="settings__hint">
          {t('settings.modelParams.hint.frequencyPenalty')}
        </p>
      </div>
      <div class="settings__field--wide">
        <Textarea
          label="stopSequences"
          hint={t('settings.modelParams.hint.stopSequences')}
          font="mono"
          rows={3}
          bind:value={params.stopSequences}
          placeholder={t('settings.modelParams.stopSequencesPlaceholder')}
        />
      </div>
    {/if}
    <div class="settings__field--wide settings__field settings__field--stacked">
      <div class="settings__inline-field">
        <span class="settings__label" id="reasoning-label-{flow}-{idSuffix}">
          {t('settings.modelParams.reasoning.label')}
        </span>
        <ToolbarMenu label={t('settings.modelParams.reasoning.label')} {items}>
          {#snippet trigger(props, { open })}
            <SelectTrigger
              {...props}
              id="reasoning-value-{flow}-{idSuffix}"
              size="sm"
              {open}
              disabled={reasoningSupport === 'none'}
              label={valueLabel}
              aria-labelledby="reasoning-label-{flow}-{idSuffix} reasoning-value-{flow}-{idSuffix}"
            />
          {/snippet}
        </ToolbarMenu>
      </div>
      <p class="settings__hint">{hint}</p>
    </div>
  </div>
  <div class="settings__card-actions">
    <Button variant="secondary" size="sm" onclick={onReset}>
      {t('settings.modelParams.restoreDefaults')}
    </Button>
  </div>
</div>

<style>
  .settings__param-card {
    min-height: 520px;
    margin-bottom: 0;
    padding: var(--space-4);
    border: 1px solid color-mix(in srgb, var(--color-hairline) 72%, transparent);
    border-radius: var(--radius-surface);
    background: color-mix(in srgb, var(--color-surface-glass) 70%, transparent);
  }

  .settings__param-card h3 {
    margin: 0;
    font-size: var(--font-size-sm);
    font-weight: var(--font-weight-semibold);
  }

  .settings__param-card-grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: var(--space-3);
  }

  .settings__field {
    margin-bottom: var(--space-1);
  }

  .settings__field--stacked {
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
  }

  .settings__field--wide {
    grid-column: 1 / -1;
  }

  .settings__label {
    display: block;
    font-size: var(--font-size-xs);
    font-weight: var(--font-weight-medium);
    color: var(--color-text-muted);
    margin-bottom: var(--space-1);
    text-transform: uppercase;
    letter-spacing: var(--letter-spacing-caps);
  }

  .settings__inline-field {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-2);
  }

  .settings__inline-field .settings__label {
    margin-bottom: 0;
  }

  .settings__hint {
    font-size: var(--font-size-sm);
    color: var(--color-text-secondary);
    line-height: var(--line-height-reading);
    margin: 0;
  }

  .settings__card-actions {
    margin-top: auto;
  }

  @container pane (max-width: 760px) {
    .settings__param-card-grid {
      grid-template-columns: 1fr;
    }
  }
</style>
