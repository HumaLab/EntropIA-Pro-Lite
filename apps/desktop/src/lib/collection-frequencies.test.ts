import { expect, it } from 'vitest'
import { collectionFrequencies } from './collection-frequencies'
import type { CorpusText } from './text-analysis'

it('shares cloud and bar counts across reopens until words, text or source change', async () => {
  const texts: CorpusText[] = [{ kind: 'extraction', text: 'María: archivo archivo' }]
  const words = ['maría']
  const first = await collectionFrequencies(texts, words)
  expect(first).toEqual([{ word: 'archivo', count: 2 }])
  expect(await collectionFrequencies(structuredClone(texts), [...words])).toBe(first)
  words.pop()
  expect(await collectionFrequencies(texts, words)).toEqual([
    { word: 'archivo', count: 2 },
    { word: 'maría', count: 1 },
  ])
  texts[0]!.kind = 'transcription'
  expect(await collectionFrequencies(texts, words)).toEqual(first)
  texts[0]!.text = 'biblioteca'
  expect(await collectionFrequencies(texts, words)).toEqual([{ word: 'biblioteca', count: 1 }])
})
