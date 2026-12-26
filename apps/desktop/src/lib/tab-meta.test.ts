import { describe, it, expect, beforeEach } from 'vitest'
import { tabTitle, tabIcon } from './tab-meta'
import { locale, t } from './i18n'

describe('tab-meta', () => {
  beforeEach(() => locale.set('es'))

  it('titles every non-writing, non-investigation view from its section name or subject', () => {
    expect(tabTitle({ name: 'home' })).toBe('Inicio')
    expect(tabTitle({ name: 'collections' })).toBe('Colecciones')
    expect(tabTitle({ name: 'collection', id: 'c1', collectionName: 'Archivo' })).toBe('Archivo')
    expect(
      tabTitle({
        name: 'item',
        collectionId: 'c1',
        collectionName: 'Archivo',
        itemId: 'i1',
        itemTitle: 'Acta',
      })
    ).toBe('Acta')
    expect(tabTitle({ name: 'db-browser' })).toBe('Base de datos')
    expect(tabTitle({ name: 'rag-chat' })).toBe('Chat')
    expect(tabTitle({ name: 'research' })).toBe('Investigación')
    expect(tabTitle({ name: 'investigation', jobId: 'j1', title: 'Pregunta' })).toBe('Pregunta')
    expect(tabTitle({ name: 'settings' })).toBe('Configuración')
  })

  // D9 (S13): no help root view — the bubble replaced it, so tab-meta has
  // no help arm (the exhaustive switch proves it at type level).
  it('titles and icons the experimental navegador section', () => {
    expect(tabTitle({ name: 'navegador' })).toBe('Navegador')
    expect(tabIcon({ name: 'navegador' })).toBe('browser')
  })

  it('titles and icons Laboratorio alike on both of its tabs', () => {
    for (const view of [{ name: 'laboratory' }, { name: 'laboratory', tab: 'aliases' }] as const) {
      expect(tabTitle(view)).toBe(t('nav.laboratory'))
      expect(tabIcon(view)).toBe('laboratory')
    }
  })

  it('titles writing by its open document, falling back to the section name with none open', () => {
    expect(tabTitle({ name: 'writing', documentId: 'w1', documentTitle: 'Manuscrito' })).toBe(
      'Manuscrito'
    )
    expect(tabTitle({ name: 'writing' })).toBe(t('writing.title'))
  })

  it('titles the Biblioteca section and its works, both under the books glyph', () => {
    expect(tabTitle({ name: 'biblioteca' })).toBe('Biblioteca')
    expect(
      tabTitle({
        name: 'bibliography-work',
        libraryRowId: 'lib-row-1',
        itemId: 'i1',
        itemKey: 'K1',
        title: 'El oficio de historiador',
      })
    ).toBe('El oficio de historiador')
    expect(tabIcon({ name: 'biblioteca' })).toBe('books')
    expect(
      tabIcon({
        name: 'bibliography-work',
        libraryRowId: 'lib-row-1',
        itemId: 'i1',
        itemKey: 'K1',
        title: 'Obra',
      })
    ).toBe('books')
  })

  it('icons every view name, sharing collections/collection and research/investigation', () => {
    expect(tabIcon({ name: 'home' })).toBe('home')
    expect(tabIcon({ name: 'collections' })).toBe('folder')
    expect(tabIcon({ name: 'collection', id: 'c1', collectionName: 'A' })).toBe('folder')
    expect(tabIcon({ name: 'research' })).toBe('research')
    expect(tabIcon({ name: 'investigation', jobId: 'j1', title: 'Q' })).toBe('research')
    expect(tabIcon({ name: 'writing' })).toBe('edit')
  })
})
