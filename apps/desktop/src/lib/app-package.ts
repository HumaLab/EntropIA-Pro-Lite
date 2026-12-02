/**
 * EntropIA App packages (`.entropia.zip`): the interface side. Validation,
 * the import plan and the writes all happen in Rust (`src-tauri/src/app_package`);
 * this module only picks the file, calls the two commands and turns their
 * summary into what the dialog shows.
 */
import { invoke } from '@tauri-apps/api/core'
import { open } from '@tauri-apps/plugin-dialog'

export type AppPackageOutcome = 'new' | 'update' | 'unchanged' | 'skipped' | 'rejected'

/** Mirrors `ItemLine` in `app_package/import.rs`. */
export type AppPackageItemLine = {
  id: string
  title: string | null
  kind: string | null
  revision: number | null
  outcome: AppPackageOutcome
  code: string | null
  detail: string | null
  consent: string | null
  allowCloudStorage: boolean | null
  allowTranscriptionService: boolean | null
  removedPages: number
  itemId: string | null
}

/** Mirrors `Summary` in `app_package/import.rs`. */
export type AppPackageSummary = {
  fingerprint: string | null
  batchId: string | null
  batchName: string | null
  collectionId: string | null
  packageErrors: Array<{ code: string; detail: string }>
  items: AppPackageItemLine[]
  missing: Array<{ id: string; title: string }>
  ack: string | null
}

/** Opens the OS picker on `.entropia.zip` files; `null` when cancelled. */
export async function pickAppPackage(): Promise<string | null> {
  const selected = await open({
    multiple: false,
    filters: [{ name: 'EntropIA App', extensions: ['zip'] }],
  })
  if (!selected) return null
  return Array.isArray(selected) ? (selected[0] ?? null) : selected
}

/** Validates the package and tells what importing it would do; writes nothing. */
export function inspectAppPackage(path: string): Promise<AppPackageSummary> {
  return invoke<AppPackageSummary>('app_package_inspect', { path })
}

/**
 * Imports a package inspected before. `fingerprint` is the one shown to the
 * person: a package that changed in between is refused (`package_changed`).
 */
export function importAppPackage(path: string, fingerprint: string): Promise<AppPackageSummary> {
  return invoke<AppPackageSummary>('app_package_import', { path, fingerprint })
}

export type AppPackageCounts = {
  /** New items plus updated ones. */
  imported: number
  unchanged: number
  skipped: number
  rejected: number
}

export function countOutcomes(items: AppPackageItemLine[]): AppPackageCounts {
  const counts: AppPackageCounts = { imported: 0, unchanged: 0, skipped: 0, rejected: 0 }
  for (const line of items) {
    if (line.outcome === 'new' || line.outcome === 'update') counts.imported += 1
    else counts[line.outcome] += 1
  }
  return counts
}

/** Codes with their own sentence; any other code is shown as it comes. */
const REASON_KEYS: Record<string, string> = {
  no_consent: 'appPackage.reason.noConsent',
  older_revision: 'appPackage.reason.olderRevision',
  revision_content_conflict: 'appPackage.reason.revisionContentConflict',
  original_changed: 'appPackage.reason.originalChanged',
  audio_changed: 'appPackage.reason.audioChanged',
  write_failed: 'appPackage.reason.writeFailed',
}

/**
 * The i18n key that explains a line's code, or `null` for a contract code
 * without one of its own (the dialog then shows the code and its detail).
 */
export function reasonKey(line: AppPackageItemLine): string | null {
  return line.code ? (REASON_KEYS[line.code] ?? null) : null
}

/** Whether an import error is the refusal of a package changed since inspected. */
export function isPackageChangedError(error: unknown): boolean {
  const message = error instanceof Error ? error.message : String(error)
  return message.startsWith('package_changed')
}
