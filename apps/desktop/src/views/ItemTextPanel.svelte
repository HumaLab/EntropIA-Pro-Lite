<script lang="ts">
  import { fromAction } from 'svelte/attachments'
  import {
    ActionIcon,
    Button,
    Checkbox,
    ConfirmDialog,
    Disclosure,
    IconButton,
    Input,
    ProgressBar,
    StatusBadge,
    Textarea,
    tooltip,
    type StatusBadgeVariant,
  } from '@entropia/ui'
  import type { I18nKey, I18nParams } from '$lib/i18n'
  import { jobStatusLabelKey } from '$lib/job-status'
  import type { Asset } from '@entropia/store'
  import type { AssetOcrState, OcrMode } from '$lib/ocr'
  import { formatElapsed } from '$lib/ocr'
  import { onDestroy, onMount } from 'svelte'
  import { isInflight } from '$lib/inflight.svelte'
  import {
    OCRL_PACKAGE_DOWNLOAD,
    missesOrientation,
    ocrlPackageSize,
    ppocrV6DownloadModels,
    ppocrV6LocalInfo,
  } from '$lib/ppocr-v6-local'
  import { chosenOcrlEngine, DEFAULT_OCRL_ENGINE, type OcrlEngine } from '$lib/settings'
  import {
    extractSpeakerLabels,
    renameSpeakers,
    transcriptionIsEditedByHand,
    type AssetTranscriptionState,
    type TranscriptVersion,
  } from '$lib/transcription'
  import TranscriptVersions from './TranscriptVersions.svelte'
  import type { ItemLlmState, OcrCorrectionEngine } from '$lib/llm'
  import { getAssetPathLabel } from '$lib/item-metadata'
  import { isLlmSummaryJob } from '$lib/item-view-llm-orchestration'
  import type { OcrAllPagesProgress, OcrAllPagesSkipReasons } from '$lib/ocr-all-pages'

  let {
    selectedAsset,
    assetsCount,
    allAssetsAreImages,
    selectedAssetIndex,
    ocrState,
    ocrEditedText,
    transcriptionState,
    transcriptionEditedText,
    llmState,
    llmAvailable,
    ocrCorrectionEngine,
    isOcrCorrected,
    ocrEditingDisabled,
    isSummarizing,
    currentSummary,
    translate,
    onExtractText,
    onExtractAllPages,
    ocrAllPages = null,
    ocrAllPagesStarting = null,
    onDismissOcrAllPagesNotice,
    onShowOcrPage,
    ocrRequestedMode = null,
    ocrFromAllPages = false,
    canRestoreNativeText = false,
    restoringNativeText = false,
    onRestoreNativeText,
    onCorrectOcr,
    onSummarize,
    onTranscribeAudio,
    onOcrTextInput,
    onTranscriptionTextInput,
    onRestoreTranscriptVersion,
  }: {
    selectedAsset: Asset | null
    assetsCount: number
    allAssetsAreImages: boolean
    selectedAssetIndex: number
    ocrState: AssetOcrState | null
    ocrEditedText: string
    transcriptionState: AssetTranscriptionState | null
    transcriptionEditedText: string
    llmState: ItemLlmState
    llmAvailable: boolean
    ocrCorrectionEngine: OcrCorrectionEngine | null
    isOcrCorrected: boolean
    ocrEditingDisabled: boolean
    currentSummary: string | null
    isSummarizing: boolean
    translate: (key: I18nKey, params?: I18nParams) => string
    onExtractText: (asset: Asset, mode: OcrMode) => void | Promise<void>
    /**
     * Sends every page of the document that has no text yet to the queue, with
     * the engine chosen. `forceNative` travels with the click, so toggling the
     * checkbox later cannot touch the run it started. Offered only for a
     * document of several pages.
     */
    onExtractAllPages?: (mode: OcrMode, forceNative: boolean) => void | Promise<void>
    /** The last "every page" request, live, until it is closed. */
    ocrAllPages?: {
      mode: OcrMode | 'unknown'
      skipped: number
      skippedByReason: OcrAllPagesSkipReasons
      progress: OcrAllPagesProgress
    } | null
    /**
     * A run being planned and admitted right now, before its pages are
     * known: shows the notice and locks the buttons from the click, so the
     * queue filling up never looks like nothing happening.
     */
    ocrAllPagesStarting?: OcrMode | null
    onDismissOcrAllPagesNotice?: () => void
    /** Opens a page of the document, to see why its OCR failed. */
    onShowOcrPage?: (assetId: string) => void
    /** The engine the open page was last sent with, if known. */
    ocrRequestedMode?: OcrMode | null
    /** The open page is being read by an "all pages" run, not on its own: only
     *  that run's indicators show the work, never the page's own. */
    ocrFromAllPages?: boolean
    /**
     * The open page holds OCR text while its PDF keeps a quality text layer:
     * offers going back to it. Never true over a manual correction.
     */
    canRestoreNativeText?: boolean
    /** A native-text restore is running for the open page. */
    restoringNativeText?: boolean
    /** Re-derives the open page's text from the stored PDF's text layer. */
    onRestoreNativeText?: () => void | Promise<void>
    onCorrectOcr: () => void | Promise<void>
    onSummarize: () => void | Promise<void>
    onTranscribeAudio: (asset: Asset) => void | Promise<void>
    onOcrTextInput: (assetId: string, value: string) => void
    onTranscriptionTextInput: (assetId: string, value: string) => void
    onRestoreTranscriptVersion: (assetId: string, version: TranscriptVersion) => Promise<void>
  } = $props()

  let pendingTranscription = $state<Asset | null>(null)
  let pendingTranscriptionWarning = $state<I18nKey>('item.retranscribeWarning')
  let checkingTranscription = $state(false)
  let transcriptionCheckError = $state<string | null>(null)
  let renamingSpeakers = $state(false)
  let speakerEdits = $state<Array<{ old: string; next: string }>>([])

  const ocrCorrectionAvailable = $derived(ocrCorrectionEngine?.available ?? false)
  // One "every page" run at a time: the engine that runs shows it, the other waits.
  const allPagesRunning = $derived(ocrAllPages?.progress.phase === 'running')
  // Before its pages are known the run still locks the panel from the click.
  const allPagesLocked = $derived(allPagesRunning || ocrAllPagesStarting !== null)
  // Forcing is off until the person asks: the checkbox travels with the
  // click that starts the run and never touches a run already going.
  let forceNative = $state(false)
  // The engine OCRL runs, for the tooltip only: Settings can change it while
  // this panel is open, so every click reads it again.
  let ocrlEngine = $state<OcrlEngine>(DEFAULT_OCRL_ENGINE)
  onMount(async () => {
    ocrlEngine = await chosenOcrlEngine()
  })
  // Same short tooltip in every language (owner request); the model name stays
  // on the download dialog.
  const TINY_TOOLTIP = 'PP-OCRv6 Tiny en Local'
  const tinyModelLabel = $derived(
    `PP-OCRv6 Tiny · ${translate('settings.modelPicker.provider.local')}`
  )
  const tinyDownloading = $derived(isInflight(OCRL_PACKAGE_DOWNLOAD))
  // A click on OCRL is being answered: which engine, and is its package here?
  let checkingOcrl = $state(false)
  // A download only holds the engine that needs it.
  const ocrlWaiting = $derived(checkingOcrl || (ocrlEngine === 'tiny' && tinyDownloading))
  let tinyConsent = $state<{ assetId: string; bytes: number } | null>(null)
  let tinyNotice = $state<{ error: string } | { orientationBytes: number } | 'installed' | null>(
    null
  )
  let destroyed = false
  onDestroy(() => {
    destroyed = true
  })
  // What would make OCRC usable: installing Qwen does not help a GPU it does
  // not fit, and a build without the local engine can only go remote.
  const ocrCorrectionUnavailableText = $derived(
    ocrCorrectionEngine?.unavailable_reason === 'local_hardware'
      ? translate('item.ocrCorrectUnavailableHardware')
      : ocrCorrectionEngine?.unavailable_reason === 'remote_not_configured'
        ? translate('item.ocrCorrectUnavailableRemote')
        : translate('item.ocrCorrectUnavailable')
  )
  // R21: say where the text goes before the user sends it.
  const ocrCorrectionEngineText = $derived(
    ocrCorrectionEngine?.local
      ? translate('item.ocrCorrectEngineLocal', { model: ocrCorrectionEngine.model ?? '' })
      : translate('item.ocrCorrectEngineRemote', {
          tool: ocrCorrectionEngine?.tool ?? '',
          model: ocrCorrectionEngine?.model ?? '',
        })
  )

  function ocrEngineLabel(mode: OcrMode | 'unknown') {
    if (isOcrl(mode)) return translate('item.ocrFastAction')
    if (mode === 'high') return translate('item.ocrHighAction')
    return translate('item.ocrAllPagesEngineUnknown')
  }

  /** Whether a run was sent with OCRL, with either of its engines. */
  function isOcrl(mode: OcrMode | 'unknown' | null) {
    return mode === 'light' || mode === 'v6_tiny'
  }

  function ocrlLocked(allPages: boolean) {
    if (allPagesLocked) return true
    if (allPages) return ocrAllPages !== null
    return ocrState?.status === 'pending' || ocrState?.status === 'running'
  }

  /**
   * The OCRL buttons: reads with the engine chosen in Settings. A boolean is
   * the force-native choice for all pages. With no second argument this is a
   * single-page click, through the usual edit warning.
   */
  export async function requestOcrl(asset: Asset, force?: boolean) {
    const allPages = force !== undefined
    if (checkingOcrl || ocrlLocked(allPages)) return
    checkingOcrl = true
    ocrlEngine = await chosenOcrlEngine()
    checkingOcrl = false
    if (destroyed || selectedAsset?.id !== asset.id || ocrlLocked(allPages)) return
    if (ocrlEngine === 'v5_latin') await sendOcrl(selectedAsset, 'light', force)
    else await requestTinyOcr(selectedAsset, force)
  }

  /** Reads with the shared engine, asking to download it when it is missing. */
  export async function requestTinyOcr(asset: Asset, force?: boolean) {
    await checkTinyPackage(asset, force !== undefined, (currentAsset) =>
      sendOcrl(currentAsset, 'v6_tiny', force)
    )
  }

  async function sendOcrl(asset: Asset, mode: OcrMode, force?: boolean) {
    if (force !== undefined) await onExtractAllPages?.(mode, force)
    else await onExtractText(asset, mode)
  }

  // A crop only needs the package. Never start page OCR on its behalf.
  export async function checkTinyPackage(
    asset: Asset,
    allPages = false,
    onInstalled?: (currentAsset: Asset) => Promise<void>
  ) {
    if (checkingOcrl || tinyDownloading || ocrlLocked(allPages)) return
    checkingOcrl = true
    tinyConsent = null
    tinyNotice = null
    try {
      const info = await ppocrV6LocalInfo()
      if (destroyed || selectedAsset?.id !== asset.id || tinyDownloading || ocrlLocked(allPages)) {
        return
      }
      if (info?.installed === true) {
        if (missesOrientation(info)) tinyNotice = { orientationBytes: info.orientation_bytes ?? 0 }
        await onInstalled?.(selectedAsset)
        return true
      } else if (
        info?.installed === false &&
        Number.isFinite(info.download_bytes) &&
        info.download_bytes > 0
      ) {
        tinyConsent = { assetId: asset.id, bytes: info.download_bytes }
      } else {
        tinyNotice = { error: translate('settings.badge.notFound') }
      }
    } catch (error) {
      if (!destroyed && selectedAsset?.id === asset.id) {
        tinyNotice = { error: error instanceof Error ? error.message : String(error) }
      }
    } finally {
      checkingOcrl = false
    }
  }

  async function downloadTiny() {
    if (!tinyConsent || tinyConsent.assetId !== selectedAsset?.id || tinyDownloading) return
    tinyConsent = null
    await installTiny()
  }

  /** The button names the size, so the click is the consent. */
  async function downloadOrientation() {
    if (tinyDownloading) return
    await installTiny()
  }

  async function installTiny() {
    try {
      await ppocrV6DownloadModels()
      if (!destroyed) tinyNotice = 'installed'
    } catch (error) {
      if (!destroyed) tinyNotice = { error: error instanceof Error ? error.message : String(error) }
    }
  }

  async function requestTranscription(asset: Asset) {
    if (checkingTranscription) return
    checkingTranscription = true
    transcriptionCheckError = null
    try {
      const edited = await transcriptionIsEditedByHand(asset.id)
      if (selectedAsset?.id !== asset.id) return
      const hasTranscript = Boolean(
        transcriptionState?.text?.trim() || transcriptionEditedText.trim()
      )
      if (edited || transcriptionState?.editedByHand) {
        pendingTranscriptionWarning = 'item.retranscribeWarning'
        pendingTranscription = asset
      } else if (hasTranscript) {
        // Speaker roles and names come back only from the engine that made
        // them: replacing any transcript loses them, edited or not.
        pendingTranscriptionWarning = 'item.retranscribeExistingWarning'
        pendingTranscription = asset
      } else {
        await onTranscribeAudio(asset)
      }
    } catch (error) {
      transcriptionCheckError = String(error)
    } finally {
      checkingTranscription = false
    }
  }

  async function confirmTranscription() {
    const asset = pendingTranscription
    pendingTranscription = null
    if (asset && selectedAsset?.id === asset.id) await onTranscribeAudio(asset)
  }

  function getJobStatusBadgeVariant(status: string): StatusBadgeVariant {
    if (status === 'done') return 'success'
    if (status === 'running') return 'warning'
    if (status === 'pending') return 'info'
    if (status === 'error') return 'danger'
    return 'neutral'
  }

  function getCorrectionActionLabel(assetType: Asset['type']) {
    return assetType === 'pdf'
      ? translate('item.pdfCorrectAction')
      : translate('item.ocrCorrectAction')
  }

  function getSummaryActionLabel(assetType: Asset['type']) {
    if (assetType === 'pdf') {
      return translate('item.summaryPdfAction')
    }

    if (assetType === 'audio') {
      return translate('item.summaryAudioAction')
    }

    return translate('item.summaryAction')
  }

  function getTranscriptionActionLabel(busy: boolean) {
    return busy ? translate('item.transcribeBusyAction') : translate('item.transcribeShortAction')
  }

  function getTranscriptionStageLabel(stage?: string) {
    if (!stage) return ''

    switch (stage) {
      case 'uploading':
        return translate('item.transcriptionStage.uploading')
      case 'submitting_remote':
        return translate('item.transcriptionStage.submitting_remote')
      case 'polling_remote':
        return translate('item.transcriptionStage.polling_remote')
      default:
        return ''
    }
  }

  // Ticks once a second while an OCR runs, for its elapsed time; stopped otherwise.
  let ocrClock = $state(Date.now())
  $effect(() => {
    if (ocrState?.status !== 'running') return
    ocrClock = Date.now()
    const timer = setInterval(() => {
      ocrClock = Date.now()
    }, 1000)
    return () => clearInterval(timer)
  })

  function getOcrStageLabel(stage?: string) {
    if (!stage || stage === 'done' || stage === 'error') return ''

    switch (stage) {
      case 'reading':
        return translate('item.ocrStage.reading')
      case 'extracting_native':
        return translate('item.ocrStage.extracting_native')
      case 'ocr_inference':
        return translate('item.ocrStage.ocr_inference')
      case 'paddlevl_detection':
        return translate('item.ocrStage.paddlevl_detection')
      case 'submitting_glm_ocr':
        return translate('item.ocrStage.submitting_glm_ocr')
      case 'waiting_glm_ocr':
        return translate('item.ocrStage.waiting_glm_ocr')
      case 'parsing_glm_ocr':
        return translate('item.ocrStage.parsing_glm_ocr')
      default:
        return ''
    }
  }

  function getAssetFilename(asset: Asset) {
    return getAssetPathLabel(asset.path)
  }
</script>

{#if selectedAsset && selectedAsset.type !== 'audio' && ocrState}
  {const busy = $derived(ocrState.status === 'pending' || ocrState.status === 'running')}
  {const isPdfAsset = $derived(selectedAsset.type === 'pdf')}
  <!-- A text page (a post or a comment) has nothing to read off an image. -->
  {const isTextAsset = $derived(selectedAsset.type === 'text')}
  <section class="section">
    <h3>
      {translate('item.textExtraction')}{#if assetsCount > 1}
        {translate('item.pageInline', { page: selectedAssetIndex + 1 })}{/if}
    </h3>
    <div class="ocr-item">
      <div class="ocr-item-header">
        <span class="ocr-filename">
          {assetsCount > 1 && allAssetsAreImages
            ? translate('item.assetPageLabel', { page: selectedAssetIndex + 1 })
            : (getAssetFilename(selectedAsset) ?? translate('item.assetNoSelection'))}
        </span>
        <span class="ocr-status">
          <StatusBadge variant={getJobStatusBadgeVariant(ocrState.status)} size="sm">
            {translate(jobStatusLabelKey(ocrState.status))}
          </StatusBadge>
        </span>
        <div class="ocr-btn-group">
          {#if isTextAsset}
            <!-- no OCR to run -->
          {:else}
            <Button
              variant="secondary"
              size="sm"
              class="ocr-btn"
              disabled={ocrlLocked(false) || ocrlWaiting}
              processing={busy && !ocrFromAllPages && isOcrl(ocrRequestedMode)}
              onclick={() => requestOcrl(selectedAsset)}
              title={ocrlEngine === 'tiny'
                ? TINY_TOOLTIP
                : busy
                  ? translate('item.ocrFastBusyTitle')
                  : translate('item.ocrFastTitle')}
            >
              {translate('item.ocrFastAction')}
            </Button>
            <Button
              variant="secondary"
              size="sm"
              class="ocr-btn"
              disabled={busy}
              processing={busy && !ocrFromAllPages && ocrRequestedMode === 'high'}
              onclick={() => onExtractText(selectedAsset, 'high')}
              title={busy ? translate('item.ocrHighBusyTitle') : translate('item.ocrHighTitle')}
            >
              {translate('item.ocrHighAction')}
            </Button>
          {/if}
          {#if canRestoreNativeText && onRestoreNativeText}
            <Button
              variant="secondary"
              size="sm"
              class="ocr-btn"
              disabled={busy || restoringNativeText}
              processing={restoringNativeText}
              onclick={onRestoreNativeText}
              title={translate('item.ocrRestoreNativeTitle')}
            >
              {translate('item.ocrRestoreNative')}
            </Button>
          {/if}
          {#if !isOcrCorrected && !isTextAsset}
            <Button
              variant="secondary"
              size="sm"
              class="ocr-btn"
              disabled={!ocrCorrectionAvailable ||
                ocrEditingDisabled ||
                llmState.status === 'running' ||
                ocrState.status !== 'done'}
              processing={llmState.status === 'running' && llmState.activeJob === 'correct_ocr'}
              onclick={onCorrectOcr}
              title={!ocrCorrectionAvailable
                ? ocrCorrectionUnavailableText
                : ocrState.status !== 'done'
                  ? translate('item.ocrCorrectNeedsText')
                  : `${translate(isPdfAsset ? 'item.pdfCorrectTitle' : 'item.ocrCorrectTitle')} · ${ocrCorrectionEngineText}`}
            >
              {getCorrectionActionLabel(selectedAsset.type)}
            </Button>
          {/if}
          {#if llmAvailable}
            <Button
              variant="secondary"
              size="sm"
              class="ocr-btn"
              disabled={llmState.status === 'running' || ocrState.status !== 'done'}
              processing={llmState.status === 'running' &&
                llmState.activeJob !== null &&
                isLlmSummaryJob(llmState.activeJob)}
              onclick={onSummarize}
              title={!llmAvailable
                ? translate('item.summaryUnavailable')
                : ocrState.status !== 'done'
                  ? translate('item.summaryNeedsText')
                  : translate('item.summaryTitle')}
            >
              {getSummaryActionLabel(selectedAsset.type)}
            </Button>
          {/if}
        </div>
        {#if !llmAvailable}
          <p class="ocr-llm-hint">{translate('item.llmUnavailableHint')}</p>
        {/if}
      </div>

      {#if onExtractAllPages && assetsCount > 1}
        <div class="ocr-all-pages" role="group" aria-label={translate('item.ocrAllPages')}>
          <span class="ocr-all-pages__label">{translate('item.ocrAllPages')}</span>
          <div class="ocr-btn-group">
            <Button
              variant="secondary"
              size="sm"
              class="ocr-btn"
              disabled={ocrlLocked(true) || ocrlWaiting}
              processing={(allPagesRunning && isOcrl(ocrAllPages?.mode ?? null)) ||
                isOcrl(ocrAllPagesStarting)}
              onclick={() => requestOcrl(selectedAsset, forceNative)}
              title={ocrlEngine === 'tiny' ? TINY_TOOLTIP : translate('item.ocrAllPagesFastTitle')}
            >
              {translate('item.ocrFastAction')}
            </Button>
            <Button
              variant="secondary"
              size="sm"
              class="ocr-btn"
              disabled={allPagesLocked}
              processing={(allPagesRunning && ocrAllPages?.mode === 'high') ||
                ocrAllPagesStarting === 'high'}
              onclick={() => onExtractAllPages('high', forceNative)}
              title={translate('item.ocrAllPagesHighTitle')}
            >
              {translate('item.ocrHighAction')}
            </Button>
          </div>
          <span
            class="ocr-all-pages__force"
            {@attach fromAction(tooltip, () => translate('item.ocrAllPagesForceNativeTitle'))}
          >
            <Checkbox
              size="sm"
              bind:checked={forceNative}
              disabled={allPagesLocked}
              label={translate('item.ocrAllPagesForceNative')}
            >
              {translate('item.ocrAllPagesForceNative')}
            </Checkbox>
          </span>
        </div>
        {#if ocrAllPages}
          {const progress = $derived(ocrAllPages.progress)}
          {const engine = $derived(ocrEngineLabel(ocrAllPages.mode))}
          <div
            class={[
              'ocr-all-pages__notice',
              { 'is-done': progress.phase === 'done', 'is-failed': progress.phase === 'failed' },
            ]}
            data-testid="ocr-all-pages-notice"
          >
            <p class="ocr-all-pages__main" role="status">
              {#if progress.phase === 'running'}
                {translate('item.ocrAllPagesRunning', {
                  engine,
                  current: progress.current,
                  total: progress.total,
                })}
              {:else if progress.phase === 'done'}
                <ActionIcon name="circle-check" size={14} />
                {translate(
                  progress.read === 1 ? 'item.ocrAllPagesDoneOne' : 'item.ocrAllPagesDoneMany',
                  { engine, read: progress.read }
                )}
              {:else if progress.phase === 'failed'}
                <ActionIcon name="triangle-alert" size={14} />
                {translate('item.ocrAllPagesFailed', {
                  read: progress.read,
                  total: progress.total,
                  failed: progress.failed.length,
                })}
                {#if onShowOcrPage}
                  <Button
                    variant="link"
                    size="sm"
                    onclick={() => onShowOcrPage(progress.failed[0] ?? '')}
                  >
                    {translate('item.ocrAllPagesShowFailed')}
                  </Button>
                {/if}
              {:else}
                {translate('item.ocrAllPagesNothing')}
              {/if}
            </p>
            {#if onDismissOcrAllPagesNotice && progress.phase !== 'running'}
              <IconButton
                size="sm"
                variant="ghost"
                label={translate('item.ocrAllPagesDismiss')}
                onclick={onDismissOcrAllPagesNotice}
              >
                <ActionIcon name="close" size={14} />
              </IconButton>
            {/if}
            {#if progress.total > 0}
              <div
                class="ocr-all-pages__track"
                style:grid-template-columns="repeat({progress.total}, 1fr)"
                aria-hidden="true"
              >
                {#each progress.segments as segment, index (index)}
                  <span class="ocr-all-pages__segment is-{segment}"></span>
                {/each}
              </div>
            {/if}
            {#if ocrAllPages.skipped > 0 && progress.phase !== 'nothing'}
              <p class="ocr-all-pages__sub">
                {translate('item.ocrAllPagesSkipped', {
                  skipped: ocrAllPages.skipped,
                  native: ocrAllPages.skippedByReason.native,
                  previousOcr: ocrAllPages.skippedByReason.previousOcr,
                  edited: ocrAllPages.skippedByReason.handEdited,
                  queued: ocrAllPages.skippedByReason.queued,
                  unreadable: ocrAllPages.skippedByReason.unreadable,
                })}
              </p>
            {/if}
          </div>
        {:else if ocrAllPagesStarting}
          <!-- The run started at the click: its pages are still being planned
               and admitted, so there is nothing to count yet, only the engine
               the click carried. -->
          <div class="ocr-all-pages__notice" data-testid="ocr-all-pages-notice">
            <p class="ocr-all-pages__main" role="status">
              {translate('item.ocrAllPagesStarting', {
                engine: ocrEngineLabel(ocrAllPagesStarting),
              })}
            </p>
          </div>
        {/if}
      {/if}

      {#if tinyDownloading}
        <ProgressBar indeterminate label={translate('settings.glmOcrLocal.downloading')} />
        <p role="status" class="ocr-status-text">
          {translate('settings.glmOcrLocal.downloading')}
        </p>
      {:else if tinyNotice === 'installed'}
        <p role="status" class="ocr-status-text">
          {translate('settings.ppocrV6Local.modelsReady')}
        </p>
      {:else if tinyNotice && 'orientationBytes' in tinyNotice}
        <p role="status" class="ocr-status-text">
          {translate('settings.ppocrV6Local.orientationMissing')}
          <Button variant="secondary" size="sm" onclick={downloadOrientation}>
            {translate('settings.ppocrV6Local.orientationDownload', {
              size: ocrlPackageSize(tinyNotice.orientationBytes),
            })}
          </Button>
        </p>
      {:else if tinyNotice}
        <p role="alert" class="ocr-error">
          {translate('item.extractionFailed', { error: tinyNotice.error })}
        </p>
      {/if}

      {#if ocrState.status === 'running'}
        {const ocrStageLabel = $derived(getOcrStageLabel(ocrState.stage))}
        <!-- The backend reports stages, not a measure of the work left: the
             bar only says work is under way; the text says which stage and
             for how long. -->
        {#if !ocrFromAllPages}
          <ProgressBar indeterminate label={translate('item.textExtraction')} />
        {/if}
        <p class="ocr-status-text ocr-status-running" data-testid="ocr-running-status">
          <span>
            {ocrStageLabel
              ? ocrStageLabel.charAt(0).toLocaleUpperCase() + ocrStageLabel.slice(1)
              : translate('item.extractionInProgress')}
          </span>
          {#if ocrState.startedAt !== undefined}
            <span class="ocr-elapsed">{formatElapsed(ocrClock - ocrState.startedAt)}</span>
          {/if}
        </p>
      {:else if ocrState.status === 'pending'}
        <p class="ocr-status-text">{translate('item.extractionStarting')}</p>
      {:else if ocrState.status === 'error'}
        <p class="ocr-error">
          {translate('item.extractionFailed', { error: ocrState.error ?? '' })}
        </p>
        {#if ocrEditedText.trim()}
          {const displayLength = $derived(ocrEditedText.length)}
          <Disclosure open summary={translate('item.extractedText')}>
            {#snippet meta()}
              via {ocrState.method ?? translate('item.ocrMethodUnknown')} · {translate(
                'item.characters',
                { count: displayLength }
              )}
            {/snippet}
            <Textarea
              class="ocr-textarea"
              font="mono"
              rows={8}
              value={ocrEditedText}
              disabled={ocrEditingDisabled}
              oninput={(event) => onOcrTextInput(selectedAsset.id, event.currentTarget.value)}
            />
          </Disclosure>
        {/if}
      {:else if ocrState.status === 'done'}
        {#if ocrState.warning}
          <p class="ocr-warning">{ocrState.warning}</p>
        {/if}
        {#if !ocrEditedText.trim()}
          <!-- A blank page (cover, separator, verso) completes with empty text:
               name it plainly instead of leaving an empty field. -->
          <p class="ocr-status-text" data-testid="ocr-empty-notice" role="note">
            {translate('item.ocrNoText')}
          </p>
        {/if}
        {const displayLength = $derived(ocrEditedText.length)}
        <Disclosure summary={translate('item.extractedText')}>
          {#snippet meta()}
            via {ocrState.method ?? translate('item.ocrMethodUnknown')} · {translate(
              'item.characters',
              { count: displayLength }
            )}
          {/snippet}
          <Textarea
            class="ocr-textarea"
            font="mono"
            rows={8}
            value={ocrEditedText}
            disabled={ocrEditingDisabled}
            oninput={(event) => onOcrTextInput(selectedAsset.id, event.currentTarget.value)}
          />
        </Disclosure>
      {/if}
    </div>
  </section>
{/if}

{#if selectedAsset && selectedAsset.type === 'audio' && transcriptionState}
  {const busy = $derived(
    transcriptionState.status === 'pending' || transcriptionState.status === 'running'
  )}
  <section class="section">
    <h3>
      {translate('item.audioTranscription')}{#if assetsCount > 1}
        {translate('item.pageInline', { page: selectedAssetIndex + 1 })}{/if}
    </h3>
    <div class="ocr-item">
      <div class="ocr-item-header">
        <span class="ocr-filename">
          <ActionIcon name="volume" size={16} />
          <span class="ocr-filename__text">
            {getAssetFilename(selectedAsset) ?? translate('item.audioLabel')}
          </span>
        </span>
        <span class="ocr-status">
          <StatusBadge variant={getJobStatusBadgeVariant(transcriptionState.status)} size="sm">
            {translate(jobStatusLabelKey(transcriptionState.status))}
          </StatusBadge>
        </span>
        <div class="ocr-btn-group">
          <Button
            variant="secondary"
            size="sm"
            class="ocr-btn"
            disabled={busy || checkingTranscription}
            onclick={() => requestTranscription(selectedAsset)}
            title={busy ? translate('item.transcribeBusyTitle') : translate('item.transcribeTitle')}
          >
            {getTranscriptionActionLabel(busy)}
          </Button>
          {#if llmAvailable}
            <Button
              variant="secondary"
              size="sm"
              class="ocr-btn"
              disabled={llmState.status === 'running' || transcriptionState.status !== 'done'}
              onclick={onSummarize}
              title={!llmAvailable
                ? translate('item.summaryUnavailable')
                : transcriptionState.status !== 'done'
                  ? translate('item.summaryNeedsText')
                  : translate('item.summaryTitle')}
            >
              {getSummaryActionLabel(selectedAsset.type)}
            </Button>
          {/if}
        </div>
      </div>

      {#if transcriptionCheckError}
        <p role="alert" class="ocr-error">{transcriptionCheckError}</p>
      {/if}
      {#if transcriptionState.status === 'running'}
        <ProgressBar
          value={transcriptionState.progress}
          label={translate('item.audioTranscription')}
        />
        <p class="ocr-status-text">
          {translate('item.transcriptionRunning', { progress: transcriptionState.progress })}
          {#if getTranscriptionStageLabel(transcriptionState.stage)}
            · {getTranscriptionStageLabel(transcriptionState.stage)}
          {/if}
        </p>
      {:else if transcriptionState.status === 'pending'}
        <p class="ocr-status-text">{translate('item.transcriptionStarting')}</p>
      {:else if transcriptionState.status === 'error'}
        <p class="ocr-error">
          {translate('item.transcriptionFailed', { error: transcriptionState.error ?? '' })}
        </p>
      {:else if transcriptionState.status === 'done'}
        {const displayLength = $derived(transcriptionEditedText.length)}
        <Disclosure summary={translate('item.transcription')}>
          {#snippet meta()}
            {#if transcriptionState.language}{transcriptionState.language} &middot;
            {/if}{translate('item.characters', { count: displayLength })}
            {#if transcriptionState.durationMs}
              &middot; {translate('item.audioDurationSeconds', {
                count: Math.round(transcriptionState.durationMs / 1000),
              })}{/if}
          {/snippet}
          <Textarea
            class="ocr-textarea"
            font="mono"
            rows={8}
            value={transcriptionEditedText}
            oninput={(event) =>
              onTranscriptionTextInput(selectedAsset.id, event.currentTarget.value)}
          />
        </Disclosure>
        {#if transcriptionState.warning}
          <p class="ocr-status-text" role="note">{transcriptionState.warning}</p>
        {/if}
        {const speakerLabels = $derived(extractSpeakerLabels(transcriptionEditedText))}
        <div class="ocr-transcript-actions" data-testid="transcript-actions">
          {#key selectedAsset.id}
            <TranscriptVersions
              assetId={selectedAsset.id}
              {translate}
              onRestore={(version) => onRestoreTranscriptVersion(selectedAsset.id, version)}
            />
          {/key}
          {#if speakerLabels.length > 0}
            <div class="ocr-speaker-rename">
              <Button
                variant="secondary"
                size="sm"
                onclick={() => {
                  renamingSpeakers = !renamingSpeakers
                  if (renamingSpeakers) {
                    speakerEdits = speakerLabels.map((label) => ({ old: label, next: label }))
                  }
                }}
              >
                {renamingSpeakers
                  ? translate('item.renameSpeakersHide')
                  : translate('item.renameSpeakers')}
              </Button>
              {#if renamingSpeakers}
                <div class="ocr-speaker-panel">
                  {#each speakerEdits as entry (entry.old)}
                    <label class="ocr-speaker-row">
                      <span class="ocr-speaker-old">{entry.old}</span>
                      <Input bind:value={entry.next} />
                    </label>
                  {/each}
                  <Button
                    variant="secondary"
                    size="sm"
                    onclick={() => {
                      if (selectedAsset) {
                        onTranscriptionTextInput(
                          selectedAsset.id,
                          renameSpeakers(
                            transcriptionEditedText,
                            Object.fromEntries(speakerEdits.map((entry) => [entry.old, entry.next]))
                          )
                        )
                      }
                      renamingSpeakers = false
                    }}
                  >
                    {translate('item.renameSpeakersApply')}
                  </Button>
                </div>
              {/if}
            </div>
          {/if}
        </div>
      {/if}
    </div>
  </section>
{/if}

{#if tinyConsent && tinyConsent.assetId === selectedAsset?.id}
  {const size = $derived(ocrlPackageSize(tinyConsent.bytes))}
  <ConfirmDialog
    title={tinyModelLabel}
    message={`PP-OCRv6 Tiny + PP-DocLayoutV4 (${size})`}
    cancelLabel={translate('collections.cancel')}
    confirmLabel={`${translate('deps.models.install')} (${size})`}
    oncancel={() => (tinyConsent = null)}
    onconfirm={downloadTiny}
  />
{/if}

{#if pendingTranscription && pendingTranscription.id === selectedAsset?.id}
  <ConfirmDialog
    title={translate('item.retranscribeAction')}
    message={translate(pendingTranscriptionWarning)}
    cancelLabel={translate('collections.cancel')}
    confirmLabel={translate('item.retranscribeAction')}
    oncancel={() => (pendingTranscription = null)}
    onconfirm={confirmTranscription}
  />
{/if}

{#if selectedAsset && (currentSummary || isSummarizing)}
  <section class="section">
    <h3>
      {translate('item.summary')}{#if assetsCount > 1}
        {translate('item.pageInline', { page: selectedAssetIndex + 1 })}{/if}
    </h3>
    {#if isSummarizing}
      <p class="summary-status">{translate('item.generatingSummary')}</p>
    {:else if currentSummary}
      <div class="summary-result">
        <pre class="summary-text">{currentSummary}</pre>
      </div>
    {/if}
  </section>
{/if}

<style>
  .section {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
    padding: var(--space-2);
    border: 1px solid var(--color-hairline);
    border-radius: var(--radius-surface);
    background: var(--color-surface);
    box-shadow: var(--shadow-surface);
  }

  .section h3 {
    font-size: var(--font-size-sm);
    font-weight: var(--font-weight-medium);
    color: var(--color-text-secondary);
    margin-bottom: var(--space-1);
  }

  .summary-result {
    margin-top: var(--space-2);
    padding: var(--space-3);
    border: 1px solid var(--color-hairline);
    border-radius: var(--radius-md);
    background: var(--surface-input);
  }

  .summary-status {
    font-size: var(--font-size-sm);
    color: var(--color-text-muted);
    font-style: italic;
  }

  .summary-text {
    margin: 0;
    font-size: var(--font-size-sm);
    font-family: var(--font-reading);
    white-space: pre-wrap;
    word-wrap: break-word;
    max-height: 300px;
    overflow-y: auto;
    line-height: var(--line-height-reading);
    color: var(--color-text-secondary);
  }

  .ocr-item {
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-surface);
    padding: var(--space-3);
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
    background: var(--surface-card);
    box-shadow: var(--shadow-highlight);
    container-type: inline-size;
    container-name: ocr-item;
  }

  .ocr-item-header {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-2);
  }

  .ocr-filename {
    display: inline-flex;
    align-items: center;
    gap: var(--space-1);
    font-size: var(--font-size-sm);
    color: var(--color-text-secondary);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    flex: 1 1 120px;
    min-width: 0;
  }

  .ocr-filename :global(svg) {
    flex-shrink: 0;
  }

  .ocr-filename__text {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .ocr-status {
    display: inline-flex;
    flex-shrink: 0;
  }

  /* Surface, states and geometry all come from Button; only how the control
     shares the row belongs to this screen. */
  .ocr-btn-group :global(.ocr-btn) {
    flex-shrink: 0;
  }

  .ocr-btn-group {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-1);
    margin-left: auto;
    max-width: 100%;
  }
  @container ocr-item (max-width: 420px) {
    .ocr-btn-group {
      flex: 1 1 100%;
      justify-content: flex-start;
    }
    .ocr-btn-group :global(.ocr-btn) {
      flex: 1 1 auto;
      min-width: 64px;
    }
  }

  /* The same two engines, for every page of the document at once: a second
     row under the page's own, so the two cannot be mistaken for each other. */
  .ocr-all-pages {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-2);
    margin-top: var(--space-2);
    padding-top: var(--space-2);
    border-top: 1px solid var(--border-subtle);
  }

  .ocr-all-pages__label {
    font-size: var(--font-size-xs);
    color: var(--color-text-secondary);
  }

  /* The forced-OCR opt-in sits on its own row: it qualifies both engines. */
  .ocr-all-pages__force {
    display: flex;
    flex: 1 1 100%;
  }

  /* The run, live: which page goes, one segment per page, then how it ended. */
  .ocr-all-pages__notice {
    display: grid;
    grid-template-columns: 1fr auto;
    align-items: center;
    gap: var(--space-1) var(--space-2);
    margin-top: var(--space-2);
    padding: var(--space-2);
    border-radius: var(--radius-control);
    background: color-mix(in srgb, var(--color-accent) 12%, transparent);
    font-size: var(--font-size-xs);
  }

  .ocr-all-pages__notice.is-done {
    background: color-mix(in srgb, var(--color-success) 12%, transparent);
  }

  .ocr-all-pages__notice.is-failed {
    background: color-mix(in srgb, var(--color-danger) 12%, transparent);
  }

  .ocr-all-pages__main {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-1);
    margin: 0;
    color: var(--color-text-primary);
    overflow-wrap: break-word;
  }

  .is-done .ocr-all-pages__main :global(svg) {
    color: var(--color-success);
  }

  .is-failed .ocr-all-pages__main :global(svg) {
    color: var(--color-danger);
  }

  .ocr-all-pages__track {
    grid-column: 1 / -1;
    display: grid;
    gap: 3px;
    height: 4px;
  }

  .ocr-all-pages__segment {
    position: relative;
    overflow: hidden;
    border-radius: 2px;
    background: color-mix(in srgb, var(--color-text-primary) 10%, transparent);
  }

  .ocr-all-pages__segment.is-ok {
    background: var(--color-success);
  }

  .ocr-all-pages__segment.is-err {
    background: var(--color-danger);
  }

  .ocr-all-pages__segment.is-now::after {
    content: '';
    position: absolute;
    inset: 0;
    width: 40%;
    background: linear-gradient(90deg, transparent, var(--color-accent), transparent);
    animation: ocr-all-pages-slide var(--duration-pulse) ease-in-out infinite;
  }

  .ocr-all-pages__sub {
    grid-column: 1 / -1;
    margin: 0;
    color: var(--color-text-muted);
  }

  @keyframes ocr-all-pages-slide {
    from {
      transform: translateX(-100%);
    }
    to {
      transform: translateX(250%);
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .ocr-all-pages__segment.is-now::after {
      animation: none;
      width: 100%;
      opacity: 0.5;
    }
  }

  .ocr-llm-hint {
    font-size: var(--font-size-xs);
    color: var(--color-text-muted);
    margin: var(--space-1) 0 0;
    font-style: italic;
    /* A word on its own can still be wider than a very narrow pane; let it
       break rather than push the card past the pane's edge. */
    overflow-wrap: break-word;
  }

  .ocr-status-text {
    font-size: var(--font-size-xs);
    color: var(--color-text-muted);
  }

  .ocr-status-running {
    display: flex;
    gap: var(--space-2);
    align-items: baseline;
  }

  .ocr-elapsed {
    margin-left: auto;
    font-variant-numeric: tabular-nums;
  }

  /* The two toggles (previous versions, rename speakers) share one row; each
     opened panel drops below it at full width. Their wrappers take no box. */
  .ocr-transcript-actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-2);
  }

  .ocr-speaker-rename {
    display: contents;
  }

  .ocr-speaker-panel {
    display: flex;
    flex: 1 0 100%;
    flex-direction: column;
    gap: var(--space-2);
    align-items: flex-start;
    order: 1;
  }

  .ocr-error {
    font-size: var(--font-size-xs);
    color: var(--color-danger);
  }
</style>
