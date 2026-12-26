import { describe, expect, it, vi, beforeEach } from 'vitest'
import { NavigationStore } from '../navigation'
import { onSettingsTabRequest } from '../settings-tab-request'
import { buildPaletteActions, type PaletteContext } from './registry'

const navigateActiveMock = vi.hoisted(() => vi.fn())
const createDocumentMock = vi.hoisted(() => vi.fn())
const snapshotRef = vi.hoisted(() => ({ current: { open: null, content: null, refusal: null } }))

vi.mock('$lib/workspace', () => ({
  workspace: { navigateActive: navigateActiveMock },
}))

vi.mock('$lib/writing', () => ({
  writing: {
    get snapshot() {
      return snapshotRef.current
    },
    createDocument: createDocumentMock,
  },
  isReusableBlankDocument: () => snapshotRef.current.open !== null,
}))

function context(variant: PaletteContext['variant'] = 'pro'): PaletteContext {
  return { paneId: 'tab-1', navigation: new NavigationStore(), variant }
}

function byId(id: string, variant: PaletteContext['variant'] = 'pro') {
  const action = buildPaletteActions().find((entry) => entry.id === id)
  expect(action).toBeDefined()
  return { action: action!, availability: action!.availability(context(variant)) }
}

describe('palette registry', () => {
  beforeEach(() => {
    navigateActiveMock.mockReset()
    createDocumentMock.mockReset()
    snapshotRef.current = { open: null, content: null, refusal: null }
  })

  it('offers a fixed catalogue of navigation, settings and action entries with unique ids', () => {
    const actions = buildPaletteActions()
    expect(actions.length).toBeGreaterThanOrEqual(10)
    expect(actions.length).toBeLessThanOrEqual(15)
    expect(new Set(actions.map((entry) => entry.id)).size).toBe(actions.length)
    for (const action of actions) {
      expect(['action', 'navigation', 'settings']).toContain(action.category)
      expect(action.titleKey).toBeTruthy()
    }
  })

  it('allows every action in Pro', () => {
    const ctx = context('pro')
    for (const action of buildPaletteActions()) {
      expect(action.availability(ctx)).toEqual({ allowed: true })
    }
  })

  it('hides the Pro-only dependencias action in Lite with a localized reason', () => {
    const { availability } = byId('settings-dependencias', 'lite')
    expect(availability.allowed).toBe(false)
    expect(availability.reasonKey).toBe('palette.unavailable.proOnly')
    expect(availability.visibleWhenDenied).toBe(false)
    // Everything else stays available in Lite.
    for (const action of buildPaletteActions().filter(
      (entry) => entry.id !== 'settings-dependencias'
    )) {
      expect(action.availability(context('lite'))).toEqual({ allowed: true })
    }
  })

  it('navigates on the captured pane, not the currently active tab', () => {
    const ctx = context()
    const action = buildPaletteActions().find((entry) => entry.id === 'nav-collections')!
    action.run(ctx)
    expect(ctx.navigation.current.name).toBe('collections')
    expect(navigateActiveMock).not.toHaveBeenCalled()
  })

  it('routes Writing through the workspace singleton rule', () => {
    const ctx = context()
    const action = buildPaletteActions().find((entry) => entry.id === 'nav-writing')!
    action.run(ctx)
    expect(navigateActiveMock).toHaveBeenCalledWith({ name: 'writing' })
  })

  it('opens a settings tab through the existing settings-tab request', async () => {
    const ctx = context()
    const action = buildPaletteActions().find((entry) => entry.id === 'settings-sync')!
    await action.run(ctx)
    expect(ctx.navigation.current).toEqual({ name: 'settings' })
    const requested: string[] = []
    onSettingsTabRequest((tab) => requested.push(tab))()
    expect(requested).toEqual(['sync'])
  })

  it('opens Laboratorio and both tools on the captured pane, preserving the recent batch ID', async () => {
    for (const [id, view] of [
      ['settings-batch', { name: 'laboratory', tab: 'batch' }],
      ['laboratory-aliases', { name: 'laboratory', tab: 'aliases' }],
    ] as const) {
      const ctx = context()
      const { action } = byId(id)
      expect(action.category).toBe('navigation')
      await action.run(ctx)
      expect(ctx.navigation.current).toEqual(view)
    }
    expect(navigateActiveMock).not.toHaveBeenCalled()
  })

  it('creates a writing document through the existing writing store', async () => {
    createDocumentMock.mockResolvedValue('doc-1')
    const ctx = context()
    const action = buildPaletteActions().find((entry) => entry.id === 'new-writing-document')!
    await action.run(ctx)
    expect(createDocumentMock).toHaveBeenCalledOnce()
    expect(navigateActiveMock).toHaveBeenCalledWith({
      name: 'writing',
      documentId: 'doc-1',
      documentTitle: expect.any(String),
    })
  })
})
