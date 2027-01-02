<script lang="ts">
  import { untrack } from 'svelte'
  import type { PDFDocumentLoadingTask, PDFDocumentProxy, RenderTask } from 'pdfjs-dist'
  import { toolbarOrientation } from '../../lib/viewer-toolbar'
  import AnnotationToolbar, {
    type MarkupToolbarSection,
  } from '../AnnotationToolbar/AnnotationToolbar.svelte'
  import type { ActionIconName } from '../Button/ActionIcon.types'
  import AudioPlayer from '../AudioPlayer/AudioPlayer.svelte'
  import type { DocumentViewerLabels, DocumentViewerProps } from './DocumentViewer.types'
  import type { AnnotationTool, EditTool, ViewerAnnotation } from './DocumentViewer.types'
  import { pdfDocumentOptions } from '../../lib/pdf-document-options'
  import {
    isPdfContentSizeEqual,
    measurePdfContentBox,
    pdfFitScaleForBox,
    type PdfContentBox,
  } from './pdf-fit'
  import PdfMarkupLayer from '../PdfMarkup/PdfMarkupLayer.svelte'
  import {
    DEFAULT_MARKUP_LABELS,
    MARKUP_TOOLS,
    ZOTERO_COLORS,
    type MarkupTool,
    type MarkupViewport,
  } from '../PdfMarkup/types'
  import { TextLayerController } from '../PdfMarkup/textLayerController'
  import {
    charsFromTextItems,
    charsFromTextLayer,
    getSortIndex,
    type PageChar,
  } from '../PdfMarkup/sortIndex'
  import type { PdfMarkupDraft, PdfMarkupGeometryChange, PdfRect } from '../PdfMarkup/types'
  import type { PDFPageProxy } from 'pdfjs-dist'
  import {
    LAYOUT_RESIZE_HANDLES,
    dragLayoutBox,
    layoutHandleCenter,
    layoutHandleCursor,
    roundLayoutBox,
    type LayoutEditBox,
    type LayoutEditHandle,
  } from './layoutBoxEdit'

  let {
    path: _path,
    type,
    assetUrl,
    annotations = [],
    layoutRegions = [],
    showLayoutOverlay = false,
    selectedAnnotationId = null,
    hoveredLayoutRegionId = null,
    selectedLayoutRegionId = null,
    editableLayoutRegionId = null,
    annotationTool = 'select',
    annotationColor = 'var(--color-accent)',
    editTool = 'none',
    canUndo = false,
    canRedo = false,
    readOnly = false,
    currentPage = 1,
    pauseWhenHidden = false,
    layoutReferenceWidth = 0,
    layoutReferenceHeight = 0,
    onAnnotationsChange = () => {},
    onSelectedAnnotationIdChange = () => {},
    onLayoutRegionHoverChange = () => {},
    onLayoutRegionSelect = () => {},
    onLayoutRegionGeometryChange = () => {},
    onAnnotationToolChange = () => {},
    onAnnotationColorChange = () => {},
    onEditSelect = () => {},
    onEditToolChange = () => {},
    onRotateLeft = () => {},
    onRotateRight = () => {},
    onFineRotateCommit = () => {},
    onPreprocess = undefined,
    preprocessDisabled = false,
    onUnwarp = undefined,
    unwarping = false,
    onUndo = () => {},
    onRedo = () => {},
    onDuplicateAsset = () => {},
    duplicateAssetDisabled = false,
    onPageChange = () => {},
    onDimensionsChange = () => {},
    audioFallbackBlobLoader,
    audioStartAtSeconds = null,
    labels: labelsProp = {},
    annotationToolbarLabels = {},
    markups,
    allowedTools = MARKUP_TOOLS,
    palette,
    textSelection = false,
    pdfFit = 'page',
    markupTool: markupToolProp,
    markupColor: markupColorProp,
    selectedMarkupId = null,
    markupLabels: markupLabelsProp = {},
    onMarkupCreate = () => {},
    onMarkupChange = () => {},
    onMarkupDelete = () => {},
    onMarkupSelect = () => {},
    onMarkupToolChange = () => {},
    onMarkupColorChange = () => {},
    onPdfDocument = () => {},
  }: DocumentViewerProps = $props()

  const defaultLabels: DocumentViewerLabels = {
    imageAlt: 'Document',
    imageOverlayAriaLabel: 'Image annotation overlay',
    audioSkipBack: 'Skip back 5 seconds',
    audioPlay: 'Play',
    audioPause: 'Pause',
    audioSkipForward: 'Skip forward 5 seconds',
    audioSeek: 'Seek',
    audioVolume: 'Volume',
    pdfLoading: 'Loading PDF...',
    pdfLoadError: 'Failed to load PDF',
    pdfRenderError: 'Failed to render page',
    pdfPreviousPage: 'Previous page',
    pdfNextPage: 'Next page',
    pdfZoomOut: 'Zoom out',
    pdfZoomIn: 'Zoom in',
    layoutOverlayAriaLabel: 'Document layout overlay',
    layoutRegionAriaLabel: (label: string) => `Layout region ${label}`,
    annotationAriaLabel: (id: string) => `Select annotation ${id}`,
    cropRegionAriaLabel: 'Crop region',
    eraseRegionAriaLabel: 'Erase region',
  }

  const labels = $derived({ ...defaultLabels, ...labelsProp })
  const audioPlayerFallbackBlobLoader = $derived(
    audioFallbackBlobLoader ? () => audioFallbackBlobLoader(_path) : undefined
  )

  const defaultPresetColors = [
    { value: 'var(--color-accent)', label: 'Accent' },
    { value: 'var(--color-success)', label: 'Success' },
    { value: 'var(--color-warning)', label: 'Warning' },
    { value: 'var(--color-danger)', label: 'Danger' },
  ]
  const presetColors = $derived(
    palette ? palette.map((value) => ({ value, label: value })) : defaultPresetColors
  )

  // ── Zotero-style markups (opt-in through `markups`) ────────────────
  const markupsEnabled = $derived(markups !== undefined)
  const markupPalette = $derived(palette ?? ZOTERO_COLORS)
  const markupLabels = $derived({ ...DEFAULT_MARKUP_LABELS, ...markupLabelsProp })
  let internalMarkupTool = $state<MarkupTool>('select')
  let internalMarkupColor = $state<string | null>(null)
  const activeMarkupTool = $derived(
    allowedTools.includes(markupToolProp ?? internalMarkupTool)
      ? (markupToolProp ?? internalMarkupTool)
      : 'select'
  )
  const activeMarkupColor = $derived(
    markupColorProp ?? internalMarkupColor ?? markupPalette[0] ?? ZOTERO_COLORS[0]
  )
  // pdf.js's PageViewport of the page on screen; raw, it is never mutated.
  let markupViewport = $state.raw<MarkupViewport | null>(null)
  let markupPageNumber = $state(0)
  let markupZoom = 0
  let markupPageProxy: PDFPageProxy | null = null
  let pdfjsLib: typeof import('pdfjs-dist') | null = null
  let textLayerContainer = $state<HTMLDivElement | null>(null)
  const textLayers = new TextLayerController()

  // Character boxes of the page on screen, for Zotero's sort index.
  let pageCharsCache: { page: PDFPageProxy; chars: Promise<PageChar[]> } | null = null

  function pageChars(page: PDFPageProxy | null): Promise<PageChar[]> {
    if (!page || typeof page.getTextContent !== 'function') return Promise.resolve([])
    if (pageCharsCache?.page === page) return pageCharsCache.chars
    const chars = page
      .getTextContent()
      .then((content) =>
        charsFromTextItems(
          content.items.filter(
            (item): item is import('pdfjs-dist/types/src/display/api').TextItem => 'str' in item
          )
        )
      )
      .catch(() => [])
    pageCharsCache = { page, chars }
    return chars
  }

  async function sortIndexFor(pageIndex: number, rects: PdfRect[]): Promise<string | undefined> {
    const viewport = markupViewport
    if (!viewport) return undefined
    // The rendered text layer gives one box per glyph; the text items, split
    // evenly, are the fallback when it is off or cannot be measured.
    const fromLayer =
      textSelection && textLayerContainer ? charsFromTextLayer(textLayerContainer, viewport) : null
    const chars = fromLayer ?? (await pageChars(markupPageProxy))
    return getSortIndex(chars, viewport.viewBox, { pageIndex, rects })
  }

  async function handleMarkupCreate(draft: PdfMarkupDraft) {
    const sortIndex = await sortIndexFor(draft.pageIndex, draft.rects)
    onMarkupCreate({ ...draft, sortIndex })
  }

  async function handleMarkupGeometryChange(change: PdfMarkupGeometryChange) {
    const sortIndex = await sortIndexFor(markupPageNumber - 1, change.rects)
    onMarkupChange({ ...change, sortIndex })
  }

  const MARKUP_TOOL_ICONS: Record<MarkupTool, ActionIconName> = {
    select: 'pointer',
    highlight: 'highlight',
    underline: 'underline',
    note: 'message-circle',
    image: 'rectangle',
    text: 'typography',
  }

  function markupToolLabel(tool: MarkupTool): string {
    switch (tool) {
      case 'select':
        return markupLabels.toolSelect
      case 'highlight':
        return markupLabels.toolHighlight
      case 'underline':
        return markupLabels.toolUnderline
      case 'note':
        return markupLabels.toolNote
      case 'image':
        return markupLabels.toolImage
      case 'text':
        return markupLabels.toolText
    }
  }

  /** The markup tools, drawn in the annotation toolbar's own column. */
  const markupSection = $derived<MarkupToolbarSection | null>(
    markupsEnabled && type === 'pdf'
      ? {
          tools: MARKUP_TOOLS.filter((tool) => allowedTools.includes(tool)).map((tool) => ({
            value: tool,
            label: markupToolLabel(tool),
            icon: MARKUP_TOOL_ICONS[tool],
          })),
          tool: activeMarkupTool,
          onToolChange: (tool: string) => setMarkupTool(tool as MarkupTool),
          colors: markupPalette.map((value) => ({ value, label: value })),
          color: activeMarkupColor,
          onColorChange: setMarkupColor,
          colorAriaLabel: markupLabels.colorAriaLabel,
          hasSelection: selectedMarkupId !== null,
          deleteLabel: markupLabels.deleteMarkup,
          onDeleteSelected: () => {
            if (selectedMarkupId) onMarkupDelete(selectedMarkupId)
          },
        }
      : null
  )

  function setMarkupTool(tool: MarkupTool) {
    internalMarkupTool = tool
    onMarkupToolChange(tool)
  }

  function setMarkupColor(color: string) {
    internalMarkupColor = color
    onMarkupColorChange(color)
  }

  function handleTextLayerMount(element: HTMLDivElement | null) {
    if (element !== textLayerContainer) textLayers.clear()
    textLayerContainer = element
  }

  function buildTextLayer(page: PDFPageProxy, viewport: MarkupViewport, container: HTMLDivElement) {
    const pdfjs = pdfjsLib
    container.replaceChildren()
    container.style.setProperty('--scale-factor', String(viewport.scale))
    container.style.setProperty('--total-scale-factor', String(viewport.scale))
    if (!pdfjs || typeof pdfjs.TextLayer !== 'function') {
      return { cancel() {}, remove: () => container.replaceChildren() }
    }
    const layer = new pdfjs.TextLayer({
      textContentSource: page.streamTextContent(),
      container,
      viewport: viewport as unknown as import('pdfjs-dist').PageViewport,
    })
    // A layer is replaced only through `textLayers.sync`, which cancels and
    // removes it; a re-render at the same identity keeps it whole.
    void layer.render().catch(() => {
      // A cancelled text layer rejects; the next identity builds its own.
    })
    return {
      cancel: () => layer.cancel(),
      remove: () => container.replaceChildren(),
    }
  }

  /**
   * Builds the text layer of the page a render request drew, under that
   * request's id (plan section 9): identity (attachment, page, scale); a stale
   * request builds nothing. Never while the tab is hidden.
   */
  function syncTextLayer(requestId: number) {
    const container = textLayerContainer
    const viewport = markupViewport
    const pageProxy = markupPageProxy
    if (requestId !== renderRequestId) return
    if (!textSelection || !container || !viewport || !pageProxy) return
    if (pauseWhenHidden && pdfContainerIsEmpty()) return
    textLayers.sync({ document: assetUrl, page: markupPageNumber, scale: viewport.scale }, () =>
      buildTextLayer(pageProxy, viewport, container)
    )
  }

  // The layer's container mounts after the first render that has a viewport;
  // that render's request builds the layer once it exists.
  $effect(() => {
    const container = textLayerContainer
    if (!container || !textSelection) return
    untrack(() => syncTextLayer(renderRequestId))
  })
  /** Narrowest side gutter of a width-fitted page. */
  const PDF_TOOLBAR_GUTTER_PX = 48
  /**
   * Largest width fit, in CSS px per PDF point: on a wide screen a letter
   * page stays about 980 px wide, readable, instead of filling 1400 px.
   */
  const PDF_WIDTH_FIT_MAX_SCALE = 1.6
  /** Air between the toolbar and a width-fitted page. */
  const PDF_TOOLBAR_CLEARANCE_PX = 16
  let toolbarEl = $state<HTMLElement>()
  const horizontalToolbar = $derived($toolbarOrientation === 'horizontal')
  let toolbarWidth = $state(0)
  let toolbarHeight = $state(0)
  const pdfGutter = $derived(
    horizontalToolbar ? 0 : Math.max(PDF_TOOLBAR_GUTTER_PX, toolbarWidth + PDF_TOOLBAR_CLEARANCE_PX)
  )

  $effect(() => {
    const toolbar = toolbarEl
    if (!toolbar) return
    const measure = () => {
      const rect = toolbar.getBoundingClientRect()
      toolbarWidth = rect.width
      toolbarHeight = rect.height
    }
    measure()
    const observer = new ResizeObserver(measure)
    observer.observe(toolbar)
    return () => observer.disconnect()
  })

  // A width-fitted page re-fits when the toolbar beside it changes width.
  let fittedGutter = 0
  $effect(() => {
    const gutter = pdfGutter
    if (pdfFit !== 'width' || gutter === fittedGutter) return
    fittedGutter = gutter
    untrack(() => {
      if (pdfDoc) void renderPage()
    })
  })
  const MIN_DRAW_PX = 6
  const UNDERLINE_STROKE_PX = 2
  const UNDERLINE_HITBOX_NORMALIZED = 0.02
  const MIN_ZOOM = 0.4
  const MAX_ZOOM = 5.0
  const ZOOM_STEP = 0.1
  const MIN_FINE_ROTATION_DEGREES = -30
  const MAX_FINE_ROTATION_DEGREES = 30
  const SIZE_DEADBAND_PX = 1.5

  // PDF state
  let pdfPage = $state(1)
  let totalPages = $state(0)
  let pdfZoom = $state(1.0)
  let loading = $state(false)
  let error = $state<string | null>(null)

  let canvasEl: HTMLCanvasElement | undefined = $state()
  let pdfScrollEl: HTMLDivElement | undefined = $state()
  let imgEl: HTMLImageElement | undefined = $state()
  let containerEl: HTMLElement | undefined = $state()
  let pdfDoc: PDFDocumentProxy | null = null
  let pdfCanvasW = $state(0)
  let pdfCanvasH = $state(0)
  let renderRequestId = 0
  let pdfSizeGeneration = 0
  let lastObservedPdfSize: PdfContentBox | null = null
  let lastAppliedPdfRender: {
    size: PdfContentBox
    page: number
    zoom: number
    fit: typeof pdfFit
    gutter: number
  } | null = null
  let pdfRenderCanvas: HTMLCanvasElement | null = null
  let activeRenderTask: RenderTask | null = null
  // Resolves when the most recently started render task settles (its
  // rejection swallowed). pdf.js registers a canvas as "in rendering" until
  // the active task settles — a cancelled one settles asynchronously — so
  // every new render awaits this barrier before touching a canvas again.
  let renderBarrier: Promise<void> = Promise.resolve()
  let loadRequestId = 0
  let activeLoadingTask: PDFDocumentLoadingTask | null = null

  // Image geometry — natural (intrinsic) dimensions of the source file
  let naturalW = $state(0)
  let naturalH = $state(0)

  // Container inner dimensions (content area, padding excluded)
  let containerW = $state(0)
  let containerH = $state(0)

  // Manual zoom multiplier applied on top of auto-fit sizing.
  let imageZoom = $state(1.0)
  let imageRotation = $state(0)
  // Plain, not $state: the effect that owns the ResizeObserver schedules the
  // measure through it, and as reactive state clearing it each frame re-ran
  // that effect — a new observer and a new measure on every frame.
  let containerMeasureFrame: number | null = null
  let pdfResizeFrame: number | null = null
  let panToolActive = $state(false)
  let isPanning = $state(false)
  let panDrag: {
    pointerId: number
    startClientX: number
    startClientY: number
    startScrollLeft: number
    startScrollTop: number
  } | null = null

  let draft = $state<{
    startX: number
    startY: number
    currentX: number
    currentY: number
    kind: Exclude<AnnotationTool, 'select'>
  } | null>(null)

  // Layout box being moved/resized: geometry in layout reference units.
  let layoutEditDrag = $state<{
    pointerId: number
    regionId: string
    handle: LayoutEditHandle
    startX: number
    startY: number
    startBox: LayoutEditBox
    box: LayoutEditBox
  } | null>(null)

  // Edit draft: temporary rectangle drawn while crop/erase is active
  let editDraft = $state<{
    startX: number
    startY: number
    currentX: number
    currentY: number
  } | null>(null)

  // ── Derived geometry ──────────────────────────────────────────────
  // fitScale: the scale that makes the image fit inside the container
  const imageAvailableHeight = $derived(
    horizontalToolbar ? Math.max(1, containerH - toolbarHeight) : containerH
  )
  const fitScale = $derived(
    naturalW > 0 && naturalH > 0 && containerW > 0 && containerH > 0
      ? Math.min(containerW / naturalW, imageAvailableHeight / naturalH)
      : 1
  )

  // Display dimensions: what the image (and SVG overlay) measure on screen
  const baseDisplayW = $derived(Math.round(naturalW * fitScale))
  const baseDisplayH = $derived(Math.round(naturalH * fitScale))
  const displayW = $derived(Math.round(baseDisplayW * imageZoom))
  const displayH = $derived(Math.round(baseDisplayH * imageZoom))

  const hasRenderableBounds = $derived(naturalW > 0 && naturalH > 0)

  const canZoomIn = $derived(imageZoom < MAX_ZOOM - 0.001)
  const canZoomOut = $derived(imageZoom > MIN_ZOOM + 0.001)
  const canFineRotateLeft = $derived(imageRotation > MIN_FINE_ROTATION_DEGREES)
  const canFineRotateRight = $derived(imageRotation < MAX_FINE_ROTATION_DEGREES)

  const canPdfZoomIn = $derived(pdfZoom < MAX_ZOOM - 0.001)
  const canPdfZoomOut = $derived(pdfZoom > MIN_ZOOM + 0.001)
  const visibleAnnotations = $derived(
    annotations.filter(
      (annotation) => annotation.kind === 'rectangle' || annotation.kind === 'underline'
    )
  )
  const pdfErasures = $derived(annotations.filter((annotation) => annotation.kind === 'erase'))
  const pdfCrop = $derived(
    annotations.find((annotation) => annotation.kind === 'crop') ?? {
      x: 0,
      y: 0,
      width: 1,
      height: 1,
    }
  )
  const pdfRotationEdit = $derived(annotations.find((annotation) => annotation.kind === 'rotation'))
  const pdfQuarterTurns = $derived(Math.round(pdfRotationEdit?.x ?? 0))
  const pdfFineRotation = $derived(pdfRotationEdit?.y ?? 0)
  const pdfTotalRotation = $derived(pdfQuarterTurns * 90 + imageRotation)
  const pdfCropW = $derived(Math.max(1, Math.round(pdfCanvasW * pdfCrop.width)))
  const pdfCropH = $derived(Math.max(1, Math.round(pdfCanvasH * pdfCrop.height)))
  const pdfCropOffsetX = $derived(Math.round(pdfCanvasW * pdfCrop.x))
  const pdfCropOffsetY = $derived(Math.round(pdfCanvasH * pdfCrop.y))
  const pdfRotationRadians = $derived((pdfTotalRotation * Math.PI) / 180)
  const pdfRotatedW = $derived(
    Math.ceil(
      Math.abs(pdfCropW * Math.cos(pdfRotationRadians)) +
        Math.abs(pdfCropH * Math.sin(pdfRotationRadians))
    )
  )
  const pdfRotatedH = $derived(
    Math.ceil(
      Math.abs(pdfCropW * Math.sin(pdfRotationRadians)) +
        Math.abs(pdfCropH * Math.cos(pdfRotationRadians))
    )
  )
  const activeDisplayW = $derived(type === 'pdf' ? pdfCanvasW : displayW)
  const activeDisplayH = $derived(type === 'pdf' ? pdfCanvasH : displayH)

  const overlayCursor = $derived(
    isPanning
      ? 'grabbing'
      : panToolActive
        ? 'grab'
        : editTool !== 'none'
          ? 'crosshair'
          : annotationTool === 'select'
            ? 'default'
            : 'crosshair'
  )

  const layoutOverlayInteractive = $derived(
    annotationTool === 'select' && editTool === 'none' && !panToolActive
  )
  const layoutViewportW = $derived(type === 'image' ? naturalW : layoutReferenceWidth)
  const layoutViewportH = $derived(type === 'image' ? naturalH : layoutReferenceHeight)
  const layoutDisplayW = $derived(type === 'image' ? displayW : pdfCanvasW)
  const layoutDisplayH = $derived(type === 'image' ? displayH : pdfCanvasH)
  /** Regions as drawn: the one being dragged shows its live geometry. */
  const displayedLayoutRegions = $derived(
    layoutEditDrag
      ? layoutRegions.map((region) =>
          region.id === layoutEditDrag?.regionId ? { ...region, ...layoutEditDrag.box } : region
        )
      : layoutRegions
  )
  // Handle size in viewBox units so it stays ~10 screen pixels at any zoom.
  const layoutHandleW = $derived(
    (10 * naturalW) / Math.max(type === 'pdf' ? pdfCanvasW : baseDisplayW, 1)
  )
  const layoutHandleH = $derived(
    (10 * naturalH) / Math.max(type === 'pdf' ? pdfCanvasH : baseDisplayH, 1)
  )
  const canRenderLayoutOverlay = $derived(
    showLayoutOverlay &&
      layoutRegions.length > 0 &&
      layoutViewportW > 0 &&
      layoutViewportH > 0 &&
      layoutDisplayW > 0 &&
      layoutDisplayH > 0 &&
      type !== 'audio'
  )

  // ── Helpers ────────────────────────────────────────────────────────
  function clamp01(value: number) {
    return Math.max(0, Math.min(1, value))
  }

  function round(value: number) {
    return Number(value.toFixed(4))
  }

  function clampZoom(value: number) {
    return Number(Math.min(MAX_ZOOM, Math.max(MIN_ZOOM, value)).toFixed(2))
  }

  function clampFineRotation(value: number) {
    return Math.min(MAX_FINE_ROTATION_DEGREES, Math.max(MIN_FINE_ROTATION_DEGREES, value))
  }

  function readPx(value: string) {
    const parsed = Number.parseFloat(value)
    return Number.isFinite(parsed) ? parsed : 0
  }

  function isPracticallyEqual(next: number, prev: number, epsilon = SIZE_DEADBAND_PX) {
    return Math.abs(next - prev) < epsilon
  }

  function createLocalAnnotation(
    nextTool: Exclude<AnnotationTool, 'select'>,
    x: number,
    y: number,
    width: number,
    height: number
  ): ViewerAnnotation {
    const now = Date.now()
    return {
      id: crypto.randomUUID(),
      assetId: '',
      page: 1,
      kind: nextTool,
      color: annotationColor,
      x,
      y,
      width,
      height,
      createdAt: now,
      updatedAt: now,
    }
  }

  /** Convert normalized [0,1] → natural-image pixels (SVG viewBox space) */
  function px(value: number, axis: 'x' | 'y') {
    const dimension = axis === 'x' ? naturalW : naturalH
    return Math.round(value * dimension)
  }

  function layoutPx(value: number, axis: 'x' | 'y') {
    const source = axis === 'x' ? layoutViewportW : layoutViewportH
    const target = axis === 'x' ? naturalW : naturalH
    return source > 0 ? (value / source) * target : value
  }

  /** Scale that fits a PDF page inside its measured scroll-container content box. */
  function pdfFitScale(pageW: number, pageH: number, box: PdfContentBox): number | null {
    return pdfFitScaleForBox(pageW, pageH, box.width, box.height, {
      pdfFit,
      gutter: pdfGutter,
      maxScale: PDF_WIDTH_FIT_MAX_SCALE,
    })
  }

  /** True while the PDF scroll container has no box at all (hidden panel/tab). */
  function pdfContainerIsEmpty() {
    const rect = pdfScrollEl?.getBoundingClientRect()
    return !rect || rect.width <= 0 || rect.height <= 0
  }

  /** Convert a viewport PointerEvent to normalized [0,1] coordinates.
   *  Prefer the SVG screen matrix so rotation/zoom transforms are inverted
   *  before translating the pointer to natural-image coordinates. */
  function getNormalizedPoint(
    event: PointerEvent,
    target: SVGSVGElement = event.currentTarget as SVGSVGElement
  ) {
    const usesPdfViewport = target.dataset.coordinateSpace === 'pdf-viewport'
    const coordinateWidth = usesPdfViewport ? pdfRotatedW : naturalW
    const coordinateHeight = usesPdfViewport ? pdfRotatedH : naturalH
    const ctm = target.getScreenCTM?.()

    if (ctm && typeof ctm.inverse === 'function' && typeof target.createSVGPoint === 'function') {
      const point = target.createSVGPoint()
      point.x = event.clientX
      point.y = event.clientY

      if (typeof point.matrixTransform === 'function') {
        const localPoint = point.matrixTransform(ctm.inverse())

        if (Number.isFinite(localPoint.x) && Number.isFinite(localPoint.y)) {
          return {
            x: clamp01(localPoint.x / Math.max(coordinateWidth, 1)),
            y: clamp01(localPoint.y / Math.max(coordinateHeight, 1)),
          }
        }
      }
    }

    const rect = target.getBoundingClientRect()
    if (rect.width === 0 || rect.height === 0) return null

    return {
      x: clamp01((event.clientX - rect.left) / rect.width),
      y: clamp01((event.clientY - rect.top) / rect.height),
    }
  }

  function toDraftBox(currentDraft: NonNullable<typeof draft>) {
    const x = Math.min(currentDraft.startX, currentDraft.currentX)
    const y = Math.min(currentDraft.startY, currentDraft.currentY)
    return {
      x: round(x),
      y: round(y),
      width: round(Math.abs(currentDraft.currentX - currentDraft.startX)),
      height: round(Math.abs(currentDraft.currentY - currentDraft.startY)),
    }
  }

  function meetsMinimumSize(box: { width: number; height: number }, kind: AnnotationTool) {
    // Minimum size in display pixels, converted to normalized coords via display dimensions
    const editDisplayW = type === 'pdf' && editTool !== 'none' ? pdfRotatedW : activeDisplayW
    const editDisplayH = type === 'pdf' && editTool !== 'none' ? pdfRotatedH : activeDisplayH
    const minNormW = MIN_DRAW_PX / Math.max(editDisplayW, 1)
    const minNormH = MIN_DRAW_PX / Math.max(editDisplayH, 1)
    if (kind === 'underline') {
      return box.width >= minNormW
    }
    return box.width >= minNormW && box.height >= minNormH
  }

  // ── Edit draft helpers ───────────────────────────────────────────────
  function toEditBox(d: NonNullable<typeof editDraft>) {
    const x = Math.min(d.startX, d.currentX)
    const y = Math.min(d.startY, d.currentY)
    return {
      x: round(x),
      y: round(y),
      width: round(Math.abs(d.currentX - d.startX)),
      height: round(Math.abs(d.currentY - d.startY)),
    }
  }

  // ── Measurement ────────────────────────────────────────────────────
  function measureImage() {
    if (!imgEl) return
    // Skip measurement if the image hasn't loaded yet (e.g. after {#key} re-creation).
    // This preserves the previous dimensions until onload fires, avoiding a flash
    // where the overlay disappears because naturalWidth/naturalHeight are 0.
    if (!imgEl.complete || imgEl.naturalWidth === 0) return
    const nextNaturalW = imgEl.naturalWidth
    const nextNaturalH = imgEl.naturalHeight

    if (nextNaturalW === naturalW && nextNaturalH === naturalH) return

    naturalW = nextNaturalW
    naturalH = nextNaturalH
    onDimensionsChange({ width: nextNaturalW, height: nextNaturalH })
  }

  function measureContainer() {
    // PDFs scroll inside the canvas container; images center inside the whole viewer.
    const target = type === 'pdf' ? pdfScrollEl : containerEl
    if (!target) return
    const style = getComputedStyle(target)
    const padX = readPx(style.paddingLeft) + readPx(style.paddingRight)
    const padY = readPx(style.paddingTop) + readPx(style.paddingBottom)
    // clientWidth/clientHeight, not getBoundingClientRect(): the rect reports
    // the border box, which still counts the border and whatever space the
    // scrollbars take on this scroller. Fitting against that overstated width
    // makes the image wider than the space it actually has, so it overflows
    // and gets clipped by whatever contains the viewer.
    const nextContainerW = Math.max(0, Number((target.clientWidth - padX).toFixed(2)))
    const nextContainerH = Math.max(0, Number((target.clientHeight - padY).toFixed(2)))

    const widthChanged = !isPracticallyEqual(nextContainerW, containerW)
    const heightChanged = !isPracticallyEqual(nextContainerH, containerH)

    if (!widthChanged && !heightChanged) return

    if (widthChanged) containerW = nextContainerW
    if (heightChanged) containerH = nextContainerH
  }

  function scheduleContainerMeasure() {
    if (containerMeasureFrame !== null) return

    containerMeasureFrame = requestAnimationFrame(() => {
      containerMeasureFrame = null
      measureContainer()
    })
  }

  function cancelScheduledContainerMeasure() {
    if (containerMeasureFrame === null) return
    cancelAnimationFrame(containerMeasureFrame)
    containerMeasureFrame = null
  }

  // ── Handlers ────────────────────────────────────────────────────────
  function handleToolbarToolChange(tool: AnnotationTool) {
    panToolActive = false
    panDrag = null
    isPanning = false
    onAnnotationToolChange(tool)
    // Reset edit tool when switching to annotation mode
    if (tool !== 'select') {
      onEditToolChange('none')
    }
    if (tool !== annotationTool) {
      draft = null
    }
  }

  function handleToolbarEditToolChange(tool: EditTool) {
    panToolActive = false
    panDrag = null
    isPanning = false
    onEditToolChange(tool)
  }

  function handlePanToggle() {
    const nextActive = !panToolActive
    panToolActive = nextActive
    panDrag = null
    isPanning = false
    draft = null
    editDraft = null
    if (nextActive) {
      onEditToolChange('none')
      onAnnotationToolChange('select')
      onSelectedAnnotationIdChange(null)
    }
  }

  function handleToolbarColorChange(color: string) {
    onAnnotationColorChange(color)
    if (!selectedAnnotationId) return
    onAnnotationsChange(
      annotations.map((a) =>
        a.id === selectedAnnotationId ? { ...a, color, updatedAt: Date.now() } : a
      )
    )
  }

  function getLayoutRegionFill(
    region: (typeof layoutRegions)[number],
    isSelected: boolean,
    isHovered: boolean
  ) {
    if (region.matchSource === 'block') {
      return isSelected
        ? 'rgba(251, 191, 36, 0.24)'
        : isHovered
          ? 'rgba(251, 191, 36, 0.18)'
          : 'rgba(251, 191, 36, 0.08)'
    }

    return isSelected
      ? 'rgba(34, 211, 238, 0.2)'
      : isHovered
        ? 'rgba(250, 204, 21, 0.16)'
        : 'rgba(34, 211, 238, 0.08)'
  }

  function getLayoutRegionStroke(
    region: (typeof layoutRegions)[number],
    isSelected: boolean,
    isHovered: boolean
  ) {
    if (region.matchSource === 'block') {
      return isSelected
        ? 'rgb(245, 158, 11)'
        : isHovered
          ? 'rgb(251, 191, 36)'
          : 'rgba(245, 158, 11, 0.9)'
    }

    return isSelected
      ? 'rgb(34, 211, 238)'
      : isHovered
        ? 'rgb(250, 204, 21)'
        : 'rgba(34, 211, 238, 0.8)'
  }

  function getLayoutRegionStrokeWidth(
    region: (typeof layoutRegions)[number],
    isSelected: boolean,
    isHovered: boolean
  ) {
    if (isSelected) return region.matchSource === 'block' ? 3 : 2.5
    if (isHovered) return region.matchSource === 'block' ? 2.4 : 2
    return region.matchSource === 'block' ? 1.75 : 1.25
  }

  function getLayoutRegionStrokeDasharray(
    region: (typeof layoutRegions)[number],
    isSelected: boolean
  ) {
    if (isSelected) {
      return region.matchSource === 'block' ? '10 4' : '0'
    }

    return region.matchSource === 'block' ? '10 6' : '6 4'
  }

  function handleDeleteSelected() {
    if (!selectedAnnotationId) return
    onAnnotationsChange(annotations.filter((a) => a.id !== selectedAnnotationId))
    onSelectedAnnotationIdChange(null)
  }

  function captureOverlayPointer(event: PointerEvent) {
    ;(event.currentTarget as SVGSVGElement).setPointerCapture?.(event.pointerId)
  }

  function releaseOverlayPointer(event: PointerEvent) {
    const target = event.currentTarget as SVGSVGElement
    if (!target.hasPointerCapture?.(event.pointerId)) return
    target.releasePointerCapture?.(event.pointerId)
  }

  function cancelDrafts(event: PointerEvent) {
    releaseOverlayPointer(event)
    layoutEditDrag = null
    panDrag = null
    isPanning = false
    draft = null
    editDraft = null
  }

  function handleOverlayPointerDown(event: PointerEvent) {
    if (!hasRenderableBounds || event.button !== 0) return

    const scrollViewport = type === 'pdf' ? pdfScrollEl : containerEl
    if (panToolActive && scrollViewport) {
      event.preventDefault()
      panDrag = {
        pointerId: event.pointerId,
        startClientX: event.clientX,
        startClientY: event.clientY,
        startScrollLeft: scrollViewport.scrollLeft,
        startScrollTop: scrollViewport.scrollTop,
      }
      isPanning = true
      captureOverlayPointer(event)
      return
    }

    const point = getNormalizedPoint(event)
    if (!point) return

    // Edit mode: start drawing an edit selection rectangle
    if (editTool !== 'none') {
      editDraft = {
        startX: point.x,
        startY: point.y,
        currentX: point.x,
        currentY: point.y,
      }
      captureOverlayPointer(event)
      return
    }

    if (annotationTool === 'select') {
      onSelectedAnnotationIdChange(null)
      return
    }

    draft = {
      startX: point.x,
      startY: point.y,
      currentX: point.x,
      currentY: point.y,
      kind: annotationTool,
    }
    captureOverlayPointer(event)
  }

  /** Layout reference coordinates of a pointer over `svg`. */
  function getLayoutPoint(event: PointerEvent, svg: SVGSVGElement) {
    const point = getNormalizedPoint(event, svg)
    if (!point) return null
    return { x: point.x * layoutViewportW, y: point.y * layoutViewportH }
  }

  function handleLayoutEditPointerDown(
    event: PointerEvent,
    region: (typeof layoutRegions)[number],
    handle: LayoutEditHandle
  ) {
    if (region.id !== editableLayoutRegionId || !layoutOverlayInteractive || event.button !== 0)
      return
    const svg = (event.currentTarget as SVGGraphicsElement).ownerSVGElement
    if (!svg) return
    const point = getLayoutPoint(event, svg)
    if (!point) return
    event.preventDefault()
    event.stopPropagation()
    const box = { x: region.x, y: region.y, width: region.width, height: region.height }
    layoutEditDrag = {
      pointerId: event.pointerId,
      regionId: region.id,
      handle,
      startX: point.x,
      startY: point.y,
      startBox: box,
      box,
    }
    svg.setPointerCapture?.(event.pointerId)
  }

  function finishLayoutEditDrag() {
    const drag = layoutEditDrag
    layoutEditDrag = null
    if (!drag) return
    const next = roundLayoutBox(drag.box)
    const start = drag.startBox
    if (
      next.x === Math.round(start.x) &&
      next.y === Math.round(start.y) &&
      next.width === Math.round(start.width) &&
      next.height === Math.round(start.height)
    ) {
      return
    }
    onLayoutRegionGeometryChange(drag.regionId, next)
  }

  function handleOverlayPointerMove(event: PointerEvent) {
    if (layoutEditDrag) {
      if (event.pointerId !== layoutEditDrag.pointerId) return
      const point = getLayoutPoint(event, event.currentTarget as SVGSVGElement)
      if (!point) return
      event.preventDefault()
      layoutEditDrag = {
        ...layoutEditDrag,
        box: dragLayoutBox(
          layoutEditDrag.startBox,
          layoutEditDrag.handle,
          point.x - layoutEditDrag.startX,
          point.y - layoutEditDrag.startY,
          layoutViewportW,
          layoutViewportH
        ),
      }
      return
    }

    const scrollViewport = type === 'pdf' ? pdfScrollEl : containerEl
    if (panDrag && scrollViewport) {
      event.preventDefault()
      scrollViewport.scrollLeft = panDrag.startScrollLeft + (panDrag.startClientX - event.clientX)
      scrollViewport.scrollTop = panDrag.startScrollTop + (panDrag.startClientY - event.clientY)
      return
    }

    if (editDraft) {
      const point = getNormalizedPoint(event)
      if (!point) return
      editDraft = {
        ...editDraft,
        currentX: point.x,
        currentY: point.y,
      }
      return
    }

    if (!draft) return
    const point = getNormalizedPoint(event)
    if (!point) return
    draft = {
      ...draft,
      currentX: point.x,
      currentY: draft.kind === 'underline' ? draft.startY : point.y,
    }
  }

  function finishDraft(event?: PointerEvent) {
    if (event) releaseOverlayPointer(event)

    if (layoutEditDrag) {
      finishLayoutEditDrag()
      return
    }

    if (panDrag) {
      panDrag = null
      isPanning = false
      return
    }

    // Handle edit draft completion
    if (editDraft) {
      const box = toEditBox(editDraft)
      editDraft = null
      const editDisplayW = type === 'pdf' ? pdfRotatedW : activeDisplayW
      const editDisplayH = type === 'pdf' ? pdfRotatedH : activeDisplayH
      const minSize = MIN_DRAW_PX / Math.max(editDisplayW, 1)
      const minHeight = MIN_DRAW_PX / Math.max(editDisplayH, 1)
      if (box.width < minSize || box.height < minHeight) return
      onEditSelect({ x: box.x, y: box.y, width: box.width, height: box.height })
      return
    }

    if (!draft) return
    const kind = draft.kind

    if (kind === 'underline') {
      const x = round(Math.min(draft.startX, draft.currentX))
      const width = round(Math.abs(draft.currentX - draft.startX))
      const y = round(clamp01(draft.startY - UNDERLINE_HITBOX_NORMALIZED / 2))
      const minWidth = MIN_DRAW_PX / Math.max(activeDisplayW, 1)
      const clampedWidth = round(Math.min(width, 1 - x))

      draft = null
      if (clampedWidth < minWidth) return

      onAnnotationsChange([
        ...annotations,
        createLocalAnnotation('underline', x, y, clampedWidth, UNDERLINE_HITBOX_NORMALIZED),
      ])
      onSelectedAnnotationIdChange(null)
      return
    }

    const box = toDraftBox(draft)
    draft = null
    if (!meetsMinimumSize(box, kind)) return

    onAnnotationsChange([
      ...annotations,
      createLocalAnnotation(kind, box.x, box.y, box.width, box.height),
    ])
    onSelectedAnnotationIdChange(null)
  }

  function handleShapeClick(annotationId: string) {
    onSelectedAnnotationIdChange(annotationId)
  }

  function handleLayoutRegionEnter(regionId: string) {
    onLayoutRegionHoverChange(regionId)
  }

  function handleLayoutRegionLeave() {
    onLayoutRegionHoverChange(null)
  }

  function handleLayoutRegionClick(regionId: string) {
    onLayoutRegionSelect(regionId)
  }

  function handleLayoutRegionKeydown(event: KeyboardEvent, regionId: string) {
    if (event.key !== 'Enter' && event.key !== ' ') return
    event.preventDefault()
    event.stopPropagation()
    handleLayoutRegionClick(regionId)
  }

  function handleShapePointerDown(event: PointerEvent, annotationId: string) {
    event.stopPropagation()
    handleShapeClick(annotationId)
  }
  function handleShapeKeydown(event: KeyboardEvent, annotationId: string) {
    if (event.key !== 'Enter' && event.key !== ' ') return
    event.preventDefault()
    event.stopPropagation()
    handleShapeClick(annotationId)
  }

  // ── Zoom (image) ──────────────────────────────────────────────────
  function imageZoomIn() {
    if (canZoomIn) imageZoom = clampZoom(imageZoom + ZOOM_STEP)
  }
  function imageZoomOut() {
    if (canZoomOut) imageZoom = clampZoom(imageZoom - ZOOM_STEP)
  }

  function adjustFineRotation(deltaDegrees: number) {
    imageRotation = clampFineRotation(imageRotation + deltaDegrees)
  }

  function commitFineRotation() {
    if (type === 'image' && imageRotation === 0) return
    void onFineRotateCommit(imageRotation)
  }

  // ── PDF ─────────────────────────────────────────────────────────────
  function cancelActiveRenderTask() {
    if (!activeRenderTask || typeof activeRenderTask.cancel !== 'function') return
    activeRenderTask.cancel()
  }

  function isRenderCancellation(err: unknown) {
    return err instanceof Error && err.name === 'RenderingCancelledException'
  }

  function destroyPdfResources() {
    const loadingTask = activeLoadingTask
    activeLoadingTask = null
    if (pdfDoc) onPdfDocument(null)
    pdfDoc = null
    if (!loadingTask || typeof loadingTask.destroy !== 'function') return
    // destroy() frees the parsed document and terminates its dedicated worker.
    void loadingTask.destroy().catch(() => {
      // Aborted loads reject on destroy; nothing left to release.
    })
  }

  function teardownPdf() {
    textLayers.clear()
    markupViewport = null
    markupPageProxy = null
    lastAppliedPdfRender = null
    renderRequestId++
    loadRequestId++
    cancelActiveRenderTask()
    activeRenderTask = null
    destroyPdfResources()
  }

  function resetViewerState() {
    teardownPdf()
    loading = false
    error = null
    pdfPage = 1
    totalPages = 0
    pdfZoom = 1.0
    pdfCanvasW = 0
    pdfCanvasH = 0
  }
  function activatePdfMode() {
    loading = true
    error = null
  }

  async function loadPdf(url: string) {
    const requestId = ++loadRequestId
    try {
      activatePdfMode()
      // Legacy build: the macOS WKWebView is the system Safari, and the modern
      // build needs class static blocks (Safari 16.4) plus Promise.withResolvers
      // without a polyfill (Safari 17.4). See pdfjs-legacy-build.test.ts.
      const pdfjs = await import('pdfjs-dist/legacy/build/pdf.mjs')
      pdfjsLib = pdfjs
      pdfjs.GlobalWorkerOptions.workerSrc = new URL(
        'pdfjs-dist/legacy/build/pdf.worker.min.mjs',
        import.meta.url
      ).href
      if (requestId !== loadRequestId) return
      const loadingTask = pdfjs.getDocument(pdfDocumentOptions(url))
      activeLoadingTask = loadingTask
      const doc = await loadingTask.promise
      if (requestId !== loadRequestId) return
      pdfDoc = doc
      onPdfDocument(doc)
      totalPages = doc.numPages
      pdfPage = Math.min(Math.max(currentPage, 1), Math.max(doc.numPages, 1))
      await renderPage()
    } catch (err) {
      if (requestId !== loadRequestId) return
      error = err instanceof Error ? err.message : labels.pdfLoadError
    } finally {
      if (requestId === loadRequestId) {
        loading = false
      }
    }
  }

  function schedulePdfRender() {
    if (pdfResizeFrame !== null) return
    pdfResizeFrame = requestAnimationFrame(() => {
      pdfResizeFrame = null
      if (!pdfDoc || (pauseWhenHidden && pdfContainerIsEmpty())) return
      const size = measurePdfContentBox(pdfScrollEl)
      if (!size) return
      const last = lastAppliedPdfRender
      if (
        last &&
        isPdfContentSizeEqual(last.size, size) &&
        last.page === pdfPage &&
        last.zoom === pdfZoom &&
        last.fit === pdfFit &&
        last.gutter === pdfGutter
      ) {
        return
      }
      void renderPage()
    })
  }

  async function renderPage() {
    if (!pdfDoc || !canvasEl) return
    const requestId = ++renderRequestId
    const requestedPage = pdfPage
    const requestedZoom = pdfZoom
    // A new page or zoom: the current text layer belongs to the old one.
    if (requestedPage !== markupPageNumber || requestedZoom !== markupZoom) textLayers.clear()
    const previousRenderSettled = renderBarrier
    cancelActiveRenderTask()
    activeRenderTask = null

    try {
      // Rendering before the cancelled task settles makes pdf.js reject the
      // new render with "Cannot use the same canvas during multiple render()
      // operations" on image-heavy pages, so always wait it out first.
      await previousRenderSettled
      if (requestId !== renderRequestId) return

      const page = await pdfDoc.getPage(requestedPage)
      if (requestId !== renderRequestId) return

      const renderGeneration = pdfSizeGeneration
      const renderSize = measurePdfContentBox(pdfScrollEl)
      if (!renderSize) return
      const naturalViewport = page.getViewport({ scale: 1 })
      // Fit the page to the content box, then apply manual zoom on top.
      const fitScale = pdfFitScale(naturalViewport.width, naturalViewport.height, renderSize)
      if (fitScale === null) return
      const viewport = page.getViewport({ scale: requestedZoom * fitScale })

      // Reuse one offscreen canvas; the visible canvas remains untouched until
      // this complete raster has passed the generation and size checks.
      const target = (pdfRenderCanvas ??= document.createElement('canvas'))
      target.width = Math.max(1, Math.round(viewport.width))
      target.height = Math.max(1, Math.round(viewport.height))
      const context = target.getContext('2d')
      if (!context) return

      const renderTask = page.render({ canvasContext: context, viewport })
      activeRenderTask = renderTask
      renderBarrier = renderTask.promise.then(
        () => undefined,
        () => undefined
      )
      await renderTask.promise
      if (requestId !== renderRequestId) return

      const currentSize = measurePdfContentBox(pdfScrollEl)
      if (
        renderGeneration !== pdfSizeGeneration ||
        !isPdfContentSizeEqual(renderSize, currentSize)
      ) {
        schedulePdfRender()
        return
      }

      const visibleContext = canvasEl.getContext('2d')
      if (!visibleContext) return
      canvasEl.width = target.width
      canvasEl.height = target.height
      canvasEl.style.width = `${target.width}px`
      canvasEl.style.height = `${target.height}px`
      visibleContext.drawImage(target, 0, 0)
      pdfCanvasW = target.width
      pdfCanvasH = target.height
      naturalW = naturalViewport.width
      naturalH = naturalViewport.height
      if (markupsEnabled || textSelection) {
        markupViewport = viewport as unknown as MarkupViewport
      }
      lastAppliedPdfRender = {
        size: renderSize,
        page: requestedPage,
        zoom: requestedZoom,
        fit: pdfFit,
        gutter: pdfGutter,
      }
      onDimensionsChange({ width: naturalViewport.width, height: naturalViewport.height })
      if (markupsEnabled || textSelection) {
        markupPageProxy = page
        markupPageNumber = requestedPage
        markupZoom = requestedZoom
        syncTextLayer(requestId)
      }
      onPageChange(requestedPage, totalPages)
    } catch (err) {
      if (requestId !== renderRequestId || isRenderCancellation(err)) return
      error = err instanceof Error ? err.message : labels.pdfRenderError
    } finally {
      if (requestId === renderRequestId) {
        activeRenderTask = null
      }
    }
  }

  function pdfZoomIn() {
    if (canPdfZoomIn) {
      pdfZoom = clampZoom(pdfZoom + ZOOM_STEP)
      renderPage()
    }
  }
  function pdfZoomOut() {
    if (canPdfZoomOut) {
      pdfZoom = clampZoom(pdfZoom - ZOOM_STEP)
      renderPage()
    }
  }

  // ── Effects ────────────────────────────────────────────────────────
  // Reset image zoom when the asset URL changes (crop, rotate, erase)
  $effect(() => {
    // Depend on assetUrl so zoom resets on every edit
    const _url = assetUrl
    if (type === 'image') {
      imageZoom = 1.0
      imageRotation = 0
    } else if (type === 'pdf') {
      imageRotation = pdfFineRotation
    }
  })

  $effect(() => {
    if (type === 'pdf' && imageRotation !== pdfFineRotation) {
      imageRotation = pdfFineRotation
    }
  })

  $effect(() => {
    if (type !== 'image') {
      naturalW = 0
      naturalH = 0
      return
    }
    if (!imgEl) return // Image element not mounted yet; don't zero dimensions
    measureImage()
  })

  // Back at 100% the image fits again and any zoom scrollbars are gone, so
  // refit once: the last fit may have been measured while they showed.
  $effect(() => {
    if (type === 'image' && imageZoom === 1) scheduleContainerMeasure()
  })

  $effect(() => {
    if (type === 'audio' || !containerEl) return
    scheduleContainerMeasure()
    const obs = new ResizeObserver(() => {
      scheduleContainerMeasure()
      if (type === 'pdf') {
        pdfSizeGeneration++
        const nextSize = measurePdfContentBox(pdfScrollEl)
        const changed = !isPdfContentSizeEqual(lastObservedPdfSize, nextSize)
        lastObservedPdfSize = nextSize
        if (changed) schedulePdfRender()
      }
    })
    // border-box: a scrollbar appearing or disappearing changes the content
    // box, not the border box. Watching the content box let zoom near an edge
    // oscillate: the bar shrank the fit, the overflow and the bar went away,
    // the fit grew back. Only a real resize of the viewer refits now.
    obs.observe(containerEl, { box: 'border-box' })
    return () => {
      obs.disconnect()
      cancelScheduledContainerMeasure()
      if (pdfResizeFrame !== null) {
        cancelAnimationFrame(pdfResizeFrame)
        pdfResizeFrame = null
      }
    }
  })

  $effect(() => {
    if (type !== 'pdf') {
      resetViewerState()
      return
    }
    // Read synchronously so the effect re-runs when the asset changes (pdf -> pdf)
    const url = assetUrl
    pdfZoom = 1.0
    pdfCanvasW = 0
    pdfCanvasH = 0
    naturalW = 0
    naturalH = 0
    if (pdfScrollEl) {
      pdfScrollEl.scrollLeft = 0
      pdfScrollEl.scrollTop = 0
    }
    activatePdfMode()
    void loadPdf(url)
    return () => {
      teardownPdf()
    }
  })

  $effect(() => {
    // Read the requested page and the page count before any early return:
    // `pdfDoc` is not reactive, so an effect that bails out before touching
    // them on its first run (the document is still loading) would never run
    // again, and paging would be ignored. `totalPages` turning non-zero is the
    // "document loaded" signal.
    const requestedPage = currentPage
    const pageCount = totalPages
    if (type !== 'pdf' || !pdfDoc || pageCount === 0) {
      return
    }

    const nextPage = Math.min(Math.max(requestedPage, 1), Math.max(pageCount, 1))
    if (nextPage === pdfPage) {
      return
    }

    pdfPage = nextPage
    void renderPage()
  })

  // ── Draft rendering ─────────────────────────────────────────────────
  const draftBox = $derived(draft ? toDraftBox(draft) : null)
  const draftUnderline = $derived(
    draft?.kind === 'underline'
      ? {
          x1: Math.min(draft.startX, draft.currentX),
          x2: Math.max(draft.startX, draft.currentX),
          y: draft.startY,
        }
      : null
  )
  const editBox = $derived(editDraft ? toEditBox(editDraft) : null)
</script>

<div
  class={[
    'document-viewer',
    {
      'document-viewer--editable': type === 'image' || type === 'pdf',
      'document-viewer--image': type === 'image',
    },
  ]}
  bind:this={containerEl}
>
  {#if type === 'image' || type === 'pdf'}
    <div
      class={[
        'document-viewer__toolbar-anchor',
        { 'document-viewer__toolbar-anchor--top': horizontalToolbar },
      ]}
    >
      <AnnotationToolbar
        bind:toolbarEl
        {readOnly}
        tool={annotationTool}
        {editTool}
        panActive={panToolActive}
        color={annotationColor}
        hasSelection={selectedAnnotationId !== null}
        {canUndo}
        {canRedo}
        colors={presetColors}
        onToolChange={handleToolbarToolChange}
        onEditToolChange={handleToolbarEditToolChange}
        onPanToggle={handlePanToggle}
        onColorChange={handleToolbarColorChange}
        onDeleteSelected={handleDeleteSelected}
        {onRotateLeft}
        {onRotateRight}
        fineRotationDegrees={imageRotation}
        {canFineRotateLeft}
        {canFineRotateRight}
        onFineRotate={adjustFineRotation}
        onFineRotateCommit={commitFineRotation}
        {onPreprocess}
        {preprocessDisabled}
        {onUnwarp}
        {unwarping}
        {onUndo}
        {onRedo}
        {onDuplicateAsset}
        {duplicateAssetDisabled}
        zoomPercent={Math.round((type === 'pdf' ? pdfZoom : imageZoom) * 100)}
        canZoomOut={type === 'pdf' ? canPdfZoomOut : canZoomOut}
        canZoomIn={type === 'pdf' ? canPdfZoomIn : canZoomIn}
        onZoomOut={type === 'pdf' ? pdfZoomOut : imageZoomOut}
        onZoomIn={type === 'pdf' ? pdfZoomIn : imageZoomIn}
        labels={{
          ...annotationToolbarLabels,
          zoomOut: labels.pdfZoomOut,
          zoomIn: labels.pdfZoomIn,
        }}
        markup={markupSection}
      />
    </div>
  {/if}

  {#if type === 'image'}
    <div class="document-viewer__image-stage">
      <div
        class="document-viewer__image-stage-sizer"
        style={`width:${displayW}px;height:${displayH}px;`}
      >
        <div
          class="document-viewer__image-stage-content"
          style={`width:${baseDisplayW}px;height:${baseDisplayH}px;transform: scale(${imageZoom});`}
        >
          <div
            class="document-viewer__image-rotator"
            data-testid="image-rotator"
            style={`width:${baseDisplayW}px;height:${baseDisplayH}px;transform: rotate(${imageRotation}deg);`}
          >
            {#key assetUrl}
              <img
                bind:this={imgEl}
                src={assetUrl}
                alt={labels.imageAlt}
                class="document-viewer__image"
                style={`width:${baseDisplayW}px;height:${baseDisplayH}px;`}
                onload={measureImage}
              />
            {/key}

            {#if hasRenderableBounds}
              <svg
                class="document-viewer__overlay"
                data-testid="annotation-overlay"
                role="application"
                aria-label={labels.imageOverlayAriaLabel}
                width={baseDisplayW}
                height={baseDisplayH}
                viewBox={`0 0 ${naturalW} ${naturalH}`}
                style={`--overlay-cursor: ${overlayCursor}`}
                onpointerdown={handleOverlayPointerDown}
                onpointermove={handleOverlayPointerMove}
                onpointerup={finishDraft}
                onpointercancel={cancelDrafts}
              >
                {#if canRenderLayoutOverlay}
                  {#each displayedLayoutRegions as region (region.id)}
                    {const isSelectedRegion = $derived(region.id === selectedLayoutRegionId)}
                    {const isHoveredRegion = $derived(region.id === hoveredLayoutRegionId)}
                    <rect
                      data-testid={`layout-overlay-${region.id}`}
                      class={[
                        'document-viewer__layout-region',
                        {
                          selected: isSelectedRegion,
                          hovered: isHoveredRegion,
                          editable: region.id === editableLayoutRegionId,
                        },
                      ]}
                      x={region.x}
                      y={region.y}
                      width={region.width}
                      height={region.height}
                      fill={getLayoutRegionFill(region, isSelectedRegion, isHoveredRegion)}
                      stroke={getLayoutRegionStroke(region, isSelectedRegion, isHoveredRegion)}
                      stroke-width={getLayoutRegionStrokeWidth(
                        region,
                        isSelectedRegion,
                        isHoveredRegion
                      )}
                      stroke-dasharray={getLayoutRegionStrokeDasharray(region, isSelectedRegion)}
                      vector-effect="non-scaling-stroke"
                      role="button"
                      tabindex="-1"
                      aria-label={labels.layoutRegionAriaLabel(region.label)}
                      style={!layoutOverlayInteractive ? 'pointer-events:none' : ''}
                      onpointerenter={() => handleLayoutRegionEnter(region.id)}
                      onpointerleave={handleLayoutRegionLeave}
                      onclick={(event) => {
                        event.stopPropagation()
                        handleLayoutRegionClick(region.id)
                      }}
                      onkeydown={(event) => handleLayoutRegionKeydown(event, region.id)}
                      onpointerdown={(event) => handleLayoutEditPointerDown(event, region, 'move')}
                    />
                    {#if region.id === editableLayoutRegionId && layoutOverlayInteractive}
                      {#each LAYOUT_RESIZE_HANDLES as handle (handle)}
                        {const center = $derived(layoutHandleCenter(region, handle))}
                        <rect
                          data-testid={`layout-edit-handle-${handle}`}
                          class="document-viewer__layout-handle"
                          x={layoutPx(center.x, 'x') - layoutHandleW / 2}
                          y={layoutPx(center.y, 'y') - layoutHandleH / 2}
                          width={layoutHandleW}
                          height={layoutHandleH}
                          vector-effect="non-scaling-stroke"
                          role="presentation"
                          style={`cursor:${layoutHandleCursor(handle)}`}
                          onpointerdown={(event) =>
                            handleLayoutEditPointerDown(event, region, handle)}
                        />
                      {/each}
                    {/if}
                  {/each}
                {/if}

                {#each visibleAnnotations as annotation (annotation.id)}
                  {#if annotation.kind === 'rectangle'}
                    <rect
                      data-testid={`annotation-shape-${annotation.id}`}
                      x={px(annotation.x, 'x')}
                      y={px(annotation.y, 'y')}
                      width={px(annotation.width, 'x')}
                      height={px(annotation.height, 'y')}
                      fill={annotation.color}
                      fill-opacity="0.2"
                      stroke={annotation.id === selectedAnnotationId
                        ? 'var(--color-text-primary)'
                        : annotation.color}
                      stroke-width={annotation.id === selectedAnnotationId ? 2 : 1.5}
                      vector-effect="non-scaling-stroke"
                      style={editTool !== 'none' || panToolActive ? 'pointer-events:none' : ''}
                      role="button"
                      tabindex="-1"
                      aria-label={labels.annotationAriaLabel(annotation.id)}
                      onclick={(event) => {
                        event.stopPropagation()
                        handleShapeClick(annotation.id)
                      }}
                      onkeydown={(event) => handleShapeKeydown(event, annotation.id)}
                      onpointerdown={(event) => handleShapePointerDown(event, annotation.id)}
                    />
                  {:else}
                    <g style={editTool !== 'none' || panToolActive ? 'pointer-events:none' : ''}>
                      <rect
                        data-testid={`annotation-hitbox-${annotation.id}`}
                        x={px(annotation.x, 'x')}
                        y={px(annotation.y, 'y')}
                        width={px(annotation.width, 'x')}
                        height={px(annotation.height, 'y')}
                        fill="transparent"
                        role="button"
                        tabindex="-1"
                        aria-label={labels.annotationAriaLabel(annotation.id)}
                        onclick={(event) => {
                          event.stopPropagation()
                          handleShapeClick(annotation.id)
                        }}
                        onkeydown={(event) => handleShapeKeydown(event, annotation.id)}
                        onpointerdown={(event) => handleShapePointerDown(event, annotation.id)}
                      />
                      <line
                        data-testid={`annotation-shape-${annotation.id}`}
                        x1={px(annotation.x, 'x')}
                        y1={px(annotation.y + annotation.height / 2, 'y')}
                        x2={px(annotation.x + annotation.width, 'x')}
                        y2={px(annotation.y + annotation.height / 2, 'y')}
                        stroke={annotation.id === selectedAnnotationId
                          ? 'var(--color-text-primary)'
                          : annotation.color}
                        stroke-width={UNDERLINE_STROKE_PX}
                        stroke-linecap="round"
                        vector-effect="non-scaling-stroke"
                        role="button"
                        tabindex="-1"
                        aria-label={labels.annotationAriaLabel(annotation.id)}
                        onclick={(event) => {
                          event.stopPropagation()
                          handleShapeClick(annotation.id)
                        }}
                        onkeydown={(event) => handleShapeKeydown(event, annotation.id)}
                        onpointerdown={(event) => handleShapePointerDown(event, annotation.id)}
                      />
                    </g>
                  {/if}
                {/each}

                {#if draftBox && draft?.kind === 'rectangle'}
                  <rect
                    x={px(draftBox.x, 'x')}
                    y={px(draftBox.y, 'y')}
                    width={px(draftBox.width, 'x')}
                    height={px(draftBox.height, 'y')}
                    fill={annotationColor}
                    fill-opacity="0.14"
                    stroke={annotationColor}
                    stroke-dasharray="6 4"
                    stroke-width="1.5"
                    vector-effect="non-scaling-stroke"
                  />
                {/if}

                {#if draftUnderline}
                  <line
                    x1={px(draftUnderline.x1, 'x')}
                    y1={px(draftUnderline.y, 'y')}
                    x2={px(draftUnderline.x2, 'x')}
                    y2={px(draftUnderline.y, 'y')}
                    stroke={annotationColor}
                    stroke-width={UNDERLINE_STROKE_PX}
                    stroke-dasharray="6 4"
                    stroke-linecap="round"
                    vector-effect="non-scaling-stroke"
                  />
                {/if}

                {#if editDraft}
                  {const ebox = $derived(toEditBox(editDraft))}
                  {const isCrop = $derived(editTool === 'crop')}
                  {const editColor = $derived(
                    isCrop ? 'var(--color-success)' : 'var(--color-danger)'
                  )}
                  {const editLabel = $derived(
                    isCrop ? labels.cropRegionAriaLabel : labels.eraseRegionAriaLabel
                  )}
                  {#if ebox.width > 0.001 && ebox.height > 0.001}
                    <rect
                      x={0}
                      y={0}
                      width={naturalW}
                      height={px(ebox.y, 'y')}
                      fill="rgba(0,0,0,0.35)"
                    />
                    <rect
                      x={0}
                      y={px(ebox.y, 'y')}
                      width={px(ebox.x, 'x')}
                      height={px(ebox.height, 'y')}
                      fill="rgba(0,0,0,0.35)"
                    />
                    <rect
                      x={px(ebox.x + ebox.width, 'x')}
                      y={px(ebox.y, 'y')}
                      width={naturalW - px(ebox.x + ebox.width, 'x')}
                      height={px(ebox.height, 'y')}
                      fill="rgba(0,0,0,0.35)"
                    />
                    <rect
                      x={0}
                      y={px(ebox.y + ebox.height, 'y')}
                      width={naturalW}
                      height={naturalH - px(ebox.y + ebox.height, 'y')}
                      fill="rgba(0,0,0,0.35)"
                    />
                  {/if}
                  <rect
                    data-testid="edit-selection-rect"
                    x={px(ebox.x, 'x')}
                    y={px(ebox.y, 'y')}
                    width={px(ebox.width, 'x')}
                    height={px(ebox.height, 'y')}
                    fill={isCrop ? 'rgba(22,163,74,0.08)' : 'rgba(220,38,38,0.08)'}
                    stroke={editColor}
                    stroke-width="2"
                    stroke-dasharray="8 4"
                    vector-effect="non-scaling-stroke"
                    role="img"
                    aria-label={editLabel}
                  />
                {/if}
              </svg>
            {/if}
          </div>
        </div>
      </div>
    </div>
  {:else if type === 'audio'}
    <AudioPlayer
      src={assetUrl}
      fallbackBlobLoader={audioPlayerFallbackBlobLoader}
      startAtSeconds={audioStartAtSeconds}
      labels={{
        skipBack: labels.audioSkipBack,
        play: labels.audioPlay,
        pause: labels.audioPause,
        skipForward: labels.audioSkipForward,
        seek: labels.audioSeek,
        volume: labels.audioVolume,
      }}
    />
  {:else}
    {#if loading}
      <div class="document-viewer__loading" data-testid="pdf-loading">
        <span class="document-viewer__spinner" aria-hidden="true"></span>
        <span>{labels.pdfLoading}</span>
      </div>
    {/if}

    {#if error}
      <div class="document-viewer__error" data-testid="pdf-error" role="alert">{error}</div>
    {/if}

    <div
      class={[
        'document-viewer__canvas-container',
        { 'document-viewer__canvas-container--centered': pdfFit === 'width' },
      ]}
      data-testid="pdf-scroll-container"
      bind:this={pdfScrollEl}
    >
      <div
        class="document-viewer__pdf-stage"
        data-testid="pdf-stage"
        style={`width:${pdfRotatedW}px;height:${pdfRotatedH}px;`}
      >
        <div
          class="document-viewer__pdf-rotator"
          data-testid="pdf-rotator"
          style={`width:${pdfCropW}px;height:${pdfCropH}px;transform:translate(-50%,-50%) rotate(${pdfTotalRotation}deg);`}
        >
          <div
            class="document-viewer__pdf-crop-frame"
            style={`width:${pdfCropW}px;height:${pdfCropH}px;`}
          >
            <div
              class="document-viewer__pdf-surface"
              style={`width:${pdfCanvasW}px;height:${pdfCanvasH}px;transform:translate(${-pdfCropOffsetX}px,${-pdfCropOffsetY}px);`}
            >
              <canvas bind:this={canvasEl} data-testid="pdf-canvas"></canvas>

              {#if (markupsEnabled || textSelection) && markupViewport}
                <PdfMarkupLayer
                  viewport={markupViewport}
                  pageIndex={markupPageNumber - 1}
                  markups={markups ?? []}
                  tool={markupsEnabled ? activeMarkupTool : 'select'}
                  color={activeMarkupColor}
                  palette={markupPalette}
                  selectedId={selectedMarkupId}
                  labels={markupLabels}
                  onTextLayerMount={handleTextLayerMount}
                  onSelect={onMarkupSelect}
                  onCreate={handleMarkupCreate}
                  onGeometryChange={handleMarkupGeometryChange}
                  onDelete={onMarkupDelete}
                />
              {/if}

              {#if hasRenderableBounds}
                <svg
                  class="document-viewer__overlay"
                  data-testid="annotation-overlay"
                  role="application"
                  aria-label={labels.imageOverlayAriaLabel}
                  width={pdfCanvasW}
                  height={pdfCanvasH}
                  viewBox={`0 0 ${naturalW} ${naturalH}`}
                  style={`--overlay-cursor: ${overlayCursor};${editTool !== 'none' ? 'pointer-events:none;' : ''}`}
                  onpointerdown={handleOverlayPointerDown}
                  onpointermove={handleOverlayPointerMove}
                  onpointerup={finishDraft}
                  onpointercancel={cancelDrafts}
                >
                  {#if canRenderLayoutOverlay}
                    {#each displayedLayoutRegions as region (region.id)}
                      {const isSelectedRegion = $derived(region.id === selectedLayoutRegionId)}
                      {const isHoveredRegion = $derived(region.id === hoveredLayoutRegionId)}
                      <rect
                        data-testid={`layout-overlay-${region.id}`}
                        class={[
                          'document-viewer__layout-region',
                          {
                            selected: isSelectedRegion,
                            hovered: isHoveredRegion,
                            editable: region.id === editableLayoutRegionId,
                          },
                        ]}
                        x={layoutPx(region.x, 'x')}
                        y={layoutPx(region.y, 'y')}
                        width={layoutPx(region.width, 'x')}
                        height={layoutPx(region.height, 'y')}
                        fill={getLayoutRegionFill(region, isSelectedRegion, isHoveredRegion)}
                        stroke={getLayoutRegionStroke(region, isSelectedRegion, isHoveredRegion)}
                        stroke-width={getLayoutRegionStrokeWidth(
                          region,
                          isSelectedRegion,
                          isHoveredRegion
                        )}
                        stroke-dasharray={getLayoutRegionStrokeDasharray(region, isSelectedRegion)}
                        vector-effect="non-scaling-stroke"
                        role="button"
                        tabindex="-1"
                        aria-label={labels.layoutRegionAriaLabel(region.label)}
                        style={!layoutOverlayInteractive ? 'pointer-events:none' : ''}
                        onpointerenter={() => handleLayoutRegionEnter(region.id)}
                        onpointerleave={handleLayoutRegionLeave}
                        onclick={(event) => {
                          event.stopPropagation()
                          handleLayoutRegionClick(region.id)
                        }}
                        onkeydown={(event) => handleLayoutRegionKeydown(event, region.id)}
                        onpointerdown={(event) =>
                          handleLayoutEditPointerDown(event, region, 'move')}
                      />
                      {#if region.id === editableLayoutRegionId && layoutOverlayInteractive}
                        {#each LAYOUT_RESIZE_HANDLES as handle (handle)}
                          {const center = $derived(layoutHandleCenter(region, handle))}
                          <rect
                            data-testid={`layout-edit-handle-${handle}`}
                            class="document-viewer__layout-handle"
                            x={layoutPx(center.x, 'x') - layoutHandleW / 2}
                            y={layoutPx(center.y, 'y') - layoutHandleH / 2}
                            width={layoutHandleW}
                            height={layoutHandleH}
                            vector-effect="non-scaling-stroke"
                            role="presentation"
                            style={`cursor:${layoutHandleCursor(handle)}`}
                            onpointerdown={(event) =>
                              handleLayoutEditPointerDown(event, region, handle)}
                          />
                        {/each}
                      {/if}
                    {/each}
                  {/if}

                  {#each pdfErasures as erasure (erasure.id)}
                    <rect
                      data-testid={`document-erasure-${erasure.id}`}
                      x={px(erasure.x, 'x')}
                      y={px(erasure.y, 'y')}
                      width={px(erasure.width, 'x')}
                      height={px(erasure.height, 'y')}
                      fill={erasure.color || '#ffffff'}
                      pointer-events="none"
                    />
                  {/each}

                  {#each visibleAnnotations as annotation (annotation.id)}
                    {#if annotation.kind === 'rectangle'}
                      <rect
                        data-testid={`annotation-shape-${annotation.id}`}
                        x={px(annotation.x, 'x')}
                        y={px(annotation.y, 'y')}
                        width={px(annotation.width, 'x')}
                        height={px(annotation.height, 'y')}
                        fill={annotation.color}
                        fill-opacity="0.2"
                        stroke={annotation.id === selectedAnnotationId
                          ? 'var(--color-text-primary)'
                          : annotation.color}
                        stroke-width={annotation.id === selectedAnnotationId ? 2 : 1.5}
                        vector-effect="non-scaling-stroke"
                        style={editTool !== 'none' || panToolActive ? 'pointer-events:none' : ''}
                        role="button"
                        tabindex="-1"
                        aria-label={labels.annotationAriaLabel(annotation.id)}
                        onclick={(event) => {
                          event.stopPropagation()
                          handleShapeClick(annotation.id)
                        }}
                        onkeydown={(event) => handleShapeKeydown(event, annotation.id)}
                        onpointerdown={(event) => handleShapePointerDown(event, annotation.id)}
                      />
                    {:else}
                      <g style={editTool !== 'none' || panToolActive ? 'pointer-events:none' : ''}>
                        <rect
                          data-testid={`annotation-hitbox-${annotation.id}`}
                          x={px(annotation.x, 'x')}
                          y={px(annotation.y, 'y')}
                          width={px(annotation.width, 'x')}
                          height={px(annotation.height, 'y')}
                          fill="transparent"
                          role="button"
                          tabindex="-1"
                          aria-label={labels.annotationAriaLabel(annotation.id)}
                          onclick={(event) => {
                            event.stopPropagation()
                            handleShapeClick(annotation.id)
                          }}
                          onkeydown={(event) => handleShapeKeydown(event, annotation.id)}
                          onpointerdown={(event) => handleShapePointerDown(event, annotation.id)}
                        />
                        <line
                          data-testid={`annotation-shape-${annotation.id}`}
                          x1={px(annotation.x, 'x')}
                          y1={px(annotation.y + annotation.height / 2, 'y')}
                          x2={px(annotation.x + annotation.width, 'x')}
                          y2={px(annotation.y + annotation.height / 2, 'y')}
                          stroke={annotation.id === selectedAnnotationId
                            ? 'var(--color-text-primary)'
                            : annotation.color}
                          stroke-width={UNDERLINE_STROKE_PX}
                          stroke-linecap="round"
                          vector-effect="non-scaling-stroke"
                          role="button"
                          tabindex="-1"
                          aria-label={labels.annotationAriaLabel(annotation.id)}
                          onclick={(event) => {
                            event.stopPropagation()
                            handleShapeClick(annotation.id)
                          }}
                          onkeydown={(event) => handleShapeKeydown(event, annotation.id)}
                          onpointerdown={(event) => handleShapePointerDown(event, annotation.id)}
                        />
                      </g>
                    {/if}
                  {/each}

                  {#if draftBox && draft?.kind === 'rectangle'}
                    <rect
                      x={px(draftBox.x, 'x')}
                      y={px(draftBox.y, 'y')}
                      width={px(draftBox.width, 'x')}
                      height={px(draftBox.height, 'y')}
                      fill={annotationColor}
                      fill-opacity="0.14"
                      stroke={annotationColor}
                      stroke-dasharray="6 4"
                      stroke-width="1.5"
                      vector-effect="non-scaling-stroke"
                    />
                  {/if}

                  {#if draftUnderline}
                    <line
                      x1={px(draftUnderline.x1, 'x')}
                      y1={px(draftUnderline.y, 'y')}
                      x2={px(draftUnderline.x2, 'x')}
                      y2={px(draftUnderline.y, 'y')}
                      stroke={annotationColor}
                      stroke-width={UNDERLINE_STROKE_PX}
                      stroke-dasharray="6 4"
                      stroke-linecap="round"
                      vector-effect="non-scaling-stroke"
                    />
                  {/if}
                </svg>
              {/if}
            </div>
          </div>
        </div>

        {#if hasRenderableBounds && editTool !== 'none'}
          {const isCrop = $derived(editTool === 'crop')}
          {const editColor = $derived(isCrop ? 'var(--color-success)' : 'var(--color-danger)')}
          <svg
            class="document-viewer__overlay document-viewer__pdf-edit-overlay"
            data-testid="pdf-edit-overlay"
            data-coordinate-space="pdf-viewport"
            role="application"
            aria-label={labels.imageOverlayAriaLabel}
            width={pdfRotatedW}
            height={pdfRotatedH}
            viewBox={`0 0 ${pdfRotatedW} ${pdfRotatedH}`}
            style={`--overlay-cursor: ${overlayCursor}`}
            onpointerdown={handleOverlayPointerDown}
            onpointermove={handleOverlayPointerMove}
            onpointerup={finishDraft}
            onpointercancel={cancelDrafts}
          >
            {#if editBox}
              <rect
                data-testid="edit-selection-rect"
                x={Math.round(editBox.x * pdfRotatedW)}
                y={Math.round(editBox.y * pdfRotatedH)}
                width={Math.round(editBox.width * pdfRotatedW)}
                height={Math.round(editBox.height * pdfRotatedH)}
                fill={isCrop ? 'rgba(22,163,74,0.08)' : 'rgba(220,38,38,0.08)'}
                stroke={editColor}
                stroke-width="2"
                stroke-dasharray="8 4"
                vector-effect="non-scaling-stroke"
                role="img"
                aria-label={isCrop ? labels.cropRegionAriaLabel : labels.eraseRegionAriaLabel}
              />
            {/if}
          </svg>
        {/if}
      </div>
    </div>
  {/if}
</div>

<style>
  .document-viewer {
    display: flex;
    flex-direction: column;
    height: 100%;
    min-height: 0;
    background-color: transparent;
    border: 0;
    border-radius: 0;
    overflow: hidden;
  }

  .document-viewer--editable {
    position: relative;
    flex: 1;
  }

  .document-viewer--image {
    position: relative;
    flex: 1;
    overflow: auto;
    padding: 0;
    /* Sin `scrollbar-gutter`: `stable both-edges` reservaba una franja muerta
       en cada borde del scroller, así que la barra horizontal quedaba metida
       hacia adentro y no alcanzaba el borde del panel. */

    /* `safe` centra mientras la imagen entra y cae a `start` cuando desborda:
       `align-items: center` a secas repartiría el desborde a ambos lados. El
       eje vertical no se toca acá, para no mover la barra de herramientas. */
    align-items: safe center;
  }

  .document-viewer__toolbar-anchor {
    position: sticky;
    top: 0;
    left: 0;
    right: 0;
    z-index: 3;
    display: flex;
    justify-content: flex-end;
    align-items: flex-start;
    gap: var(--space-2);
    width: 100%;
    inline-size: 100%;
    max-width: 100%;
    box-sizing: border-box;
    pointer-events: none;
    height: 0;
    min-height: 0;
    padding: 0 var(--space-2) 0 0;
  }

  .document-viewer__toolbar-anchor--top {
    height: auto;
    flex: none;
    padding: 0;
    justify-content: safe center;
  }

  /* El centrado horizontal lo resuelve el scroller con alineación `safe`. El
     vertical va con `margin-block: auto`, que absorbe solo espacio libre
     positivo: la barra de herramientas queda arriba y, al desbordar, el margen
     se resuelve a cero sin dejar nada fuera del recorrido. */
  .document-viewer__image-stage {
    position: relative;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    margin-block: auto;
  }

  .document-viewer__image-stage-sizer {
    position: relative;
    flex: 0 0 auto;
  }

  .document-viewer__image-stage-content {
    position: relative;
    transform-origin: top left;
  }

  .document-viewer__image-rotator {
    position: relative;
    transform-origin: center center;
    transition: transform var(--duration-fast) linear;
  }

  .document-viewer__image {
    display: block;
    flex-shrink: 0;
  }

  .document-viewer__overlay {
    position: absolute;
    inset: 0;
    cursor: var(--overlay-cursor, crosshair);
  }

  .document-viewer__layout-region {
    transition:
      fill var(--transition-base),
      stroke var(--transition-base),
      stroke-width var(--transition-base);
  }

  .document-viewer__layout-region.editable {
    cursor: move;
    transition: none;
  }

  .document-viewer__layout-handle {
    fill: var(--color-surface);
    stroke: var(--viewer-layout-block);
    stroke-width: 1.5;
    touch-action: none;
  }

  .document-viewer__canvas-container {
    flex: 1;
    min-width: 0;
    min-height: 0;
    display: flex;
    align-items: flex-start;
    justify-content: flex-start;
    overflow: auto;
    box-sizing: border-box;
    padding: var(--space-4);
  }

  /* `safe` keeps a page wider than the pane scrollable from its left edge. */
  .document-viewer__canvas-container--centered {
    justify-content: safe center;
    /* A reader's desk: a tinted backdrop the white sheet stands out from, on
       every theme. */
    background: color-mix(in srgb, var(--color-text-primary) 6%, var(--color-surface));
  }

  /* A reading page needs an edge: on a light theme the white sheet otherwise
     melts into the pane. */
  .document-viewer__canvas-container--centered .document-viewer__pdf-stage {
    /* Separate properties: some themes set --shadow-md to none, and none in a
       shadow list would void the edge too. */
    outline: 1px solid color-mix(in srgb, var(--color-text-primary) 12%, transparent);
    box-shadow: var(--shadow-md);
  }

  .document-viewer__pdf-stage {
    position: relative;
    flex: 0 0 auto;
  }

  /* Like the image stage, absorb only spare space. At high zoom the
     margins collapse to zero so the top and left edges stay reachable. */
  .document-viewer__canvas-container:not(.document-viewer__canvas-container--centered)
    .document-viewer__pdf-stage {
    margin: auto;
  }

  .document-viewer__pdf-edit-overlay {
    z-index: 2;
  }

  .document-viewer__pdf-rotator {
    position: absolute;
    left: 50%;
    top: 50%;
    transform-origin: center;
    transition: transform var(--duration-fast) linear;
  }

  .document-viewer__pdf-crop-frame {
    position: relative;
    overflow: hidden;
  }

  .document-viewer__pdf-surface {
    position: absolute;
    left: 0;
    top: 0;
    transform-origin: top left;
  }

  .document-viewer__pdf-surface > canvas {
    display: block;
    flex: 0 0 auto;
  }

  .document-viewer__loading {
    display: flex;
    align-items: center;
    justify-content: center;
    gap: var(--space-2);
    padding: var(--space-6);
    color: var(--color-text-secondary);
    font-family: var(--font-ui);
    font-size: var(--font-size-md);
  }

  .document-viewer__spinner {
    width: 16px;
    height: 16px;
    border: 2px solid currentColor;
    border-right-color: transparent;
    border-radius: var(--radius-full);
    animation: spin var(--duration-spin) linear infinite;
  }

  .document-viewer__error {
    padding: var(--space-4);
    color: var(--color-danger);
    font-family: var(--font-ui);
    font-size: var(--font-size-md);
    text-align: center;
  }

  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }
</style>
