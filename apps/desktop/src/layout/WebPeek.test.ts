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
    const view = render(WebPeek, { url: URL_ })
    await waitFor(() => expect(commands()).toContain('navegador_state'))
    await waitFor(() => expect(screen.getByText('hlab.com.ar')).toBeInTheDocument())
    return view
  }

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
