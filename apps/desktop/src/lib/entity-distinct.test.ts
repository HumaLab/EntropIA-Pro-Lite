import { beforeEach, describe, expect, it, vi } from 'vitest'

const { distinctMock } = vi.hoisted(() => ({ distinctMock: vi.fn() }))

vi.mock('./db', () => ({
  getStore: () => ({ entities: { listDistinctValues: distinctMock } }),
}))

import { shareDistinctReads, shareRead } from './entity-distinct'

beforeEach(() => {
  distinctMock.mockReset()
  distinctMock.mockImplementation(async ({ types }: { types: string[] }) =>
    types.map((value) => ({ value, mentions: 1 }))
  )
})

describe('shareDistinctReads', () => {
  it('reads each set of types once, whatever their order', async () => {
    const read = shareDistinctReads()
    const [first, second] = await Promise.all([
      read(['organization', 'institution']),
      read(['institution', 'organization']),
    ])
    expect(second).toBe(first)
    expect(await read(['organization'])).toEqual([{ value: 'organization', mentions: 1 }])
    expect(distinctMock).toHaveBeenCalledTimes(2)
  })

  it('shares nothing between two loads', async () => {
    await shareDistinctReads()(['person'])
    await shareDistinctReads()(['person'])
    expect(distinctMock).toHaveBeenCalledTimes(2)
  })
})

describe('shareRead', () => {
  it('fails for everyone waiting, and reads again for whoever asks later', async () => {
    const source = vi.fn().mockRejectedValueOnce(new Error('db locked')).mockResolvedValue('read')
    const read = shareRead<string>(source)
    const waiting = await Promise.allSettled([read(), read()])
    expect(waiting.map(({ status }) => status)).toEqual(['rejected', 'rejected'])
    expect(source).toHaveBeenCalledOnce()
    expect(await read()).toBe('read')
    expect(await read()).toBe('read')
    expect(source).toHaveBeenCalledTimes(2)
  })
})
