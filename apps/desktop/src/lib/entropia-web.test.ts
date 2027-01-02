import { beforeEach, describe, expect, it, vi } from 'vitest'

const invoke = vi.fn()
vi.mock('@tauri-apps/api/core', () => ({ invoke: (...args: unknown[]) => invoke(...args) }))
const { uploadHandlers } = vi.hoisted(() => ({
  uploadHandlers: [] as Array<(event: { payload: { sent: number; total: number } }) => void>,
}))
vi.mock('@tauri-apps/api/event', () => ({
  listen: (_name: string, handler: (typeof uploadHandlers)[number]) => {
    uploadHandlers.push(handler)
    return Promise.resolve(() => uploadHandlers.splice(uploadHandlers.indexOf(handler), 1))
  },
}))

import { get } from 'svelte/store'
import { publishToEntropiaWeb, sendingLabel, webSending, whileSending } from './entropia-web'
import { webPeek } from './web-peek'

const published = { proyecto: 'Cartas', url: 'https://x', creado: true, documentos: 2, imagenes: 0 }

describe('publishToEntropiaWeb', () => {
  beforeEach(() => invoke.mockReset())

  it('connects through the browser the first time, then sends', async () => {
    let connected = false
    invoke.mockImplementation((command: string, args: { code?: string }) => {
      if (command === 'entropia_web_publish') {
        return connected ? Promise.resolve(published) : Promise.reject('entropia_web_not_connected')
      }
      if (command === 'entropia_web_connect_url') {
        expect(args.code).toMatch(/^[0-9a-f]{48}$/)
        return Promise.resolve(`https://hlab.com.ar/conectar-entropia/${args.code}?puerto=50123`)
      }
      if (command === 'entropia_web_connect') {
        connected = true
        return Promise.resolve('yo@ejemplo.org')
      }
      return Promise.resolve()
    })
    const onConnecting = vi.fn()
    const peeked: string[] = []
    const stop = webPeek.subscribe((peek) => peek && !peek.minimized && peeked.push(peek.url))

    await expect(publishToEntropiaWeb('{}', onConnecting)).resolves.toEqual(published)
    expect(onConnecting).toHaveBeenCalledOnce()
    expect(peeked).toEqual([expect.stringContaining('/conectar-entropia/')])
    // Folded, not closed: closing it would sign the person out of the site.
    expect(get(webPeek)?.minimized).toBe(true)
    webPeek.set(null)
    stop()
  })

  it('does not reconnect on other failures', async () => {
    invoke.mockImplementation((command: string) =>
      command === 'entropia_web_publish'
        ? Promise.reject('EntropIA Web respondió 422: sin items')
        : Promise.resolve()
    )
    const onConnecting = vi.fn()
    const failure = await publishToEntropiaWeb('{}', onConnecting).catch((error: unknown) => error)
    expect(failure).toBe('EntropIA Web respondió 422: sin items')
    expect(onConnecting).not.toHaveBeenCalled()
  })
})

describe('whileSending', () => {
  const label = () => {
    const sending = get(webSending)
    return sending ? sendingLabel(sending) : null
  }
  const upload = (sent: number, total: number) =>
    uploadHandlers.forEach((handler) => handler({ payload: { sent, total } }))

  it('shows each step of the send in the footer and clears it at the end', async () => {
    let finish: () => void = () => {}
    let connectingLabel: string | null = null
    const done = whileSending({ kind: 'collection', id: 'c1', name: 'Cartas' }, (update) => {
      update({ connecting: true })
      connectingLabel = label()
      update({ connecting: false, part: { index: 2, total: 3 } })
      return new Promise<void>((resolve) => (finish = resolve))
    })
    await vi.waitFor(() => expect(get(webSending)?.part).toBeDefined())

    expect(label()).toBe('Preparando «Cartas» para EntropIA Web... (tanda 2 de 3)')
    upload(400, 1000)
    expect(label()).toBe('Enviando «Cartas» a EntropIA Web: 40 % (tanda 2 de 3)')
    upload(1000, 1000)
    expect(label()).toBe('EntropIA Web está guardando «Cartas»... (tanda 2 de 3)')

    finish()
    await done
    expect(connectingLabel).toBe(
      'Se abrió una ventana: entrá con tu cuenta y apretá «Conectar». El envío continúa automáticamente.'
    )
    expect(get(webSending)).toBeNull()
    expect(uploadHandlers).toHaveLength(0)
  })

  it('clears the footer when the send fails', async () => {
    await expect(
      whileSending({ kind: 'writing', id: 'w1', name: 'Tesis' }, () => Promise.reject('caído'))
    ).rejects.toBe('caído')
    expect(get(webSending)).toBeNull()
  })
})
