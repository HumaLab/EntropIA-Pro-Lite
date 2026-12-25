<script lang="ts">
  import { fromAction } from 'svelte/attachments'
  import { tick } from 'svelte'
  import { floatingPopup, Input, scrollOptionIntoView } from '@entropia/ui'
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
   *
   * Merged mode (ENT-004b): when `onpick` is given, the picker lists the
   * catalogs of every `enabledProviders` entry together, each row carrying
   * its provenance badge (OpenRouter / Servidor propio / Local), and
   * choosing a row reports `{ provider, modelId }` so the caller writes the
   * provider key and the matching slot together. Identity in memory is that
   * struct, never a concatenated string; the listbox key combines both only
   * to tell two providers apart. Without `onpick` the picker behaves exactly
   * as the legacy single-route field above, so older callers are untouched.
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
    emptyProvider = 'openrouter',
    customUrl = '',
    localSlot = 'generation',
    autoNote = false,
    provider = route,
    enabledProviders,
    onpick,
    localOffered = false,
  }: {
    route: ModelRoute
    value?: string
    /** Legacy single-route commit. Required without `onpick`; unused in
     * merged mode, where the pair travels through `onpick` instead. */
    onchoose?: (id: string) => void
    /** Field label, shown above the control. */
    label: string
    hint?: string
    placeholder?: string
    /** Whether a blank option (inheritance) leads the empty-query list. */
    allowEmpty?: boolean
    /** Label of the blank option. */
    emptyLabel?: string
    emptyProvider?: 'openrouter' | 'custom'
    /** Custom server base URL, read when the route is `custom`. */
    customUrl?: string
    /** Which local id a `local` route shows. */
    localSlot?: LocalModelSlot
    /** Whether to note that the local model answers first (Pro auto mode). */
    autoNote?: boolean
    /** Currently selected provider; the shown value belongs to its slot. */
    provider?: ModelRoute
    /** Catalogs the merged list draws from (remote entries plus `local`
     * only when `localOffered`). Defaults to the single legacy route. */
    enabledProviders?: ModelRoute[]
    /** Merged-mode commit: the provider and model id chosen together. */
    onpick?: (selection: { provider: ModelRoute; modelId: string }) => void
    /** Whether the merged list offers the local engine as a choice. The
     * caller gates this (Pro build and a flow the engine serves); Lite
     * never offers it. */
    localOffered?: boolean
  } = $props()

  /** Merged mode lists several providers; legacy mode lists one route. */
  const merged = $derived(onpick !== undefined)
  /** Remote providers the merged list draws from. */
  const mergedSources = $derived<readonly ModelRoute[]>(
    merged ? (enabledProviders ?? [route]).filter((entry) => entry !== 'local') : [route]
  )
  const offersLocal = $derived(merged && localOffered)

  /** One merged row: the provider is the identity, the id is its model. */
  interface MergedOption {
    provider: ModelRoute
    id: string
    label: string
  }

  function providerBadge(entry: ModelRoute): string {
    return t(`settings.modelPicker.provider.${entry}`)
  }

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
  const popupOptions = {
    anchor: () => inputEl ?? null,
    minWidth: 320,
    maxWidth: 560,
    maxHeight: 240,
    onOutside: closeListFromOutside,
  }

  /** More than this is a wall of rows, not a list; the rest are announced. */
  const MAX_OPTIONS = 50

  // The live catalog follows the route: OpenRouter needs no key, the custom
  // server is read from its URL. A new route closes the list and resyncs.
  // Merged mode has its own fetch below; the legacy field stays exactly as
  // older callers (Help, Research) rely on it.
  $effect(() => {
    if (merged) return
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
    // reset the field for that case. In merged mode the shown text follows
    // the selected provider: the local engine id for a `local` pick, the
    // slot value otherwise.
    if (typing || focused) return
    if (merged) {
      const shown = provider === 'local' ? (mergedLocalId ?? '') : value
      if (query === shown) return
      query = shown
      lastEmitted = value
      return
    }
    if (value === lastEmitted && query === value) return
    query = value
    lastEmitted = value
  })

  // Merged mode (ENT-004b): one catalog per enabled remote provider,
  // fetched together. A provider that fails only drops its own rows, so a
  // downed custom server never blocks the OpenRouter catalog. The local
  // engine id loads alongside when the caller offers it.
  let mergedByProvider = $state<Record<'openrouter' | 'custom', ModelInfo[]>>({
    openrouter: [],
    custom: [],
  })
  let mergedFailures = $state<string[]>([])
  let mergedLoaded = $state(false)
  let mergedLocalId = $state<string | null>(null)
  /** Identity of the last merged pick, so our own echo is not re-applied. */
  let lastPicked = $state('')

  $effect(() => {
    if (!merged) return
    void mergedSources
    void customUrl
    void localSlot
    void offersLocal
    open = false
    highlight = -1
    typing = false
    autoDone = false
    mergedByProvider = { openrouter: [], custom: [] }
    mergedFailures = []
    mergedLoaded = false
    mergedLocalId = null
    lastPicked = ''
    const alive = { current: true }
    const remote = mergedSources.filter(
      (entry): entry is 'openrouter' | 'custom' => entry === 'openrouter' || entry === 'custom'
    )
    // A custom catalog is read from its URL: without one there is nothing
    // to fetch and no failure to report (the empty-URL probe would only
    // paint an error the user never asked about).
    const fetchable = remote.filter((entry) => entry === 'openrouter' || customUrl.trim() !== '')
    type MergedRead =
      | { entry: 'openrouter' | 'custom'; list: ModelInfo[]; failure?: string }
      | { entry: 'local'; list: ModelInfo[]; localId?: string; failure?: string }
    const reads: Array<Promise<MergedRead>> = fetchable.map((entry) => {
      const source: ModelCatalogSource = entry === 'custom' ? 'custom' : 'openrouter'
      const base = entry === 'custom' ? customUrl : ''
      return llmModelCatalog(source, base).then(
        (list): MergedRead => ({ entry, list: Array.isArray(list) ? list : [] }),
        (error: unknown): MergedRead => ({
          entry,
          list: [],
          failure: error instanceof Error ? error.message : String(error),
        })
      )
    })
    if (offersLocal) {
      reads.push(
        llmLocalModelIds().then(
          (ids): MergedRead => {
            const localId = localSlot === 'ocrCorrection' ? ids?.ocrCorrection : ids?.generation
            if (!localId) {
              return { entry: 'local', list: [], failure: 'llm_local_model_ids: empty response' }
            }
            return { entry: 'local', list: [], localId }
          },
          (error: unknown): MergedRead => ({
            entry: 'local',
            list: [],
            failure: error instanceof Error ? error.message : String(error),
          })
        )
      )
    }
    void Promise.all(reads).then((results) => {
      if (!alive.current) return
      const next: Record<'openrouter' | 'custom', ModelInfo[]> = {
        openrouter: [],
        custom: [],
      }
      const failures: string[] = []
      for (const result of results) {
        if ('localId' in result && result.localId) mergedLocalId = result.localId
        else if (result.entry === 'openrouter' || result.entry === 'custom') {
          next[result.entry] = result.list
        }
        if ('failure' in result && result.failure) failures.push(result.failure)
      }
      mergedByProvider = next
      mergedFailures = failures
      mergedLoaded = true
      if (offersLocal && mergedLocalId) query = provider === 'local' ? mergedLocalId : value
      else query = value
      lastEmitted = value
    })
    return () => {
      alive.current = false
    }
  })

  /** Every merged row: remote catalog entries plus the local engine id. */
  const mergedAll = $derived.by((): MergedOption[] => {
    if (!merged) return []
    const rows: MergedOption[] = []
    for (const entry of mergedSources) {
      if (entry !== 'openrouter' && entry !== 'custom') continue
      for (const model of mergedByProvider[entry]) {
        rows.push({ provider: entry, id: model.id, label: labelFor(model) })
      }
    }
    if (offersLocal && mergedLocalId) {
      rows.push({ provider: 'local', id: mergedLocalId, label: mergedLocalId })
    }
    return rows
  })

  /** A provider whose catalog failed is reported; the field stays usable
   * while at least one source answered. Merged list rows needing `needle`
   * live below, after its declaration. */
  const mergedError = $derived(
    mergedLoaded && mergedFailures.length > 0 ? (mergedFailures[0] ?? null) : null
  )
  const mergedEmpty = $derived(mergedLoaded && mergedAll.length === 0)
  const mergedDisabled = $derived(mergedLoaded && mergedError !== null && mergedAll.length === 0)

  $effect(() => {
    // With a single remote row and an empty slot, adopt it with its
    // provider (S4 generalized): choosing writes both keys together. The
    // local row stays listed, so the engine remains one click away.
    // Never switch the assigned provider implicitly: only a row from the
    // selected provider may fill its own slot. A blank with allowEmpty is
    // an intentional inheritance, never a gap to fill.
    if (!merged || !mergedLoaded || mergedError || autoDone) return
    if (allowEmpty) return
    const rows = mergedAll.filter((row) => row.provider !== 'local')
    if (rows.length === 1 && value.trim() === '' && rows[0] && rows[0].provider === provider) {
      autoDone = true
      const pick = { provider: rows[0].provider, modelId: rows[0].id }
      lastPicked = `${pick.provider}:${pick.modelId}`
      lastEmitted = pick.modelId
      query = pick.modelId
      onpick?.(pick)
    }
  })

  $effect(() => {
    // A custom server with a single model fills an empty slot itself (S4).
    // A blank with allowEmpty is an intentional inheritance, never a gap.
    if (route !== 'custom' || !loaded || loadError || autoDone) return
    if (allowEmpty) return
    if (models.length === 1 && value.trim() === '' && models[0]) {
      autoDone = true
      lastEmitted = models[0].id
      onchoose?.(models[0].id)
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

  const mergedMatches = $derived.by((): MergedOption[] => {
    if (!merged || !needle) return []
    const rows = mergedAll.filter((row) => row.id.toLowerCase().includes(needle))
    // The selected provider's rows lead, so Enter keeps the current slot
    // when both catalogs list the same id.
    const mine = rows.filter((row) => row.provider === provider)
    const rest = rows.filter((row) => row.provider !== provider)
    return [...mine, ...rest]
  })

  /** Empty query: the S6 OpenRouter suggestions first, then the rest in
   * catalog order (OpenRouter rows, custom rows), the local engine last.
   * When the selected provider is `custom`, its rows lead instead, so the
   * field keeps editing the custom slot. */
  const mergedOffered = $derived.by((): MergedOption[] => {
    if (needle) return mergedMatches
    const openrouter = mergedAll.filter((row) => row.provider === 'openrouter')
    const byId = new Map(openrouter.map((row) => [row.id.toLowerCase(), row]))
    const suggested = OPENROUTER_SUGGESTIONS.map((id) => byId.get(id.toLowerCase())).filter(
      (row): row is MergedOption => row !== undefined
    )
    const suggestedIds = new Set(suggested.map((row) => row.id.toLowerCase()))
    const openrouterRest = openrouter.filter((row) => !suggestedIds.has(row.id.toLowerCase()))
    const custom = mergedAll.filter((row) => row.provider === 'custom')
    const local = mergedAll.filter((row) => row.provider === 'local')
    return provider === 'custom'
      ? [...custom, ...suggested, ...openrouterRest, ...local]
      : [...suggested, ...openrouterRest, ...custom, ...local]
  })

  const mergedShown = $derived(mergedOffered.slice(0, MAX_OPTIONS))

  const mergedOptions = $derived([
    ...(allowEmpty && !needle
      ? [{ key: `${emptyProvider}:`, provider: emptyProvider, id: '', label: emptyLabel }]
      : []),
    ...mergedShown.map((row) => ({
      key: `${row.provider}:${row.id}`,
      provider: row.provider,
      id: row.id,
      label: row.label,
    })),
  ])

  const mergedHidden = $derived(Math.max(0, mergedOffered.length - mergedShown.length))

  /** A stored id the selected provider no longer lists is reported, never replaced. */
  const mergedUnknown = $derived.by(() => {
    if (!mergedLoaded || mergedError !== null || provider === 'local') return false
    if (provider !== 'openrouter' && provider !== 'custom') return false
    if (value.trim() === '') return false
    const listed = mergedByProvider[provider].some(
      (model) => model.id.toLowerCase() === value.trim().toLowerCase()
    )
    return !listed && (needle === '' || mergedMatches.length === 0)
  })

  /** The list the template renders: one route in legacy mode, every
   * enabled provider in merged mode. */
  const listOptions = $derived<
    Array<{ key: string; provider?: ModelRoute; id: string; label: string }>
  >(merged ? mergedOptions : options.map((option) => ({ ...option, key: option.id })))
  const listHidden = $derived(merged ? mergedHidden : hidden)
  const listDisabled = $derived(merged ? mergedDisabled : fieldDisabled)

  const listOpen = $derived(open && !listDisabled && listOptions.length > 0)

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
      highlight = typing
        ? 0
        : listOptions.findIndex((option) =>
            merged
              ? option.id === (provider === 'local' ? (mergedLocalId ?? '') : value) &&
                (option.provider ?? route) === (provider === 'local' ? 'local' : provider)
              : option.id === value
          )
    } else {
      highlight = (merged ? mergedMatches.length : matches.length) > 0 ? 0 : -1
    }
    scrollHighlightIntoView()
  }

  function showList() {
    if (listDisabled) return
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
    open = !listDisabled
    landHighlight()
  }

  function scrollHighlightIntoView() {
    if (highlight < 0) return
    const option = () => document.getElementById(`${uid}-option-${highlight}`)
    const current = option()
    if (current) scrollOptionIntoView(current)
    else void tick().then(() => scrollOptionIntoView(option()))
  }

  function move(delta: number) {
    if (!open) {
      showList()
      scrollHighlightIntoView()
      return
    }
    if (listOptions.length === 0) return
    const from = highlight < 0 ? (delta > 0 ? -1 : 0) : highlight
    highlight = Math.min(Math.max(from + delta, 0), listOptions.length - 1)
    scrollHighlightIntoView()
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
    onchoose?.(id)
  }

  /** Adopts a merged row: the provider and the model id travel together,
   * so the caller writes both keys and never splits the pair. */
  function pickMerged(option: { provider?: ModelRoute; id: string }) {
    const picked = option.provider ?? route
    query = option.id
    typing = false
    open = false
    highlight = -1
    reselect()
    const identity = `${picked}:${option.id}`
    if (identity === lastPicked) return
    lastPicked = identity
    lastEmitted = option.id
    onpick?.({ provider: picked, modelId: option.id })
  }

  /** Free text never travels: without a catalog entry, the field keeps its value. */
  function restore() {
    query = merged && provider === 'local' ? (mergedLocalId ?? '') : value
    lastEmitted = value
    typing = false
    open = false
    highlight = -1
    reselect()
  }

  function closeListFromOutside() {
    restore()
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
        const option = highlight >= 0 ? listOptions[highlight] : undefined
        if (open && option) {
          event.preventDefault()
          return merged ? pickMerged(option) : choose(option.id)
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
  {#if route === 'local' && !merged}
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
        disabled={listDisabled}
        autocomplete="off"
        spellcheck="false"
        oninput={handleInput}
        onkeydown={handleKeydown}
        onfocus={handleFocus}
        onblur={handleBlur}
      />
      {#if listOpen}
        <div class="model-picker__dropdown" {@attach fromAction(floatingPopup, () => popupOptions)}>
          <div class="model-picker__list" id="{uid}-listbox" role="listbox" aria-label={label}>
            {#each listOptions as option, index (option.key)}
              <button
                type="button"
                class={[
                  'model-picker__option',
                  { 'model-picker__option--active': index === highlight },
                ]}
                role="option"
                id="{uid}-option-{index}"
                aria-selected={index === highlight}
                tabindex="-1"
                onmousedown={(event) => event.preventDefault()}
                onclick={() => (merged ? pickMerged(option) : choose(option.id))}
              >
                <span class="model-picker__option-label">{option.label}</span>
                {#if merged && option.provider}
                  <span class="model-picker__badge">{providerBadge(option.provider)}</span>
                {/if}
              </button>
            {/each}
          </div>
          {#if listHidden > 0}
            <p class="model-picker__more">
              {$currentLocale && t('settings.modelList.moreMatches', { count: listHidden })}
            </p>
          {/if}
        </div>
      {/if}
    </div>
    {#if merged}
      {#if mergedError && mergedAll.length === 0}
        <p class="model-picker__error" role="alert">
          {$currentLocale && t('settings.modelPicker.catalogError', { error: mergedError })}
        </p>
      {:else if !mergedLoaded}
        <p class="model-picker__hint">{$currentLocale && t('settings.modelPicker.loading')}</p>
      {:else}
        {#if mergedError}
          <p class="model-picker__error" role="alert">
            {$currentLocale && t('settings.modelPicker.catalogError', { error: mergedError })}
          </p>
        {/if}
        {#if mergedEmpty}
          <p class="model-picker__hint">{$currentLocale && t('settings.modelPicker.noModels')}</p>
        {:else if mergedUnknown}
          <p class="model-picker__hint" role="status">
            {$currentLocale && t('settings.modelPicker.notInCatalog', { id: value })}
          </p>
        {/if}
      {/if}
    {:else if loadError}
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
    {#if autoNote && !listDisabled && autoLocalId}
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
    z-index: var(--z-dropdown);
    display: flex;
    width: max-content;
    min-width: min(20rem, calc(100vw - 2 * var(--space-2)));
    max-width: calc(100vw - 2 * var(--space-2));
    box-sizing: border-box;
    overflow-y: auto;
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
  }

  .model-picker__option {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    width: max-content;
    min-width: 100%;
    max-width: 100%;
    box-sizing: border-box;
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
    cursor: pointer;
  }

  /* The id keeps the row's ellipsis; the badge never shrinks. */
  .model-picker__option-label {
    flex: 1 1 auto;
    min-width: 0;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  /* Provenance of a merged row: which provider serves this model. */
  .model-picker__badge {
    flex: none;
    padding: 0 var(--space-1);
    border: 1px solid var(--border-panel);
    border-radius: var(--radius-control);
    color: var(--color-text-muted);
    font-size: var(--font-size-2xs);
    font-weight: var(--font-weight-medium);
    white-space: nowrap;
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
