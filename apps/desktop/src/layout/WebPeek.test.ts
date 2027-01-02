import { fireEvent, render, screen, waitFor } from '@testing-library/svelte'
import { get } from 'svelte/store'
import { beforeEach, describe, expect, it, vi } from 'vitest'

const { invokeMock } = vi.hoisted(() => ({ invokeMock: vi.fn() }))
vi.mock('@tauri-apps/api/core', () => ({ invoke: invokeMock }))
vi.mock('@tauri-apps/api/event', () => ({ listen: () => Promise.resolve(() => {}) }))

import { navegadorSession } from '$lib/navegador'
import { navegadorStore } from '$lib/navegador-store'
import { webPeek } from '$lib/web-peek'
import { workspace } from '$lib/workspace'
import NavegadorView from '../views/NavegadorView.svelte'
import WebPeek from './WebPeek.svelte'

const URL_ = 'https://hlab.com.ar/s/1'
const state = {
  tabs: [{ id: 7, url: URL_, title: 'HLab', blocked: null }],
  active: 7,
  revision: 1,
}
const commands = () => invokeMock.mock.calls.map(([command]) => command as string)

describe('WebPeek', () => {
  beforeEach(async () => {
    invokeMock.mockReset()
    invokeMock.mockResolvedValue(state)
    await navegadorSession.close()
    navegadorStore.reset()
    invokeMock.mockClear()
    vi.spyOn(Element.prototype, 'getBoundingClientRect').mockReturnValue(
      new DOMRect(16, 200, 460, 500)
    )
    webPeek.set({ url: URL_ })
  })

  async function open() {
    const command = navegadorSession.isOpen() ? 'navegador_state' : 'navegador_open'
    const view = render(WebPeek, { url: URL_ })
    await waitFor(() => expect(commands()).toContain(command))
    await waitFor(() => expect(screen.getByText('hlab.com.ar')).toBeInTheDocument())
    return view
  }

  it.each([false, true])(
    'tracks its own redirected private-only page (open=%s)',
    async (opened) => {
      if (opened)
        await navegadorSession.show('browser', URL_, { x: 0, y: 0, width: 500, height: 500 })
      invokeMock.mockClear()
      invokeMock.mockImplementation(async (command) => {
        const id = opened && command === 'navegador_state' ? 1 : 7
        return {
          private_only: true,
          tabs: [{ id, private: true, url: 'https://login.example.org/' }],
          active: id,
        }
      })
      render(WebPeek, { url: URL_ })
      expect(await screen.findByText('login.example.org')).toBeInTheDocument()
      if (opened) {
        expect(invokeMock).toHaveBeenCalledWith('navegador_navigate', { tab: 7, url: URL_ })
        expect(invokeMock).toHaveBeenCalledWith('navegador_set_visible', { visible: true })
      }
    }
  )

  it('selects a normal tab before showing the browser when the private tab is blank', async () => {
    await navegadorSession.show('browser', URL_, { x: 0, y: 0, width: 500, height: 500 })
    invokeMock.mockClear()
    invokeMock.mockImplementation(async (command) =>
      command === 'navegador_state' ? { tabs: [{ id: 1, private: true }], active: 1 } : state
    )
    await open()
    await waitFor(() =>
      expect(invokeMock).toHaveBeenCalledWith('navegador_navigate', { tab: 7, url: URL_ })
    )
    expect(invokeMock).toHaveBeenCalledWith('navegador_new_tab')
    expect(commands().indexOf('navegador_set_visible')).toBeGreaterThan(
      commands().indexOf('navegador_new_tab')
    )
  })

  it('refuses a full browser without revealing, navigating or closing a private tab', async () => {
    await navegadorSession.show('browser', URL_, { x: 0, y: 0, width: 500, height: 500 })
    invokeMock.mockClear()
    invokeMock.mockResolvedValue({
      tabs: [1, 2, 3, 4].map((id) => ({ id, private: true })),
      active: 1,
    })
    const view = await open()
    expect(await screen.findByRole('alert')).toHaveTextContent('ya hay 4 abiertas')
    view.unmount()
    expect(commands()).not.toContain('navegador_navigate')
    expect(commands()).not.toContain('navegador_close_tab')
    expect(invokeMock).not.toHaveBeenCalledWith('navegador_set_visible', { visible: true })
  })

  it.each([
    { id: 8, private: false },
    { id: 7, private: true },
  ])('does not reveal a changed navigation target %o', async (changed) => {
    await navegadorSession.show('browser', URL_, { x: 0, y: 0, width: 500, height: 500 })
    invokeMock.mockClear()
    invokeMock.mockImplementation(async (command) =>
      command === 'navegador_navigate'
        ? { tabs: [changed], active: changed.id }
        : { tabs: [{ id: 7 }], active: 7 }
    )
    await open()
    await waitFor(() => expect(commands()).toContain('navegador_navigate'))
    expect(commands()).not.toContain('navegador_set_bounds')
    expect(invokeMock).not.toHaveBeenCalledWith('navegador_set_visible', { visible: true })
    expect(screen.getByRole('alert')).toBeInTheDocument()
  })

  it('checks the native profile before restoring a minimized page with stale local state', async () => {
    await open()
    await fireEvent.click(screen.getByRole('button', { name: 'Minimizar' }))
    await waitFor(() =>
      expect(invokeMock).toHaveBeenCalledWith('navegador_set_visible', { visible: false })
    )
    invokeMock.mockClear()
    invokeMock.mockResolvedValue({ tabs: [{ id: 7, private: true }], active: 7 })
    await fireEvent.click(screen.getByRole('button', { name: 'Volver a mostrar' }))
    expect(await screen.findByRole('alert')).toBeInTheDocument()
    expect(commands()).toContain('navegador_state')
    expect(commands()).not.toContain('navegador_set_bounds')
    expect(invokeMock).not.toHaveBeenCalledWith('navegador_set_visible', { visible: true })
  })

  it('loads the page in its own box and hides it while minimized', async () => {
    await open()
    expect(invokeMock).toHaveBeenCalledWith('navegador_open', {
      url: URL_,
      x: 16,
      y: 200,
      width: 460,
      height: 500,
    })
    await fireEvent.click(screen.getByRole('button', { name: 'Minimizar' }))
    await waitFor(() =>
      expect(invokeMock).toHaveBeenCalledWith('navegador_set_visible', { visible: false })
    )
    await fireEvent.click(screen.getByRole('button', { name: 'Volver a mostrar' }))
    await waitFor(() =>
      expect(invokeMock).toHaveBeenLastCalledWith('navegador_set_visible', { visible: true })
    )
  })

  it('says why a page was refused outside the box the page covers', async () => {
    const tabs = [{ ...state.tabs[0], blocked: 'only https' }]
    invokeMock.mockResolvedValue({ ...state, tabs, revision: 2 })
    const { container } = await open()
    const notice = await screen.findByRole('alert')
    expect(notice).toHaveTextContent('only https')
    expect(container.querySelector('.web-peek__page')).not.toContainElement(notice)
  })

  it('folds without losing the page when it is told to', async () => {
    await open()
    webPeek.set({ url: URL_, minimized: true })
    expect(await screen.findByRole('button', { name: 'Volver a mostrar' })).toBeInTheDocument()
    expect(commands()).not.toContain('navegador_close_tab')
    expect(commands().filter((command) => command === 'navegador_open')).toHaveLength(1)
  })

  it('closes its page with the window', async () => {
    const view = await open()
    await fireEvent.click(screen.getByRole('button', { name: 'Cerrar' }))
    expect(get(webPeek)).toBeNull()
    view.unmount()
    await waitFor(() => expect(invokeMock).toHaveBeenCalledWith('navegador_close_tab', { tab: 7 }))
  })

  it('hands the same page to the Navegador, in a tab of its own', async () => {
    const from = workspace.activeTabId
    const view = await open()
    invokeMock.mockClear()
    await fireEvent.click(screen.getByRole('button', { name: 'Abrir en el Navegador' }))
    expect(get(webPeek)).toBeNull()
    view.unmount()
    expect(workspace.activeNavigation.current.name).toBe('navegador')
    expect(workspace.navigationFor(from).current.name).toBe('home')

    vi.spyOn(Element.prototype, 'getBoundingClientRect').mockReturnValue(
      new DOMRect(80, 90, 1100, 720)
    )
    const browser = render(NavegadorView)
    await waitFor(() =>
      expect(invokeMock).toHaveBeenCalledWith('navegador_set_visible', { visible: true })
    )
    expect(screen.getByRole('button', { name: 'HLab' })).toHaveAttribute('aria-current', 'true')
    expect(screen.getByRole('textbox', { name: 'Dirección' })).toHaveValue(URL_)

    workspace.closeTab(workspace.activeTabId)
    browser.unmount()
    const placement = () =>
      invokeMock.mock.calls.filter(([cmd]) => cmd.startsWith('navegador_set_'))
    await waitFor(() =>
      expect(placement()).toEqual([
        ['navegador_set_visible', { visible: false }],
        ['navegador_set_bounds', { x: 80, y: 90, width: 1100, height: 720 }],
        ['navegador_set_visible', { visible: true }],
        ['navegador_set_visible', { visible: false }],
      ])
    )
    expect(commands()).not.toContainEqual(
      expect.stringMatching(/^navegador_(open|new_tab|navigate|reload|close_tab|close)$/)
    )
    expect(get(webPeek)).toBeNull()
  })
})
