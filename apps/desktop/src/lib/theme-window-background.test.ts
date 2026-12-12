import { beforeEach, describe, expect, it, vi } from 'vitest'

const matchWindowBackground = vi.fn(async () => {})
vi.mock('./window-background', () => ({ matchWindowBackground }))

const { applyTheme } = await import('./theme')

describe('applyTheme repaints the native window background', () => {
  beforeEach(() => {
    matchWindowBackground.mockClear()
  })

  it('repaints after every theme change, so a resize never shows the previous theme', () => {
    applyTheme('paper')
    expect(document.documentElement.dataset.theme).toBe('paper')
    expect(matchWindowBackground).toHaveBeenCalledTimes(1)

    applyTheme('dark')
    expect(document.documentElement.dataset.theme).toBeUndefined()
    expect(matchWindowBackground).toHaveBeenCalledTimes(2)
  })

  it('a failed repaint never breaks applying the theme', () => {
    matchWindowBackground.mockRejectedValueOnce(new Error('refused'))
    expect(() => applyTheme('light')).not.toThrow()
    expect(document.documentElement.dataset.theme).toBe('light')
  })
})
