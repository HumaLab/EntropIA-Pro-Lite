import { expect, it } from 'vitest'
import { collectionFrequencies } from './collection-frequencies'
import type { CorpusText } from './text-analysis'

it('shares cloud and bar counts across reopens until words, text or source change', async () => {
  const texts: CorpusText[] = [{ kind: 'extraction', text: 'María: archivo archivo' }]
  const words = ['maría']
  const first = await collectionFrequencies('one', texts, words)
  expect(first).toEqual([{ word: 'archivo', count: 2 }])
  expect(await collectionFrequencies('one', structuredClone(texts), [...words])).toBe(first)
  words.pop()
  expect(await collectionFrequencies('one', texts, words)).toEqual([
    { word: 'archivo', count: 2 },
    { word: 'maría', count: 1 },
  ])
  texts[0]!.kind = 'transcription'
  expect(await collectionFrequencies('one', texts, words)).toEqual(first)
  texts[0]!.text = 'biblioteca'
  expect(await collectionFrequencies('one', texts, words)).toEqual([
    { word: 'biblioteca', count: 1 },
  ])
})

it('retains three recent counts, promotes hits and evicts the least recent collection', async () => {
  const get = (id: string) => collectionFrequencies(id, [{ kind: 'extraction', text: id }], [])
  const first = await get('alpha')
  const second = await get('bravo')
  await get('charlie')
  expect(await get('alpha')).toBe(first)
  await get('delta')
  expect(await get('alpha')).toBe(first)
  expect(await get('bravo')).not.toBe(second)
})
