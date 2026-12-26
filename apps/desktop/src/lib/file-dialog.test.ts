import { readFileSync } from 'node:fs'
import { resolve } from 'node:path'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { invoke } from '@tauri-apps/api/core'
import * as dialog from '@tauri-apps/plugin-dialog'
import { open, save } from './file-dialog'

const mockInvoke = vi.mocked(invoke)

beforeEach(() => {
  localStorage.clear()
  mockInvoke.mockReset()
  mockInvoke.mockResolvedValue('C:\\Users\\ana\\Documents')
  vi.mocked(dialog.open).mockReset()
  vi.mocked(dialog.save).mockReset()
})

describe('file dialogs', () => {
  it('save a file name inside the start folder', async () => {
    vi.mocked(dialog.save).mockResolvedValue(null)
    await save({ defaultPath: 'coleccion.json' })
    expect(dialog.save).toHaveBeenCalledWith({
      defaultPath: 'C:\\Users\\ana\\Documents\\coleccion.json',
    })
  })

  it('open in the start folder and keep the other options', async () => {
    vi.mocked(dialog.open).mockResolvedValue(null)
    await open({ multiple: true })
    expect(dialog.open).toHaveBeenCalledWith({
      multiple: true,
      defaultPath: 'C:\\Users\\ana\\Documents',
    })
  })

  it('ask for the folder of the last file chosen, in any dialog', async () => {
    vi.mocked(dialog.open).mockResolvedValue(['D:\\actas\\uno.pdf'] as never)
    await open({ multiple: true })
    await save({ defaultPath: 'x.json' })
    expect(mockInvoke).toHaveBeenLastCalledWith('dialog_start_folder', { last: 'D:\\actas\\' })
  })

  it('remember a chosen folder itself, and nothing when cancelled', async () => {
    vi.mocked(dialog.open).mockResolvedValueOnce('/home/ana/fuentes' as never)
    await open({ directory: true })
    vi.mocked(dialog.open).mockResolvedValueOnce(null)
    await open({ directory: true })
    await open({ directory: true })
    expect(mockInvoke).toHaveBeenLastCalledWith('dialog_start_folder', {
      last: '/home/ana/fuentes',
    })
  })

  it('respect a folder the caller chose', async () => {
    await open({ directory: true, defaultPath: 'E:\\descargas' })
    expect(dialog.open).toHaveBeenCalledWith({ directory: true, defaultPath: 'E:\\descargas' })
    expect(mockInvoke).not.toHaveBeenCalled()
  })

  it('still open when the start folder is unknown', async () => {
    mockInvoke.mockRejectedValue(new Error('no command'))
    await save({ defaultPath: 'x.json' })
    expect(dialog.save).toHaveBeenCalledWith({ defaultPath: 'x.json' })
  })

  it('are never opened around this module', () => {
    const sources = import.meta.glob('../**/*.{ts,svelte}')
    const offenders = Object.keys(sources)
      .filter((path) => !path.endsWith('.test.ts') && !path.endsWith('/test-setup.ts'))
      .filter((path) => !path.endsWith('/file-dialog.ts') && path !== './file-dialog.ts')
      .filter((path) =>
        readFileSync(resolve(__dirname, path), 'utf8').includes("from '@tauri-apps/plugin-dialog'")
      )
    expect(offenders).toEqual([])
  })
})
