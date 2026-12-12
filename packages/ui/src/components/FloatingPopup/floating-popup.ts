import { portal } from '../Portal/portal'
import { placeMenu } from '../ToolbarMenu/menu-placement'

export interface FloatingRect {
  top: number
  left: number
  width: number
  height: number
}

export interface FloatingSize {
  width: number
  height: number
}

export type FloatingAlign = 'start' | 'end'

export interface FloatingPopupPlacementInput {
  anchor: FloatingRect
  popup: FloatingSize
  viewport: FloatingSize
  align?: FloatingAlign
  offset?: number
  margin?: number
  minWidth?: number
  maxWidth?: number
  maxHeight?: number
}

export interface FloatingPopupPlacement {
  top: number
  left: number
  width: number
  maxHeight: number
  placement: 'above' | 'below'
}

export interface FloatingPopupOptions {
  anchor: HTMLElement | null | (() => HTMLElement | null | undefined)
  align?: FloatingAlign
  offset?: number
  margin?: number
  minWidth?: number
  maxWidth?: number
  maxHeight?: number
  onOutside?: (event: PointerEvent) => void
}

function resolveAnchor(anchor: FloatingPopupOptions['anchor']): HTMLElement | null | undefined {
  return typeof anchor === 'function' ? anchor() : anchor
}

function clamp(value: number, minimum: number, maximum: number): number {
  return Math.max(minimum, Math.min(value, Math.max(minimum, maximum)))
}

/**
 * Places an anchored popup in viewport coordinates, sharing ToolbarMenu's
 * edge-alignment and flip rules while also constraining its width.
 */
export function placeFloatingPopup({
  anchor,
  popup,
  viewport,
  align = 'start',
  offset = 4,
  margin = 8,
  minWidth = 0,
  maxWidth = 560,
  maxHeight,
}: FloatingPopupPlacementInput): FloatingPopupPlacement {
  const availableWidth = Math.max(0, viewport.width - margin * 2)
  const width = clamp(
    Math.max(anchor.width, popup.width, minWidth),
    0,
    Math.min(maxWidth, availableWidth)
  )
  const menuHeight = Math.min(popup.height, maxHeight ?? Number.POSITIVE_INFINITY)
  const placement = placeMenu({
    anchor,
    menu: { width, height: menuHeight },
    viewport,
    align,
    offset,
    margin,
  })
  const resolvedMaxHeight = Math.max(
    0,
    Math.min(placement.maxHeight, maxHeight ?? Number.POSITIVE_INFINITY)
  )
  const side = placement.top < anchor.top ? 'above' : 'below'

  return {
    top:
      side === 'above'
        ? anchor.top - offset - Math.min(menuHeight, resolvedMaxHeight)
        : placement.top,
    left: placement.left,
    width,
    maxHeight: resolvedMaxHeight,
    placement: side,
  }
}

/**
 * Moves a popup into the shared overlay layer and keeps it aligned with its
 * anchor as the viewport or surrounding content changes.
 */
export function floatingPopup(node: HTMLElement, initialOptions: FloatingPopupOptions) {
  let options = initialOptions
  const restoreFromPortal = portal(node)
  let resizeObserver: ResizeObserver | undefined
  let mutationObserver: MutationObserver | undefined

  function naturalSize(): FloatingSize {
    const previousWidth = node.style.width
    node.style.width = 'max-content'
    const rect = node.getBoundingClientRect()
    const size = {
      width: Math.max(rect.width, node.scrollWidth),
      height: Math.max(rect.height, node.scrollHeight),
    }
    node.style.width = previousWidth
    return size
  }

  function place() {
    const anchor = resolveAnchor(options.anchor)
    if (!anchor?.isConnected || !node.isConnected) return

    const rect = anchor.getBoundingClientRect()
    const placement = placeFloatingPopup({
      anchor: { top: rect.top, left: rect.left, width: rect.width, height: rect.height },
      popup: naturalSize(),
      viewport: { width: window.innerWidth, height: window.innerHeight },
      align: options.align,
      offset: options.offset,
      margin: options.margin,
      minWidth: options.minWidth,
      maxWidth: options.maxWidth,
      maxHeight: options.maxHeight,
    })

    node.style.position = 'fixed'
    node.style.inset = 'auto'
    node.style.boxSizing = 'border-box'
    node.style.width = `${placement.width}px`
    node.style.maxWidth = 'none'
    node.style.maxHeight = `${placement.maxHeight}px`
    node.style.overflowY = 'auto'
    if (anchor.closest('[role="dialog"]')) node.style.zIndex = 'var(--z-dialog-top)'
    else node.style.removeProperty('z-index')
    node.style.top = `${placement.top}px`
    node.style.left = `${placement.left}px`
  }

  function observe() {
    resizeObserver?.disconnect()
    const anchor = resolveAnchor(options.anchor)
    if (resizeObserver) {
      resizeObserver.observe(node)
      if (anchor) resizeObserver.observe(anchor)
    }
  }

  function handleOutside(event: PointerEvent) {
    const target = event.target
    const anchor = resolveAnchor(options.anchor)
    if (target instanceof Node && (node.contains(target) || anchor?.contains(target))) return
    options.onOutside?.(event)
  }

  node.style.position = 'fixed'
  node.style.inset = 'auto'
  node.style.boxSizing = 'border-box'
  place()

  if (typeof ResizeObserver !== 'undefined') {
    resizeObserver = new ResizeObserver(place)
    observe()
  }
  if (typeof MutationObserver !== 'undefined') {
    mutationObserver = new MutationObserver(place)
    mutationObserver.observe(node, { childList: true, characterData: true, subtree: true })
  }
  document.addEventListener('pointerdown', handleOutside, true)
  window.addEventListener('resize', place)
  window.addEventListener('scroll', place, true)

  return {
    update(nextOptions: FloatingPopupOptions) {
      options = nextOptions
      observe()
      place()
    },
    destroy() {
      document.removeEventListener('pointerdown', handleOutside, true)
      window.removeEventListener('resize', place)
      window.removeEventListener('scroll', place, true)
      resizeObserver?.disconnect()
      mutationObserver?.disconnect()
      restoreFromPortal()
    },
  }
}

export function scrollOptionIntoView(option: HTMLElement | null | undefined): void {
  option?.scrollIntoView?.({ block: 'nearest' })
}
