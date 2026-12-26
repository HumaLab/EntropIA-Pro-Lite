import { beforeEach, describe, expect, it, vi } from 'vitest'

const { invokeMock, openMock } = vi.hoisted(() => ({ invokeMock: vi.fn(), openMock: vi.fn() }))
vi.mock('@tauri-apps/api/core', () => ({ invoke: invokeMock }))
vi.mock('@tauri-apps/plugin-dialog', () => ({ open: openMock }))

import { locale } from './i18n'
import { transcriptionErrorText } from './transcription'
import {
  countOutcomes,
  importAppPackage,
  inspectAppPackage,
  isPackageChangedError,
  pickAppPackage,
  reasonKey,
  type AppPackageItemLine,
} from './app-package'

function line(patch: Partial<AppPackageItemLine>): AppPackageItemLine {
  return {
    id: 'x',
    title: null,
    kind: 'photo',
    revision: 1,
    outcome: 'new',
    code: null,
    detail: null,
    consent: null,
    allowCloudStorage: null,
    allowTranscriptionService: null,
    removedPages: 0,
    itemId: null,
    ...patch,
  }
}

describe('EntropIA App package helpers', () => {
  beforeEach(() => {
    invokeMock.mockReset().mockResolvedValue({})
    openMock.mockReset()
  })

  it('counts new and updated items as imported', () => {
    expect(
      countOutcomes([
        line({ outcome: 'new' }),
        line({ outcome: 'update' }),
        line({ outcome: 'unchanged' }),
        line({ outcome: 'skipped' }),
        line({ outcome: 'rejected' }),
        line({ outcome: 'rejected' }),
      ])
    ).toEqual({ imported: 2, unchanged: 1, skipped: 1, rejected: 2 })
  })

  it('explains the reimport codes and leaves contract codes as they come', () => {
    expect(reasonKey(line({ code: 'older_revision' }))).toBe('appPackage.reason.olderRevision')
    expect(reasonKey(line({ code: 'audio_changed' }))).toBe('appPackage.reason.audioChanged')
    expect(reasonKey(line({ code: 'jpeg_corrupt' }))).toBeNull()
    expect(reasonKey(line({}))).toBeNull()
  })

  it('recognizes the refusal of a package that changed since it was inspected', () => {
    expect(isPackageChangedError('package_changed: the package is not the one')).toBe(true)
    expect(isPackageChangedError(new Error('disk full'))).toBe(false)
  })

  it('calls the backend with the path, and imports with the fingerprint shown', async () => {
    await inspectAppPackage('C:/p.entropia.zip')
    await importAppPackage('C:/p.entropia.zip', 'dff94b51')
    expect(invokeMock).toHaveBeenNthCalledWith(1, 'app_package_inspect', {
      path: 'C:/p.entropia.zip',
    })
    expect(invokeMock).toHaveBeenNthCalledWith(2, 'app_package_import', {
      path: 'C:/p.entropia.zip',
      fingerprint: 'dff94b51',
    })
  })

  it('picks one zip file, or nothing when the picker is cancelled', async () => {
    invokeMock.mockResolvedValue(null)
    openMock.mockResolvedValueOnce('C:/p.entropia.zip').mockResolvedValueOnce(null)
    expect(await pickAppPackage()).toBe('C:/p.entropia.zip')
    expect(await pickAppPackage()).toBeNull()
    expect(openMock).toHaveBeenCalledWith({
      multiple: false,
      filters: [{ name: 'EntropIA App', extensions: ['zip'] }],
    })
  })
})

describe('a transcription the consent refuses', () => {
  it('reads in the interface language instead of the backend code', () => {
    locale.set('es')
    expect(
      transcriptionErrorText('consent_refuses_transcription_service: the interview consent')
    ).toBe(
      'El consentimiento no permite enviar el audio a un servicio de transcripción: solo se puede transcribir con un motor local.'
    )
    expect(transcriptionErrorText('AssemblyAI no está configurado.')).toBe(
      'AssemblyAI no está configurado.'
    )
  })
})
