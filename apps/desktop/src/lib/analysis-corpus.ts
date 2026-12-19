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
async function plainTexts(id: string, texts: string[]): Promise<string[]> {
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
