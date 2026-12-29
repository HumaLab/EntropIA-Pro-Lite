<script lang="ts" module>
  /** What the paper plane opens: one thing at a time, under the writing bar. */
  export type ShareMode = 'site' | 'share'
</script>

<script lang="ts">
  import { ActionIcon, IconButton, ToolbarMenu, type ToolbarMenuItem } from '@entropia/ui'
  import { t } from '$lib/i18n'

  interface Props {
    /** The panel that is open, if any. */
    mode: ShareMode | null
    onselect: (mode: ShareMode) => void
  }

  let { mode, onselect }: Props = $props()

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
