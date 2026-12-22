import { beforeEach, expect, it, vi } from 'vitest'

const invoke = vi.hoisted(() => vi.fn())
vi.mock('@tauri-apps/api/core', () => ({ invoke }))

import { buildAnalysisCorpus } from './analysis-corpus'

beforeEach(() => {
  invoke.mockReset()
})

const row = (assetId: string, textContent: string, createdAt = 1) => ({
  assetId,
  textContent,
  createdAt,
})

it('analyses OCR text without its layout markup', async () => {
  invoke.mockResolvedValueOnce(['Huelga general'])

  const corpus = await buildAnalysisCorpus(
    'test',
    [row('a', '<div align="center">Huelga general</div>\n![](page=0,bbox=[1, 2, 3, 4])')],
    [row('t', 'Entrevistador: ¿y la huelga?')]
  )

  expect(invoke).toHaveBeenCalledWith('ocr_plain_texts', {
    texts: ['<div align="center">Huelga general</div>\n![](page=0,bbox=[1, 2, 3, 4])'],
  })
  expect(corpus).toEqual([
    { text: 'Huelga general', kind: 'extraction' },
    { text: 'Entrevistador: ¿y la huelga?', kind: 'transcription' },
  ])
})

it('does not send already plain pages to the OCR converter, even on a cold start', async () => {
  const texts = ['Una página\ncon dos líneas.', 'Año 1950-1951\n\nMar del Plata', '']
  const corpus = await buildAnalysisCorpus(
    'plain',
    texts.map((s, i) => row(String(i), s)),
    []
  )
  expect(invoke).not.toHaveBeenCalled()
  expect(corpus).toEqual(texts.map((text) => ({ text, kind: 'extraction' })))
})

it('converts only possible markup and noncanonical whitespace in their original order', async () => {
  const raw = [
    '<p>A</p>',
    '![](img)',
    '---',
    '# T',
    '> Q',
    '**B**',
    '__U__',
    '`C`',
    '|a|b|',
    'X\r\nY',
    'A\u0085\nB',
    'A\n\n\nB',
    ' A',
    'B\u00a0',
  ]
  const converted = raw.map((_, i) => `result ${i}`)
  invoke.mockResolvedValueOnce(converted)
  const pages = raw.flatMap((s, i) => [row(`p${i}`, 'simple'), row(`m${i}`, s)])
  const corpus = await buildAnalysisCorpus('mixed', pages, [])
  expect(invoke).toHaveBeenCalledExactlyOnceWith('ocr_plain_texts', { texts: raw })
  expect(corpus.map(({ text }) => text)).toEqual(converted.flatMap((s) => ['simple', s]))
})

it('preserves the raw fallback when the full collection exceeds the conversion limit', async () => {
  invoke.mockImplementation(async (_command, { texts }) => {
    if (texts.length > 20_000) throw new Error('too many texts')
    return ['José']
  })
  const pages = Array.from({ length: 20_000 }, (_, i) => row(String(i), 'plain'))
  pages.push(row('markup', '<p>José</p>'))
  const corpus = await buildAnalysisCorpus('oversized', pages, [])
  expect(corpus).toHaveLength(20_001)
  expect(corpus.at(-1)?.text).toBe('<p>José</p>')
})

it('keeps only the newest text of each asset', async () => {
  invoke.mockImplementationOnce(async (_command: string, args: { texts: string[] }) => args.texts)

  const corpus = await buildAnalysisCorpus('test', [row('a', 'vieja', 1), row('a', 'nueva', 2)], [])

  expect(corpus).toEqual([{ text: 'nueva', kind: 'extraction' }])
})

it('analyses the stored text when the conversion fails', async () => {
  invoke.mockRejectedValueOnce('task failed')
  vi.spyOn(console, 'error').mockImplementation(() => {})

  const corpus = await buildAnalysisCorpus('test', [row('a', '<div>Paro</div>')], [])

  expect(corpus).toEqual([{ text: '<div>Paro</div>', kind: 'extraction' }])
})

it('asks the backend nothing without OCR text', async () => {
  await buildAnalysisCorpus('test', [], [row('t', 'Hola')])
  expect(invoke).not.toHaveBeenCalled()
})

it('skips unchanged OCR across collections and converts edited text again', async () => {
  invoke.mockImplementation(async (_command, { texts }) => texts)
  for (const id of ['one', 'two', 'three', 'one']) {
    await buildAnalysisCorpus(id, [row('a', `<p>${id}</p>`)], [])
  }
  expect(invoke).toHaveBeenCalledTimes(3)
  invoke.mockResolvedValueOnce(['edited'])
  const edited = await buildAnalysisCorpus('one', [row('a', '<p>edited</p>')], [row('b', 'new')])
  expect(invoke).toHaveBeenCalledTimes(4)
  expect(edited.map((item) => item.text)).toEqual(['edited', 'new'])
})

it('does not cache a failed conversion', async () => {
  invoke.mockRejectedValueOnce('offline').mockResolvedValueOnce(['clean'])
  const rows = [row('a', '<div>clean</div>')]
  expect((await buildAnalysisCorpus('retry', rows, []))[0]?.text).toBe('<div>clean</div>')
  expect((await buildAnalysisCorpus('retry', rows, []))[0]?.text).toBe('clean')
})
