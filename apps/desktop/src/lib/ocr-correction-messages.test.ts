import { afterEach, describe, expect, it } from 'vitest'
import { locale } from './i18n'
import { correctionErrorMessage, correctionNoticeMessage } from './ocr-correction-messages'

describe('OCR correction messages', () => {
  afterEach(() => {
    locale.set('es')
  })

  it('says why a refused correction kept the original, per refusal code', () => {
    locale.set('es')
    const refusal = (code: string) =>
      `correction_rejected:${code} the correction grew to 1.70x; kept the original`
    expect(correctionErrorMessage(refusal('repeated'))).toBe(
      'La corrección devolvió el texto repetido; se conservó el original.'
    )
    expect(correctionErrorMessage(refusal('loop'))).toBe(
      'La corrección se quedó repitiendo el mismo párrafo; se conservó el original.'
    )
    expect(correctionErrorMessage(refusal('deleted'))).toBe(
      'La corrección borró buena parte del texto; se conservó el original.'
    )
    expect(correctionErrorMessage(refusal('grew'))).toBe(
      'La corrección agregó texto que no está en el OCR y no vio la imagen; se conservó el original.'
    )
  })

  it('finds the refusal inside a wrapped error', () => {
    locale.set('en')
    expect(
      correctionErrorMessage('pass local Qwen correction failed: correction_rejected:loop x')
    ).toBe('The correction kept repeating the same paragraph; the original was kept.')
  })

  it('explains a provider content filter without confusing it with other empty replies', () => {
    locale.set('es')
    const empty = (reason: string) => `OpenRouter returned no content (finish_reason: ${reason})`
    expect(correctionErrorMessage(empty('content_filter'))).toBe(
      'El filtro de contenido del proveedor bloqueó la respuesta. Se conservó el texto original del OCR.'
    )
    expect(correctionErrorMessage(empty('length'))).toBe(
      `No se pudo corregir el texto con OCR: ${empty('length')}`
    )
  })

  it('keeps the generic failure for any other error', () => {
    locale.set('es')
    expect(correctionErrorMessage('connection refused')).toBe(
      'No se pudo corregir el texto con OCR: connection refused'
    )
  })

  it('asks to review a correction that grew past the word band', () => {
    locale.set('es')
    expect(correctionNoticeMessage('correction_grown:2.40')).toBe(
      'La corrección agregó mucho texto (2,4 veces las palabras del OCR). Revisala; si no corresponde, usá «Restaurar OCR original».'
    )
    expect(correctionNoticeMessage(undefined)).toBeNull()
    expect(correctionNoticeMessage('something_else')).toBeNull()
  })
})
