/**
 * Frontend client for the OCRL package Lite and Pro share: PP-DocLayoutV4 and
 * PP-OCRv6 Tiny, downloaded once and only when the person accepts.
 */

import { invoke } from '@tauri-apps/api/core'
import { listen, type UnlistenFn } from '@tauri-apps/api/event'
import { LOCAL_ML } from './capabilities'
import { downloadKey, trackInflight } from './inflight.svelte'

export interface PpocrV6LocalInfo {
  installed: boolean
  /** The full package size, plus the orientation model while Lite lacks it. */
  download_bytes: number
  /** False only in Lite without the model that detects turned pages. */
  orientation_installed?: boolean
  orientation_bytes?: number
  models_dir: string
  repo_url: string
}

/**
 * The app-wide record of the package download, shared by every view that can
 * start it. Not `ppocr-v6`: that scope's `download_complete` event comes once
 * per file and would end the record with the first one.
 */
export const OCRL_PACKAGE_DOWNLOAD = downloadKey('ocrl-package')

/** Whether the shared OCRL package is ready, in either variant. */
export function ppocrV6LocalInfo(): Promise<PpocrV6LocalInfo> {
  return invoke<PpocrV6LocalInfo>('ppocr_v6_local_info')
}

/** The package reads, but turned pages come out unreadable (Lite only). */
export function missesOrientation(info: PpocrV6LocalInfo): boolean {
  return info.installed && info.orientation_installed === false
}

/** The package size as the download buttons show it. */
export function ocrlPackageSize(bytes: number): string {
  const mebibytes = new Intl.NumberFormat(document.documentElement.lang || undefined, {
    maximumFractionDigits: 0,
  }).format(bytes / 1_048_576)
  return `${mebibytes} MiB`
}

/**
 * Downloads the missing files of the package. Resolves once the whole package
 * is installed and rejects when the download fails, in both variants.
 */
export function ppocrV6DownloadModels(): Promise<void> {
  return trackInflight(OCRL_PACKAGE_DOWNLOAD, LOCAL_ML ? downloadInBackground : download)
}

/** Lite's command answers when every file passed its check. */
async function download(): Promise<void> {
  await invoke<string>('ppocr_v6_download_models')
}

/** Pro's command answers `started` at once; the job reports through events. */
async function downloadInBackground(): Promise<void> {
  let installed!: () => void
  let failed!: (error: unknown) => void
  const ended = new Promise<void>((resolve, reject) => {
    installed = resolve
    failed = reject
  })
  // An error event can come before anyone awaits `ended`.
  ended.catch(() => {})
  const unlisteners: UnlistenFn[] = []
  try {
    // Listening comes first: a small download can end before the answer.
    unlisteners.push(
      // One event per file: only the inventory says when it was the last one.
      await listen('ppocr-v6:download_complete', () => {
        ppocrV6LocalInfo().then((info) => {
          if (info.installed) installed()
        }, failed)
      })
    )
    unlisteners.push(
      await listen<{ error: string }>('ppocr-v6:download_error', (event) => {
        failed(new Error(event.payload.error))
      })
    )
    const state = await invoke<string>('ppocr_v6_download_models')
    if (state === 'started') await ended
  } finally {
    for (const unlisten of unlisteners) unlisten()
  }
}

/** Delete the OCRL package files; resolves to the bytes freed. */
export function ppocrV6DeleteModels(): Promise<number> {
  return invoke<number>('ppocr_v6_delete_models')
}
