import { readFileSync } from 'node:fs'
import { resolve } from 'node:path'
import { describe, expect, it, vi } from 'vitest'
import { createSyncCompletedWatcher } from '$lib/writing-sync-refresh'

/**
 * A background sync cycle that applied documents left Escritura's list stale
 * until an app restart: the view never subscribed to the sync store. The fix
 * mirrors DbBrowserView's subscription — skip the first snapshot, refresh
 * only when `last_sync_at` moves to a new value. Rendering WritingView needs
 * the whole store and Tauri behind it (the same reason every other
 * WritingView.*.test stays at the source level), so the guard lives in a
 * tiny pure helper tested here behaviorally, with source checks that the
 * view wires it into its mount/destroy lifecycle at all.
 */

describe('the sync-completion guard', () => {
  it('does not refresh on the first snapshot', () => {
    const refresh = vi.fn()
    const watch = createSyncCompletedWatcher(refresh)

    // `subscribe` pushes the current status synchronously; that push is a
    // baseline, not a completed cycle, and must not reload anything.
    watch({ last_sync_at: 42 })

    expect(refresh).not.toHaveBeenCalled()
  })

  it('refreshes exactly once when last_sync_at changes to a new value', () => {
    const refresh = vi.fn()
    const watch = createSyncCompletedWatcher(refresh)

    watch({ last_sync_at: null })
    watch({ last_sync_at: 100 })

    expect(refresh).toHaveBeenCalledTimes(1)
  })

  it('does not refresh while last_sync_at stays identical', () => {
    const refresh = vi.fn()
    const watch = createSyncCompletedWatcher(refresh)

    // First snapshot, then the intermediate ticks of a cycle in progress
    // (idle -> syncing -> idle): same completion stamp, no reload.
    watch({ last_sync_at: 100 })
    watch({ last_sync_at: 100 })
    watch({ last_sync_at: 100 })

    expect(refresh).not.toHaveBeenCalled()
  })

  it('refreshes once per completed pass and nothing in between', () => {
    const refresh = vi.fn()
    const watch = createSyncCompletedWatcher(refresh)

    watch({ last_sync_at: null }) // first snapshot (baseline)
    watch({ last_sync_at: 200 }) // cycle end -> refresh
    watch({ last_sync_at: 200 }) // idle -> syncing tick -> nothing
    watch({ last_sync_at: 300 }) // next cycle end -> refresh

    expect(refresh).toHaveBeenCalledTimes(2)
  })
})

describe('WritingView wires the guard into its lifecycle', () => {
  const SOURCE = readFileSync(resolve(import.meta.dirname, 'WritingView.svelte'), 'utf-8')

  it('initializes the sync store and subscribes through the guard on mount', () => {
    const init = SOURCE.indexOf('void syncStore.initialize()')
    const subscribe = SOURCE.indexOf('syncStore.subscribe(')

    expect(init, 'the sync store is no longer initialized on mount').toBeGreaterThan(-1)
    expect(subscribe, 'WritingView no longer subscribes to the sync store').toBeGreaterThan(-1)

    // DbBrowserView's ordering: the idempotent bootstrap first, then the
    // subscription, and the guard — never a bare refresh on every tick.
    expect(init).toBeLessThan(subscribe)
    expect(SOURCE).toContain('createSyncCompletedWatcher(')
  })

  it('refreshes list and notices behind the editor, guarded, and unsubscribes on destroy', () => {
    const subscribe = SOURCE.indexOf('syncStore.subscribe(')
    const onDestroy = SOURCE.indexOf('onDestroy(() => {')
    expect(subscribe, 'subscription is missing').toBeGreaterThan(-1)
    expect(onDestroy, 'onDestroy is missing').toBeGreaterThan(-1)
    expect(subscribe, 'the subscription must live in the onMount window').toBeLessThan(onDestroy)

    const callback = SOURCE.slice(subscribe, onDestroy)
    expect(callback, 'the refresh callback must respect the destroyed guard').toMatch(
      /if \(destroyed\) return/
    )
    // Both halves of the reload: the document list and its sync notices.
    // The list refresh is safe behind an open editor because `listDocuments`
    // merges a patch that never touches `open`/`content` (writing.ts `#set`).
    expect(callback).toContain('store.listDocuments()')
    expect(callback).toContain('refreshSyncNotices()')

    const destroyBody = SOURCE.slice(onDestroy, SOURCE.indexOf('\n  })', onDestroy))
    expect(destroyBody, 'onDestroy must release the sync subscription').toContain(
      'unsubscribeSync?.()'
    )
  })
})

/**
 * Owner report (a): the agent tab learns the editor selection through a pull
 * function and nothing else, so its chips stand on whatever the selection was
 * the last time the preview recomputed. The view wires the push side: the
 * editor reports every selection change, the view counts them, and the
 * research panel forwards the count to the agent tab.
 *
 * Rendering WritingView needs the whole store and Tauri behind it (same
 * reason the guard above stays at the source level), so the chain is pinned
 * here as source, and its far end — chips following the version — in
 * WritingAgentTab.test.ts.
 */
describe('the agent tab follows the editor selection', () => {
  const VIEW = readFileSync(resolve(import.meta.dirname, 'WritingView.svelte'), 'utf-8')
  const EDITOR = readFileSync(
    resolve(
      import.meta.dirname,
      '../../../../packages/ui/src/components/WritingEditor/WritingEditor.svelte'
    ),
    'utf-8'
  )

  it('asks the editor to report every selection change', () => {
    expect(VIEW).toContain('onselectionchange=')
  })

  it('forwards the ticking version to the research panel', () => {
    expect(VIEW).toContain('selectionVersion={agentSelectionVersion}')
  })

  it('the editor reports selection moves through that callback, not through an edit', () => {
    const at = EDITOR.indexOf('onSelectionUpdate')
    expect(at, 'the editor no longer reports selection changes').toBeGreaterThan(-1)
    const option = EDITOR.slice(at, EDITOR.indexOf(',', at))

    expect(option).toContain('onselectionchange')
    // A move is not an edit: reporting it must not emit a document through
    // the `onchange` prop nor touch what it guards as the last emission.
    expect(option).not.toContain('onchange?.(next)')
    expect(option).not.toContain('lastEmitted')
  })
})

describe('the insert-below echo strip', () => {
  const VIEW = readFileSync(resolve(import.meta.dirname, 'WritingView.svelte'), 'utf-8')
  const APPLY = readFileSync(
    resolve(
      import.meta.dirname,
      '../../../../packages/ui/src/components/WritingEditor/apply-suggestion.ts'
    ),
    'utf-8'
  )

  it('routes insert-below through the editor, where the strip lives', () => {
    // WritingView applies through the editor ref: below goes to
    // insertSuggestionBelow (which strips a leading echo), replace to
    // replaceWithSuggestion (verbatim). The notice for a full echo lives
    // in the agent tab, next to the actions that produced it.
    expect(VIEW).toContain('insertSuggestionBelow(passage, text)')
    expect(VIEW).toContain('replaceWithSuggestion(passage, text)')
  })

  it('the editor strips an exact leading echo and inserts nothing on a full repeat', () => {
    expect(APPLY).toContain('stripLeadingEcho')
    expect(APPLY).toContain('blocksOf(stripLeadingEcho(passage, proposal))')
  })

  it('names the full-echo notice in every locale', async () => {
    const { t } = await import('$lib/i18n')
    const { locale } = await import('$lib/i18n')
    for (const lang of ['es', 'en', 'pt', 'fr'] as const) {
      locale.set(lang)
      expect(t('writing.agentEchoRepeat')).not.toBe('writing.agentEchoRepeat')
    }
    locale.set('es')
  })
})

/**
 * Owner bug: a multi-paragraph selection showed the stale notice on Reemplazar
 * and did nothing on Insertar debajo, without any edit — while a single
 * paragraph worked. Capture and locate now share one canonical serializer, the
 * card keeps line breaks, and `sent` reads as words rather than `sent: 1`.
 */
describe('the multi-block agent passage (owner report)', () => {
  const TAB = readFileSync(resolve(import.meta.dirname, 'WritingAgentTab.svelte'), 'utf-8')
  const EDITOR = readFileSync(
    resolve(
      import.meta.dirname,
      '../../../../packages/ui/src/components/WritingEditor/WritingEditor.svelte'
    ),
    'utf-8'
  )
  const APPLY = readFileSync(
    resolve(
      import.meta.dirname,
      '../../../../packages/ui/src/components/WritingEditor/apply-suggestion.ts'
    ),
    'utf-8'
  )

  it('captures through the shared canonical serializer the locator uses', () => {
    expect(APPLY).toContain('PASSAGE_BLOCK_SEPARATOR')
    expect(APPLY).toContain('export function serializeSelection')
    expect(APPLY).toContain('export function passageBlocks')
    expect(EDITOR).toContain('serializeSelection')
    expect(EDITOR).toContain('serializeSelection(editor.state.doc, from, to)')
  })

  it('renders the original passage with its paragraph breaks', () => {
    expect(TAB).toContain('agent__quote')
    expect(TAB).toContain('pre-wrap')
  })

  it('keeps the sent-record label on one line beside its text', () => {
    expect(TAB).toContain('max-content')
    expect(TAB).toContain('agent__piece-kind')
  })

  it('names the sent count in words in every locale, never as `sent:`', () => {
    expect(TAB).toContain('agentSentCount.one')
    expect(TAB).toContain('agentSentCount.other')
    expect(TAB).toContain("key === 'sent'")
  })

  it('localizes the sent count in every locale', async () => {
    const { t } = await import('$lib/i18n')
    const { locale } = await import('$lib/i18n')
    for (const lang of ['es', 'en', 'pt', 'fr'] as const) {
      locale.set(lang)
      expect(t('writing.agentSentCount.one')).not.toBe('writing.agentSentCount.one')
      expect(t('writing.agentSentCount.other', { count: '2' })).not.toBe(
        'writing.agentSentCount.other'
      )
      expect(t('writing.agentSentCount.other', { count: '2' })).toContain('2')
    }
    locale.set('es')
  })

  it('still refuses an unchanged multi-paragraph target only when it really changed', () => {
    // Staleness is the locator answering null (gone or ambiguous): the tab
    // hashes the stored passage when present and sends empty when absent, and
    // the backend refuses the empty hash as `suggestion_target_changed`.
    expect(TAB).toContain('passagePresent?.(passage)')
    expect(TAB).toContain('suggestion_target_changed')
    expect(APPLY).toContain('locateBlocksTolerant')
  })
})
