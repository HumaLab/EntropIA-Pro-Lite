<script lang="ts">
  import { fromAction } from 'svelte/attachments'
  /**
   * What a blank Navegador tab shows: the person's sites as tiles, and the
   * search engine the address bar uses. A tile opens its site; the pencil and
   * the cross edit or remove it; the "+" tile adds one. The list and the engine
   * are app settings, saved as soon as they change.
   *
   * It is drawn in the page area while the tab has no page, so no native
   * webview covers it, and its menu (attached to <body>) is visible.
   */
  import {
    ActionIcon,
    Button,
    IconButton,
    Input,
    SelectTrigger,
    ToolbarMenu,
    tooltip,
    type ToolbarMenuItem,
  } from '@entropia/ui'
  import { locale, t } from '$lib/i18n'
  import { SEARCH_ENGINES, type SearchEngineId } from '$lib/navegador-address'
  import {
    MAX_SHORTCUTS,
    addShortcut,
    removeShortcut,
    shortcutHost,
    updateShortcut,
    type Shortcut,
  } from '$lib/navegador-shortcuts'
  import { tileSite } from '$lib/navegador-thumbs'

  interface Props {
    shortcuts: Shortcut[]
    /** Each site's picture as a `data:` URL, by site; a tile without one shows a placeholder. */
    thumbnails?: Record<string, string>
    engine: SearchEngineId
    onopen: (url: string) => void
    onchange: (next: Shortcut[]) => void
    onengine: (engine: SearchEngineId) => void
  }

  let { shortcuts, thumbnails = {}, engine, onopen, onchange, onengine }: Props = $props()

  function pictureOf(shortcut: Shortcut): string | undefined {
    const site = tileSite(shortcut.url)
    return site ? thumbnails[site] : undefined
  }

  const currentLocale = locale
  /** The tile being edited: an id, `'new'` for the "+" tile, or none. */
  let editing = $state<string | null>(null)
  let draftTitle = $state('')
  let draftUrl = $state('')
  let invalid = $state(false)

  const canAdd = $derived(shortcuts.length < MAX_SHORTCUTS)
  const engineLabel = $derived(
    SEARCH_ENGINES.find((candidate) => candidate.id === engine)?.label ?? 'DuckDuckGo'
  )
  const engineItems = $derived<ToolbarMenuItem[]>(
    SEARCH_ENGINES.map((candidate) => ({
      kind: 'radio' as const,
      id: candidate.id,
      label: candidate.label,
      checked: candidate.id === engine,
      onselect: () => onengine(candidate.id),
    }))
  )

  function startEdit(shortcut: Shortcut | null) {
    editing = shortcut?.id ?? 'new'
    draftTitle = shortcut?.title ?? ''
    draftUrl = shortcut?.url ?? ''
    invalid = false
  }

  function cancel() {
    editing = null
    invalid = false
  }

  function save(event: SubmitEvent) {
    event.preventDefault()
    const draft = { title: draftTitle, url: draftUrl }
    const next =
      editing === 'new'
        ? addShortcut(shortcuts, draft)
        : editing
          ? updateShortcut(shortcuts, editing, draft)
          : null
    if (!next) {
      invalid = true
      return
    }
    editing = null
    onchange(next)
  }
</script>

{#snippet editor()}
  <form class="start-page__editor" onsubmit={save}>
    <Input size="sm" label={$currentLocale && t('navegador.start.name')} bind:value={draftTitle} />
    <Input
      size="sm"
      label={$currentLocale && t('navegador.start.url')}
      placeholder="hlab.com.ar"
      bind:value={draftUrl}
      oninput={() => (invalid = false)}
    />
    {#if invalid}
      <p class="start-page__problem" role="alert">
        {$currentLocale && t('navegador.start.invalid')}
      </p>
    {/if}
    <div class="start-page__editor-actions">
      <Button size="sm" variant="ghost" type="button" onclick={cancel}>
        {$currentLocale && t('navegador.start.cancel')}
      </Button>
      <Button size="sm" variant="primary" type="submit">
        {$currentLocale && t('navegador.start.save')}
      </Button>
    </div>
  </form>
{/snippet}

<section class="start-page" aria-label={$currentLocale && t('navegador.start.aria')}>
  <ul class="start-page__grid">
    {#each shortcuts as shortcut (shortcut.id)}
      <li class="start-page__tile">
        {#if editing === shortcut.id}
          {@render editor()}
        {:else}
          {const picture = $derived(pictureOf(shortcut))}
          <button type="button" class="start-page__open" onclick={() => onopen(shortcut.url)}>
            <span class="start-page__shot" aria-hidden="true">
              {#if picture}
                <img class="start-page__picture" src={picture} alt="" draggable="false" />
              {:else}
                <span class="start-page__placeholder">
                  <ActionIcon name="browser" size={24} />
                </span>
              {/if}
            </span>
            <span class="start-page__caption">
              <span class="start-page__title">{shortcut.title}</span>
              <span class="start-page__host">{shortcutHost(shortcut.url)}</span>
            </span>
          </button>
          <div class="start-page__tools">
            <IconButton
              size="sm"
              variant="ghost"
              label={$currentLocale && t('navegador.start.edit', { title: shortcut.title })}
              title={$currentLocale && t('navegador.start.edit', { title: shortcut.title })}
              onclick={() => startEdit(shortcut)}
            >
              <ActionIcon name="edit" size={14} />
            </IconButton>
            <IconButton
              size="sm"
              variant="ghost"
              label={$currentLocale && t('navegador.start.remove', { title: shortcut.title })}
              title={$currentLocale && t('navegador.start.remove', { title: shortcut.title })}
              onclick={() => onchange(removeShortcut(shortcuts, shortcut.id))}
            >
              <ActionIcon name="close" size={14} />
            </IconButton>
          </div>
        {/if}
      </li>
    {/each}
    <li class="start-page__tile start-page__tile--add">
      {#if editing === 'new'}
        {@render editor()}
      {:else}
        <button
          type="button"
          class="start-page__open start-page__open--add"
          disabled={!canAdd}
          {@attach fromAction(
            tooltip,
            () =>
              $currentLocale &&
              (canAdd
                ? t('navegador.start.add')
                : t('navegador.start.full', { max: MAX_SHORTCUTS }))
          )}
          onclick={() => startEdit(null)}
        >
          <ActionIcon name="add" size={24} />
          <span class="start-page__title">{$currentLocale && t('navegador.start.add')}</span>
        </button>
      {/if}
    </li>
  </ul>

  <div class="start-page__engine">
    <span id="navegador-engine-label">{$currentLocale && t('navegador.search.engine')}</span>
    <ToolbarMenu label={$currentLocale && t('navegador.search.engine')} items={engineItems}>
      {#snippet trigger(props, { open })}
        <SelectTrigger
          {...props}
          id="navegador-engine-trigger"
          variant="quiet"
          size="sm"
          {open}
          label={engineLabel}
          aria-labelledby="navegador-engine-label navegador-engine-trigger"
        />
      {/snippet}
    </ToolbarMenu>
  </div>
</section>

<style>
  .start-page {
    display: flex;
    flex-direction: column;
    gap: var(--space-5);
    height: 100%;
    padding: var(--space-6);
    overflow: auto;
  }

  .start-page__grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(200px, 1fr));
    gap: var(--space-4);
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .start-page__tile {
    position: relative;
    min-height: 132px;
    border: 1px solid var(--color-hairline);
    border-radius: var(--radius-surface);
    background: var(--color-surface);
  }

  .start-page__tile--add {
    border-style: dashed;
    background: transparent;
  }

  .start-page__open {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: var(--space-2);
    width: 100%;
    height: 100%;
    min-height: 132px;
    padding: var(--space-4);
    border: 0;
    border-radius: inherit;
    background: transparent;
    color: var(--color-text-primary);
    cursor: pointer;
  }

  .start-page__open:hover:not(:disabled),
  .start-page__open:focus-visible {
    background: var(--color-surface-raised);
    outline: none;
  }

  .start-page__open:focus-visible {
    box-shadow: var(--focus-ring);
  }

  .start-page__open:disabled {
    cursor: not-allowed;
    opacity: 0.5;
  }

  .start-page__open--add {
    color: var(--color-text-muted);
  }

  /* A site tile: the page's picture on top, its name below (S4). */
  .start-page__tile:not(.start-page__tile--add) .start-page__open {
    align-items: stretch;
    justify-content: flex-start;
    gap: 0;
    padding: 0;
    overflow: hidden;
  }

  .start-page__shot {
    display: block;
    aspect-ratio: 16 / 10;
    border-bottom: 1px solid var(--color-hairline);
    background: var(--color-surface-sunken);
  }

  .start-page__picture {
    display: block;
    width: 100%;
    height: 100%;
    object-fit: cover;
    object-position: top;
  }

  .start-page__placeholder {
    display: flex;
    align-items: center;
    justify-content: center;
    height: 100%;
    color: var(--color-text-muted);
  }

  .start-page__caption {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: var(--space-1);
    padding: var(--space-3);
  }

  .start-page__title {
    font-weight: 600;
    text-align: center;
  }

  .start-page__host {
    color: var(--color-text-muted);
    font-size: var(--font-size-xs);
  }

  .start-page__tools {
    position: absolute;
    top: var(--space-1);
    right: var(--space-1);
    display: flex;
    gap: 2px;
    opacity: 0;
    transition: opacity var(--transition-base);
  }

  .start-page__tile:hover .start-page__tools,
  .start-page__tile:focus-within .start-page__tools {
    opacity: 1;
  }

  .start-page__editor {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
    padding: var(--space-3);
  }

  .start-page__editor-actions {
    display: flex;
    justify-content: flex-end;
    gap: var(--space-2);
  }

  .start-page__problem {
    margin: 0;
    color: var(--color-danger);
    font-size: var(--font-size-xs);
  }

  .start-page__engine {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    color: var(--color-text-muted);
    font-size: var(--font-size-sm);
  }
</style>
