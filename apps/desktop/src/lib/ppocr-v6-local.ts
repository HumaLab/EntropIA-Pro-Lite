/**
 * Frontend client for the optional OCRL package (Tiny on Pro, Tiny and
 * PP-DocLayoutV4 on Lite).
 */

import { invoke } from '@tauri-apps/api/core'

// Legacy Settings callers remain Pro-only. Lite opts in from manual OCR.
const OFF = import.meta.env.VITE_LOCAL_ML !== '1'

export interface PpocrV6LocalInfo {
  installed: boolean
  /** The full package size. */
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
 * Download missing OCRL package files. Pro starts a background job and
 * watches `ppocr-v6:download_*`; Lite resolves only after verification.
 */
export function ppocrV6DownloadModels({ manualLite = false } = {}): Promise<string> {
  if (OFF && !manualLite) return Promise.resolve('')
  return invoke<string>('ppocr_v6_download_models')
}

/** Delete the OCRL package files; resolves to the bytes freed. */
export function ppocrV6DeleteModels(): Promise<number> {
  return invoke<number>('ppocr_v6_delete_models')
}
