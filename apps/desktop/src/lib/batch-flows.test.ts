import { describe, expect, it } from 'vitest'
import { parseFlows, upsertFlow, type BatchFlow } from './batch-flows'

const steps = {
  preprocess: false,
  ocr: true,
  ocrIncludeNative: false,
  ocrLocalHigh: false,
  embeddings: false,
  ner: true,
  triples: false,
  ocrCorrection: false,
  summary: false,
  schemaId: 's1',
}

describe('batch flows', () => {
  it('reads valid flows and drops malformed ones', () => {
    const raw = JSON.stringify([
      { name: 'Partes de puerto', steps },
      { name: '', steps },
      { name: 'Sin pasos' },
      'basura',
    ])
    expect(parseFlows(raw)).toEqual([{ name: 'Partes de puerto', steps }])
    expect(parseFlows('{no es json')).toEqual([])
    expect(parseFlows(null)).toEqual([])
  })

  it('stores and restores the correction and summary toggles', () => {
    const saved = {
      ...steps,
      ocrIncludeNative: true,
      ocrLocalHigh: true,
      ocrCorrection: true,
      summary: true,
    }
    const stored = JSON.stringify(upsertFlow([], { name: 'Corregir y resumir', steps: saved }))

    expect(parseFlows(stored)[0]!.steps).toEqual(saved)
  })

  it('stores and restores the preprocess toggle, defaulting old flows to off', () => {
    // Flows stored by an older build carry no preprocess field.
    const legacy = JSON.stringify([
      {
        name: 'Viejo',
        steps: { ocr: true, embeddings: true, ner: true, triples: true, schemaId: 's1' },
      },
    ])

    expect(parseFlows(legacy)[0]!.steps).toEqual({
      ...steps,
      ocr: true,
      embeddings: true,
      triples: true,
    })

    const saved = { ...steps, preprocess: true }
    const stored = JSON.stringify(upsertFlow([], { name: 'Preprocesar', steps: saved }))

    expect(parseFlows(stored)[0]!.steps).toEqual(saved)
  })

  it('loads a flow saved before the two toggles existed with both off', () => {
    // Flows stored by an older build carry no fields for the new operations.
    const legacy = JSON.stringify([
      {
        name: 'Viejo',
        steps: { ocr: true, embeddings: true, ner: true, triples: true, schemaId: 's1' },
      },
    ])

    expect(parseFlows(legacy)[0]!.steps).toEqual({
      preprocess: false,
      ocr: true,
      ocrIncludeNative: false,
      ocrLocalHigh: false,
      embeddings: true,
      ner: true,
      triples: true,
      ocrCorrection: false,
      summary: false,
      schemaId: 's1',
    })
  })

  it('stores and restores which OCR reads the pages', () => {
    for (const ocrChoice of ['ocrl', 'ocrh'] as const) {
      const saved = { ...steps, ocrChoice, ocrLocalHigh: ocrChoice === 'ocrh' }
      const stored = JSON.stringify(upsertFlow([], { name: 'Leer', steps: saved }))

      expect(parseFlows(stored)[0]!.steps).toStrictEqual(saved)
    }
  })

  it.each([undefined, null, '', 'tiny', 'OCRL', true])(
    'reads an OCR choice of %j as absent and keeps the rest of the flow',
    (ocrChoice) => {
      const raw = JSON.stringify([{ name: 'Leer', steps: { ...steps, ocrChoice } }])

      expect(parseFlows(raw)).toStrictEqual([{ name: 'Leer', steps }])
    }
  )

  it('replaces a flow with the same name and keeps the list sorted', () => {
    const flows: BatchFlow[] = [
      { name: 'Prensa', steps },
      { name: 'Partes de puerto', steps },
    ]
    const updated = upsertFlow(flows, { name: 'partes de puerto', steps: { ...steps, ocr: false } })
    expect(updated.map((flow) => flow.name)).toEqual(['partes de puerto', 'Prensa'])
    expect(updated[0]!.steps.ocr).toBe(false)
  })
})
