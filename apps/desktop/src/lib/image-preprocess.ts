/**
 * Frontend client for the viewer's "Preprocesar" action: automatic orientation
 * (PP-LCNet) and small-angle deskew of a single image, saved as a new version.
 */

import { invoke } from '@tauri-apps/api/core'
import { listen, type UnlistenFn } from '@tauri-apps/api/event'
import type { I18nKey, I18nParams } from './i18n'

export interface PreprocessResult {
  /** The new version, relative like the other edit commands; null when nothing changed. */
  path: string | null
  rotationDegrees: 0 | 90 | 180 | 270
  orientationConfidence: number | null
  /** False when the orientation model was missing: only the deskew ran. */
  orientationAvailable: boolean
  /** The correction applied, in degrees; 0 when none. */
  skewDegrees: number
  /** The page was found, cropped and flattened to a rectangle. Absent means false. */
  perspectiveCorrected?: boolean
  elapsedMs: number
}

export interface DocOrientationModelStatus {
  installed: boolean
  bundled: boolean
  bytes: number
}

export interface DocOrientationDownloadProgress {
  pct: number
  downloaded_bytes: number
  total_bytes: number | null
}

export interface DocQuadModelStatus {
  installed: boolean
  bytes: number
}

export interface DocQuadDownloadProgress {
  pct: number
  downloaded_bytes: number
  total_bytes: number | null
}

export interface UvdocModelStatus {
  installed: boolean
  bytes: number
}

export interface UvdocDownloadProgress {
  pct: number
  downloaded_bytes: number
  total_bytes: number | null
}

export interface UnwarpImageResult {
  path: string
  elapsedMs: number
}

/** Same payload shape as `ppocr-v6:download_progress`. */
export const DOC_ORIENTATION_DOWNLOAD_PROGRESS_EVENT = 'doc-orientation:download_progress'
export const DOC_QUAD_DOWNLOAD_PROGRESS_EVENT = 'doc-quad:download_progress'
export const UVDOC_DOWNLOAD_PROGRESS_EVENT = 'uvdoc:download_progress'

export function preprocessImage(path: string): Promise<PreprocessResult> {
  return invoke<PreprocessResult>('preprocess_image', { path })
}

export function docOrientationModelStatus(): Promise<DocOrientationModelStatus> {
  return invoke<DocOrientationModelStatus>('doc_orientation_model_status')
}

/** Resolves once the model is on disk and verified. */
export function downloadDocOrientationModel(): Promise<DocOrientationModelStatus> {
  return invoke<DocOrientationModelStatus>('download_doc_orientation_model')
}

/** Lite without the model: it has to be downloaded, with the person's consent. */
export function needsOrientationDownload(status: DocOrientationModelStatus): boolean {
  return !status.installed && !status.bundled
}

export function listenDocOrientationDownloadProgress(
  onProgress: (progress: DocOrientationDownloadProgress) => void
): Promise<UnlistenFn> {
  return listen<DocOrientationDownloadProgress>(DOC_ORIENTATION_DOWNLOAD_PROGRESS_EVENT, (event) =>
    onProgress(event.payload)
  )
}

export function docQuadModelStatus(): Promise<DocQuadModelStatus> {
  return invoke<DocQuadModelStatus>('doc_quad_model_status')
}

/** Resolves once the model is on disk and verified. */
export function downloadDocQuadModel(): Promise<DocQuadModelStatus> {
  return invoke<DocQuadModelStatus>('download_doc_quad_model')
}

export function listenDocQuadDownloadProgress(
  onProgress: (progress: DocQuadDownloadProgress) => void
): Promise<UnlistenFn> {
  return listen<DocQuadDownloadProgress>(DOC_QUAD_DOWNLOAD_PROGRESS_EVENT, (event) =>
    onProgress(event.payload)
  )
}

export function uvdocModelStatus(): Promise<UvdocModelStatus> {
  return invoke<UvdocModelStatus>('uvdoc_model_status')
}

/** Resolves once the UVDoc model is on disk and verified. */
export function downloadUvdocModel(): Promise<UvdocModelStatus> {
  return invoke<UvdocModelStatus>('download_uvdoc_model')
}

export function listenUvdocDownloadProgress(
  onProgress: (progress: UvdocDownloadProgress) => void
): Promise<UnlistenFn> {
  return listen<UvdocDownloadProgress>(UVDOC_DOWNLOAD_PROGRESS_EVENT, (event) =>
    onProgress(event.payload)
  )
}

export function unwarpImage(path: string): Promise<UnwarpImageResult> {
  return invoke<UnwarpImageResult>('unwarp_image', { path })
}

/** One line: what was applied, or that the image was already upright. */
export function summarizePreprocess(
  result: PreprocessResult,
  {
    translate,
    formatNumber,
  }: {
    translate: (key: I18nKey, params?: I18nParams) => string
    formatNumber: (value: number, options?: Intl.NumberFormatOptions) => string
  }
): string {
  const t = translate
  const skew = formatNumber(Math.abs(result.skewDegrees), {
    minimumFractionDigits: 0,
    maximumFractionDigits: 1,
  })
  const rotated = result.path !== null && result.rotationDegrees !== 0
  const straightened = result.path !== null && result.skewDegrees !== 0

  const flattened = result.path !== null && result.perspectiveCorrected === true

  let line: string
  if (flattened && rotated && straightened) {
    line = t('item.preprocess.perspectiveRotatedAndStraightened', {
      rotation: result.rotationDegrees,
      skew,
    })
  } else if (flattened && rotated) {
    line = t('item.preprocess.perspectiveRotated', { degrees: result.rotationDegrees })
  } else if (flattened && straightened) {
    line = t('item.preprocess.perspectiveStraightened', { degrees: skew })
  } else if (flattened) {
    line = t('item.preprocess.perspective')
  } else if (rotated && straightened) {
    line = t('item.preprocess.rotatedAndStraightened', {
      rotation: result.rotationDegrees,
      skew,
    })
  } else if (rotated) {
    line = t('item.preprocess.rotated', { degrees: result.rotationDegrees })
  } else if (straightened) {
    line = t('item.preprocess.straightened', { degrees: skew })
  } else {
    line = t('item.preprocess.alreadyUpright')
  }
  return result.orientationAvailable
    ? line
    : `${line}. ${t('item.preprocess.orientationUnavailable')}`
}
