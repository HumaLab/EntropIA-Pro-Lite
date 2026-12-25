import type { Asset, Collection, Item } from '@entropia/store'
import { formatDateTime, formatNumber, t, type I18nKey, type I18nParams } from './i18n'

export const IMPORTED_FILE_METADATA_KEY = '__entropia_file_metadata'

/**
 * Where an item that was copied from a saved web capture came from. Written once,
 * when the copy is made (`navegador-copy.ts`); the provenance of the PDF, not an
 * editable field.
 */
export const WEB_CAPTURE_METADATA_KEY = '__entropia_web_capture'

/**
 * An item imported from an EntropIA App package: its identity, revision, pages
 * and, for an interview, the consent sync and transcription enforce. Written by
 * the importer (`app_package/import.rs`).
 */
export const APP_PACKAGE_METADATA_KEY = '__entropia_app_package'

/** The item that keeps the pages a later package revision removed. */
export const APP_PACKAGE_REMOVED_METADATA_KEY = '__entropia_app_package_removed'

/**
 * A post or news note with its comments, one per page (`corpus/social.rs`):
 * platform, author, date, and for each comment its page, author and the
 * comment it answers.
 */
export const SOCIAL_THREAD_METADATA_KEY = '__entropia_social'

/**
 * Keys that are not the person's own metadata: the editor never shows them and a
 * save writes them back untouched. The custom-metadata editor only handles flat
 * string fields, so a reserved object that went through it would come back as
 * "[object Object]". For a package item that would also erase the interview's
 * consent, and with it the guards that keep its audio off sync.
 */
const RESERVED_METADATA_KEYS = [
  IMPORTED_FILE_METADATA_KEY,
  WEB_CAPTURE_METADATA_KEY,
  APP_PACKAGE_METADATA_KEY,
  APP_PACKAGE_REMOVED_METADATA_KEY,
  SOCIAL_THREAD_METADATA_KEY,
] as const

/** Mirrors `WebCaptureProvenance` in `navegador/sources.rs`. */
export type WebCaptureProvenance = {
  sourceId: string
  captureId: string
  originalUrl: string
  finalUrl: string
  pageTitle: string | null
  /** UTC, RFC 3339, as recorded when the capture was taken. */
  accessedAt: string
  /**
   * What was verified when the PDF was saved; for a copy rendered from text, the
   * capture's own hash (of the page's HTML, or of the quote).
   */
  sha256: string
  /** Only on a copy rendered from a capture's text. */
  captureKind?: 'page' | 'selection'
  /** `text-pdf`: the copy is a PDF rendered from the text, not the page itself. */
  rendering?: 'text-pdf'
}

export type ImportedFileMetadata = {
  originalName?: string
  originalPath?: string
  /** Inside a folder imported whole: the path from that folder's name down. */
  relativePath?: string
  importedAt?: string
  sizeBytes?: number
  readonly?: boolean
  isFile?: boolean
  isDirectory?: boolean
  createdAt?: number | null
  modifiedAt?: number | null
  accessedAt?: number | null
}

export type TechnicalMetadataEntry = {
  label: string
  value: string
}

type MetadataPersistItem = Pick<Item, 'id' | 'metadata'>

type DebouncedMetadataPersistorOptions = {
  delayMs?: number
  getItem: () => MetadataPersistItem | null
  updateItem: (id: string, patch: { metadata: string }) => Promise<unknown>
  onSavingChange: (saving: boolean) => void
  onError: (error: string) => void
}

export class DebouncedMetadataPersistor {
  private timer: ReturnType<typeof setTimeout> | null = null
  private readonly delayMs: number
  private readonly getItem: () => MetadataPersistItem | null
  private readonly updateItem: (id: string, patch: { metadata: string }) => Promise<unknown>
  private readonly onSavingChange: (saving: boolean) => void
  private readonly onError: (error: string) => void

  constructor({
    delayMs = 1000,
    getItem,
    updateItem,
    onSavingChange,
    onError,
  }: DebouncedMetadataPersistorOptions) {
    this.delayMs = delayMs
    this.getItem = getItem
    this.updateItem = updateItem
    this.onSavingChange = onSavingChange
    this.onError = onError
  }

  schedule(metadata: Record<string, string>) {
    this.cancel()
    this.timer = setTimeout(() => {
      void this.persist(metadata)
    }, this.delayMs)
  }

  cancel() {
    if (!this.timer) return
    clearTimeout(this.timer)
    this.timer = null
  }

  private async persist(metadata: Record<string, string>) {
    this.timer = null
    const item = this.getItem()
    if (!item) return

    try {
      this.onSavingChange(true)
      await this.updateItem(item.id, {
        metadata: JSON.stringify(mergeReservedMetadata(metadata, item.metadata)),
      })
    } catch (e) {
      this.onError(e instanceof Error ? e.message : 'Failed to save metadata')
    } finally {
      this.onSavingChange(false)
    }
  }
}

export function parseMetadataRecord(json: string): Record<string, string> {
  try {
    const obj = JSON.parse(json)
    const record: Record<string, string> = {}
    for (const [key, value] of Object.entries(obj)) {
      if ((RESERVED_METADATA_KEYS as readonly string[]).includes(key)) continue
      record[key] = String(value)
    }
    return record
  } catch {
    return {}
  }
}

export function parseImportedFileMetadata(json: string): ImportedFileMetadata | null {
  try {
    const obj = JSON.parse(json) as Record<string, unknown>
    const metadata = obj[IMPORTED_FILE_METADATA_KEY]
    return metadata && typeof metadata === 'object' ? (metadata as ImportedFileMetadata) : null
  } catch {
    return null
  }
}

export function parseWebCaptureProvenance(
  json: string | null | undefined
): WebCaptureProvenance | null {
  if (!json) return null
  try {
    const value = (JSON.parse(json) as Record<string, unknown> | null)?.[WEB_CAPTURE_METADATA_KEY]
    if (!value || typeof value !== 'object') return null
    const found = value as Record<string, unknown>
    const text = (key: string) => (typeof found[key] === 'string' ? (found[key] as string) : null)
    const sourceId = text('sourceId')
    const captureId = text('captureId')
    const originalUrl = text('originalUrl')
    const finalUrl = text('finalUrl')
    const accessedAt = text('accessedAt')
    const sha256 = text('sha256')
    if (!sourceId || !captureId || !originalUrl || !finalUrl || !accessedAt || !sha256) return null
    return {
      sourceId,
      captureId,
      originalUrl,
      finalUrl,
      pageTitle: text('pageTitle'),
      accessedAt,
      sha256,
      ...(text('captureKind') === 'page' || text('captureKind') === 'selection'
        ? { captureKind: text('captureKind') as 'page' | 'selection' }
        : {}),
      ...(text('rendering') === 'text-pdf' ? { rendering: 'text-pdf' as const } : {}),
    }
  } catch {
    return null
  }
}

export function mergeReservedMetadata(
  metadata: Record<string, string>,
  sourceMetadata?: string | null
): Record<string, unknown> {
  let source: Record<string, unknown> | null
  try {
    const parsed = sourceMetadata ? JSON.parse(sourceMetadata) : null
    source = parsed && typeof parsed === 'object' ? parsed : null
  } catch {
    source = null
  }
  const merged: Record<string, unknown> = { ...metadata }
  for (const key of RESERVED_METADATA_KEYS) {
    const value = source?.[key]
    if (value && typeof value === 'object') merged[key] = value
  }
  return merged
}

export function getAssetPathLabel(path: string) {
  const fileName = path.split(/[/\\]/).pop() ?? path
  return fileName.replace(/^[0-9a-f]{8}-(?:[0-9a-f]{4}-){3}[0-9a-f]{12}_/i, '')
}

/**
 * The breadcrumb's name for the open asset. A page of a PDF is stored as its
 * own internal file (`<doc>_page_2.pdf`), a name nobody gave it: it reads as
 * the document and its page instead. Anything else keeps its file name.
 */
export function assetBreadcrumbLabel(
  asset: { path: string; parentAssetId?: string | null; pageNumber?: number | null },
  documentTitle: string,
  pageLabel: (page: number) => string
) {
  const title = documentTitle.trim()
  if (asset.parentAssetId && asset.pageNumber && title) {
    return `${title} · ${pageLabel(asset.pageNumber)}`
  }
  return getAssetPathLabel(asset.path)
}

export function buildExportDefaultName(path: string) {
  const fileName = getAssetPathLabel(path)
  const extension = getFileExtension(fileName)
  return extension ? fileName.slice(0, fileName.length - extension.length) : fileName
}

export function getAssetDisplayPath(path: string) {
  const fileName = path.split(/[/\\]/).pop() ?? path
  if (!fileName) return path

  return `${path.slice(0, path.length - fileName.length)}${getAssetPathLabel(fileName)}`
}

export function getAssetTypeLabel(assetType: string) {
  return assetType ? assetType.toUpperCase() : 'ASSET'
}

export function normalizeMetadataKey(key: string) {
  return key
    .trim()
    .toLowerCase()
    .normalize('NFD')
    .replace(/[\u0300-\u036f]/g, '')
    .replace(/[^a-z0-9]+/g, ' ')
    .trim()
}

function getFileExtension(fileName: string): string | null {
  const index = fileName.lastIndexOf('.')
  if (index <= 0 || index === fileName.length - 1) return null
  return fileName.slice(index).toLowerCase()
}

function formatBytes(size: number | null | undefined): string | null {
  if (size === null || size === undefined || !Number.isFinite(size) || size < 0) return null
  if (size < 1024) return `${size} B`

  const units = ['KB', 'MB', 'GB', 'TB']
  let value = size / 1024
  let unitIndex = 0

  while (value >= 1024 && unitIndex < units.length - 1) {
    value /= 1024
    unitIndex++
  }

  const digits = value >= 10 ? 0 : 1
  return `${formatNumber(value, { minimumFractionDigits: digits, maximumFractionDigits: digits })} ${units[unitIndex]}`
}

function formatTimestamp(timestamp: number | string | null | undefined): string | null {
  if (timestamp === null || timestamp === undefined) return null
  const millis = typeof timestamp === 'string' ? Date.parse(timestamp) : timestamp
  if (!Number.isFinite(millis)) return null
  return formatDateTime(millis)
}

function formatBoolean(value: boolean | null | undefined, translate: Translate): string | null {
  if (value === null || value === undefined) return null
  return translate(value ? 'item.techMeta.yes' : 'item.techMeta.no')
}

type Translate = (key: I18nKey, params?: I18nParams) => string

/**
 * One technical row. `label` is the i18n key the row is shown under; `aliases`
 * are the custom-metadata names that already say the same thing, so the row is
 * left out when the document carries one of them. The aliases start with the
 * Spanish label the row used to have: matching does not depend on the UI
 * language, so switching it never shows or hides a row.
 */
function pushTechnicalMetadataEntry(
  entries: TechnicalMetadataEntry[],
  customMetadataKeys: Set<string>,
  translate: Translate,
  label: I18nKey,
  value: string | null | undefined,
  aliases: string[]
) {
  if (!value) return

  if (aliases.some((alias) => customMetadataKeys.has(normalizeMetadataKey(alias)))) {
    return
  }

  entries.push({ label: translate(label), value })
}

export function buildTechnicalMetadata({
  item,
  selectedAsset,
  collection,
  originalFileMetadata,
  webCapture = null,
  customMetadataKeys,
  translate = t,
}: {
  item: Item | null
  selectedAsset: Asset | null
  collection: Collection | null
  originalFileMetadata: ImportedFileMetadata | null
  webCapture?: WebCaptureProvenance | null
  customMetadataKeys: Set<string>
  translate?: Translate
}): TechnicalMetadataEntry[] {
  const entries: TechnicalMetadataEntry[] = []
  const fileName = selectedAsset ? getAssetPathLabel(selectedAsset.path) : null
  const extension = fileName ? getFileExtension(fileName) : null
  const push = (label: I18nKey, value: string | null | undefined, aliases: string[]) =>
    pushTechnicalMetadataEntry(entries, customMetadataKeys, translate, label, value, aliases)

  push('item.techMeta.fileName', fileName, [
    'Nombre del archivo',
    'archivo',
    'nombre archivo',
    'file name',
  ])
  push(
    'item.techMeta.fileType',
    selectedAsset?.type ? getAssetTypeLabel(selectedAsset.type) : null,
    ['Tipo de archivo', 'tipo', 'tipo archivo', 'file type', 'mime', 'mime type']
  )
  push('item.techMeta.extension', extension, ['Extensión', 'extension', 'ext'])
  push('item.techMeta.size', formatBytes(selectedAsset?.size), [
    'Tamaño',
    'tamano',
    'tamaño archivo',
    'file size',
    'size',
  ])
  push('item.techMeta.documentId', item?.id ?? null, [
    'Documento ID',
    'documento id',
    'document id',
    'item id',
    'id',
  ])
  push('item.techMeta.assetId', selectedAsset?.id ?? null, ['Asset ID', 'asset id', 'archivo id'])
  push(
    'item.techMeta.internalPath',
    selectedAsset ? getAssetDisplayPath(selectedAsset.path) : null,
    ['Ruta interna', 'ruta interna', 'internal path', 'path']
  )
  push('item.techMeta.collection', collection?.name ?? null, [
    'Colección',
    'coleccion',
    'collection',
    'project',
    'proyecto',
  ])

  push('item.techMeta.originalName', originalFileMetadata?.originalName, [
    'Nombre original',
    'original name',
    'nombre fuente',
  ])
  push('item.techMeta.originalPath', originalFileMetadata?.originalPath, [
    'Ruta original',
    'source path',
    'ruta fuente',
  ])
  push('item.techMeta.folderPath', originalFileMetadata?.relativePath, [
    'Ruta en la carpeta',
    'relative path',
    'ruta relativa',
  ])
  push('item.techMeta.originalSize', formatBytes(originalFileMetadata?.sizeBytes), [
    'Tamaño original',
    'original size',
    'source size',
  ])
  push('item.techMeta.importedAt', formatTimestamp(originalFileMetadata?.importedAt), [
    'Importado el',
    'imported at',
    'fecha importacion',
  ])
  push('item.techMeta.createdAt', formatTimestamp(originalFileMetadata?.createdAt), [
    'Creado en origen',
    'created at',
    'fecha creacion origen',
  ])
  push('item.techMeta.modifiedAt', formatTimestamp(originalFileMetadata?.modifiedAt), [
    'Modificado en origen',
    'modified at',
    'fecha modificacion origen',
  ])
  push('item.techMeta.readOnly', formatBoolean(originalFileMetadata?.readonly, translate), [
    'Solo lectura',
    'readonly',
    'read only',
  ])

  push('item.techMeta.webSource', webCapture?.finalUrl, ['Fuente web', 'web source', 'fuente'])
  push('item.techMeta.accessedAt', webCapture?.accessedAt, [
    'Consultada (UTC)',
    'accessed at',
    'fecha consulta',
  ])
  const rendered = webCapture?.rendering === 'text-pdf'
  if (rendered) {
    push(
      'item.techMeta.copyType',
      translate(
        webCapture?.captureKind === 'selection'
          ? 'item.techMeta.copySelection'
          : 'item.techMeta.copyPage'
      ),
      ['Tipo de copia', 'copy type', 'tipo copia', 'rendering']
    )
  }
  push(rendered ? 'item.techMeta.sha256Capture' : 'item.techMeta.sha256Pdf', webCapture?.sha256, [
    rendered ? 'SHA-256 de la captura original' : 'SHA-256 del PDF guardado',
    'sha256',
    'sha-256',
    'hash',
  ])

  return entries
}
