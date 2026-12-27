<script lang="ts">
  /** Which type of entity the disambiguation shows; the parent draws its view. */
  import { TabButton, TabList } from '@entropia/ui'
  import { ENTITY_VIEW_KINDS, type EntityViewKind } from '$lib/entity-typed-ui'
  import { t } from '$lib/i18n'

  type Props = {
    kind: EntityViewKind
    onchange: (kind: EntityViewKind) => void
    disabled?: boolean
  }

  let { kind, onchange, disabled = false }: Props = $props()
</script>

<TabList aria-label={t('entityTyped.kindLabel')}>
  {#each ENTITY_VIEW_KINDS as option (option)}
    <TabButton
      active={option === kind}
      {disabled}
      onclick={() => {
        if (option !== kind) onchange(option)
      }}
    >
      {t(`entityTyped.kind.${option}`)}
    </TabButton>
  {/each}
</TabList>
