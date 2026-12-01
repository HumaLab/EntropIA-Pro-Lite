import { get } from 'svelte/store'
import { describe, expect, it, vi } from 'vitest'
import {
  NAVEGADOR_OPEN_REQUEST_EVENT,
  createNavegadorRequests,
  installHelpNavegador,
  requestAddress,
  type HelpNavegadorRequest,
} from './help-navegador'

describe('requestAddress', () => {
  it('keeps an address the backend already checked', () => {
    expect(requestAddress({ url: 'https://hlab.com.ar/', newTab: false }, 'google')).toBe(
      'https://hlab.com.ar/'
    )
  })

  it("turns a search into the person's engine results page", () => {
    expect(requestAddress({ query: 'archivos obreros', newTab: true }, 'duckduckgo')).toBe(
      'https://duckduckgo.com/?q=archivos%20obreros'
    )
    expect(requestAddress({ query: 'hlab', newTab: false }, 'google')).toBe(
      'https://www.google.com/search?q=hlab'
    )
  })

  it('is empty when the request carries nothing to load', () => {
    expect(requestAddress({ newTab: false }, 'duckduckgo')).toBe('')
  })
})

describe('createNavegadorRequests', () => {
  it('hands each request out once, the latest one winning', () => {
    const requests = createNavegadorRequests()
    requests.push({ url: 'https://a.org/', newTab: false })
    requests.push({ url: 'https://b.org/', newTab: true })
    expect(get(requests)?.url).toBe('https://b.org/')
    expect(requests.take()).toEqual({ url: 'https://b.org/', newTab: true })
    expect(requests.take()).toBeNull()
    expect(get(requests)).toBeNull()
  })
})

describe('installHelpNavegador', () => {
  it('queues the request and shows the Navegador when the agent asks', async () => {
    let deliver: ((request: HelpNavegadorRequest) => void) | undefined
    const stop = vi.fn()
    const listen = vi.fn(
      async (event: string, handler: (request: HelpNavegadorRequest) => void) => {
        expect(event).toBe(NAVEGADOR_OPEN_REQUEST_EVENT)
        deliver = handler
        return stop
      }
    )
    const workspace = { navigateActive: vi.fn() }
    const requests = createNavegadorRequests()

    const uninstall = installHelpNavegador(workspace, { listen, requests })
    await Promise.resolve()
    deliver?.({ url: 'https://hlab.com.ar/', newTab: false })

    expect(workspace.navigateActive).toHaveBeenCalledWith({ name: 'navegador' })
    expect(requests.take()).toEqual({ url: 'https://hlab.com.ar/', newTab: false })

    uninstall()
    await Promise.resolve()
    expect(stop).toHaveBeenCalled()
  })

  it('ignores a payload without anything to load', async () => {
    let deliver: ((request: HelpNavegadorRequest) => void) | undefined
    const listen = vi.fn(
      async (_event: string, handler: (request: HelpNavegadorRequest) => void) => {
        deliver = handler
        return () => undefined
      }
    )
    const workspace = { navigateActive: vi.fn() }
    const requests = createNavegadorRequests()
    installHelpNavegador(workspace, { listen, requests })
    await Promise.resolve()
    deliver?.({ newTab: true })
    expect(workspace.navigateActive).not.toHaveBeenCalled()
    expect(requests.take()).toBeNull()
  })
})
