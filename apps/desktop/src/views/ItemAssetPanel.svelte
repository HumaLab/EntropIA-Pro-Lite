<script lang="ts">
  import type { Snippet } from 'svelte'
  import {
    ActionIcon,
    DocumentViewer,
    IconButton,
    TabButton,
    TabList,
    ToolbarMenu,
    type AnnotationTool,
    type DocumentViewerProps,
    type EditTool,
    type ToolbarMenuItem,
    type ViewerAnnotation,
    type ViewerLayoutRegion,
    type ViewerType,
  } from '@entropia/ui'
  import type { I18nKey, I18nParams } from '$lib/i18n'
  import { buildExportDefaultName } from '$lib/item-metadata'
  import { loadAudioPreviewBlob } from '$lib/file-import'
  import { exportOcrText, type OcrExportFormat } from '$lib/ocr-export'
  import type { Asset } from '@entropia/store'
  import type { AssetOcrState } from '$lib/ocr'
  import type { AssetTranscriptionState } from '$lib/transcription'
  import OcrRichText from '../components/OcrRichText.svelte'
  import {
    clearHighlight,
    highlightCitationRange,
    highlightLabeledRanges,
  } from '$lib/highlight-fragment'
  import type { LabeledRange } from '$lib/relation-occurrences'
  import { onDestroy, tick } from 'svelte'

  let leftPanelTab = $state<'document' | 'text'>('document')
  let currentAssetId = $state<string | null>(null)
  // A hidden PDF still starts PDF.js. Keep it mounted once opened to retain zoom and scroll.
  let documentOpened = $state(false)
  let downloadMenuOpen = $state(false)
  let copyFeedback = $state<'idle' | 'success' | 'error'>('idle')
  let exportingFormat = $state<OcrExportFormat | null>(null)
  let exportError = $state(false)
  // Where the last export went. The save dialog closes and the file is written
  // elsewhere, so this stays visible until dismissed.
  let exportSavedPath = $state<string | null>(null)
  let feedbackTimer: ReturnType<typeof setTimeout> | undefined
  let exportIdentityGeneration = 0
  let copyGeneration = 0
  let currentExportIdentity: string | null = null

  let {
    selectedAsset,
    viewerSrc,
    viewerType,
    annotations,
    layoutRegions,
    showLayoutOverlay,
    hoveredLayoutRegionId,
    selectedLayoutRegionId,
    editableLayoutRegionId = null,
    layoutReferenceWidth,
    layoutReferenceHeight,
    selectedAnnotationId,
    annotationTool,
    annotationColor,
    editTool,
    canUndo,
    canRedo,
    viewerPage,
    annotationSaveError,
    editError = null,
    ocrProcessing,
    ocrState,
    ocrEditedText,
    citationRange = null,
    citationSeconds = null,
    occurrenceActive = false,
    sourcePending = false,
    sourceError = false,
    occurrenceRanges = [],
    transcriptionState,
    transcriptionEditedText,
    documentViewerLabels,
    annotationToolbarLabels,
    translate,
    onAnnotationsChange,
    onSelectedAnnotationIdChange,
    onAnnotationToolChange,
    onAnnotationColorChange,
    onLayoutRegionHoverChange,
    onLayoutRegionSelect,
    onLayoutRegionGeometryChange = () => {},
    onEditSelect,
    onEditToolChange,
    onRotateLeft,
    onRotateRight,
    onFineRotateCommit,
    onPreprocess,
    preprocessDisabled = false,
    onUnwarp,
    unwarping = false,
    preprocessNotice = null,
    onDismissPreprocessNotice,
    onUndo,
    onRedo,
    onDuplicateAsset,
    duplicateAssetDisabled,
    canRestoreOriginalOcr,
    restoringOriginalOcr,
    onRestoreOriginalOcr,
    onPageChange,
    onDimensionsChange,
    textNotice,
  }: {
    selectedAsset: Asset | null
    viewerSrc: string
    viewerType: ViewerType
    annotations: ViewerAnnotation[]
    layoutRegions: ViewerLayoutRegion[]
    showLayoutOverlay: boolean
    hoveredLayoutRegionId: string | null
    selectedLayoutRegionId: string | null
    editableLayoutRegionId?: string | null
    layoutReferenceWidth: number
    layoutReferenceHeight: number
    selectedAnnotationId: string | null
    annotationTool: AnnotationTool
    annotationColor: string
    editTool: EditTool
    canUndo: boolean
    canRedo: boolean
    viewerPage: number
    annotationSaveError: string | null
    editError?: string | null
    ocrState: AssetOcrState | null
    ocrProcessing: boolean
    ocrEditedText: string
    /** The raw citation range to mark when navigation arrives from a citation. */
    citationRange?: { start: number; end: number; text: string } | null
    /** Audio only: the second a chat citation of the transcript starts at. */
    citationSeconds?: number | null
    occurrenceActive?: boolean
    sourcePending?: boolean
    sourceError?: boolean
    occurrenceRanges?: LabeledRange[]
    transcriptionState: AssetTranscriptionState | null
    transcriptionEditedText: string
    documentViewerLabels: DocumentViewerProps['labels']
    annotationToolbarLabels: DocumentViewerProps['annotationToolbarLabels']
    translate: (key: I18nKey, params?: I18nParams) => string
    onAnnotationsChange: (annotations: ViewerAnnotation[]) => void
    onSelectedAnnotationIdChange: (annotationId: string | null) => void
    onAnnotationToolChange: (tool: AnnotationTool) => void
    onAnnotationColorChange: (color: string) => void
    onLayoutRegionHoverChange: (regionId: string | null) => void
    onLayoutRegionSelect: (regionId: string) => void
    onLayoutRegionGeometryChange?: (
      regionId: string,
      box: { x: number; y: number; width: number; height: number }
    ) => void
    onEditSelect: (region: {
      x: number
      y: number
      width: number
      height: number
    }) => void | Promise<void>
    onEditToolChange: (tool: EditTool) => void
    onRotateLeft: () => void | Promise<void>
    onRotateRight: () => void | Promise<void>
    onFineRotateCommit: (degrees: number) => void | Promise<void>
    /** Given only for an image: the viewer offers "Preprocesar" when it is set. */
    onPreprocess?: () => void | Promise<void>
    preprocessDisabled?: boolean
    /** Given only for an image: the viewer offers UVDoc when it is set. */
    onUnwarp?: () => void | Promise<void>
    unwarping?: boolean
    /** One line about the last preprocess: what it applied, or its progress. */
    preprocessNotice?: string | null
    /** Given only when the line can be closed (a result, not the progress). */
    onDismissPreprocessNotice?: () => void
    onUndo: () => void | Promise<void>
    onRedo: () => void | Promise<void>
    onDuplicateAsset: () => void | Promise<void>
    duplicateAssetDisabled: boolean
    canRestoreOriginalOcr: boolean
    restoringOriginalOcr: boolean
    onRestoreOriginalOcr: () => void | Promise<void>
    onPageChange: (page: number, totalPages: number) => void
    onDimensionsChange: (dimensions: { width: number; height: number }) => void
    /** Shown at the top of the extracted-text pane, above the text. */
    textNotice?: Snippet
  } = $props()
  let currentCitationRange = $state.raw<{
    start: number
    end: number
    text: string
  } | null>(null)
  let renderedOcr = $state.raw<{ container: HTMLDivElement; rawText: string } | null>(null)
  let citationSourceText = $state<string | null>(null)
  let citationMarkGeneration = 0
  let transcriptMarkGeneration = 0
  let transcriptEl = $state<HTMLElement | undefined>()
  let occurrenceMarkFailed = $state(false)
  let previousOccurrenceActive = false

  function markPassage(
    container: HTMLElement | null,
    text: string,
    range: { start: number; end: number }
  ) {
    if (!occurrenceActive) {
      clearHighlight(container, 'occurrence-hit')
      return highlightCitationRange(container, text, range)
    }
    clearHighlight(container)
    const marked = highlightLabeledRanges(container, text, [
      { ...range, role: 'passage' },
      ...occurrenceRanges,
    ])
    occurrenceMarkFailed = !marked
    return marked
  }

  $effect(() => {
    if (!citationRange || !occurrenceActive) {
      clearHighlight(renderedOcr?.container ?? null, 'occurrence-hit')
      clearHighlight(transcriptEl ?? null, 'occurrence-hit')
      occurrenceMarkFailed = false
    }
  })

  const enterOnText = $derived(citationRange !== null || occurrenceActive)
  const mountViewer = $derived(
    viewerType !== 'pdf' || (currentAssetId === selectedAsset?.id ? documentOpened : !enterOnText)
  )

  $effect(() => {
    const nextAssetId = selectedAsset?.id ?? null
    const citationArrived = citationRange !== null && citationRange !== currentCitationRange
    const occurrenceArrived = occurrenceActive && !previousOccurrenceActive
    previousOccurrenceActive = occurrenceActive

    if (nextAssetId !== currentAssetId) {
      currentAssetId = nextAssetId
      documentOpened = !enterOnText
      leftPanelTab = enterOnText ? 'text' : 'document'
      downloadMenuOpen = false
      copyFeedback = 'idle'
      copyGeneration += 1
      if (feedbackTimer) {
        clearTimeout(feedbackTimer)
        feedbackTimer = undefined
      }
    } else if (citationArrived || occurrenceArrived) {
      leftPanelTab = 'text'
    }

    if (citationArrived) {
      const arrivedText = selectedAsset?.type === 'audio' ? transcriptionEditedText : ocrEditedText
      citationSourceText = arrivedText.trim() ? arrivedText : null
    } else if (!citationRange) {
      citationSourceText = null
    }
    currentCitationRange = citationRange
  })

  $effect(() => {
    const rendered = renderedOcr
    const range = citationRange
    const sourceText = citationSourceText
    const shouldMark =
      leftPanelTab === 'text' &&
      rendered !== null &&
      range !== null &&
      sourceText !== null &&
      rendered.rawText === sourceText &&
      ocrEditedText === sourceText
    const generation = ++citationMarkGeneration
    if (!shouldMark) return

    void tick().then(() => {
      if (
        generation !== citationMarkGeneration ||
        leftPanelTab !== 'text' ||
        renderedOcr !== rendered ||
        citationRange !== range ||
        citationSourceText !== sourceText ||
        ocrEditedText !== sourceText
      ) {
        return
      }
      markPassage(rendered.container, sourceText, {
        start: range.start,
        end: range.end,
      })
    })
  })

  // The same mark for a transcript: it is plain text, so what is rendered is
  // the raw string the offsets were computed over. Like the OCR pane, the range
  // is bound to the text present when the citation arrived — a transcript that
  // changed afterwards no longer says what was cited, so it is left unmarked.
  $effect(() => {
    const container = transcriptEl
    const range = citationRange
    const text = transcriptionEditedText
    if (selectedAsset?.type !== 'audio' || range === null || !text.trim()) return
    if (citationSourceText === null) {
      citationSourceText = text
      return
    }
    const sourceText = citationSourceText
    const shouldMark = leftPanelTab === 'text' && container !== undefined && text === sourceText
    const generation = ++transcriptMarkGeneration
    if (!shouldMark) return

    void tick().then(() => {
      if (
        generation !== transcriptMarkGeneration ||
        leftPanelTab !== 'text' ||
        citationRange !== range ||
        transcriptionEditedText !== sourceText
      ) {
        return
      }
      markPassage(container, sourceText, { start: range.start, end: range.end })
    })
  })

  $effect(() => {
    const nextExportIdentity = selectedAsset
      ? JSON.stringify({
          id: selectedAsset.id,
          path: selectedAsset.path,
          type: selectedAsset.type,
          viewerSrc,
          sourceText: ocrEditedText,
          viewerType,
          referenceWidth: layoutReferenceWidth,
          referenceHeight: layoutReferenceHeight,
        })
      : null

    if (nextExportIdentity !== currentExportIdentity) {
      currentExportIdentity = nextExportIdentity
      downloadMenuOpen = false
      copyFeedback = 'idle'
      copyGeneration += 1
      if (feedbackTimer) {
        clearTimeout(feedbackTimer)
        feedbackTimer = undefined
      }
      exportError = false
      exportSavedPath = null
      exportIdentityGeneration += 1
    }
  })

  async function loadAudioFallbackBlob(nativePath: string): Promise<Blob> {
    return loadAudioPreviewBlob(nativePath)
  }

  function showCopyFeedback(next: 'success' | 'error') {
    copyFeedback = next
    if (feedbackTimer) clearTimeout(feedbackTimer)
    feedbackTimer = setTimeout(() => {
      copyFeedback = 'idle'
      feedbackTimer = undefined
    }, 2200)
  }

  async function handleCopyExtractedText() {
    if (!selectedAsset || selectedAsset.type === 'audio') return

    const assetId = selectedAsset.id
    const generation = ++copyGeneration

    try {
      await navigator.clipboard.writeText(ocrEditedText)
      if (generation === copyGeneration && assetId === currentAssetId) {
        showCopyFeedback('success')
      }
    } catch {
      if (generation === copyGeneration && assetId === currentAssetId) {
        showCopyFeedback('error')
      }
    }
  }

  const exportMenuItems = $derived<ToolbarMenuItem[]>(
    (
      [
        ['markdown', 'item.exportExtractedTextMarkdown'],
        ['pdf', 'item.exportExtractedTextPdf'],
        ['docx', 'item.exportExtractedTextDocx'],
      ] as const
    ).map(([format, label]) => ({
      id: format,
      label: translate(label),
      disabled: restoringOriginalOcr || exportingFormat !== null,
      onselect: () => void handleExport(format),
    }))
  )

  function buildOcrExportFilename(path: string, format: OcrExportFormat): string {
    const stem = buildExportDefaultName(path)
    const suffix = stem.endsWith('-texto-extraido') ? '' : '-texto-extraido'
    const extension = format === 'markdown' ? 'md' : format
    return `${stem}${suffix}.${extension}`
  }

  async function handleExport(format: OcrExportFormat) {
    const asset = selectedAsset
    const source = ocrEditedText
    const generation = exportIdentityGeneration
    if (!asset || asset.type === 'audio' || !source.trim() || exportingFormat) return

    exportingFormat = format
    exportError = false
    exportSavedPath = null
    downloadMenuOpen = false

    try {
      const savedPath = await exportOcrText(
        {
          source,
          assetUrl: viewerSrc,
          sourceType: viewerType === 'pdf' ? 'pdf' : 'image',
          referenceWidth: layoutReferenceWidth,
          referenceHeight: layoutReferenceHeight,
        },
        format,
        buildOcrExportFilename(asset.path, format)
      )
      if (savedPath && generation === exportIdentityGeneration) exportSavedPath = savedPath
    } catch {
      if (generation === exportIdentityGeneration) exportError = true
    } finally {
      exportingFormat = null
    }
  }

  onDestroy(() => {
    if (feedbackTimer) clearTimeout(feedbackTimer)
  })
</script>

{#if selectedAsset}
  <TabList class="left-panel-tabs" aria-label={translate('item.assetPanel')}>
    <TabButton
      id="left-panel-tab-document"
      active={leftPanelTab === 'document'}
      class="left-panel-tab"
      aria-controls="left-panel-document"
      onclick={() => {
        documentOpened = true
        leftPanelTab = 'document'
        downloadMenuOpen = false
      }}
    >
      {translate('item.documentTab')}
    </TabButton>
    <TabButton
      id="left-panel-tab-text"
      active={leftPanelTab === 'text'}
      class="left-panel-tab"
      aria-controls="left-panel-text"
      onclick={() => {
        leftPanelTab = 'text'
      }}
    >
      {translate('item.extractedTextTab')}
    </TabButton>
  </TabList>

  <div class="left-panel-content">
    <div
      id="left-panel-document"
      role="tabpanel"
      aria-labelledby="left-panel-tab-document"
      class={[
        'left-panel-pane left-panel-pane--document',
        { 'is-hidden': leftPanelTab !== 'document' },
      ]}
    >
      <div class="left-panel-viewer">
        {#if mountViewer}
          <DocumentViewer
            path={selectedAsset.path}
            assetUrl={viewerSrc}
            type={viewerType}
            {annotations}
            {layoutRegions}
            {showLayoutOverlay}
            {hoveredLayoutRegionId}
            {selectedLayoutRegionId}
            {editableLayoutRegionId}
            {layoutReferenceWidth}
            {layoutReferenceHeight}
            {selectedAnnotationId}
            {annotationTool}
            {annotationColor}
            {editTool}
            {canUndo}
            {canRedo}
            currentPage={viewerPage}
            {onAnnotationsChange}
            {onSelectedAnnotationIdChange}
            {onAnnotationToolChange}
            {onAnnotationColorChange}
            {onLayoutRegionHoverChange}
            {onLayoutRegionSelect}
            {onLayoutRegionGeometryChange}
            {onEditSelect}
            {onEditToolChange}
            {onRotateLeft}
            {onRotateRight}
            {onFineRotateCommit}
            {onPreprocess}
            {preprocessDisabled}
            {onUnwarp}
            {unwarping}
            {onUndo}
            {onRedo}
            {onDuplicateAsset}
            {duplicateAssetDisabled}
            {onPageChange}
            {onDimensionsChange}
            audioFallbackBlobLoader={loadAudioFallbackBlob}
            audioStartAtSeconds={citationSeconds}
            labels={documentViewerLabels}
            {annotationToolbarLabels}
          />
        {/if}
        <!-- An overlay on the viewer, never a row item: its text would take width
             from the viewer and push the toolbar column sideways. -->
        {#if preprocessNotice}
          <div class="preprocess-toast" role="status" aria-live="polite">
            <p class="preprocess-toast__text">{preprocessNotice}</p>
            {#if onDismissPreprocessNotice}
              <IconButton
                size="sm"
                variant="ghost"
                label={translate('item.preprocess.dismiss')}
                title={translate('item.preprocess.dismiss')}
                onclick={onDismissPreprocessNotice}
              >
                <ActionIcon name="close" size={14} />
              </IconButton>
            {/if}
          </div>
        {/if}
      </div>

      {#if annotationSaveError}
        <p class="error">{annotationSaveError}</p>
      {/if}
      {#if editError}
        <p class="error" role="alert">{editError}</p>
      {/if}
    </div>

    <div
      id="left-panel-text"
      role="tabpanel"
      aria-labelledby="left-panel-tab-text"
      class={['left-panel-pane left-panel-pane--text', { 'is-hidden': leftPanelTab !== 'text' }]}
      hidden={leftPanelTab !== 'text'}
    >
      {@render textNotice?.()}
      {#if occurrenceActive && occurrenceMarkFailed}
        <p role="status">{translate('occurrence.none')}</p>
      {/if}
      {#if (sourcePending || sourceError) && !(selectedAsset.type === 'audio' ? transcriptionEditedText : ocrEditedText).trim()}
        <p role="status">
          {translate(sourceError ? 'item.error.generic' : 'item.similarAssetPreview.loadingText')}
        </p>
      {:else if selectedAsset.type !== 'audio'}
        <section class="left-text-panel-section">
          <div class="left-text-panel-card">
            {#if ocrEditedText.trim() || canRestoreOriginalOcr}
              <div class="left-text-panel-meta">
                {#if ocrEditedText.trim()}
                  <div class="left-text-panel-meta__details">
                    <span>{translate('item.extractedText')}</span>
                    <span class="ocr-meta">
                      via {ocrState?.method ?? translate('item.ocrMethodUnknown')} · {translate(
                        'item.characters',
                        { count: ocrEditedText.length }
                      )}
                    </span>
                  </div>
                {/if}

                <div class="left-text-panel-actions" aria-live="polite">
                  <IconButton
                    size="sm"
                    variant="ghost"
                    label={translate('item.restoreOriginalOcrAria')}
                    title={translate(
                      restoringOriginalOcr
                        ? 'item.restoreOriginalOcrWorking'
                        : canRestoreOriginalOcr
                          ? 'item.restoreOriginalOcr'
                          : 'item.restoreOriginalOcrUnavailable'
                    )}
                    disabled={!canRestoreOriginalOcr ||
                      ocrProcessing ||
                      restoringOriginalOcr ||
                      exportingFormat !== null}
                    onclick={() => void onRestoreOriginalOcr()}
                  >
                    <ActionIcon name="undo" size={14} />
                  </IconButton>

                  {#if ocrEditedText.trim()}
                    <IconButton
                      size="sm"
                      variant="ghost"
                      label={translate('item.copyExtractedTextAria')}
                      title={translate('item.copyExtractedText')}
                      disabled={restoringOriginalOcr || exportingFormat !== null}
                      onclick={() => void handleCopyExtractedText()}
                    >
                      <ActionIcon name="copy" size={14} />
                    </IconButton>

                    <ToolbarMenu
                      label={translate('item.downloadExtractedTextMenu')}
                      items={exportMenuItems}
                      align="end"
                      bind:open={downloadMenuOpen}
                    >
                      {#snippet trigger(props, { open })}
                        <IconButton
                          {...props}
                          size="sm"
                          variant="ghost"
                          label={translate('item.downloadExtractedTextAria')}
                          title={translate('item.downloadExtractedText')}
                          active={open}
                          disabled={restoringOriginalOcr || exportingFormat !== null}
                        >
                          <ActionIcon name="download" size={14} />
                        </IconButton>
                      {/snippet}
                    </ToolbarMenu>

                    {#if copyFeedback !== 'idle'}
                      <span class="sr-only" role="status">
                        {translate(
                          copyFeedback === 'success'
                            ? 'item.copyExtractedTextSuccess'
                            : 'item.copyExtractedTextError'
                        )}
                      </span>
                    {/if}

                    {#if exportingFormat !== null}
                      <span class="sr-only" role="status">
                        {translate('item.exportExtractedTextWorking')}
                      </span>
                    {/if}
                  {/if}
                </div>
              </div>
            {/if}
            {#if exportError || exportSavedPath}
              <div class="left-text-panel-notice">
                {#if exportError}
                  <p class="left-text-panel-notice__error" role="alert">
                    {translate('item.exportExtractedTextError')}
                  </p>
                {:else}
                  <p class="left-text-panel-notice__saved" role="status">
                    {translate('item.exportExtractedTextSaved', { path: exportSavedPath ?? '' })}
                  </p>
                {/if}
                <IconButton
                  size="sm"
                  variant="ghost"
                  label={translate('item.exportExtractedTextDismiss')}
                  title={translate('item.exportExtractedTextDismiss')}
                  onclick={() => {
                    exportError = false
                    exportSavedPath = null
                  }}
                >
                  <ActionIcon name="close" size={14} />
                </IconButton>
              </div>
            {/if}
            {#if ocrEditedText.trim()}
              <div class="left-text-panel-body">
                <!-- Citation offsets refer to the raw extraction. The marker maps
                     them onto this rendered DOM without flattening its structure. -->
                <OcrRichText
                  text={ocrEditedText}
                  assetUrl={viewerSrc}
                  sourceType={viewerType === 'pdf' ? 'pdf' : 'image'}
                  referenceWidth={layoutReferenceWidth}
                  referenceHeight={layoutReferenceHeight}
                  onrendered={(container) => {
                    renderedOcr = { container, rawText: ocrEditedText }
                    if (citationRange && citationSourceText === null) {
                      citationSourceText = ocrEditedText
                    }
                  }}
                />
              </div>
            {:else}
              <p class="empty-text">{translate('item.noExtractedText')}</p>
            {/if}
          </div>
        </section>
      {:else}
        <section class="left-text-panel-section">
          <div class="left-text-panel-card">
            {#if transcriptionEditedText.trim()}
              <div class="left-text-panel-meta">
                <span>{translate('item.transcription')}</span>
                <span class="ocr-meta">
                  {#if transcriptionState?.language}{transcriptionState.language} &middot;
                  {/if}{translate('item.characters', { count: transcriptionEditedText.length })}
                  {#if transcriptionState?.durationMs}
                    &middot; {translate('item.audioDurationSeconds', {
                      count: Math.round(transcriptionState.durationMs / 1000),
                    })}{/if}
                </span>
              </div>
              <div class="left-text-panel-body left-text-panel-body--plain">
                <!-- Keyed so a text change replaces the node: a mark splits the
                     text node, and Svelte must not patch a node it no longer owns. -->
                {#key transcriptionEditedText}<span bind:this={transcriptEl}>
                    {transcriptionEditedText}
                  </span>{/key}
              </div>
            {:else}
              <p class="empty-text">{translate('item.noExtractedText')}</p>
            {/if}
          </div>
        </section>
      {/if}
    </div>
  </div>
{:else}
  <div class="empty-viewer">
    <p>{translate('item.noAssets')}</p>
  </div>
{/if}

<style>
  :global(.left-panel-tabs) {
    display: flex;
    width: 100%;
    flex-shrink: 0;
  }

  :global(.left-panel-tab) {
    flex: 1;
    min-width: 0;
  }

  .left-panel-content {
    position: relative;
    display: flex;
    flex-direction: column;
    min-height: 0;
    flex: 1;
    overflow: hidden;
  }

  .left-panel-pane {
    min-height: 0;
  }

  .left-panel-pane--document {
    display: flex;
    flex: 1;
    min-height: 0;
  }

  /* The viewer fills its height (100%) on its own; this box gives it the
     pane's free width and a stretched, definite height to fill. */
  .left-panel-viewer {
    position: relative;
    flex: 1;
    min-width: 0;
    min-height: 0;
  }

  .left-panel-pane--text {
    display: flex;
    flex-direction: column;
    flex: 1;
    min-height: 0;
    overflow: hidden;
    padding: 0 var(--space-2);
  }

  .left-panel-pane.is-hidden {
    display: none;
  }

  .left-text-panel-section {
    display: flex;
    flex-direction: column;
    flex: 1 1 auto;
    min-height: 0;
    overflow: hidden;
  }

  .left-text-panel-card {
    display: flex;
    flex: 1 1 auto;
    flex-direction: column;
    min-height: 0;
    overflow: hidden;
    gap: var(--space-3);
    padding: var(--space-3);
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-surface);
    background: var(--surface-panel);
    box-shadow: var(--shadow-highlight);
  }

  .left-text-panel-meta {
    position: relative;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-2);
    flex: 0 0 auto;
    min-width: 0;
    font-size: var(--font-size-sm);
    color: var(--color-text-secondary);
  }

  .left-text-panel-meta__details {
    display: flex;
    min-width: 0;
    align-items: baseline;
    gap: var(--space-2);
    overflow: hidden;
  }

  .left-text-panel-meta__details > :first-child {
    flex: 0 0 auto;
  }

  .left-text-panel-meta__details .ocr-meta {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .left-text-panel-actions {
    position: relative;
    display: inline-flex;
    flex: 0 0 auto;
    align-items: center;
    gap: var(--space-1);
  }

  .left-text-panel-notice {
    display: flex;
    flex: 0 0 auto;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-2);
    min-width: 0;
  }

  .left-text-panel-notice__saved,
  .left-text-panel-notice__error {
    margin: 0;
    min-width: 0;
    font-size: var(--font-size-xs);
    line-height: var(--line-height-base);
  }

  .left-text-panel-notice__saved {
    color: var(--color-text-muted);
    overflow-wrap: anywhere;
  }

  .left-text-panel-notice__error {
    color: var(--color-danger);
  }

  .sr-only {
    position: absolute;
    width: 1px;
    height: 1px;
    padding: 0;
    margin: -1px;
    overflow: hidden;
    clip: rect(0, 0, 0, 0);
    clip-path: inset(50%);
    white-space: nowrap;
    border: 0;
  }

  .left-text-panel-body {
    flex: 1 1 auto;
    min-height: 0;
    overflow-x: hidden;
    overflow-y: auto;
    padding: var(--space-3);
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-md);
    background: var(--surface-input);
    color: var(--color-text-primary);
    font-size: var(--font-size-sm);
    line-height: var(--line-height-reading);
    word-break: break-word;
  }

  .left-text-panel-body--plain {
    white-space: pre-wrap;
  }

  .empty-viewer {
    display: flex;
    align-items: center;
    justify-content: center;
    min-height: 300px;
    color: var(--color-text-secondary);
    border: 1px dashed var(--color-hairline);
    border-radius: var(--radius-md);
  }

  .empty-text {
    color: var(--color-text-secondary);
    font-size: var(--font-size-sm);
  }

  .error {
    color: var(--color-danger);
  }

  /* Floats over the bottom of the viewer: out of flow, so it never changes the
     width of the toolbar column or moves it. */
  .preprocess-toast {
    position: absolute;
    left: 50%;
    bottom: var(--space-4);
    z-index: var(--z-sticky);
    transform: translateX(-50%);
    display: flex;
    align-items: center;
    gap: var(--space-1);
    box-sizing: border-box;
    max-width: calc(100% - var(--space-8));
    padding: var(--space-1) var(--space-2) var(--space-1) var(--space-3);
    color: var(--color-text-primary);
    font-size: var(--font-size-sm);
    background: var(--color-surface-raised);
    border: 1px solid var(--color-hairline);
    border-radius: var(--radius-md);
    box-shadow: var(--shadow-md);
  }

  .preprocess-toast__text {
    margin: 0;
    min-width: 0;
    overflow-wrap: anywhere;
  }

  /* The fragment a citation led here to. Marked rather than selected: a
     selection would vanish the moment the reader clicks anything. */
  :global(.left-text-panel-body mark.citation-hit) {
    border-radius: var(--radius-xs);
    background: var(--color-warning-soft);
    box-shadow: inset 0 -2px 0 var(--color-warning);
    color: inherit;
  }

  :global(.left-text-panel-body mark.occurrence-hit) {
    color: inherit;
    background: var(--color-warning-soft);
  }
  :global(.left-text-panel-body mark.occurrence-subject) {
    border-bottom: 3px solid var(--color-accent);
  }
  :global(.left-text-panel-body mark.occurrence-predicate) {
    border-bottom: 3px solid var(--color-warning);
  }
  :global(.left-text-panel-body mark.occurrence-object) {
    border-bottom: 3px solid var(--color-success);
  }
  /* Colour says the part, the line says how literal it is: a dotted line is a
     part the model rebuilt from this sentence rather than read as written. */
  :global(.left-text-panel-body mark.occurrence-reconstructed) {
    border-bottom-style: dotted;
  }

  .ocr-meta {
    font-size: var(--font-size-xs);
    color: var(--color-text-muted);
  }
</style>
