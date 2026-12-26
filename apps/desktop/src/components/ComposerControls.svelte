<script lang="ts">
  import { fromAction } from 'svelte/attachments'
  import { tick } from 'svelte'
  import { SelectTrigger, ToolbarMenu, tooltip } from '@entropia/ui'
  import { formatNumber, t } from '$lib/i18n'
  import type { ModelRoute } from '$lib/model-fields'
  import { reasoningHintText, reasoningMenuItems, reasoningValueText } from '$lib/reasoning-menu'
  import {
    llmLocalModelIds,
    llmModelCatalog,
    llmModelReasoningSupport,
    SETTINGS_KEYS,
    settingsGet,
    type ModelInfo,
    type ReasoningChoice,
    type ReasoningSupport,
  } from '$lib/settings'
  import ModelPicker from './ModelPicker.svelte'

  interface Props {
    provider: ModelRoute | null
    modelId: string
    reasoning: ReasoningChoice
    onmodel: (id: string) => void
    onreasoning: (choice: ReasoningChoice) => void
    usageProvider?: ModelRoute | null
    usage?: { modelId: string; inputTokens: number | null; contextLimit?: number | null } | null
    disabled?: boolean
    draft?: string
    enabledProviders?: ModelRoute[]
    onproviderpick?: (selection: { provider: ModelRoute; modelId: string }) => void
    emptyLabel?: string
  }

  let {
    provider,
    modelId,
    reasoning,
    onmodel,
    onreasoning,
    usage,
    usageProvider,
    disabled = false,
    enabledProviders,
    onproviderpick,
    emptyLabel = '',
  }: Props = $props()

  let customUrl = $state('')
  let localId = $state('')
  let catalog = $state.raw<ModelInfo[]>([])
  let support = $state<ReasoningSupport | null>(null)
  let editing = $state(false)
  let modelField: HTMLDivElement
  let modelButton = $state<HTMLButtonElement>()

  const local = $derived(provider === 'local')
  const catalogProvider = $derived(usageProvider ?? provider)
  const catalogUrl = $derived(catalogProvider === 'custom' ? customUrl : '')
  const baseUrl = $derived(provider === 'custom' ? customUrl : '')
  const remoteReady = $derived(provider === 'openrouter' || !!baseUrl)
  const canPick = $derived(
    remoteReady ||
      (!!provider && !local && !!onproviderpick && enabledProviders?.includes('openrouter'))
  )
  const modelLabel = $derived(t('settings.help.label.model'))
  const shown = $derived(
    !provider
      ? modelLabel
      : modelId ||
          (local ? localId || t('settings.modelPicker.provider.local') : emptyLabel || modelLabel)
  )
  const reasoningLabel = $derived(t('settings.modelParams.reasoning.label'))
  const value = $derived(provider ? reasoningValueText(support, reasoning) : reasoningLabel)
  const items = $derived(reasoningMenuItems(support, reasoning, onreasoning))

  $effect(() => {
    customUrl = ''
    localId = ''
    if (!catalogProvider) return
    let active = true
    if (catalogProvider === 'custom' || (onproviderpick && enabledProviders?.includes('custom'))) {
      settingsGet(SETTINGS_KEYS.OPENAI_COMPATIBLE_BASE_URL)
        .then((url) => {
          if (active) customUrl = url?.trim() ?? ''
        })
        .catch(() => {})
    } else if (local && !modelId) {
      llmLocalModelIds()
        .then((ids) => {
          if (active) localId = ids.generation
        })
        .catch(() => {})
    }
    return () => {
      active = false
    }
  })

  $effect(() => {
    catalog = []
    if (!catalogProvider || catalogProvider === 'local') return
    if (catalogProvider === 'custom' && !catalogUrl) return
    let active = true
    llmModelCatalog(catalogProvider, catalogUrl)
      .then((models) => {
        if (active) catalog = models
      })
      .catch(() => {})
    return () => {
      active = false
    }
  })

  $effect(() => {
    support = local ? 'none' : null
    if (!remoteReady || !modelId) return
    let active = true
    llmModelReasoningSupport(modelId, baseUrl)
      .then((result) => {
        if (active) support = result
      })
      .catch(() => {
        if (active) support = 'unknown'
      })
    return () => {
      active = false
    }
  })

  async function editModel() {
    editing = true
    await tick()
    const input = modelField.querySelector('input')
    if (!input) return
    input.addEventListener('keydown', (event) => {
      if (event.key !== 'Escape') return
      event.stopPropagation()
      void finishEditing()
    })
    input.focus()
  }

  // Opening the picker removes the focused trigger, and that also fires focusout.
  function onFocusOut(event: FocusEvent) {
    if (event.target instanceof HTMLInputElement) editing = false
  }

  function pickProvider(selection: { provider: ModelRoute; modelId: string }) {
    onproviderpick?.(selection)
    void finishEditing()
  }

  async function finishEditing(id?: string) {
    editing = false
    if (id !== undefined) onmodel(id)
    await tick()
    modelButton?.focus()
  }

  function tokenCount(count?: number | null) {
    return count != null && Number.isSafeInteger(count) && count > 0 ? count : null
  }

  function tokens(count: number | null) {
    return count === null ? '—' : t('composer.tokens', { count: formatNumber(count) })
  }

  // A draft is not the prompt. Never mix the next model's window with the last call.
  const contextModel = $derived(usage ? usage.modelId : provider ? modelId : '')
  const reported = $derived(tokenCount(usage?.contextLimit))
  const limit = $derived(
    reported ?? tokenCount(catalog.find((m) => m.id === contextModel)?.context_length)
  )
  const used = $derived(tokenCount(usage?.inputTokens))
  const available = $derived(used && limit ? Math.max(0, limit - used) : null)
  const percent = $derived(used && limit ? (100 * used) / limit : null)
  const share = $derived(
    percent === null ? '' : percent < 1 ? ' (<1%)' : ` (${Math.round(percent)}%)`
  )
  // The colour only says how close the window is to filling up.
  const level = $derived((percent ?? 0) >= 90 ? 'full' : (percent ?? 0) >= 70 ? 'high' : 'low')
  const details = $derived.by(() => {
    const source = t(usage ? 'composer.lastCall' : 'composer.unknownUsage')
    const window = t('composer.window', { value: tokens(limit) })
    return [
      [source, contextModel].filter(Boolean).join(' · '),
      limit ? `${window} (${t(reported ? 'composer.provider' : 'composer.catalog')})` : window,
      t('composer.used', { value: tokens(used) }) + share,
      t('composer.available', { value: tokens(available) }),
    ].join('\n')
  })
</script>

<div class="composer-controls">
  <div
    class="model"
    bind:this={modelField}
    {@attach fromAction(tooltip, () =>
      editing ? undefined : local ? t('settings.modelPicker.localHint') : shown
    )}
    onfocusout={onFocusOut}
    role="group"
    aria-label={modelLabel}
  >
    {#if provider && editing && canPick && !disabled}
      <ModelPicker
        route={provider}
        value={modelId}
        label={modelLabel}
        {customUrl}
        {enabledProviders}
        {emptyLabel}
        allowEmpty={!!emptyLabel}
        onpick={onproviderpick ? pickProvider : undefined}
        onchoose={finishEditing}
      />
    {:else}
      <SelectTrigger
        bind:element={modelButton}
        label={shown}
        aria-label={provider ? `${modelLabel}: ${shown}` : modelLabel}
        size="sm"
        variant="quiet"
        disabled={disabled || !canPick}
        onclick={editModel}
      />
    {/if}
  </div>
  {#key disabled || !remoteReady || support === 'none'}
    <ToolbarMenu label={reasoningLabel} {items}>
      {#snippet trigger(props, { open })}
        <span
          {@attach fromAction(tooltip, () => (provider ? reasoningHintText(support) : undefined))}
        >
          <SelectTrigger
            {...props}
            size="sm"
            variant="quiet"
            {open}
            label={value}
            aria-label={provider ? `${reasoningLabel}: ${value}` : reasoningLabel}
            disabled={disabled || !remoteReady || support === 'none'}
          />
        </span>
      {/snippet}
    </ToolbarMenu>
  {/key}
  <span
    class={['context', `context--${level}`]}
    role="img"
    aria-label={details}
    {@attach fromAction(tooltip, () => details)}
    style:--used="{percent ?? 0}%"
  ></span>
</div>

<style>
  .composer-controls {
    display: flex;
    flex: 1 1 auto;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-1);
    min-width: 0;
  }

  .model {
    max-width: min(100%, 13rem);
    min-width: 0;
    overflow-wrap: anywhere;
  }

  .model :global(.model-picker__label) {
    position: absolute;
    clip-path: inset(50%);
  }

  .model :global(input) {
    height: var(--control-height-sm);
    font-size: var(--font-size-xs);
  }

  /* A ring that fills clockwise from the top; the numbers are in its tooltip. */
  .context {
    --level: var(--color-success);
    flex: none;
    width: 18px;
    height: 18px;
    margin-inline: auto var(--space-1);
    border-radius: 50%;
    background: conic-gradient(
      var(--level) var(--used, 0%),
      color-mix(in srgb, var(--color-text-secondary) 35%, transparent) 0
    );
    mask: radial-gradient(farthest-side, transparent calc(100% - 3px), black calc(100% - 2.5px));
    cursor: help;
  }

  .context--high {
    --level: var(--color-warning);
  }

  .context--full {
    --level: var(--color-danger);
  }
</style>
