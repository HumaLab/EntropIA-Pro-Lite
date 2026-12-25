<script lang="ts">
  import { fromAction } from 'svelte/attachments'
  import { onDestroy, onMount } from 'svelte'
  import { getNavigation, getPaneId } from '$lib/pane-context'
  import { getStore } from '$lib/db'
  import { formatNumber, locale, t, type I18nKey } from '$lib/i18n'
  import { renderMarkdown } from '$lib/markdown'
  import { getAssetPathLabel } from '$lib/item-metadata'
  import { classifyFileType, getAssetUrl } from '$lib/file-import'
  import {
    frozenResearchCollections,
    isLimitationsTitle,
    frozenResearchModel,
    frozenResearchScope,
    researchRequest,
    researchAnswer,
    researchCancel,
    currentClarificationRound,
    currentDesign,
    currentReport,
    pendingPlanGate,
    planUnchangedByRound,
    researchDecision,
    researchEditSection,
    researchRevise,
    researchRewriteSection,
    type ResearchDesign,
    type ResearchReportSection,
    type ResearchGate,
    type ResearchCitation,
    type ResearchReportContent,
    researchGet,
    researchPause,
    readableDesign,
    stripProjectContext,
    researchResume,
    describeBackendError,
    researchSource,
    type ResearchArtifact,
    type ResearchEvent,
    type ResearchJobPhase,
    type ResearchJobSummary,
    type ResearchSourcePath,
    type ResearchSourceSummary,
  } from '$lib/research'
  import { describeRoleWarnings, type ReadableDegradation } from '$lib/research-degradations'
  import {
    citationLocation,
    isBibliographyCitation,
    locationText,
    researchScopeKey,
    workLine,
  } from '$lib/rag-scope'
  import {
    bibliographyLibraryStatus,
    type BibliographyLibraryStatus,
  } from '$lib/bibliography-search'
  import {
    downloadInvestigationReport,
    reportFileName,
    type InvestigationDownload,
  } from '$lib/investigation-export'
  import type { ExportFormat } from '$lib/export-fidelity'
  import WritingDownloadMenu from './WritingDownloadMenu.svelte'
  import {
    tooltip,
    Button,
    IconButton,
    ActionIcon,
    StatusBadge,
    NumberField,
    Textarea,
    Input,
    Disclosure,
  } from '@entropia/ui'

  const navigation = getNavigation()
  const paneId = getPaneId()

  const currentLocale = locale

  let { jobId, title }: { jobId: string; title: string } = $props()
  let job = $state<ResearchJobSummary | null>(null)
  let events = $state<ResearchEvent[]>([])
  let artifacts = $state<ResearchArtifact[]>([])
  let gates = $state<ResearchGate[]>([])
  let sources = $state<ResearchSourceSummary[]>([])
  let detailError = $state<string | null>(null)
  let actionError = $state<string | null>(null)
  /** What stopped the clarification round, shown next to its button: the
   *  round is long, and a message at the top of the page is out of sight. */
  let roundError = $state<string | null>(null)
  let pollTimer: ReturnType<typeof setInterval> | null = null
  let refreshInFlight = false
  let refreshRequestId = 0
  let mounted = false
  let lastLoadedJobId: string | null = null
  let jobActionInFlight = $state<null | 'pause' | 'resume' | 'cancel' | 'budget'>(null)
  let clarificationDraft = $state<Record<string, string>>({})
  let answeringRound = $state(false)
  /** Borrador del diseño; `null` mientras se lee sin editar. */
  let designDraft = $state<{ hypothesis: string; scope: string; criteria: string } | null>(null)
  let planActionInFlight = $state<null | 'approve' | 'revise'>(null)
  let planError = $state<string | null>(null)
  /** Borrador de las búsquedas del gate; `null` mientras se leen sin editar. */
  let planDraft = $state<{ queries: string; bibliography: string } | null>(null)
  /** Borrador de la sección que se edita a mano; `null` mientras se lee. */
  let sectionEdit = $state<{ id: string; title: string; text: string } | null>(null)
  /** Borrador de la indicación para reescribir una sección. */
  let sectionRewrite = $state<{ id: string; instruction: string } | null>(null)
  /** Id de la sección con una operación en curso: una por vez, el motor las serializa. */
  let sectionActionInFlight = $state<string | null>(null)
  /** El rechazo del motor se muestra en la sección que lo provocó. */
  let sectionError = $state<{ id: string; message: string } | null>(null)
  let sourceLoadingItemId = $state<string | null>(null)
  let expandedSourceIds = $state<string[]>([])
  let sourcePathsByItemId = $state<Record<string, ResearchSourcePath[]>>({})
  let sourceErrorsByItemId = $state<Record<string, string>>({})
  /** El único path que corresponde al chunk citado, por item; nunca la lista
   *  entera de archivos del item. */
  let resolvedPathByItemId = $state<Record<string, ResearchSourcePath | null>>({})
  /** Cita abierta en el panel de la derecha. */
  let selectedCitation = $state<ResearchCitation | null>(null)
  /** Vista previa del documento citado, cuando el asset se puede mostrar. */
  let preview = $state<{ url: string; kind: 'image' | 'pdf'; label: string } | null>(null)
  let previewFailed = $state(false)

  function translate(key: I18nKey, params?: Record<string, string | number>) {
    return t(key, params)
  }

  function formatBudget(value: number | null): string {
    if (value === null) return '∞'
    return formatNumber(value, { maximumFractionDigits: 2 })
  }

  function uniqueEvents(list: ResearchEvent[]): ResearchEvent[] {
    const seen = new Set<string>()
    const unique: ResearchEvent[] = []
    for (const event of list) {
      if (seen.has(event.id)) continue
      seen.add(event.id)
      unique.push(event)
    }
    // The engine lists events in the order it wrote them; timestamps are whole
    // seconds, so a fast failure shares one. A stable sort by time alone keeps
    // that order for ties (an id tie-break put «created» after the error).
    unique.sort((left, right) => left.timestamp - right.timestamp)
    return unique
  }

  function normalizePath(path: string): string {
    return path.replace(/\\/g, '/').toLowerCase()
  }

  function resetTransientState() {
    detailError = null
    actionError = null
    jobActionInFlight = null
    sourceLoadingItemId = null
    expandedSourceIds = []
    sourcePathsByItemId = {}
    sourceErrorsByItemId = {}
    resolvedPathByItemId = {}
  }

  const openRound = $derived.by(() => {
    const actual = currentClarificationRound(artifacts)
    if (!actual || Array.isArray(actual.round.answers)) return null
    return actual.round
  })

  const roundDesign = $derived(readableDesign(currentDesign(artifacts), artifacts))

  /** Una entrada por línea, sin las vacías: así se escriben criterios y búsquedas. */
  function splitLines(text: string): string[] {
    return text
      .split('\n')
      .map((line) => line.trim())
      .filter((line) => line.length > 0)
  }

  function editDesign() {
    if (!roundDesign) return
    designDraft = {
      hypothesis: roundDesign.hypothesis,
      scope: roundDesign.scope,
      criteria: roundDesign.closing_criteria.join('\n'),
    }
  }

  /**
   * Responder es lo único que cierra la ronda: el motor rechaza aprobarla
   * como gate. Una pregunta puede quedar vacía y se declara en el informe;
   * la ronda entera en blanco, no.
   */
  async function submitClarification() {
    const round = openRound
    if (!job || !round || answeringRound) return

    const answers = round.questions.map((question) => ({
      id: question.id,
      text: (clarificationDraft[question.id] ?? '').trim(),
    }))
    if (answers.every((answer) => answer.text.length === 0)) {
      roundError = translate('investigation.clarification.empty')
      return
    }

    // El diseño viaja solo si se editó; incompleto, el motor lo rechaza y
    // conviene decirlo antes de mandar nada.
    let design: ResearchDesign | undefined
    if (designDraft) {
      design = {
        hypothesis: designDraft.hypothesis.trim(),
        scope: designDraft.scope.trim(),
        closing_criteria: splitLines(designDraft.criteria),
      }
      if (!design.hypothesis || !design.scope || design.closing_criteria.length === 0) {
        roundError = translate('investigation.design.incomplete')
        return
      }
    }

    answeringRound = true
    roundError = null
    try {
      await researchAnswer(
        design ? { job_id: job.id, answers, design } : { job_id: job.id, answers }
      )
      clarificationDraft = {}
      designDraft = null
      await refreshDetail()
    } catch (error) {
      roundError = describeBackendError(error, () => translate('investigation.clarification.error'))
    } finally {
      answeringRound = false
    }
  }

  const planGate = $derived(pendingPlanGate(gates, artifacts))
  const planUnchanged = $derived(planUnchangedByRound(events))

  /** Aprobar el plan manda el job al corpus con estas búsquedas. */
  async function approvePlan() {
    const pending = planGate
    if (!job || !pending || planActionInFlight) return
    planActionInFlight = 'approve'
    planError = null
    try {
      await researchDecision({ job_id: job.id, gate_id: pending.gate.id, approve: true })
      await refreshDetail()
    } catch (error) {
      planError = describeBackendError(error, () => translate('investigation.planGate.error'))
    } finally {
      planActionInFlight = null
    }
  }

  function editPlan() {
    if (!planGate) return
    planError = null
    planDraft = {
      queries: planGate.plan.queries.join('\n'),
      bibliography: planGate.plan.bibliography_queries.join('\n'),
    }
  }

  /**
   * Editar es aprobar: el plan editado sale al corpus sin otra parada. Solo
   * cambian las búsquedas; el límite de recuperación es el del plan vigente.
   * El tope de consultas lo valida el motor, y su rechazo se muestra tal cual.
   */
  async function savePlan() {
    const pending = planGate
    if (!job || !pending || !planDraft || planActionInFlight) return
    planActionInFlight = 'revise'
    planError = null
    try {
      await researchRevise({
        job_id: job.id,
        artifact_id: pending.artifact.id,
        content: {
          queries: splitLines(planDraft.queries),
          bibliography_queries: splitLines(planDraft.bibliography),
          retrieval_limit: pending.plan.retrieval_limit,
        },
      })
      planDraft = null
      await refreshDetail()
    } catch (error) {
      planError = describeBackendError(error, () => translate('investigation.planGate.error'))
    } finally {
      planActionInFlight = null
    }
  }

  function editSection(seccion: ResearchReportSection) {
    sectionError = null
    sectionRewrite = null
    sectionEdit = { id: seccion.id, title: seccion.title, text: seccion.text }
  }

  function openRewrite(seccion: ResearchReportSection) {
    sectionError = null
    sectionEdit = null
    sectionRewrite = { id: seccion.id, instruction: '' }
  }

  /**
   * Guarda el texto editado a mano. El título viaja solo si cambió; el motor
   * conserva los `claim_ids` y marca la sección como editada por el
   * historiador. Un texto vacío lo rechaza el motor, y el rechazo queda en la
   * sección.
   */
  async function saveSection(seccion: ResearchReportSection) {
    const draft = sectionEdit
    if (!job || !draft || draft.id !== seccion.id || sectionActionInFlight) return
    sectionActionInFlight = seccion.id
    sectionError = null
    const title = draft.title.trim()
    try {
      await researchEditSection({
        job_id: job.id,
        section_id: seccion.id,
        text: draft.text.trim(),
        ...(title !== seccion.title ? { title } : {}),
      })
      sectionEdit = null
      await refreshDetail()
    } catch (error) {
      sectionError = {
        id: seccion.id,
        message: describeBackendError(error, () => translate('investigation.section.error')),
      }
    } finally {
      sectionActionInFlight = null
    }
  }

  /**
   * Pide al redactor que reescriba la sección con la indicación. Una
   * indicación en blanco no se manda: sería una llamada paga sin pedido.
   */
  async function submitRewrite(seccion: ResearchReportSection) {
    const draft = sectionRewrite
    if (!job || !draft || draft.id !== seccion.id || sectionActionInFlight) return
    const instruction = draft.instruction.trim()
    if (!instruction) return
    sectionActionInFlight = seccion.id
    sectionError = null
    try {
      await researchRewriteSection({ job_id: job.id, section_id: seccion.id, instruction })
      sectionRewrite = null
      await refreshDetail()
    } catch (error) {
      sectionError = {
        id: seccion.id,
        message: describeBackendError(error, () => translate('investigation.section.error')),
      }
    } finally {
      sectionActionInFlight = null
    }
  }

  async function refreshDetail() {
    if (refreshInFlight) return
    refreshInFlight = true
    const requestId = ++refreshRequestId

    try {
      const response = await researchGet(jobId)
      if (!mounted || requestId !== refreshRequestId) return

      job = response.job
      events = uniqueEvents(response.events)
      artifacts = [...response.artifacts].sort(
        (left, right) => left.version - right.version || left.id.localeCompare(right.id)
      )
      gates = response.gates ?? []
      sources = response.sources
      detailError = null
    } catch (loadError) {
      if (!mounted || requestId !== refreshRequestId) return
      detailError = describeBackendError(loadError, () => translate('investigation.loadError'))
    } finally {
      refreshInFlight = false
    }
  }

  async function runJobAction(action: 'pause' | 'resume' | 'cancel') {
    if (!job || jobActionInFlight) return

    jobActionInFlight = action
    actionError = null
    try {
      if (action === 'pause') await researchPause(job.id)
      else if (action === 'resume') await researchResume(job.id)
      else await researchCancel(job.id)
      await refreshDetail()
    } catch (error) {
      actionError = describeBackendError(error, () => translate('investigation.actionError'))
    } finally {
      jobActionInFlight = null
    }
  }

  function setSourceExpanded(itemId: string) {
    if (expandedSourceIds.includes(itemId)) return
    expandedSourceIds = [...expandedSourceIds, itemId]
  }

  async function loadSourcePaths(source: ResearchSourceSummary) {
    // La cita ya está en `selectedCitation` (openCitation la puso ahí antes de
    // llamar acá): se captura para resolver el chunk de ESTA cita, aun cuando
    // el item ya tenía sus rutas en caché de una cita anterior.
    const citation = selectedCitation
    const cached = sourcePathsByItemId[source.item_id]
    if (cached) {
      setSourceExpanded(source.item_id)
      if (citation) void resolveCitedPath(source.item_id, cached, citation)
      return
    }

    if (!job || sourceLoadingItemId === source.item_id) {
      setSourceExpanded(source.item_id)
      return
    }

    sourceLoadingItemId = source.item_id
    sourceErrorsByItemId = { ...sourceErrorsByItemId, [source.item_id]: '' }
    try {
      const response = await researchSource(job.id, source.item_id)
      if (!mounted) return
      sourcePathsByItemId = { ...sourcePathsByItemId, [source.item_id]: response.sources }
      setSourceExpanded(source.item_id)
      if (citation) void resolveCitedPath(source.item_id, response.sources, citation)
    } catch (error) {
      if (!mounted) return
      sourceErrorsByItemId = {
        ...sourceErrorsByItemId,
        [source.item_id]: describeBackendError(error, () => translate('investigation.sourceError')),
      }
    } finally {
      if (sourceLoadingItemId === source.item_id) {
        sourceLoadingItemId = null
      }
    }
  }

  /**
   * Elige el ÚNICO path que corresponde al asset del chunk citado.
   *
   * Un fragmento citado sale de exactamente un asset, nunca de todos los
   * archivos del item — un PDF de 2000 páginas no puede mostrar 2000
   * botones. Sin `chunk_id`, con el chunk ya borrado (reindexado) o sin un
   * path que coincida con el asset, se muestra el primer path del item: el
   * comportamiento de siempre, nunca una lista.
   */
  async function resolveCitedPath(
    itemId: string,
    paths: ResearchSourcePath[],
    citation: ResearchCitation
  ): Promise<void> {
    let resolved = paths[0] ?? null

    if (citation.chunk_id) {
      try {
        const store = getStore()
        const chunk = await store.ragChunks.findById(citation.chunk_id)
        if (chunk && chunk.itemId === itemId) {
          const assets = await store.assets.findByItem(itemId)
          const asset = assets.find((candidate) => candidate.id === chunk.assetId)
          if (asset) {
            const assetPath = normalizePath(asset.path)
            const match = paths.find((path) => normalizePath(path.path) === assetPath)
            if (match) resolved = match
          }
        }
      } catch {
        // Sin el chunk (o sin base todavía), se muestra el primer archivo: el
        // panel sigue accionable en vez de listar todo.
      }
    }

    if (!mounted || selectedCitation !== citation) return
    resolvedPathByItemId = { ...resolvedPathByItemId, [itemId]: resolved }
    if (resolved) void loadPreview(itemId, resolved, citation.title)
  }

  async function openSourcePath(source: ResearchSourceSummary, path: ResearchSourcePath) {
    try {
      const store = getStore()
      const item = await store.items.findById(source.item_id)
      if (!item) {
        throw new Error(translate('investigation.sourceUnavailable'))
      }

      const collection = await store.collections.findById(item.collectionId)
      if (!collection) {
        throw new Error(translate('investigation.sourceUnavailable'))
      }

      const assets = await store.assets.findByItem(item.id)
      // Both sides read the same column of the same database for the same item,
      // so the exact match holds by construction. A filename fallback could only
      // substitute the wrong asset when a name repeats across pages or versions.
      const requestedPath = normalizePath(path.path)
      const asset = assets.find((candidate) => normalizePath(candidate.path) === requestedPath)

      if (!asset) {
        throw new Error(translate('investigation.sourceUnavailable'))
      }

      navigation.navigate({
        name: 'item',
        collectionId: item.collectionId,
        collectionName: collection.name,
        itemId: item.id,
        itemTitle: item.title,
        assetId: asset.id,
        assetLabel: getAssetPathLabel(asset.path),
      })
    } catch (error) {
      actionError = describeBackendError(error, () => translate('investigation.sourceUnavailable'))
    }
  }

  const visibleJobTitle = $derived(job?.title || title)
  const visibleQuestion = $derived(stripProjectContext(job?.question ?? title))
  const WORKING_COPY: Record<ResearchJobPhase, I18nKey> = {
    coverage: 'investigation.working.coverage',
    design: 'investigation.working.design',
    plan: 'investigation.working.plan',
    execution: 'investigation.working.execution',
    verification: 'investigation.working.verification',
    clarification: 'investigation.working.clarification',
    report: 'investigation.working.report',
  }

  function reportMarkdownFrom(content: unknown): string | null {
    if (!content || typeof content !== 'object') return null
    const root = content as Record<string, unknown>
    // El motor arma el informe completo —cobertura, fragmentos citados con su
    // `[n]`, «Fuentes citadas», perfil y encuadre— y lo deja en el artefacto.
    // Rearmarlo acá desde `sections[].text` pierde todo eso: el frontend no
    // reinterpreta la presentación ni duplica el motor.
    if (typeof root.markdown === 'string' && root.markdown.trim().length > 0) {
      return root.markdown
    }
    // Respaldo para artefactos anteriores, que no lo traen.
    const body =
      root.report && typeof root.report === 'object'
        ? (root.report as Record<string, unknown>)
        : root
    const title = typeof body.title === 'string' ? body.title : ''
    const sections = Array.isArray(body.sections) ? body.sections : []
    if (!title && sections.length === 0) return null
    const parts: string[] = []
    if (title) parts.push(`# ${title}`)
    for (const section of sections) {
      if (!section || typeof section !== 'object') continue
      const item = section as { title?: string; text?: string }
      if (item.title) parts.push(`## ${item.title}`)
      if (item.text) parts.push(item.text)
    }
    return parts.join('\n\n')
  }

  const workingCopy = $derived(
    job ? translate(WORKING_COPY[job.phase]) : translate('investigation.working')
  )
  /** Última versión del informe: cada edición de una sección escribe una nueva. */
  const reportArtifact = $derived(currentReport(artifacts))
  const reportMarkdown = $derived(
    reportArtifact ? reportMarkdownFrom(reportArtifact.content) : null
  )
  const reportHtml = $derived(reportMarkdown ? renderMarkdown(reportMarkdown) : null)

  /**
   * El artefacto entero, para pintarlo por partes.
   *
   * El motor decide qué se cita —numeración, pasajes y referencias vienen
   * armados—; acá solo se decide cómo se ve. `markdown` sigue siendo el
   * documento canónico y es lo que se copia o exporta.
   */
  const reportContent = $derived.by(() => {
    const content = reportArtifact?.content
    if (!content || typeof content !== 'object') return null
    return content as ResearchReportContent
  })

  const reportSections = $derived(reportContent?.report?.sections ?? [])

  /**
   * Descargar el informe, con el mismo botón y los mismos tres formatos que
   * Escritura (WritingDownloadMenu). Lo que se escribe es el `markdown` del
   * artefacto —el documento canónico— con la consulta al frente, igual que en
   * pantalla; el módulo de exportación es el que decide eso.
   *
   * Un diálogo cerrado no dice nada. Lo que se guardó o lo que falló queda bajo
   * el encabezado del informe hasta que se descarta, porque el menú que lo
   * empezó ya se cerró y no tiene dónde contarlo.
   */
  let downloading = $state(false)
  let downloadOutcome = $state<Exclude<InvestigationDownload, { kind: 'cancelled' }> | null>(null)

  async function downloadReport(format: ExportFormat) {
    if (!reportMarkdown || downloading) return
    downloading = true
    downloadOutcome = null
    try {
      const outcome = await downloadInvestigationReport(
        {
          markdown: reportMarkdown,
          question: visibleQuestion,
          queryHeading: translate('investigation.report.query'),
        },
        format,
        reportFileName(reportContent?.report?.title || visibleJobTitle)
      )
      downloadOutcome = outcome.kind === 'cancelled' ? null : outcome
    } finally {
      downloading = false
    }
  }

  const downloadNotice = $derived(
    downloadOutcome === null
      ? null
      : downloadOutcome.kind === 'saved'
        ? translate('investigation.report.downloadSaved', { path: downloadOutcome.path })
        : translate('investigation.report.downloadFailed', { message: downloadOutcome.message })
  )
  /* Once the structured report is on screen it carries the question as its
     CONSULTA item, so the chat bubble above it would be the same text twice. */
  const structuredReport = $derived(Boolean(reportContent) && reportSections.length > 0)
  const reportReferences = $derived(reportContent?.report?.references ?? [])
  const reportCoverage = $derived(reportContent?.coverage?.collections ?? [])
  const coverageWarning = $derived(
    reportContent?.coverage_warning?.sufficient === false ? reportContent.coverage_warning : null
  )
  const reportLimitations = $derived.by((): ReadableDegradation[] => {
    // Read so the role names follow a language change.
    void $currentLocale
    const limitaciones = (reportContent?.archive_limitations ?? [])
      .map((l) => (l.reason ? `${l.text} (${l.reason})` : l.text))
      .filter((t): t is string => Boolean(t && t.trim()))
      .map((message) => ({ message, detail: null }))
    const degradaciones = describeRoleWarnings(reportContent?.role_warnings ?? [])
    // Las limitaciones llegan por lote y se repiten: el investigador no
    // necesita leer tres veces la misma ausencia.
    const vistas = new Set<string>()
    return [...limitaciones, ...degradaciones].filter((linea) => {
      if (vistas.has(linea.message)) return false
      vistas.add(linea.message)
      return true
    })
  })

  /** The writer's own «Limitaciones» section, which receives the automatic
   *  list as in the exported markdown: two headings would split one chapter. */
  const limitationsSectionId = $derived(
    reportSections.find((seccion) => isLimitationsTitle(seccion.title))?.id ?? null
  )

  const totalCoverage = $derived.by(() => {
    const items = reportCoverage.reduce((total, c) => total + (c.items ?? 0), 0)
    const conChunks = reportCoverage.reduce((total, c) => total + (c.items_with_chunks ?? 0), 0)
    return { items, conChunks, sinProcesar: items - conChunks }
  })

  /** Referencia legible de una cita: colección · título · fecha. Una cita
   *  bibliográfica se identifica por su obra y su biblioteca; la ubicación ya
   *  viene compuesta en el título («Título · pp. 3–4»). */
  function citationLabel(cita: ResearchCitation): string {
    if (isBibliographyCitation(cita)) {
      return [
        libraryNameOf(cita.biblioteca),
        cita.title,
        workLine({ authors: cita.autores ?? '', year: cita.anio ?? null }),
      ]
        .filter(Boolean)
        .join(' · ')
    }
    return [cita.collection, cita.title, cita.date].filter(Boolean).join(' · ')
  }

  function citationRange(cita: ResearchCitation): string {
    if (isBibliographyCitation(cita)) {
      // El localizador de un pasaje bibliográfico es su página o párrafo, no
      // unos offsets sobre el texto citado.
      return locationText(citationLocation(cita.ubicacion)) || cita.title
    }
    return `chars ${cita.start}–${cita.end}`
  }

  /** El identificador estable que el panel de la fuente muestra: la key del
   *  item en la biblioteca para una cita bibliográfica, el chunk del corpus
   *  para las otras. */
  function citationStableId(cita: ResearchCitation): string {
    return (isBibliographyCitation(cita) ? cita.item_key || cita.chunk_id : cita.chunk_id) ?? ''
  }

  /** Estado de las bibliotecas, solo para nombrar «user:123» como la ve el
   *  usuario. Sin estado, la referencia cruda alcanza para identificarla. */
  let libraryStatus = $state<BibliographyLibraryStatus | null>(null)

  async function loadLibraryStatus() {
    try {
      libraryStatus = await bibliographyLibraryStatus()
    } catch {
      libraryStatus = null
    }
  }

  function libraryNameOf(ref: string | undefined): string {
    if (!ref) return ''
    const found = libraryStatus?.libraries.find(
      (library) => `${library.libraryType}:${library.libraryId}` === ref
    )
    return found?.name ?? ref
  }

  /** El alcance congelado del trabajo: el motor lo fija al crearlo. */
  const frozenScope = $derived(frozenResearchScope(artifacts))
  /** El modelo congelado del trabajo: el mismo snapshot que el alcance. */
  const frozenModel = $derived(frozenResearchModel(artifacts))
  /** The collections the job covers; a bibliography-only job has none to show. */
  const frozenCollections = $derived(
    frozenScope?.alcance === 'biblioteca' ? [] : frozenResearchCollections(artifacts)
  )
  /** Up to three names fit the header; past that, a count with the names in
   *  the tooltip. */
  const frozenCollectionsLabel = $derived.by(() => {
    void $currentLocale
    if (frozenCollections.length === 0) return ''
    if (frozenCollections.length <= 3) return frozenCollections.join(' · ')
    return translate('research.collectionsMany', { count: frozenCollections.length })
  })
  const frozenScopeLibraries = $derived(
    (frozenScope?.bibliotecas ?? [])
      .map((ref) => libraryNameOf(ref))
      .filter(Boolean)
      .join(' · ')
  )

  /**
   * Abre la cita en el panel de la derecha y pide las rutas de su asset.
   *
   * La cita trae su `item_id`, así que la fuente se resuelve por identidad y
   * no por coincidencia de título.
   */
  /**
   * Item de la cita.
   *
   * Los informes anteriores a que la cita llevara su `item_id` no lo traen: se
   * resuelve por título contra las fuentes del job. Un informe viejo no tiene
   * por qué quedar sin fuentes navegables.
   */
  function itemIdDe(cita: ResearchCitation): string {
    if (cita.item_id) return cita.item_id
    return sources.find((source) => source.title === cita.title)?.item_id ?? ''
  }

  // La cita que abrió el panel: al plegarlo, el foco vuelve ahí en vez de
  // perderse en el body cuando el panel desaparece del DOM.
  let citationTrigger: HTMLElement | null = null

  function openCitation(cita: ResearchCitation, trigger: EventTarget | null = null) {
    citationTrigger = trigger instanceof HTMLElement ? trigger : null
    selectedCitation = cita
    actionError = null
    preview = null
    previewFailed = false
    // Una cita bibliográfica no tiene asset que abrir: su pasaje viaja en la
    // cita y se muestra en línea, sin pedir nada al corpus.
    if (isBibliographyCitation(cita)) return
    const itemId = itemIdDe(cita)
    if (!itemId) {
      sourceErrorsByItemId = {
        ...sourceErrorsByItemId,
        [cita.evidence_id]: translate('investigation.source.unresolved'),
      }
      return
    }
    void loadSourcePaths({ item_id: itemId, title: cita.title })
  }

  /** Pliega la fuente: el informe recupera todo el ancho del panel. */
  function closeSource() {
    selectedCitation = null
    preview = null
    previewFailed = false
    citationTrigger?.focus({ preventScroll: true })
    citationTrigger = null
  }

  /**
   * Resuelve el asset de una ruta devuelta por el motor.
   *
   * El motor lee `assets.path` de la misma base y para el mismo ítem, así que
   * la comparación por ruta normalizada coincide por construcción. Tomar el
   * primer asset del ítem era adivinar —un ítem puede tener varios— y por eso
   * la vista previa salía rota.
   */
  async function resolverAsset(itemId: string, path: ResearchSourcePath) {
    const store = getStore()
    const assets = await store.assets.findByItem(itemId)
    const buscada = normalizePath(path.path)
    return assets.find((candidato) => normalizePath(candidato.path) === buscada)
  }

  /**
   * Trae el documento citado para verlo acá.
   *
   * El fragmento está citado en el informe: el investigador tiene que poder
   * mirar la página de la que salió sin abandonar la investigación.
   */
  async function loadPreview(itemId: string, path: ResearchSourcePath, titulo: string) {
    try {
      const asset = await resolverAsset(itemId, path)
      if (!asset || !mounted || selectedCitation?.title !== titulo) return
      const kind = classifyFileType(asset.path)
      if (kind !== 'image' && kind !== 'pdf') return
      previewFailed = false
      preview = { url: getAssetUrl(asset.path), kind, label: getAssetPathLabel(asset.path) }
    } catch {
      // Sin vista previa el panel sigue sirviendo: la ruta queda accionable.
    }
  }

  const selectedItemId = $derived(selectedCitation ? itemIdDe(selectedCitation) : '')
  const selectedPath = $derived(
    selectedItemId ? (resolvedPathByItemId[selectedItemId] ?? null) : null
  )
  const selectedSourceError = $derived(
    selectedCitation
      ? (sourceErrorsByItemId[selectedItemId] ??
          sourceErrorsByItemId[selectedCitation.evidence_id] ??
          '')
      : ''
  )
  const canPause = $derived(Boolean(job && job.status === 'running'))
  const canResume = $derived(Boolean(job && job.status === 'paused'))
  const canCancel = $derived(Boolean(job && job.status !== 'done' && job.status !== 'failed'))
  const lastBackendError = $derived(
    (() => {
      for (let index = events.length - 1; index >= 0; index -= 1) {
        const event: ResearchEvent | undefined = events[index]
        if (event?.kind === 'pause') continue
        if (event?.kind === 'research_error') {
          const message = (event.payload as { message?: string } | null)?.message
          return message?.trim() ? message : null
        }
        return null
      }
      return null
    })()
  )
  /**
   * Un `archive_retry` por cada intento con un lote más chico, en el orden en
   * que el motor los escribió. Antes de pausar, el motor parte el pedido;
   * estas líneas cuentan esa parte del trabajo en vez de dejarla invisible.
   */
  const archiveRetries = $derived(
    events
      .filter((event) => event.kind === 'archive_retry')
      .map((event) => ({ id: event.id, text: archiveRetryText(event.payload) }))
  )

  /** El `budget` del motor son bytes en múltiplos decimales (48 000 es su
   *  «lote de 48 KB»); se lee en KB con la misma cuenta que el motor. */
  function formatBatchBudget(bytes: number): string {
    return formatNumber(bytes / 1000, { maximumFractionDigits: 1 })
  }

  /**
   * La línea de un reintento. Un payload incompleto no rompe la vista —los
   * eventos llegan de un motor que puede no conocer todavía este campo—:
   * lo que falta se lee como «—» y el motivo queda vacío.
   */
  function archiveRetryText(payload: unknown): string {
    const fields = (payload ?? {}) as {
      batch?: unknown
      budget?: unknown
      items?: unknown
      error?: unknown
    }
    return translate('investigation.archiveRetry.line', {
      batch: typeof fields.batch === 'number' ? String(fields.batch) : '—',
      budget: typeof fields.budget === 'number' ? formatBatchBudget(fields.budget) : '—',
      items: typeof fields.items === 'number' ? String(fields.items) : '—',
      error: typeof fields.error === 'string' ? fields.error.trim() : '',
    })
  }

  // El editor del presupuesto existe solo con el trabajo pausado: es el
  // estado en que el motor deja una investigación que agotó su techo, y el
  // único en que acepta cambiarlo. Con el trabajo corriendo, ofrecerlo sería
  // ofrecer un error.
  const canAdjustBudget = $derived(Boolean(job && job.status === 'paused'))
  let budgetEditing = $state(false)
  let budgetCalls = $state<number | null>(null)
  let budgetCost = $state<number | null>(null)
  // Lo ya consumido es el piso del techo nuevo: el motor rechaza un límite por
  // debajo de lo gastado. Decirlo antes evita descubrirlo por un error.
  const budgetFloor = $derived(
    $currentLocale && job
      ? translate('investigation.budgetFloor', {
          calls: job.llm_calls,
          cost: formatBudget(job.cost),
        })
      : ''
  )
  function openBudgetEditor() {
    if (!job) return
    // Precargado con el techo vigente: se ajusta, no se escribe de cero.
    budgetCalls = job.max_llm_calls ?? job.llm_calls
    budgetCost = job.max_cost
    budgetEditing = true
  }
  async function saveBudget() {
    if (!job || jobActionInFlight || !budgetCalls) return
    jobActionInFlight = 'budget'
    actionError = null
    try {
      await researchRequest({
        op: 'update_budget',
        job_id: job.id,
        max_llm_calls: budgetCalls,
        max_cost: budgetCost ?? null,
      })
      budgetEditing = false
      await refreshDetail()
    } catch (error) {
      actionError = describeBackendError(error, () => translate('research.invalidBudget'))
    } finally {
      jobActionInFlight = null
    }
  }

  $effect(() => {
    if (!mounted || jobId === lastLoadedJobId) return
    lastLoadedJobId = jobId
    resetTransientState()
    job = null
    events = []
    artifacts = []
    gates = []
    sources = []
    void refreshDetail()
  })

  onMount(() => {
    mounted = true
    lastLoadedJobId = jobId
    void loadLibraryStatus()
    void refreshDetail().finally(() => {
      if (!mounted || pollTimer) return
      pollTimer = setInterval(() => {
        void refreshDetail()
      }, 1500)
    })
  })

  onDestroy(() => {
    mounted = false
    if (pollTimer) clearInterval(pollTimer)
  })

  // El encabezado de la página es sticky dentro del scroller de la app y el
  // panel Fuente también: para no quedar debajo, el panel tiene que conocer la
  // altura real del encabezado (cambia cuando la barra de acciones se parte en
  // dos filas) y la del scroller que los contiene a ambos.
  let viewEl: HTMLDivElement | undefined = $state()
  let headerEl: HTMLElement | undefined = $state()
  let headerHeight = $state(0)
  let scrollportHeight = $state(0)

  function scrollParentOf(el: HTMLElement): HTMLElement | null {
    for (let node = el.parentElement; node; node = node.parentElement) {
      if (/(auto|scroll)/.test(getComputedStyle(node).overflowY)) return node
    }
    return null
  }

  onMount(() => {
    const scroller = viewEl ? scrollParentOf(viewEl) : null
    const header = headerEl
    if (!scroller || !header || typeof ResizeObserver === 'undefined') return
    const observer = new ResizeObserver(() => {
      headerHeight = header.offsetHeight
      scrollportHeight = scroller.clientHeight
    })
    observer.observe(header)
    observer.observe(scroller)
    return () => observer.disconnect()
  })
</script>

{#snippet limitationsList()}
  <ul>
    {#each reportLimitations as limitacion (limitacion.message)}
      <li>
        {limitacion.message}
        {#if limitacion.detail}
          <div class="report__technical-detail">
            <Disclosure
              size="sm"
              summary={$currentLocale && t('investigation.report.technicalDetail')}
            >
              <code class="report__technical-code">{limitacion.detail}</code>
            </Disclosure>
          </div>
        {/if}
      </li>
    {/each}
  </ul>
{/snippet}

<div
  bind:this={viewEl}
  class="investigation-view page-shell"
  style:--investigation-header-height={headerHeight > 0 ? `${headerHeight}px` : null}
  style:--investigation-scrollport-height={scrollportHeight > 0 ? `${scrollportHeight}px` : null}
>
  <section
    class="page-header investigation-view__header"
    bind:this={headerEl}
    aria-labelledby="investigation-title-{paneId}"
  >
    <div class="page-header__content">
      <span class="page-header__eyebrow">{$currentLocale && t('investigation.eyebrow')}</span>
      <h1 id="investigation-title-{paneId}">{visibleJobTitle}</h1>
      {#if frozenScope || frozenModel || frozenCollectionsLabel}
        <div
          class="investigation-view__scope"
          role="group"
          aria-label={$currentLocale && t('ragChat.scopeLabel')}
        >
          {#if frozenScope}
            <StatusBadge variant="neutral" size="sm">
              {$currentLocale && t(researchScopeKey(frozenScope.alcance))}
            </StatusBadge>
            {#if frozenScopeLibraries}
              <StatusBadge variant="neutral" size="sm">{frozenScopeLibraries}</StatusBadge>
            {/if}
          {/if}
          {#if frozenCollectionsLabel}
            <StatusBadge variant="neutral" size="sm" title={frozenCollections.join(' · ')}>
              {frozenCollectionsLabel}
            </StatusBadge>
          {/if}
          {#if frozenModel}
            <!-- El modelo que el trabajo congeló al crearse: se muestra junto
                 al alcance porque los dos son decisiones del job. -->
            <StatusBadge
              variant="neutral"
              size="sm"
              title={$currentLocale && t('research.modelLabel')}
            >
              {frozenModel}
            </StatusBadge>
          {/if}
        </div>
      {/if}
    </div>

    <div class="page-toolbar investigation-view__toolbar">
      {#if canPause}
        <Button
          variant="secondary"
          size="sm"
          disabled={jobActionInFlight !== null}
          loading={jobActionInFlight === 'pause'}
          onclick={() => void runJobAction('pause')}
        >
          <span>{$currentLocale && t('investigation.pause')}</span>
        </Button>
      {/if}
      {#if canAdjustBudget && !budgetEditing}
        <Button
          variant="ghost"
          size="sm"
          disabled={jobActionInFlight !== null}
          onclick={openBudgetEditor}
        >
          <span>{$currentLocale && t('investigation.adjustBudget')}</span>
        </Button>
      {/if}
      {#if canResume}
        <Button
          variant="primary"
          size="sm"
          disabled={jobActionInFlight !== null}
          loading={jobActionInFlight === 'resume'}
          onclick={() => void runJobAction('resume')}
        >
          <span>{$currentLocale && t('investigation.resume')}</span>
        </Button>
      {/if}
      {#if canCancel}
        <Button
          variant="ghost"
          size="sm"
          disabled={jobActionInFlight !== null}
          loading={jobActionInFlight === 'cancel'}
          onclick={() => void runJobAction('cancel')}
        >
          <span>{$currentLocale && t('investigation.cancel')}</span>
        </Button>
      {/if}
    </div>
  </section>

  {#if detailError}
    <p class="surface-message surface-message--error" role="alert">{detailError}</p>
  {/if}

  {#if actionError}
    <p class="surface-message surface-message--error" role="alert">{actionError}</p>
  {/if}

  {#if budgetEditing && canAdjustBudget}
    <section
      class="investigation-budget"
      aria-label={$currentLocale && t('investigation.adjustBudget')}
    >
      <label class="investigation-round__field">
        <span class="investigation-round__axis number-field-label">
          {$currentLocale && t('research.callsLabel')}
        </span>
        <NumberField
          min="1"
          step="1"
          bind:value={budgetCalls}
          disabled={jobActionInFlight !== null}
          decrementLabel={$currentLocale && t('numberField.decrease')}
          incrementLabel={$currentLocale && t('numberField.increase')}
        />
      </label>
      <label class="investigation-round__field">
        <span class="investigation-round__axis number-field-label">
          {$currentLocale && t('research.maxCostLabel')}
        </span>
        <NumberField
          min="0"
          step="0.01"
          placeholder={$currentLocale && t('research.maxCostPlaceholder')}
          bind:value={budgetCost}
          disabled={jobActionInFlight !== null}
          decrementLabel={$currentLocale && t('numberField.decrease')}
          incrementLabel={$currentLocale && t('numberField.increase')}
        />
      </label>
      <p class="investigation-budget__floor">{budgetFloor}</p>
      <div class="investigation-budget__actions">
        <Button
          variant="primary"
          size="sm"
          disabled={jobActionInFlight !== null}
          loading={jobActionInFlight === 'budget'}
          onclick={() => void saveBudget()}
        >
          <span>{$currentLocale && t('investigation.saveBudget')}</span>
        </Button>
        <Button
          variant="ghost"
          size="sm"
          disabled={jobActionInFlight !== null}
          onclick={() => (budgetEditing = false)}
        >
          <span>{$currentLocale && t('investigation.cancelBudget')}</span>
        </Button>
      </div>
    </section>
  {/if}

  <div
    class={[
      'investigation-view__body',
      { 'investigation-view__body--with-source': selectedCitation !== null },
    ]}
  >
    <div class="investigation-chat">
      {#if !structuredReport}
        <article class="investigation-chat__message investigation-chat__message--user">
          <p>{visibleQuestion}</p>
        </article>
      {/if}

      {#if job?.status === 'paused'}
        {#if lastBackendError}
          <!-- El motivo lo escribe el motor —nombra el lote, los documentos y
               los intentos— y se pinta tal cual: la vista no lo interpreta. -->
          <article
            class="investigation-chat__message investigation-chat__message--assistant investigation-error"
          >
            <h3 class="investigation-error__title">
              {$currentLocale && t('investigation.error.title')}
            </h3>
            <p class="investigation-error__message">{lastBackendError}</p>
            <div class="investigation-error__actions">
              <Button
                variant="primary"
                size="sm"
                disabled={jobActionInFlight !== null}
                loading={jobActionInFlight === 'resume'}
                onclick={() => void runJobAction('resume')}
              >
                <span>{$currentLocale && t('investigation.error.retry')}</span>
              </Button>
            </div>
          </article>
        {:else}
          <article class="investigation-chat__message investigation-chat__message--assistant">
            <p>{translate('investigation.pausedHint')}</p>
          </article>
        {/if}
      {:else if !reportHtml && !planGate}
        <!-- Con el gate del plan pendiente nada corre: el panel dice qué espera. -->
        <article class="investigation-chat__message investigation-chat__message--assistant">
          <p>{workingCopy}</p>
        </article>
      {/if}

      {#if archiveRetries.length > 0}
        <ul
          class="investigation-activity"
          aria-label={$currentLocale && t('investigation.activity.label')}
        >
          {#each archiveRetries as retry (retry.id)}
            <li class="investigation-activity__line">{retry.text}</li>
          {/each}
        </ul>
      {/if}

      {#if openRound}
        <article class="investigation-chat__message investigation-chat__message--assistant">
          <h3 class="investigation-round__title">
            {$currentLocale && t('investigation.clarification.title')}
          </h3>
          <p class="investigation-round__intro">
            {$currentLocale && t('investigation.clarification.intro')}
          </p>
          <div class="investigation-round">
            {#if roundDesign}
              <section class="investigation-design">
                <h4 class="investigation-round__axis">
                  {$currentLocale && t('investigation.design.title')}
                </h4>
                {#if designDraft}
                  <label class="investigation-round__field">
                    <span class="investigation-round__axis">
                      {$currentLocale && t('investigation.design.hypothesis')}
                    </span>
                    <Textarea
                      rows={2}
                      bind:value={designDraft.hypothesis}
                      disabled={answeringRound}
                    />
                  </label>
                  <label class="investigation-round__field">
                    <span class="investigation-round__axis">
                      {$currentLocale && t('investigation.design.scope')}
                    </span>
                    <Textarea rows={2} bind:value={designDraft.scope} disabled={answeringRound} />
                  </label>
                  <label class="investigation-round__field">
                    <span class="investigation-round__axis">
                      {$currentLocale && t('investigation.design.criteriaEdit')}
                    </span>
                    <Textarea
                      rows={3}
                      bind:value={designDraft.criteria}
                      disabled={answeringRound}
                    />
                  </label>
                {:else}
                  <dl class="report__framing-list">
                    <dt>{$currentLocale && t('investigation.design.hypothesis')}</dt>
                    <dd>{roundDesign.hypothesis}</dd>
                    <dt>{$currentLocale && t('investigation.design.scope')}</dt>
                    <dd>{roundDesign.scope}</dd>
                    <dt>{$currentLocale && t('investigation.design.criteria')}</dt>
                    <dd>
                      <ul class="investigation-design__list">
                        {#each roundDesign.closing_criteria as criterio, index (`${index}-${criterio}`)}
                          <li>{criterio}</li>
                        {/each}
                      </ul>
                    </dd>
                  </dl>
                  <Button variant="ghost" size="sm" disabled={answeringRound} onclick={editDesign}>
                    <span>{$currentLocale && t('investigation.design.edit')}</span>
                  </Button>
                {/if}
              </section>
            {/if}
            {#each openRound.questions as question (question.id)}
              <label class="investigation-round__field">
                <span class="investigation-round__axis">{question.axis}</span>
                <span class="investigation-round__question">{question.text}</span>
                <Textarea
                  rows={2}
                  bind:value={
                    () => clarificationDraft[question.id] ?? '',
                    (text) => (clarificationDraft[question.id] = text)
                  }
                  disabled={answeringRound}
                />
              </label>
            {/each}
            <Button
              variant="primary"
              size="sm"
              disabled={answeringRound}
              loading={answeringRound}
              onclick={() => void submitClarification()}
            >
              <span>
                {$currentLocale &&
                  t(
                    answeringRound
                      ? 'investigation.clarification.sending'
                      : 'investigation.clarification.submit'
                  )}
              </span>
            </Button>
            {#if roundError}
              <p class="surface-message surface-message--error" role="alert">{roundError}</p>
            {/if}
          </div>
        </article>
      {/if}

      {#if planGate}
        <article
          class="investigation-chat__message investigation-chat__message--assistant investigation-plan"
        >
          <h3 class="investigation-round__title">
            {$currentLocale && t('investigation.planGate.title')}
          </h3>
          <p class="investigation-round__intro">
            {$currentLocale && t('investigation.planGate.intro')}
          </p>
          {#if planUnchanged}
            <aside class="report__warning" role="note">
              <p>{$currentLocale && t('investigation.planGate.unchanged')}</p>
            </aside>
          {/if}
          {#if planDraft}
            <div class="investigation-round">
              <label class="investigation-round__field">
                <span class="investigation-round__axis">
                  {$currentLocale && t('investigation.planGate.queriesEdit')}
                </span>
                <Textarea
                  rows={5}
                  bind:value={planDraft.queries}
                  disabled={planActionInFlight !== null}
                />
              </label>
              {#if frozenScope?.alcance !== 'corpus'}
                <label class="investigation-round__field">
                  <span class="investigation-round__axis">
                    {$currentLocale && t('investigation.planGate.bibliographyEdit')}
                  </span>
                  <Textarea
                    rows={3}
                    bind:value={planDraft.bibliography}
                    disabled={planActionInFlight !== null}
                  />
                </label>
              {/if}
            </div>
          {:else}
            <h4 class="investigation-round__axis">
              {$currentLocale && t('investigation.planGate.queries')}
            </h4>
            <ol
              class="investigation-plan__list"
              aria-label={$currentLocale && t('investigation.planGate.queries')}
            >
              {#each planGate.plan.queries as consulta, index (`${index}-${consulta}`)}
                <li>{consulta}</li>
              {/each}
            </ol>
            {#if frozenScope?.alcance !== 'corpus' && planGate.plan.bibliography_queries.length > 0}
              <h4 class="investigation-round__axis">
                {$currentLocale && t('investigation.planGate.bibliography')}
              </h4>
              <ol
                class="investigation-plan__list"
                aria-label={$currentLocale && t('investigation.planGate.bibliography')}
              >
                {#each planGate.plan.bibliography_queries as consulta, index (`${index}-${consulta}`)}
                  <li>{consulta}</li>
                {/each}
              </ol>
            {/if}
          {/if}
          {#if planError}
            <p class="surface-message surface-message--error" role="alert">{planError}</p>
          {/if}
          <div class="investigation-plan__actions">
            {#if planDraft}
              <Button
                variant="primary"
                size="sm"
                disabled={planActionInFlight !== null}
                loading={planActionInFlight === 'revise'}
                onclick={() => void savePlan()}
              >
                <span>{$currentLocale && t('investigation.saveRevision')}</span>
              </Button>
              <Button
                variant="ghost"
                size="sm"
                disabled={planActionInFlight !== null}
                onclick={() => {
                  planDraft = null
                  planError = null
                }}
              >
                <span>{$currentLocale && t('investigation.cancelRevision')}</span>
              </Button>
            {:else}
              <Button
                variant="primary"
                size="sm"
                disabled={planActionInFlight !== null}
                loading={planActionInFlight === 'approve'}
                onclick={() => void approvePlan()}
              >
                <span>{$currentLocale && t('investigation.approve')}</span>
              </Button>
              <Button
                variant="secondary"
                size="sm"
                disabled={planActionInFlight !== null}
                onclick={editPlan}
              >
                <span>{$currentLocale && t('investigation.revise')}</span>
              </Button>
            {/if}
          </div>
        </article>
      {/if}

      {#if structuredReport && reportContent}
        <article class="investigation-chat__message investigation-chat__message--assistant">
          <div class="investigation-chat__report">
            <div class="report__header">
              {#if reportContent.report?.title}
                <h2 class="report__title">{reportContent.report.title}</h2>
              {/if}
              <WritingDownloadMenu ondownload={downloadReport} busy={downloading} />
            </div>

            {#if downloadNotice}
              <p
                class={[
                  'surface-message report__download-notice',
                  { 'surface-message--error': downloadOutcome?.kind === 'failed' },
                ]}
                role="status"
              >
                {downloadNotice}
              </p>
            {/if}

            <section class="report__query">
              <h3 class="report__label">{$currentLocale && t('investigation.report.query')}</h3>
              <p class="report__query-text">{visibleQuestion}</p>
            </section>

            {#if reportCoverage.length > 0}
              <section class="report__coverage">
                <h3 class="report__label">
                  {$currentLocale && t('investigation.report.coverage')}
                </h3>
                <table class="report__table">
                  <thead>
                    <tr>
                      <th scope="col">{$currentLocale && t('investigation.report.collection')}</th>
                      <th scope="col">{$currentLocale && t('investigation.report.items')}</th>
                      <th scope="col">{$currentLocale && t('investigation.report.withChunks')}</th>
                      <th scope="col">{$currentLocale && t('investigation.report.unprocessed')}</th>
                    </tr>
                  </thead>
                  <tbody>
                    {#each reportCoverage as coleccion (coleccion.id)}
                      <tr>
                        <th scope="row">{coleccion.name}</th>
                        <td>{coleccion.items}</td>
                        <td>{coleccion.items_with_chunks}</td>
                        <td>{coleccion.items - coleccion.items_with_chunks}</td>
                      </tr>
                    {/each}
                    <tr class="report__table-total">
                      <th scope="row">{$currentLocale && t('investigation.report.total')}</th>
                      <td>{totalCoverage.items}</td>
                      <td>{totalCoverage.conChunks}</td>
                      <td>{totalCoverage.sinProcesar}</td>
                    </tr>
                  </tbody>
                </table>
                {#if reportContent.profile?.bias}
                  <p class="report__bias">
                    <strong>{reportContent.profile.name}</strong> — {reportContent.profile.bias}
                  </p>
                {/if}
              </section>
            {/if}

            {#if coverageWarning}
              <aside class="report__warning" role="note">
                <p>{coverageWarning.rationale}</p>
                {#if coverageWarning.gaps?.length}
                  <ul>
                    {#each coverageWarning.gaps as gap, index (`${index}-${gap}`)}<li>
                        {gap}
                      </li>{/each}
                  </ul>
                {/if}
              </aside>
            {/if}

            {#if reportContent.clarification?.questions?.length}
              <section class="report__framing">
                <h3 class="report__label">{$currentLocale && t('investigation.report.framing')}</h3>
                <dl class="report__framing-list">
                  {#each reportContent.clarification.questions as pregunta (pregunta.id)}
                    {const respuesta = $derived(
                      reportContent.clarification?.answers?.find((a) => a.id === pregunta.id)?.text
                    )}
                    <dt>{pregunta.text}</dt>
                    <dd class={{ 'report__framing-empty': !respuesta?.trim() }}>
                      {respuesta?.trim() || translate('investigation.report.unanswered')}
                    </dd>
                  {/each}
                </dl>
              </section>
            {/if}

            {#each reportSections as seccion (seccion.id)}
              <section class="report__section" aria-labelledby={`report-section-${seccion.id}`}>
                {#if sectionEdit && sectionEdit.id === seccion.id}
                  <div class="investigation-round">
                    <label class="investigation-round__field">
                      <span class="investigation-round__axis">
                        {$currentLocale && t('investigation.section.titleLabel')}
                      </span>
                      <Input
                        size="md"
                        bind:value={sectionEdit.title}
                        disabled={sectionActionInFlight !== null}
                      />
                    </label>
                    <label class="investigation-round__field">
                      <span class="investigation-round__axis">
                        {$currentLocale && t('investigation.section.textLabel')}
                      </span>
                      <Textarea
                        rows={8}
                        bind:value={sectionEdit.text}
                        disabled={sectionActionInFlight !== null}
                      />
                    </label>
                  </div>
                {:else}
                  {#if seccion.title}<h3 id={`report-section-${seccion.id}`}>
                      {seccion.title}
                    </h3>{/if}
                  {#if seccion.origen === 'historiador'}
                    <p class="report__section-mark">
                      {$currentLocale && t('investigation.section.editedByHistorian')}
                    </p>
                  {/if}
                  {#if seccion.indicacion}
                    <p class="report__section-mark">
                      {$currentLocale &&
                        t('investigation.section.rewrittenWith', {
                          instruction: seccion.indicacion,
                        })}
                    </p>
                  {/if}
                  <!-- markdown: renderMarkdown escapes all HTML before emitting tags -->
                  <!-- eslint-disable-next-line svelte/no-at-html-tags -->
                  {@html renderMarkdown(seccion.text)}
                {/if}
                {#if seccion.quotes?.length}
                  <ul class="report__quotes">
                    {#each seccion.quotes as cita, index (`${index}-${cita.n}-${cita.start}`)}
                      <li>
                        <button
                          type="button"
                          class="report__quote"
                          onclick={(event) => openCitation(cita, event.currentTarget)}
                          {@attach fromAction(
                            tooltip,
                            () => $currentLocale && t('investigation.report.openSource')
                          )}
                        >
                          <span class="report__quote-text">
                            {cita.text}{cita.truncated ? ' […]' : ''}
                          </span>
                          <span class="report__quote-meta">
                            <span class="report__quote-ref">[{cita.n}]</span>
                            <span class="report__quote-source">{citationLabel(cita)}</span>
                            <span class="report__quote-range">{citationRange(cita)}</span>
                          </span>
                        </button>
                      </li>
                    {/each}
                  </ul>
                {/if}
                {#if seccion.id === limitationsSectionId && reportLimitations.length > 0}
                  {@render limitationsList()}
                {/if}
                {#if sectionRewrite && sectionRewrite.id === seccion.id}
                  <div class="investigation-round report__section-rewrite">
                    <label class="investigation-round__field">
                      <span class="investigation-round__axis">
                        {$currentLocale && t('investigation.section.instructionLabel')}
                      </span>
                      <Textarea
                        rows={3}
                        bind:value={sectionRewrite.instruction}
                        disabled={sectionActionInFlight !== null}
                      />
                    </label>
                    <p class="investigation-round__intro">
                      {$currentLocale && t('investigation.section.instructionHint')}
                    </p>
                  </div>
                {/if}
                {#if sectionError && sectionError.id === seccion.id}
                  <p class="surface-message surface-message--error" role="alert">
                    {sectionError.message}
                  </p>
                {/if}
                <div class="report__section-actions">
                  {#if sectionEdit && sectionEdit.id === seccion.id}
                    <Button
                      variant="primary"
                      size="sm"
                      disabled={sectionActionInFlight !== null}
                      loading={sectionActionInFlight === seccion.id}
                      onclick={() => void saveSection(seccion)}
                    >
                      <span>{$currentLocale && t('investigation.section.save')}</span>
                    </Button>
                    <Button
                      variant="ghost"
                      size="sm"
                      disabled={sectionActionInFlight !== null}
                      onclick={() => {
                        sectionEdit = null
                        sectionError = null
                      }}
                    >
                      <span>{$currentLocale && t('investigation.section.cancel')}</span>
                    </Button>
                  {:else if sectionRewrite && sectionRewrite.id === seccion.id}
                    <Button
                      variant="primary"
                      size="sm"
                      disabled={sectionActionInFlight !== null ||
                        !sectionRewrite.instruction.trim()}
                      loading={sectionActionInFlight === seccion.id}
                      onclick={() => void submitRewrite(seccion)}
                    >
                      <span>
                        {$currentLocale &&
                          t(
                            sectionActionInFlight === seccion.id
                              ? 'investigation.section.rewriting'
                              : 'investigation.section.rewrite'
                          )}
                      </span>
                    </Button>
                    <Button
                      variant="ghost"
                      size="sm"
                      disabled={sectionActionInFlight !== null}
                      onclick={() => {
                        sectionRewrite = null
                        sectionError = null
                      }}
                    >
                      <span>{$currentLocale && t('investigation.section.cancel')}</span>
                    </Button>
                  {:else}
                    <Button
                      variant="ghost"
                      size="sm"
                      disabled={sectionActionInFlight !== null}
                      onclick={() => editSection(seccion)}
                    >
                      <span>{$currentLocale && t('investigation.section.edit')}</span>
                    </Button>
                    <Button
                      variant="ghost"
                      size="sm"
                      disabled={sectionActionInFlight !== null}
                      onclick={() => openRewrite(seccion)}
                    >
                      <span>{$currentLocale && t('investigation.section.rewrite')}</span>
                    </Button>
                  {/if}
                </div>
              </section>
            {/each}

            {#if reportLimitations.length > 0 && !limitationsSectionId}
              <section class="report__section">
                <h3>{$currentLocale && t('investigation.report.limitations')}</h3>
                {@render limitationsList()}
              </section>
            {/if}

            {#if reportReferences.length > 0}
              <section class="report__sources">
                <h3 class="report__label">{$currentLocale && t('investigation.report.cited')}</h3>
                <ul class="report__sources-list">
                  {#each reportReferences as referencia (referencia.n)}
                    <li>
                      <button
                        type="button"
                        class="report__source"
                        onclick={(event) => openCitation(referencia, event.currentTarget)}
                        {@attach fromAction(
                          tooltip,
                          () => $currentLocale && t('investigation.report.openSource')
                        )}
                      >
                        <span class="report__source-heading">
                          <span class="report__quote-ref">[{referencia.n}]</span>
                          <span class="report__source-name">{citationLabel(referencia)}</span>
                        </span>
                        <span class="report__quote-range">{citationRange(referencia)}</span>
                      </button>
                    </li>
                  {/each}
                </ul>
              </section>
            {/if}
          </div>
        </article>
      {:else if reportHtml}
        <article class="investigation-chat__message investigation-chat__message--assistant">
          <div class="investigation-chat__report">
            <!-- markdown: renderMarkdown escapes all HTML before emitting tags -->
            <!-- eslint-disable-next-line svelte/no-at-html-tags -->
            {@html reportHtml}
          </div>
        </article>
      {/if}
    </div>

    <!-- El informe cita; acá se lee la fuente sin salir de la investigación.
         Solo existe mientras hay una cita elegida: sin ella el informe ocupa
         todo el ancho. -->
    {#if selectedCitation}
      <aside
        class="investigation-source"
        aria-label={$currentLocale && t('investigation.source.title')}
      >
        <div class="investigation-source__header">
          <h2 class="report__label">{$currentLocale && t('investigation.source.title')}</h2>
          <IconButton
            size="sm"
            variant="ghost"
            label={$currentLocale && t('investigation.source.close')}
            title={$currentLocale && t('investigation.source.close')}
            onclick={closeSource}
          >
            <ActionIcon name="chevrons-right" size={16} />
          </IconButton>
        </div>
        <p class="investigation-source__heading">
          <span class="report__quote-ref">[{selectedCitation.n}]</span>
          <span>{citationLabel(selectedCitation)}</span>
        </p>
        <p class="report__quote-range">
          {citationStableId(selectedCitation)} · {citationRange(selectedCitation)}
        </p>

        {#if selectedCitation.text}
          <h3 class="report__label">{$currentLocale && t('investigation.source.passage')}</h3>
          <blockquote class="investigation-source__passage">
            {selectedCitation.text}{selectedCitation.truncated ? ' […]' : ''}
          </blockquote>
        {/if}

        {#if preview && !previewFailed}
          <figure class="investigation-source__preview">
            {#if preview.kind === 'image'}
              <img
                src={preview.url}
                alt=""
                loading="lazy"
                onerror={() => {
                  previewFailed = true
                }}
              />
            {:else}
              <embed src={preview.url} type="application/pdf" title={preview.label} />
            {/if}
          </figure>
        {:else if previewFailed}
          <p class="investigation-source__preview-failed">
            {$currentLocale && t('investigation.source.previewFailed')}
          </p>
        {/if}

        {#if sourceLoadingItemId === selectedItemId}
          <p class="report__quote-range">{$currentLocale && t('investigation.source.loading')}</p>
        {:else if selectedSourceError}
          <p class="surface-message surface-message--error" role="alert">{selectedSourceError}</p>
        {:else if selectedPath}
          <ul class="investigation-source__paths">
            <li>
              <Button
                variant="secondary"
                size="sm"
                onclick={() =>
                  void openSourcePath(
                    { item_id: selectedItemId, title: selectedCitation!.title },
                    selectedPath!
                  )}
              >
                <span>
                  {$currentLocale && t('investigation.source.openDocument')}{selectedPath.page
                    ? ` · p. ${selectedPath.page}`
                    : ''}
                </span>
              </Button>
            </li>
          </ul>
        {/if}
      </aside>
    {/if}
  </div>
</div>

<style>
  .investigation-view {
    min-height: 100%;
    /* Separación entre el borde inferior del encabezado sticky y el panel
       Fuente, arriba y abajo del panel. */
    --investigation-source-inset: var(--space-3);
  }

  /* El alcance congelado del trabajo, en las mismas pastillas de estado que
     el resto de la app. */
  .investigation-view__scope {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-2);
    margin-top: var(--space-1);
  }

  /* El detalle usaba una sola columna y dejaba media pantalla vacía: la
     fuente citada entra ahí, al lado del informe que la cita. */
  .investigation-view__body {
    display: grid;
    /* Mitad y mitad: minmax(0, …) deja encoger cada pista por debajo de su
       contenido, así un hash largo no empuja a la otra columna. */
    grid-template-columns: minmax(0, 1fr);
    gap: var(--space-4);
    align-items: start;
    min-width: 0;
  }

  .investigation-view__body--with-source {
    grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
  }

  /* Lo que el foco o el lector de pantalla traen a la vista queda debajo del
     encabezado sticky, no tapado por él. */
  .investigation-view__body :global(*) {
    scroll-margin-top: calc(
      var(--investigation-header-height, 6rem) + var(--investigation-source-inset)
    );
  }

  /* Mide el panel, no la ventana: en vista dividida un panel angosto dentro
     de una ventana ancha también apila la fuente debajo del informe. */
  @container pane (max-width: 60rem) {
    .investigation-view__body--with-source {
      grid-template-columns: minmax(0, 1fr);
    }
  }

  .investigation-source {
    position: sticky;
    /* El encabezado de la página también es sticky en el mismo scroller: el
       panel se pega justo debajo de su altura medida, nunca debajo de él. */
    top: calc(var(--investigation-header-height, 6rem) + var(--investigation-source-inset));
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
    /* Scroll propio, del alto que queda entre el encabezado y el pie del
       scroller: el comienzo del panel nunca sale de la vista. */
    max-height: calc(
      var(--investigation-scrollport-height, 100dvh) - var(--investigation-header-height, 6rem) -
        2 * var(--investigation-source-inset)
    );
    overflow-y: auto;
    overflow-x: hidden;
    min-width: 0;
    padding: var(--space-3);
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-md);
    background: var(--surface-panel);
  }

  /* Nada sale de la caja: ni un hash de 64 caracteres ni un nombre de archivo
     sin espacios. */
  .investigation-source > * {
    min-width: 0;
    max-width: 100%;
    overflow-wrap: anywhere;
  }

  .investigation-source__header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-2);
  }

  .investigation-source__header .report__label {
    margin: 0;
  }

  .investigation-source__heading {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: var(--space-2);
    margin: 0;
    font-size: var(--font-size-sm);
    overflow-wrap: anywhere;
  }

  .investigation-source__passage {
    margin: 0;
    padding-left: var(--space-3);
    border-left: 2px solid var(--border-subtle);
    color: var(--color-text-secondary);
    font-size: var(--font-size-sm);
    white-space: pre-line;
  }

  .investigation-source__preview {
    margin: 0;
    overflow: hidden;
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-sm);
    background: var(--surface-app);
  }

  .investigation-source__preview img {
    display: block;
    width: 100%;
    max-width: 100%;
    height: auto;
    max-height: 26rem;
    object-fit: contain;
  }

  .investigation-source__preview-failed {
    margin: 0;
    padding: var(--space-3);
    border: 1px dashed var(--border-subtle);
    border-radius: var(--radius-sm);
    color: var(--color-text-muted);
    font-size: var(--font-size-sm);
  }

  .investigation-source__preview embed {
    display: block;
    width: 100%;
    height: 22rem;
  }

  .investigation-source__paths {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
    margin: 0;
    padding: 0;
    list-style: none;
  }

  /* El markdown de las secciones entra por {@html}: sin reglas propias, los
     enlaces y el código caen a los colores por defecto del navegador —azul y
     violeta— que no pertenecen a la paleta del tema. */
  .investigation-chat__report :global(ul:not(.report__quotes):not(.report__sources-list)),
  .investigation-chat__report :global(ol) {
    padding-inline-start: var(--space-6);
    list-style-position: outside;
  }

  .investigation-chat__report :global(a) {
    color: var(--color-text-primary);
    text-decoration: underline;
    text-underline-offset: 2px;
    text-decoration-color: var(--border-panel);
  }

  .investigation-chat__report :global(a:hover) {
    text-decoration-color: var(--color-text-primary);
  }

  .investigation-chat__report :global(a:focus-visible) {
    outline: none;
    border-radius: var(--radius-xs);
    box-shadow: var(--focus-ring);
  }

  .investigation-chat__report :global(code) {
    padding: var(--space-0-5) var(--space-1);
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-xs);
    background: var(--surface-toolbar);
    font-family: var(--font-mono);
    font-size: var(--font-size-xs);
  }

  .investigation-chat__report :global(strong) {
    color: var(--color-text-primary);
    font-weight: var(--font-weight-semibold);
  }

  /* La advertencia usa el ámbar del sistema, pero como acento fino, no como
     bloque de color: el tema es monocromático y el aviso no es una alarma. */
  .report__warning {
    color: var(--color-text-secondary);
  }

  /* El título se queda con el ancho y el botón de descarga con su caja al
     final de la fila, sin moverse cuando el título crece o se acorta. Sin
     min-width el título no baja de su contenido y empuja el botón fuera. */
  .report__header {
    display: flex;
    align-items: start;
    justify-content: space-between;
    gap: var(--space-2);
    min-width: 0;
    margin-bottom: var(--space-4);
  }

  .report__title {
    min-width: 0;
    margin: 0;
    font-size: var(--font-size-lg);
    line-height: var(--line-height-tight);
  }

  .report__download-notice {
    margin: 0 0 var(--space-4);
    word-break: break-all;
  }

  .report__label {
    margin: 0 0 var(--space-2);
    font-size: var(--font-size-xs);
    font-weight: var(--font-weight-medium);
    letter-spacing: var(--letter-spacing-caps);
    text-transform: uppercase;
    color: var(--color-text-muted);
  }

  .report__coverage,
  .report__framing,
  .report__query,
  .report__sources {
    margin-bottom: var(--space-5);
  }

  .report__query-text {
    margin: 0;
    font-size: var(--font-size-sm);
    font-weight: var(--font-weight-medium);
    color: var(--color-text-primary);
  }

  .report__table {
    width: 100%;
    border-collapse: collapse;
    font-size: var(--font-size-sm);
  }

  .report__table th,
  .report__table td {
    padding: var(--space-1) var(--space-2);
    border-bottom: 1px solid var(--border-subtle);
    text-align: right;
  }

  .report__table th[scope='row'],
  .report__table th[scope='col']:first-child {
    text-align: left;
    font-weight: var(--font-weight-medium);
  }

  .report__table-total th,
  .report__table-total td {
    font-weight: var(--font-weight-semibold);
    border-bottom: none;
  }

  .report__bias {
    margin: var(--space-2) 0 0;
    font-size: var(--font-size-xs);
    color: var(--color-text-muted);
  }

  /* La advertencia de cobertura no es decorativa: dice qué no se pudo leer. */
  .report__warning {
    margin-bottom: var(--space-5);
    padding: var(--space-3);
    border-left: 3px solid var(--color-warning);
    border-radius: var(--radius-sm);
    background: var(--surface-toolbar);
    font-size: var(--font-size-sm);
  }

  .report__warning p,
  .report__warning ul {
    margin: 0;
  }

  .report__warning ul {
    margin-top: var(--space-1);
    padding-left: var(--space-4);
  }

  .report__framing-list {
    margin: 0;
    font-size: var(--font-size-sm);
  }

  .report__framing-list dt {
    font-weight: var(--font-weight-semibold);
    margin-top: var(--space-2);
  }

  .report__framing-list dd {
    margin: var(--space-1) 0 0;
    padding-left: var(--space-3);
    border-left: 2px solid var(--border-subtle);
    color: var(--color-text-muted);
    white-space: pre-line;
  }

  .report__framing-empty {
    font-style: italic;
  }

  .report__section {
    margin-bottom: var(--space-5);
  }

  .report__technical-detail {
    margin-top: var(--space-1);
    font-size: var(--font-size-xs);
    color: var(--color-text-muted);
  }

  .report__technical-code {
    display: block;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }

  .report__section-mark {
    margin: 0 0 var(--space-2);
    font-size: var(--font-size-xs);
    font-style: italic;
    color: var(--color-text-muted);
  }

  .report__section-actions {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-2);
    margin-top: var(--space-2);
  }

  .report__quotes,
  .report__sources-list {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
    margin: var(--space-3) 0 0;
    padding: 0;
    list-style: none;
  }

  .report__quote,
  .report__source {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
    width: 100%;
    min-width: 0;
    box-sizing: border-box;
    padding: var(--space-2) var(--space-3);
    border: 1px solid transparent;
    border-left: 3px solid var(--border-subtle);
    border-radius: var(--radius-control);
    background: none;
    cursor: pointer;
    text-align: left;
    font: inherit;
    color: inherit;
    transition:
      background-color var(--transition-base),
      border-color var(--transition-base);
  }

  @media (prefers-reduced-motion: reduce) {
    .report__quote,
    .report__source {
      transition: none;
    }
  }

  .report__quote:hover,
  .report__source:hover {
    background: var(--surface-toolbar);
    border-color: var(--border-subtle);
  }

  .report__quote:focus-visible,
  .report__source:focus-visible {
    outline: none;
    box-shadow: var(--focus-ring);
  }

  /* El fragmento es literal: se muestra tal cual, con sus saltos de línea. */
  .report__quote-text {
    white-space: pre-line;
    font-size: var(--font-size-sm);
  }

  .report__quote-meta,
  .report__source-heading {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: var(--space-2);
    font-size: var(--font-size-xs);
    color: var(--color-text-muted);
  }

  .report__quote-ref {
    font-weight: var(--font-weight-semibold);
    font-variant-numeric: tabular-nums;
  }

  .report__quote-range {
    min-width: 0;
    max-width: 100%;
    font-family: var(--font-mono);
    overflow-wrap: anywhere;
    word-break: break-word;
    opacity: 0.75;
  }

  .report__source-name {
    min-width: 0;
    overflow-wrap: anywhere;
  }

  .investigation-round__title {
    margin: 0 0 var(--space-1);
    font-size: var(--font-size-md);
  }

  .investigation-round__intro {
    margin: 0 0 var(--space-3);
    color: var(--color-text-muted);
  }

  .investigation-round {
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
    align-items: start;
  }

  .investigation-round__field {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
    width: 100%;
  }

  .investigation-round__axis {
    font-size: var(--font-size-xs);
    text-transform: uppercase;
    letter-spacing: var(--letter-spacing-caps);
    color: var(--color-text-muted);
  }

  .investigation-round__question {
    font-weight: var(--font-weight-semibold);
  }

  .investigation-design {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
    align-items: start;
    width: 100%;
    padding-bottom: var(--space-3);
    border-bottom: 1px solid var(--border-subtle);
  }

  .investigation-design h4 {
    margin: 0;
  }

  .investigation-design__list {
    margin: 0;
    padding-left: var(--space-4);
  }

  .investigation-plan h4 {
    margin: var(--space-3) 0 var(--space-1);
  }

  .investigation-plan__list {
    margin: 0;
    padding-left: var(--space-5);
  }

  .investigation-plan__actions {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-2);
    margin-top: var(--space-3);
  }

  .investigation-view__toolbar {
    display: flex;
    flex-wrap: wrap;
    justify-content: end;
    gap: var(--space-2);
  }

  .investigation-chat {
    display: grid;
    /* Sin esto la pista implícita crece hasta el contenido más ancho y el
       informe se desborda por debajo del panel Fuente. */
    grid-template-columns: minmax(0, 1fr);
    gap: var(--space-3);
    min-width: 0;
  }

  .investigation-chat__message {
    padding: var(--space-3) var(--space-4);
    border-radius: var(--radius-surface);
  }

  .investigation-chat__message--user {
    justify-self: end;
    max-width: 80%;
    background: color-mix(in srgb, var(--color-accent) 16%, var(--surface-card));
  }

  .investigation-chat__message--assistant {
    background: var(--surface-card);
    border: 1px solid var(--border-subtle);
  }

  .investigation-chat__report :global(p:last-child) {
    margin-bottom: 0;
  }

  /* El bloque de una investigación detenida por un error: mismo gesto que el
     detalle de una tarea fallida en Lotes, con el motivo y el reintento. */
  .investigation-error {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
    border-color: color-mix(in srgb, var(--color-danger) 30%, transparent);
    background: var(--color-danger-soft);
  }

  .investigation-error__title {
    margin: 0;
    color: var(--color-danger);
  }

  /* El motivo se lee entero, con sus saltos de línea: es el texto del motor. */
  .investigation-error__message {
    margin: 0;
    color: var(--color-text-primary);
    white-space: pre-wrap;
  }

  .investigation-error__actions {
    display: flex;
  }

  /* La actividad del archivo, una línea por reintento: progreso, no fallas. */
  .investigation-activity {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
    margin: 0;
    padding: var(--space-2) var(--space-4) var(--space-2) var(--space-6);
    color: var(--color-text-secondary);
  }

  @container pane (max-width: 820px) {
    .investigation-view__toolbar {
      justify-content: start;
    }
  }
  .investigation-budget {
    display: flex;
    flex-wrap: wrap;
    align-items: end;
    gap: var(--space-3);
    padding: var(--space-3);
    border: 1px solid var(--color-border);
    border-radius: var(--radius-sm);
  }

  .investigation-budget .investigation-round__field {
    width: auto;
    min-width: 10rem;
  }

  .investigation-budget__floor {
    flex-basis: 100%;
    margin: 0;
    opacity: 0.8;
  }

  .investigation-budget__actions {
    display: flex;
    gap: var(--space-2);
  }
</style>
