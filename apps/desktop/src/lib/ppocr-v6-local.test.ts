import { invoke } from '@tauri-apps/api/core'
import { expect, it, vi } from 'vitest'
import { ppocrV6DeleteModels } from './ppocr-v6-local'

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }))

it('deletes the local OCRL package and returns the bytes freed', async () => {
  const ipc = vi.mocked(invoke)
  ipc.mockResolvedValueOnce(24)

  await expect(ppocrV6DeleteModels()).resolves.toBe(24)
  expect(ipc.mock.calls).toEqual([['ppocr_v6_delete_models']])
})
