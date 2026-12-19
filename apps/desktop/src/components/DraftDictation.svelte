<script lang="ts">
  import { onDestroy, tick } from 'svelte'
  import { ActionIcon, Button, createDictation } from '@entropia/ui'
  import { LOCAL_ML } from '$lib/capabilities'
  import { t } from '$lib/i18n'
  import { transcribeDictation } from '$lib/transcription'
  import { writingEditorLabels } from '$lib/writing-editor-labels'

  let {
    value,
    onchange,
    maxlength,
    preview = $bindable(''),
    field,
  }: {
    value: string
    onchange: (value: string) => void
    maxlength?: number
    preview: string
    field: HTMLTextAreaElement | undefined
  } = $props()

  const privacyId = $props.id()
  const labels = $derived(writingEditorLabels())
  const privacy = $derived(
    LOCAL_ML ? t('settings.sttPrivacyNotice') : t('settings.sttMode.assemblyai.summary')
  )
  function suffix(text: string) {
    const space = value && !/\s$/.test(value) && !/^[,.;:!?)]/.test(text) ? ' ' : ''
    return (space + text).slice(
      0,
      maxlength == null ? undefined : Math.max(0, maxlength - value.length)
    )
  }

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
      onchange(value + suffix(text))
    },
  })
  const recording = $derived(dictation.state === 'recording')
  const processing = $derived(dictation.state === 'transcribing')
  // Paint the provisional text over the field without touching its native undo stack.
  $effect(() => {
    const partial = recording ? dictation.message : null
    preview = partial ? suffix(partial) : ''
  })
  $effect(() => {
    const input = field
    const parent = input?.parentElement
    if (!input || !parent || !preview) return
    const layer = document.createElement('div')
    const style = getComputedStyle(input)
    layer.setAttribute('role', 'status')
    const prefix = document.createElement('span')
    prefix.textContent = value
    prefix.setAttribute('aria-hidden', 'true')
    layer.append(prefix, preview)
    Object.assign(layer.style, {
      gridArea: '1 / 1',
      zIndex: '1',
      pointerEvents: 'none',
      whiteSpace: 'pre-wrap',
      overflowWrap: 'anywhere',
      overflow: 'hidden',
      maxHeight: '6lh',
      fontFamily: style.fontFamily,
      fontSize: style.fontSize,
      fontWeight: style.fontWeight,
      lineHeight: style.lineHeight,
      color: style.color,
      minWidth: '0',
      padding: style.padding,
      border: `${style.borderTopWidth} solid transparent`,
    })
    parent.style.display = 'grid'
    input.style.gridArea = '1 / 1'
    // Keep autosize measurements independent of the previous preview height.
    input.style.alignSelf = 'start'
    parent.append(layer)
    // While editing, let the native control paint the draft, selection and caret.
    // Only the provisional suffix is painted by the aligned layer.
    const align = () => {
      const editing = document.activeElement === input
      prefix.style.visibility = editing ? 'hidden' : 'visible'
      if (editing) input.style.removeProperty('-webkit-text-fill-color')
      else input.style.setProperty('-webkit-text-fill-color', 'transparent')
      layer.scrollTop = editing ? input.scrollTop : layer.scrollHeight
    }
    const events = ['focus', 'blur', 'scroll']
    for (const event of events) input.addEventListener(event, align)
    align()
    void tick().then(() => {
      if (layer.isConnected) align()
    })
    return () => {
      for (const event of events) input.removeEventListener(event, align)
      layer.remove()
      parent.style.removeProperty('display')
      input.style.removeProperty('grid-area')
      input.style.removeProperty('align-self')
      input.style.removeProperty('-webkit-text-fill-color')
    }
  })
  onDestroy(() => {
    dictation.destroy()
    preview = ''
  })
</script>

{#if recording}
  <span class="feedback timer">{dictation.timerLabel}</span>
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
  .timer {
    white-space: nowrap;
    flex-shrink: 0;
  }

  .feedback {
    min-width: 0;
    overflow-wrap: anywhere;
    font-size: var(--font-size-sm);
    font-variant-numeric: tabular-nums;
  }
</style>
