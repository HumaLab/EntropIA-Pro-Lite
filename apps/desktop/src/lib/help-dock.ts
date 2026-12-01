/**
 * Where the help bubble and its chat live while the Navegador is open.
 *
 * The Navegador's page is a native webview drawn above every DOM element, so
 * a floating bubble or panel over it is hidden, and a panel that covers it
 * hides the page. While the view is mounted it offers two slots instead: a
 * rail on its right edge for the bubble, and a column beside the page for the
 * chat, which narrows the page rather than covering it. The one HelpBubble in
 * the shell moves its button and panel into those slots and back, so the
 * conversation is the same everywhere.
 */
import { writable } from 'svelte/store'
import type { PanelBounds } from '@entropia/ui'

export interface HelpDock {
  /** Holds the bubble, centred vertically, on the view's right edge. */
  rail: HTMLElement
  /** Holds the chat panel, beside the page. */
  panel: HTMLElement
}

/** The slots the current view offers, or null: the bubble floats as usual. */
export const helpDock = writable<HelpDock | null>(null)

/** Whether the help panel is open, for a view that makes room for it. */
export const helpPanelOpen = writable(false)

/** The docked chat's width, as a share of the area it shares with the page. */
export const CHAT_DOCK_MIN = 0.25
export const CHAT_DOCK_MAX = 0.35
export const CHAT_DOCK_DEFAULT = CHAT_DOCK_MIN

/** Per-device convenience, like the floating panel's maximized state. */
export const CHAT_DOCK_WIDTH_KEY = 'entropia.helpDock.width'

function clampFraction(value: number): number {
  if (!Number.isFinite(value)) return CHAT_DOCK_DEFAULT
  return Math.min(CHAT_DOCK_MAX, Math.max(CHAT_DOCK_MIN, value))
}

/** The stored width share, clamped; the default for anything unreadable. */
export function parseChatDockFraction(raw: string | null | undefined): number {
  if (raw === null || raw === undefined || raw.trim() === '') return CHAT_DOCK_DEFAULT
  return clampFraction(Number(raw))
}

/** The pixel bounds of the chat's resize handle for an area `total` px wide. */
export function chatDockBounds(total: number): PanelBounds {
  const min = Math.round(total * CHAT_DOCK_MIN)
  return { min, max: Math.round(total * CHAT_DOCK_MAX), initial: min, squeeze: min }
}

/** A dragged width as a clamped share of the area. */
export function chatDockFraction(width: number, total: number): number {
  if (!(total > 0)) return CHAT_DOCK_DEFAULT
  return Math.round(clampFraction(width / total) * 1000) / 1000
}
