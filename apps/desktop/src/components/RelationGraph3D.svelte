<script lang="ts">
  import { fromAction } from 'svelte/attachments'
  /**
   * The collection's relations as a 3D graph (T-46). The renderer (three.js,
   * ~1 MB) loads only the first time the tab is shown, and the graph is built
   * from the triples the batch already extracted; nothing new is computed.
   *
   * Structure settings rebuild the graph from the triples already loaded (no
   * query); render settings are applied to the live instance. Opening a
   * passage saves a snapshot (camera, node positions, selection) on the
   * collection's history entry so «Volver» brings this view back as it was.
   */
  import { onDestroy, untrack } from 'svelte'
  import { ActionIcon, IconButton, tooltip } from '@entropia/ui'
  import type { TripleRepo } from '@entropia/store'
  import { getStore } from '$lib/db'
  import { takeGraphAliases } from '$lib/graph-alias-prefetch'
  import { hasGraphPassages, readGraphPassages } from '$lib/graph-passages'
  import { readGraphTopology } from '$lib/graph-topology'
  import { loadGraphRenderer } from '$lib/graph-renderer'
  import { identityEntityAliasResolver, type EntityAliasResolver } from '$lib/entity-aliases'
  import {
    collectionEntityIndex,
    collectionGraph,
    indexGraphEntities,
    previewGraph,
    rememberNodeList,
    takeNodeList,
  } from '$lib/collection-graph'
  import { loadRouteView } from '$lib/route-loader'
  import { locale, t, type I18nKey } from '$lib/i18n'
  import { getNavigation } from '$lib/pane-context'
  import {
    linkLabelText,
    splitRelations,
    key as nameKey,
    type NodeRelation,
    type GraphLink,
    type GraphNode,
    type RelationGraph,
  } from '$lib/relation-graph'
  import { graphStructureKey, type GraphSettings } from '$lib/analysis-settings'
  import { layoutConfig } from '$lib/graph-layouts'
  import {
    prepareNode,
    buildRelationTargets,
    type OccurrenceContext,
    type OccurrenceTarget,
  } from '$lib/relation-occurrences'
  import {
    isUsableCamera,
    linkTouchesSelection,
    resolveSelection,
    seedNodePositions,
    type GraphCamera,
    type GraphSelection,
    type GraphViewSnapshot,
    type ResolvedSelection,
    type Vec3,
  } from '$lib/relation-graph-view-state'
  import { relationGraphToGexf } from '$lib/relation-graph-gexf'
  import { save } from '@tauri-apps/plugin-dialog'
  import { writeFile } from '@tauri-apps/plugin-fs'
  import type { ForceGraph3DInstance } from '3d-force-graph'

  let {
    collectionId,
    active,
    refreshToken,
    settings,
    snapshot = null,
  }: {
    collectionId: string
    active: boolean
    refreshToken: number
    settings: GraphSettings
    /** Saved when the user left for a passage; consumed by the first build. */
    snapshot?: GraphViewSnapshot | null
  } = $props()

  const currentLocale = locale
  let status = $state<'idle' | 'loading' | 'preview' | 'ready' | 'error'>('idle')
  let graph = $state<RelationGraph | null>(null)
  let graphId: number | undefined
  let container: HTMLDivElement | undefined = $state()
  type ForceGraph3DConstructor = (typeof import('3d-force-graph'))['default']
  let instance: ForceGraph3DInstance | null = null
  /** Kept from the first load so a lost WebGL context can be rebuilt. */
  let ForceGraph: ForceGraph3DConstructor | null = null
  let observer: ResizeObserver | null = null
  /** The render loop (drawing and layout ticks) stops while the view is hidden. */
  let paused = false
  let loadedFor = ''
  let builtStructureKey = ''
  // a snapshot only restores the first build
  // svelte-ignore state_referenced_locally
  let pendingSnapshot: GraphViewSnapshot | null = snapshot
  const requestKey = $derived(`${collectionId}:${refreshToken}`)
  let nodePreview = $state.raw<
    | (NonNullable<ReturnType<typeof takeNodeList>> & {
        requestKey: string
        structureKey: string
      })
    | undefined
  >()
  let appliedPhysics = ''
  const navigation = getNavigation()

  // What a click needs, kept from the last load: the raw rows (with their
  // item and asset, so a click can reach the passage), document titles, and
  // the entity type each name was tagged with (first one wins).
  type PassageRows = Awaited<ReturnType<TripleRepo['findGraphPassages']>>
  let tripleRows = $state.raw<PassageRows['triples']>([])
  let entityRows = $state.raw<PassageRows['entities']>([])
  let titles = new Map<string, string>()
  let entityIndex = $state.raw(indexGraphEntities([], identityEntityAliasResolver))
  const types = $derived(entityIndex.types)
  let selected = $state<ResolvedSelection | null>(null)
  /** Entities the user asked to see whole, past the caps (view state). */
  let expanded = $state<string[]>([])
  /**
   * Read-time canonicalization of triple endpoints and NER rows (entity
   * aliases, T2): alias forms group into the canonical node. Loading never
   * throws — on failure every name resolves to itself and the graph builds
   * exactly as before.
   */
  let resolveAlias: EntityAliasResolver = $state(identityEntityAliasResolver)
  /** The detail panel starts at half the view and can take all of it. */
  let panelWide = $state(false)

  /** The graph's identity: structure settings plus the expanded entities. */
  function viewKey(ids: readonly string[] = expanded): string {
    return `${graphStructureKey(settings)}|${[...ids].sort().join(',')}`
  }

  function toggleExpanded(id: string) {
    expanded = expanded.includes(id) ? expanded.filter((other) => other !== id) : [...expanded, id]
  }
  const nodeDetail = $derived(
    status === 'ready' && selected?.kind === 'node' && graph
      ? prepareNode(
          selected.node.id,
          selected.node.label,
          entityRows,
          tripleRows,
          occurrenceContext,
          resolveAlias,
          entityIndex.keys,
          graphId === undefined ? undefined : { collectionId, graphId }
        )
      : null
  )
  const nodeRelations = $derived(
    nodeDetail && graph
      ? splitRelations(nodeDetail.relations, graph, resolveAlias)
      : { shown: [], hidden: [] }
  )

  function typeLabel(type: string): string {
    return t(`item.entityType.${type}` as I18nKey)
  }

  /** Text labels as elements: the library would render a string as HTML, and
   *  these strings come from the documents. */
  function label(text: string): HTMLElement {
    const el = document.createElement('span')
    el.textContent = text
    return el
  }

  function token(name: string, fallback: string): string {
    if (!container) return fallback
    return getComputedStyle(container).getPropertyValue(name).trim() || fallback
  }

  const endpointId = (end: unknown): string =>
    typeof end === 'object' && end !== null ? (end as GraphNode).id : String(end)

  function select(current: GraphSelection | null) {
    if (current?.kind !== 'node' || nodePreview?.nodeId !== current.id) nodePreview = undefined
    selected = graph ? resolveSelection(graph, current) : null
  }

  function nodeLabel(id: string): string {
    return graph?.nodes.find((node) => node.id === id)?.label ?? id
  }

  function selectionHeading(current: ResolvedSelection): string {
    return current.kind === 'node'
      ? current.node.label
      : `${nodeLabel(current.link.source)} → ${nodeLabel(current.link.target)}`
  }

  function selection(): GraphSelection | null {
    if (selected?.kind === 'node') return { kind: 'node', id: selected.node.id }
    if (selected?.kind === 'link') {
      return { kind: 'link', source: selected.link.source, target: selected.link.target }
    }
    return null
  }

  // ── Snapshot ─────────────────────────────────────────────────────────────
  type OrbitControls = {
    target: { x: number; y: number; z: number; set: (...v: number[]) => void }
    update?: () => void
    autoRotate?: boolean
  }

  function captureSnapshot(): GraphViewSnapshot | null {
    if (!instance || !graph) return null
    const positions: Record<string, Vec3> = {}
    for (const node of instance.graphData().nodes as Array<
      GraphNode & Partial<Record<'x' | 'y' | 'z', number>>
    >) {
      if (node.x === undefined || node.y === undefined || node.z === undefined) return null
      positions[node.id] = [node.x, node.y, node.z]
    }
    const camera = readCamera()
    return {
      graphId,
      structureKey: builtStructureKey,
      positions,
      // A broken camera must not come back with «Volver»: the view is framed anew.
      camera: camera && isUsableCamera(camera) ? camera : null,
      selection: selection(),
      expanded: [...expanded],
    }
  }

  function readCamera(): GraphCamera | null {
    if (!instance) return null
    const camera = instance.camera() as unknown as {
      position: { x: number; y: number; z: number }
      up: { x: number; y: number; z: number }
      zoom: number
    }
    const controls = instance.controls() as unknown as OrbitControls
    return {
      position: [camera.position.x, camera.position.y, camera.position.z],
      target: [controls.target.x, controls.target.y, controls.target.z],
      up: [camera.up.x, camera.up.y, camera.up.z],
      zoom: camera.zoom,
    }
  }

  function restoreCamera(saved: GraphCamera) {
    if (!instance) return
    const camera = instance.camera() as unknown as {
      up: { set: (...v: number[]) => void }
      zoom: number
      updateProjectionMatrix: () => void
    }
    const controls = instance.controls() as unknown as OrbitControls
    camera.up.set(...saved.up)
    camera.zoom = saved.zoom
    camera.updateProjectionMatrix()
    controls.target.set(...saved.target)
    const [x, y, z] = saved.position
    instance.cameraPosition(
      { x, y, z },
      { x: saved.target[0], y: saved.target[1], z: saved.target[2] },
      0
    )
    controls.update?.()
  }

  // ── Opening passages ─────────────────────────────────────────────────────
  function occurrenceContext(itemId: string): OccurrenceContext {
    const current = navigation.current
    return {
      collectionId,
      collectionName: current.name === 'collection' ? current.collectionName : '',
      itemTitle: titles.get(itemId) ?? '',
    }
  }

  function relationTargets(
    subject: string,
    object: string,
    predicate?: string
  ): OccurrenceTarget[] {
    const rows = predicate
      ? tripleRows.filter((row) => nameKey(row.predicate) === nameKey(predicate))
      : tripleRows
    return buildRelationTargets(subject, object, rows, occurrenceContext, resolveAlias)
  }

  function openOccurrences(kind: 'entity' | 'relation', targets: OccurrenceTarget[]) {
    const first = targets[0]
    if (!first) return
    const current = navigation.current
    if (status !== 'ready' || current.name !== 'collection' || current.id !== collectionId) return
    const snapshot = captureSnapshot()
    if (snapshot?.selection?.kind === 'node') {
      rememberNodeList(collectionId, snapshot.graphId, snapshot.selection.id, nodeRelations.shown)
    }
    navigation.replace({ ...current, analysis: { tab: 'graph', graph: snapshot } })
    navigation.navigate({
      name: 'item',
      collectionId: first.collectionId,
      collectionName: first.collectionName,
      itemId: first.itemId,
      itemTitle: first.itemTitle,
      assetId: first.assetId,
      occurrenceSession: { kind, targets, index: 0 },
    })
  }

  // ── Saving for Gephi ─────────────────────────────────────────────────────
  let exportFailed = $state(false)

  /** Writes the graph as drawn (filters and caps included) to a GEXF file. */
  async function exportGexf() {
    if (status !== 'ready' || !graph) return
    // Kept from the click: a refresh behind the dialog may draw an unconfirmed graph.
    const [confirmed, confirmedTypes] = [graph, types]
    exportFailed = false
    try {
      const filePath = await save({
        defaultPath: `entropia-relaciones-${collectionId}.gexf`,
        filters: [{ name: 'GEXF', extensions: ['gexf'] }],
      })
      if (!filePath) return
      await writeFile(
        filePath,
        new TextEncoder().encode(relationGraphToGexf(confirmed, confirmedTypes))
      )
    } catch (failure) {
      console.warn('[RelationGraph3D] failed to save the graph:', failure)
      exportFailed = true
    }
  }

  // ── Building and drawing ─────────────────────────────────────────────────
  // ── Highlighting the selection ─────────────────────────────────────────
  /** The renderer's sphere for a node: a three.js mesh, typed by what is used. */
  interface NodeMesh {
    geometry: unknown
    material: { constructor: new (params: Record<string, unknown>) => unknown }
    constructor: new (geometry: unknown, material: unknown) => OutlineMesh
    add: (child: OutlineMesh) => void
    remove: (child: OutlineMesh) => void
  }
  interface OutlineMesh {
    scale: { setScalar: (value: number) => void }
  }
  let outline: { parent: NodeMesh; mesh: OutlineMesh } | null = null

  function removeOutline() {
    outline?.parent.remove(outline.mesh)
    outline = null
  }

  /**
   * A contrasting rim around the selected node: a slightly larger copy of its
   * sphere drawn from the back faces only. Built from the sphere's own
   * constructors, so the view needs no direct three.js dependency.
   */
  /**
   * Keeps the rim on the selected node's current sphere. The renderer builds
   * node objects a few frames after the data arrives (and may rebuild them),
   * notably when a restored graph comes back, so a single attempt on the next
   * frame is not enough: this rechecks every frame for about two seconds.
   */
  let outlineWatch = 0
  function watchOutline(color: string) {
    cancelAnimationFrame(outlineWatch)
    let frames = 0
    const step = () => {
      if (!instance) return
      ensureOutline(color)
      if (++frames < 120) outlineWatch = requestAnimationFrame(step)
    }
    outlineWatch = requestAnimationFrame(step)
  }

  function ensureOutline(color: string) {
    if (!instance || selected?.kind !== 'node') {
      removeOutline()
      return
    }
    const id = selected.node.id
    const node = instance.graphData().nodes.find((n) => (n as GraphNode).id === id) as
      { __threeObj?: NodeMesh } | undefined
    const sphere = node?.__threeObj
    if (outline && outline.parent === sphere) return
    outlineSelected(sphere, color)
  }

  function outlineSelected(sphere: NodeMesh | undefined, color: string) {
    removeOutline()
    if (!sphere?.geometry || !sphere.material) return
    const Material = sphere.material.constructor
    const Mesh = sphere.constructor
    // side 1 = THREE.BackSide: only the rim around the sphere shows.
    const rim = new Mesh(
      sphere.geometry,
      new Material({ color, side: 1, transparent: true, opacity: 0.95 })
    )
    rim.scale.setScalar(1.35)
    sphere.add(rim)
    outline = { parent: sphere, mesh: rim }
  }

  /**
   * The selected node turns bright with a contrasting rim, and its links (or
   * the selected link) take the contrasting colour, a little width and moving
   * particles, which stay visible whatever the global link opacity is.
   */
  function applyHighlight() {
    if (!instance) return
    const accent = token('--color-accent', '#4f7cff')
    const bright = token('--color-text-primary', '#ffffff')
    const contrast = token('--color-warning', '#f5a524')
    const muted = token('--color-text-secondary', '#888')
    const partial = token('--color-info', '#38bdf8')
    const current = selection()
    const nodeId = current?.kind === 'node' ? current.id : null
    const lit = (link: object) =>
      linkTouchesSelection(link as { source: unknown; target: unknown }, current)
    instance
      .nodeColor((n) => {
        const node = n as GraphNode
        if (node.id === nodeId) return bright
        // A node with relations left undrawn wears its own colour (+N on hover).
        return node.hiddenRelations > 0 ? partial : accent
      })
      .linkColor((l) => (lit(l) ? contrast : muted))
      .linkWidth((l) => (lit(l) ? 1.2 : 0))
      .linkDirectionalParticles((l) => (lit(l) ? 2 : 0))
      .linkDirectionalParticleColor(() => contrast)
    watchOutline(contrast)
  }

  function draw() {
    if (!instance || !graph) return
    const structureKey = viewKey()
    const restore = pendingSnapshot
    pendingSnapshot = null
    const seeded = seedNodePositions(graph, restore, structureKey)
    builtStructureKey = structureKey
    // A restored layout must not move: no ticks until the pins are released.
    instance.cooldownTicks(seeded.restored ? 0 : Infinity)
    let released = !seeded.restored
    // A freshly laid out graph starts framed whole; a restored one keeps the
    // camera the user left, if it had a usable one.
    fitOwed = !seeded.restored || !restore?.camera
    fitTicks = 0
    instance.onEngineStop(() => {
      if (!instance) return
      if (fitOwed && frameWholeGraph(400)) fitOwed = false
      if (!released) {
        released = true
        for (const node of instance.graphData().nodes as Array<Record<string, unknown>>) {
          delete node.fx
          delete node.fy
          delete node.fz
        }
        instance.cooldownTicks(Infinity)
      }
      // Node objects are settled now: make sure the selection is still styled.
      applyHighlight()
    })
    // The library rewrites source/target into node objects: hand it copies.
    instance.graphData({ nodes: seeded.nodes, links: graph.links.map((l) => ({ ...l })) })
    selected = resolveSelection(graph, restore?.selection ?? selection())
    if (seeded.restored && restore?.camera) restoreCamera(restore.camera)
    applyHighlight()
  }

  // ── Framing ──────────────────────────────────────────────────────────────────
  /** Margin in pixels between the framed graph and the edge of the view. */
  const FIT_PADDING = 12
  /**
   * True from a fresh layout until it settles or the user moves the camera:
   * while owed, the camera keeps the whole graph in view as nodes spread, so
   * the starting view is always every node and link filling the box. Zoom or
   * rotation by the user ends it.
   */
  let fitOwed = false
  let fitTicks = 0

  /**
   * Frames every node. Refused while the view has no height: the library
   * divides by it and would leave the camera at NaN, drawing nothing.
   */
  function frameWholeGraph(duration: number): boolean {
    if (!instance || !graph?.nodes.length || !container?.clientHeight) return false
    instance.zoomToFit(duration, FIT_PADDING)
    return true
  }

  // ── Visibility and the WebGL context ─────────────────────────────────────
  /**
   * A hidden tab (display: none) measures 0×0. The loop is paused there, so
   * nothing is drawn or laid out for a view nobody sees and no framing runs
   * against a zero size; on return the real size is applied, a camera broken
   * earlier is reset, and the loop resumes.
   */
  function syncVisibility() {
    if (!instance || !container) return
    const width = container.clientWidth
    const height = container.clientHeight
    if (!active || width === 0 || height === 0) {
      if (!paused) instance.pauseAnimation()
      paused = true
      return
    }
    if (contextBroken) {
      recreateInstance()
      return
    }
    instance.width(width).height(height)
    repairCamera()
    if (paused) {
      paused = false
      instance.resumeAnimation()
    }
  }

  function repairCamera() {
    const camera = readCamera()
    if (!instance || !camera || isUsableCamera(camera)) return
    const controls = instance.controls() as unknown as OrbitControls
    const cameraObject = instance.camera() as unknown as {
      up: { set: (...v: number[]) => void }
      zoom: number
      updateProjectionMatrix: () => void
    }
    cameraObject.up.set(0, 1, 0)
    cameraObject.zoom = 1
    cameraObject.updateProjectionMatrix()
    controls.target.set(0, 0, 0)
    instance.cameraPosition({ x: 0, y: 0, z: 1000 }, { x: 0, y: 0, z: 0 }, 0)
    fitOwed = !frameWholeGraph(0)
  }

  /** How long the browser gets to give a lost WebGL context back. */
  const CONTEXT_RESTORE_WAIT_MS = 1500
  let contextTimer: ReturnType<typeof setTimeout> | undefined
  /** The context was lost and not given back: the view is rebuilt when shown. */
  let contextBroken = false
  let detachContextWatch: (() => void) | null = null

  /**
   * The GPU may drop a WebGL context (WebKitGTK does so with hidden canvases
   * or too many contexts). Hover picking runs on the CPU and keeps answering,
   * but nothing is drawn. A context given back is drawn again by three.js; one
   * that stays lost gets a new renderer with the same layout and camera.
   */
  function watchContext(current: ForceGraph3DInstance) {
    const canvas = current.renderer().domElement
    const lost = (event: Event) => {
      event.preventDefault()
      clearTimeout(contextTimer)
      contextTimer = setTimeout(() => {
        contextBroken = true
        syncVisibility()
      }, CONTEXT_RESTORE_WAIT_MS)
    }
    const restored = () => {
      clearTimeout(contextTimer)
      applyHighlight()
    }
    canvas.addEventListener('webglcontextlost', lost)
    canvas.addEventListener('webglcontextrestored', restored)
    detachContextWatch = () => {
      clearTimeout(contextTimer)
      canvas.removeEventListener('webglcontextlost', lost)
      canvas.removeEventListener('webglcontextrestored', restored)
    }
  }

  function recreateInstance() {
    if (!ForceGraph || !container || !graph) return
    contextBroken = false
    pendingSnapshot = captureSnapshot()
    disposeInstance()
    createInstance(ForceGraph)
    configureInstance()
    appliedPhysics = ''
    applyRender(settings)
    draw()
    syncVisibility()
  }

  function createInstance(ForceGraph3D: ForceGraph3DConstructor) {
    if (!container) return
    const created = new ForceGraph3D(container, { controlType: 'orbit' })
    instance = created
    paused = false
    // Any zoom or turn by the user ends the automatic framing.
    ;(
      created.controls() as unknown as {
        addEventListener: (type: string, listener: () => void) => void
      }
    ).addEventListener('start', () => (fitOwed = false))
    created.onEngineTick(() => {
      if (fitOwed && ++fitTicks % 20 === 0) frameWholeGraph(0)
    })
    watchContext(created)
  }

  /** Releases the renderer and its WebGL context instead of waiting for GC. */
  function disposeInstance() {
    if (!instance) return
    cancelAnimationFrame(outlineWatch)
    removeOutline()
    detachContextWatch?.()
    detachContextWatch = null
    const renderer = instance.renderer()
    instance._destructor()
    instance = null
    try {
      if (!renderer.getContext().isContextLost()) renderer.forceContextLoss()
    } catch {
      // Best effort: the context is collected with the canvas anyway.
    }
  }

  function configureInstance() {
    if (!instance || !container) return
    instance
      .backgroundColor(token('--color-surface', '#111'))
      .showNavInfo(false)
      .nodeLabel((n) => {
        const node = n as GraphNode
        return label(
          node.hiddenRelations > 0
            ? t('collectionAnalysis.graphNodeHiddenLabel', {
                label: node.label,
                count: node.hiddenRelations,
              })
            : node.label
        )
      })
      .onNodeClick((n) => select({ kind: 'node', id: (n as GraphNode).id }))
      .onLinkClick((l) =>
        select({
          kind: 'link',
          source: endpointId((l as GraphLink).source),
          target: endpointId((l as GraphLink).target),
        })
      )
      .onBackgroundClick(() => select(null))
      .linkDirectionalArrowRelPos(1)
      // A cycle (A → B → A) only bends the radial rings; it must not throw.
      .onDagError(() => {})
      .linkDirectionalParticleWidth(2)
  }

  let aliasRows: Parameters<typeof collectionGraph>[4] = []
  let generation = 0

  function rebuild() {
    const result = collectionGraph(
      collectionId,
      tripleRows,
      settings.structure,
      expanded,
      aliasRows
    )
    graphId = result.id
    graph = result.graph
    draw()
  }

  function showGraph() {
    if (!container || !ForceGraph) return
    if (!instance) createInstance(ForceGraph)
    if (!observer) {
      observer = new ResizeObserver(() => syncVisibility())
      observer.observe(container)
    }
    configureInstance()
    appliedPhysics = ''
    applyRender(settings)
    draw()
    syncVisibility()
  }

  /** Whether the snapshot's own graph is still in memory to be shown at once. */
  function hasReusableGraph(): boolean {
    return (
      !!pendingSnapshot &&
      pendingSnapshot.structureKey === viewKey(pendingSnapshot.expanded ?? []) &&
      !!previewGraph(collectionId, pendingSnapshot.graphId)
    )
  }

  async function render() {
    const loadKey = requestKey
    if (!container || loadedFor === loadKey) return
    loadedFor = loadKey
    const request = ++generation
    let aliasesFailed = false
    nodePreview = undefined
    status = 'loading'
    let early: RelationGraph | undefined
    try {
      const reused = loadGraphRenderer().then(({ default: renderer }) => {
        if (generation !== request || !container) return
        ForceGraph = renderer
        expanded = pendingSnapshot?.expanded ?? []
        selected = null
        if (!pendingSnapshot || pendingSnapshot.structureKey !== viewKey()) return
        const { graphId: cachedId, selection: savedSelection, structureKey } = pendingSnapshot
        const cached = previewGraph(collectionId, cachedId)
        if (!cached) return
        if (request === 1 && loadKey === requestKey && savedSelection?.kind === 'node') {
          const list = takeNodeList(collectionId, cachedId, savedSelection.id)
          if (list && !aliasesFailed) nodePreview = { ...list, requestKey: loadKey, structureKey }
        }
        graph = cached
        graphId = cachedId
        status = 'preview'
        showGraph()
        return cached
      })
      const passages = readGraphPassages(collectionId)
      const aliasList = getStore()
        .entityAliases.list()
        .catch(() => {
          aliasesFailed = true
          if (generation === request) nodePreview = undefined
          return null
        })
      // Taken even if unused: a later drawing must not find an old list.
      const earlyAliases = takeGraphAliases(collectionId)
      // Passages at hand only need a short confirmation: a second read would
      // delay them more than it advances the drawing.
      if (!hasGraphPassages(collectionId) && !untrack(hasReusableGraph)) {
        // Draw the bare endpoints if they beat the full rows. Best effort: any
        // failure here leaves the graph to the full rows, as without this read.
        // The live aliases may queue behind other reads: the panel's early list
        // serves this drawing only. A saved view waits for the live ones: the
        // first drawing consumes it, and an outdated name would lose its selection.
        const drawingAliases = pendingSnapshot
          ? aliasList
          : (earlyAliases?.then((list) => list ?? aliasList) ?? aliasList)
        void Promise.all([readGraphTopology(collectionId), reused, drawingAliases])
          .then(([triples, , aliases]) => {
            if (generation !== request || loadKey !== requestKey || !active || !container) return
            if (status !== 'loading' || !aliases) return
            const result = collectionGraph(
              collectionId,
              triples,
              settings.structure,
              expanded,
              aliases
            )
            graph = result.graph
            graphId = result.id
            status = 'preview'
            showGraph()
            early = result.graph
          })
          .catch(() => undefined)
      }
      const [cached, rows, liveAliases] = await Promise.all([reused, passages, aliasList])
      if (generation !== request || !container) return
      nodePreview = undefined
      const preview = cached ?? early
      if (cached && !liveAliases) throw new Error('Cannot validate graph aliases')
      const aliases = liveAliases ?? []
      tripleRows = rows.triples
      entityRows = rows.entities
      titles = new Map(rows.items.map((item) => [item.id, item.title]))
      aliasRows = aliases
      const result = collectionGraph(
        collectionId,
        tripleRows,
        settings.structure,
        expanded,
        aliases
      )
      resolveAlias = result.resolveAlias
      entityIndex = collectionEntityIndex(collectionId, entityRows, result)
      status = 'ready'
      if (preview === result.graph) return
      if (preview) pendingSnapshot = captureSnapshot()
      graphId = result.id
      graph = result.graph
      showGraph()
    } catch (failure) {
      if (generation !== request || !container) return
      generation++
      nodePreview = undefined
      console.warn('[RelationGraph3D] failed to build the graph:', failure)
      status = 'error'
      loadedFor = ''
    }
  }

  /** Render settings change the live graph only; physics changes reheat it. */
  function applyRender(current: GraphSettings) {
    if (!instance) return
    const render = current.render
    instance
      .nodeVal((n) => render.nodeSizeScale * (1 + (n as GraphNode).degree))
      .linkOpacity(render.linkOpacity)
      .linkDirectionalArrowLength(render.showArrows ? 3 : 0)
      .linkLabel((l) => (render.showLinkLabels ? label(linkLabelText(l as GraphLink)) : ''))
      .cooldownTime(render.cooldownTime)
    const controls = instance.controls() as unknown as OrbitControls
    controls.autoRotate = render.autoRotate
    const physics = `${render.layout}:${render.linkDistance}:${render.chargeStrength}`
    if (physics !== appliedPhysics) {
      const first = appliedPhysics === ''
      appliedPhysics = physics
      const layout = layoutConfig(render.layout, render)
      // null turns the DAG mode off at run time; the typings only list the modes.
      ;(instance as unknown as { dagMode: (mode: string | null) => unknown }).dagMode(
        layout.dagMode
      )
      instance.dagLevelDistance(layout.dagLevelDistance)
      ;(instance.d3Force('link') as { distance?: (d: number) => unknown } | undefined)?.distance?.(
        layout.linkDistance
      )
      ;(
        instance.d3Force('charge') as
          { strength?: (s: (node: object) => number) => unknown } | undefined
      )?.strength?.((node) => layout.charge(node as GraphNode))
      // The first application precedes the layout; a later one asks for it.
      if (!first) instance.d3ReheatSimulation()
    }
  }

  // Built when the tab is first shown (a hidden container has no size), and
  // again when the collection or its data changes: render() reads both before
  // its first await, so the effect tracks them.
  $effect(() => {
    if (active && container) void render()
  })

  // Leaving the tab pauses the loop; coming back resumes it at the real size.
  $effect(() => {
    void active
    untrack(syncVisibility)
  })

  // Structure settings: rebuild from the loaded rows, never re-query.
  $effect(() => {
    const structureKey = viewKey()
    if (status === 'ready' && instance && structureKey !== builtStructureKey) rebuild()
  })

  // Render settings: applied to the live instance.
  $effect(() => {
    const current = settings
    void current.render
    if (status === 'ready') applyRender(current)
  })

  // Selection changes (clicks, closing the panel) restyle the live graph.
  $effect(() => {
    const selection = selected
    if (status !== 'ready') return
    applyHighlight()
    // Load only the view code while the user reads the detail. WorkPane shares
    // this promise and handles import errors on actual navigation.
    if (selection) void loadRouteView('item').catch(() => undefined)
  })

  onDestroy(() => {
    generation++
    observer?.disconnect()
    disposeInstance()
  })
</script>

<div class="relation-graph">
  {#if status === 'loading' || status === 'preview'}
    <p class="relation-graph__note">{$currentLocale && t('collectionAnalysis.graphLoading')}</p>
  {:else if status === 'error'}
    <p class="relation-graph__note">{$currentLocale && t('collectionAnalysis.graphError')}</p>
  {:else if status === 'ready' && graph && graph.nodes.length === 0}
    <p class="relation-graph__note">{$currentLocale && t('collectionAnalysis.graphEmpty')}</p>
  {:else if status === 'ready' && graph}
    <p class="relation-graph__note">
      {$currentLocale &&
        t('collectionAnalysis.graphSummary', {
          nodes: graph.nodes.length,
          links: graph.links.length,
        })}
      {#if graph.hiddenBy.caps > 0}
        {t('collectionAnalysis.graphHiddenByCaps', {
          count: graph.hiddenBy.caps,
          max: settings.structure.maxEntities,
        })}
      {/if}
      {#if graph.hiddenBy.thresholds > 0}
        {t('collectionAnalysis.graphHiddenByThresholds', { count: graph.hiddenBy.thresholds })}
      {/if}
      {#if exportFailed}
        <span role="alert">{t('collectionAnalysis.graphExportError')}</span>
      {/if}
    </p>
  {/if}
  <div class="relation-graph__stage">
    <div
      class={[
        'relation-graph__canvas',
        { 'is-empty': (status !== 'ready' && status !== 'preview') || !graph?.nodes.length },
      ]}
      bind:this={container}
    ></div>
    {#if status === 'ready' && graph?.nodes.length}
      <!-- In the corner of the canvas, away from the network summary above. -->
      <div class="relation-graph__export">
        <IconButton
          size="sm"
          variant="secondary"
          label={$currentLocale && t('collectionAnalysis.graphExport')}
          title={t('collectionAnalysis.graphExport')}
          onclick={() => void exportGexf()}
        >
          <ActionIcon name="download" size={14} />
        </IconButton>
      </div>
    {/if}
    {#snippet relationText(
      relation: Pick<NodeRelation, 'subject' | 'predicate' | 'object' | 'count'>
    )}
      <span class="relation-graph__subject">{relation.subject}</span>
      <em>{relation.predicate}</em>
      <span class="relation-graph__object">{relation.object}</span>
      {#if relation.count > 1}
        <span class="relation-graph__count">
          {t('collectionAnalysis.graphRelationCount', { count: relation.count })}
        </span>
      {/if}
    {/snippet}
    {#if status === 'preview' && nodePreview?.requestKey === requestKey && nodePreview.structureKey === viewKey() && selected?.kind === 'node' && nodePreview.nodeId === selected.node.id}
      <section class="relation-graph__details" aria-label={selected.node.label} aria-busy="true">
        <h3>{selected.node.label}</h3>
        <h4>{t('collectionAnalysis.graphRelationsShown', { count: nodePreview.count })}</h4>
        <ul>
          {#each nodePreview.rows as relation, index (index)}
            <li>{@render relationText(relation)}</li>
          {/each}
        </ul>
      </section>
    {:else if selected && status === 'ready'}
      {const heading = $derived(selectionHeading(selected))}
      {#snippet relationRow(relation: NodeRelation, passages: ReturnType<typeof prepareNode>)}
        <li>
          <button
            type="button"
            class="relation-graph__relation"
            disabled={!nameKey(resolveAlias(relation.subject)) ||
              !nameKey(resolveAlias(relation.object))}
            {@attach fromAction(tooltip, () => t('collectionAnalysis.graphOpenRelation'))}
            onclick={() =>
              openOccurrences(
                'relation',
                passages.forRelation(relation.subject, relation.object, relation.predicate)
              )}
          >
            {@render relationText(relation)}
          </button>
        </li>
      {/snippet}
      <section class={['relation-graph__details', { 'is-wide': panelWide }]} aria-label={heading}>
        <header class="relation-graph__details-head">
          <div class="relation-graph__details-title">
            <h3>{heading}</h3>
            {#if selected.kind === 'node' && types.get(selected.node.id)}
              <span class="relation-graph__type">{typeLabel(types.get(selected.node.id)!)}</span>
            {/if}
          </div>
          <div class="relation-graph__details-actions">
            <IconButton
              size="sm"
              variant="ghost"
              label={panelWide
                ? t('collectionAnalysis.graphPanelNarrow')
                : t('collectionAnalysis.graphPanelWide')}
              onclick={() => (panelWide = !panelWide)}
            >
              <ActionIcon name="expand" size={14} />
            </IconButton>
            <IconButton
              size="sm"
              variant="ghost"
              label={t('collectionAnalysis.graphClose')}
              onclick={() => (selected = null)}
            >
              <ActionIcon name="close" size={14} />
            </IconButton>
          </div>
        </header>

        {#if selected.kind === 'node'}
          {const node = $derived(selected.node)}
          {const passages = $derived(nodeDetail!)}
          {const targets = $derived(passages.targets)}
          <button
            type="button"
            class="relation-graph__open"
            disabled={targets.length === 0}
            onclick={() => openOccurrences('entity', targets)}
          >
            <ActionIcon name="external-link" size={12} />
            {t('collectionAnalysis.graphOpenEntity', { count: targets.length })}
          </button>
          <h4>
            {t('collectionAnalysis.graphRelationsShown', { count: nodeRelations.shown.length })}
          </h4>
          <ul>
            {#each nodeRelations.shown as relation, index (index)}
              {@render relationRow(relation, passages)}
            {/each}
          </ul>
          {#if nodeRelations.hidden.length || expanded.includes(node.id)}
            <h4>
              {t('collectionAnalysis.graphRelationsHidden', { count: nodeRelations.hidden.length })}
            </h4>
            {#if nodeRelations.hidden.length}
              <p class="relation-graph__hint">{t('collectionAnalysis.graphRelationsHiddenHint')}</p>
            {/if}
            <button
              type="button"
              class="relation-graph__open"
              onclick={() => toggleExpanded(node.id)}
            >
              <ActionIcon name="expand" size={12} />
              {expanded.includes(node.id)
                ? t('collectionAnalysis.graphCollapseNode')
                : t('collectionAnalysis.graphExpandNode')}
            </button>
            <ul class="relation-graph__hidden">
              {#each nodeRelations.hidden as relation, index (index)}
                {@render relationRow(relation, passages)}
              {/each}
            </ul>
          {/if}
        {:else}
          {const link = $derived(selected.link)}
          {const sourceLabel = $derived(nodeLabel(link.source))}
          {const targetLabel = $derived(nodeLabel(link.target))}
          {const allTargets = $derived(relationTargets(sourceLabel, targetLabel))}
          <button
            type="button"
            class="relation-graph__open"
            disabled={allTargets.length === 0}
            onclick={() => openOccurrences('relation', allTargets)}
          >
            <ActionIcon name="external-link" size={12} />
            {t('collectionAnalysis.graphOpenLink', { count: allTargets.length })}
          </button>
          <h4>{t('collectionAnalysis.graphRelations')}</h4>
          <ul>
            {#each link.predicates as predicate, index (predicate)}
              {const predicateTargets = $derived(
                relationTargets(sourceLabel, targetLabel, predicate)
              )}
              {const count = $derived(link.counts[index] ?? 1)}
              <li>
                <button
                  type="button"
                  class="relation-graph__relation"
                  disabled={predicateTargets.length === 0}
                  {@attach fromAction(tooltip, () => t('collectionAnalysis.graphOpenRelation'))}
                  onclick={() => openOccurrences('relation', predicateTargets)}
                >
                  <span class="relation-graph__subject">{sourceLabel}</span>
                  <em>{predicate}</em>
                  <span class="relation-graph__object">{targetLabel}</span>
                  {#if count > 1}
                    <span class="relation-graph__count">
                      {t('collectionAnalysis.graphRelationCount', { count })}
                    </span>
                  {/if}
                </button>
              </li>
            {/each}
          </ul>
        {/if}
      </section>
    {/if}
  </div>
</div>

<style>
  /* Below 20rem the panel, the summary and the canvas no longer fit side by
     side usefully; the pane scrolls horizontally instead of squeezing them. */
  .relation-graph {
    container-type: inline-size;
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
    height: 100%;
    min-height: 0;
    min-width: 20rem;
  }

  .relation-graph__note {
    color: var(--color-text-secondary);
    font-size: var(--font-size-sm);
    overflow-wrap: anywhere;
  }

  .relation-graph__stage {
    position: relative;
    display: flex;
    flex: 1;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
  }

  /* Half the visualization, on a half-transparent background so the graph
     stays visible behind it. */
  .relation-graph__details {
    position: absolute;
    top: var(--space-2);
    left: var(--space-2);
    box-sizing: border-box;
    width: 50%;
    max-height: calc(100% - 2 * var(--space-2));
    overflow-y: auto;
    padding: var(--space-3);
    border: 1px solid var(--color-border);
    border-radius: var(--radius-surface);
    background: color-mix(in srgb, var(--color-surface-raised) 50%, transparent);
    font-size: var(--font-size-sm);
    overflow-wrap: anywhere;
  }

  /* Under 30rem half the width is too narrow to read: the panel spans the
     stage at the bottom and leaves the top half of the graph uncovered. */
  @container (max-width: 30rem) {
    .relation-graph__details {
      top: auto;
      right: var(--space-2);
      bottom: var(--space-2);
      width: auto;
      max-height: 50%;
    }
  }

  .relation-graph__details.is-wide {
    right: var(--space-2);
    width: auto;
  }

  .relation-graph__details-actions {
    display: flex;
    flex-shrink: 0;
    gap: var(--space-1);
  }

  .relation-graph__hint {
    margin: var(--space-1) 0 0;
    color: var(--color-text-secondary);
    font-size: var(--font-size-xs);
  }

  /* Relations the graph does not draw read dimmer, still clickable. */
  .relation-graph__hidden .relation-graph__relation {
    opacity: 0.75;
  }

  .relation-graph__details-head {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: var(--space-2);
  }

  .relation-graph__details-title {
    min-width: 0;
  }

  .relation-graph__details h3 {
    font-size: var(--font-size-md);
  }

  .relation-graph__details h4 {
    margin-top: var(--space-3);
    color: var(--color-text-secondary);
    font-size: var(--font-size-xs);
    font-weight: var(--font-weight-semibold);
  }

  .relation-graph__details ul {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
    margin: var(--space-1) 0 0;
    padding: 0;
    list-style: none;
  }

  .relation-graph__details em {
    color: var(--color-text-secondary);
  }

  .relation-graph__type {
    color: var(--color-text-secondary);
  }

  .relation-graph__open,
  .relation-graph__relation {
    padding: 0;
    border: 0;
    background: none;
    color: inherit;
    font: inherit;
    text-align: left;
    cursor: pointer;
  }

  .relation-graph__open {
    display: inline-flex;
    align-items: center;
    gap: var(--space-1);
    margin-top: var(--space-2);
    color: var(--color-accent);
  }

  .relation-graph__relation:hover:not(:disabled),
  .relation-graph__open:hover:not(:disabled) {
    text-decoration: underline;
  }

  .relation-graph__relation:focus-visible,
  .relation-graph__open:focus-visible {
    outline: 2px solid var(--color-accent);
    outline-offset: 2px;
  }

  .relation-graph__open:disabled,
  .relation-graph__relation:disabled {
    cursor: not-allowed;
    opacity: var(--opacity-disabled);
  }

  /* How often the relation is stated: read, never drawn as a thicker link. */
  .relation-graph__count {
    margin-left: var(--space-1);
    padding: 0 var(--space-1);
    border-radius: var(--radius-xs);
    background: color-mix(in srgb, var(--color-text-secondary) 20%, transparent);
    color: var(--color-text-secondary);
    font-size: var(--font-size-xs);
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }

  .relation-graph__subject,
  .relation-graph__object {
    font-weight: var(--font-weight-semibold);
  }

  /* Takes whatever height is left under the summary; 15rem is the least that
     still reads as a graph, the only case where the pane may scroll. */
  .relation-graph__canvas {
    flex: 1;
    min-height: 15rem;
    border-radius: var(--radius-surface);
    overflow: hidden;
  }

  /* Above the canvas and the detail panel, which may reach this corner. */
  .relation-graph__export {
    position: absolute;
    right: var(--space-2);
    bottom: var(--space-2);
    z-index: 1;
  }

  .relation-graph__canvas.is-empty {
    visibility: hidden;
  }

  /* The library's hover label sits outside Svelte's scope. */
  .relation-graph :global(.scene-tooltip) {
    font-family: var(--font-ui);
    font-size: var(--font-size-sm);
  }
</style>
