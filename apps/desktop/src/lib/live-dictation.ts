import { Channel, invoke } from '@tauri-apps/api/core'

import { DEFAULT_STT_MODE, SETTINGS_KEYS, settingsGetMany } from './settings'

const RATE = 16000
const FRAME = RATE / 10

export async function startLiveDictation(
  sampleRate: number,
  preview: (text: string) => void,
  onFailure: () => void
) {
  const { STT_MODE, STT_LIVE_DICTATION, STT_LIVE_DICTATION_LOCAL } = SETTINGS_KEYS
  // A stalled preference read must not block ordinary dictation on Stop.
  let timer: ReturnType<typeof setTimeout> | undefined
  const settings = await Promise.race([
    settingsGetMany([STT_MODE, STT_LIVE_DICTATION, STT_LIVE_DICTATION_LOCAL]).catch(() => null),
    new Promise<null>((resolve) => {
      timer = setTimeout(() => resolve(null), 2000)
    }),
  ]).finally(() => clearTimeout(timer))
  if (!settings) return null

  const mode =
    import.meta.env.VITE_LOCAL_ML === '1' ? (settings[STT_MODE] ?? DEFAULT_STT_MODE) : 'assemblyai'
  const enabled =
    mode === 'assemblyai'
      ? settings[STT_LIVE_DICTATION] === 'true'
      : mode === 'local' && settings[STT_LIVE_DICTATION_LOCAL] === 'true'
  if (!enabled) return null

  const onPartial = new Channel<string>()
  onPartial.onmessage = preview
  const sessionId = await invoke<string | null>('live_dictation_start', { onPartial })
  if (sessionId === null) return null

  let writes = Promise.resolve()
  let failed = false
  let stopped = false
  let frame: number[] = []
  let weight = 0
  let sum = 0

  function send() {
    const samples = frame
    frame = []
    writes = writes.then(async () => {
      if (failed || stopped) return
      try {
        await invoke('live_dictation_audio', { sessionId, samples })
      } catch {
        failed = true
        onFailure()
      }
    })
  }

  function emit() {
    const sample = Math.max(-1, Math.min(1, sum / weight))
    frame.push(Math.round(sample * (sample < 0 ? 32768 : 32767)))
    weight = sum = 0
    if (frame.length === FRAME) send()
  }

  return {
    push(input: Float32Array) {
      // Average each output interval. Integer weights preserve fractional input
      // samples across callback boundaries (e.g. 44.1 kHz -> 16 kHz).
      for (const sample of input) {
        let remaining = RATE
        while (remaining > 0) {
          const take = Math.min(sampleRate - weight, remaining)
          sum += sample * take
          weight += take
          remaining -= take
          if (weight === sampleRate) emit()
        }
      }
    },
    async stop(cancel: boolean) {
      if (!cancel) {
        if (weight) emit()
        if (frame.length) {
          while (frame.length < FRAME) frame.push(0)
          send()
        }
        await writes
      }
      // Destruction can overtake a normal stop while it waits for queued audio.
      if (stopped) return ''
      stopped = true
      const text = await invoke<string>('live_dictation_stop', {
        sessionId,
        cancel: cancel || failed,
      })
      if (failed && !cancel) throw new Error()
      return text
    },
  }
}
