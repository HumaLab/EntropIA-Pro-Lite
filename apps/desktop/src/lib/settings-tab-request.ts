/**
 * A statusbar shortcut asking Settings to open on a given tab.
 *
 * The route is just `{ name: 'settings' }`, so the tab travels beside it. The
 * request is consumed by the first Settings view that takes it: a later plain
 * visit to Settings opens its default tab again.
 */
export type RequestableSettingsTab = 'api' | 'sync' | 'batch' | 'dependencias' | 'prompts'

/** Optional section anchor inside the tab (e.g. the writing-agent prompts). */
export type RequestableSettingsSection = string

type PendingRequest = { tab: RequestableSettingsTab; section?: RequestableSettingsSection }

let pending: PendingRequest | null = null
const subscribers = new Set<
  (tab: RequestableSettingsTab, section?: RequestableSettingsSection) => void
>()

/** Call before navigating to Settings. */
export function requestSettingsTab(
  tab: RequestableSettingsTab,
  section?: RequestableSettingsSection
): void {
  if (subscribers.size === 0) {
    pending = { tab, section }
    return
  }
  pending = null
  subscribers.forEach((run) => run(tab, section))
}

/**
 * Hands `run` a request made before this Settings view mounted, then every
 * request made while it stays mounted. Returns the unsubscribe function.
 */
export function onSettingsTabRequest(
  run: (tab: RequestableSettingsTab, section?: RequestableSettingsSection) => void
): () => void {
  if (pending) {
    const { tab, section } = pending
    pending = null
    run(tab, section)
  }
  subscribers.add(run)
  return () => {
    subscribers.delete(run)
  }
}
