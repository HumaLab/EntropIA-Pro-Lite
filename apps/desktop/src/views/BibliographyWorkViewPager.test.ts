import { fireEvent, render, screen, waitFor } from '@testing-library/svelte'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { invoke } from '@tauri-apps/api/core'
import { locale } from '$lib/i18n'
import BibliographyWorkView from './BibliographyWorkView.svelte'

// The corpus viewer (pdf.js) needs a real engine — and happy-dom has no 2d
// canvas, so the real viewer never reports pages here. What matters is what
// the pager is given and where its jumps land, so the same stand-in the other
// viewer dialogs take its place.
vi.mock('@entropia/ui', async () => {
  const actual = await vi.importActual<typeof import('@entropia/ui')>('@entropia/ui')
  const MockDocumentViewer = (await import('./__mocks__/MockDocumentViewer.svelte')).default
  return { ...actual, DocumentViewer: MockDocumentViewer }
})

const mockInvoke = vi.mocked(invoke)

const props = {
  itemId: 'item-1',
  itemKey: 'AAAA1111',
  libraryRowId: 'lib-row-1',
  title: 'El oficio de historiador',
}

function attachment() {
  return {
    attachmentId: 'att-1',
    attachmentKey: 'ATT1',
    contentType: 'application/pdf',
    linkMode: 'imported_file',
    filename: 'oficio.pdf',
    url: null,
  }
}

function backend() {
  mockInvoke.mockImplementation(async (command: string) => {
    switch (command) {
      case 'bibliography_work_detail':
        return {
          itemId: 'item-1',
          itemKey: 'AAAA1111',
          title: 'El oficio de historiador',
          authors: 'Bloch',
          year: 1949,
          libraryName: 'Mi biblioteca',
          libraryType: 'user',
          libraryNativeId: '0',
          cslJson: '{}',
          item: {
            itemKey: 'AAAA1111',
            itemType: 'book',
            title: 'El oficio de historiador',
            creators: [{ creatorType: 'author', firstName: 'Marc', lastName: 'Bloch' }],
            publicationTitle: 'Annales',
            publisher: 'Alcan',
            date: '1949',
            doi: null,
            isbn: null,
            abstract: null,
            language: 'fr',
            url: null,
            itemVersion: 3,
            collections: [],
            tags: [],
            automaticTags: [],
            attachments: [attachment()],
          },
        }
      case 'bibliography_open_work_attachment':
        return {
          itemId: 'item-1',
          itemKey: 'AAAA1111',
          title: 'El oficio de historiador',
          attachmentKey: 'ATT1',
          originalKind: 'pdf',
          originalPath: 'C:/zotero/storage/ATT1/oficio.pdf',
          openError: null,
          pages: [{ pageNumber: 1, method: 'native', quality: 'rich', text: 'Primera página.' }],
          snapshotText: '',
          extracted: true,
        }
      case 'bibliography_reprocess_preview':
        return {
          attachments: [],
          totals: {
            attachments: 0,
            pages: 0,
            ocrPages: 0,
            reusedOcrPages: 0,
            fixedWithoutOcr: 0,
            estimatedUsd: 0,
          },
          cancelled: false,
        }
      case 'bibliography_reprocess_preview_cancel':
        return undefined
      case 'bibliography_reprocess_confirm':
        return { batchId: 'batch-1', results: [] }
      case 'bibliography_annotations_list':
        return { status: 'ready', annotations: [] }
      case 'bibliography_annotations_sync':
        return { status: 'synced', report: null }
      default:
        throw new Error(`unexpected command ${command}`)
    }
  })
}

beforeEach(() => {
  mockInvoke.mockReset()
  locale.set('es')
})

describe('BibliographyWorkView pager', () => {
  it('jumps straight to the typed page on Enter without stepping through the middle', async () => {
    backend()
    render(BibliographyWorkView, { props })

    await screen.findByTestId('work-original-viewer')
    await screen.findByTestId('mock-document-viewer')
    // The viewer reports three pages; the pager appears on the third one.
    await fireEvent.click(screen.getByRole('button', { name: 'Go to page 3' }))

    const input = await screen.findByRole('textbox', { name: 'Ir a la página' })
    expect(input).toHaveValue('3')
    expect(screen.getByText('/ 3')).toBeInTheDocument()
    expect(screen.getByRole('button', { name: 'Página siguiente' })).toBeDisabled()

    // Straight from 3 to 1, never stopping on 2.
    await fireEvent.input(input, { target: { value: '1' } })
    await fireEvent.keyDown(input, { key: 'Enter' })

    await waitFor(() => expect(input).toHaveValue('1'))
    expect(screen.getByTestId('viewer-current-page')).toHaveTextContent('1')
    expect(screen.getByRole('button', { name: 'Página anterior' })).toBeDisabled()
    expect(screen.getByRole('button', { name: 'Página siguiente' })).toBeEnabled()
  })

  it('puts the current page back on an invalid jump', async () => {
    backend()
    render(BibliographyWorkView, { props })

    await screen.findByTestId('work-original-viewer')
    await screen.findByTestId('mock-document-viewer')
    await fireEvent.click(screen.getByRole('button', { name: 'Go to page 2' }))

    const input = await screen.findByRole('textbox', { name: 'Ir a la página' })
    await fireEvent.input(input, { target: { value: '9' } })
    await fireEvent.keyDown(input, { key: 'Enter' })

    expect(input).toHaveValue('2')
    expect(screen.getByTestId('viewer-current-page')).toHaveTextContent('2')
  })
})
