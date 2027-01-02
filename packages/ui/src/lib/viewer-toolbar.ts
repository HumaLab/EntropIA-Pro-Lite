import { writable } from 'svelte/store'

const key = 'entropia.viewer.toolbarOrientation'
type Orientation = 'vertical' | 'horizontal'

// All mounted viewers share the choice. Re-read it when reopening the viewer.
export const toolbarOrientation = writable<Orientation>('vertical', (set) => {
  try {
    set(localStorage.getItem(key) === 'horizontal' ? 'horizontal' : 'vertical')
  } catch {
    // Storage unavailable: retain the in-session choice.
  }
})

export function toggleToolbarOrientation() {
  toolbarOrientation.update((current) => {
    const next = current === 'horizontal' ? 'vertical' : 'horizontal'
    try {
      localStorage.setItem(key, next)
    } catch {
      // A denied write must not disable the control.
    }
    return next
  })
}
