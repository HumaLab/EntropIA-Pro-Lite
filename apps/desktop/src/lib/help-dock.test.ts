import { describe, expect, it } from 'vitest'
import {
  CHAT_DOCK_DEFAULT,
  CHAT_DOCK_MAX,
  CHAT_DOCK_MIN,
  chatDockBounds,
  chatDockFraction,
  parseChatDockFraction,
} from './help-dock'

describe('chat dock width', () => {
  it('is a quarter of the area at least and 35% at most', () => {
    expect(CHAT_DOCK_MIN).toBe(0.25)
    expect(CHAT_DOCK_MAX).toBe(0.35)
    expect(CHAT_DOCK_DEFAULT).toBe(0.25)
    expect(chatDockBounds(1200)).toEqual({ min: 300, max: 420, initial: 300, squeeze: 300 })
  })

  it('reads a stored fraction, clamped, and the default for anything unreadable', () => {
    expect(parseChatDockFraction('0.3')).toBe(0.3)
    expect(parseChatDockFraction('0.9')).toBe(0.35)
    expect(parseChatDockFraction('0.1')).toBe(0.25)
    expect(parseChatDockFraction('nope')).toBe(0.25)
    expect(parseChatDockFraction(null)).toBe(0.25)
  })

  it('turns a dragged width back into a clamped fraction of the area', () => {
    expect(chatDockFraction(360, 1200)).toBe(0.3)
    expect(chatDockFraction(900, 1200)).toBe(0.35)
    expect(chatDockFraction(10, 1200)).toBe(0.25)
    expect(chatDockFraction(300, 0)).toBe(0.25)
  })
})
