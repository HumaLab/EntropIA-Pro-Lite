<script lang="ts">
  import { invoke } from '@tauri-apps/api/core'
  import { onMount } from 'svelte'
  import { Button, Card, ConfirmDialog } from '@entropia/ui'
  import { t } from '$lib/i18n'

  let status = $state<'loading' | 'ready' | 'pending' | 'failed'>('loading')
  let dialog = $state<'closed' | 'open' | 'saving' | 'failed'>('closed')

  onMount(async () => {
    try {
      status = (await invoke<boolean>('navegador_clear_pending')) ? 'pending' : 'ready'
    } catch {
      status = 'failed'
    }
  })

  async function scheduleClear() {
    dialog = 'saving'
    try {
      await invoke('navegador_schedule_clear')
      status = 'pending'
      dialog = 'closed'
    } catch {
      dialog = 'failed'
    }
  }
</script>

<Card>
  <section>
    <h2>{t('nav.navegador')}</h2>
    <p>{t('settings.browser.description')}</p>
    <Button
      variant="secondary"
      size="sm"
      aria-busy={status === 'loading'}
      disabled={status !== 'ready'}
      onclick={() => (dialog = 'open')}
    >
      {t('settings.browser.clear')}
    </Button>
    {#if status === 'pending'}
      <p role="status">{t('settings.browser.pending')}</p>
    {:else if status === 'failed'}
      <p role="alert" class="surface-message surface-message--error">
        {t('settings.browser.loadFailed')}
      </p>
    {/if}
  </section>
</Card>

{#if dialog !== 'closed'}
  <ConfirmDialog
    variant="destructive"
    title={t('settings.browser.clear')}
    message={t('settings.browser.description')}
    cancelLabel={t('collections.cancel')}
    confirmLabel={t('settings.browser.confirm')}
    confirming={dialog === 'saving'}
    cancelDisabled={dialog === 'saving'}
    error={dialog === 'failed' ? t('settings.browser.scheduleFailed') : null}
    oncancel={() => {
      if (dialog !== 'saving') dialog = 'closed'
    }}
    onconfirm={scheduleClear}
  />
{/if}

<style>
  section {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: var(--space-3);
  }

  h2 {
    margin: 0;
    color: var(--color-text-primary);
    font-size: var(--font-size-md);
    font-weight: var(--font-weight-medium);
  }

  p {
    margin: 0;
    color: var(--color-text-secondary);
    font-size: var(--font-size-sm);
    line-height: var(--line-height-base);
  }
</style>
