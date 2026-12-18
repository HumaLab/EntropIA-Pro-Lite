import { DatabaseSync } from 'node:sqlite'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { createDrizzleClient } from '../client'
import { applyMigrations } from '../runner'
import { createNodeSqliteClient } from '../schema-canonical'
import { layouts } from '../schema'
import { LayoutRepo } from './layout.repo'
import type { DrizzleClient } from '../types'

function createChainMock(resolveValue: unknown = []) {
  const chain: Record<string, ReturnType<typeof vi.fn>> = {}

  const createProxy = (): unknown =>
    new Proxy(() => {}, {
      apply: () => (resolveValue instanceof Promise ? resolveValue : Promise.resolve(resolveValue)),
      get: (_target, prop) => {
        if (prop === 'then') {
          return (resolve: (v: unknown) => void) => resolve(resolveValue)
        }
        if (!chain[prop as string]) {
          chain[prop as string] = vi.fn().mockReturnValue(createProxy())
        }
        return chain[prop as string]
      },
    })

  return { proxy: createProxy(), chain }
}

function createMockDrizzle() {
  const selectMock = createChainMock([])
  const deleteMock = createChainMock([])

  const db = {
    select: vi.fn().mockReturnValue(selectMock.proxy),
    delete: vi.fn().mockReturnValue(deleteMock.proxy),
  } as unknown as DrizzleClient

  return { db, deleteMock }
}

describe('LayoutRepo.changeBlockLabel', () => {
  let sqlite: DatabaseSync
  afterEach(() => sqlite.close())

  it('leaves a detector region alone when two parser blocks match it', async () => {
    sqlite = new DatabaseSync(':memory:')
    const client = createNodeSqliteClient(sqlite)
    await applyMigrations(client)
    sqlite.exec('PRAGMA foreign_keys = OFF')
    const db = createDrizzleClient(client)
    const repo = new LayoutRepo(db)
    const bbox = { x: 10, y: 20, width: 80, height: 40 }
    const block = { label: 'text', bbox, order: 1, content: 'A' }
    await db.insert(layouts).values({
      id: 'layout',
      assetId: 'asset',
      model: 'paddle_vl',
      imageWidth: 200,
      imageHeight: 300,
      createdAt: 1,
      blocks: JSON.stringify([block, { ...block, order: 2, content: 'B' }]),
      regions: JSON.stringify([{ category: 'plain_text', bbox, confidence: 0.9 }]),
    })
    const original = (await repo.findByAsset('asset'))!
    const corrected = structuredClone(original)
    corrected.blocks[0]!.label = 'image'
    await expect(repo.changeBlockLabel(original, 0, 'image')).resolves.toEqual(corrected)
    await expect(repo.findByAsset('asset')).resolves.toEqual(corrected)
  })

  it.each([
    ['glm_ocr', 'text', 'formula', 'formula'],
    ['pdf_glm_ocr', 'text', 'title', 'title'],
    ['PP-DocLayoutV4', 'text', 'aside_text', 'aside_text'],
    ['paddle', 'plain_text', 'doc_title', 'title'],
    ['glm_ocr_local', 'plain_text', 'figure_title', 'caption'],
    ['paddle_vl', 'plain_text', 'image', 'figure'],
  ])(
    'persists only the selected %s label and matching region',
    async (model, category, label, next) => {
      sqlite = new DatabaseSync(':memory:')
      const client = createNodeSqliteClient(sqlite)
      await applyMigrations(client)
      sqlite.exec('PRAGMA foreign_keys = OFF')
      const db = createDrizzleClient(client)
      const repo = new LayoutRepo(db)
      const bbox = { x: 10, y: 20, width: 80, height: 40 }
      const block = { label: 'text', content: 'Texto', bbox, order: 3, group_id: 8 }
      const region = { category, bbox, confidence: 0.9 }
      await db.insert(layouts).values({
        id: 'layout',
        assetId: 'asset',
        model,
        imageWidth: 200,
        imageHeight: 300,
        createdAt: 1,
        blocks: JSON.stringify([
          { ...block, page: 1 },
          { ...block, page: 2 },
        ]),
        regions: JSON.stringify([
          { ...region, page: 2, bbox: { ...bbox, x: 11 } },
          { ...region, page: 1 },
          { ...region, page: 2 },
        ]),
      })
      const original = (await repo.findByAsset('asset'))!
      await expect(repo.changeBlockLabel(original, 1, 'free text')).rejects.toThrow()
      await expect(repo.findByAsset('asset')).resolves.toEqual(original)
      const corrected = structuredClone(original)
      corrected.blocks[1]!.label = label
      corrected.regions[2]!.category = next
      await expect(repo.changeBlockLabel(original, 1, label)).resolves.toEqual(corrected)
      await expect(repo.changeBlockLabel(original, 1, 'table')).rejects.toThrow()
      await expect(repo.findByAsset('asset')).resolves.toEqual(corrected)
    }
  )
})

describe('LayoutRepo', () => {
  let db: ReturnType<typeof createMockDrizzle>
  let repo: LayoutRepo

  beforeEach(() => {
    db = createMockDrizzle()
    repo = new LayoutRepo(db.db)
  })

  it('returns null when asset has no stored layout', async () => {
    const selectResult = createChainMock([])
    ;(db.db.select as ReturnType<typeof vi.fn>).mockReturnValue(selectResult.proxy)

    await expect(repo.findByAsset('missing-asset')).resolves.toBeNull()
  })

  it('parses persisted layout JSON into frontend-friendly types', async () => {
    const row = {
      id: 'layout-1',
      assetId: 'asset-1',
      regions: JSON.stringify([
        {
          page: 2,
          image_width: 1200,
          image_height: 1800,
          group_id: 7,
          category: 'title',
          bbox: { x: 10, y: 20, width: 300, height: 80 },
          confidence: 0.98,
        },
      ]),
      blocks: JSON.stringify([
        {
          page: 2,
          image_width: 1200,
          image_height: 1800,
          label: 'plain_text',
          content: 'Hola mundo',
          bbox: { x: 15, y: 40, width: 320, height: 90 },
          order: 4,
          group_id: 7,
        },
      ]),
      model: 'paddle_vl',
      imageWidth: 1200,
      imageHeight: 1800,
      createdAt: 123456,
      sourcePath: null,
      sourceSha256: null,
    }

    const selectResult = createChainMock([row])
    ;(db.db.select as ReturnType<typeof vi.fn>).mockReturnValue(selectResult.proxy)

    const result = await repo.findByAsset('asset-1')

    expect(result).toEqual({
      id: 'layout-1',
      assetId: 'asset-1',
      model: 'paddle_vl',
      imageWidth: 1200,
      imageHeight: 1800,
      createdAt: 123456,
      sourcePath: null,
      sourceSha256: null,
      regions: [
        {
          page: 2,
          imageWidth: 1200,
          imageHeight: 1800,
          groupId: 7,
          category: 'title',
          bbox: { x: 10, y: 20, width: 300, height: 80 },
          confidence: 0.98,
        },
      ],
      blocks: [
        {
          page: 2,
          imageWidth: 1200,
          imageHeight: 1800,
          label: 'plain_text',
          content: 'Hola mundo',
          bbox: { x: 15, y: 40, width: 320, height: 90 },
          order: 4,
          groupId: 7,
        },
      ],
    })
  })

  it('carries the file the layout was computed from', async () => {
    const selectResult = createChainMock([
      {
        id: 'layout-1',
        assetId: 'asset-1',
        regions: '[]',
        blocks: '[]',
        model: 'glm_ocr',
        imageWidth: 30,
        imageHeight: 40,
        createdAt: 5,
        sourcePath: 'assets/item-1/a_v3.jpg',
        sourceSha256: 'ab'.repeat(32),
      },
    ])
    ;(db.db.select as ReturnType<typeof vi.fn>).mockReturnValue(selectResult.proxy)

    const result = await repo.findByAsset('asset-1')

    expect(result?.sourcePath).toBe('assets/item-1/a_v3.jpg')
    expect(result?.sourceSha256).toBe('ab'.repeat(32))
  })

  it('throws a useful error when stored layout JSON is invalid', async () => {
    const selectResult = createChainMock([
      {
        id: 'layout-bad',
        assetId: 'asset-1',
        regions: '{invalid',
        blocks: '[]',
        model: 'paddle_vl',
        imageWidth: 1,
        imageHeight: 1,
        createdAt: 1,
      },
    ])
    ;(db.db.select as ReturnType<typeof vi.fn>).mockReturnValue(selectResult.proxy)

    await expect(repo.findByAsset('asset-1')).rejects.toThrow('Failed to parse layouts.regions')
  })

  it('invalidates the stored layout for an asset', async () => {
    await expect(repo.deleteByAssetId('asset-1')).resolves.toBeUndefined()

    expect(db.db.delete).toHaveBeenCalledTimes(1)
    expect(db.deleteMock.chain['where']).toHaveBeenCalledTimes(1)
  })
})
