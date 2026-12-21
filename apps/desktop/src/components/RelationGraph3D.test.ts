import { fireEvent, render, screen, within } from '@testing-library/svelte'
import { tick } from 'svelte'
import { afterEach, expect, it, vi } from 'vitest'
import { DEFAULT_GRAPH_SETTINGS } from '$lib/analysis-settings'
import type { GraphViewSnapshot } from '$lib/relation-graph-view-state'
import RelationGraph3D from './RelationGraph3D.svelte'

const { readRows, readAliases, replace, navigate, canvas, moveCamera } = vi.hoisted(() => ({
  readRows: vi.fn(),
  readAliases: vi.fn(),
  replace: vi.fn<(route: { analysis: { graph: GraphViewSnapshot } }) => void>(),
  navigate: vi.fn(),
  canvas: { select: (_node: { id: string }) => {} },
  moveCamera: vi.fn(),
}))

vi.mock('$lib/graph-passages', () => ({ readGraphPassages: readRows }))
vi.mock('$lib/db', () => ({
  getStore: () => ({
    entityAliases: { list: readAliases },
  }),
}))
vi.mock('$lib/pane-context', () => ({
  getNavigation: () => ({
    current: { name: 'collection', id: 'sources', collectionName: 'Fuentes' },
    replace,
    navigate,
  }),
}))
vi.mock('$lib/route-loader', () => ({ loadRouteView: async () => {} }))
vi.mock('3d-force-graph', () => ({
  default: class {
    constructor() {
      let graphData: { nodes: { id: string }[] } = { nodes: [] }
      const element = document.createElement('canvas')
      const mock = {
        graphData: (value?: typeof graphData) => {
          if (!value) return graphData
          graphData = { ...value, nodes: value.nodes.map((node) => ({ x: 1, y: 2, z: 3, ...node })) }
          return renderer
        },
        onNodeClick: (select: typeof canvas.select) => { canvas.select = select; return renderer },
        controls: () => ({ target: { x: 0, y: 0, z: 0, set: vi.fn() }, addEventListener: vi.fn() }),
        camera: () => ({
          position: { x: 4, y: 5, z: 6 }, zoom: 1,
          up: { x: 0, y: 1, z: 0, set: vi.fn() }, updateProjectionMatrix: vi.fn(),
        }),
        cameraPosition: moveCamera,
        renderer: () => ({
          domElement: element, getContext: () => ({ isContextLost: () => true }),
        }),
      }
      // The other fluent setters only configure the mocked renderer.
      const renderer: typeof mock = new Proxy(mock, {
        get: (target, key) => Reflect.get(target, key) ?? (() => renderer),
      })
      return renderer
    }
  },
}))

afterEach(() => {
  vi.useRealTimers()
  vi.clearAllMocks()
})

const settings = { ...DEFAULT_GRAPH_SETTINGS, structure: {
  ...DEFAULT_GRAPH_SETTINGS.structure, minRelationWeight: 2,
} }
const props = { collectionId: 'sources', refreshToken: 0, active: true, settings }
const rows = (version: 'old' | 'fresh') => ({
  triples: [
    ...Array.from({ length: 10 }, (_, index) => [0, 1].map((copy) => ({
      id: `${index}-${copy}`,
      subject: 'Alias', predicate: `relación ${index}`, object: 'Lugar',
      itemId: version, assetId: `${version}-asset`, evidenceText: `${version} evidence`,
      evidenceStart: 3, evidenceEnd: 15,
    }))).flat(),
    { id: 'hidden', subject: 'Alias', predicate: 'oculta', object: 'Lugar oculto',
      itemId: version, assetId: `${version}-asset`, evidenceText: null,
      evidenceStart: null, evidenceEnd: null },
  ],
  entities: [],
  items: [{ id: version, title: `${version} title` }],
})
const aliases = [{ aliasKey: 'alias', canonical: 'Autora' }]
const pendingNote = 'Armando el grafo…'
const nodePanel = () => screen.queryByRole('region', { name: 'Autora' })

function deferred<T>() {
  let resolve!: (value: T) => void
  let reject!: (error: Error) => void
  const promise = new Promise<T>((accept, fail) => {
    resolve = accept
    reject = fail
  })
  return { promise, resolve, reject }
}

async function mountReturn(initial = rows('old')) {
  readRows.mockResolvedValue(initial)
  readAliases.mockResolvedValue(aliases)
  const original = render(RelationGraph3D, props)
  await screen.findByRole('button', { name: 'Guardar la red para Gephi (.gexf)' })
  canvas.select({ id: 'autora' })
  const panel = await screen.findByRole('region', { name: 'Autora' })
  expect(within(panel).getAllByRole('listitem')).toHaveLength(11)
  await fireEvent.click(within(panel).getByRole('button', { name: 'Alias relación 0 Lugar ×2' }))
  const snapshot = replace.mock.calls.at(-1)![0].analysis.graph
  expect(snapshot).toMatchObject({ selection: { kind: 'node', id: 'autora' }, camera: {
    position: [4, 5, 6], target: [0, 0, 0],
  } })
  original.unmount()
  replace.mockClear()
  navigate.mockClear()
  moveCamera.mockClear()

  const passages = deferred<ReturnType<typeof rows>>()
  const liveAliases = deferred<typeof aliases>()
  readRows.mockReturnValue(passages.promise)
  readAliases.mockReturnValue(liveAliases.promise)
  return { snapshot, passages, liveAliases }
}

async function settleRenderer() {
  await vi.dynamicImportSettled()
  await tick()
}

it('scans unrelated triples only once when enabling node passages', async () => {
  const data = rows('fresh')
  let reads = 0
  data.triples.push({
    ...data.triples[0]!, id: 'unrelated', object: 'Otro lugar',
    get subject() {
      reads++
      return 'Otra autora'
    },
  })
  readRows.mockResolvedValue(data)
  readAliases.mockResolvedValue(aliases)
  render(RelationGraph3D, props)
  await screen.findByRole('button', { name: 'Guardar la red para Gephi (.gexf)' })
  reads = 0
  canvas.select({ id: 'autora' })
  const panel = await screen.findByRole('region', { name: 'Autora' })
  expect(within(panel).getAllByRole('listitem')).toHaveLength(11)
  expect(reads).toBe(1)
})

it('reads unrelated endpoints only for topology validation on consecutive returns', async () => {
  let unrelatedReads = 0
  function data(version: 'old' | 'fresh') {
    const result = rows(version)
    result.triples.splice(1, 0, {
      ...result.triples[0]!, id: 'unrelated', object: 'Otro lugar',
      get subject() { unrelatedReads++; return 'Otra autora' },
    })
    return result
  }
  const { snapshot, passages, liveAliases } = await mountReturn(data('old'))
  const fresh = data('fresh')
  passages.resolve(fresh)
  liveAliases.resolve(aliases)
  for (let turn = 0; turn < 2; turn++) {
    unrelatedReads = 0
    const view = render(RelationGraph3D, { ...props, snapshot })
    const relation = await screen.findByRole('button', { name: 'Alias relación 0 Lugar ×2' })
    expect(unrelatedReads).toBe(1)
    await fireEvent.click(relation)
    expect(navigate).toHaveBeenCalledTimes(turn + 1)
    expect(navigate).toHaveBeenLastCalledWith(expect.objectContaining({
      itemId: 'fresh', assetId: 'fresh-asset', itemTitle: 'fresh title',
    }))
    view.unmount()
  }

  // The same ordered triples with a new alias have different incident positions.
  readAliases.mockResolvedValue([...aliases, { aliasKey: 'otra autora', canonical: 'Autora' }])
  render(RelationGraph3D, { ...props, snapshot })
  const added = await screen.findByRole('button', { name: 'Otra autora relación 0 Otro lugar' })
  await fireEvent.click(added)
  expect(navigate).toHaveBeenCalledTimes(3)
  expect(navigate).toHaveBeenLastCalledWith(expect.objectContaining({
    itemId: 'fresh', assetId: 'fresh-asset', itemTitle: 'fresh title',
  }))
})

it('shows a bounded, ordered node list before enabling controls from fresh same-topology data', async () => {
  const { snapshot, passages, liveAliases } = await mountReturn()
  vi.useFakeTimers({ toFake: ['performance'] })
  const started = performance.now()
  render(RelationGraph3D, { ...props, snapshot })
  await settleRenderer()
  expect(moveCamera).toHaveBeenCalledExactlyOnceWith({ x: 4, y: 5, z: 6 }, { x: 0, y: 0, z: 0 }, 0)
  expect(screen.getByText(pendingNote)).toBeInTheDocument()
  const preview = screen.getByRole('region', { name: 'Autora' })
  expect(preview).toHaveAttribute('aria-busy', 'true')
  expect(within(preview).getAllByRole('listitem').map((row) => row.querySelector('em')?.textContent))
    .toEqual(Array.from({ length: 8 }, (_, index) => `relación ${index}`))
  await fireEvent.click(within(preview).getByText('relación 0'))
  expect(screen.queryAllByRole('button')).toEqual([])
  expect(replace).not.toHaveBeenCalled()
  expect(navigate).not.toHaveBeenCalled()
  const listAvailableAt = performance.now() - started

  vi.advanceTimersByTime(800)
  passages.resolve(rows('fresh'))
  await tick()
  expect(screen.queryAllByRole('button')).toEqual([])
  liveAliases.resolve(aliases)
  await settleRenderer()
  const panel = screen.getByRole('region', { name: 'Autora' })
  const relation = within(panel).getByRole('button', { name: 'Alias relación 0 Lugar ×2' })
  expect(relation).toBeEnabled()
  const actionsReadyAt = performance.now() - started
  expect({ listAvailableAt, actionsReadyAt }).toEqual({ listAvailableAt: 0, actionsReadyAt: 800 })
  expect(screen.queryByText(pendingNote)).not.toBeInTheDocument()
  expect(within(panel).getAllByRole('listitem')).toHaveLength(11)
  expect(moveCamera).toHaveBeenCalledTimes(1)
  await fireEvent.click(relation)
  expect(navigate).toHaveBeenCalledExactlyOnceWith(expect.objectContaining({
    itemId: 'fresh', itemTitle: 'fresh title', assetId: 'fresh-asset',
    occurrenceSession: { kind: 'relation', index: 0, targets: [expect.objectContaining({
      itemId: 'fresh', assetId: 'fresh-asset', evidence: [{ text: 'fresh evidence', start: 3, end: 15 }],
    })] },
  }))
})

it.each(['passages', 'liveAliases'] as const)('discards the read-only list on %s failure', async (failed) => {
  const data = await mountReturn()
  const warn = vi.spyOn(console, 'warn').mockImplementation(() => {})
  try {
    render(RelationGraph3D, { ...props, snapshot: data.snapshot })
    await settleRenderer()
    expect(nodePanel()).toBeInTheDocument()
    data[failed].reject(new Error('synthetic read failure'))
    await settleRenderer()
    expect(nodePanel()).not.toBeInTheDocument()
    expect(screen.queryAllByRole('button')).toEqual([])
    expect(replace).not.toHaveBeenCalled()
    expect(navigate).not.toHaveBeenCalled()
    if (failed === 'liveAliases') data.passages.resolve(rows('fresh'))
    else data.liveAliases.resolve(aliases)
    expect(await screen.findByText('No se pudo armar el grafo de relaciones.')).toBeInTheDocument()
  } finally {
    warn.mockRestore()
  }
})

it.each([
  { selection: { kind: 'node', id: 'lugar' } },
  { graphId: -1 },
  { structureKey: 'different-structure' },
] satisfies Partial<GraphViewSnapshot>[])('shows no node list on a snapshot miss (%j)', async (miss) => {
  const { snapshot } = await mountReturn()
  render(RelationGraph3D, { ...props, snapshot: { ...snapshot, ...miss } })
  await settleRenderer()
  expect(moveCamera).toHaveBeenCalledTimes('selection' in miss ? 1 : 0)
  expect(screen.getByText(pendingNote)).toBeInTheDocument()
  expect(screen.queryAllByRole('region')).toEqual([])
  expect(screen.queryAllByRole('button')).toEqual([])
})

it('discards a preview on selection change, even when the original node is selected again', async () => {
  const { snapshot } = await mountReturn()
  render(RelationGraph3D, { ...props, snapshot })
  await settleRenderer()
  expect(nodePanel()).toBeInTheDocument()
  canvas.select({ id: 'lugar' })
  await tick()
  expect(screen.queryAllByRole('region')).toEqual([])
  canvas.select({ id: 'autora' })
  await tick()
  expect(nodePanel()).not.toBeInTheDocument()
  expect(screen.queryAllByRole('button')).toEqual([])
})

it.each([
  { refreshToken: 1 },
  { collectionId: 'other-sources' },
])('discards the preview and ignores superseded reads after changing %j', async (change) => {
  const { snapshot, passages, liveAliases } = await mountReturn()
  const view = render(RelationGraph3D, { ...props, snapshot })
  await settleRenderer()
  expect(nodePanel()).toBeInTheDocument()
  const currentPassages = deferred<ReturnType<typeof rows>>()
  const currentAliases = deferred<typeof aliases>()
  readRows.mockReturnValue(currentPassages.promise)
  readAliases.mockReturnValue(currentAliases.promise)
  await view.rerender(change)
  await settleRenderer()
  passages.resolve(rows('fresh'))
  liveAliases.resolve(aliases)
  await settleRenderer()
  expect(screen.getByText(pendingNote)).toBeInTheDocument()
  expect(nodePanel()).not.toBeInTheDocument()
  expect(screen.queryAllByRole('button')).toEqual([])
  expect(navigate).not.toHaveBeenCalled()
  currentPassages.resolve(rows('fresh'))
  currentAliases.resolve(aliases)
  await settleRenderer()
  expect(screen.queryByText(pendingNote)).not.toBeInTheDocument()
})
