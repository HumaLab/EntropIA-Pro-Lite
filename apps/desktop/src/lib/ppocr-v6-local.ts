/**
 * The optional PP-OCRv6 Tiny OCRL profile: frontend client for its three
 * downloaded files (`ocr/ppocr_v6_local.rs`).
 */

import { invoke } from '@tauri-apps/api/core'

// Legacy Settings callers remain Pro-only. Lite opts in from manual OCR.
const OFF = import.meta.env.VITE_LOCAL_ML !== '1'

export interface PpocrV6LocalInfo {
  installed: boolean
  /** The three files together. */
  download_bytes: number
  models_dir: string
  repo_url: string
}

/** Status of the PP-OCRv6 Tiny install. */
export function ppocrV6LocalInfo({ manualLite = false } = {}): Promise<PpocrV6LocalInfo | null> {
  if (OFF && !manualLite) return Promise.resolve(null)
  return invoke<PpocrV6LocalInfo>('ppocr_v6_local_info')
}

/**
 * Download missing PP-OCRv6 Tiny files. Pro starts a background job and
 * watches `ppocr-v6:download_*`; Lite resolves only after verification.
 */
export function ppocrV6DownloadModels({ manualLite = false } = {}): Promise<string> {
  if (OFF && !manualLite) return Promise.resolve('')
  return invoke<string>('ppocr_v6_download_models')
}

/** Delete the PP-OCRv6 Tiny files; resolves to the bytes freed. */
export function ppocrV6DeleteModels(): Promise<number> {
  if (OFF) return Promise.resolve(0)
  return invoke<number>('ppocr_v6_delete_models')
}
