export function makePdfScrollerMeasurable(
  notifyResizeObservers: (scroller: HTMLElement) => void
): HTMLElement {
  const scroller = document.querySelector<HTMLElement>('[data-testid="pdf-scroll-container"]')
  if (!scroller) throw new Error('PDF scroll container not found')

  const width = 800
  const height = 600
  Object.defineProperty(scroller, 'clientWidth', { configurable: true, value: width })
  Object.defineProperty(scroller, 'clientHeight', { configurable: true, value: height })
  const rect = {
    x: 0,
    y: 0,
    top: 0,
    left: 0,
    right: width,
    bottom: height,
    width,
    height,
    toJSON: () => ({}),
  } as DOMRect
  scroller.getBoundingClientRect = () => rect

  notifyResizeObservers(scroller)
  return scroller
}
