<script module lang="ts">
  import { t } from '$lib/i18n'

  const PAGE_SIZE = 10

  /** Bulk actions still cover the full group, not just the mounted controls. */
  export function actionScope(total: number, count = total): string {
    if (total <= PAGE_SIZE) return ''
    return ` (${t(`entityAliases.suggestions.variants.${count === 1 ? 'one' : 'other'}`, { count })})`
  }
</script>

<script lang="ts" generics="T extends { name: string }">
  import { tick, type Snippet } from 'svelte'
  import { Button } from '@entropia/ui'

  let {
    members,
    labelledBy,
    label,
    children,
  }: {
    members: T[]
    labelledBy?: string
    label: string
    children: Snippet<[T]>
  } = $props()

  let limit = $state(PAGE_SIZE)
  let list: HTMLUListElement

  async function reveal(): Promise<void> {
    const firstNew = limit
    limit += PAGE_SIZE
    await tick()
    list.children[firstNew]?.querySelector<HTMLButtonElement>('button:not(:disabled)')?.focus()
  }
</script>

<ul bind:this={list} aria-labelledby={labelledBy}>
  {#each members.slice(0, limit) as member (member.name)}
    {@render children(member)}
  {/each}
</ul>
{#if members.length > limit}
  <Button
    variant="ghost"
    size="sm"
    aria-label={`${t('entityGroupMerge.more')}: ${label} (${limit}/${members.length})`}
    onclick={reveal}
  >
    {t('entityGroupMerge.more')} ({limit}/{members.length})
  </Button>
{/if}

<style>
  ul {
    margin: 0;
    padding: 0;
    list-style: none;
    overflow-wrap: anywhere;
  }
</style>
