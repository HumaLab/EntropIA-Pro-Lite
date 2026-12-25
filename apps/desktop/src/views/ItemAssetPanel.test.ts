import { fireEvent, render, screen, waitFor, within } from '@testing-library/svelte'
import { tick } from 'svelte'
import type { Asset } from '@entropia/store'
import type { ViewerType } from '@entropia/ui'
import type { AssetOcrState } from '$lib/ocr'
import type { AssetTranscriptionState } from '$lib/transcription'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import MockItemAssetPanelDocumentViewer from './__mocks__/MockItemAssetPanelDocumentViewer.svelte'
import MockOcrRichText from './__mocks__/MockOcrRichText.svelte'
import ItemAssetPanel from './ItemAssetPanel.svelte'
import itemAssetPanelSource from './ItemAssetPanel.svelte?raw'
import { buildExportDefaultName, getAssetPathLabel } from '$lib/item-metadata'
import { clearHighlight } from '$lib/highlight-fragment'

const {
  clipboardWriteTextMock,
  exportOcrTextMock,
  highlightCitationRangeMock,
  highlightLabeledRangesMock,
} = vi.hoisted(() => ({
  clipboardWriteTextMock: vi.fn<(value: string) => Promise<void>>(),
  exportOcrTextMock: vi.fn(),
  highlightCitationRangeMock: vi.fn(),
  highlightLabeledRangesMock: vi.fn(() => true),
}))

vi.mock('$lib/ocr-export', () => ({
  exportOcrText: exportOcrTextMock,
}))

vi.mock('$lib/highlight-fragment', () => ({
  highlightCitationRange: highlightCitationRangeMock,
  highlightLabeledRanges: highlightLabeledRangesMock,
  clearHighlight: vi.fn(),
}))

vi.mock('../components/OcrRichText.svelte', () => ({
  default: MockOcrRichText,
}))

vi.mock('@entropia/ui', async () => {
  const actual = await vi.importActual<typeof import('@entropia/ui')>('@entropia/ui')
  return {
    ...actual,
    DocumentViewer: MockItemAssetPanelDocumentViewer,
  }
})

const source = '# Fuente\n\n<div>HTML</div>\n\n![](page=0,bbox=[1,2,3,4])\n'

type MakePropsOptions = {
  selectedAsset?: Partial<Asset> | null
  viewerSrc?: string
  viewerType?: ViewerType
  layoutReferenceWidth?: number
  layoutReferenceHeight?: number
  ocrEditedText?: string
  citationRange?: { start: number; end: number; text: string } | null
  citationSeconds?: number | null
  ocrState?: AssetOcrState
  transcriptionState?: AssetTranscriptionState | null
  transcriptionEditedText?: string
  canRestoreOriginalOcr?: boolean
  restoringOriginalOcr?: boolean
  ocrProcessing?: boolean
}

function makeProps({
  selectedAsset: selectedAssetOverride,
  viewerSrc = 'asset://scan',
  viewerType = 'image',
  layoutReferenceWidth = 100,
  layoutReferenceHeight = 100,
  ocrEditedText = source,
  citationRange = null,
  citationSeconds = null,
  ocrState = { status: 'done', progress: 100, method: 'glm_ocr' },
  transcriptionState = null,
  transcriptionEditedText = '',
  canRestoreOriginalOcr = false,
  restoringOriginalOcr = false,
  ocrProcessing = false,
}: MakePropsOptions = {}) {
  const selectedAsset =
    selectedAssetOverride === null
      ? null
      : ({
          id: 'asset-1',
          type: 'image',
          path: '/imports/11111111-1111-4111-8111-111111111111_scan.ext',
          ...selectedAssetOverride,
        } as Asset)

  return {
    selectedAsset,
    viewerSrc,
    viewerType,
    annotations: [],
    layoutRegions: [],
    showLayoutOverlay: false,
    hoveredLayoutRegionId: null,
    selectedLayoutRegionId: null,
    layoutReferenceWidth,
    layoutReferenceHeight,
    selectedAnnotationId: null,
    annotationTool: 'select' as const,
    annotationColor: '#ff0000',
    editTool: 'none' as const,
    canUndo: false,
    canRedo: false,
    viewerPage: 0,
    annotationSaveError: null,
    ocrState,
    ocrEditedText,
    citationRange,
    citationSeconds,
    transcriptionState,
    transcriptionEditedText,
    documentViewerLabels: {} as never,
    annotationToolbarLabels: {} as never,
    translate: (key: string, params?: Record<string, string | number>) =>
      params?.count !== undefined
        ? `${key}:${params.count}`
        : params?.path !== undefined
          ? `${key}:${params.path}`
          : key,
    onAnnotationsChange: vi.fn(),
    onSelectedAnnotationIdChange: vi.fn(),
    onAnnotationToolChange: vi.fn(),
    onAnnotationColorChange: vi.fn(),
    onLayoutRegionHoverChange: vi.fn(),
    onLayoutRegionSelect: vi.fn(),
    onEditSelect: vi.fn(),
    onEditToolChange: vi.fn(),
    onRotateLeft: vi.fn(),
    onRotateRight: vi.fn(),
    onFineRotateCommit: vi.fn(),
    onUndo: vi.fn(),
    onRedo: vi.fn(),
    onDuplicateAsset: vi.fn(),
    duplicateAssetDisabled: false,
    canRestoreOriginalOcr,
    restoringOriginalOcr,
    ocrProcessing,
    onRestoreOriginalOcr: vi.fn(),
    onPageChange: vi.fn(),
    onDimensionsChange: vi.fn(),
  }
}

async function openExtractedTextTab() {
  await fireEvent.click(screen.getByRole('tab', { name: 'item.extractedTextTab' }))
}

beforeEach(() => {
  Object.defineProperty(navigator, 'clipboard', {
    configurable: true,
    value: { writeText: clipboardWriteTextMock },
  })
  clipboardWriteTextMock.mockReset().mockResolvedValue(undefined)
  exportOcrTextMock.mockReset().mockResolvedValue('/exports/scan-texto-extraido.md')
  highlightCitationRangeMock.mockReset()
})

afterEach(() => {
  vi.clearAllMocks()
})

describe('ItemAssetPanel', () => {
  it('defers a passage PDF until Documento and keeps the opened viewer across tabs', async () => {
    const props = {
      ...makeProps({ selectedAsset: { type: 'pdf', path: '338.pdf' }, viewerType: 'pdf' }),
      occurrenceActive: true,
    }
    const { rerender } = render(ItemAssetPanel, props)
    const viewer = () => screen.queryByTestId('mock-item-asset-panel-document-viewer')
    expect(screen.getByRole('tab', { name: 'item.extractedTextTab' })).toHaveAttribute(
      'aria-selected',
      'true'
    )
    expect(viewer()).toBeNull()
    await fireEvent.click(screen.getByRole('tab', { name: 'item.documentTab' }))
    const opened = viewer()
    expect(opened).toHaveAttribute('data-path', '338.pdf')
    await openExtractedTextTab()
    expect(viewer()).toBe(opened)
    await fireEvent.click(screen.getByRole('tab', { name: 'item.documentTab' }))
    expect(viewer()).toBe(opened)
    await rerender({
      ...props,
      selectedAsset: { ...props.selectedAsset!, id: 'page-339', path: '339.pdf' },
    })
    expect(viewer()).toBeNull()
    await rerender({
      ...props,
      occurrenceActive: false,
      selectedAsset: { ...props.selectedAsset!, id: 'page-340', path: '340.pdf' },
    })
    expect(viewer()).toHaveAttribute('data-path', '340.pdf')
    const reading = viewer()
    await rerender({
      ...props,
      occurrenceActive: false,
      selectedAsset: { ...props.selectedAsset!, id: 'page-342', path: '342.pdf' },
    })
    expect(viewer()).toBe(reading)
    expect(viewer()).toHaveAttribute('data-path', '342.pdf')
    await rerender({
      ...props,
      occurrenceActive: false,
      selectedAsset: { ...props.selectedAsset!, id: 'page-341', path: '341.pdf' },
      citationRange: { start: 0, end: 6, text: 'Fuente' },
    })
    expect(viewer()).toBeNull()
  })

  it('uses labeled ranges on the citation path and opens text even for an unlocated occurrence', async () => {
    const ranges = [{ start: 0, end: 4, role: 'subject' as const }]
    const props = {
      ...makeProps({
        ocrEditedText: 'José visita Lima',
        citationRange: { start: 0, end: 16, text: 'José visita Lima' },
      }),
      occurrenceActive: true,
      occurrenceRanges: ranges,
    }
    const { rerender } = render(ItemAssetPanel, props)
    await waitFor(() =>
      expect(highlightLabeledRangesMock).toHaveBeenCalledWith(
        expect.anything(),
        'José visita Lima',
        [{ start: 0, end: 16, role: 'passage' }, ...ranges]
      )
    )
    expect(highlightCitationRangeMock).not.toHaveBeenCalled()
    await rerender({
      ...props,
      selectedAsset: { ...props.selectedAsset!, id: 'asset-2' },
      citationRange: null,
    })
    expect(screen.getByRole('tab', { name: 'item.extractedTextTab' })).toHaveAttribute(
      'aria-selected',
      'true'
    )
  })

  it('opens text when an unlocated occurrence arrives on the already selected asset', async () => {
    const props = makeProps()
    const { rerender } = render(ItemAssetPanel, props)
    expect(screen.getByRole('tab', { name: 'item.documentTab' })).toHaveAttribute(
      'aria-selected',
      'true'
    )
    await rerender({ ...props, occurrenceActive: true })
    expect(screen.getByRole('tab', { name: 'item.extractedTextTab' })).toHaveAttribute(
      'aria-selected',
      'true'
    )
    await fireEvent.click(screen.getByRole('tab', { name: 'item.documentTab' }))
    await rerender({ ...props, occurrenceActive: true })
    expect(screen.getByRole('tab', { name: 'item.documentTab' })).toHaveAttribute(
      'aria-selected',
      'true'
    )
  })

  it('clears occurrence marks before displaying a later RAG citation', async () => {
    const props = {
      ...makeProps({
        ocrEditedText: 'José visita Lima',
        citationRange: { start: 0, end: 4, text: 'José' },
      }),
      occurrenceActive: true,
    }
    const { rerender } = render(ItemAssetPanel, props)
    await waitFor(() => expect(highlightLabeledRangesMock).toHaveBeenCalled())
    vi.mocked(clearHighlight).mockClear()
    await rerender({
      ...props,
      occurrenceActive: false,
      citationRange: { start: 12, end: 16, text: 'Lima' },
    })
    await waitFor(() => {
      expect(highlightCitationRangeMock).toHaveBeenCalledWith(
        expect.anything(),
        'José visita Lima',
        { start: 12, end: 16 }
      )
      expect(clearHighlight).toHaveBeenCalledWith(expect.anything(), 'occurrence-hit')
    })
  })

  it('opens extracted text immediately for an initial citation', async () => {
    render(ItemAssetPanel, makeProps({ citationRange: { start: 0, end: 6, text: 'Fuente' } }))

    await waitFor(() => {
      expect(screen.getByRole('tab', { name: 'item.extractedTextTab' })).toHaveAttribute(
        'aria-selected',
        'true'
      )
    })
  })

  it('respects a manual switch to document after citation arrival', async () => {
    const props = makeProps({ citationRange: { start: 0, end: 6, text: 'Fuente' } })
    const { rerender } = render(ItemAssetPanel, props)
    await waitFor(() => {
      expect(screen.getByRole('tab', { name: 'item.extractedTextTab' })).toHaveAttribute(
        'aria-selected',
        'true'
      )
    })

    await fireEvent.click(screen.getByRole('tab', { name: 'item.documentTab' }))
    await rerender(props)

    expect(screen.getByRole('tab', { name: 'item.documentTab' })).toHaveAttribute(
      'aria-selected',
      'true'
    )
  })

  it('reopens extracted text and marks only after the pane is visible', async () => {
    const rawText = 'Primero segundo'
    const firstRange = { start: 0, end: 7, text: 'Primero' }
    const props = makeProps({ ocrEditedText: rawText, citationRange: firstRange })
    const { rerender } = render(ItemAssetPanel, props)
    await waitFor(() => {
      expect(highlightCitationRangeMock).toHaveBeenCalledWith(expect.anything(), rawText, {
        start: 0,
        end: 7,
      })
    })
    await fireEvent.click(screen.getByRole('tab', { name: 'item.documentTab' }))
    highlightCitationRangeMock.mockClear()

    highlightCitationRangeMock.mockImplementationOnce((container: HTMLElement) => {
      expect(container.closest('[role="tabpanel"]')).not.toHaveAttribute('hidden')
      return true
    })
    await rerender({
      ...props,
      citationRange: { start: 8, end: 15, text: 'segundo' },
    })

    await waitFor(() => {
      expect(screen.getByRole('tab', { name: 'item.extractedTextTab' })).toHaveAttribute(
        'aria-selected',
        'true'
      )
      expect(highlightCitationRangeMock).toHaveBeenCalledWith(expect.anything(), rawText, {
        start: 8,
        end: 15,
      })
    })
  })

  it('binds a citation to its first rendered OCR snapshot', async () => {
    const citationRange = { start: 0, end: 7, text: 'Primero' }
    const props = makeProps({ ocrEditedText: 'Primero segundo', citationRange })
    const { rerender } = render(ItemAssetPanel, props)
    await waitFor(() => {
      expect(highlightCitationRangeMock).toHaveBeenCalledWith(
        expect.anything(),
        'Primero segundo',
        { start: 0, end: 7 }
      )
    })
    highlightCitationRangeMock.mockClear()

    await rerender({ ...props, ocrEditedText: 'Prefijo Primero segundo' })
    await waitFor(() => {
      expect(screen.getByTestId('mock-ocr-rich-text')).toHaveTextContent('Prefijo Primero segundo')
    })
    await tick()
    expect(highlightCitationRangeMock).not.toHaveBeenCalled()

    await rerender({
      ...props,
      ocrEditedText: 'Prefijo Primero segundo',
      citationRange: { start: 8, end: 15, text: 'Primero' },
    })
    await waitFor(() => {
      expect(highlightCitationRangeMock).toHaveBeenCalledWith(
        expect.anything(),
        'Prefijo Primero segundo',
        { start: 8, end: 15 }
      )
    })
  })

  it('captures OCR that renders after the citation arrives', async () => {
    const citationRange = { start: 0, end: 7, text: 'Primero' }
    const props = makeProps({ ocrEditedText: '', citationRange })
    const { rerender } = render(ItemAssetPanel, props)

    expect(highlightCitationRangeMock).not.toHaveBeenCalled()

    await rerender({ ...props, ocrEditedText: 'Primero después' })

    await waitFor(() => {
      expect(highlightCitationRangeMock).toHaveBeenCalledWith(
        expect.anything(),
        'Primero después',
        { start: 0, end: 7 }
      )
    })
  })

  it('marks the cited range in an audio transcript and opens the text tab', async () => {
    const transcript = 'buenas tardes, la huelga empezó en junio'
    const start = transcript.indexOf('la huelga')
    render(
      ItemAssetPanel,
      makeProps({
        selectedAsset: { id: 'asset-audio-1', type: 'audio', path: 'C:/assets/interview.mp3' },
        viewerType: 'audio',
        transcriptionState: { status: 'done', progress: 100, language: 'es', durationMs: 93000 },
        transcriptionEditedText: transcript,
        citationRange: { start, end: start + 9, text: 'la huelga' },
      })
    )

    await waitFor(() => {
      expect(highlightCitationRangeMock).toHaveBeenCalledWith(expect.anything(), transcript, {
        start,
        end: start + 9,
      })
    })
    expect(screen.getByRole('tab', { name: 'item.extractedTextTab' })).toHaveAttribute(
      'aria-selected',
      'true'
    )
    const container = highlightCitationRangeMock.mock.calls[0]![0] as HTMLElement
    expect(container).toHaveTextContent(transcript)
  })

  it('marks a transcript that loads after the citation arrives', async () => {
    const props = makeProps({
      selectedAsset: { id: 'asset-audio-1', type: 'audio', path: 'C:/assets/interview.mp3' },
      viewerType: 'audio',
      transcriptionEditedText: '',
      citationRange: { start: 0, end: 6, text: 'buenas' },
    })
    const { rerender } = render(ItemAssetPanel, props)
    expect(highlightCitationRangeMock).not.toHaveBeenCalled()

    await rerender({ ...props, transcriptionEditedText: 'buenas tardes' })

    await waitFor(() => {
      expect(highlightCitationRangeMock).toHaveBeenCalledWith(expect.anything(), 'buenas tardes', {
        start: 0,
        end: 6,
      })
    })
  })

  it('does not mark a transcript that changed after the citation was bound', async () => {
    const props = makeProps({
      selectedAsset: { id: 'asset-audio-1', type: 'audio', path: 'C:/assets/interview.mp3' },
      viewerType: 'audio',
      transcriptionEditedText: 'buenas tardes',
      citationRange: { start: 0, end: 6, text: 'buenas' },
    })
    const { rerender } = render(ItemAssetPanel, props)
    await waitFor(() => expect(highlightCitationRangeMock).toHaveBeenCalledTimes(1))
    highlightCitationRangeMock.mockClear()

    await rerender({ ...props, transcriptionEditedText: 'Prefijo buenas tardes' })
    await tick()
    await tick()

    expect(highlightCitationRangeMock).not.toHaveBeenCalled()
  })

  it('hands the citation second to the audio viewer', async () => {
    render(
      ItemAssetPanel,
      makeProps({
        selectedAsset: { id: 'asset-audio-1', type: 'audio', path: 'C:/assets/interview.mp3' },
        viewerType: 'audio',
        transcriptionEditedText: 'buenas tardes',
        citationSeconds: 65,
      })
    )

    expect(screen.getByTestId('mock-item-asset-panel-document-viewer')).toHaveAttribute(
      'data-start-at',
      '65'
    )
  })

  it('defaults a normal asset change to document', async () => {
    const { rerender } = render(ItemAssetPanel, makeProps())
    await openExtractedTextTab()

    await rerender(makeProps({ selectedAsset: { id: 'asset-2' } }))

    expect(screen.getByRole('tab', { name: 'item.documentTab' })).toHaveAttribute(
      'aria-selected',
      'true'
    )
  })

  it('keeps actions hidden with the document tab and shows them only in extracted text', async () => {
    render(ItemAssetPanel, makeProps())

    const copy = screen.getByRole('button', { name: 'item.copyExtractedTextAria', hidden: true })
    const download = screen.getByRole('button', {
      name: 'item.downloadExtractedTextAria',
      hidden: true,
    })
    const restore = screen.getByRole('button', {
      name: 'item.restoreOriginalOcrAria',
      hidden: true,
    })
    expect(copy).not.toBeVisible()
    expect(download).not.toBeVisible()
    expect(restore).not.toBeVisible()

    await openExtractedTextTab()

    expect(screen.getByRole('button', { name: 'item.copyExtractedTextAria' })).toBeVisible()
    expect(screen.getByRole('button', { name: 'item.downloadExtractedTextAria' })).toBeVisible()
    expect(screen.getByRole('button', { name: 'item.restoreOriginalOcrAria' })).toBeVisible()
    expect(screen.getByRole('button', { name: 'item.restoreOriginalOcrAria' })).toBeDisabled()
  })

  it('enables original OCR restore only for a durable corrected version', async () => {
    const props = makeProps({ canRestoreOriginalOcr: true })
    const { rerender } = render(ItemAssetPanel, props)
    await openExtractedTextTab()

    const restore = screen.getByRole('button', { name: 'item.restoreOriginalOcrAria' })
    expect(restore).toBeEnabled()
    await fireEvent.click(restore)
    expect(props.onRestoreOriginalOcr).toHaveBeenCalledTimes(1)

    await rerender(
      makeProps({
        canRestoreOriginalOcr: true,
        restoringOriginalOcr: true,
      })
    )
    expect(screen.getByRole('button', { name: 'item.restoreOriginalOcrAria' })).toBeDisabled()
  })

  it('offers exactly three formats and keeps the extracted-text suffix in the default name', async () => {
    render(ItemAssetPanel, makeProps())
    await openExtractedTextTab()
    await fireEvent.click(screen.getByRole('button', { name: 'item.downloadExtractedTextAria' }))

    expect(screen.getAllByRole('menuitem')).toHaveLength(3)
    expect(screen.getByRole('menuitem', { name: 'item.exportExtractedTextMarkdown' })).toBeVisible()
    expect(screen.getByRole('menuitem', { name: 'item.exportExtractedTextPdf' })).toBeVisible()
    expect(screen.getByRole('menuitem', { name: 'item.exportExtractedTextDocx' })).toBeVisible()

    await fireEvent.click(screen.getByRole('menuitem', { name: 'item.exportExtractedTextDocx' }))

    expect(exportOcrTextMock).toHaveBeenCalledWith(
      expect.objectContaining({ source, assetUrl: 'asset://scan', sourceType: 'image' }),
      'docx',
      'scan-texto-extraido.docx'
    )
  })

  it('keeps both actions absent for empty OCR content', async () => {
    render(ItemAssetPanel, makeProps({ ocrEditedText: '   ' }))

    await openExtractedTextTab()
    const textPane = screen.getByRole('tabpanel', { name: 'item.extractedTextTab' })

    expect(
      within(textPane).queryByRole('button', { name: 'item.copyExtractedTextAria' })
    ).not.toBeInTheDocument()
    expect(
      within(textPane).queryByRole('button', { name: 'item.downloadExtractedTextAria' })
    ).not.toBeInTheDocument()
  })

  it('keeps durable OCR restore available when extracted text is empty', async () => {
    const props = makeProps({
      ocrEditedText: ' \n\t ',
      canRestoreOriginalOcr: true,
    })
    render(ItemAssetPanel, props)

    await openExtractedTextTab()
    const textPane = screen.getByRole('tabpanel', { name: 'item.extractedTextTab' })
    const restore = within(textPane).getByRole('button', {
      name: 'item.restoreOriginalOcrAria',
    })

    expect(restore).toBeEnabled()
    expect(
      within(textPane).queryByRole('button', { name: 'item.copyExtractedTextAria' })
    ).not.toBeInTheDocument()
    expect(
      within(textPane).queryByRole('button', { name: 'item.downloadExtractedTextAria' })
    ).not.toBeInTheDocument()
    await fireEvent.click(restore)
    expect(props.onRestoreOriginalOcr).toHaveBeenCalledTimes(1)
  })

  it('atomic_ocr_ui_contract disables Restore only for the asset being processed', async () => {
    const processingProps = makeProps({
      selectedAsset: { id: 'asset-a' },
      canRestoreOriginalOcr: true,
      ocrState: { status: 'running', progress: 50, method: 'glm_ocr' },
      ocrProcessing: true,
    })
    const { rerender } = render(ItemAssetPanel, processingProps)
    await openExtractedTextTab()

    const processingRestore = screen.getByRole('button', {
      name: 'item.restoreOriginalOcrAria',
    })
    expect(processingRestore).toBeDisabled()
    await fireEvent.click(processingRestore)
    expect(processingProps.onRestoreOriginalOcr).not.toHaveBeenCalled()

    const otherAssetProps = makeProps({
      selectedAsset: { id: 'asset-b' },
      canRestoreOriginalOcr: true,
      ocrState: { status: 'done', progress: 100, method: 'glm_ocr' },
      ocrProcessing: false,
    })
    await rerender(otherAssetProps)
    await openExtractedTextTab()
    const otherRestore = screen.getByRole('button', {
      name: 'item.restoreOriginalOcrAria',
    })
    expect(otherRestore).toBeEnabled()
    await fireEvent.click(otherRestore)
    expect(otherAssetProps.onRestoreOriginalOcr).toHaveBeenCalledTimes(1)
  })

  it('keeps both actions absent for audio transcription content', async () => {
    render(
      ItemAssetPanel,
      makeProps({
        selectedAsset: {
          id: 'asset-audio-1',
          type: 'audio',
          path: 'C:/assets/interview.mp3',
        },
        viewerType: 'audio',
        transcriptionState: { status: 'done', progress: 100, language: 'es', durationMs: 93000 },
        transcriptionEditedText: 'Transcripción lista',
      })
    )

    await openExtractedTextTab()
    const textPane = screen.getByRole('tabpanel', { name: 'item.extractedTextTab' })

    expect(
      within(textPane).queryByRole('button', { name: 'item.copyExtractedTextAria' })
    ).not.toBeInTheDocument()
    expect(
      within(textPane).queryByRole('button', { name: 'item.downloadExtractedTextAria' })
    ).not.toBeInTheDocument()
  })

  it('copies the exact OCR source string without trimming or rendering it', async () => {
    render(ItemAssetPanel, makeProps())
    await openExtractedTextTab()
    await fireEvent.click(screen.getByRole('button', { name: 'item.copyExtractedTextAria' }))

    expect(clipboardWriteTextMock).toHaveBeenCalledWith(source)
  })

  it('drops pending copy feedback when the selected asset changes', async () => {
    let resolveClipboard!: () => void
    clipboardWriteTextMock.mockReturnValueOnce(
      new Promise<void>((resolve) => {
        resolveClipboard = resolve
      })
    )

    const { rerender } = render(ItemAssetPanel, makeProps())
    await openExtractedTextTab()
    await fireEvent.click(screen.getByRole('button', { name: 'item.copyExtractedTextAria' }))

    await rerender(
      makeProps({
        selectedAsset: {
          id: 'asset-2',
          type: 'image',
          path: 'C:/assets/scan-2.png',
        },
        ocrEditedText: '# Nuevo\n\ncontenido',
      })
    )

    resolveClipboard()

    await waitFor(() => {
      expect(screen.queryByText('item.copyExtractedTextSuccess')).not.toBeInTheDocument()
      expect(screen.queryByText('item.copyExtractedTextError')).not.toBeInTheDocument()
    })
  })

  it('keeps copy feedback screen-reader-only and shows an export failure', async () => {
    render(ItemAssetPanel, makeProps())
    await openExtractedTextTab()

    await fireEvent.click(screen.getByRole('button', { name: 'item.copyExtractedTextAria' }))

    await waitFor(() => {
      expect(screen.getByText('item.copyExtractedTextSuccess')).toHaveClass('sr-only')
    })

    let resolveExport!: (value: string | null) => void
    exportOcrTextMock.mockReturnValueOnce(
      new Promise<string | null>((resolve) => {
        resolveExport = resolve
      })
    )

    await fireEvent.click(screen.getByRole('button', { name: 'item.downloadExtractedTextAria' }))
    await fireEvent.click(screen.getByRole('menuitem', { name: 'item.exportExtractedTextPdf' }))

    expect(screen.getByText('item.exportExtractedTextWorking')).toHaveClass('sr-only')

    resolveExport('/exports/scan-texto-extraido.pdf')

    await waitFor(() => {
      expect(screen.queryByText('item.exportExtractedTextWorking')).not.toBeInTheDocument()
    })

    exportOcrTextMock.mockRejectedValueOnce(new Error('provider unavailable'))

    await fireEvent.click(screen.getByRole('button', { name: 'item.downloadExtractedTextAria' }))
    await fireEvent.click(
      screen.getByRole('menuitem', { name: 'item.exportExtractedTextMarkdown' })
    )

    await waitFor(() => {
      expect(screen.getByRole('alert')).toHaveTextContent('item.exportExtractedTextError')
    })
    expect(screen.getByText('item.exportExtractedTextError')).not.toHaveClass('sr-only')
  })

  // Release 1.8.7 findings: a saved export closed its dialog and said nothing.
  it('says where the export was saved until the notice is closed', async () => {
    exportOcrTextMock.mockResolvedValueOnce('D:/exports/scan-texto-extraido.docx')
    render(ItemAssetPanel, makeProps())
    await openExtractedTextTab()

    await fireEvent.click(screen.getByRole('button', { name: 'item.downloadExtractedTextAria' }))
    await fireEvent.click(screen.getByRole('menuitem', { name: 'item.exportExtractedTextDocx' }))

    const saved = await screen.findByText(
      'item.exportExtractedTextSaved:D:/exports/scan-texto-extraido.docx'
    )
    expect(saved).not.toHaveClass('sr-only')
    expect(saved.closest('[role="status"]')).not.toBeNull()

    await fireEvent.click(screen.getByRole('button', { name: 'item.exportExtractedTextDismiss' }))
    expect(screen.queryByText(/item\.exportExtractedTextSaved/)).not.toBeInTheDocument()
  })

  it('says nothing when the save dialog is cancelled', async () => {
    exportOcrTextMock.mockResolvedValueOnce(null)
    render(ItemAssetPanel, makeProps())
    await openExtractedTextTab()

    await fireEvent.click(screen.getByRole('button', { name: 'item.downloadExtractedTextAria' }))
    await fireEvent.click(screen.getByRole('menuitem', { name: 'item.exportExtractedTextDocx' }))

    await waitFor(() => expect(exportOcrTextMock).toHaveBeenCalled())
    expect(screen.queryByText(/item\.exportExtractedTextSaved/)).not.toBeInTheDocument()
    expect(screen.queryByText('item.exportExtractedTextError')).not.toBeInTheDocument()
  })
  it('closes the download menu when switching tabs and keeps it closed when returning', async () => {
    render(ItemAssetPanel, makeProps())
    await openExtractedTextTab()

    const documentTab = screen.getByRole('tab', { name: 'item.documentTab' })
    const textTab = screen.getByRole('tab', { name: 'item.extractedTextTab' })

    await fireEvent.click(screen.getByRole('button', { name: 'item.downloadExtractedTextAria' }))

    expect(screen.getByRole('menu', { name: 'item.downloadExtractedTextMenu' })).toBeInTheDocument()

    await fireEvent.click(documentTab)

    expect(screen.queryByRole('menu')).not.toBeInTheDocument()

    await fireEvent.click(textTab)

    expect(screen.queryByRole('menu')).not.toBeInTheDocument()
  })

  it('keeps a pending export disabled across same-id asset changes and suppresses stale errors', async () => {
    let rejectExport!: (reason?: unknown) => void
    exportOcrTextMock.mockReturnValueOnce(
      new Promise<string | null>((_, reject) => {
        rejectExport = reject
      })
    )

    const { rerender } = render(ItemAssetPanel, makeProps())
    await openExtractedTextTab()

    const copy = screen.getByRole('button', { name: 'item.copyExtractedTextAria' })
    const download = screen.getByRole('button', { name: 'item.downloadExtractedTextAria' })

    await fireEvent.click(download)
    await fireEvent.click(screen.getByRole('menuitem', { name: 'item.exportExtractedTextPdf' }))

    expect(exportOcrTextMock).toHaveBeenCalledTimes(1)
    expect(copy).toBeDisabled()
    expect(download).toBeDisabled()

    await rerender(
      makeProps({
        selectedAsset: {
          id: 'asset-1',
          type: 'image',
          path: '/imports/11111111-1111-4111-8111-111111111111_scan-texto-extraido-v2.ext',
        },
        viewerSrc: 'asset://scan-updated',
        viewerType: 'pdf',
        ocrEditedText: '# Nueva fuente\n\ncontenido actualizado',
        layoutReferenceWidth: 640,
        layoutReferenceHeight: 480,
      })
    )

    expect(exportOcrTextMock).toHaveBeenCalledTimes(1)
    expect(copy).toBeDisabled()
    expect(download).toBeDisabled()

    rejectExport(new Error('stale export failed'))

    await waitFor(() => {
      expect(copy).not.toBeDisabled()
      expect(download).not.toBeDisabled()
    })

    expect(screen.queryByRole('alert')).not.toBeInTheDocument()
  })

  it('resets menu and pending copy feedback when OCR identity changes', async () => {
    let resolveClipboard!: () => void
    clipboardWriteTextMock.mockReturnValueOnce(
      new Promise<void>((resolve) => {
        resolveClipboard = resolve
      })
    )

    const { rerender } = render(ItemAssetPanel, makeProps())
    await openExtractedTextTab()
    await fireEvent.click(screen.getByRole('button', { name: 'item.downloadExtractedTextAria' }))
    expect(screen.getByRole('menu', { name: 'item.downloadExtractedTextMenu' })).toBeInTheDocument()

    await fireEvent.click(screen.getByRole('button', { name: 'item.copyExtractedTextAria' }))

    await rerender(
      makeProps({
        selectedAsset: {
          id: 'asset-1',
          type: 'image',
          path: '/imports/11111111-1111-4111-8111-111111111111_scan-texto-extraido-v2.ext',
        },
        ocrEditedText: '   ',
      })
    )
    expect(screen.queryByRole('menu')).not.toBeInTheDocument()

    await rerender(
      makeProps({
        selectedAsset: {
          id: 'asset-1',
          type: 'image',
          path: '/imports/11111111-1111-4111-8111-111111111111_scan-texto-extraido-v2.ext',
        },
        ocrEditedText: '# Nueva fuente',
      })
    )
    expect(screen.queryByRole('menu')).not.toBeInTheDocument()

    resolveClipboard()

    await waitFor(() => {
      expect(screen.queryByText('item.copyExtractedTextSuccess')).not.toBeInTheDocument()
      expect(screen.queryByText('item.copyExtractedTextError')).not.toBeInTheDocument()
    })
  })
})

describe('ItemAssetPanel preprocess notice', () => {
  const viewerBox = (container: HTMLElement) =>
    container.querySelector<HTMLElement>('.left-panel-viewer')!

  it('floats over the viewer instead of taking a place in the viewer row', () => {
    const { container } = render(ItemAssetPanel, {
      ...makeProps(),
      preprocessNotice: 'Girada 180° y enderezada 1,2°',
    })

    const toast = screen.getByRole('status')
    expect(toast).toHaveTextContent('Girada 180° y enderezada 1,2°')
    expect(toast).toHaveClass('preprocess-toast')
    expect(toast).toHaveAttribute('aria-live', 'polite')
    // Inside the viewer's own box, next to the viewer: never a flex sibling of
    // it in the pane row, where its text would widen the toolbar column.
    expect(toast.parentElement).toBe(viewerBox(container))
    expect(toast.parentElement).not.toHaveClass('left-panel-pane--document')
    expect(screen.getByTestId('mock-item-asset-panel-document-viewer')).not.toContainElement(toast)
    expect(itemAssetPanelSource).toMatch(/\.preprocess-toast\s*\{[^}]*position:\s*absolute/)
  })

  it('shows nothing without a message', () => {
    render(ItemAssetPanel, makeProps())
    expect(screen.queryByRole('status')).not.toBeInTheDocument()
  })

  it('offers a dismiss button only when the message can be dismissed', async () => {
    const onDismissPreprocessNotice = vi.fn()
    const props = { ...makeProps(), preprocessNotice: 'Preprocesando la imagen…' }
    const { rerender } = render(ItemAssetPanel, props)
    expect(screen.queryByRole('button', { name: 'item.preprocess.dismiss' })).toBeNull()

    await rerender({ ...props, onDismissPreprocessNotice })
    await fireEvent.click(screen.getByRole('button', { name: 'item.preprocess.dismiss' }))
    expect(onDismissPreprocessNotice).toHaveBeenCalledTimes(1)
  })

  it('keeps edit errors where they were, outside the toast', () => {
    const { container } = render(ItemAssetPanel, {
      ...makeProps(),
      editError: 'No se pudo aplicar la edición',
      preprocessNotice: 'Girada 90°',
    })
    const alert = screen.getByRole('alert')
    expect(alert).toHaveClass('error')
    expect(alert.parentElement).toBe(container.querySelector('.left-panel-pane--document'))
    expect(screen.getByRole('status')).not.toContainElement(alert)
  })
})

describe('ItemAssetPanel export default name', () => {
  it('strips imported asset UUIDs from the default selected filename', () => {
    const nativePath = '/imports/11111111-1111-4111-8111-111111111111_scan-texto-extraido.ext'

    expect(getAssetPathLabel(nativePath)).toBe('scan-texto-extraido.ext')
    expect(buildExportDefaultName(nativePath)).toBe('scan-texto-extraido')
  })
})

describe('ItemAssetPanel controls come from the design system', () => {
  it('opens the export formats in a ToolbarMenu that closes on Escape back to its trigger', async () => {
    render(ItemAssetPanel, makeProps())
    await openExtractedTextTab()
    const trigger = screen.getByRole('button', { name: 'item.downloadExtractedTextAria' })
    await fireEvent.click(trigger)

    const menu = screen.getByRole('menu', { name: 'item.downloadExtractedTextMenu' })
    expect(menu).toHaveClass('toolbar-menu')
    expect(trigger).toHaveAttribute('aria-expanded', 'true')

    await fireEvent.keyDown(document.activeElement ?? menu, { key: 'Escape' })
    expect(screen.queryByRole('menu')).not.toBeInTheDocument()
    expect(trigger).toHaveAttribute('aria-expanded', 'false')
    expect(trigger).toHaveFocus()
  })

  it('leaves the extracted text scrollbar to the global one', () => {
    expect(itemAssetPanelSource).not.toMatch(/::-webkit-scrollbar|scrollbar-(?:color|width)/)
  })
})
