/**
 * Portuguese and French are partial dictionaries: a key they lack is shown in
 * English. These tests keep what they do hold honest — no key the app does not
 * know, no placeholder lost or invented — and print how much is left, so the
 * next translation pass knows where it stands.
 */
import { readFileSync } from 'node:fs'
import { resolve } from 'node:path'
import { describe, expect, it } from 'vitest'
import { fr } from './i18n-fr'
import { pt } from './i18n-pt'

const source = readFileSync(resolve(import.meta.dirname, 'i18n.ts'), 'utf-8')
const enBlock = source.slice(source.indexOf('const en: Record<'))
const enKeys = new Set(Array.from(enBlock.matchAll(/^ {2}'([^']+)':/gm), (match) => match[1]))

function placeholders(text: string): string[] {
  return Array.from(text.matchAll(/\{(\w+)\}/g), (match) => match[1] ?? '').sort()
}

function englishValue(key: string): string {
  const start = enBlock.indexOf(`  '${key}':`)
  const rest = enBlock.slice(start + key.length + 5)
  const end = rest.search(/\n {2}'[^']+':|\n}/)
  return rest.slice(0, end)
}

describe.each([
  ['pt', pt],
  ['fr', fr],
] as const)('%s dictionary', (name, dictionary) => {
  const entries = Object.entries(dictionary) as Array<[string, string]>

  it('reads the english dictionary it is checked against', () => {
    expect(enKeys.size).toBeGreaterThan(3000)
  })

  it('holds only keys the app knows', () => {
    expect(entries.map(([key]) => key).filter((key) => !enKeys.has(key))).toEqual([])
  })

  it('keeps the placeholders of the english text', () => {
    const offenders = entries.filter(
      ([key, text]) => placeholders(text).join(',') !== placeholders(englishValue(key)).join(',')
    )
    expect(offenders.map(([key]) => key)).toEqual([])
  })

  it('has no blank translation', () => {
    expect(entries.filter(([, text]) => text.trim() === '').map(([key]) => key)).toEqual([])
  })

  it('reports its coverage', () => {
    const missing = enKeys.size - entries.length
    console.info(
      `[i18n] ${name}: ${entries.length}/${enKeys.size} translated, ${missing} in English`
    )
    expect(entries.length).toBeGreaterThan(0)
  })
})
