import { invoke } from '@tauri-apps/api/core'
import type { RagLibraryRef } from './rag'
import type { ReasoningChoice } from './settings'

export type ResearchJobStatus =
  'planned' | 'running' | 'paused' | 'awaiting_human' | 'done' | 'failed'
export type ResearchJobPhase =
  'coverage' | 'design' | 'plan' | 'clarification' | 'execution' | 'verification' | 'report'

/** Modalidad de informe: perfila las preguntas, el plan y la redacción. */
export interface ResearchModality {
  id: string
  name: string
}

/**
 * Alcance de la evidencia de una investigación: qué piernas de recuperación
 * corre el plan. Es el vocabulario del motor (`ambos`, no `both`).
 */
export type ResearchScope = 'corpus' | 'biblioteca' | 'ambos'

/** El alcance congelado del trabajo, tal como lo escribió el motor al crearlo. */
export interface ResearchFrozenScope {
  alcance: ResearchScope
  /** Referencias de biblioteca en el formato que hablan los dos lados: «user:123». */
  bibliotecas: string[]
}

/**
 * El alcance congelado de un trabajo, leído de su artefacto `request`: el
 * motor lo congela al crearlo y nunca lo cambia. `null` cuando el trabajo no
 * trae artefacto de pedido; sin campo `alcance` el trabajo es de corpus, el
 * comportamiento de siempre.
 */
export function frozenResearchScope(artifacts: ResearchArtifact[]): ResearchFrozenScope | null {
  const request = artifacts
    .filter((artifact) => artifact.kind === 'request' && !artifact.obsolete)
    .sort((a, b) => b.version - a.version)[0]
  if (!request) return null
  const content = request.content as { alcance?: unknown; bibliotecas?: unknown } | null | undefined
  const raw = typeof content?.alcance === 'string' ? content.alcance.trim() : ''
  const alcance: ResearchScope = raw === 'biblioteca' || raw === 'ambos' ? raw : 'corpus'
  const bibliotecas = Array.isArray(content?.bibliotecas)
    ? content.bibliotecas.filter((entry): entry is string => typeof entry === 'string')
    : []
  return { alcance, bibliotecas }
}

/**
 * El modelo congelado del trabajo, leído del mismo artefacto `request` que el
 * alcance: el investigador lo eligió al crear el job y el motor lo congela.
 * `null` cuando el trabajo no trae modelo elegido — los jobs anteriores al
 * selector de modelo, que corrían con el modelo de Configuración.
 */
export function frozenResearchModel(artifacts: ResearchArtifact[]): string | null {
  const request = artifacts
    .filter((artifact) => artifact.kind === 'request' && !artifact.obsolete)
    .sort((a, b) => b.version - a.version)[0]
  if (!request) return null
  const content = request.content as { modelo?: unknown } | null | undefined
  const modelo = typeof content?.modelo === 'string' ? content.modelo.trim() : ''
  return modelo || null
}

/**
 * Names of the collections the job covers, read from its `coverage` artifact:
 * the engine writes the selected collections there when it creates the job.
 * Empty when the job has no coverage artifact yet.
 */
export function frozenResearchCollections(artifacts: ResearchArtifact[]): string[] {
  const coverage = artifacts
    .filter((artifact) => artifact.kind === 'coverage' && !artifact.obsolete)
    .sort((a, b) => b.version - a.version)[0]
  const content = coverage?.content as { collections?: unknown } | null | undefined
  if (!Array.isArray(content?.collections)) return []
  return content.collections
    .map((collection) =>
      typeof (collection as { name?: unknown })?.name === 'string'
        ? (collection as { name: string }).name.trim()
        : ''
    )
    .filter(Boolean)
}

/**
 * The design as a person reads it: the model sees the collections by id and
 * sometimes writes that id, which says nothing on screen. The names are in the
 * coverage snapshot of the same job.
 */
export function readableDesign(
  design: ResearchDesign | null,
  artifacts: ResearchArtifact[]
): ResearchDesign | null {
  if (!design) return null
  const coverage = artifacts
    .filter((artifact) => artifact.kind === 'coverage' && !artifact.obsolete)
    .sort((a, b) => b.version - a.version)[0]
  const content = coverage?.content as { collections?: unknown } | null | undefined
  const names = (Array.isArray(content?.collections) ? content.collections : []).flatMap(
    (entry: { id?: unknown; name?: unknown } | null) =>
      typeof entry?.id === 'string' && entry.id && typeof entry.name === 'string'
        ? [[entry.id, entry.name.trim()] as const]
        : []
  )
  const named = (text: string) =>
    names.reduce((result, [id, name]) => result.replaceAll(id, name), text)
  return {
    hypothesis: named(design.hypothesis),
    scope: named(design.scope),
    closing_criteria: design.closing_criteria.map(named),
  }
}

/**
 * Does the writer's section title name the limitations? Same rule as the
 * engine's markdown export (`es_limitaciones`): case-insensitive, «ó» folded,
 * so «Limitaciones» and «Limitaciones del informe» both match.
 */
export function isLimitationsTitle(title: string | null | undefined): boolean {
  return (title ?? '').trim().toLowerCase().replaceAll('ó', 'o').startsWith('limitacion')
}

/** Una pregunta de la ronda de clarificación. */
export interface ResearchQuestion {
  id: string
  axis: string
  text: string
  rationale: string
}

/** La respuesta del investigador a una pregunta de la ronda. */
export interface ResearchAnswer {
  id: string
  text: string
}

/**
 * Contenido del artefacto `clarification_round`. Sin `answers` la ronda sigue
 * abierta: el job no avanza hasta que se responde con `researchAnswer`.
 */
export interface ResearchClarificationRound {
  questions: ResearchQuestion[]
  answers?: ResearchAnswer[]
}

/** Una cita: el pasaje reproducido o su referencia, con la numeración del motor. */
export interface ResearchCitation {
  n: number
  evidence_id: string
  /** Item del corpus: lo que permite abrir el documento desde la cita. */
  item_id: string
  chunk_id: string
  collection?: string
  title: string
  text?: string
  start: number
  end: number
  truncated?: boolean
  date?: string
  date_precision?: string
  /** Ubicación del pasaje en su fuente bibliográfica (páginas o párrafos).
   *  Solo las citas bibliográficas la traen. */
  ubicacion?: { tipo: 'paginas' | 'parrafos'; desde: number; hasta: number } | null
  /** Autores de la obra citada, tal como los declara la biblioteca. */
  autores?: string
  /** Año de la obra citada. */
  anio?: number | null
  /** Biblioteca de donde salió el pasaje, en el formato «user:123». */
  biblioteca?: string
  /** Identidad del item en la biblioteca (key de Zotero u otro código). */
  item_key?: string
  /** `zotero` para las citas bibliográficas; las del corpus no la traen. */
  provenance?: string
}

/**
 * Una sección del informe. El `id` es estable entre versiones: por él se
 * edita o se reescribe. Los informes anteriores lo reciben por orden.
 */
export interface ResearchReportSection {
  id: string
  version: number
  /** `historiador` si el texto se editó a mano y no pasó por la verificación. */
  origen: 'redactor' | 'historiador'
  /** La indicación con la que el redactor reescribió la sección. */
  indicacion?: string
  title: string
  text: string
  claim_ids: string[]
  quotes: ResearchCitation[]
}

/**
 * Contenido del artefacto `report`.
 *
 * El motor decide **qué** se cita: la numeración, los pasajes y las
 * referencias vienen armados. `markdown` es el documento canónico —el mismo
 * que se escribe en disco—; la vista lo usa para exportar y pinta la versión
 * estructurada en pantalla.
 */
export interface ResearchReportContent {
  markdown?: string
  report?: { title?: string; sections?: ResearchReportSection[]; references?: ResearchCitation[] }
  coverage?: { collections?: ResearchCollectionSummary[] }
  coverage_warning?: { sufficient?: boolean; rationale?: string; gaps?: string[] }
  archive_limitations?: { text?: string; reason?: string }[]
  role_warnings?: { role?: string; error?: string; times?: number }[]
  profile?: { id?: string; name?: string; bias?: string }
  clarification?: ResearchClarificationRound
}

export interface ResearchCollectionSummary {
  id: string
  name: string
  items: number
  items_with_chunks: number
  chunks: number
}

export interface ResearchJobSummary {
  id: string
  /** Nombre que le puso el investigador; sin uno, la pregunta. */
  title: string
  question: string
  status: ResearchJobStatus
  phase: ResearchJobPhase
  llm_calls: number
  max_llm_calls: number | null
  cost: number | null
  max_cost: number | null
  close_reason: string | null
}

export interface ResearchEvent {
  id: string
  kind: string
  payload: unknown
  timestamp: number
}

export interface ResearchArtifact {
  id: string
  kind: string
  version: number
  obsolete: boolean
  content: unknown
}

export interface ResearchGate {
  id: string
  kind: string
  artifact_id: string
  stage_id?: string
  status: 'pending' | 'approved' | 'rejected'
}

/** Contenido del artefacto `plan`: las búsquedas que irán al corpus. */
export interface ResearchPlan {
  queries: string[]
  bibliography_queries: string[]
  retrieval_limit: number
}

export interface ResearchSourceSummary {
  item_id: string
  title: string
}

export interface ResearchSourcePath {
  path: string
  page: number | null
}

export interface ResearchListResponse {
  jobs: ResearchJobSummary[]
  collections: ResearchCollectionSummary[]
  modalidades: ResearchModality[]
}

export interface ResearchDetailResponse {
  job: ResearchJobSummary
  events: ResearchEvent[]
  artifacts: ResearchArtifact[]
  gates: ResearchGate[]
  sources: ResearchSourceSummary[]
}

export interface ResearchContextSource {
  index: number
  assetId: string | null
  itemId: string
  itemTitle: string
  collectionId: string
  collectionName: string
  snippet: string
}

export interface ResearchContextMessage {
  role: 'user' | 'assistant'
  content: string
  sources?: ResearchContextSource[]
}

export interface ResearchHandoffDraft {
  question: string
  project: string
  context: ResearchContextMessage[] | null
  /** Where the chat was looking, so the investigation starts from there. */
  scope?: ResearchScope
  /** Collections chosen by hand in the chat; `null` or absent is all of them. */
  collectionIds?: string[] | null
  /** Libraries chosen by hand in the chat; `null` or absent is every synced one. */
  libraries?: RagLibraryRef[] | null
}

export interface ResearchCreateRequest {
  /** Nombre de la investigación. Ausente o vacío, la pregunta lo cubre. */
  title?: string
  question: string
  project: string
  collection_ids: string[]
  /**
   * Collections chosen by hand: the only ones whose project context the
   * backend prepends. Empty when none was chosen, even though `collection_ids`
   * then lists every collection for the search. Stripped before the engine.
   */
  context_collection_ids: string[]
  max_llm_calls: number
  max_cost: number | null
  context: ResearchContextMessage[] | null
  /** Modalidad de informe; ausente equivale a `general`. */
  modalidad?: string
  /** Alcance de la evidencia; ausente equivale a `corpus`. */
  alcance: ResearchScope
  /** Bibliotecas cubiertas por el trabajo, como «user:123» / «group:456». */
  bibliotecas: string[]
  /** Modelo elegido para el trabajo; el motor lo congela al crearlo.
   *  Ausente, el motor usa el modelo configurado. */
  modelo?: string
  /** Solo al cambiarlo: se superpone al razonamiento guardado al congelar el trabajo. */
  razonamiento?: ReasoningChoice
}

/** Contenido del artefacto `design`: lo que la ronda muestra y deja editar. */
export interface ResearchDesign {
  hypothesis: string
  scope: string
  closing_criteria: string[]
}

export interface ResearchAnswerRequest {
  job_id: string
  answers: ResearchAnswer[]
  /** Solo si el investigador lo editó; ausente, el motor conserva el vigente. */
  design?: ResearchDesign
}

export interface ResearchDecisionRequest {
  job_id: string
  gate_id: string
  approve: boolean
}

export interface ResearchReviseRequest {
  job_id: string
  artifact_id: string
  content: ResearchPlan | ResearchDesign
}

export interface ResearchEditSectionRequest {
  job_id: string
  section_id: string
  /** Solo si cambió; ausente, el motor conserva el vigente. */
  title?: string
  text: string
}

export interface ResearchRewriteSectionRequest {
  job_id: string
  section_id: string
  instruction: string
}

export interface ResearchGetRequest {
  job_id: string
}

export type ResearchMutationRequest =
  | ({ op: 'create' } & ResearchCreateRequest)
  | ({ op: 'answer' } & ResearchAnswerRequest)
  | ({ op: 'decision' } & ResearchDecisionRequest)
  | ({ op: 'revise' } & ResearchReviseRequest)
  | ({ op: 'edit_section' } & ResearchEditSectionRequest)
  | ({ op: 'rewrite_section' } & ResearchRewriteSectionRequest)
  | { op: 'update_budget'; job_id: string; max_llm_calls: number; max_cost: number | null }
  | { op: 'list' }
  | { op: 'get' | 'pause' | 'resume' | 'cancel' | 'advance'; job_id: string }
  | { op: 'source'; job_id: string; item_id: string }
  | { op: 'delete'; job_id: string }

let researchHandoffDraft: ResearchHandoffDraft | null = null

export function setResearchHandoff(draft: ResearchHandoffDraft): void {
  researchHandoffDraft = draft
}

export function takeResearchHandoff(): ResearchHandoffDraft | null {
  const draft = researchHandoffDraft
  researchHandoffDraft = null
  return draft
}

export function peekResearchHandoff(): ResearchHandoffDraft | null {
  return researchHandoffDraft
}

export function researchRequest(request: ResearchMutationRequest): Promise<unknown> {
  return invoke<unknown>('research_request', { request })
}

export function researchList(): Promise<ResearchListResponse> {
  return researchRequest({ op: 'list' }) as Promise<ResearchListResponse>
}

/**
 * Removes the project-context block the backend prepends to the stored
 * question (see `con_contexto_del_proyecto` in research.rs): the engine needs
 * it on every advance, so it stays stored, but readers never show it.
 * Anything that is not exactly that leading block is returned untouched.
 */
export function stripProjectContext(question: string): string {
  const prefix = 'Contexto del proyecto ('
  if (!question.startsWith(prefix)) return question
  const end = question.indexOf('\n\n')
  if (end < 0) return question
  return question.slice(end + 2)
}

export async function researchCreate(request: ResearchCreateRequest): Promise<ResearchJobSummary> {
  const result = (await researchRequest({ op: 'create', ...request })) as ResearchDetailResponse
  return result.job
}

export function researchGet(jobId: string): Promise<ResearchDetailResponse> {
  return researchRequest({ op: 'get', job_id: jobId }) as Promise<ResearchDetailResponse>
}

export function researchPause(jobId: string): Promise<unknown> {
  return researchRequest({ op: 'pause', job_id: jobId })
}

export function researchResume(jobId: string): Promise<unknown> {
  return researchRequest({ op: 'resume', job_id: jobId })
}

export function researchCancel(jobId: string): Promise<unknown> {
  return researchRequest({ op: 'cancel', job_id: jobId })
}

/**
 * Borra la investigación y todo lo que colgaba de ella: informe, evidencia,
 * juicios y archivos. Es destructivo y sin vuelta; un job corriendo se cancela
 * primero.
 */
export function researchDelete(jobId: string): Promise<unknown> {
  return researchRequest({ op: 'delete', job_id: jobId })
}

export function researchSource(
  jobId: string,
  itemId: string
): Promise<{ sources: ResearchSourcePath[] }> {
  return researchRequest({ op: 'source', job_id: jobId, item_id: itemId }) as Promise<{
    sources: ResearchSourcePath[]
  }>
}

/**
 * Responde la ronda de clarificación y desbloquea el job.
 *
 * La ronda no es un gate de aprobar o rechazar: el motor rechaza la operación
 * `decision` sobre ella justamente porque aprobar preguntas sin contestarlas
 * dejaba el job corriendo sobre una etapa que no puede avanzar.
 * Una pregunta suelta puede ir vacía y queda declarada en el informe; la ronda
 * entera en blanco, no.
 */
export function researchAnswer(request: ResearchAnswerRequest): Promise<ResearchDetailResponse> {
  return researchRequest({ op: 'answer', ...request }) as Promise<ResearchDetailResponse>
}

/** Ronda de clarificación vigente, si la hay. */
export function currentClarificationRound(
  artifacts: ResearchArtifact[]
): { artifact: ResearchArtifact; round: ResearchClarificationRound } | null {
  const vigentes = artifacts.filter((a) => a.kind === 'clarification_round' && !a.obsolete)
  const artifact = vigentes[vigentes.length - 1]
  if (!artifact) return null
  const round = artifact.content as ResearchClarificationRound
  if (!Array.isArray(round?.questions)) return null
  return { artifact, round }
}

/** Diseño vigente: la última versión no obsoleta del artefacto `design`. */
export function currentDesign(artifacts: ResearchArtifact[]): ResearchDesign | null {
  const vigentes = artifacts.filter((a) => a.kind === 'design' && !a.obsolete)
  const design = vigentes[vigentes.length - 1]?.content as ResearchDesign | undefined
  if (!design || typeof design !== 'object') return null
  return {
    hypothesis: typeof design.hypothesis === 'string' ? design.hypothesis : '',
    scope: typeof design.scope === 'string' ? design.scope : '',
    closing_criteria: Array.isArray(design.closing_criteria) ? design.closing_criteria : [],
  }
}

/**
 * Informe vigente: la versión más alta no obsoleta del artefacto `report`.
 *
 * Editar o reescribir una sección escribe una versión nueva del informe
 * completo; la primera que aparece es la vieja.
 */
export function currentReport(artifacts: ResearchArtifact[]): ResearchArtifact | null {
  let vigente: ResearchArtifact | null = null
  for (const artifact of artifacts) {
    if (artifact.kind !== 'report' || artifact.obsolete) continue
    if (!vigente || artifact.version >= vigente.version) vigente = artifact
  }
  return vigente
}

/** La ronda vigente está abierta: hay preguntas y todavía no hay respuestas. */
export function hasOpenClarification(artifacts: ResearchArtifact[]): boolean {
  const actual = currentClarificationRound(artifacts)
  return actual !== null && !Array.isArray(actual.round.answers)
}

/**
 * Decide un gate. El desktop solo aprueba: rechazar sin corregir no lleva a
 * ningún estado útil, y para corregir está `researchRevise`.
 */
export function researchDecision(
  request: ResearchDecisionRequest
): Promise<ResearchDetailResponse> {
  return researchRequest({ op: 'decision', ...request }) as Promise<ResearchDetailResponse>
}

/**
 * Reescribe el diseño o el plan. Editar es aprobar: el artefacto editado no
 * deja un gate pendiente y el job sigue. El motor valida (tope de consultas del
 * perfil, `retrieval_limit`) y rechaza con su mensaje.
 */
export function researchRevise(request: ResearchReviseRequest): Promise<ResearchDetailResponse> {
  return researchRequest({ op: 'revise', ...request }) as Promise<ResearchDetailResponse>
}

/**
 * Edita a mano una sección del informe, también con la investigación cerrada.
 * Escribe una versión nueva del informe completo; la sección queda marcada
 * como editada por el historiador. El motor rechaza un texto vacío.
 */
export function researchEditSection(
  request: ResearchEditSectionRequest
): Promise<ResearchDetailResponse> {
  return researchRequest({ op: 'edit_section', ...request }) as Promise<ResearchDetailResponse>
}

/**
 * Pide al redactor que reescriba una sección siguiendo una indicación, con la
 * misma evidencia verificada. Es una llamada al modelo: cuenta en el
 * presupuesto pero no la frena un techo agotado. Si la reescritura cita algo
 * no verificado o vuelve vacía, el motor la rechaza y el informe queda igual.
 */
export function researchRewriteSection(
  request: ResearchRewriteSectionRequest
): Promise<ResearchDetailResponse> {
  return researchRequest({ op: 'rewrite_section', ...request }) as Promise<ResearchDetailResponse>
}

/**
 * Gate pendiente sobre el plan final, con el plan que espera la decisión.
 * Se abre al cerrar la ronda, antes de gastar presupuesto de búsqueda.
 */
export function pendingPlanGate(
  gates: ResearchGate[],
  artifacts: ResearchArtifact[]
): { gate: ResearchGate; artifact: ResearchArtifact; plan: ResearchPlan } | null {
  const gate = gates.find((g) => g.kind === 'plan' && g.status === 'pending')
  if (!gate) return null
  const artifact = artifacts.find((a) => a.id === gate.artifact_id && !a.obsolete)
  const plan = artifact?.content as Partial<ResearchPlan> | undefined
  if (!artifact || !plan || !Array.isArray(plan.queries)) return null
  return {
    gate,
    artifact,
    plan: {
      queries: plan.queries,
      bibliography_queries: Array.isArray(plan.bibliography_queries)
        ? plan.bibliography_queries
        : [],
      retrieval_limit: typeof plan.retrieval_limit === 'number' ? plan.retrieval_limit : 0,
    },
  }
}

/**
 * Las respuestas de la última ronda no cambiaron el plan.
 *
 * El motor lo registra como `role_warning` con `code: "plan_unchanged"`,
 * después de `clarification_answered`. Se lee el código y no el mensaje, que
 * es prosa y puede cambiar. Solo cuenta el aviso de la última ronda respondida.
 */
export function planUnchangedByRound(events: ResearchEvent[]): boolean {
  for (let index = events.length - 1; index >= 0; index -= 1) {
    const event = events[index]!
    if (event.kind === 'clarification_answered') return false
    if (event.kind !== 'role_warning') continue
    const code = (event.payload as { code?: unknown } | null)?.code
    if (code === 'plan_unchanged') return true
  }
  return false
}

export function researchAdvance(jobId: string): Promise<unknown> {
  return researchRequest({ op: 'advance', job_id: jobId })
}

// ---------------------------------------------------------------------------
// Parámetros del agente (solapa Agente)
// ---------------------------------------------------------------------------

/**
 * Los valores por defecto del motor (`ParametrosAgente::default()`).
 *
 * El contrato —qué campos hay, con qué valor y entre qué rangos— vive en el
 * motor: acá no se repite ninguno. La solapa se arma con esta respuesta.
 */
export function researchParametersDefaults(): Promise<Record<string, unknown>> {
  return invoke<Record<string, unknown>>('research_parameters_defaults')
}

/**
 * La validación del motor. Rechaza con su mensaje exacto, que es el que la
 * solapa muestra al lado del formulario.
 */
export function researchParametersValidate(parameters: Record<string, unknown>): Promise<void> {
  return invoke<void>('research_parameters_validate', { parameters })
}

/**
 * Lo que la solapa edita: todo es texto en pantalla. Un número suelto, una
 * lista separada por comas o, en `maxConsultas`, un tope por perfil.
 */
export type AgentParametersForm = {
  /** Un valor por campo del contrato; las listas van separadas por comas. */
  values: Record<string, string>
  /** `max_consultas`: un tope por perfil de informe. */
  maxConsultas: Record<string, string>
}

/** Los campos del contrato que el formulario edita como lista de números. */
const AGENT_LIST_PARAMETERS = new Set(['esperas_reintento_s', 'lotes_archivo_bytes'])

/**
 * Los campos del contrato que son una elección entre palabras (`razonamiento`):
 * viajan como texto. Vacío viaja como nulo y el motor pone su default.
 */
const AGENT_CHOICE_PARAMETERS = new Set(['razonamiento'])

/** El campo del contrato que se edita como un tope por perfil de informe. */
const AGENT_QUOTA_PARAMETER = 'max_consultas'

/** El formulario vacío: lo completa la respuesta de defaults del motor. */
export function emptyAgentParametersForm(): AgentParametersForm {
  return { values: {}, maxConsultas: {} }
}

function asRecord(value: unknown): Record<string, unknown> {
  return value && typeof value === 'object' && !Array.isArray(value)
    ? (value as Record<string, unknown>)
    : {}
}

/** Cómo se lee un valor del contrato en un campo de texto. */
export function agentParameterText(value: unknown): string {
  if (Array.isArray(value)) return value.map(agentParameterText).join(', ')
  if (typeof value === 'number' || typeof value === 'string' || typeof value === 'boolean') {
    return String(value)
  }
  return ''
}

/**
 * El formulario de la solapa: cada campo del contrato con su valor vigente.
 *
 * Los campos y su orden salen de `defaults` —la respuesta del motor—, así que
 * agregar un parámetro al motor lo hace aparecer en la solapa sin tocar
 * TypeScript. Lo guardado gana cuando está; lo que falta (una clave ausente,
 * un perfil sin tope) queda en el default. Una clave ilegible no rompe la
 * solapa: se muestran los defaults y el próximo guardado la reemplaza.
 */
export function agentParametersForm(
  defaults: Record<string, unknown>,
  saved: string | null = null
): AgentParametersForm {
  let stored: Record<string, unknown> = {}
  if (saved) {
    try {
      stored = asRecord(JSON.parse(saved))
    } catch {
      stored = {}
    }
  }
  const form = emptyAgentParametersForm()
  const quotas = asRecord(stored[AGENT_QUOTA_PARAMETER])
  for (const [key, fallback] of Object.entries(defaults)) {
    if (key === AGENT_QUOTA_PARAMETER) {
      for (const [profile, cap] of Object.entries(asRecord(fallback))) {
        form.maxConsultas[profile] = agentParameterText(profile in quotas ? quotas[profile] : cap)
      }
      continue
    }
    form.values[key] = agentParameterText(stored[key] ?? fallback)
  }
  return form
}

/**
 * Texto editable → número del contrato. Vacío o no numérico viaja como nulo:
 * la regla de qué es válido es del motor, que responde con su mensaje.
 */
function numberFromText(text: string): number | null {
  if (!text.trim()) return null
  const value = Number(text)
  return Number.isFinite(value) ? value : null
}

/**
 * Un campo escalar del contrato: `true`/`false` viajan como booleano (un
 * parámetro booleano del motor no puede volver como nulo y resetearse a su
 * default en cada guardado); el resto, como número.
 */
function scalarFromText(text: string): number | boolean | null {
  const trimmed = text.trim()
  if (trimmed === 'true') return true
  if (trimmed === 'false') return false
  return numberFromText(text)
}

function numbersFromList(text: string): Array<number | null> {
  return text
    .split(',')
    .map((item) => item.trim())
    .filter(Boolean)
    .map(numberFromText)
}

/**
 * El `parameters` que viaja al motor: el mismo JSON que se guarda y que
 * `research_parameters_validate` valida. Acá no hay reglas —rangos, escalera
 * decreciente, perfiles conocidos— porque esas son del motor.
 */
export function agentParametersJson(form: AgentParametersForm): Record<string, unknown> {
  const parameters: Record<string, unknown> = {}
  for (const [key, text] of Object.entries(form.values)) {
    parameters[key] = AGENT_LIST_PARAMETERS.has(key)
      ? numbersFromList(text)
      : AGENT_CHOICE_PARAMETERS.has(key)
        ? text.trim() || null
        : scalarFromText(text)
  }
  parameters[AGENT_QUOTA_PARAMETER] = Object.fromEntries(
    Object.entries(form.maxConsultas).map(([profile, text]) => [profile, numberFromText(text)])
  )
  return parameters
}

/**
 * Tauri `invoke` rechaza con el string del backend, no con `Error`;
 * ese mensaje es el que hay que mostrar.
 */
export function describeBackendError(error: unknown, fallback: () => string): string {
  if (error instanceof Error && error.message.trim()) return error.message
  if (typeof error === 'string' && error.trim()) return error
  return fallback()
}
