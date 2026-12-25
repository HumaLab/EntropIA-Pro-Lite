import { describe, expect, it } from 'vitest'
import { previewText } from './preview-text'

describe('previewText', () => {
  it('drops table markup and heading marks, and keeps the words', () => {
    expect(
      previewText('## Huelga general\n<table border="1"><tr><td>Mar</td><td>del Plata</td></tr>')
    ).toBe('Huelga general Mar del Plata')
  })

  it('drops a tag the preview cut in half', () => {
    expect(previewText('Los obreros <td style="text-al')).toBe('Los obreros')
  })

  it('leaves comparisons and numbering signs of the source alone', () => {
    expect(previewText('Edad < 14 años, exp. #12 & otros')).toBe('Edad < 14 años, exp. #12 & otros')
  })

  it('answers an empty string without text', () => {
    expect(previewText(null)).toBe('')
  })
})
