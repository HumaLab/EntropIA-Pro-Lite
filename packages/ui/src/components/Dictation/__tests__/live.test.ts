import { afterEach, expect, it, vi } from 'vitest'
import { DEFAULT_WRITING_EDITOR_LABELS as labels } from '../../WritingEditor/WritingEditor.types'
import { createDictation } from '../dictation.svelte'

afterEach(() => vi.unstubAllGlobals())

function setup() {
  const release = vi.fn()
  vi.stubGlobal('navigator', {
    mediaDevices: { getUserMedia: async () => ({ getTracks: () => [{ stop: release }] }) },
  })
  const processor = {
    connect: vi.fn(),
    disconnect: vi.fn(),
    onaudioprocess: null as
      null | ((event: { inputBuffer: { getChannelData(): Float32Array } }) => void),
  }
  vi.stubGlobal('MediaRecorder', undefined)
  vi.stubGlobal(
    'AudioContext',
    class {
      sampleRate = 48000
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
  const session = { push: vi.fn(), stop: vi.fn(async () => ' Final ') }
  let open!: (value: typeof session | null) => void
  const pending = new Promise<typeof session | null>((resolve) => {
    open = resolve
  })
  const startLive = vi.fn(
    (_rate: number, _partial: (text: string) => void, _fail: () => void) => pending
  )
  const batch = Object.assign(
    vi.fn(async (_audio: Blob) => 'Batch'),
    { startLive }
  )
  const ontext = vi.fn()
  const controller = createDictation({
    insertion: 'plain-text',
    ontext,
    ondictate: batch,
    maxSeconds: 300,
    labels,
    logPrefix: '[test]',
    onlog: undefined,
  })
  const record = () =>
    processor.onaudioprocess!({
      inputBuffer: { getChannelData: () => Float32Array.of(0.5) },
    })
  return { controller, session, open, record, startLive, ontext, release, batch }
}

it('buffers opening speech, previews only the latest partial and inserts once on stop', async () => {
  const { controller, session, open, record, startLive, ontext, release, batch } = setup()
  vi.stubGlobal(
    'MediaRecorder',
    class {
      start() {}
    }
  )
  const starting = controller.toggle()
  expect(startLive).not.toHaveBeenCalled()
  await starting
  record()
  open(session)
  await vi.waitFor(() => expect(session.push).toHaveBeenCalledWith(Float32Array.of(0.5)))
  const partial = startLive.mock.calls[0]![1]
  partial('One')
  partial('One two')
  expect(controller.message).toBe('One two')
  expect(ontext).not.toHaveBeenCalled()
  await Promise.all([controller.toggle(), controller.toggle()])
  partial('late')
  expect(controller.message).toBe(labels.dictationInserted)
  expect(session.stop).toHaveBeenCalledExactlyOnceWith(false)
  expect(ontext).toHaveBeenCalledExactlyOnceWith('Final')
  expect(batch).not.toHaveBeenCalled()
  expect(release).toHaveBeenCalledOnce()
})

it('keeps the full WAV if the gate returns null after stop', async () => {
  const { controller, open, record, ontext, batch } = setup()
  await controller.toggle()
  record()
  const stopping = controller.toggle()
  open(null)
  await stopping
  expect(batch).toHaveBeenCalledExactlyOnceWith(
    expect.objectContaining({ type: 'audio/wav', size: 46 })
  )
  expect(ontext).toHaveBeenCalledExactlyOnceWith('Batch')
})

it('cancels a late session without forwarding buffered audio after destroy', async () => {
  const { controller, session, open, record, release, batch } = setup()
  await controller.toggle()
  record()
  controller.destroy()
  open(session)
  await vi.waitFor(() => expect(session.stop).toHaveBeenCalledExactlyOnceWith(true))
  expect(session.push).not.toHaveBeenCalled()
  expect(release).toHaveBeenCalledOnce()
  expect(batch).not.toHaveBeenCalled()
})

it('cancels pending writes on destroy during stop and discards the result', async () => {
  const { controller, session, open, record, ontext } = setup()
  let resolve!: (text: string) => void
  session.stop.mockReturnValueOnce(
    new Promise((done) => {
      resolve = done
    })
  )
  await controller.toggle()
  open(session)
  record()
  const stopping = controller.toggle()
  await vi.waitFor(() => expect(session.stop).toHaveBeenCalledWith(false))
  controller.destroy()
  resolve('late')
  await stopping
  expect(session.stop).toHaveBeenLastCalledWith(true)
  expect(ontext).not.toHaveBeenCalled()
})

it('releases capture on live failure without retrying batch', async () => {
  const { controller, session, open, record, startLive, ontext, release, batch } = setup()
  await controller.toggle()
  open(session)
  record()
  await vi.waitFor(() => expect(session.push).toHaveBeenCalledOnce())
  startLive.mock.calls[0]![2]()
  await vi.waitFor(() => expect(controller.state).toBe('error'))
  expect(session.stop).toHaveBeenCalledExactlyOnceWith(true)
  expect(release).toHaveBeenCalledOnce()
  expect(batch).not.toHaveBeenCalled()
  expect(ontext).not.toHaveBeenCalled()
})
