import { formatNumber, t, type I18nKey } from './i18n'

/** Prefix the backend puts on every refused correction (llm/correction_guard.rs). */
const REJECTED_PREFIX = 'correction_rejected:'
/** Notice the backend attaches to a correction that grew past the word band. */
const GROWN_PREFIX = 'correction_grown:'

const REJECTION_KEYS: Record<string, I18nKey> = {
  deleted: 'item.ocrCorrectionRejected.deleted',
  loop: 'item.ocrCorrectionRejected.loop',
  repeated: 'item.ocrCorrectionRejected.repeated',
  grew: 'item.ocrCorrectionRejected.grew',
}

/**
 * The page message for a failed correction: why filtering or validation kept the
 * original, or the generic failure with the backend's error for anything else.
 */
export function correctionErrorMessage(error: string): string {
  if (error === 'OpenRouter returned no content (finish_reason: content_filter)') {
    return t('item.ocrCorrectionContentFilter')
  }
  const at = error.indexOf(REJECTED_PREFIX)
  if (at >= 0) {
    const code = error.slice(at + REJECTED_PREFIX.length).split(/\s/, 1)[0] ?? ''
    const key = REJECTION_KEYS[code]
    if (key) return t(key)
  }
  return t('item.error.correctOcrFailed', { error })
}

/** The review notice for a committed correction, or `null` when there is none. */
export function correctionNoticeMessage(notice: string | null | undefined): string | null {
  if (!notice?.startsWith(GROWN_PREFIX)) return null
  const ratio = Number(notice.slice(GROWN_PREFIX.length))
  if (!Number.isFinite(ratio)) return null
  return t('item.ocrCorrectionGrown', {
    ratio: formatNumber(ratio, { maximumFractionDigits: 1 }),
    restore: t('item.restoreOriginalOcr'),
  })
}
