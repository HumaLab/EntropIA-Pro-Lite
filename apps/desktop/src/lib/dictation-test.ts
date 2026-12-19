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
  vi.stubGlobal('MediaRecorder', class {
    state = 'inactive'
    ondataavailable?: (event: { data: Blob }) => void
    onstop?: (event: Event) => void
    start() { this.state = 'recording' }
    requestData() { this.ondataavailable?.({ data: new Blob(['audio']) }) }
    stop() {
      this.state = 'inactive'
      this.onstop?.(new Event('stop'))
    }
  })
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
