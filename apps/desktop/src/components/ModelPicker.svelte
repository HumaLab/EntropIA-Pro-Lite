<script lang="ts">
  import { tick } from 'svelte'
  import { Input } from '@entropia/ui'
  import { locale, t } from '$lib/i18n'
  import {
    llmLocalModelIds,
    llmModelCatalog,
    type ModelCatalogSource,
    type ModelInfo,
  } from '$lib/settings'
  import { OPENROUTER_SUGGESTIONS, type LocalModelSlot, type ModelRoute } from '$lib/model-fields'

  /**
   * The single shared model picker (S5). Route-aware: `local` shows the id
   * the local engine actually runs, read-only (S2); `openrouter` offers the
   * OpenRouter catalog with the S6 suggestions first on an empty query;
   * `custom` lists the whole custom-server catalog with no suggestions (S4).
   * Only catalog entries can be chosen — never arbitrary free text — so the
   * field can never hold a value its engine cannot serve. A stored value the
   * catalog no longer lists is reported, never replaced.
   */
  let {
    route,
    value = '',
    onchoose,
    label,
    hint,
    placeholder = '',
    allowEmpty = false,
    emptyLabel = '',
    customUrl = '',
    localSlot = 'generation',
    autoNote = false,
  }: {
    route: ModelRoute
    value?: string
    onchoose: (id: string) => void
    /** Field label, shown above the control. */
    label: string
    hint?: string
    placeholder?: string
    /** Whether a blank option (inheritance) leads the empty-query list. */
    allowEmpty?: boolean
    /** Label of the blank option. */
    emptyLabel?: string
    /** Custom server base URL, read when the route is `custom`. */
    customUrl?: string
    /** Which local id a `local` route shows. */
    localSlot?: LocalModelSlot
    /** Whether to note that the local model answers first (Pro auto mode). */
    autoNote?: boolean
  } = $props()

  const currentLocale = locale
  let models = $state<ModelInfo[]>([])
  /** The catalog failed to load; the field then accepts no new selection. */
  let loadError = $state<string | null>(null)
  let loaded = $state(false)
  /** The local id a `local` route shows. */
  let localId = $state<string | null>(null)
  /** The configured local model the auto-mode note names. */
  let autoLocalId = $state<string | null>(null)

  // Auto mode answers locally first: the note names the model actually
  // configured, never a fixed one.
  $effect(() => {
    autoLocalId = null
    if (!autoNote) return
    const slot = localSlot
    const alive = { current: true }
    llmLocalModelIds()
      .then((ids) => {
        if (alive.current)
          autoLocalId = slot === 'ocrCorrection' ? ids.ocrCorrection : ids.generation
      })
      .catch(() => {})
    return () => {
      alive.current = false
    }
  })
  let open = $state(false)
  let focused = $state(false)
  /**
   * Whether the field is filtering. Focusing a field that already shows the
   * chosen model lists the suggestions; only what the user types narrows it.
   * A shown id is not a query until there is a keystroke behind it.
   */
  let typing = $state(false)
  let highlight = $state(-1)
  let inputEl: HTMLInputElement | undefined = $state()
  // The field starts on the parent's value; from there the parent owns it and
  // the effect below follows it whenever the user is not typing.
  // svelte-ignore state_referenced_locally
  let query = $state(value)
  /** The last id sent to the parent, so a Tab followed by its blur restores once. */
  // svelte-ignore state_referenced_locally
  let lastEmitted = value
  /** The single-model auto-select fires once per catalog load. */
  let autoDone = $state(false)
  const uid = `model-picker-${Math.random().toString(36).slice(2, 8)}`

  /** More than this is a wall of rows, not a list; the rest are announced. */
  const MAX_OPTIONS = 50

  // The live catalog follows the route: OpenRouter needs no key, the custom
  // server is read from its URL. A new route closes the list and resyncs.
  $effect(() => {
    void route
    void customUrl
    void localSlot
    open = false
    highlight = -1
    typing = false
    autoDone = false
    loadError = null
    loaded = false
    models = []
    localId = null
    const alive = { current: true }
    if (route === 'local') {
      llmLocalModelIds()
        .then((ids) => {
          if (!alive.current) return
          localId = localSlot === 'ocrCorrection' ? ids.ocrCorrection : ids.generation
          loaded = true
        })
        .catch((error: unknown) => {
          if (!alive.current) return
          loadError = error instanceof Error ? error.message : String(error)
          loaded = true
        })
      return () => {
        alive.current = false
      }
    }
    const source: ModelCatalogSource = route === 'custom' ? 'custom' : 'openrouter'
    const base = route === 'custom' ? customUrl : ''
    llmModelCatalog(source, base)
      .then((list) => {
        if (!alive.current) return
        models = Array.isArray(list) ? list : []
        loaded = true
      })
      .catch((error: unknown) => {
        if (!alive.current) return
        loadError = error instanceof Error ? error.message : String(error)
        loaded = true
      })
    return () => {
      alive.current = false
    }
  })

  $effect(() => {
    // Follow the parent while the field is at rest, never mid-typing.
    // `value === lastEmitted` is our own echo coming back. A route switch
    // swaps which slot the parent shows, so the fetch effect above already
    // reset the field for that case.
    if (typing || focused) return
    if (value === lastEmitted && query === value) return
    query = value
    lastEmitted = value
  })

  $effect(() => {
    // A custom server with a single model fills an empty slot itself (S4).
    if (route !== 'custom' || !loaded || loadError || autoDone) return
    if (models.length === 1 && value.trim() === '' && models[0]) {
      autoDone = true
      lastEmitted = models[0].id
      onchoose(models[0].id)
    }
  })

  function labelFor(model: ModelInfo): string {
    // The context window only when the provider published one: a custom
    // server's catalog usually carries ids alone.
    const context = model.context_length
    return typeof context === 'number' && context > 0
      ? `${model.id} · ${Math.round(context / 1024)}k`
      : model.id
  }

  /** What the typing is looking for; empty until there is a keystroke. */
  const needle = $derived(typing ? query.trim().toLowerCase() : '')

  const matches = $derived.by(() => {
    if (!needle) return []
    return models.filter(
      (model) =>
        model.id.toLowerCase().includes(needle) || (model.name ?? '').toLowerCase().includes(needle)
    )
  })

  /** Without a query: the S6 suggestions first (only those present), then the
   * rest in catalog order. A custom server has no suggestions: its whole
   * catalog is listed. */
  const offered = $derived.by(() => {
    if (needle) return matches
    if (route === 'custom') return models
    const byId = new Map(models.map((model) => [model.id.toLowerCase(), model]))
    const suggested = OPENROUTER_SUGGESTIONS.map((id) => byId.get(id.toLowerCase())).filter(
      (model): model is ModelInfo => model !== undefined
    )
    const suggestedIds = new Set(suggested.map((model) => model.id.toLowerCase()))
    return [...suggested, ...models.filter((model) => !suggestedIds.has(model.id.toLowerCase()))]
  })

  const shown = $derived(offered.slice(0, MAX_OPTIONS))

  const options = $derived([
    ...(allowEmpty && !needle ? [{ id: '', label: emptyLabel }] : []),
    ...shown.map((model) => ({ id: model.id, label: labelFor(model) })),
  ])

  const hidden = $derived(Math.max(0, offered.length - shown.length))

  const fieldDisabled = $derived(loadError !== null)

  const listOpen = $derived(open && !fieldDisabled && options.length > 0)

  const trimmedValue = $derived(value.trim())

  const inCatalog = $derived(
    models.some((model) => model.id.toLowerCase() === trimmedValue.toLowerCase())
  )

  /** A stored id the catalog no longer lists is reported, never replaced. */
  const unknown = $derived(
    loaded &&
      !loadError &&
      trimmedValue !== '' &&
      !inCatalog &&
      (needle === '' || matches.length === 0)
  )

  /** The highlighted row when the list opens; typing highlights the first match. */
  function landHighlight() {
    if (!needle) {
      // Focusing lists the suggestions with the current model highlighted;
      // clearing the text lands on the first row (the blank option, when the
      // field has one).
      highlight = typing ? 0 : options.findIndex((option) => option.id === value)
      return
    }
    highlight = matches.length > 0 ? 0 : -1
  }

  function showList() {
    if (fieldDisabled) return
    open = true
    landHighlight()
  }

  function handleFocus(event: FocusEvent) {
    focused = true
    typing = false
    // Selecting the value means the first keystroke replaces it instead of
    // appending to a model id nobody can finish by hand.
    ;(event.currentTarget as HTMLInputElement).select?.()
    showList()
  }

  function handleInput(event: Event) {
    query = (event.currentTarget as HTMLInputElement).value
    typing = true
    open = !fieldDisabled
    landHighlight()
  }

  function move(delta: number) {
    if (!open) return showList()
    if (options.length === 0) return
    const from = highlight < 0 ? (delta > 0 ? -1 : 0) : highlight
    highlight = Math.min(Math.max(from + delta, 0), options.length - 1)
  }

  /** Selects the whole value, so the next keystroke replaces the id. */
  function reselect() {
    void tick().then(() => {
      if (focused) inputEl?.select()
    })
  }

  /** Adopts `id` as the field's value, committing it once. */
  function choose(id: string) {
    query = id
    typing = false
    open = false
    highlight = -1
    reselect()
    if (id === value || id === lastEmitted) return
    lastEmitted = id
    onchoose(id)
  }

  /** Free text never travels: without a catalog entry, the field keeps its value. */
  function restore() {
    query = value
    lastEmitted = value
    typing = false
    open = false
    highlight = -1
    reselect()
  }

  function handleKeydown(event: KeyboardEvent) {
    switch (event.key) {
      case 'ArrowDown':
        event.preventDefault()
        return move(1)
      case 'ArrowUp':
        event.preventDefault()
        return move(-1)
      case 'Enter': {
        const option = highlight >= 0 ? options[highlight] : undefined
        if (open && option) {
          event.preventDefault()
          return choose(option.id)
        }
        event.preventDefault()
        return restore()
      }
      case 'Escape':
        if (!open && !typing) return
        event.preventDefault()
        return restore()
      case 'Tab':
        // Tab moves on, leaving the stored value behind, never a draft.
        return restore()
    }
  }

  function handleBlur() {
    focused = false
    restore()
    open = false
    highlight = -1
  }
</script>

<div class="model-picker">
  <span class="model-picker__label" id="{uid}-label">{label}</span>
  {#if route === 'local'}
    {#if loadError}
      <p class="model-picker__error" role="alert">
        {$currentLocale && t('settings.modelPicker.catalogError', { error: loadError })}
      </p>
    {:else if !loaded}
      <p class="model-picker__hint">{$currentLocale && t('settings.modelPicker.loading')}</p>
    {:else}
      <p class="model-picker__local" role="status">{localId}</p>
    {/if}
    {#if hint}
      <p class="model-picker__hint">{hint}</p>
    {:else}
      <p class="model-picker__hint">
        {$currentLocale && t('settings.modelPicker.localHint')}
      </p>
    {/if}
  {:else}
    <div class="model-picker__field">
      <Input
        role="combobox"
        aria-labelledby="{uid}-label"
        aria-expanded={listOpen}
        aria-controls="{uid}-listbox"
        aria-autocomplete="list"
        aria-activedescendant={listOpen && highlight >= 0
          ? `${uid}-option-${highlight}`
          : undefined}
        bind:element={inputEl}
        placeholder={placeholder || emptyLabel}
        value={query}
        disabled={fieldDisabled}
        autocomplete="off"
        spellcheck="false"
        oninput={handleInput}
        onkeydown={handleKeydown}
        onfocus={handleFocus}
        onblur={handleBlur}
      />
      {#if listOpen}
        <div class="model-picker__dropdown">
          <div class="model-picker__list" id="{uid}-listbox" role="listbox" aria-label={label}>
            {#each options as option, index (option.id)}
              <button
                type="button"
                class="model-picker__option"
                class:model-picker__option--active={index === highlight}
                role="option"
                id="{uid}-option-{index}"
                aria-selected={index === highlight}
                tabindex="-1"
                onmousedown={(event) => event.preventDefault()}
                onclick={() => choose(option.id)}
              >
                {option.label}
              </button>
            {/each}
          </div>
          {#if hidden > 0}
            <p class="model-picker__more">
              {$currentLocale && t('settings.modelList.moreMatches', { count: hidden })}
            </p>
          {/if}
        </div>
      {/if}
    </div>
    {#if loadError}
      <p class="model-picker__error" role="alert">
        {$currentLocale && t('settings.modelPicker.catalogError', { error: loadError })}
      </p>
    {:else if !loaded}
      <p class="model-picker__hint">{$currentLocale && t('settings.modelPicker.loading')}</p>
    {:else if models.length === 0}
      <p class="model-picker__hint">{$currentLocale && t('settings.modelPicker.noModels')}</p>
    {:else if unknown}
      <p class="model-picker__hint" role="status">
        {$currentLocale && t('settings.modelPicker.notInCatalog', { id: value })}
      </p>
    {/if}
    {#if hint}
      <p class="model-picker__hint">{hint}</p>
    {/if}
    {#if autoNote && !loadError && autoLocalId}
      <p class="model-picker__hint">
        {$currentLocale && t('settings.modelPicker.autoNote', { model: autoLocalId })}
      </p>
    {/if}
  {/if}
</div>

<style>
  /* Same shape as the Input next to it (label above, control the width of
     the column, `control-height-md` tall), so swapping one for the other
     moves nothing. */
  .model-picker {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
    flex: 1 1 0;
    min-width: 0;
  }

  .model-picker__label {
    font-family: var(--font-ui);
    font-size: var(--font-size-xs);
    font-weight: var(--font-weight-medium);
    color: var(--color-text-secondary);
    user-select: none;
  }

  /* The field is Input, never a native <select>, whose popup the operating
     system paints. */
  .model-picker__field {
    position: relative;
    min-width: 0;
  }

  /* The list floats over the form below it: the column is narrow and the rows
     are longer than it, so it may not push anything down. */
  .model-picker__dropdown {
    position: absolute;
    top: calc(100% + var(--space-1));
    left: 0;
    right: 0;
    z-index: var(--z-popover);
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
    padding: var(--space-1);
    border: 1px solid var(--border-panel);
    border-radius: var(--radius-input);
    background: var(--surface-toolbar);
    box-shadow: var(--shadow-md);
  }

  .model-picker__list {
    display: flex;
    flex-direction: column;
    max-height: 240px;
    overflow-y: auto;
  }

  .model-picker__option {
    display: block;
    width: 100%;
    min-height: var(--control-height-xs);
    padding: var(--space-1) var(--space-2);
    border: none;
    border-radius: var(--radius-control);
    background: transparent;
    color: var(--color-text-secondary);
    font-family: var(--font-ui);
    font-size: var(--font-size-xs);
    font-weight: var(--font-weight-medium);
    text-align: start;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    cursor: pointer;
  }

  .model-picker__option:hover,
  .model-picker__option--active {
    background: var(--surface-input);
    color: var(--color-text-primary);
  }

  .model-picker__more {
    margin: 0;
    padding: var(--space-1) var(--space-2);
    color: var(--color-text-muted);
    font-family: var(--font-ui);
    font-size: var(--font-size-2xs);
  }

  .model-picker__hint {
    margin: 0;
    font-family: var(--font-ui);
    font-size: var(--font-size-xs);
    color: var(--color-text-secondary);
  }

  .model-picker__local {
    margin: 0;
    font-family: var(--font-ui);
    font-size: var(--font-size-xs);
    color: var(--color-text-primary);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .model-picker__error {
    margin: 0;
    font-family: var(--font-ui);
    font-size: var(--font-size-xs);
    color: var(--color-danger);
  }
</style>
