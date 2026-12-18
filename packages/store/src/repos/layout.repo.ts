import { and, desc, eq, sql } from 'drizzle-orm'
import type { AssetLayout, DrizzleClient, LayoutBlock, LayoutRegion } from '../types'
import { layouts } from '../schema'

type LayoutRow = typeof layouts.$inferSelect

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null
}

function toNumber(value: unknown, fallback = 0): number {
  return typeof value === 'number' && Number.isFinite(value) ? value : fallback
}

function parseJsonArray(raw: string, field: string): unknown[] {
  let parsed: unknown

  try {
    parsed = JSON.parse(raw)
  } catch (error) {
    throw new Error(
      `Failed to parse layouts.${field}: ${error instanceof Error ? error.message : String(error)}`,
      { cause: error }
    )
  }

  if (!Array.isArray(parsed)) {
    throw new Error(`Invalid layouts.${field}: expected JSON array`)
  }

  return parsed
}

function parseBbox(value: unknown, field: string) {
  if (!isRecord(value)) {
    throw new Error(`Invalid layouts.${field}.bbox: expected object`)
  }

  return {
    x: toNumber(value.x),
    y: toNumber(value.y),
    width: toNumber(value.width),
    height: toNumber(value.height),
  }
}

function parseRegion(value: unknown): LayoutRegion {
  if (!isRecord(value)) {
    throw new Error('Invalid layouts.regions entry: expected object')
  }

  return {
    page: typeof value.page === 'number' ? value.page : undefined,
    imageWidth: typeof value.image_width === 'number' ? value.image_width : undefined,
    imageHeight: typeof value.image_height === 'number' ? value.image_height : undefined,
    groupId: typeof value.group_id === 'number' ? value.group_id : undefined,
    category: typeof value.category === 'string' ? value.category : 'unknown',
    bbox: parseBbox(value.bbox, 'regions'),
    confidence: toNumber(value.confidence),
  }
}

function parseBlock(value: unknown): LayoutBlock {
  if (!isRecord(value)) {
    throw new Error('Invalid layouts.blocks entry: expected object')
  }

  return {
    page: typeof value.page === 'number' ? value.page : undefined,
    imageWidth: typeof value.image_width === 'number' ? value.image_width : undefined,
    imageHeight: typeof value.image_height === 'number' ? value.image_height : undefined,
    label: typeof value.label === 'string' ? value.label : 'unknown',
    content: typeof value.content === 'string' ? value.content : '',
    bbox: parseBbox(value.bbox, 'blocks'),
    order: toNumber(value.order),
    groupId: toNumber(value.group_id),
  }
}

function toAssetLayout(row: LayoutRow): AssetLayout {
  return {
    id: row.id,
    assetId: row.assetId,
    model: row.model,
    imageWidth: row.imageWidth,
    imageHeight: row.imageHeight,
    createdAt: row.createdAt,
    sourcePath: row.sourcePath,
    sourceSha256: row.sourceSha256,
    regions: parseJsonArray(row.regions, 'regions').map(parseRegion),
    blocks: parseJsonArray(row.blocks, 'blocks').map(parseBlock),
  }
}

// Block tags are not the normalized categories stored on V3 regions.
// Mirrors layout_v3.py / glm_ocr_local.py; V4 stores the same tags verbatim.
const docLayoutCategories: Record<string, string> = {
  abstract: 'plain_text',
  algorithm: 'code',
  aside_text: 'plain_text',
  chart: 'figure',
  content: 'plain_text',
  display_formula: 'plain_text',
  doc_title: 'title',
  figure_title: 'caption',
  footer: 'footer',
  footer_image: 'footer',
  footnote: 'footnote',
  formula_number: 'plain_text',
  header: 'header',
  header_image: 'header',
  image: 'figure',
  inline_formula: 'plain_text',
  number: 'footer',
  paragraph_title: 'title',
  reference: 'reference',
  reference_content: 'reference',
  seal: 'plain_text',
  table: 'table',
  text: 'plain_text',
  vertical_text: 'plain_text',
  vision_footnote: 'footnote',
}

// paddle_vl.py normalizes its parsing results differently from layout_v3.py.
const paddleVlCategories: Record<string, string> = {
  doc_title: 'title',
  paragraph_title: 'title',
  text: 'plain_text',
  image: 'figure',
  table: 'table',
  table_caption: 'table_caption',
  vision_footnote: 'abandoned',
}

function regionCategory(model: string, label: string) {
  if (model === 'paddle_vl') return paddleVlCategories[label] ?? 'plain_text'
  if (model === 'paddle' || model === 'glm_ocr_local')
    return docLayoutCategories[label] ?? 'plain_text'
  return label
}

export class LayoutRepo {
  constructor(private db: DrizzleClient) {}

  static blockLabels(model: string): string[] {
    switch (model) {
      case 'glm_ocr':
      case 'pdf_glm_ocr':
        return ['title', 'text', 'table', 'image', 'formula']
      case 'PP-DocLayoutV4':
      case 'paddle':
      case 'glm_ocr_local':
        return Object.keys(docLayoutCategories)
      case 'paddle_vl':
        return Object.keys(paddleVlCategories)
      default:
        return []
    }
  }

  private async findRow(assetId: string) {
    const rows = await this.db
      .select()
      .from(layouts)
      .where(eq(layouts.assetId, assetId))
      .orderBy(desc(layouts.createdAt))
      .limit(1)

    return rows[0]
  }

  async findByAsset(assetId: string): Promise<AssetLayout | null> {
    const row = await this.findRow(assetId)
    return row ? toAssetLayout(row) : null
  }

  async changeBlockLabel(
    expected: AssetLayout,
    index: number,
    label: string
  ): Promise<AssetLayout> {
    const row = await this.findRow(expected.assetId)
    if (!row || !LayoutRepo.blockLabels(row.model).includes(label)) {
      throw new Error('Invalid layout or block label')
    }
    const current = toAssetLayout(row)
    const block = current.blocks[index]
    if (
      !Number.isInteger(index) ||
      !block ||
      current.id !== expected.id ||
      current.model !== expected.model ||
      current.createdAt !== expected.createdAt ||
      current.sourceSha256 !== expected.sourceSha256 ||
      current.sourcePath !== expected.sourcePath ||
      JSON.stringify(block) !== JSON.stringify(expected.blocks[index])
    ) {
      throw new Error('Layout block changed')
    }
    if (label === block.label) return current

    // Regions may be in a different order. Never infer a write from mere overlap.
    const matches = (region: LayoutRegion, candidate: LayoutBlock) =>
      (region.page ?? 1) === (candidate.page ?? 1) &&
      (region.groupId == null || region.groupId === candidate.groupId) &&
      (region.category === regionCategory(row.model, candidate.label) ||
        region.category === candidate.label) &&
      region.bbox.x === candidate.bbox.x &&
      region.bbox.y === candidate.bbox.y &&
      region.bbox.width === candidate.bbox.width &&
      region.bbox.height === candidate.bbox.height
    const matching = current.regions.filter((region) => matches(region, block))
    const region = matching.length === 1 ? matching[0] : undefined
    const regionIndex =
      region && !current.blocks.some((other) => other !== block && matches(region, other))
        ? current.regions.indexOf(region)
        : -1
    const category = regionCategory(row.model, label)
    // Compare and swap both arrays, preserving unparsed fields and source stamps.
    const [updated] = await this.db
      .update(layouts)
      .set({
        blocks: sql`json_set(${layouts.blocks}, ${`$[${index}].label`}, ${label})`,
        regions:
          regionIndex < 0
            ? undefined
            : sql`json_set(${layouts.regions}, ${`$[${regionIndex}].category`}, ${category})`,
      })
      .where(
        and(
          eq(layouts.id, row.id),
          eq(layouts.assetId, row.assetId),
          eq(layouts.model, row.model),
          eq(layouts.createdAt, row.createdAt),
          eq(layouts.blocks, row.blocks),
          eq(layouts.regions, row.regions),
          sql`${layouts.sourceSha256} IS ${row.sourceSha256}`,
          sql`${layouts.sourcePath} IS ${row.sourcePath}`
        )
      )
      .returning()
    if (!updated) throw new Error('Layout block changed')
    return toAssetLayout(updated)
  }

  async deleteByAssetId(assetId: string): Promise<void> {
    await this.db.delete(layouts).where(eq(layouts.assetId, assetId))
  }
}
