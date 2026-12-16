<script lang="ts">
  /**
   * A post or news note with its readers' comments, read as text: the post on
   * top, every comment below it with who wrote it, when, and whom it answers.
   * Each page of the item is one of these (page 1 the post); choosing a
   * comment selects its page, so the right panel (text, analysis, notes)
   * follows it.
   */
  import { tick } from 'svelte'
  import { Button } from '@entropia/ui'
  import type { StoredSocialThread } from '$lib/social-import'
  import type { I18nKey, I18nParams } from '$lib/i18n'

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
  let listEl: HTMLElement | undefined = $state()

  const commentCount = $derived(Math.max(pageCount - 1, 0))
  const commentAt = (index: number) =>
    thread?.comments.find((comment) => comment.page === index + 1) ?? null

  // Whatever selects a comment far down (search, page jump) must find it drawn.
  $effect(() => {
    const index = selectedIndex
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
</script>

<div class="social-thread" bind:this={listEl} data-testid="social-thread">
  <button
    type="button"
    class="social-thread__post"
    class:is-selected={selectedIndex === 0}
    data-page="0"
    onclick={() => onSelect(0)}
  >
    <span class="social-thread__meta">
      {details([
        platformName(thread?.platform),
        thread?.author,
        thread?.published,
        thread?.reactions !== null && thread?.reactions !== undefined
          ? translate('collection.social.reactions', { count: thread.reactions })
          : null,
      ])}
    </span>
    <span class="social-thread__text social-thread__text--post">{textOf(0)}</span>
    {#if thread?.linkedUrl || thread?.url}
      <span class="social-thread__link">{thread.linkedUrl ?? thread.url}</span>
    {/if}
  </button>

  <h3 class="social-thread__heading">
    {translate('collection.social.commentsHeading', { count: commentCount })}
  </h3>

  <ol class="social-thread__comments">
    {#each { length: Math.min(commentCount, shown) } as _, offset (offset)}
      {@const index = offset + 1}
      {@const comment = commentAt(index)}
      <li class:social-thread__reply={!!comment?.replyTo}>
        <button
          type="button"
          class="social-thread__comment"
          class:is-selected={selectedIndex === index}
          data-page={index}
          onclick={() => onSelect(index)}
        >
          <span class="social-thread__meta">
            <b>{comment?.author ?? translate('collection.social.anonymous')}</b>
            {details([
              '',
              comment?.published,
              comment?.reactions
                ? translate('collection.social.reactions', { count: comment.reactions })
                : null,
            ])}
          </span>
          {#if comment?.replyTo}
            <span class="social-thread__reply-to">
              <span aria-hidden="true">↳</span>
              {translate('collection.social.replyTo', { name: comment.replyTo })}
            </span>
          {/if}
          <span class="social-thread__text">{textOf(index)}</span>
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

<style>
  .social-thread {
    height: 100%;
    overflow-y: auto;
    padding: var(--space-4);
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
  }

  .social-thread__post,
  .social-thread__comment {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
    width: 100%;
    text-align: left;
    font: inherit;
    color: inherit;
    background: var(--color-surface, transparent);
    border: 1px solid var(--color-border);
    border-radius: var(--radius-md);
    padding: var(--space-3);
    cursor: pointer;
  }

  .social-thread__post {
    padding: var(--space-4);
  }

  .is-selected {
    border-color: var(--color-accent);
    box-shadow: 0 0 0 1px var(--color-accent);
  }

  .social-thread__meta,
  .social-thread__reply-to,
  .social-thread__link {
    font-size: var(--font-size-xs);
    color: var(--color-text-muted);
  }

  .social-thread__reply-to {
    display: inline-flex;
    align-items: center;
    gap: var(--space-1);
  }

  .social-thread__link {
    overflow-wrap: anywhere;
  }

  .social-thread__text {
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    line-height: 1.5;
  }

  .social-thread__text--post {
    font-size: var(--font-size-md);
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
