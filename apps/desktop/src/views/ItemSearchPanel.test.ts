import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/svelte'
import type { ComponentProps } from 'svelte'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import ItemSearchPanel from './ItemSearchPanel.svelte'
import { locale, t } from '$lib/i18n'
import { generateImageThumbnail, generatePdfThumbnail } from '$lib/file-import'

vi.mock('$lib/file-import', async (importOriginal) => ({
  ...(await importOriginal<typeof import('$lib/file-import')>()),
  getAssetUrl: (path: string) => `asset://${path}`,
  generatePdfThumbnail: vi.fn(),
  generateImageThumbnail: vi.fn(),
}))

afterEach(cleanup)
beforeEach(() => {
  locale.set('es')
  vi.mocked(generatePdfThumbnail).mockReset()
  vi.mocked(generateImageThumbnail).mockReset()
})

const PROMPT = 'Ingresá un término para ver resultados.'

type Props = ComponentProps<typeof ItemSearchPanel>

function setup(overrides: Partial<Props> = {}) {
  const props: Props = {
    assetsCount: 1,
    selectedAsset: true,
    selectedAssetIndex: 0,
    ftsQuery: '',
    ftsResults: [],
    ftsSearching: false,
    ftsSearchError: null,
    ftsIndexedRows: 12,
    ftsDebug: null,
    ftsReadinessKey: null,
    similarAssets: [
      {
        assetId: 'asset-9',
        itemId: 'item-9',
        title: 'Acta',
        collectionId: 'col-1',
        assetPath: '/imports/acta.pdf',
        assetType: 'pdf',
        similarity: 0.8,
      },
    ],
    similarAssetsReadinessKey: null,
    isDev: false,
    translate: t,
    onFtsInput: vi.fn(),
    onFtsKeydown: vi.fn(),
    onFtsClear: vi.fn(),
    onNavigateToFtsItem: vi.fn(),
    onPreviewSimilarAsset: vi.fn(),
    ...overrides,
  }
  return render(ItemSearchPanel, props)
}

describe('ItemSearchPanel', () => {
  it('keeps the technical metadata of a similar page behind a disclosure', async () => {
    const { container } = setup()
    expect(container.querySelector('details')).toBeNull()

    const header = screen.getByRole('button', { name: /acta\.pdf/ })
    expect(header).toHaveAttribute('aria-expanded', 'false')
    expect(screen.queryByText(/página asset-9/)).not.toBeVisible()

    await fireEvent.click(header)
    expect(header).toHaveAttribute('aria-expanded', 'true')
    expect(screen.getByText(/página asset-9 · documento item-9 · colección col-1/)).toBeVisible()
  })

  it('opens the developer FTS panel from a disclosure header', async () => {
    setup({ isDev: true })
    const header = screen.getByRole('button', { name: 'FTS Debug (solo dev)' })
    expect(header).toHaveAttribute('aria-expanded', 'false')

    await fireEvent.click(header)
    expect(header).toHaveAttribute('aria-expanded', 'true')
    expect(screen.getByText('12')).toBeVisible()
  })

  it('previews a similar page from its card', async () => {
    const onPreviewSimilarAsset = vi.fn()
    setup({ onPreviewSimilarAsset })
    await fireEvent.click(screen.getByTestId('similar-asset-asset-9'))
    expect(onPreviewSimilarAsset).toHaveBeenCalledWith(
      expect.objectContaining({ assetId: 'asset-9' })
    )
  })

  it('shows the search prompt only as the field placeholder, with an empty query', () => {
    setup()
    expect(screen.getByPlaceholderText(PROMPT)).toBeInTheDocument()
    // The sentence lives only in the placeholder, not as text under the field.
    expect(screen.queryByText(PROMPT)).toBeNull()
  })

  it('keeps the readiness callout under the field with an empty query', () => {
    setup({ ftsReadinessKey: 'item.ftsNoResults' })
    expect(screen.getByText(t('item.ftsNoResults'))).toBeInTheDocument()
    expect(screen.queryByText(PROMPT)).toBeNull()
    expect(screen.getByPlaceholderText(PROMPT)).toBeInTheDocument()
  })

  it('keeps the other search states', () => {
    setup({ ftsQuery: 'acta', ftsSearching: true })
    expect(screen.getByText(t('item.ftsSearching'))).toBeInTheDocument()
    cleanup()
    setup({ ftsQuery: 'acta' })
    expect(screen.getByText(t('item.ftsNoResults'))).toBeInTheDocument()
    cleanup()
    setup({ ftsQuery: 'acta', ftsSearchError: 'boom' })
    expect(screen.getByText('boom')).toBeInTheDocument()
  })

  it('renders the rendered thumbnail of a PDF page once the loader resolves', async () => {
    vi.mocked(generatePdfThumbnail).mockResolvedValue('asset://thumbs/asset-9.png')
    const { container } = setup()
    // While it loads, the label stays.
    expect(screen.getByText('PDF')).toBeInTheDocument()
    await waitFor(() =>
      expect(container.querySelector('.similar-thumbnail img')).toHaveAttribute(
        'src',
        'asset://thumbs/asset-9.png'
      )
    )
    expect(generatePdfThumbnail).toHaveBeenCalledWith('/imports/acta.pdf', 'asset-9')
    expect(screen.queryByText('PDF')).toBeNull()
  })

  it('keeps the PDF label when the thumbnail cannot be rendered', async () => {
    vi.mocked(generatePdfThumbnail).mockResolvedValue(null as unknown as string)
    const { container } = setup()
    await waitFor(() => expect(generatePdfThumbnail).toHaveBeenCalledTimes(1))
    await Promise.resolve()
    expect(container.querySelector('.similar-thumbnail img')).toBeNull()
    expect(screen.getByText('PDF')).toBeInTheDocument()
  })

  it('renders a split PDF page stored as an image through the image generator', async () => {
    vi.mocked(generateImageThumbnail).mockResolvedValue('asset://thumbs/page.png')
    const { container } = setup({
      similarAssets: [
        {
          assetId: 'asset-3',
          itemId: 'item-9',
          title: 'Acta p. 3',
          collectionId: 'col-1',
          assetPath: '/imports/acta_p3.png',
          assetType: 'pdf',
          similarity: 0.7,
        },
      ],
    })
    await waitFor(() =>
      expect(container.querySelector('.similar-thumbnail img')).toHaveAttribute(
        'src',
        'asset://thumbs/page.png'
      )
    )
    expect(generatePdfThumbnail).not.toHaveBeenCalled()
  })

  it('keeps image assets on their direct file URL without generating a thumbnail', () => {
    const { container } = setup({
      similarAssets: [
        {
          assetId: 'asset-1',
          itemId: 'item-1',
          title: 'Foto',
          collectionId: 'col-1',
          assetPath: '/imports/foto.jpg',
          assetType: 'image',
          similarity: 0.9,
        },
      ],
    })
    expect(container.querySelector('.similar-thumbnail img')).toHaveAttribute(
      'src',
      'asset:///imports/foto.jpg'
    )
    expect(generatePdfThumbnail).not.toHaveBeenCalled()
    expect(generateImageThumbnail).not.toHaveBeenCalled()
  })
})
