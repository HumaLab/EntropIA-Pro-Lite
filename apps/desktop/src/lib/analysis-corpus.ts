import { analysisSlot, textBytes } from './analysis-cache'
import { invoke } from '@tauri-apps/api/core'
import type { CorpusText } from '$lib/text-analysis'

type TextRow = { assetId: string; textContent: string; createdAt: number }

const conversions = analysisSlot<{ source: string[]; plain: string[] }>()

// Defensive dedupe: upsert guarantees one row per asset, but if older rows
// survive a migration we keep only the newest text per asset.
function dedupeByAsset(rows: TextRow[]): string[] {
  const latest = new Map<string, TextRow>()
  for (const row of rows) {
    const existing = latest.get(row.assetId)
    if (!existing || row.createdAt > existing.createdAt) latest.set(row.assetId, row)
  }
  return [...latest.values()].map((row) => row.textContent)
}

/**
 * OCR text as plain words: GLM's layout markup (`<div align="center">`,
 * `![](page=0,bbox=[…])`) would otherwise count as words and phrases. The
 * conversion is the backend's, the same the search index uses. When it fails
 * the texts are analysed as stored rather than not at all.
 */
async function convertMarkup(id: string, texts: string[]): Promise<string[]> {
  if (texts.length === 0) return texts
  const previous = conversions.get(id)
  if (
    previous &&
    previous.source.length === texts.length &&
    previous.source.every((s, i) => s === texts[i])
  ) {
    return previous.plain
  }
  try {
    const plain = await invoke<string[]>('ocr_plain_texts', { texts })
    conversions.set(id, { source: texts, plain }, textBytes(texts) + textBytes(plain))
    return plain
  } catch (error) {
    console.error('[analysis-corpus] plain text conversion failed:', error)
    return texts
  }
}

// Conservative identity check for ocr/markup.rs::ocr_plain_text. Leave any
// possible HTML, Markdown or whitespace normalization to the backend. Rust's
// trim uses Unicode White_Space (including U+0085), not JavaScript's \s.
const possibleMarkup = /[<|#>`]|!\[|---|\*\*|__/
const needsWhitespaceCleanup = /\r|^\p{White_Space}|\p{White_Space}$|\n{3}|(?!\n)\p{White_Space}\n/u

async function plainTexts(id: string, texts: string[]): Promise<string[]> {
  // nlp/commands.rs::MAX_PLAIN_TEXTS applies to the complete collection.
  // Above it the original command rejects the batch and analysis uses raw text.
  if (texts.length > 20_000) return texts
  const indices: number[] = []
  texts.forEach((text, i) => {
    if (possibleMarkup.test(text) || needsWhitespaceCleanup.test(text)) indices.push(i)
  })
  if (!indices.length) return texts
  const converted = await convertMarkup(
    id,
    indices.map((i) => texts[i]!)
  )
  // dedupeByAsset created this array for this call; the rows stay untouched.
  indices.forEach((index, i) => {
    texts[index] = converted[i]!
  })
  return texts
}

/** A collection's texts, ready for frequency, phrase and collocate analysis. */
export async function buildAnalysisCorpus(
  collectionId: string,
  extractionRows: TextRow[],
  transcriptionRows: TextRow[]
): Promise<CorpusText[]> {
  const extractions = await plainTexts(collectionId, dedupeByAsset(extractionRows))
  return [
    ...extractions.map((text) => ({ text, kind: 'extraction' as const })),
    // Transcriptions carry no OCR markup.
    ...dedupeByAsset(transcriptionRows).map((text) => ({ text, kind: 'transcription' as const })),
  ]
}
