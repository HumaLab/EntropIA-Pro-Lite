import { afterEach, expect, it, vi } from 'vitest'
import { DEFAULT_WRITING_EDITOR_LABELS } from '../../WritingEditor/WritingEditor.types'
import { createDictation } from '../dictation.svelte'

function setup() {
  const stop = vi.fn()
  const getUserMedia = vi.fn(async () => ({ getTracks: () => [{ stop }] }))
  vi.stubGlobal('navigator', { mediaDevices: { getUserMedia } })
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
  let resolve!: (text: string) => void
  const result = new Promise<string>((done) => {
    resolve = done
  })
  const ondictate = vi.fn(() => result)
  const ontext = vi.fn()
  const controller = createDictation({
    insertion: 'plain-text',
    ontext,
    ondictate,
    maxSeconds: 300,
    labels: DEFAULT_WRITING_EDITOR_LABELS,
    logPrefix: '[test]',
    onlog: undefined,
  })
  return { controller, getUserMedia, stop, ondictate, ontext, resolve }
}

afterEach(() => vi.unstubAllGlobals())

it('requests only one stream when clicked twice before permission resolves', async () => {
  const { controller, getUserMedia } = setup()
  await Promise.all([controller.toggle(), controller.toggle()])
  controller.destroy()
  expect(getUserMedia).toHaveBeenCalledTimes(1)
})

it('releases a late stream without recording after destroy', async () => {
  const { controller, stop, ondictate } = setup()
  const pending = controller.toggle()
  controller.destroy()
  await pending
  expect(stop).toHaveBeenCalledOnce()
  expect(controller.state).not.toBe('recording')
  expect(ondictate).not.toHaveBeenCalled()
})

it('discards a pending transcript after destroy', async () => {
  const { controller, ondictate, ontext, resolve } = setup()
  await controller.toggle()
  const processing = controller.toggle()
  await vi.waitFor(() => expect(ondictate).toHaveBeenCalledOnce())
  controller.destroy()
  resolve('late')
  await processing
  expect(ontext).not.toHaveBeenCalled()
  expect(controller.message).not.toBe(DEFAULT_WRITING_EDITOR_LABELS.dictationInserted)
})
