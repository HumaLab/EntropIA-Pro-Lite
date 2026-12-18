import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import {
  DOC_ORIENTATION_DOWNLOAD_PROGRESS_EVENT,
  DOC_QUAD_DOWNLOAD_PROGRESS_EVENT,
  UVDOC_DOWNLOAD_PROGRESS_EVENT,
  docOrientationModelStatus,
  docQuadModelStatus,
  downloadDocOrientationModel,
  downloadDocQuadModel,
  downloadUvdocModel,
  listenDocOrientationDownloadProgress,
  listenDocQuadDownloadProgress,
  listenUvdocDownloadProgress,
  needsOrientationDownload,
  preprocessImage,
  unwarpImage,
  uvdocModelStatus,
  summarizePreprocess,
  type PreprocessResult,
} from './image-preprocess'

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }))
vi.mock('@tauri-apps/api/event', () => ({ listen: vi.fn() }))

const ipc = vi.mocked(invoke)

beforeEach(() => {
  ipc.mockReset()
  vi.mocked(listen).mockReset()
})

describe('image preprocess commands', () => {
  it('runs preprocess_image with the relative path and returns its camelCase result', async () => {
    const result: PreprocessResult = {
      path: 'docs/a_v2.jpg',
      rotationDegrees: 90,
      orientationConfidence: 0.93,
      orientationAvailable: true,
      skewDegrees: 1.4,
      perspectiveCorrected: true,
      elapsedMs: 120,
    }
    ipc.mockResolvedValueOnce(result)

    await expect(preprocessImage('docs/a.jpg')).resolves.toEqual(result)
    expect(ipc.mock.calls).toEqual([['preprocess_image', { path: 'docs/a.jpg' }]])
  })

  it('reads the orientation model status', async () => {
    ipc.mockResolvedValueOnce({ installed: false, bundled: false, bytes: 6_714_052 })

    await expect(docOrientationModelStatus()).resolves.toEqual({
      installed: false,
      bundled: false,
      bytes: 6_714_052,
    })
    expect(ipc.mock.calls).toEqual([['doc_orientation_model_status']])
  })

  it('downloads the orientation model', async () => {
    ipc.mockResolvedValueOnce(undefined)

    await downloadDocOrientationModel()
    expect(ipc.mock.calls).toEqual([['download_doc_orientation_model']])
  })

  it('reads the DocQuadNet model status', async () => {
    ipc.mockResolvedValueOnce({ installed: false, bytes: 13_308_940 })

    await expect(docQuadModelStatus()).resolves.toEqual({ installed: false, bytes: 13_308_940 })
    expect(ipc.mock.calls).toEqual([['doc_quad_model_status']])
  })

  it('downloads the DocQuadNet model and returns its verified status', async () => {
    const status = { installed: true, bytes: 13_308_940 }
    ipc.mockResolvedValueOnce(status)

    await expect(downloadDocQuadModel()).resolves.toEqual(status)
    expect(ipc.mock.calls).toEqual([['download_doc_quad_model']])
  })

  it('forwards DocQuadNet download progress payloads and returns the unlisten function', async () => {
    const unlisten = vi.fn()
    let handler: ((event: { payload: unknown }) => void) | undefined
    vi.mocked(listen).mockImplementation(async (_name, callback) => {
      handler = callback as typeof handler
      return unlisten
    })
    const onProgress = vi.fn()
    const progress = { pct: 67, downloaded_bytes: 8_923_000, total_bytes: 13_308_940 }

    const stop = await listenDocQuadDownloadProgress(onProgress)
    handler?.({ payload: progress })

    expect(vi.mocked(listen).mock.calls[0]?.[0]).toBe('doc-quad:download_progress')
    expect(DOC_QUAD_DOWNLOAD_PROGRESS_EVENT).toBe('doc-quad:download_progress')
    expect(onProgress).toHaveBeenCalledWith(progress)
    expect(stop).toBe(unlisten)
  })

  it('reads, downloads, and runs the UVDoc model commands', async () => {
    const status = { installed: true, bytes: 31_584_176 }
    const result = { path: 'docs/a_unwarped.jpg', elapsedMs: 147 }
    ipc.mockResolvedValueOnce(status).mockResolvedValueOnce(status).mockResolvedValueOnce(result)

    await expect(uvdocModelStatus()).resolves.toEqual(status)
    await expect(downloadUvdocModel()).resolves.toEqual(status)
    await expect(unwarpImage('docs/a.jpg')).resolves.toEqual(result)
    expect(ipc.mock.calls).toEqual([
      ['uvdoc_model_status'],
      ['download_uvdoc_model'],
      ['unwarp_image', { path: 'docs/a.jpg' }],
    ])
  })

  it('forwards UVDoc download progress payloads and returns the unlisten function', async () => {
    const unlisten = vi.fn()
    let handler: ((event: { payload: unknown }) => void) | undefined
    vi.mocked(listen).mockImplementation(async (_name, callback) => {
      handler = callback as typeof handler
      return unlisten
    })
    const onProgress = vi.fn()
    const progress = { pct: 42, downloaded_bytes: 13_265_354, total_bytes: 31_584_176 }

    const stop = await listenUvdocDownloadProgress(onProgress)
    handler?.({ payload: progress })

    expect(vi.mocked(listen).mock.calls[0]?.[0]).toBe('uvdoc:download_progress')
    expect(UVDOC_DOWNLOAD_PROGRESS_EVENT).toBe('uvdoc:download_progress')
    expect(onProgress).toHaveBeenCalledWith(progress)
    expect(stop).toBe(unlisten)
  })

  it('asks for consent only when the model is neither installed nor bundled', () => {
    expect(needsOrientationDownload({ installed: false, bundled: false, bytes: 1 })).toBe(true)
    expect(needsOrientationDownload({ installed: true, bundled: false, bytes: 1 })).toBe(false)
    expect(needsOrientationDownload({ installed: true, bundled: true, bytes: 0 })).toBe(false)
  })

  it('forwards download progress payloads and returns the unlisten function', async () => {
    const unlisten = vi.fn()
    let handler: ((event: { payload: unknown }) => void) | undefined
    vi.mocked(listen).mockImplementation(async (_name, callback) => {
      handler = callback as typeof handler
      return unlisten
    })
    const onProgress = vi.fn()

    const stop = await listenDocOrientationDownloadProgress(onProgress)
    handler?.({ payload: { pct: 42, downloaded_bytes: 10, total_bytes: 24 } })

    expect(vi.mocked(listen).mock.calls[0]?.[0]).toBe('doc-orientation:download_progress')
    expect(DOC_ORIENTATION_DOWNLOAD_PROGRESS_EVENT).toBe('doc-orientation:download_progress')
    expect(onProgress).toHaveBeenCalledWith({ pct: 42, downloaded_bytes: 10, total_bytes: 24 })
    expect(stop).toBe(unlisten)
  })
})

describe('summarizePreprocess', () => {
  const messages: Record<string, string> = {
    'item.preprocess.alreadyUpright': 'La imagen ya estaba derecha',
    'item.preprocess.rotated': 'Girada {degrees}°',
    'item.preprocess.straightened': 'Enderezada {degrees}°',
    'item.preprocess.rotatedAndStraightened': 'Girada {rotation}° y enderezada {skew}°',
    'item.preprocess.orientationUnavailable': 'Orientación no disponible.',
    'item.preprocess.perspective': 'Página recortada y aplanada',
    'item.preprocess.perspectiveRotated': 'Página recortada y aplanada, girada {degrees}°',
    'item.preprocess.perspectiveStraightened': 'Página recortada y aplanada, enderezada {degrees}°',
    'item.preprocess.perspectiveRotatedAndStraightened':
      'Página recortada y aplanada, girada {rotation}° y enderezada {skew}°',
  }
  const translate = (key: string, params?: Record<string, string | number>) =>
    (messages[key] ?? key).replace(/\{(\w+)\}/g, (_, name: string) => String(params?.[name]))
  const formatNumber = (value: number) => value.toFixed(1).replace('.', ',')

  const base: PreprocessResult = {
    path: 'docs/a_v2.jpg',
    rotationDegrees: 0,
    orientationConfidence: 0.9,
    orientationAvailable: true,
    skewDegrees: 0,
    perspectiveCorrected: false,
    elapsedMs: 10,
  }
  const summarize = (patch: Partial<PreprocessResult>) =>
    summarizePreprocess({ ...base, ...patch }, { translate, formatNumber })

  it('says what was applied, with localized numbers', () => {
    expect(summarize({ rotationDegrees: 90, skewDegrees: 1.4 })).toBe(
      'Girada 90° y enderezada 1,4°'
    )
    expect(summarize({ skewDegrees: -0.8 })).toBe('Enderezada 0,8°')
    expect(summarize({ rotationDegrees: 180 })).toBe('Girada 180°')
  })

  it('leads with the perspective step and adapts the grammar to each combination', () => {
    const perspectiveCorrected = true
    expect(summarize({ perspectiveCorrected })).toBe('Página recortada y aplanada')
    expect(summarize({ perspectiveCorrected, rotationDegrees: 270 })).toBe(
      'Página recortada y aplanada, girada 270°'
    )
    expect(summarize({ perspectiveCorrected, skewDegrees: 2.5 })).toBe(
      'Página recortada y aplanada, enderezada 2,5°'
    )
    expect(summarize({ perspectiveCorrected, rotationDegrees: 90, skewDegrees: -1.4 })).toBe(
      'Página recortada y aplanada, girada 90° y enderezada 1,4°'
    )
  })

  it('does not mention the perspective when it was not corrected, or when the field is absent', () => {
    expect(summarize({ perspectiveCorrected: false, rotationDegrees: 90, skewDegrees: 1.4 })).toBe(
      'Girada 90° y enderezada 1,4°'
    )
    const { perspectiveCorrected: _omitted, ...legacy } = base
    expect(
      summarizePreprocess({ ...legacy, rotationDegrees: 90 } as PreprocessResult, {
        translate,
        formatNumber,
      })
    ).toBe('Girada 90°')
  })

  it('keeps the unavailable-orientation suffix after the perspective line', () => {
    expect(
      summarize({ perspectiveCorrected: true, orientationAvailable: false, skewDegrees: 2 })
    ).toBe('Página recortada y aplanada, enderezada 2,0°. Orientación no disponible.')
  })

  it('reports an unchanged image as already upright', () => {
    expect(summarize({ path: null })).toBe('La imagen ya estaba derecha')
  })

  it('adds that orientation was unavailable when the model was missing', () => {
    expect(
      summarize({ orientationAvailable: false, orientationConfidence: null, skewDegrees: 2 })
    ).toBe('Enderezada 2,0°. Orientación no disponible.')
    expect(summarize({ path: null, orientationAvailable: false })).toBe(
      'La imagen ya estaba derecha. Orientación no disponible.'
    )
  })
})
