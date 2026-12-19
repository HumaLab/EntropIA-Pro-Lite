import { DEFAULT_STOPWORDS } from './stopwords'
import { buildFrequenciesAsync, type CorpusText, type WordFrequency } from './text-analysis'

// Keep only the last completed count. Compare the prepared corpus so that OCR
// corrections and transcription edits invalidate it even with unchanged IDs.
let last: { texts: CorpusText[]; words: string[]; result: WordFrequency[] } | undefined

export async function collectionFrequencies(texts: CorpusText[], customStopwords: string[]) {
  const previous = last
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
  last = { texts: snapshot, words, result }
  return result
}
