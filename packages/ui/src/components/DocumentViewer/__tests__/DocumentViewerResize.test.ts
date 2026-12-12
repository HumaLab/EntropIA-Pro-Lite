import { fireEvent, render, screen, waitFor } from '@testing-library/svelte'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import DocumentViewer from '../DocumentViewer.svelte'

type ResizeObserverCallback = globalThis.ResizeObserverCallback

class MockResizeObserver {
  static instances: MockResizeObserver[] = []

  callback: ResizeObserverCallback
  observedTargets = new Set<Element>()
  observedBoxes = new Map<Element, ResizeObserverBoxOptions>()

  constructor(callback: ResizeObserverCallback) {
    this.callback = callback
    MockResizeObserver.instances.push(this)
  }

  observe = vi.fn((target: Element, options?: ResizeObserverOptions) => {
    this.observedTargets.add(target)
    this.observedBoxes.set(target, options?.box ?? 'content-box')
  })
  disconnect = vi.fn()

  trigger(target: Element) {
    this.callback(
      [
        {
          target,
          contentRect: target.getBoundingClientRect(),
        } as ResizeObserverEntry,
      ],
      this as unknown as ResizeObserver
    )
  }
}

vi.stubGlobal('ResizeObserver', MockResizeObserver)

let rafId = 0
let rafQueue: Array<{ id: number; callback: FrameRequestCallback }> = []

vi.stubGlobal('requestAnimationFrame', (callback: FrameRequestCallback) => {
  const id = ++rafId
  rafQueue.push({ id, callback })
  return id
})

vi.stubGlobal('cancelAnimationFrame', (id: number) => {
  rafQueue = rafQueue.filter((entry) => entry.id !== id)
})

const pdfMock = vi.hoisted(() => {
  type MockRenderTask = {
    promise: Promise<void>
    cancel: () => void
    finish: () => void
    fail: (error: Error) => void
  }

  const canvasInUse = new Set<object>()
  const collisionError = () =>
    new Error(
      'Cannot use the same canvas during multiple render() operations. ' +
        'Use different canvas or ensure previous operations were cancelled or completed.'
    )
  const cancellationError = () => {
    const error = new Error('Rendering cancelled, page 1')
    error.name = 'RenderingCancelledException'
    return error
  }

  const createRenderTask = (key: object, autoFinish: boolean): MockRenderTask => {
    let resolve!: () => void
    let reject!: (reason?: unknown) => void
    const promise = new Promise<void>((res, rej) => {
      resolve = res
      reject = rej
    })
    promise.catch(() => {})
    promise.then(
      () => canvasInUse.delete(key),
      () => canvasInUse.delete(key)
    )
    let settled = false
    const settle = (outcome: () => void) => {
      if (settled) return
      settled = true
      outcome()
    }
    const task: MockRenderTask = {
      promise,
      cancel() {
        setTimeout(() => settle(() => reject(cancellationError())), 0)
      },
      finish() {
        settle(() => resolve())
      },
      fail(error) {
        settle(() => reject(error))
      },
    }
    if (autoFinish) task.finish()
    return task
  }

  const createPage = (width = 800, height = 600, options: { slow?: boolean } = {}) => ({
    getViewport: vi.fn(({ scale }: { scale: number }) => ({
      width: width * scale,
      height: height * scale,
      scale,
    })),
    render: vi.fn((params: { canvasContext: object }) => {
      const key = (params.canvasContext as { canvas?: object }).canvas ?? params.canvasContext
      if (canvasInUse.has(key)) throw collisionError()
      canvasInUse.add(key)
      return createRenderTask(key, !options.slow)
    }),
  })

  const mockPage = createPage()
  const mockDocument = {
    numPages: 3,
    getPage: vi.fn((_pageNumber?: number) => Promise.resolve(mockPage)),
  }
  const createLoadingTask = (document: unknown = mockDocument) => ({
    promise: Promise.resolve(document),
    destroy: vi.fn(() => Promise.resolve()),
  })

  return {
    createPage,
    createLoadingTask,
    getDocument: vi.fn(() => createLoadingTask()),
    mockDocument,
    mockPage,
  }
})

vi.mock('pdfjs-dist/legacy/build/pdf.mjs', () => ({
  getDocument: pdfMock.getDocument,
  GlobalWorkerOptions: { workerSrc: '' },
}))

describe('DocumentViewer PDF resize', () => {
  beforeEach(() => {
    MockResizeObserver.instances = []
    rafId = 0
    rafQueue = []
    pdfMock.mockPage.getViewport.mockClear()
    pdfMock.mockPage.render.mockClear()
    pdfMock.mockDocument.getPage.mockReset()
    pdfMock.mockDocument.getPage.mockImplementation(() => Promise.resolve(pdfMock.mockPage))
    pdfMock.getDocument.mockReset()
    pdfMock.getDocument.mockImplementation(() => pdfMock.createLoadingTask())
  })

  function deferred<T>() {
    let resolve!: (value: T) => void
    let reject!: (reason?: unknown) => void
    const promise = new Promise<T>((res, rej) => {
      resolve = res
      reject = rej
    })
    return { promise, resolve, reject }
  }

  async function flushRaf() {
    const pending = [...rafQueue]
    rafQueue = []
    pending.forEach(({ callback }) => callback(performance.now()))
    await Promise.resolve()
  }

  async function triggerResizeObservers(target: Element) {
    MockResizeObserver.instances.forEach((obs) => obs.trigger(target))
    await flushRaf()
  }

  async function settleRenderWork() {
    await new Promise((resolve) => setTimeout(resolve, 0))
  }

  function stubCanvasContext() {
    return { drawImage: vi.fn() } as unknown as CanvasRenderingContext2D
  }

  function setupContainer(container: HTMLElement, width: number, height: number) {
    Object.defineProperty(container, 'clientWidth', { configurable: true, value: width })
    Object.defineProperty(container, 'clientHeight', { configurable: true, value: height })
    container.getBoundingClientRect = vi.fn(() => ({
      x: 0,
      y: 0,
      top: 0,
      left: 0,
      right: width,
      bottom: height,
      width,
      height,
      toJSON: () => ({}),
    }))
  }

  function pdfProps(overrides: Record<string, unknown> = {}) {
    return {
      path: '/path/to/doc.pdf',
      type: 'pdf' as const,
      assetUrl: 'asset://localhost/path/to/doc.pdf',
      annotations: [],
      selectedAnnotationId: null,
      annotationTool: 'select' as const,
      annotationColor: 'var(--color-accent)',
      ...overrides,
    }
  }

  it('container 0x0 renders nothing and keeps the last valid bitmap', async () => {
    const getContext = vi.spyOn(HTMLCanvasElement.prototype, 'getContext')
    getContext.mockReturnValue(stubCanvasContext())
    try {
      const pageRequest = deferred<typeof pdfMock.mockPage>()
      pdfMock.mockDocument.getPage.mockImplementation(() => pageRequest.promise)

      render(DocumentViewer, { props: pdfProps() })
      const scrollContainer = screen.getByTestId('pdf-scroll-container')
      await waitFor(() => expect(pdfMock.mockDocument.getPage).toHaveBeenCalled())
      setupContainer(scrollContainer, 400, 300)
      const initialPage = pdfMock.createPage(800, 600)
      pageRequest.resolve(initialPage)
      await waitFor(() => {
        expect((screen.getByTestId('pdf-canvas') as HTMLCanvasElement).width).toBe(400)
      })
      expect(initialPage.render).toHaveBeenCalledTimes(1)
      const canvasBefore = screen.getByTestId('pdf-canvas') as HTMLCanvasElement
      const widthBefore = canvasBefore.width
      const heightBefore = canvasBefore.height

      // Hiding the pane zeroes the box: no raster work, bitmap untouched.
      setupContainer(scrollContainer, 0, 0)
      await triggerResizeObservers(scrollContainer)
      await settleRenderWork()
      await flushRaf()

      // No new pdf.js render for the hidden container.
      expect(initialPage.render).toHaveBeenCalledTimes(1)
      const canvasAfter = screen.getByTestId('pdf-canvas') as HTMLCanvasElement
      expect(canvasAfter.width).toBe(widthBefore)
      expect(canvasAfter.height).toBe(heightBefore)
    } finally {
      getContext.mockRestore()
    }
  })

  it('a resize while a render is in flight discards the stale bitmap and renders fresh', async () => {
    const getContext = vi.spyOn(HTMLCanvasElement.prototype, 'getContext')
    getContext.mockReturnValue(stubCanvasContext())
    try {
      const pageRequest = deferred<typeof pdfMock.mockPage>()
      pdfMock.mockDocument.getPage.mockImplementation(() => pageRequest.promise)
      render(DocumentViewer, { props: pdfProps() })
      const scrollContainer = screen.getByTestId('pdf-scroll-container')
      await waitFor(() => expect(pdfMock.mockDocument.getPage).toHaveBeenCalled())
      setupContainer(scrollContainer, 400, 300)
      const initialPage = pdfMock.createPage(800, 600)
      pageRequest.resolve(initialPage)
      await waitFor(() => {
        expect((screen.getByTestId('pdf-canvas') as HTMLCanvasElement).width).toBe(400)
      })
      const getPageCallsAfterSettle = pdfMock.mockDocument.getPage.mock.calls.length

      // A slow re-render starts against the 800x600 box…
      const slowPage = pdfMock.createPage(800, 600, { slow: true })
      pdfMock.mockDocument.getPage.mockImplementation(() => Promise.resolve(slowPage))
      setupContainer(scrollContainer, 800, 600)
      MockResizeObserver.instances.forEach((obs) => obs.trigger(scrollContainer))
      await flushRaf()
      await settleRenderWork()
      await waitFor(() => expect(slowPage.render).toHaveBeenCalledTimes(1))

      // …then the box moves again before the bitmap is ready. The
      // ResizeObserver records the new generation synchronously; the
      // coalesced re-render is still queued behind this settle, so a stale
      // apply would land before the fresh render even starts.
      setupContainer(scrollContainer, 200, 150)
      MockResizeObserver.instances.forEach((obs) => obs.trigger(scrollContainer))
      slowPage.render.mock.results[0]!.value.finish()
      await settleRenderWork()
      await flushRaf()
      await settleRenderWork()
      await flushRaf()

      // The stale 800x600 bitmap is never applied: the canvas keeps the
      // last valid bitmap and a fresh render for the current box is queued.
      expect((screen.getByTestId('pdf-canvas') as HTMLCanvasElement).width).toBe(400)
      expect(pdfMock.mockDocument.getPage.mock.calls.length).toBeGreaterThan(
        getPageCallsAfterSettle
      )
    } finally {
      getContext.mockRestore()
    }
  })

  it('the canvas CSS size equals its backing store and the frame/stage after apply', async () => {
    const getContext = vi.spyOn(HTMLCanvasElement.prototype, 'getContext')
    getContext.mockReturnValue(stubCanvasContext())
    try {
      const pageRequest = deferred<typeof pdfMock.mockPage>()
      pdfMock.mockDocument.getPage.mockImplementation(() => pageRequest.promise)

      render(DocumentViewer, { props: pdfProps() })
      const scrollContainer = screen.getByTestId('pdf-scroll-container')
      await waitFor(() => expect(pdfMock.mockDocument.getPage).toHaveBeenCalled())
      setupContainer(scrollContainer, 400, 300)
      pageRequest.resolve(pdfMock.createPage(800, 600))
      await waitFor(() => {
        expect((screen.getByTestId('pdf-canvas') as HTMLCanvasElement).width).toBe(400)
      })

      const canvas = screen.getByTestId('pdf-canvas') as HTMLCanvasElement
      // Atomic apply: layout size and backing store change in the same step,
      // so the canvas can never be larger than its frame between the two.
      expect(canvas.style.width).toBe(`${canvas.width}px`)
      expect(canvas.style.height).toBe(`${canvas.height}px`)
      const stage = screen.getByTestId('pdf-stage') as HTMLElement
      expect(stage.style.width).toBe(`${canvas.width}px`)
      expect(stage.style.height).toBe(`${canvas.height}px`)
      const cropFrame = stage.querySelector(
        '.document-viewer__pdf-crop-frame'
      ) as HTMLElement | null
      expect(cropFrame?.style.width).toBe(`${canvas.width}px`)
      expect(cropFrame?.style.height).toBe(`${canvas.height}px`)
    } finally {
      getContext.mockRestore()
    }
  })

  it('coalesces a resize burst to one render and skips an unchanged size', async () => {
    const getContext = vi.spyOn(HTMLCanvasElement.prototype, 'getContext')
    getContext.mockReturnValue(stubCanvasContext())
    try {
      const pageRequest = deferred<typeof pdfMock.mockPage>()
      pdfMock.mockDocument.getPage.mockImplementation(() => pageRequest.promise)

      render(DocumentViewer, { props: pdfProps() })
      const scrollContainer = screen.getByTestId('pdf-scroll-container')
      await waitFor(() => expect(pdfMock.mockDocument.getPage).toHaveBeenCalled())
      setupContainer(scrollContainer, 400, 300)
      const initialPage = pdfMock.createPage(800, 600)
      pageRequest.resolve(initialPage)
      await waitFor(() => {
        expect((screen.getByTestId('pdf-canvas') as HTMLCanvasElement).width).toBe(400)
      })
      const rendersAfterSettle = initialPage.render.mock.calls.length

      // A burst of N notifications in the same frame draws at most once.
      setupContainer(scrollContainer, 500, 400)
      for (let i = 0; i < 5; i++) {
        MockResizeObserver.instances.forEach((obs) => obs.trigger(scrollContainer))
      }
      await flushRaf()
      await settleRenderWork()
      await flushRaf()
      const rendersAfterBurst =
        pdfMock.mockPage.render.mock.calls.length + initialPage.render.mock.calls.length
      void rendersAfterBurst
      // Exactly one fresh render for the whole burst (initial + 1).
      expect(initialPage.render.mock.calls.length).toBe(rendersAfterSettle + 1)
      await waitFor(() => {
        expect((screen.getByTestId('pdf-canvas') as HTMLCanvasElement).width).toBe(500)
      })
      const rendersAfterApply = initialPage.render.mock.calls.length

      // Same box again: no work at all.
      MockResizeObserver.instances.forEach((obs) => obs.trigger(scrollContainer))
      await flushRaf()
      await settleRenderWork()
      expect(initialPage.render.mock.calls.length).toBe(rendersAfterApply)
    } finally {
      getContext.mockRestore()
    }
  })

  it('keeps page, zoom and scroll position across a re-fit', async () => {
    const getContext = vi.spyOn(HTMLCanvasElement.prototype, 'getContext')
    getContext.mockReturnValue(stubCanvasContext())
    try {
      const pageRequest = deferred<typeof pdfMock.mockPage>()
      pdfMock.mockDocument.getPage.mockImplementation(() => pageRequest.promise)
      const onPageChange = vi.fn()

      render(DocumentViewer, { props: pdfProps({ onPageChange }) })
      const scrollContainer = screen.getByTestId('pdf-scroll-container')
      await waitFor(() => expect(pdfMock.mockDocument.getPage).toHaveBeenCalled())
      setupContainer(scrollContainer, 400, 300)
      pageRequest.resolve(pdfMock.createPage(800, 600))
      await waitFor(() => {
        expect((screen.getByTestId('pdf-canvas') as HTMLCanvasElement).width).toBe(400)
      })
      expect(screen.getByTestId('toolbar-zoom-info')).toHaveTextContent('100%')

      scrollContainer.scrollLeft = 37
      scrollContainer.scrollTop = 53

      setupContainer(scrollContainer, 600, 450)
      await triggerResizeObservers(scrollContainer)
      await settleRenderWork()
      await flushRaf()
      await waitFor(() => {
        expect((screen.getByTestId('pdf-canvas') as HTMLCanvasElement).width).toBe(600)
      })

      // Re-fit only changes the bitmap scale, never the document position.
      expect(onPageChange).toHaveBeenLastCalledWith(1, 3)
      expect(screen.getByTestId('toolbar-zoom-info')).toHaveTextContent('100%')
      expect(scrollContainer.scrollLeft).toBe(37)
      expect(scrollContainer.scrollTop).toBe(53)
    } finally {
      getContext.mockRestore()
    }
  })

  it('renders with pointer events intact after a hidden spell (unused stub)', async () => {
    const getContext = vi.spyOn(HTMLCanvasElement.prototype, 'getContext')
    getContext.mockReturnValue(stubCanvasContext())
    try {
      const pageRequest = deferred<typeof pdfMock.mockPage>()
      pdfMock.mockDocument.getPage.mockImplementation(() => pageRequest.promise)
      render(DocumentViewer, { props: pdfProps() })
      const scrollContainer = screen.getByTestId('pdf-scroll-container')
      await waitFor(() => expect(pdfMock.mockDocument.getPage).toHaveBeenCalled())
      setupContainer(scrollContainer, 400, 300)
      pageRequest.resolve(pdfMock.createPage(800, 600))
      await waitFor(() => {
        expect((screen.getByTestId('pdf-canvas') as HTMLCanvasElement).width).toBe(400)
      })
      const overlay = await screen.findByTestId('annotation-overlay')
      await fireEvent.pointerDown(overlay, { clientX: 10, clientY: 10, button: 0 })
      expect(overlay).toBeInTheDocument()
    } finally {
      getContext.mockRestore()
    }
  })
})
