import { writable } from 'svelte/store'

/**
 * The page shown in the small floating window (`layout/WebPeek.svelte`), over
 * the screen the person is on; null when there is none. A new object asks for
 * the page again even when the address is the same, except with `minimized`,
 * which only folds the window and keeps its page (and its sign-in) alive.
 */
export const webPeek = writable<{ url: string; minimized?: boolean } | null>(null)
