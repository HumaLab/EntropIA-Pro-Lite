<script lang="ts">
  import { fromAction } from 'svelte/attachments'
  /**
   * A post or news note with its readers' comments, read as text: the post on
   * top, every comment below it with who wrote it, when, and whom it answers.
   * Each page of the item is one of these (page 1 the post); choosing a
   * comment selects its page, so the right panel (text, analysis, notes)
   * follows it, and opens it on its own, with the post and the comment it
   * answers above it and arrows to walk the thread one comment at a time.
   */
  import { tick } from 'svelte'
  import { ActionIcon, Button, IconButton, tooltip } from '@entropia/ui'
  import type { StoredSocialComment, StoredSocialThread } from '$lib/social-import'
  import type { I18nKey, I18nParams } from '$lib/i18n'
  import { openExternalUrlFromClick } from '$lib/external-links'

  let {
    thread,
    pageCount,
    textOf,
    selectedIndex,
    onSelect,
    translate,
  }: {
    thread: StoredSocialThread | null
    pageCount: number
    /** The current text of a page, by its index (0 = the post). */
    textOf: (index: number) => string
    selectedIndex: number
    onSelect: (index: number) => void
    translate: (key: I18nKey, params?: I18nParams) => string
  } = $props()

  /** Comments are drawn in steps: a thread can hold thousands. */
  const STEP = 200
  let shown = $state(STEP)
  let detail = $state(false)
  let listEl: HTMLElement | undefined = $state()

  const commentCount = $derived(Math.max(pageCount - 1, 0))
  const commentAt = (index: number) =>
    thread?.comments.find((comment) => comment.page === index + 1) ?? null

  /** The comment a reply answers: the closest one above it by that author. */
  function parentOf(index: number): number | null {
    const name = commentAt(index)?.replyTo
    if (!name) return null
    for (let at = index - 1; at >= 1; at--) {
      if (commentAt(at)?.author === name) return at
    }
    return null
  }

  function open(index: number) {
    onSelect(index)
    detail = true
  }

  // Whatever selects a comment far down (search, page jump) must find it drawn.
  $effect(() => {
    const index = selectedIndex
    if (detail) return
    if (index >= shown + 1) shown = Math.ceil(index / STEP) * STEP
    void tick().then(() => {
      listEl
        ?.querySelector(`[data-page="${index}"]`)
        ?.scrollIntoView({ block: 'nearest', behavior: 'smooth' })
    })
  })

  const PLATFORMS = ['facebook', 'instagram', 'x', 'web']
  function platformName(platform: string | undefined): string | null {
    if (!platform) return null
    return PLATFORMS.includes(platform)
      ? translate(`collection.social.platform.${platform}` as I18nKey)
      : platform
  }

  function details(parts: Array<string | number | null | undefined>): string {
    return parts.filter((part) => part !== null && part !== undefined && part !== '').join(' · ')
  }

  function postMeta(): string {
    return details([
      platformName(thread?.platform),
      thread?.author,
      thread?.published,
      thread?.reactions !== null && thread?.reactions !== undefined
        ? translate('collection.social.reactions', { count: thread.reactions })
        : null,
    ])
  }

  function commentMeta(comment: StoredSocialComment | null): string {
    return details([
      comment?.published,
      comment?.reactions
        ? translate('collection.social.reactions', { count: comment.reactions })
        : null,
    ])
  }
</script>

{#snippet links(url: string | null | undefined, urlLabel: I18nKey, linkedUrl?: string | null)}
  {#if url || linkedUrl}
    <span class="social-thread__links">
      {#if url}
        <a href={url} onclick={(event) => void openExternalUrlFromClick(event, url)}>
          <ActionIcon name="external-link" size={12} />
          {translate(urlLabel)}
        </a>
      {/if}
      {#if linkedUrl}
        <a href={linkedUrl} onclick={(event) => void openExternalUrlFromClick(event, linkedUrl)}>
          <ActionIcon name="external-link" size={12} />
          {translate('collection.social.openNote')}
        </a>
      {/if}
    </span>
  {/if}
{/snippet}

{#snippet commentBody(index: number, comment: StoredSocialComment | null)}
  <span class="social-thread__meta">
    <b>{comment?.author ?? translate('collection.social.anonymous')}</b>
    {details(['', commentMeta(comment)])}
  </span>
  {#if comment?.replyTo}
    <span class="social-thread__reply-to">
      <span aria-hidden="true">↳</span>
      {translate('collection.social.replyTo', { name: comment.replyTo })}
    </span>
  {/if}
  <span class="social-thread__text">{textOf(index)}</span>
{/snippet}

{#if detail}
  {const comment = $derived(selectedIndex > 0 ? commentAt(selectedIndex) : null)}
  {const parent = $derived(selectedIndex > 0 ? parentOf(selectedIndex) : null)}
  <div class="social-thread" data-testid="social-detail">
    <div class="social-thread__bar">
      <Button variant="secondary" size="sm" onclick={() => (detail = false)}>
        <ActionIcon name="list" size={14} />
        {translate('collection.social.backToThread')}
      </Button>
      <span class="social-thread__position">
        {selectedIndex === 0
          ? translate('collection.social.postLabel')
          : translate('collection.social.position', {
              index: selectedIndex,
              total: commentCount,
            })}
      </span>
      <IconButton
        size="sm"
        variant="secondary"
        disabled={selectedIndex <= 0}
        onclick={() => onSelect(selectedIndex - 1)}
        label={translate('collection.social.previous')}
      >
        <ActionIcon name="chevron-left" size={14} />
      </IconButton>
      <IconButton
        size="sm"
        variant="secondary"
        disabled={selectedIndex >= commentCount}
        onclick={() => onSelect(selectedIndex + 1)}
        label={translate('collection.social.next')}
      >
        <ActionIcon name="chevron-right" size={14} />
      </IconButton>
    </div>

    {#if selectedIndex === 0}
      <article class="social-thread__card social-thread__card--focus">
        <span class="social-thread__meta">{postMeta()}</span>
        <span class="social-thread__text social-thread__text--focus">{textOf(0)}</span>
        {@render links(thread?.url, 'collection.social.openPost', thread?.linkedUrl)}
      </article>
    {:else}
      <button
        type="button"
        class="social-thread__card social-thread__context"
        onclick={() => onSelect(0)}
      >
        <span class="social-thread__label">{translate('collection.social.inPost')}</span>
        <span class="social-thread__meta">{postMeta()}</span>
        <span class="social-thread__text social-thread__text--clamp">{textOf(0)}</span>
      </button>
      {#if parent !== null}
        <button
          type="button"
          class="social-thread__card social-thread__context"
          onclick={() => onSelect(parent)}
        >
          <span class="social-thread__label">{translate('collection.social.answers')}</span>
          {@render commentBody(parent, commentAt(parent))}
        </button>
      {/if}
      <article class="social-thread__card social-thread__card--focus">
        {@render commentBody(selectedIndex, comment)}
        {@render links(comment?.url, 'collection.social.openComment')}
      </article>
    {/if}
  </div>
{:else}
  <div class="social-thread" bind:this={listEl} data-testid="social-thread">
    <div
      class={['social-thread__card social-thread__post', { 'is-selected': selectedIndex === 0 }]}
      data-page="0"
    >
      <button type="button" class="social-thread__open" onclick={() => open(0)}>
        <span class="social-thread__meta">{postMeta()}</span>
        <span class="social-thread__text social-thread__text--post">{textOf(0)}</span>
      </button>
      {@render links(thread?.url, 'collection.social.openPost', thread?.linkedUrl)}
    </div>

    <h3 class="social-thread__heading">
      {translate('collection.social.commentsHeading', { count: commentCount })}
    </h3>

    <ol class="social-thread__comments">
      {#each { length: Math.min(commentCount, shown) } as _, offset (offset)}
        {const index = $derived(offset + 1)}
        {const comment = $derived(commentAt(index))}
        <li class={{ 'social-thread__reply': !!comment?.replyTo }}>
          <button
            type="button"
            class={[
              'social-thread__card social-thread__comment',
              { 'is-selected': selectedIndex === index },
            ]}
            data-page={index}
            {@attach fromAction(tooltip, () => translate('collection.social.openDetail'))}
            onclick={() => open(index)}
          >
            {@render commentBody(index, comment)}
          </button>
        </li>
      {/each}
    </ol>

    {#if commentCount > shown}
      <div class="social-thread__more">
        <Button variant="secondary" size="sm" onclick={() => (shown += STEP)}>
          {translate('collection.social.showMore', { shown, total: commentCount })}
        </Button>
      </div>
    {/if}
  </div>
{/if}

<style>
  .social-thread {
    height: 100%;
    overflow-y: auto;
    padding: var(--space-4);
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
  }

  .social-thread__card {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
    width: 100%;
    text-align: left;
    font: inherit;
    color: inherit;
    background: var(--color-surface);
    border: 1px solid var(--color-border);
    border-radius: var(--radius-md);
    padding: var(--space-3);
  }

  button.social-thread__card,
  .social-thread__open {
    cursor: pointer;
  }

  .social-thread__open {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
    padding: 0;
    text-align: left;
    font: inherit;
    color: inherit;
    background: none;
    border: none;
  }

  .social-thread__post,
  .social-thread__card--focus {
    padding: var(--space-4);
  }

  .social-thread__card--focus {
    border-color: var(--color-accent);
  }

  .social-thread__context {
    opacity: 0.85;
  }

  .is-selected {
    border-color: var(--color-accent);
    box-shadow: 0 0 0 1px var(--color-accent);
  }

  .social-thread__bar {
    display: flex;
    align-items: center;
    gap: var(--space-2);
  }

  .social-thread__position {
    flex: 1;
    text-align: center;
    font-size: var(--font-size-sm);
    color: var(--color-text-secondary);
  }

  .social-thread__label {
    font-size: var(--font-size-xs);
    text-transform: uppercase;
    letter-spacing: var(--letter-spacing-caps);
    color: var(--color-text-muted);
  }

  .social-thread__meta,
  .social-thread__reply-to {
    font-size: var(--font-size-xs);
    color: var(--color-text-muted);
  }

  .social-thread__reply-to {
    display: inline-flex;
    align-items: center;
    gap: var(--space-1);
  }

  .social-thread__links {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-3);
    margin-top: var(--space-1);
    font-size: var(--font-size-xs);
  }

  .social-thread__links a {
    display: inline-flex;
    align-items: center;
    gap: var(--space-1);
    color: var(--color-accent);
  }

  .social-thread__text {
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    line-height: var(--line-height-reading);
  }

  .social-thread__text--post {
    font-size: var(--font-size-md);
  }

  .social-thread__text--focus {
    font-size: var(--font-size-lg);
  }

  .social-thread__text--clamp {
    display: -webkit-box;
    -webkit-line-clamp: 3;
    line-clamp: 3;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }

  .social-thread__heading {
    margin: var(--space-2) 0 0;
    font-size: var(--font-size-sm);
    color: var(--color-text-muted);
  }

  .social-thread__comments {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
  }

  .social-thread__reply {
    margin-left: var(--space-6);
  }

  .social-thread__more {
    display: flex;
    justify-content: center;
  }
</style>
