import { describe, expect, it, vi } from 'vitest'
import { normalizeExternalUrl, openExternalUrl } from './external-links'
import { navegadorRequests } from './help-navegador'
import { get } from 'svelte/store'
import { webPeek } from './web-peek'
import { workspace } from './workspace'

const { invokeMock } = vi.hoisted(() => ({
  invokeMock: vi.fn(),
}))

vi.mock('@tauri-apps/api/core', () => ({
  invoke: invokeMock,
}))

describe('external-links', () => {
  it('normalizes complete HTTP(S) URLs', () => {
    expect(normalizeExternalUrl('https://openrouter.ai/settings/keys')).toBe(
      'https://openrouter.ai/settings/keys'
    )
  })

  it('rejects non-HTTP(S) protocols', () => {
    expect(() => normalizeExternalUrl('file:///C:/Windows/System32/cmd.exe')).toThrow(
      'Only HTTP(S) URLs can be opened externally.'
    )
    expect(() => normalizeExternalUrl('javascript:alert(1)')).toThrow(
      'Only HTTP(S) URLs can be opened externally.'
    )
  })

  const isPro = import.meta.env.VITE_LOCAL_ML === '1'
  const OWN_STORE_URI = isPro
    ? 'ms-windows-store://pdp/?ProductId=9NN2CJQ53NJB'
    : 'ms-windows-store://pdp/?ProductId=9N328K9L95JD'
  const OTHER_STORE_URI = isPro
    ? 'ms-windows-store://pdp/?ProductId=9N328K9L95JD'
    : 'ms-windows-store://pdp/?ProductId=9NN2CJQ53NJB'

  it("passes this variant's exact Store listing through unchanged", () => {
    expect(normalizeExternalUrl(OWN_STORE_URI)).toBe(OWN_STORE_URI)
  })

  it("rejects the other variant's Store listing", () => {
    expect(() => normalizeExternalUrl(OTHER_STORE_URI)).toThrow(
      'Only HTTP(S) URLs can be opened externally.'
    )
  })

  it('rejects any other Store URI', () => {
    for (const url of [
      'ms-windows-store://pdp/?ProductId=9NBLGGH4NNS1',
      'ms-windows-store://pdp/?ProductId=9N328K9L95JD&cid=x',
      'ms-windows-store://pdp/?productid=9N328K9L95JD',
      ' ms-windows-store://pdp/?ProductId=9N328K9L95JD',
      'ms-windows-store://home',
    ]) {
      expect(() => normalizeExternalUrl(url)).toThrow('Only HTTP(S) URLs can be opened externally.')
    }
  })

  it('opens a page in the floating window, leaving the screen as it was', async () => {
    await openExternalUrl('https://hlab.com.ar/')

    expect(get(webPeek)).toEqual({ url: 'https://hlab.com.ar/' })
    expect(workspace.activeNavigation.current.name).toBe('home')
    expect(invokeMock).not.toHaveBeenCalled()
    webPeek.set(null)
  })

  it('uses the Navegador when it is already on screen', async () => {
    workspace.navigateActive({ name: 'navegador' })
    await openExternalUrl('https://hlab.com.ar/')

    expect(navegadorRequests.take()).toEqual({ url: 'https://hlab.com.ar/', newTab: true })
    expect(get(webPeek)).toBeNull()
    workspace.activeNavigation.back()
  })

  it('leaves the Store and local addresses to the system', async () => {
    for (const url of [OWN_STORE_URI, 'http://localhost:8000/', 'http://192.168.0.1/']) {
      await openExternalUrl(url)
      expect(invokeMock).toHaveBeenLastCalledWith('open_external_url', { url })
    }
    expect(get(webPeek)).toBeNull()
  })
})
