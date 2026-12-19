import { fireEvent, screen, waitFor } from '@testing-library/svelte'
import { expect, onTestFinished, vi } from 'vitest'
import { transcribeDictation } from './transcription'

vi.mock('./transcription', () => ({ transcribeDictation: vi.fn() }))

export async function dictate(result: string | Promise<string>) {
  const transcribe = vi.mocked(transcribeDictation).mockImplementation(async () => result)
  vi.stubGlobal('navigator', {
    userAgent: navigator.userAgent,
    platform: navigator.platform,
    mediaDevices: { getUserMedia: async () => ({ getTracks: () => [] }) },
  })
  vi.stubGlobal(
    'MediaRecorder',
    class {
      state = 'inactive'
      ondataavailable?: (event: { data: Blob }) => void
      onstop?: (event: Event) => void
      start() {
        this.state = 'recording'
      }
      requestData() {
        this.ondataavailable?.({ data: new Blob(['audio']) })
      }
      stop() {
        this.state = 'inactive'
        this.onstop?.(new Event('stop'))
      }
    }
  )
  onTestFinished(() => {
    transcribe.mockReset()
    vi.unstubAllGlobals()
  })
  const mic = screen.queryByRole('button', { name: 'Iniciar dictado' })
  if (!mic) throw new Error('Missing Iniciar dictado button')
  expect(mic).toHaveAttribute('type', 'button')
  expect(mic.getAttribute('data-tooltip')).toContain('AssemblyAI')
  await fireEvent.click(mic)
  await fireEvent.click(await screen.findByRole('button', { name: 'Detener dictado' }))
  await waitFor(() => expect(transcribe).toHaveBeenCalledOnce())
}

export async function startLivePreview(final: string) {
  let preview!: (text: string) => void
  const startLive = vi.fn(async (_rate: number, partial: (text: string) => void) => {
    preview = partial
    return { push: vi.fn(), stop: async () => final }
  })
  Object.assign(transcribeDictation, { startLive })
  vi.stubGlobal('navigator', {
    userAgent: navigator.userAgent,
    platform: navigator.platform,
    mediaDevices: { getUserMedia: async () => ({ getTracks: () => [] }) },
  })
  const processor = {
    connect: vi.fn(),
    disconnect: vi.fn(),
    onaudioprocess: null as
      ((event: { inputBuffer: { getChannelData(): Float32Array } }) => void) | null,
  }
  vi.stubGlobal(
    'AudioContext',
    class {
      sampleRate = 16000
      createMediaStreamSource() {
        return { connect: vi.fn(), disconnect: vi.fn() }
      }
      createScriptProcessor() {
        return processor
      }
      createGain() {
        return { gain: {}, connect: vi.fn() }
      }
      close = vi.fn()
    }
  )
  onTestFinished(() => {
    Reflect.deleteProperty(transcribeDictation, 'startLive')
    vi.unstubAllGlobals()
  })
  await fireEvent.click(await screen.findByRole('button', { name: 'Iniciar dictado' }))
  await waitFor(() => expect(startLive).toHaveBeenCalledOnce())
  processor.onaudioprocess!({ inputBuffer: { getChannelData: () => Float32Array.of(0.5) } })
  return preview
}
