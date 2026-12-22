<script lang="ts" module>
  /** What the paper plane opens: one thing at a time, under the writing bar. */
  export type ShareMode = 'site' | 'share' | 'blog'
</script>

<script lang="ts">
  import { ActionIcon, IconButton, ToolbarMenu, type ToolbarMenuItem } from '@entropia/ui'
  import { onMount } from 'svelte'
  import { t } from '$lib/i18n'
  import { SETTINGS_KEYS, settingsGet } from '$lib/settings'

  interface Props {
    /** The panel that is open, if any. */
    mode: ShareMode | null
    onselect: (mode: ShareMode) => void
  }

  let { mode, onselect }: Props = $props()

  /** The hlab.com.ar blog is the HLab team's: only where its key was saved. */
  let blogEnabled = $state(false)

  onMount(async () => {
    try {
      blogEnabled = Boolean(await settingsGet(SETTINGS_KEYS.HLAB_PUBLISH_KEY))
    } catch {
      blogEnabled = false
    }
  })

  const items = $derived<ToolbarMenuItem[]>([
    {
      id: 'site',
      label: t('writing.siteTitle'),
      icon: 'browser',
      onselect: () => onselect('site'),
    },
    {
      id: 'share',
      label: t('writing.shareTitle'),
      icon: 'message-circle-plus',
      onselect: () => onselect('share'),
    },
    ...(blogEnabled
      ? [
          {
            id: 'blog',
            label: t('writing.publishTitle'),
            icon: 'send' as const,
            onselect: () => onselect('blog'),
          },
        ]
      : []),
  ])
</script>

<ToolbarMenu label={t('writing.shareToggle')} align="end" {items}>
  {#snippet trigger(props, { open })}
    <IconButton
      size="sm"
      variant="ghost"
      label={t('writing.shareToggle')}
      title={t('writing.shareToggle')}
      active={open || mode !== null}
      {...props}
    >
      <ActionIcon name="send" size={14} />
    </IconButton>
  {/snippet}
</ToolbarMenu>
