<script lang="ts">
  import { onDestroy } from 'svelte'
  import { ActionIcon, Button, createDictation } from '@entropia/ui'
  import { LOCAL_ML } from '$lib/capabilities'
  import { t } from '$lib/i18n'
  import { transcribeDictation } from '$lib/transcription'
  import { writingEditorLabels } from '$lib/writing-editor-labels'

  let { value, onchange, maxlength }: {
    value: string
    onchange: (value: string) => void
    maxlength?: number
  } = $props()

  const privacyId = $props.id()
  const labels = $derived(writingEditorLabels())
  const privacy = $derived(
    LOCAL_ML ? t('settings.sttPrivacyNotice') : t('settings.sttMode.assemblyai.summary')
  )
  const dictation = createDictation({
    insertion: 'plain-text',
    get labels() {
      return labels
    },
    logPrefix: '[DraftDictation]',
    maxSeconds: 300,
    onlog: undefined,
    ondictate: transcribeDictation,
    ontext(text) {
      const space = value && !/\s$/.test(value) && !/^[,.;:!?)]/.test(text) ? ' ' : ''
      const addition = (space + text).slice(0, maxlength == null ? undefined : Math.max(0, maxlength - value.length))
      onchange(value + addition)
    },
  })
  const recording = $derived(dictation.state === 'recording')
  const processing = $derived(dictation.state === 'transcribing')
  onDestroy(dictation.destroy)
</script>

{#if recording}
  <span class="feedback">{dictation.timerLabel}</span>
  {#if dictation.message}
    <span class="feedback" role="status">{dictation.message}</span>
  {/if}
{:else if dictation.state === 'error'}
  <span class="feedback surface-message--error" role="alert">{dictation.message}</span>
{:else if processing}
  <span class="feedback" role="status">{dictation.message}</span>
{/if}
<span hidden id={privacyId}>{privacy}</span>
<Button
  type="button"
  iconOnly
  variant={recording ? 'danger' : 'ghost'}
  aria-label={dictation.buttonLabel}
  aria-describedby={privacyId}
  title={recording || processing ? dictation.buttonLabel : `${dictation.buttonLabel}. ${privacy}`}
  loading={processing}
  disabled={!recording && maxlength != null && value.length >= maxlength}
  onclick={() => void dictation.toggle()}
>
  <ActionIcon name="mic" size={20} />
</Button>

<style>
  .feedback {
    min-width: 0;
    overflow-wrap: anywhere;
    font-size: var(--font-size-sm);
    font-variant-numeric: tabular-nums;
  }
</style>
