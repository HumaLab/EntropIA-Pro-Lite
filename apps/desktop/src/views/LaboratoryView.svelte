<script lang="ts">
  /**
   * Laboratorio: the tools that work over the whole archive, one per tab.
   *
   * The route holds the tab (`{ name: 'laboratory', tab }`), so a deep link,
   * Back and a click all go through the same place. A click replaces the
   * entry: changing tab is not a stop for Back.
   */
  import { untrack } from 'svelte'
  import { TabButton, TabList } from '@entropia/ui'
  import { t } from '$lib/i18n'
  import { DEFAULT_LABORATORY_TAB, type LaboratoryTab } from '$lib/navigation'
  import { getNavigation } from '$lib/pane-context'
  import EntityAliasesTab from '../components/settings/EntityAliasesTab.svelte'
  import BatchProcessingTab from './BatchProcessingTab.svelte'

  let { tab = DEFAULT_LABORATORY_TAB }: { tab?: LaboratoryTab } = $props()

  const navigation = getNavigation()

  function openTab(next: LaboratoryTab) {
    if (next !== tab) navigation.replace({ name: 'laboratory', tab: next })
  }

  let viewEl = $state<HTMLDivElement>()
  let shownTab = untrack(() => tab)
  // Every tab scrolls in the same container: a new tab starts from its top.
  $effect(() => {
    if (tab === shownTab) return
    shownTab = tab
    const container = viewEl?.closest<HTMLElement>('.work-pane__body')
    if (container) container.scrollTop = 0
  })
</script>

<div class="laboratory-view page-shell" bind:this={viewEl}>
  <section class="page-header laboratory-view__header">
    <div class="page-header__content">
      <h1>{t('laboratory.title')}</h1>
      <p>{t('laboratory.subtitle')}</p>
    </div>

    <TabList aria-label={t('laboratory.tabsAria')}>
      <TabButton active={tab === 'batch'} onclick={() => openTab('batch')}>
        {t('settings.batchTab')}
      </TabButton>
      <TabButton active={tab === 'aliases'} onclick={() => openTab('aliases')}>
        {t('settings.aliasesTab')}
      </TabButton>
    </TabList>
  </section>

  {#if tab === 'aliases'}
    <EntityAliasesTab />
  {:else}
    <BatchProcessingTab />
  {/if}
</div>

<style>
  .laboratory-view {
    min-height: 100%;
  }

  /* The tabs go under the title at every width, as in Configuración. */
  .laboratory-view__header {
    flex-flow: column nowrap;
    align-items: stretch;
  }
</style>
