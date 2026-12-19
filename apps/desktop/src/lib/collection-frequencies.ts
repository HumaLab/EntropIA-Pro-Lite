import { analysisSlot, textBytes } from './analysis-cache'
import { DEFAULT_STOPWORDS } from './stopwords'
import { buildFrequenciesAsync, type CorpusText, type WordFrequency } from './text-analysis'

// Compare the prepared corpus so that OCR
// corrections and transcription edits invalidate it even with unchanged IDs.
const counts = analysisSlot<{ texts: CorpusText[]; words: string[]; result: WordFrequency[] }>()

export async function collectionFrequencies(
  collectionId: string,
  texts: CorpusText[],
  customStopwords: string[]
) {
  const previous = counts.get(collectionId)
  if (
    previous &&
    previous.words.length === customStopwords.length &&
    previous.words.every((word, i) => word === customStopwords[i]) &&
    previous.texts.length === texts.length &&
    previous.texts.every(({ kind, text }, i) => kind === texts[i]!.kind && text === texts[i]!.text)
  ) {
    return previous.result
  }

  const snapshot = texts.map(({ kind, text }) => ({ kind, text }))
  const words = [...customStopwords]
  const stopwords = words.length ? new Set([...DEFAULT_STOPWORDS, ...words]) : undefined
  const result = await buildFrequenciesAsync(snapshot, stopwords ? { stopwords } : undefined)
  const bytes =
    snapshot.reduce((sum, row) => sum + 80 + 2 * row.text.length, textBytes(words)) +
    result.reduce((sum, row) => sum + 96 + 2 * row.word.length, 0)
  counts.set(collectionId, { texts: snapshot, words, result }, bytes)
  return result
}
