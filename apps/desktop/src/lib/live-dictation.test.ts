import { expect, it, vi } from 'vitest'
import { invoke } from '@tauri-apps/api/core'
import { transcribeDictation } from './transcription'
import * as settings from './settings'

const preferences = vi.spyOn(settings, 'settingsGetMany').mockResolvedValue({
  stt_mode: 'assemblyai',
  stt_live_dictation: 'true',
})
const pro = import.meta.env.VITE_LOCAL_ML === '1'

it.each([
  [null, null, null, false],
  ['assemblyai', 'false', 'true', false],
  ['local', 'true', null, !pro],
  ['auto', 'true', 'true', !pro],
  ['local', null, 'true', pro],
  [null, null, 'true', pro],
] as const)('gates live IPC for mode=%s cloud=%s local=%s', async (mode, cloud, local, enabled) => {
  preferences.mockResolvedValueOnce({
    stt_mode: mode,
    stt_live_dictation: cloud,
    stt_live_dictation_local: local,
  })
  const ipc = vi.mocked(invoke).mockReset().mockResolvedValue(null)
  expect(await transcribeDictation.startLive(48000, vi.fn(), vi.fn())).toBeNull()
  expect(preferences).toHaveBeenCalledWith(
    expect.arrayContaining(['stt_mode', 'stt_live_dictation', 'stt_live_dictation_local'])
  )
  expect(ipc).toHaveBeenCalledTimes(enabled ? 1 : 0)
})

it('returns to batch on stalled preferences and ignores a late opt-in', async () => {
  vi.useFakeTimers()
  try {
    let resolve!: (value: Record<string, string>) => void
    preferences.mockReturnValueOnce(
      new Promise((done) => {
        resolve = done
      })
    )
    const ipc = vi.mocked(invoke).mockReset()
    const result = vi.fn()
    const pending = transcribeDictation.startLive(48000, vi.fn(), vi.fn()).then(result)
    await vi.advanceTimersByTimeAsync(2000)
    expect(result).toHaveBeenCalledExactlyOnceWith(null)
    resolve({ stt_mode: 'assemblyai', stt_live_dictation: 'true' })
    await pending
    expect(ipc).not.toHaveBeenCalled()
  } finally {
    vi.useRealTimers()
  }
})

it('keeps batch available when preferences cannot be read', async () => {
  preferences.mockRejectedValueOnce(new Error('unavailable'))
  const ipc = vi.mocked(invoke).mockReset()
  expect(await transcribeDictation.startLive(48000, vi.fn(), vi.fn())).toBeNull()
  expect(ipc).not.toHaveBeenCalled()
})

vi.mock('@tauri-apps/api/core', () => ({
  invoke: vi.fn(),
  Channel: class {
    onmessage?: (text: string) => void
  },
}))

it('streams ordered 100ms PCM frames across callback boundaries and pads the tail before stop', async () => {
  let ack!: () => void
  const ipc = vi
    .mocked(invoke)
    .mockReset()
    .mockResolvedValueOnce('id')
    .mockReturnValueOnce(
      new Promise<void>((resolve) => {
        ack = resolve
      })
    )
    .mockResolvedValueOnce(undefined)
    .mockResolvedValueOnce('final')
  const preview = vi.fn()
  const session = await transcribeDictation.startLive(44100, preview, vi.fn())
  const channel = ipc.mock.calls[0]![1] as { onPartial: { onmessage(text: string): void } }
  expect(ipc).toHaveBeenCalledWith('live_dictation_start', channel)
  channel.onPartial.onmessage('partial')
  expect(preview).toHaveBeenCalledWith('partial')
  session!.push(new Float32Array(4096).fill(-1))
  session!.push(new Float32Array(314).fill(-1))
  session!.push(new Float32Array(441).fill(1))
  const stopping = session!.stop(false)
  await vi.waitFor(() => expect(ipc).toHaveBeenCalledTimes(2))
  expect(ipc).toHaveBeenNthCalledWith(2, 'live_dictation_audio', {
    sessionId: 'id',
    samples: Array(1600).fill(-32768),
  })
  ack()
  expect(await stopping).toBe('final')
  expect(ipc).toHaveBeenNthCalledWith(3, 'live_dictation_audio', {
    sessionId: 'id',
    samples: [...Array(160).fill(32767), ...Array(1440).fill(0)],
  })
  expect(ipc).toHaveBeenNthCalledWith(4, 'live_dictation_stop', { sessionId: 'id', cancel: false })
})

it('cancels queued frames even if normal stop has begun draining', async () => {
  let ack!: () => void
  const ipc = vi
    .mocked(invoke)
    .mockReset()
    .mockResolvedValueOnce('id')
    .mockReturnValueOnce(
      new Promise<void>((resolve) => {
        ack = resolve
      })
    )
    .mockResolvedValue('')
  const session = await transcribeDictation.startLive(48000, vi.fn(), vi.fn())
  session!.push(new Float32Array(9600))
  const stopping = session!.stop(false)
  await vi.waitFor(() => expect(ipc).toHaveBeenCalledTimes(2))
  await session!.stop(true)
  ack()
  await stopping
  expect(ipc).toHaveBeenCalledTimes(3)
  expect(ipc).toHaveBeenLastCalledWith('live_dictation_stop', { sessionId: 'id', cancel: true })
})

it('reports a failed write and drops queued audio on cancellation', async () => {
  const ipc = vi
    .mocked(invoke)
    .mockReset()
    .mockResolvedValueOnce('id')
    .mockRejectedValueOnce('offline')
  const fail = vi.fn()
  const session = await transcribeDictation.startLive(48000, vi.fn(), fail)
  session!.push(new Float32Array(9600))
  await vi.waitFor(() => expect(fail).toHaveBeenCalledOnce())
  await session!.stop(true)
  expect(ipc).toHaveBeenCalledTimes(3)
  expect(ipc).toHaveBeenLastCalledWith('live_dictation_stop', { sessionId: 'id', cancel: true })
})
