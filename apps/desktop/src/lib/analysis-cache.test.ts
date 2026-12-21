import { expect, it } from 'vitest'
import { analysisSlot } from './analysis-cache'
import { collectionCloud } from './cloud-layout'

it('shares a 64 MiB budget across analysis parts and skips oversized results', () => {
  const mib = 1024 * 1024
  const a = analysisSlot<string>()
  const b = analysisSlot<string>()
  a.set('one', 'old', 40 * mib)
  a.set('one', 'replacement', 32 * mib)
  b.set('two', 'second', 32 * mib)
  expect(a.get('one')).toBe('replacement')
  b.set('one', 'extra', 1)
  expect(b.get('two')).toBeUndefined()
  expect(a.get('one')).toBe('replacement')
  a.set('huge', 'skip', 64 * mib + 1)
  expect(a.get('huge')).toBeUndefined()
  expect(b.get('one')).toBe('extra')
})

it('does not evict validated passages to retain a derived index', () => {
  const passages = analysisSlot<string>()
  const index = analysisSlot<string>()
  passages.set('large', 'validated', 64 * 1024 * 1024 - 10)
  index.setIfFits('large', 'small', 10)
  expect(index.get('large')).toBe('small')
  index.setIfFits('large', 'larger', 11)
  expect(passages.get('large')).toBe('validated')
  expect(index.get('large')).toBe('small')
})

it('reuses cloud positions until the visible words, counts or dimensions change', () => {
  const words = [{ word: 'archivo', count: 5 }]
  const first = collectionCloud('a', words, 480, 320)
  collectionCloud('b', words, 480, 320)
  expect(collectionCloud('a', structuredClone(words), 480, 320)).toBe(first)
  words[0]!.count++
  expect(collectionCloud('a', words, 480, 320)[0]?.count).toBe(6)
  expect(collectionCloud('a', words, 600, 320)[0]?.x).toBe(300)
  expect(collectionCloud('a', [], 600, 320)).toEqual([])
})
