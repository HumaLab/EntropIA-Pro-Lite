import { fireEvent, render, screen, waitFor } from '@testing-library/svelte'
import { describe, expect, it, vi, beforeEach, afterEach } from 'vitest'
import CommandPalette from './CommandPalette.svelte'
import { locale } from '$lib/i18n'
import { NavigationStore } from '$lib/navigation'
import * as registryModule from '$lib/command-palette/registry'
import { OPEN_PALETTE_EVENT, type PaletteContext } from '$lib/command-palette/registry'

const storeRef = vi.hoisted(() => ({
  current: {
    items: { searchGlobal: vi.fn() },
    collections: { findById: vi.fn() },
  },
}))

vi.mock('$lib/db', () => ({
  getStore: () => storeRef.current,
}))

function deferred<T>() {
  let resolve!: (value: T) => void
  let reject!: (reason?: unknown) => void
  const promise = new Promise<T>((res, rej) => {
    resolve = res
    reject = rej
  })
  return { promise, resolve, reject }
}

async function openWith(variant: PaletteContext['variant'] = 'pro') {
  const navigation = new NavigationStore()
  const detail: PaletteContext = { paneId: 'tab-1', navigation, variant }
  window.dispatchEvent(new CustomEvent(OPEN_PALETTE_EVENT, { detail }))
  return navigation
}

describe('CommandPalette', () => {
  beforeEach(() => {
    locale.set('es')
    localStorage.clear()
    vi.useFakeTimers()
    storeRef.current.items.searchGlobal.mockReset()
    storeRef.current.collections.findById.mockReset()
    storeRef.current.items.searchGlobal.mockResolvedValue([])
    render(CommandPalette)
  })

  afterEach(() => {
    vi.useRealTimers()
    localStorage.clear()
    vi.restoreAllMocks()
  })

  it('renders nothing while closed', () => {
    expect(screen.queryByRole('combobox')).not.toBeInTheDocument()
  })

  it('opens with grouped actions in registry order', async () => {
    await openWith()
    expect(await screen.findByRole('combobox', { name: 'Paleta de comandos' })).toBeInTheDocument()
    for (const group of ['Acciones', 'Navegación', 'Configuración']) {
      expect(screen.getByRole('group', { name: group })).toBeInTheDocument()
    }
    expect(screen.getByRole('option', { name: /Colecciones/ })).toBeInTheDocument()
    expect(screen.queryByRole('group', { name: 'Recientes' })).not.toBeInTheDocument()
  })

  it('filters actions as you type', async () => {
    await openWith()
    const input = await screen.findByRole('combobox')
    await fireEvent.input(input, { target: { value: 'chat' } })
    expect(screen.getByRole('option', { name: /Chat de investigación/ })).toBeInTheDocument()
    expect(screen.queryByRole('option', { name: /Colecciones/ })).not.toBeInTheDocument()
  })

  it('moves with arrows and runs the action on the pane captured at open', async () => {
    const captured = await openWith()
    const untouched = new NavigationStore()
    const input = await screen.findByRole('combobox')

    // Empty query: recents/category order — 0 nuevo documento, 1 tema,
    // 2 inicio, 3 colecciones.
    await fireEvent.keyDown(input, { key: 'ArrowDown' })
    await fireEvent.keyDown(input, { key: 'ArrowDown' })
    await fireEvent.keyDown(input, { key: 'ArrowDown' })
    expect(screen.getByRole('option', { name: /Colecciones/ })).toHaveAttribute(
      'aria-selected',
      'true'
    )

    await fireEvent.keyDown(input, { key: 'Enter' })

    expect(captured.current.name).toBe('collections')
    expect(untouched.current.name).toBe('home')
  })

  it('scrolls the keyboard-active option into view in a long result list', async () => {
    const original = Object.getOwnPropertyDescriptor(HTMLElement.prototype, 'scrollIntoView')
    const scrollIntoView = vi.fn()
    Object.defineProperty(HTMLElement.prototype, 'scrollIntoView', {
      configurable: true,
      value: scrollIntoView,
    })
    vi.spyOn(registryModule, 'buildPaletteActions').mockReturnValue(
      Array.from({ length: 24 }, (_, index) => ({
        id: `scroll-test-${index}`,
        titleKey: 'palette.action.cycleTheme',
        aliases: [],
        category: 'action' as const,
        availability: () => ({ allowed: true }),
        run: vi.fn(),
      }))
    )

    try {
      await openWith()
      const input = await screen.findByRole('combobox')
      await fireEvent.keyDown(input, { key: 'ArrowDown' })
      expect(scrollIntoView).toHaveBeenCalledWith({ block: 'nearest' })
    } finally {
      if (original) Object.defineProperty(HTMLElement.prototype, 'scrollIntoView', original)
      else Reflect.deleteProperty(HTMLElement.prototype, 'scrollIntoView')
    }
  })

  it('closes on Escape and returns focus to the previously focused element', async () => {
    const outside = document.createElement('button')
    outside.textContent = 'fuera'
    document.body.appendChild(outside)
    outside.focus()

    await openWith()
    const input = await screen.findByRole('combobox')
    await waitFor(() => expect(input).toHaveFocus())

    await fireEvent.keyDown(input, { key: 'Escape' })

    await waitFor(() => expect(screen.queryByRole('combobox')).not.toBeInTheDocument())
    expect(outside).toHaveFocus()
    outside.remove()
  })

  it('never runs a command mid-IME-composition', async () => {
    const captured = await openWith()
    const input = await screen.findByRole('combobox')

    await fireEvent.input(input, { target: { value: 'colecciones' } })
    await fireEvent.keyDown(input, { key: 'Enter', isComposing: true })

    expect(captured.current.name).toBe('home')
    expect(screen.getByRole('combobox')).toBeInTheDocument()
  })

  it('discards stale document results', async () => {
    const first = deferred<never[]>()
    const second = deferred<{ id: string; collectionId: string; title: string }[]>()
    storeRef.current.items.searchGlobal
      .mockImplementationOnce(() => first.promise as never)
      .mockImplementationOnce(() => second.promise as never)
    storeRef.current.collections.findById.mockResolvedValue({ id: 'col-1', name: 'Colección A' })

    await openWith()
    const input = await screen.findByRole('combobox')
    await fireEvent.input(input, { target: { value: 'a' } })
    await vi.advanceTimersByTimeAsync(200)
    await fireEvent.input(input, { target: { value: 'ab' } })
    await vi.advanceTimersByTimeAsync(200)

    first.resolve([])
    second.resolve([{ id: 'item-9', collectionId: 'col-1', title: 'Acta tardía' }])
    await vi.advanceTimersByTimeAsync(0)

    await waitFor(() =>
      expect(screen.getByRole('option', { name: /Acta tardía/ })).toBeInTheDocument()
    )
  })

  it('opens documents on the captured pane', async () => {
    storeRef.current.items.searchGlobal.mockResolvedValue([
      { id: 'item-1', collectionId: 'col-1', title: 'Acta fundacional' },
    ])
    storeRef.current.collections.findById.mockResolvedValue({ id: 'col-1', name: 'Colección A' })

    const captured = await openWith()
    const input = await screen.findByRole('combobox')
    await fireEvent.input(input, { target: { value: 'acta' } })
    await vi.advanceTimersByTimeAsync(300)

    await waitFor(() =>
      expect(screen.getByRole('option', { name: /Acta fundacional/ })).toBeInTheDocument()
    )
    await fireEvent.click(screen.getByRole('option', { name: /Acta fundacional/ }))

    expect(captured.current).toMatchObject({ name: 'item', itemId: 'item-1' })
    expect(screen.queryByRole('combobox')).not.toBeInTheDocument()
  })

  it('shows an unavailable action with its reason and never runs it', async () => {
    const runMock = vi.fn()
    const allowedRunMock = vi.fn()
    vi.spyOn(registryModule, 'buildPaletteActions').mockReturnValue([
      {
        id: 'denied',
        titleKey: 'palette.title',
        aliases: [],
        category: 'action',
        availability: () => ({
          allowed: false,
          reasonKey: 'palette.unavailable.proOnly',
          visibleWhenDenied: true,
        }),
        run: runMock,
      },
      {
        id: 'allowed',
        titleKey: 'palette.action.cycleTheme',
        aliases: [],
        category: 'action',
        availability: () => ({ allowed: true }),
        run: allowedRunMock,
      },
    ])

    await openWith()
    expect(await screen.findByText('Solo disponible en EntropIA Pro')).toBeInTheDocument()

    const input = screen.getByRole('combobox')
    await fireEvent.keyDown(input, { key: 'Enter' })
    expect(runMock).not.toHaveBeenCalled()
    expect(screen.getByRole('combobox')).toBeInTheDocument()

    await fireEvent.click(screen.getByRole('option', { name: /Cambiar tema/ }))
    expect(allowedRunMock).toHaveBeenCalledOnce()
  })

  it('hides the Pro-only dependencias action in Lite', async () => {
    await openWith('lite')
    await screen.findByRole('combobox')
    expect(screen.queryByRole('option', { name: /Dependencias de IA/ })).not.toBeInTheDocument()
  })

  it('records runs as recents and shows them on the next open', async () => {
    await openWith()
    const input = await screen.findByRole('combobox')
    await fireEvent.input(input, { target: { value: 'colecciones' } })
    await fireEvent.keyDown(input, { key: 'Enter' })
    await waitFor(() => expect(screen.queryByRole('combobox')).not.toBeInTheDocument())

    await openWith()
    await screen.findByRole('combobox')
    expect(screen.getByRole('group', { name: 'Recientes' })).toBeInTheDocument()
    expect(screen.getByRole('group', { name: 'Recientes' }).textContent).toContain('Colecciones')
  })

  it('shows the Pro-only dependencias action in Pro', async () => {
    await openWith('pro')
    await screen.findByRole('combobox')
    expect(screen.getByRole('option', { name: /Dependencias de IA/ })).toBeInTheDocument()
  })
})
