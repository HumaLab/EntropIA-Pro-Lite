<script lang="ts">
  /**
   * The whole "Importar" flow: the "Importar fuentes" dialog plus the two
   * dialogs it hands off to (Internet Archive, EntropIA App package). Home and
   * Collections both open it; whichever view renders it owns `onClose`.
   */
  import { getStore } from '$lib/db'
  import { t } from '$lib/i18n'
  import { getNavigation } from '$lib/pane-context'
  import ImportSourcesDialog from './ImportSourcesDialog.svelte'
  import InternetArchiveDialog from './InternetArchiveDialog.svelte'
  import AppPackageImportDialog from './AppPackageImportDialog.svelte'

  let { onClose }: { onClose: () => void } = $props()

  const navigation = getNavigation()

  let step = $state<'sources' | 'internet-archive' | 'app-package'>('sources')

  /**
   * ImportSourcesDialog closes itself before it asks for a hand-off, both in
   * the same tick. Wait one microtask: if a hand-off moved the step, the flow
   * stays open on the next dialog; otherwise the user really closed it.
   */
  function closeSources() {
    queueMicrotask(() => {
      if (step === 'sources') onClose()
    })
  }

  /**
   * Same landing as a local import from ImportSourcesDialog: the dialog only
   * hands back the collection id, so the name is read from the store.
   */
  async function handleImported(collectionId: string) {
    onClose()
    let collectionName = t('collection.documentsFallback')
    try {
      const found = await getStore().collections.findById(collectionId)
      if (found) collectionName = found.name
    } catch {
      // The store read is best effort: the fallback name still navigates.
    }
    navigation.navigate({ name: 'collection', id: collectionId, collectionName })
  }
</script>

{#if step === 'sources'}
  <ImportSourcesDialog
    onClose={closeSources}
    onOpenInternetArchive={() => (step = 'internet-archive')}
    onOpenAppPackage={() => (step = 'app-package')}
  />
{:else if step === 'internet-archive'}
  <InternetArchiveDialog {onClose} onImported={handleImported} />
{:else}
  <AppPackageImportDialog {onClose} onImported={handleImported} />
{/if}
