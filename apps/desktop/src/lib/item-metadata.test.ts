import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import {
  APP_PACKAGE_METADATA_KEY,
  APP_PACKAGE_REMOVED_METADATA_KEY,
  assetBreadcrumbLabel,
  DebouncedMetadataPersistor,
  IMPORTED_FILE_METADATA_KEY,
  WEB_CAPTURE_METADATA_KEY,
  buildTechnicalMetadata,
  getAssetDisplayPath,
  getAssetPathLabel,
  getAssetTypeLabel,
  mergeReservedMetadata,
  normalizeMetadataKey,
  parseImportedFileMetadata,
  parseMetadataRecord,
  parseWebCaptureProvenance,
} from './item-metadata'
import type { Asset, Collection, Item } from '@entropia/store'

describe('item metadata helpers', () => {
  const item = {
    id: 'item-1',
    title: 'Documento de prueba',
  } as Item

  const asset = {
    id: 'asset-1',
    type: 'pdf',
    path: 'uploads/archivo.pdf',
    size: 1536,
  } as Asset

  const collection = {
    id: 'collection-1',
    name: 'Archivo histórico',
  } as Collection

  it('parses custom metadata without exposing reserved imported-file metadata', () => {
    const metadata = parseMetadataRecord(
      JSON.stringify({
        autor: 'Mariano Moreno',
        pages: 3,
        [IMPORTED_FILE_METADATA_KEY]: { originalPath: 'C:/privado/archivo.pdf' },
      })
    )

    expect(metadata).toEqual({ autor: 'Mariano Moreno', pages: '3' })
  })

  it('preserves reserved imported-file metadata when custom metadata is saved', () => {
    const source = JSON.stringify({
      [IMPORTED_FILE_METADATA_KEY]: {
        originalName: 'fuente.pdf',
        originalPath: 'C:/fuente/fuente.pdf',
      },
    })

    expect(mergeReservedMetadata({ autor: 'Belgrano' }, source)).toEqual({
      autor: 'Belgrano',
      [IMPORTED_FILE_METADATA_KEY]: {
        originalName: 'fuente.pdf',
        originalPath: 'C:/fuente/fuente.pdf',
      },
    })
  })

  it('extracts imported file metadata from the reserved key', () => {
    expect(
      parseImportedFileMetadata(
        JSON.stringify({ [IMPORTED_FILE_METADATA_KEY]: { originalName: 'acta.pdf' } })
      )
    ).toEqual({ originalName: 'acta.pdf' })
  })

  it('builds technical metadata and avoids duplicating custom metadata aliases', () => {
    const metadata = buildTechnicalMetadata({
      item,
      selectedAsset: asset,
      collection,
      originalFileMetadata: {
        originalName: 'acta-original.pdf',
        sizeBytes: 2048,
        readonly: true,
      },
      customMetadataKeys: new Set(['ruta interna'].map(normalizeMetadataKey)),
    })

    expect(metadata).toEqual(
      expect.arrayContaining([
        { label: 'Nombre del archivo', value: 'archivo.pdf' },
        { label: 'Tipo de archivo', value: 'PDF' },
        { label: 'Extensión', value: '.pdf' },
        { label: 'Tamaño', value: '1.5 KB' },
        { label: 'Documento ID', value: 'item-1' },
        { label: 'ID de página', value: 'asset-1' },
        { label: 'Colección', value: 'Archivo histórico' },
        { label: 'Nombre original', value: 'acta-original.pdf' },
        { label: 'Tamaño original', value: '2.0 KB' },
        { label: 'Solo lectura', value: 'Sí' },
      ])
    )
    expect(metadata.some((entry) => entry.label === 'Ruta interna')).toBe(false)
  })

  it('labels technical metadata in the UI language but still hides Spanish custom keys', async () => {
    const { locale, t } = await import('./i18n')
    locale.set('en')
    try {
      const metadata = buildTechnicalMetadata({
        item,
        selectedAsset: asset,
        collection,
        originalFileMetadata: { originalName: 'acta-original.pdf', readonly: true },
        customMetadataKeys: new Set(['ruta interna'].map(normalizeMetadataKey)),
        translate: t,
      })

      expect(metadata).toEqual(
        expect.arrayContaining([
          { label: 'File name', value: 'archivo.pdf' },
          { label: 'Collection', value: 'Archivo histórico' },
          { label: 'Read-only', value: 'Yes' },
        ])
      )
      expect(metadata.some((entry) => entry.label === 'Internal path')).toBe(false)
      expect(metadata.some((entry) => /Nombre del archivo|Solo lectura/.test(entry.label))).toBe(
        false
      )
    } finally {
      locale.set('es')
    }
  })

  it('shows where a file sat inside a folder imported whole', () => {
    const metadata = buildTechnicalMetadata({
      item,
      selectedAsset: asset,
      collection,
      originalFileMetadata: {
        originalPath: 'C:/Fondo/Caja 2/f2.jpg',
        relativePath: 'Fondo/Caja 2/f2.jpg',
      },
      customMetadataKeys: new Set(),
    })

    expect(metadata).toContainEqual({ label: 'Ruta en la carpeta', value: 'Fondo/Caja 2/f2.jpg' })
    expect(
      buildTechnicalMetadata({
        item,
        selectedAsset: asset,
        collection,
        originalFileMetadata: { originalPath: 'C:/suelto.jpg' },
        customMetadataKeys: new Set(),
      }).some((entry) => entry.label === 'Ruta en la carpeta')
    ).toBe(false)
  })

  describe('web capture provenance', () => {
    const provenance = {
      sourceId: 's1',
      captureId: 'c1',
      originalUrl: 'https://e.com/a',
      finalUrl: 'https://e.com/a?x=1',
      pageTitle: 'A paper',
      accessedAt: '2026-10-01T12:00:00Z',
      sha256: 'a'.repeat(64),
    }
    const source = JSON.stringify({
      [IMPORTED_FILE_METADATA_KEY]: { originalName: 'a.pdf' },
      [WEB_CAPTURE_METADATA_KEY]: provenance,
    })

    it('uses its own reserved key', () => {
      expect(WEB_CAPTURE_METADATA_KEY).toBe('__entropia_web_capture')
    })

    it('is never shown as a custom metadata field', () => {
      expect(parseMetadataRecord(source)).toEqual({})
      expect(
        parseMetadataRecord(
          JSON.stringify({ autor: 'Moreno', [WEB_CAPTURE_METADATA_KEY]: provenance })
        )
      ).toEqual({ autor: 'Moreno' })
    })

    it('survives the person editing the custom metadata', () => {
      const saved = mergeReservedMetadata({ autor: 'Belgrano' }, source)

      expect(saved).toEqual({
        autor: 'Belgrano',
        [IMPORTED_FILE_METADATA_KEY]: { originalName: 'a.pdf' },
        [WEB_CAPTURE_METADATA_KEY]: provenance,
      })
      // A second round trip changes nothing: the provenance stays an object.
      expect(
        mergeReservedMetadata(parseMetadataRecord(JSON.stringify(saved)), JSON.stringify(saved))
      ).toEqual(saved)
    })

    it('is dropped when the item never had it, not invented', () => {
      expect(mergeReservedMetadata({ a: 'b' }, JSON.stringify({ x: 1 }))).toEqual({ a: 'b' })
    })

    it('is read back from the reserved key', () => {
      expect(parseWebCaptureProvenance(source)).toEqual(provenance)
    })

    it('reads a title that was never recorded as no title', () => {
      const bare = JSON.stringify({
        [WEB_CAPTURE_METADATA_KEY]: { ...provenance, pageTitle: null },
      })
      expect(parseWebCaptureProvenance(bare)?.pageTitle).toBeNull()
    })

    it.each([
      ['no metadata', null],
      ['not JSON', '{oops'],
      ['no provenance', JSON.stringify({ a: 1 })],
      ['a provenance that is not an object', JSON.stringify({ [WEB_CAPTURE_METADATA_KEY]: 'x' })],
      [
        'a provenance missing its capture id',
        JSON.stringify({ [WEB_CAPTURE_METADATA_KEY]: { ...provenance, captureId: undefined } }),
      ],
    ])('is absent for %s', (_name, json) => {
      expect(parseWebCaptureProvenance(json)).toBeNull()
    })

    it('adds where the item came from to its technical metadata', () => {
      const entries = buildTechnicalMetadata({
        item,
        selectedAsset: asset,
        collection,
        originalFileMetadata: null,
        webCapture: provenance,
        customMetadataKeys: new Set(),
      })

      expect(entries).toEqual(
        expect.arrayContaining([
          { label: 'Fuente web', value: 'https://e.com/a?x=1' },
          { label: 'Consultada (UTC)', value: '2026-10-01T12:00:00Z' },
          { label: 'SHA-256 del PDF guardado', value: provenance.sha256 },
        ])
      )
    })

    it('says a copy is a text rendering, and what its hash is of', () => {
      const entries = buildTechnicalMetadata({
        item,
        selectedAsset: asset,
        collection,
        originalFileMetadata: null,
        webCapture: { ...provenance, captureKind: 'selection', rendering: 'text-pdf' },
        customMetadataKeys: new Set(),
      })

      expect(entries).toEqual(
        expect.arrayContaining([
          { label: 'Tipo de copia', value: 'Texto de una selección, en PDF' },
          { label: 'SHA-256 de la captura original', value: provenance.sha256 },
        ])
      )
      expect(entries.some((entry) => entry.label === 'SHA-256 del PDF guardado')).toBe(false)
    })

    it('calls the copy of a page by its kind', () => {
      const entries = buildTechnicalMetadata({
        item,
        selectedAsset: asset,
        collection,
        originalFileMetadata: null,
        webCapture: { ...provenance, captureKind: 'page', rendering: 'text-pdf' },
        customMetadataKeys: new Set(),
      })

      expect(entries).toEqual(
        expect.arrayContaining([{ label: 'Tipo de copia', value: 'Texto de una página, en PDF' }])
      )
    })

    it('reads the rendering fields back, and ignores values it does not know', () => {
      const read = (extra: Record<string, unknown>) =>
        parseWebCaptureProvenance(
          JSON.stringify({ [WEB_CAPTURE_METADATA_KEY]: { ...provenance, ...extra } })
        )

      expect(read({ captureKind: 'page', rendering: 'text-pdf' })).toMatchObject({
        captureKind: 'page',
        rendering: 'text-pdf',
      })
      const odd = read({ captureKind: 'video', rendering: 7 })
      expect(odd?.captureKind).toBeUndefined()
      expect(odd?.rendering).toBeUndefined()
    })

    it('adds nothing for an item that is not a web copy', () => {
      const entries = buildTechnicalMetadata({
        item,
        selectedAsset: asset,
        collection,
        originalFileMetadata: null,
        customMetadataKeys: new Set(),
      })

      expect(entries.some((entry) => entry.label === 'Fuente web')).toBe(false)
    })
  })

  it('formats asset labels consistently', () => {
    expect(getAssetPathLabel('C:\\documentos\\imagen.png')).toBe('imagen.png')
    expect(
      getAssetPathLabel('C:\\documentos\\7c08cc56-3abc-45a5-89f3-5e05d1a99572_DSC01129_v6.JPG')
    ).toBe('DSC01129_v6.JPG')
    expect(
      getAssetPathLabel('/documentos/11111111-1111-4111-8111-111111111111_entrevista.mp3')
    ).toBe('entrevista.mp3')
    expect(getAssetPathLabel('/documentos/AAAAAAAA-BBBB-4CCC-8DDD-EEEEEEEEEEEE_acta.pdf')).toBe(
      'acta.pdf'
    )
    expect(getAssetPathLabel('/documentos/archivo_2026.pdf')).toBe('archivo_2026.pdf')
    expect(
      getAssetDisplayPath('/documentos/11111111-1111-4111-8111-111111111111_entrevista.mp3')
    ).toBe('/documentos/entrevista.mp3')
    expect(getAssetTypeLabel('image')).toBe('IMAGE')
    expect(getAssetTypeLabel('')).toBe('ASSET')
  })
})

describe('EntropIA App package state', () => {
  const pkg = {
    batchId: 'lote-1',
    itemId: 'ent01',
    revision: 1,
    consent: { status: 'granted', allow_cloud_storage: false, allow_transcription_service: false },
  }
  const removed = { batchId: 'lote-1', itemId: 'doc01', fromItem: 'i-1' }
  const source = JSON.stringify({
    title: 'Entrevista',
    [APP_PACKAGE_METADATA_KEY]: pkg,
    [APP_PACKAGE_REMOVED_METADATA_KEY]: removed,
  })

  it('is never shown as a custom metadata field', () => {
    expect(parseMetadataRecord(source)).toEqual({ title: 'Entrevista' })
  })

  it('keeps the consent when the person edits the metadata', () => {
    const edited = { ...parseMetadataRecord(source), title: 'Entrevista corregida' }
    expect(mergeReservedMetadata(edited, source)).toEqual({
      title: 'Entrevista corregida',
      [APP_PACKAGE_METADATA_KEY]: pkg,
      [APP_PACKAGE_REMOVED_METADATA_KEY]: removed,
    })
  })
})

describe('DebouncedMetadataPersistor', () => {
  beforeEach(() => {
    vi.useFakeTimers()
  })

  afterEach(() => {
    vi.useRealTimers()
  })

  function createPersistor({
    item = { id: 'item-1', metadata: '{}' },
    updateItem = vi.fn().mockResolvedValue(undefined),
    onSavingChange = vi.fn(),
    onError = vi.fn(),
  }: {
    item?: Pick<Item, 'id' | 'metadata'> | null
    updateItem?: (id: string, patch: { metadata: string }) => Promise<unknown>
    onSavingChange?: (saving: boolean) => void
    onError?: (error: string) => void
  } = {}) {
    let currentItem = item
    const persistor = new DebouncedMetadataPersistor({
      delayMs: 1000,
      getItem: () => currentItem,
      updateItem,
      onSavingChange,
      onError,
    })

    return {
      persistor,
      updateItem,
      onSavingChange,
      onError,
      setItem: (nextItem: Pick<Item, 'id' | 'metadata'> | null) => {
        currentItem = nextItem
      },
    }
  }

  it('coalesces multiple scheduled saves into the latest metadata update', async () => {
    const { persistor, updateItem } = createPersistor()

    persistor.schedule({ autor: 'Moreno' })
    await vi.advanceTimersByTimeAsync(999)
    persistor.schedule({ autor: 'Belgrano' })
    await vi.advanceTimersByTimeAsync(1000)

    expect(updateItem).toHaveBeenCalledTimes(1)
    expect(updateItem).toHaveBeenCalledWith('item-1', {
      metadata: JSON.stringify({ autor: 'Belgrano' }),
    })
  })

  it('preserves reserved imported-file metadata when saving', async () => {
    const { persistor, updateItem } = createPersistor({
      item: {
        id: 'item-1',
        metadata: JSON.stringify({
          [IMPORTED_FILE_METADATA_KEY]: { originalName: 'fuente.pdf' },
        }),
      },
    })

    persistor.schedule({ autor: 'Belgrano' })
    await vi.advanceTimersByTimeAsync(1000)

    expect(updateItem).toHaveBeenCalledWith('item-1', {
      metadata: JSON.stringify({
        autor: 'Belgrano',
        [IMPORTED_FILE_METADATA_KEY]: { originalName: 'fuente.pdf' },
      }),
    })
  })

  it('reports saving state around the debounced update', async () => {
    const { persistor, onSavingChange } = createPersistor()

    persistor.schedule({ autor: 'Moreno' })
    expect(onSavingChange).not.toHaveBeenCalled()

    await vi.advanceTimersByTimeAsync(1000)

    expect(onSavingChange).toHaveBeenNthCalledWith(1, true)
    expect(onSavingChange).toHaveBeenNthCalledWith(2, false)
  })

  it('reports update errors with the existing fallback message', async () => {
    const { persistor, onError } = createPersistor({
      updateItem: vi.fn().mockRejectedValue('boom'),
    })

    persistor.schedule({ autor: 'Moreno' })
    await vi.advanceTimersByTimeAsync(1000)

    expect(onError).toHaveBeenCalledWith('Failed to save metadata')
  })

  it('cancels pending metadata saves', async () => {
    const { persistor, updateItem } = createPersistor()

    persistor.schedule({ autor: 'Moreno' })
    persistor.cancel()
    await vi.advanceTimersByTimeAsync(1000)

    expect(updateItem).not.toHaveBeenCalled()
  })

  it('does not save when no item is available at execution time', async () => {
    const { persistor, updateItem, setItem } = createPersistor()

    persistor.schedule({ autor: 'Moreno' })
    setItem(null)
    await vi.advanceTimersByTimeAsync(1000)

    expect(updateItem).not.toHaveBeenCalled()
  })
})

describe('assetBreadcrumbLabel', () => {
  const pageLabel = (page: number) => `página ${page}`

  it('names a PDF page by its document and page number, not its internal file', () => {
    const page = {
      path: 'assets/0b1c2d3e-0000-4000-8000-000000000000_prueba-pdf-2paginas_page_1.pdf',
      parentAssetId: 'pdf-1',
      pageNumber: 1,
    }
    expect(assetBreadcrumbLabel(page, 'prueba-pdf-2paginas', pageLabel)).toBe(
      'prueba-pdf-2paginas · página 1'
    )
  })

  it('keeps the file name of an asset that is not a page of a PDF', () => {
    const photo = { path: 'assets/DSC04629.JPG', parentAssetId: null, pageNumber: null }
    expect(assetBreadcrumbLabel(photo, 'Acta', pageLabel)).toBe('DSC04629.JPG')
  })

  it('keeps the file name when the page number or the title is missing', () => {
    const page = { path: 'assets/x_page_3.pdf', parentAssetId: 'pdf-1', pageNumber: null }
    expect(assetBreadcrumbLabel(page, 'Acta', pageLabel)).toBe('x_page_3.pdf')
    const titled = { path: 'assets/x_page_3.pdf', parentAssetId: 'pdf-1', pageNumber: 3 }
    expect(assetBreadcrumbLabel(titled, '  ', pageLabel)).toBe('x_page_3.pdf')
  })
})
