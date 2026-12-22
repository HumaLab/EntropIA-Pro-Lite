import { beforeEach, describe, expect, it, vi } from 'vitest'

const invoke = vi.fn()
vi.mock('@tauri-apps/api/core', () => ({ invoke: (...args: unknown[]) => invoke(...args) }))

import { publishToEntropiaWeb } from './entropia-web'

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
        return Promise.resolve(`https://hlab.com.ar/conectar-entropia/${args.code}`)
      }
      if (command === 'entropia_web_connect') {
        connected = true
        return Promise.resolve('yo@ejemplo.org')
      }
      return Promise.resolve()
    })
    const onConnecting = vi.fn()

    await expect(publishToEntropiaWeb('{}', onConnecting)).resolves.toEqual(published)
    expect(onConnecting).toHaveBeenCalledOnce()
    expect(invoke).toHaveBeenCalledWith('open_external_url', {
      url: expect.stringContaining('/conectar-entropia/'),
    })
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
