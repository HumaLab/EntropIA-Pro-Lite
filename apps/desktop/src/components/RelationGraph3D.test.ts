import { fireEvent, render, screen, within } from '@testing-library/svelte'
import { tick } from 'svelte'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { DEFAULT_GRAPH_SETTINGS } from '$lib/analysis-settings'
import type { GraphViewSnapshot } from '$lib/relation-graph-view-state'
import { prefetchGraphAliases, takeGraphAliases } from '$lib/graph-alias-prefetch'
import RelationGraph3D from './RelationGraph3D.svelte'

type Drawn = { nodes: { id: string }[]; links: { source: string; target: string }[] }
const {
  readRows,
  hasRows,
  readTopology,
  readAliases,
  replace,
  navigate,
  canvas,
  moveCamera,
  drawn,
  save,
  writeFile,
} = vi.hoisted(() => ({
  readRows: vi.fn(),
  hasRows: vi.fn<(collectionId: string) => boolean>(() => false),
  readTopology: vi.fn(),
  drawn: vi.fn<(data: Drawn) => void>(),
  save: vi.fn(),
  writeFile: vi.fn<(path: string, bytes: Uint8Array) => Promise<void>>(async () => {}),
  readAliases: vi.fn(),
  replace: vi.fn<(route: { analysis: { graph: GraphViewSnapshot } }) => void>(),
  navigate: vi.fn(),
  canvas: { select: (_node: { id: string }) => {} },
  moveCamera: vi.fn(),
}))

vi.mock('$lib/graph-passages', () => ({
  readGraphPassages: readRows,
  hasGraphPassages: hasRows,
}))
vi.mock('$lib/graph-topology', () => ({ readGraphTopology: readTopology }))
vi.mock('@tauri-apps/plugin-dialog', () => ({ save }))
vi.mock('@tauri-apps/plugin-fs', () => ({ writeFile }))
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
      let graphData: Drawn = { nodes: [], links: [] }
      const element = document.createElement('canvas')
      const mock = {
        graphData: (value?: typeof graphData) => {
          if (!value) return graphData
          drawn(value)
          graphData = {
            ...value,
            nodes: value.nodes.map((node) => ({ x: 1, y: 2, z: 3, ...node })),
          }
          return renderer
        },
        onNodeClick: (select: typeof canvas.select) => {
          canvas.select = select
          return renderer
        },
        controls: () => ({ target: { x: 0, y: 0, z: 0, set: vi.fn() }, addEventListener: vi.fn() }),
        camera: () => ({
          position: { x: 4, y: 5, z: 6 },
          zoom: 1,
          up: { x: 0, y: 1, z: 0, set: vi.fn() },
          updateProjectionMatrix: vi.fn(),
        }),
        cameraPosition: moveCamera,
        renderer: () => ({
          domElement: element,
          getContext: () => ({ isContextLost: () => true }),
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

// Without an early topology every test follows the path of the full rows alone.
beforeEach(() => {
  hasRows.mockReset().mockReturnValue(false)
  readTopology.mockReset().mockRejectedValue(new Error('no topology'))
})

afterEach(() => {
  void takeGraphAliases('sources')
  vi.useRealTimers()
  vi.clearAllMocks()
})

const settings = {
  ...DEFAULT_GRAPH_SETTINGS,
  structure: {
    ...DEFAULT_GRAPH_SETTINGS.structure,
    minRelationWeight: 2,
  },
}
const props = { collectionId: 'sources', refreshToken: 0, active: true, settings }
const rows = (version: 'old' | 'fresh') => ({
  triples: [
    ...Array.from({ length: 10 }, (_, index) =>
      [0, 1].map((copy) => ({
        id: `${index}-${copy}`,
        subject: 'Alias',
        predicate: `relación ${index}`,
        object: 'Lugar',
        itemId: version,
        assetId: `${version}-asset`,
        evidenceText: `${version} evidence`,
        evidenceStart: 3,
        evidenceEnd: 15,
      }))
    ).flat(),
    {
      id: 'hidden',
      subject: 'Alias',
      predicate: 'oculta',
      object: 'Lugar oculto',
      itemId: version,
      assetId: `${version}-asset`,
      evidenceText: null,
      evidenceStart: null,
      evidenceEnd: null,
    },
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
  expect(snapshot).toMatchObject({
    selection: { kind: 'node', id: 'autora' },
    camera: {
      position: [4, 5, 6],
      target: [0, 0, 0],
    },
  })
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
    ...data.triples[0]!,
    id: 'unrelated',
    object: 'Otro lugar',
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
      ...result.triples[0]!,
      id: 'unrelated',
      object: 'Otro lugar',
      get subject() {
        unrelatedReads++
        return 'Otra autora'
      },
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
    expect(navigate).toHaveBeenLastCalledWith(
      expect.objectContaining({
        itemId: 'fresh',
        assetId: 'fresh-asset',
        itemTitle: 'fresh title',
      })
    )
    view.unmount()
  }

  // The same ordered triples with a new alias have different incident positions.
  readAliases.mockResolvedValue([...aliases, { aliasKey: 'otra autora', canonical: 'Autora' }])
  render(RelationGraph3D, { ...props, snapshot })
  const added = await screen.findByRole('button', { name: 'Otra autora relación 0 Otro lugar' })
  await fireEvent.click(added)
  expect(navigate).toHaveBeenCalledTimes(3)
  expect(navigate).toHaveBeenLastCalledWith(
    expect.objectContaining({
      itemId: 'fresh',
      assetId: 'fresh-asset',
      itemTitle: 'fresh title',
    })
  )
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
  expect(
    within(preview)
      .getAllByRole('listitem')
      .map((row) => row.querySelector('em')?.textContent)
  ).toEqual(Array.from({ length: 8 }, (_, index) => `relación ${index}`))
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
  expect(navigate).toHaveBeenCalledExactlyOnceWith(
    expect.objectContaining({
      itemId: 'fresh',
      itemTitle: 'fresh title',
      assetId: 'fresh-asset',
      occurrenceSession: {
        kind: 'relation',
        index: 0,
        targets: [
          expect.objectContaining({
            itemId: 'fresh',
            assetId: 'fresh-asset',
            evidence: [{ text: 'fresh evidence', start: 3, end: 15 }],
          }),
        ],
      },
    })
  )
})

it.each(['passages', 'liveAliases'] as const)(
  'discards the read-only list on %s failure',
  async (failed) => {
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
      expect(
        await screen.findByText('No se pudo armar el grafo de relaciones.')
      ).toBeInTheDocument()
    } finally {
      warn.mockRestore()
    }
  }
)

it.each([
  { selection: { kind: 'node', id: 'lugar' } },
  { graphId: -1 },
  { structureKey: 'different-structure' },
] satisfies Partial<GraphViewSnapshot>[])(
  'shows no node list on a snapshot miss (%j)',
  async (miss) => {
    const { snapshot } = await mountReturn()
    render(RelationGraph3D, { ...props, snapshot: { ...snapshot, ...miss } })
    await settleRenderer()
    expect(moveCamera).toHaveBeenCalledTimes('selection' in miss ? 1 : 0)
    expect(screen.getByText(pendingNote)).toBeInTheDocument()
    expect(screen.queryAllByRole('region')).toEqual([])
    expect(screen.queryAllByRole('button')).toEqual([])
  }
)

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

it.each([{ refreshToken: 1 }, { collectionId: 'other-sources' }])(
  'discards the preview and ignores superseded reads after changing %j',
  async (change) => {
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
  }
)

const gexfButton = () => screen.queryByRole('button', { name: 'Guardar la red para Gephi (.gexf)' })
const shape = ({ nodes, links }: Drawn) => ({
  nodes: nodes.map(({ id }) => id),
  links: links.map(({ source, target }) => [source, target]),
})
const endpoints = (data: ReturnType<typeof rows>) =>
  data.triples.map(({ subject, predicate, object }) => ({ subject, predicate, object }))
const otherTopology = [0, 1].map(() => ({ subject: 'Otra', predicate: 'p', object: 'Persona' }))

function mountCold(change: Partial<typeof props> = {}) {
  const passages = deferred<ReturnType<typeof rows>>()
  const topology = deferred<ReturnType<typeof endpoints>>()
  const liveAliases = deferred<typeof aliases>()
  readRows.mockReturnValue(passages.promise)
  readTopology.mockReturnValue(topology.promise)
  readAliases.mockReturnValue(liveAliases.promise)
  const view = render(RelationGraph3D, { ...props, ...change })
  return { view, passages, topology, liveAliases }
}

it('draws the topology without controls until the full rows confirm it', async () => {
  const { view, passages, topology, liveAliases } = mountCold()
  expect(readTopology).toHaveBeenCalledExactlyOnceWith('sources')
  topology.resolve(endpoints(rows('fresh')))
  await settleRenderer()
  expect(drawn).not.toHaveBeenCalled()
  liveAliases.resolve(aliases)
  await settleRenderer()
  expect(drawn).toHaveBeenCalledTimes(1)
  expect(shape(drawn.mock.calls[0]![0])).toEqual({
    nodes: ['autora', 'lugar'],
    links: [['autora', 'lugar']],
  })
  expect(view.container.querySelector('.relation-graph__canvas')).not.toHaveClass('is-empty')
  expect(screen.getByText(pendingNote)).toBeInTheDocument()
  canvas.select({ id: 'autora' })
  await tick()
  expect(screen.queryAllByRole('region')).toEqual([])
  expect(screen.queryAllByRole('button')).toEqual([])
  expect(navigate).not.toHaveBeenCalled()

  passages.resolve(rows('fresh'))
  await settleRenderer()
  expect(gexfButton()).toBeInTheDocument()
  expect(screen.queryByText(pendingNote)).not.toBeInTheDocument()
  // Same ordered endpoints: the canvas stays as drawn and evidence is the fresh one.
  expect(drawn).toHaveBeenCalledTimes(1)
  await fireEvent.click(
    within(nodePanel()!).getByRole('button', { name: 'Alias relación 0 Lugar ×2' })
  )
  expect(navigate).toHaveBeenCalledExactlyOnceWith(
    expect.objectContaining({
      itemId: 'fresh',
      assetId: 'fresh-asset',
    })
  )
})

it('replaces a topology that differs from the full rows', async () => {
  const { passages, topology, liveAliases } = mountCold()
  topology.resolve(otherTopology)
  liveAliases.resolve(aliases)
  await settleRenderer()
  expect(shape(drawn.mock.calls[0]![0]).nodes).toEqual(['otra', 'persona'])
  passages.resolve(rows('fresh'))
  await settleRenderer()
  expect(gexfButton()).toBeInTheDocument()
  expect(drawn).toHaveBeenCalledTimes(2)
  expect(shape(drawn.mock.calls[1]![0])).toEqual({
    nodes: ['autora', 'lugar'],
    links: [['autora', 'lugar']],
  })
})

it.each(['topology', 'liveAliases'] as const)(
  'draws only the full rows when %s fails',
  async (failed) => {
    const data = mountCold()
    data[failed].reject(new Error('synthetic read failure'))
    if (failed === 'topology') data.liveAliases.resolve(aliases)
    else data.topology.resolve(otherTopology)
    await settleRenderer()
    expect(drawn).not.toHaveBeenCalled()
    expect(screen.getByText(pendingNote)).toBeInTheDocument()
    data.passages.resolve(rows('fresh'))
    await settleRenderer()
    expect(gexfButton()).toBeInTheDocument()
    expect(drawn).toHaveBeenCalledTimes(1)
    expect(shape(drawn.mock.calls[0]![0]).nodes).toEqual([
      failed === 'topology' ? 'autora' : 'alias',
      'lugar',
    ])
  }
)

it('ignores a topology that arrives after the full rows', async () => {
  const { passages, topology, liveAliases } = mountCold()
  passages.resolve(rows('fresh'))
  liveAliases.resolve(aliases)
  await settleRenderer()
  expect(gexfButton()).toBeInTheDocument()
  topology.resolve(otherTopology)
  await settleRenderer()
  expect(gexfButton()).toBeInTheDocument()
  expect(drawn).toHaveBeenCalledTimes(1)
})

it.each([{ refreshToken: 1 }, { collectionId: 'other-sources' }, { active: false }])(
  'does not draw a topology superseded or hidden by %j',
  async (change) => {
    const { view, topology, liveAliases } = mountCold()
    await settleRenderer()
    readTopology.mockReturnValue(new Promise(() => {}))
    await view.rerender(change)
    topology.resolve(otherTopology)
    liveAliases.resolve(aliases)
    await settleRenderer()
    expect(drawn).not.toHaveBeenCalled()
    view.unmount()
  }
)

it('reads no topology when the previous graph is reused', async () => {
  const { snapshot } = await mountReturn()
  readTopology.mockClear()
  render(RelationGraph3D, { ...props, snapshot })
  await settleRenderer()
  expect(nodePanel()).toBeInTheDocument()
  expect(readTopology).not.toHaveBeenCalled()
})

it('saves the confirmed graph even if an unconfirmed one is drawn meanwhile', async () => {
  const first = mountCold()
  first.passages.resolve(rows('fresh'))
  first.liveAliases.resolve(aliases)
  await settleRenderer()
  const path = deferred<string>()
  save.mockReturnValue(path.promise)
  await fireEvent.click(gexfButton()!)
  readRows.mockReturnValue(new Promise(() => {}))
  readTopology.mockResolvedValue(otherTopology)
  await first.view.rerender({ refreshToken: 1 })
  await settleRenderer()
  expect(shape(drawn.mock.calls.at(-1)![0]).nodes).toEqual(['otra', 'persona'])
  expect(gexfButton()).not.toBeInTheDocument()
  path.resolve('red.gexf')
  await vi.waitFor(() => expect(writeFile).toHaveBeenCalledTimes(1))
  const written = new TextDecoder().decode(writeFile.mock.calls[0]![1])
  expect(written).toContain('Autora')
  expect(written).not.toContain('Persona')
})

it('stays without controls when the full read fails after the early drawing', async () => {
  const warn = vi.spyOn(console, 'warn').mockImplementation(() => {})
  const { view, passages, topology, liveAliases } = mountCold()
  topology.resolve(otherTopology)
  liveAliases.resolve(aliases)
  await settleRenderer()
  expect(drawn).toHaveBeenCalledTimes(1)
  passages.reject(new Error('synthetic read failure'))
  await settleRenderer()
  expect(screen.queryAllByRole('button')).toEqual([])
  expect(view.container.querySelector('.relation-graph__canvas')).toHaveClass('is-empty')
  warn.mockRestore()
})

it('never lets late reads of the previous collection touch the current one', async () => {
  const first = mountCold()
  await settleRenderer()
  const data = rows('fresh')
  data.triples = data.triples.map((row) => ({ ...row, object: 'Destino' }))
  const passages = deferred<ReturnType<typeof rows>>()
  readTopology.mockResolvedValue(endpoints(data))
  readRows.mockReturnValue(passages.promise)
  readAliases.mockResolvedValue(aliases)
  await first.view.rerender({ collectionId: 'switched' })
  await settleRenderer()
  first.topology.resolve(otherTopology)
  first.liveAliases.resolve(aliases)
  first.passages.resolve(rows('fresh'))
  await settleRenderer()
  expect(gexfButton()).not.toBeInTheDocument()
  passages.resolve(data)
  await settleRenderer()
  expect(gexfButton()).toBeInTheDocument()
  expect(drawn).toHaveBeenCalledTimes(1)
  expect(shape(drawn.mock.calls[0]![0]).nodes).toEqual(['autora', 'destino'])
})

/** The aliases the analysis panel read before the graph tab opened. */
async function mountWithEarlyAliases(early: typeof aliases) {
  readAliases.mockResolvedValueOnce(early)
  await prefetchGraphAliases('sources')
  const data = mountCold()
  data.topology.resolve(endpoints(rows('fresh')))
  await settleRenderer()
  return data
}

it('draws with the early aliases while the live ones wait, and enables controls only after both reads', async () => {
  const { passages, liveAliases } = await mountWithEarlyAliases(aliases)
  expect(drawn).toHaveBeenCalledTimes(1)
  expect(shape(drawn.mock.calls[0]![0]).nodes).toEqual(['autora', 'lugar'])
  expect(screen.getByText(pendingNote)).toBeInTheDocument()
  expect(screen.queryAllByRole('button')).toEqual([])
  passages.resolve(rows('fresh'))
  await settleRenderer()
  expect(screen.getByText(pendingNote)).toBeInTheDocument()
  expect(screen.queryAllByRole('button')).toEqual([])
  liveAliases.resolve([...aliases])
  await settleRenderer()
  expect(gexfButton()).toBeInTheDocument()
  expect(readAliases).toHaveBeenCalledTimes(2)
  expect(drawn).toHaveBeenCalledTimes(1)
})

it('ends with the graph of the live aliases when the early ones differ', async () => {
  const { passages, liveAliases } = await mountWithEarlyAliases([
    { aliasKey: 'alias', canonical: 'Anterior' },
  ])
  expect(shape(drawn.mock.calls[0]![0]).nodes).toEqual(['anterior', 'lugar'])
  passages.resolve(rows('fresh'))
  liveAliases.resolve(aliases)
  await settleRenderer()
  expect(gexfButton()).toBeInTheDocument()
  expect(drawn).toHaveBeenCalledTimes(2)
  expect(shape(drawn.mock.calls[1]![0]).nodes).toEqual(['autora', 'lugar'])
  canvas.select({ id: 'autora' })
  expect(await screen.findByRole('region', { name: 'Autora' })).toBeInTheDocument()
})

it('builds the graph without aliases when the live read fails after an early drawing', async () => {
  const { passages, liveAliases } = await mountWithEarlyAliases(aliases)
  expect(drawn).toHaveBeenCalledTimes(1)
  passages.resolve(rows('fresh'))
  liveAliases.reject(new Error('synthetic read failure'))
  await settleRenderer()
  expect(gexfButton()).toBeInTheDocument()
  expect(shape(drawn.mock.calls.at(-1)![0]).nodes).toEqual(['alias', 'lugar'])
})

it('waits for the live aliases when the early read failed', async () => {
  readAliases.mockRejectedValueOnce(new Error('synthetic read failure'))
  await prefetchGraphAliases('sources')
  const { topology, liveAliases } = mountCold()
  topology.resolve(endpoints(rows('fresh')))
  await settleRenderer()
  expect(drawn).not.toHaveBeenCalled()
  liveAliases.resolve(aliases)
  await settleRenderer()
  expect(shape(drawn.mock.calls[0]![0]).nodes).toEqual(['autora', 'lugar'])
  expect(screen.queryAllByRole('button')).toEqual([])
})

it('keeps the saved selection when an outdated early alias list renames its node', async () => {
  const { snapshot, passages, liveAliases } = await mountReturn()
  readAliases.mockResolvedValueOnce([{ aliasKey: 'alias', canonical: 'Anterior' }])
  await prefetchGraphAliases('sources')
  readTopology.mockResolvedValue(endpoints(rows('fresh')))
  drawn.mockClear()
  // The graph of the snapshot is no longer in memory.
  render(RelationGraph3D, { ...props, snapshot: { ...snapshot, graphId: -1 } })
  await settleRenderer()
  liveAliases.resolve(aliases)
  passages.resolve(rows('fresh'))
  await settleRenderer()
  expect(gexfButton()).toBeInTheDocument()
  expect(nodePanel()).toBeInTheDocument()
  expect(drawn.mock.calls.map(([data]) => shape(data).nodes)).toEqual([['autora', 'lugar']])
  // Set aside, not kept for a later drawing.
  expect(takeGraphAliases('sources')).toBeUndefined()
})

it('never draws with the early aliases of another collection', async () => {
  readAliases.mockResolvedValueOnce([{ aliasKey: 'alias', canonical: 'Ajena' }])
  await prefetchGraphAliases('other-sources')
  const { topology, liveAliases } = mountCold()
  topology.resolve(endpoints(rows('fresh')))
  await settleRenderer()
  expect(drawn).not.toHaveBeenCalled()
  liveAliases.resolve(aliases)
  await settleRenderer()
  expect(drawn).toHaveBeenCalledTimes(1)
  expect(shape(drawn.mock.calls[0]![0]).nodes).toEqual(['autora', 'lugar'])
  void takeGraphAliases('other-sources')
})

it.each(['early', 'live'] as const)(
  'ends with the live aliases when the graph opens during the early read (%s first)',
  async (first) => {
    const early = deferred<typeof aliases>()
    readAliases.mockReturnValueOnce(early.promise)
    void prefetchGraphAliases('sources')
    const { passages, topology, liveAliases } = mountCold()
    topology.resolve(endpoints(rows('fresh')))
    passages.resolve(rows('fresh'))
    await settleRenderer()
    expect(drawn).not.toHaveBeenCalled()
    const outdated = [{ aliasKey: 'alias', canonical: 'Anterior' }]
    if (first === 'early') {
      early.resolve(outdated)
      await settleRenderer()
      expect(shape(drawn.mock.calls[0]![0]).nodes).toEqual(['anterior', 'lugar'])
    }
    expect(screen.queryAllByRole('button')).toEqual([])
    liveAliases.resolve(aliases)
    await settleRenderer()
    expect(gexfButton()).toBeInTheDocument()
    early.resolve(outdated)
    await settleRenderer()
    expect(gexfButton()).toBeInTheDocument()
    expect(drawn).toHaveBeenCalledTimes(first === 'early' ? 2 : 1)
    expect(shape(drawn.mock.calls.at(-1)![0]).nodes).toEqual(['autora', 'lugar'])
  }
)

it('keeps controls and the node panel off when the live aliases fail before the full rows', async () => {
  const { passages, liveAliases } = await mountWithEarlyAliases(aliases)
  canvas.select({ id: 'autora' })
  liveAliases.reject(new Error('synthetic read failure'))
  await settleRenderer()
  expect(screen.getByText(pendingNote)).toBeInTheDocument()
  expect(screen.queryAllByRole('button')).toEqual([])
  expect(screen.queryAllByRole('region')).toEqual([])
  passages.resolve(rows('fresh'))
  await settleRenderer()
  expect(gexfButton()).toBeInTheDocument()
  expect(screen.queryAllByRole('region')).toEqual([])
})

it('draws once, from the full rows, when the passages are already at hand', async () => {
  hasRows.mockImplementation((id) => id === 'sources')
  readAliases.mockResolvedValueOnce([{ aliasKey: 'alias', canonical: 'Anterior' }])
  await prefetchGraphAliases('sources')
  const { passages, topology, liveAliases } = mountCold()
  topology.resolve(otherTopology)
  liveAliases.resolve(aliases)
  await settleRenderer()
  expect(readTopology).not.toHaveBeenCalled()
  expect(drawn).not.toHaveBeenCalled()
  expect(screen.queryAllByRole('button')).toEqual([])
  // Set aside, not kept for a later drawing.
  expect(takeGraphAliases('sources')).toBeUndefined()
  passages.resolve(rows('fresh'))
  await settleRenderer()
  expect(gexfButton()).toBeInTheDocument()
  expect(drawn.mock.calls.map(([data]) => shape(data).nodes)).toEqual([['autora', 'lugar']])
})

it('still draws early while the passages are only on their way', async () => {
  const { passages, topology, liveAliases } = mountCold()
  expect(hasRows).toHaveBeenCalledWith('sources')
  topology.resolve(endpoints(rows('fresh')))
  liveAliases.resolve(aliases)
  await settleRenderer()
  expect(drawn).toHaveBeenCalledTimes(1)
  expect(screen.queryAllByRole('button')).toEqual([])
  passages.resolve(rows('fresh'))
  await settleRenderer()
  expect(gexfButton()).toBeInTheDocument()
  expect(drawn).toHaveBeenCalledTimes(1)
})
