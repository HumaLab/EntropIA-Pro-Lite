import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { LOCAL_ML } from './capabilities'
import { isInflight } from './inflight.svelte'
import {
  missesOrientation,
  OCRL_PACKAGE_DOWNLOAD,
  ppocrV6DeleteModels,
  ppocrV6DownloadModels,
  ppocrV6LocalInfo,
  type PpocrV6LocalInfo,
} from './ppocr-v6-local'

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }))

const ipc = vi.mocked(invoke)
const handlers = new Map<string, (event: { payload: unknown }) => void>()
const unlisten = vi.fn()

function emit(event: string, payload: unknown = {}) {
  handlers.get(event)?.({ payload })
}

beforeEach(() => {
  ipc.mockReset()
  handlers.clear()
  unlisten.mockClear()
  vi.mocked(listen).mockImplementation((async (
    name: string,
    handler: (event: { payload: unknown }) => void
  ) => {
    handlers.set(name, handler)
    return unlisten
  }) as unknown as typeof listen)
})

it('asks the backend for the package in both variants', async () => {
  const info = { installed: false, download_bytes: 70_242_664, models_dir: '', repo_url: '' }
  ipc.mockResolvedValueOnce(info)
  await expect(ppocrV6LocalInfo()).resolves.toEqual(info)
  expect(ipc.mock.calls).toEqual([['ppocr_v6_local_info']])
})

it('deletes the local OCRL package and returns the bytes freed', async () => {
  ipc.mockResolvedValueOnce(24)

  await expect(ppocrV6DeleteModels()).resolves.toBe(24)
  expect(ipc.mock.calls).toEqual([['ppocr_v6_delete_models']])
})

it('is in progress until the download ends, and reports a refused one', async () => {
  let refuse!: (error: unknown) => void
  ipc.mockReturnValueOnce(new Promise((_, reject) => (refuse = reject)))
  const download = ppocrV6DownloadModels()
  expect(isInflight(OCRL_PACKAGE_DOWNLOAD)).toBe(true)
  await vi.waitFor(() => expect(ipc).toHaveBeenCalledWith('ppocr_v6_download_models'))
  refuse('Sin espacio')
  await expect(download).rejects.toBe('Sin espacio')
  expect(isInflight(OCRL_PACKAGE_DOWNLOAD)).toBe(false)
})

it.each(['complete', 'already complete'])('ends at once when the answer is %s', async (state) => {
  ipc.mockResolvedValueOnce(state)
  await expect(ppocrV6DownloadModels()).resolves.toBeUndefined()
  expect(ipc.mock.calls).toEqual([['ppocr_v6_download_models']])
})

describe.runIf(LOCAL_ML)('the background download of Pro', () => {
  let installed: boolean

  async function start() {
    installed = false
    ipc.mockImplementation(async (command) =>
      command === 'ppocr_v6_local_info' ? { installed } : 'started'
    )
    const settled = vi.fn()
    const download = ppocrV6DownloadModels()
    download.then(settled, settled)
    await vi.waitFor(() => expect(ipc).toHaveBeenCalledWith('ppocr_v6_download_models'))
    await new Promise((resolve) => setTimeout(resolve, 0))
    expect(settled).not.toHaveBeenCalled()
    return { download, settled }
  }

  it('ends when the whole package is installed, not with its first file', async () => {
    const { download, settled } = await start()
    emit('ppocr-v6:download_complete')
    await new Promise((resolve) => setTimeout(resolve, 0))
    expect(settled).not.toHaveBeenCalled()
    expect(isInflight(OCRL_PACKAGE_DOWNLOAD)).toBe(true)

    installed = true
    emit('ppocr-v6:download_complete')
    await expect(download).resolves.toBeUndefined()
    expect(isInflight(OCRL_PACKAGE_DOWNLOAD)).toBe(false)
    expect(unlisten).toHaveBeenCalledTimes(handlers.size)
  })

  it('fails with the error the job reports', async () => {
    const { download } = await start()
    emit('ppocr-v6:download_error', { error: 'Verificación fallida' })
    await expect(download).rejects.toThrow('Verificación fallida')
    expect(isInflight(OCRL_PACKAGE_DOWNLOAD)).toBe(false)
    expect(unlisten).toHaveBeenCalledTimes(handlers.size)
  })
})

describe('missesOrientation', () => {
  const info = { installed: true, orientation_installed: false } as PpocrV6LocalInfo

  it('is true only for an installed package without the orientation model', () => {
    expect(missesOrientation(info)).toBe(true)
    expect(missesOrientation({ ...info, orientation_installed: true })).toBe(false)
    expect(missesOrientation({ ...info, installed: false })).toBe(false)
  })
})
