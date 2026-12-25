/** @vitest-environment jsdom */

import { cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/svelte'
import { save } from '@tauri-apps/plugin-dialog'
import { writeFile } from '@tauri-apps/plugin-fs'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { locale, t } from '$lib/i18n'

const { invokeMock, storeRef, navigateMock } = vi.hoisted(() => ({
  invokeMock: vi.fn(),
  navigateMock: vi.fn(),
  storeRef: {
    current: {
      items: { findById: vi.fn().mockResolvedValue(null) },
      collections: { findById: vi.fn().mockResolvedValue(null) },
      assets: { findByItem: vi.fn().mockResolvedValue([]) },
      ragChunks: { findById: vi.fn().mockResolvedValue(null) },
    },
  },
}))

vi.mock('@tauri-apps/api/core', () => ({
  invoke: invokeMock,
  // La vista previa pasa el path del asset por `convertFileSrc`; sin esto el
  // preview de las pruebas de fuente citada no tendría con qué compararse.
  convertFileSrc: (path: string) => `asset://${path}`,
}))

vi.mock('$lib/db', () => ({
  getStore: () => storeRef.current,
}))

vi.mock('$lib/pane-context', () => ({
  getNavigation: () => ({
    current: { name: 'investigation' },
    navigate: navigateMock,
    subscribe(run: (value: unknown) => void) {
      run({ current: { name: 'investigation' } })
      return () => {}
    },
  }),
  getPaneId: () => 'pane-test',
}))

vi.mock('@entropia/ui', async () => {
  const actual = await vi.importActual<typeof import('@entropia/ui')>('@entropia/ui')
  const MockButton = (await import('./__mocks__/MockButton.svelte')).default
  const MockActionIcon = (await import('./__mocks__/MockActionIcon.svelte')).default
  return {
    ...actual,
    Button: MockButton,
    ActionIcon: MockActionIcon,
  }
})

import InvestigationView from './InvestigationView.svelte'

// El item citado, resuelto por `store.assets.findByItem` en `openSourcePath`
// y en la resolución del chunk citado (`resolveCitedPath`).
function createStore(overrides: {
  item?: { id: string; collectionId: string; title: string } | null
  collection?: { id: string; name: string } | null
  assets?: Array<{ id: string; path: string; itemId: string }>
  chunk?: { id: string; assetId: string; itemId: string } | null
}) {
  return {
    items: { findById: vi.fn().mockResolvedValue(overrides.item ?? null) },
    collections: { findById: vi.fn().mockResolvedValue(overrides.collection ?? null) },
    assets: { findByItem: vi.fn().mockResolvedValue(overrides.assets ?? []) },
    ragChunks: { findById: vi.fn().mockResolvedValue(overrides.chunk ?? null) },
  }
}

const HUGE_MARKER = 'UNIQUE-ARCHIVE-MARKER-SHOULD-NOT-PAINT'

function detailPayload() {
  return {
    job: {
      id: 'job-65972-0',
      question:
        'Realizar una investigación sobre la organización y la lucha de los y las obreras del pescado en los años 1960-1970',
      status: 'paused',
      close_reason: null,
      phase: 'verification',
      llm_calls: 21,
      max_llm_calls: 40,
      cost: 0.5,
      max_cost: 2,
    },
    events: [],
    artifacts: [
      {
        id: 'art-archive',
        kind: 'archive',
        version: 1,
        obsolete: false,
        content: {
          summary: 'lote',
          marker: HUGE_MARKER,
          evidence: 'x'.repeat(50_000),
        },
      },
    ],
    gates: [],
    sources: [],
  }
}

/** Un job frenado en la ronda de preguntas, todavía sin responder. */
function rondaAbiertaPayload() {
  return {
    ...detailPayload(),
    job: { ...detailPayload().job, status: 'awaiting_human', phase: 'clarification' },
    artifacts: [
      {
        id: 'art-round',
        kind: 'clarification_round',
        version: 1,
        obsolete: false,
        content: {
          questions: [
            {
              id: 'q1',
              axis: 'Período',
              text: '¿Qué recorte temporal delimita el informe?',
              rationale: 'Cambia el plan',
            },
            {
              id: 'q2',
              axis: 'Fuentes',
              text: '¿Qué tipos documentales deben pesar más?',
              rationale: 'Cambia el plan',
            },
          ],
        },
      },
    ],
    gates: [
      {
        id: 'gate-round',
        kind: 'clarification_round',
        artifact_id: 'art-round',
        status: 'pending',
      },
    ],
  }
}

/** La ronda abierta, con el diseño vigente a la vista. */
function rondaConDisenoPayload() {
  const base = rondaAbiertaPayload()
  return {
    ...base,
    artifacts: [
      {
        id: 'art-design',
        kind: 'design',
        version: 1,
        obsolete: false,
        content: {
          hypothesis: 'La huelga de 1966 reorganizó la comisión interna',
          scope: 'Mar del Plata, 1965-1967',
          closing_criteria: ['Actas del plenario', 'Prensa gremial'],
        },
      },
      ...base.artifacts,
    ],
  }
}

/** Un job frenado en el gate del plan final, después de la ronda. */
function gatePlanPayload() {
  const base = detailPayload()
  return {
    ...base,
    job: { ...base.job, status: 'awaiting_human', phase: 'execution' },
    artifacts: [
      {
        id: 'art-plan-2',
        kind: 'plan',
        version: 2,
        obsolete: false,
        content: {
          queries: ['huelga pescado 1966', 'comisión interna SOIP'],
          bibliography_queries: ['historia sindical Mar del Plata'],
          retrieval_limit: 8,
        },
      },
    ],
    gates: [
      {
        id: 'gate-plan',
        kind: 'plan',
        artifact_id: 'art-plan-2',
        stage_id: 'art-plan-2',
        status: 'pending',
      },
    ],
  }
}

afterEach(() => {
  cleanup()
  vi.useRealTimers()
  // El diálogo y la escritura son mocks del módulo, compartidos por el archivo:
  // una ruta devuelta en una prueba se filtra a la siguiente si no se limpian.
  vi.mocked(save).mockReset()
  vi.mocked(writeFile).mockReset()
})

describe('InvestigationView', () => {
  beforeEach(() => {
    locale.set('es')
    invokeMock.mockReset()
    navigateMock.mockClear()
    storeRef.current = createStore({})
  })

  it('shows the job instead of loading when get is slower than the poll interval', async () => {
    vi.useFakeTimers()
    invokeMock.mockImplementation(
      () =>
        new Promise((resolve) => {
          setTimeout(() => resolve(detailPayload()), 2000)
        })
    )

    render(InvestigationView, {
      props: { jobId: 'job-65972-0', title: 'Investigación sobre obreras' },
    })

    expect(screen.getByRole('heading', { name: 'Investigación sobre obreras' })).toBeInTheDocument()

    await vi.advanceTimersByTimeAsync(10_000)

    expect(screen.queryByText('Preparando…')).not.toBeInTheDocument()
    expect(screen.getByText('Continuar')).toBeInTheDocument()
  })

  it('heads the page with the job title and leaves the question to the chat', async () => {
    const payload = detailPayload()
    const question = payload.job.question
    invokeMock.mockResolvedValue({
      ...payload,
      job: { ...payload.job, title: 'Obreras del pescado' },
    })

    render(InvestigationView, {
      props: { jobId: 'job-65972-0', title: 'Obreras del pescado' },
    })

    await waitFor(() => {
      expect(screen.getByText('Continuar')).toBeInTheDocument()
    })
    expect(screen.getByRole('heading', { level: 1 })).toHaveTextContent('Obreras del pescado')
    expect(screen.queryByRole('heading', { name: question })).not.toBeInTheDocument()
    expect(screen.getByText(question)).toBeInTheDocument()
  })

  it('muestra la ronda de preguntas y la responde en vez de aprobar un gate', async () => {
    invokeMock.mockResolvedValue(rondaAbiertaPayload())

    render(InvestigationView, {
      props: { jobId: 'job-65972-0', title: 'Investigación' },
    })

    await waitFor(() => {
      expect(screen.getByText('¿Qué recorte temporal delimita el informe?')).toBeInTheDocument()
    })
    expect(screen.getByText('¿Qué tipos documentales deben pesar más?')).toBeInTheDocument()

    const campos = screen.getAllByRole('textbox')
    await fireEvent.input(campos[0]!, { target: { value: '1965-1966' } })

    invokeMock.mockClear()
    await fireEvent.click(screen.getByText('Responder y seguir'))

    await waitFor(() => {
      expect(invokeMock).toHaveBeenCalledWith('research_request', {
        request: {
          op: 'answer',
          job_id: 'job-65972-0',
          answers: [
            { id: 'q1', text: '1965-1966' },
            { id: 'q2', text: '' },
          ],
        },
      })
    })
  })

  it('no envía una ronda entera en blanco', async () => {
    invokeMock.mockResolvedValue(rondaAbiertaPayload())

    render(InvestigationView, {
      props: { jobId: 'job-65972-0', title: 'Investigación' },
    })

    await waitFor(() => {
      expect(screen.getByText('Responder y seguir')).toBeInTheDocument()
    })

    invokeMock.mockClear()
    await fireEvent.click(screen.getByText('Responder y seguir'))

    // El encuadre del informe depende de esto: sin ninguna respuesta no se
    // manda nada al motor y se explica por qué, junto al botón: la ronda es
    // larga y un aviso arriba de la página queda fuera de la vista.
    expect(invokeMock).not.toHaveBeenCalled()
    const ronda = screen.getByText('Responder y seguir').closest('article')!
    expect(within(ronda).getByRole('alert')).toHaveTextContent(
      'Respondé al menos una pregunta: el encuadre del informe depende de esto.'
    )
  })

  it('la ronda muestra el diseño y, editado, lo manda junto con las respuestas', async () => {
    invokeMock.mockResolvedValue(rondaConDisenoPayload())

    render(InvestigationView, {
      props: { jobId: 'job-65972-0', title: 'Investigación' },
    })

    // El diseño se lee antes de responder: editarlo es la forma de rechazarlo.
    await waitFor(() => {
      expect(screen.getByText('Diseño de la investigación')).toBeInTheDocument()
    })
    expect(screen.getByText('La huelga de 1966 reorganizó la comisión interna')).toBeInTheDocument()
    expect(screen.getByText('Mar del Plata, 1965-1967')).toBeInTheDocument()
    expect(screen.getByText('Actas del plenario')).toBeInTheDocument()

    await fireEvent.click(screen.getByText('Editar diseño'))
    await fireEvent.input(screen.getByLabelText('Hipótesis'), {
      target: { value: 'La huelga de 1966 dividió a la comisión interna' },
    })
    await fireEvent.input(screen.getByLabelText('Criterios de cierre, uno por línea'), {
      target: { value: 'Actas del plenario\n\n  Prensa gremial  \nTestimonios' },
    })
    await fireEvent.input(screen.getByLabelText(/Qué recorte temporal delimita el informe/), {
      target: { value: '1965-1966' },
    })

    invokeMock.mockClear()
    await fireEvent.click(screen.getByText('Responder y seguir'))

    await waitFor(() => {
      expect(invokeMock).toHaveBeenCalledWith('research_request', {
        request: {
          op: 'answer',
          job_id: 'job-65972-0',
          answers: [
            { id: 'q1', text: '1965-1966' },
            { id: 'q2', text: '' },
          ],
          design: {
            hypothesis: 'La huelga de 1966 dividió a la comisión interna',
            scope: 'Mar del Plata, 1965-1967',
            closing_criteria: ['Actas del plenario', 'Prensa gremial', 'Testimonios'],
          },
        },
      })
    })
  })

  it('un diseño editado con campos vacíos no se manda', async () => {
    invokeMock.mockResolvedValue(rondaConDisenoPayload())

    render(InvestigationView, {
      props: { jobId: 'job-65972-0', title: 'Investigación' },
    })

    await waitFor(() => {
      expect(screen.getByText('Editar diseño')).toBeInTheDocument()
    })
    await fireEvent.click(screen.getByText('Editar diseño'))
    await fireEvent.input(screen.getByLabelText('Alcance'), { target: { value: '   ' } })
    await fireEvent.input(screen.getByLabelText(/Qué recorte temporal delimita el informe/), {
      target: { value: '1965-1966' },
    })

    invokeMock.mockClear()
    await fireEvent.click(screen.getByText('Responder y seguir'))

    expect(invokeMock).not.toHaveBeenCalled()
    const ronda = screen.getByText('Responder y seguir').closest('article')!
    expect(within(ronda).getByRole('alert')).toHaveTextContent(
      'Completá la hipótesis, el alcance y al menos un criterio de cierre.'
    )
  })

  it('el gate del plan muestra las búsquedas y «Aprobar y buscar» manda la decisión', async () => {
    const base = gatePlanPayload()
    invokeMock.mockResolvedValue({
      ...base,
      // El motor avisa cuando las respuestas no cambiaron el plan.
      events: [
        { id: 'ev-1', kind: 'clarification_answered', payload: {}, timestamp: 1 },
        {
          id: 'ev-2',
          kind: 'role_warning',
          payload: {
            role: 'investigador_principal',
            code: 'plan_unchanged',
            error:
              'la replanificación no cambió el plan: el encuadre respondido no dejó huella en las consultas',
          },
          timestamp: 2,
        },
      ],
    })

    render(InvestigationView, {
      props: { jobId: 'job-65972-0', title: 'Investigación' },
    })

    await waitFor(() => {
      expect(screen.getByText('Búsquedas antes de ir al corpus')).toBeInTheDocument()
    })
    const busquedas = screen.getAllByRole('list', { name: 'Búsquedas' })[0]!
    expect(busquedas.tagName).toBe('OL')
    expect(busquedas).toHaveTextContent('huelga pescado 1966')
    expect(busquedas).toHaveTextContent('comisión interna SOIP')
    expect(screen.getByText('historia sindical Mar del Plata')).toBeInTheDocument()
    expect(screen.getByText(/Tus respuestas no cambiaron el plan/)).toBeInTheDocument()
    // Rechazar sin corregir no lleva a ningún estado útil: no se ofrece.
    expect(screen.queryByText('Rechazar')).not.toBeInTheDocument()

    invokeMock.mockClear()
    await fireEvent.click(screen.getByText('Aprobar y buscar'))

    await waitFor(() => {
      expect(invokeMock).toHaveBeenCalledWith('research_request', {
        request: { op: 'decision', job_id: 'job-65972-0', gate_id: 'gate-plan', approve: true },
      })
    })
  })

  it('«Guardar y buscar» manda las búsquedas editadas y muestra el rechazo del motor', async () => {
    invokeMock.mockImplementation((_cmd: string, args: { request?: { op?: string } }) => {
      if (args?.request?.op === 'revise') {
        // Tauri rechaza con el string del backend; la interfaz no conoce el tope.
        return Promise.reject('Plan fuera de límites: como máximo 2 consultas')
      }
      return Promise.resolve(gatePlanPayload())
    })

    render(InvestigationView, {
      props: { jobId: 'job-65972-0', title: 'Investigación' },
    })

    await waitFor(() => {
      expect(screen.getByText('Editar búsquedas')).toBeInTheDocument()
    })
    await fireEvent.click(screen.getByText('Editar búsquedas'))

    const busquedas = screen.getByLabelText('Búsquedas, una por línea') as HTMLTextAreaElement
    expect(busquedas.value).toBe('huelga pescado 1966\ncomisión interna SOIP')
    await fireEvent.input(busquedas, {
      target: { value: 'huelga pescado 1966\n\n  despidos SOIP  \nplenario de delegadas' },
    })
    await fireEvent.input(screen.getByLabelText('Consultas bibliográficas, una por línea'), {
      target: { value: '' },
    })

    invokeMock.mockClear()
    await fireEvent.click(screen.getByText('Guardar y buscar'))

    // Solo cambian las búsquedas: el límite de recuperación es el del plan vigente.
    await waitFor(() => {
      expect(invokeMock).toHaveBeenCalledWith('research_request', {
        request: {
          op: 'revise',
          job_id: 'job-65972-0',
          artifact_id: 'art-plan-2',
          content: {
            queries: ['huelga pescado 1966', 'despidos SOIP', 'plenario de delegadas'],
            bibliography_queries: [],
            retrieval_limit: 8,
          },
        },
      })
    })
    await waitFor(() => {
      expect(screen.getByText('Plan fuera de límites: como máximo 2 consultas')).toBeInTheDocument()
    })
  })

  it('pinta cobertura, pasajes y fuentes como estructura, no como markdown aplastado', async () => {
    const base = detailPayload()
    invokeMock.mockResolvedValue({
      ...base,
      job: { ...base.job, status: 'done', phase: 'report' },
      artifacts: [
        {
          id: 'art-report',
          kind: 'report',
          version: 1,
          obsolete: false,
          content: {
            markdown: '# Informe\n\n| Colección | Items |\n|---|---|',
            report: {
              title: 'Organización del conflicto',
              references: [
                {
                  n: 1,
                  evidence_id: 'e1',
                  item_id: 'item-1',
                  chunk_id: 'ragchk-abc',
                  collection: 'Conflicto SOIP 1965-66',
                  title: '65-04-12-b',
                  date: '1965-04-12',
                  start: 0,
                  end: 800,
                },
              ],
              sections: [
                {
                  title: 'Hechos',
                  text: 'El plenario dispuso un paro general.',
                  claim_ids: ['c1'],
                  quotes: [
                    {
                      n: 1,
                      evidence_id: 'e1',
                      item_id: 'item-1',
                      chunk_id: 'ragchk-abc',
                      collection: 'Conflicto SOIP 1965-66',
                      title: '65-04-12-b',
                      date: '1965-04-12',
                      text: 'dispuso un paro general por tres horas',
                      start: 133,
                      end: 171,
                    },
                  ],
                },
              ],
            },
            coverage: {
              collections: [
                {
                  id: 'c-conflicto',
                  name: 'Conflicto SOIP 1965-66',
                  items: 148,
                  items_with_chunks: 12,
                  chunks: 40,
                },
              ],
            },
            coverage_warning: { sufficient: true },
            archive_limitations: [{ text: 'Marzo con cobertura fragmentaria' }],
            role_warnings: [],
            profile: { id: 'general', name: 'Informe general', bias: 'Sin priorización temática.' },
          },
        },
      ],
    })

    render(InvestigationView, {
      props: { jobId: 'job-65972-0', title: 'Investigación' },
    })

    await waitFor(() => {
      expect(screen.getByText('Organización del conflicto')).toBeInTheDocument()
    })

    // La cobertura es una tabla de verdad, no una fila de pipes.
    expect(screen.getByRole('table')).toBeInTheDocument()
    expect(screen.getByRole('columnheader', { name: 'Colección' })).toBeInTheDocument()
    expect(screen.getByRole('rowheader', { name: 'Total' })).toBeInTheDocument()

    // El pasaje se reproduce completo y su referencia queda al lado.
    expect(screen.getByText('dispuso un paro general por tres horas')).toBeInTheDocument()
    expect(screen.getByText('chars 133–171')).toBeInTheDocument()

    // Y las fuentes citadas son elementos accionables, no un párrafo pegado.
    expect(screen.getByText('Fuentes citadas')).toBeInTheDocument()
    // Dos veces: al pie del pasaje y en la lista de fuentes citadas.
    expect(screen.getAllByText('Conflicto SOIP 1965-66 · 65-04-12-b · 1965-04-12')).toHaveLength(2)

    // El sesgo del perfil se declara junto a la cobertura.
    expect(screen.getByText(/Sin priorización temática/)).toBeInTheDocument()

    // La consulta encabeza el informe: el ítem inmediatamente debajo del
    // título, no un globo de chat aparte por encima de la respuesta.
    const informe = document.querySelector('.investigation-chat__report')
    const orden = [...(informe?.children ?? [])].map((bloque) => bloque.className)
    expect(orden[0]).toContain('report__header')
    expect(orden[1]).toContain('report__query')
    expect(informe?.querySelector('.report__header .report__title')?.textContent).toBe(
      'Organización del conflicto'
    )
    expect(screen.getByText('Consulta')).toBeInTheDocument()

    // Y por lo tanto la pregunta se lee una sola vez en toda la página.
    expect(screen.getAllByText(base.job.question)).toHaveLength(1)
    expect(document.querySelector('.investigation-chat__message--user')).toBeNull()
  })

  /**
   * El informe se descarga con el mismo botón y los mismos tres formatos que
   * Escritura. Lo que se escribe es el markdown canónico del artefacto con la
   * consulta al frente — lo mismo que se lee en pantalla.
   */
  it('descarga el informe en markdown con la consulta al frente', async () => {
    const base = detailPayload()
    invokeMock.mockResolvedValue({
      ...base,
      job: { ...base.job, status: 'done', phase: 'report' },
      artifacts: [
        {
          id: 'art-report',
          kind: 'report',
          version: 1,
          obsolete: false,
          content: {
            markdown: '# Organización del conflicto\n\n## Hechos\n\nEl plenario dispuso un paro.',
            report: {
              title: 'Organización del conflicto',
              references: [],
              sections: [{ title: 'Hechos', text: 'El plenario dispuso un paro.', quotes: [] }],
            },
          },
        },
      ],
    })
    vi.mocked(save).mockResolvedValue('C:/tmp/Organización del conflicto.md')

    render(InvestigationView, { props: { jobId: 'job-65972-0', title: 'Investigación' } })
    await waitFor(() => {
      expect(screen.getByText('Organización del conflicto')).toBeInTheDocument()
    })

    await fireEvent.click(screen.getByRole('button', { name: t('writing.download') }))
    await fireEvent.click(screen.getByRole('menuitem', { name: t('writing.downloadMarkdown') }))

    await waitFor(() => {
      expect(vi.mocked(writeFile)).toHaveBeenCalledOnce()
    })
    // El nombre por defecto sale del título del informe, no del id del trabajo.
    expect(vi.mocked(save).mock.calls[0]?.[0]).toMatchObject({
      defaultPath: 'Organización del conflicto.md',
    })

    const [, bytes] = vi.mocked(writeFile).mock.calls[0] ?? []
    const escrito = new TextDecoder().decode(bytes as Uint8Array)
    expect(escrito).toContain('# Organización del conflicto')
    expect(escrito).toContain(`## Consulta\n\n${base.job.question}`)
    expect(escrito).toContain('El plenario dispuso un paro.')

    // Y lo que se guardó se dice, con la ruta: el menú que lo empezó ya cerró.
    expect(screen.getByRole('status').textContent).toContain('C:/tmp/Organización del conflicto.md')
  })

  it('al tocar una cita, la fuente se abre en el panel de la derecha', async () => {
    const base = detailPayload()
    const conInforme = {
      ...base,
      job: { ...base.job, status: 'done', phase: 'report' },
      sources: [{ item_id: 'item-1', title: '65-04-12-b' }],
      artifacts: [
        {
          id: 'art-report',
          kind: 'report',
          version: 1,
          obsolete: false,
          content: {
            report: {
              title: 'Organización del conflicto',
              references: [],
              sections: [
                {
                  title: 'Hechos',
                  text: 'El plenario dispuso un paro general.',
                  claim_ids: ['c1'],
                  quotes: [
                    {
                      n: 1,
                      evidence_id: 'e1',
                      item_id: 'item-1',
                      chunk_id: 'ragchk-abc',
                      collection: 'Conflicto SOIP 1965-66',
                      title: '65-04-12-b',
                      date: '1965-04-12',
                      text: 'dispuso un paro general por tres horas',
                      start: 133,
                      end: 171,
                    },
                  ],
                },
              ],
            },
            coverage: { collections: [] },
            coverage_warning: { sufficient: true },
            archive_limitations: [],
            role_warnings: [],
          },
        },
      ],
    }

    invokeMock.mockImplementation((_cmd: string, args: { request?: { op?: string } }) => {
      if (args?.request?.op === 'source') {
        return Promise.resolve({ sources: [{ path: 'escaneos/65-04-12-b.pdf', page: 2 }] })
      }
      return Promise.resolve(conInforme)
    })

    render(InvestigationView, {
      props: { jobId: 'job-65972-0', title: 'Investigación' },
    })

    await waitFor(() => {
      expect(screen.getByText('dispuso un paro general por tres horas')).toBeInTheDocument()
    })

    // Antes de tocar nada no hay panel: el informe ocupa todo el ancho.
    expect(screen.queryByRole('complementary', { name: 'Fuente' })).not.toBeInTheDocument()
    expect(document.querySelector('.investigation-view__body--with-source')).toBeNull()

    const citaBoton = screen.getByText('dispuso un paro general por tres horas').closest('button')!
    await fireEvent.click(citaBoton)
    expect(screen.getByRole('complementary', { name: 'Fuente' })).toBeInTheDocument()
    expect(document.querySelector('.investigation-view__body--with-source')).not.toBeNull()

    // La cita pide su fuente por item_id, no por coincidencia de título.
    await waitFor(() => {
      expect(invokeMock).toHaveBeenCalledWith('research_request', {
        request: { op: 'source', job_id: 'job-65972-0', item_id: 'item-1' },
      })
    })

    // Y el documento queda accionable en el panel, sin salir de la vista.
    await waitFor(() => {
      expect(screen.getByText('Abrir el documento · p. 2')).toBeInTheDocument()
    })

    // Se pliega a la derecha: el informe recupera el ancho y el foco vuelve
    // a la cita que abrió el panel, no se pierde en el body.
    await fireEvent.click(screen.getByRole('button', { name: 'Cerrar fuente' }))
    expect(screen.queryByRole('complementary', { name: 'Fuente' })).not.toBeInTheDocument()
    expect(document.querySelector('.investigation-view__body--with-source')).toBeNull()
    expect(document.activeElement).toBe(citaBoton)

    // Y otra cita (o la misma) lo vuelve a abrir.
    await fireEvent.click(citaBoton)
    expect(screen.getByRole('complementary', { name: 'Fuente' })).toBeInTheDocument()
  })

  it('una fuente con varios archivos sin página abre solo el que corresponde al chunk citado', async () => {
    const base = detailPayload()
    const conInforme = {
      ...base,
      job: { ...base.job, status: 'done', phase: 'report' },
      sources: [{ item_id: 'item-2', title: '66-58' }],
      artifacts: [
        {
          id: 'art-report',
          kind: 'report',
          version: 1,
          obsolete: false,
          content: {
            report: {
              title: 'Picapedreros',
              references: [],
              sections: [
                {
                  title: 'Hechos',
                  text: 'Convenio de la rama picapedreros.',
                  claim_ids: ['c1'],
                  quotes: [
                    {
                      n: 1,
                      evidence_id: 'e1',
                      item_id: 'item-2',
                      // El fragmento citado sale del segundo asset del item.
                      chunk_id: 'ragchk-def',
                      collection: 'Resoluciones SOIP',
                      title: '66-58',
                      text: 'rama picapedreros de Mar del Plata',
                      start: 0,
                      end: 800,
                    },
                  ],
                },
              ],
            },
            coverage: { collections: [] },
            coverage_warning: { sufficient: true },
            archive_limitations: [],
            role_warnings: [],
          },
        },
      ],
    }

    // Un item cargado como dos imágenes (una por hoja) llega sin número de
    // página en ninguna: antes, cada archivo del item se mostraba como un
    // botón — absurdo con un PDF de 2000 páginas. El chunk citado pertenece
    // a un solo asset (page_2), así que solo ese path debe quedar accionable.
    storeRef.current = createStore({
      item: { id: 'item-2', collectionId: 'coll-1', title: '66-58' },
      collection: { id: 'coll-1', name: 'Resoluciones SOIP' },
      assets: [
        { id: 'asset-page-1', itemId: 'item-2', path: 'assets/66-58_page_1.png' },
        { id: 'asset-page-2', itemId: 'item-2', path: 'assets/66-58_page_2.png' },
      ],
      chunk: { id: 'ragchk-def', assetId: 'asset-page-2', itemId: 'item-2' },
    })
    invokeMock.mockImplementation((_cmd: string, args: { request?: { op?: string } }) => {
      if (args?.request?.op === 'source') {
        return Promise.resolve({
          sources: [
            { path: 'assets/66-58_page_1.png', page: null },
            { path: 'assets/66-58_page_2.png', page: null },
          ],
        })
      }
      return Promise.resolve(conInforme)
    })

    render(InvestigationView, {
      props: { jobId: 'job-65972-0', title: 'Investigación' },
    })

    await waitFor(() => {
      expect(screen.getByText('rama picapedreros de Mar del Plata')).toBeInTheDocument()
    })
    await fireEvent.click(screen.getByText('rama picapedreros de Mar del Plata'))

    // Un único botón, sin numeración — nunca una lista de todos los archivos.
    await waitFor(() => {
      expect(screen.getAllByText('Abrir el documento')).toHaveLength(1)
    })
    expect(screen.queryByText(/1\/2|2\/2/)).not.toBeInTheDocument()

    // Y la vista previa es la del asset del chunk citado (page_2), no la
    // del primer archivo del item.
    await waitFor(() => {
      const img = document.querySelector('.investigation-source__preview img')
      expect(img?.getAttribute('src')).toBe('asset://assets/66-58_page_2.png')
    })

    await fireEvent.click(screen.getByText('Abrir el documento'))

    // Y abre el documento del mismo asset (page_2), no el primero del item.
    await waitFor(() => {
      expect(navigateMock).toHaveBeenCalledWith(
        expect.objectContaining({ assetId: 'asset-page-2', assetLabel: '66-58_page_2.png' })
      )
    })
  })

  it('un chunk que ya no existe (reindexado) muestra un único botón con el primer archivo', async () => {
    const base = detailPayload()
    const conInforme = {
      ...base,
      job: { ...base.job, status: 'done', phase: 'report' },
      sources: [{ item_id: 'item-3', title: '70-12' }],
      artifacts: [
        {
          id: 'art-report',
          kind: 'report',
          version: 1,
          obsolete: false,
          content: {
            report: {
              title: 'Reindexado',
              references: [],
              sections: [
                {
                  title: 'Hechos',
                  text: 'El sindicato renovó el convenio en la asamblea de mayo.',
                  claim_ids: ['c1'],
                  quotes: [
                    {
                      n: 1,
                      evidence_id: 'e1',
                      item_id: 'item-3',
                      // El chunk que citó este informe ya no está en la base:
                      // el reindexado le cambió el id.
                      chunk_id: 'ragchk-borrado',
                      collection: 'Resoluciones SOIP',
                      title: '70-12',
                      text: 'renovó el convenio por dos años más',
                      start: 0,
                      end: 800,
                    },
                  ],
                },
              ],
            },
            coverage: { collections: [] },
            coverage_warning: { sufficient: true },
            archive_limitations: [],
            role_warnings: [],
          },
        },
      ],
    }

    // ragChunks.findById resuelve null (chunk no encontrado): el store por
    // defecto de beforeEach ya lo hace, así que no hace falta pisarlo — solo
    // los dos assets del item, para no confundir el fallback con un acierto.
    storeRef.current = createStore({
      assets: [
        { id: 'asset-a', itemId: 'item-3', path: 'assets/70-12_page_1.png' },
        { id: 'asset-b', itemId: 'item-3', path: 'assets/70-12_page_2.png' },
      ],
    })
    invokeMock.mockImplementation((_cmd: string, args: { request?: { op?: string } }) => {
      if (args?.request?.op === 'source') {
        return Promise.resolve({
          sources: [
            { path: 'assets/70-12_page_1.png', page: null },
            { path: 'assets/70-12_page_2.png', page: null },
          ],
        })
      }
      return Promise.resolve(conInforme)
    })

    render(InvestigationView, {
      props: { jobId: 'job-65972-0', title: 'Investigación' },
    })

    await waitFor(() => {
      expect(screen.getByText('renovó el convenio por dos años más')).toBeInTheDocument()
    })
    await fireEvent.click(screen.getByText('renovó el convenio por dos años más'))

    // Sin el chunk, cae al primer archivo del item — un único botón, nunca
    // la lista entera.
    await waitFor(() => {
      expect(screen.getAllByText('Abrir el documento')).toHaveLength(1)
    })
    expect(screen.queryByText(/1\/2|2\/2/)).not.toBeInTheDocument()
  })

  it('un informe viejo, sin item_id en la cita, resuelve la fuente por título', async () => {
    const base = detailPayload()
    // Artefacto anterior a que la cita llevara su item: sin `item_id`.
    const informeViejo = {
      ...base,
      job: { ...base.job, status: 'done', phase: 'report' },
      sources: [{ item_id: 'item-9', title: 'A_y_J_2016-01-13-105442' }],
      artifacts: [
        {
          id: 'art-report',
          kind: 'report',
          version: 1,
          obsolete: false,
          content: {
            report: {
              title: 'Trayectoria',
              references: [],
              sections: [
                {
                  title: 'Hechos',
                  text: 'Testimonio sobre el convenio.',
                  claim_ids: ['c1'],
                  quotes: [
                    {
                      n: 9,
                      evidence_id: 'e9',
                      chunk_id: 'ragchk-2786',
                      collection: 'Voces',
                      title: 'A_y_J_2016-01-13-105442',
                      text: 'Es contra el convenio Crocito',
                      start: 9206,
                      end: 9809,
                    },
                  ],
                },
              ],
            },
            coverage: { collections: [] },
            coverage_warning: { sufficient: true },
            archive_limitations: [],
            role_warnings: [],
          },
        },
      ],
    }

    invokeMock.mockImplementation((_cmd: string, args: { request?: { op?: string } }) => {
      if (args?.request?.op === 'source') {
        return Promise.resolve({ sources: [{ path: 'voces/entrevista.mp3', page: null }] })
      }
      return Promise.resolve(informeViejo)
    })

    render(InvestigationView, {
      props: { jobId: 'job-65972-0', title: 'Investigación' },
    })

    await waitFor(() => {
      expect(screen.getByText('Es contra el convenio Crocito')).toBeInTheDocument()
    })

    await fireEvent.click(screen.getByText('Es contra el convenio Crocito'))

    // Sin `item_id` en la cita, el item sale de las fuentes del job por
    // título: un informe viejo no queda con sus fuentes rotas.
    await waitFor(() => {
      expect(invokeMock).toHaveBeenCalledWith('research_request', {
        request: { op: 'source', job_id: 'job-65972-0', item_id: 'item-9' },
      })
    })
    expect(screen.queryByText('Falta item_id')).not.toBeInTheDocument()
  })

  it('does not dump archive JSON into the document until the artifact is opened', async () => {
    invokeMock.mockResolvedValue(detailPayload())

    render(InvestigationView, {
      props: { jobId: 'job-65972-0', title: 'Investigación' },
    })

    await waitFor(() => {
      expect(screen.getByText('Continuar')).toBeInTheDocument()
    })

    expect(screen.queryByText(HUGE_MARKER, { exact: false })).not.toBeInTheDocument()
  })

  // ==========================================================================
  // Ajustar el presupuesto.
  //
  // Cuando una investigación agota su techo de llamadas, el motor la pasa de
  // `running` a `paused` y deja el error registrado. Pausar y continuar ya
  // estaban en la barra; el eslabón del medio no. Sin él, «Continuar» choca
  // contra el mismo techo y vuelve a pausar, en bucle, con todo lo ya
  // investigado —y pagado— adentro.
  // ==========================================================================
  describe('ajustar el presupuesto', () => {
    function corriendoPayload() {
      return { ...detailPayload(), job: { ...detailPayload().job, status: 'running' } }
    }

    async function abrirEditor() {
      render(InvestigationView, {
        props: { jobId: 'job-65972-0', title: 'Investigación' },
      })
      await waitFor(() => {
        expect(screen.getByText('Ajustar presupuesto')).toBeInTheDocument()
      })
      await fireEvent.click(screen.getByText('Ajustar presupuesto'))
    }

    it('abre el editor con el techo actual y manda el nuevo al motor', async () => {
      invokeMock.mockResolvedValue(detailPayload())
      await abrirEditor()

      const llamadas = screen.getByLabelText('Llamadas LLM') as HTMLInputElement
      const costo = screen.getByLabelText('Costo máximo') as HTMLInputElement
      expect(llamadas.value).toBe('40')
      expect(costo.value).toBe('2')

      await fireEvent.input(llamadas, { target: { value: '80' } })
      invokeMock.mockClear()
      await fireEvent.click(screen.getByText('Guardar presupuesto'))

      await waitFor(() => {
        expect(invokeMock).toHaveBeenCalledWith('research_request', {
          request: {
            op: 'update_budget',
            job_id: 'job-65972-0',
            max_llm_calls: 80,
            max_cost: 2,
          },
        })
      })
    })

    it('un costo máximo vacío viaja como sin límite', async () => {
      invokeMock.mockResolvedValue(detailPayload())
      await abrirEditor()

      await fireEvent.input(screen.getByLabelText('Costo máximo'), { target: { value: '' } })
      invokeMock.mockClear()
      await fireEvent.click(screen.getByText('Guardar presupuesto'))

      await waitFor(() => {
        expect(invokeMock).toHaveBeenCalledWith('research_request', {
          request: {
            op: 'update_budget',
            job_id: 'job-65972-0',
            max_llm_calls: 40,
            max_cost: null,
          },
        })
      })
    })

    it('muestra lo ya consumido, que es el piso del techo nuevo', async () => {
      // El motor rechaza un límite por debajo de lo gastado. Decirlo antes
      // de guardar evita que el investigador lo descubra por un error.
      invokeMock.mockResolvedValue(detailPayload())
      await abrirEditor()

      expect(screen.getByText(/Van 21 llamadas/)).toBeInTheDocument()
    })

    it('no ofrece ajustarlo mientras la investigación corre', async () => {
      // El motor lo rechaza con el trabajo en marcha: ofrecerlo sería
      // ofrecer un error.
      invokeMock.mockResolvedValue(corriendoPayload())
      render(InvestigationView, {
        props: { jobId: 'job-65972-0', title: 'Investigación' },
      })

      await waitFor(() => {
        expect(screen.getByText('Pausar')).toBeInTheDocument()
      })
      expect(screen.queryByText('Ajustar presupuesto')).not.toBeInTheDocument()
    })
  })

  // ==========================================================================
  // Secciones del informe.
  //
  // Cada edición o reescritura escribe una versión nueva del artefacto
  // `report`: la vista tiene que mostrar la última, y cada sección se toca por
  // su id, no por su posición.
  // ==========================================================================
  describe('secciones del informe', () => {
    function seccion(overrides: Record<string, unknown> = {}) {
      return {
        id: 's1',
        version: 1,
        origen: 'redactor',
        title: 'Hechos',
        text: 'El plenario dispuso un paro general.',
        claim_ids: ['c1'],
        quotes: [],
        ...overrides,
      }
    }

    function informe(id: string, version: number, sections: unknown[]) {
      return {
        id,
        kind: 'report',
        version,
        obsolete: false,
        content: {
          report: { title: 'Organización del conflicto', references: [], sections },
          coverage: { collections: [] },
          coverage_warning: { sufficient: true },
          archive_limitations: [],
          role_warnings: [],
        },
      }
    }

    function cerradaPayload(artifacts: unknown[]) {
      const base = detailPayload()
      return {
        ...base,
        job: { ...base.job, status: 'done', phase: 'report', close_reason: 'completed' },
        artifacts,
      }
    }

    function renderView() {
      render(InvestigationView, {
        props: { jobId: 'job-65972-0', title: 'Investigación' },
      })
    }

    it('muestra la última versión del informe, no la primera', async () => {
      invokeMock.mockResolvedValue(
        cerradaPayload([
          informe('art-report-2', 2, [seccion({ version: 2, text: 'Texto de la versión nueva.' })]),
          informe('art-report-1', 1, [seccion({ text: 'Texto de la primera versión.' })]),
        ])
      )
      renderView()

      await waitFor(() => {
        expect(screen.getByText('Texto de la versión nueva.')).toBeInTheDocument()
      })
      expect(screen.queryByText('Texto de la primera versión.')).not.toBeInTheDocument()
    })

    function requestsWith(op: string) {
      return invokeMock.mock.calls
        .map(([, args]) => (args as { request: Record<string, unknown> }).request)
        .filter((request) => request.op === op)
    }

    it('«Guardar» manda edit_section con el texto nuevo y sin título si no cambió', async () => {
      invokeMock.mockResolvedValue(cerradaPayload([informe('art-report-1', 1, [seccion()])]))
      renderView()

      await waitFor(() => {
        expect(screen.getByText('Editar')).toBeInTheDocument()
      })
      await fireEvent.click(screen.getByText('Editar'))

      const texto = screen.getByLabelText('Texto de la sección') as HTMLTextAreaElement
      expect(texto.value).toBe('El plenario dispuso un paro general.')
      await fireEvent.input(texto, { target: { value: 'El plenario votó un paro de tres horas.' } })

      invokeMock.mockClear()
      await fireEvent.click(screen.getByText('Guardar'))

      await waitFor(() => {
        expect(requestsWith('edit_section')).toHaveLength(1)
      })
      // El título viaja solo si cambió: sin él, el motor conserva el vigente.
      expect(requestsWith('edit_section')[0]).toStrictEqual({
        op: 'edit_section',
        job_id: 'job-65972-0',
        section_id: 's1',
        text: 'El plenario votó un paro de tres horas.',
      })
    })

    it('«Reescribir» manda rewrite_section con la indicación y el rechazo queda en la sección', async () => {
      let rechazar: (reason: string) => void = () => {}
      invokeMock.mockImplementation((_cmd: string, args: { request?: { op?: string } }) => {
        if (args?.request?.op === 'rewrite_section') {
          return new Promise((_resolve, reject) => {
            rechazar = reject
          })
        }
        return Promise.resolve(
          cerradaPayload([
            informe('art-report-1', 1, [
              seccion(),
              seccion({ id: 's2', title: 'Contexto', text: 'La fábrica cerró en 1967.' }),
            ]),
          ])
        )
      })
      renderView()

      await waitFor(() => {
        expect(screen.getByRole('region', { name: 'Hechos' })).toBeInTheDocument()
      })
      const hechos = screen.getByRole('region', { name: 'Hechos' })
      await fireEvent.click(within(hechos).getByText('Reescribir'))
      await fireEvent.input(within(hechos).getByLabelText('Indicación para el redactor'), {
        target: { value: '  Más breve, sin adjetivos  ' },
      })

      invokeMock.mockClear()
      await fireEvent.click(within(hechos).getByText('Reescribir'))

      await waitFor(() => {
        expect(requestsWith('rewrite_section')).toHaveLength(1)
      })
      expect(requestsWith('rewrite_section')[0]).toStrictEqual({
        op: 'rewrite_section',
        job_id: 'job-65972-0',
        section_id: 's1',
        instruction: 'Más breve, sin adjetivos',
      })

      // Mientras el redactor trabaja, la sección lo dice y no acepta otro pedido.
      const esperando = within(hechos).getByText('Reescribiendo la sección…')
      expect(esperando.closest('button')).toBeDisabled()

      rechazar(
        'La reescritura cita afirmaciones que no están verificadas: el informe queda como estaba'
      )

      await waitFor(() => {
        expect(
          within(hechos).getByText(
            'La reescritura cita afirmaciones que no están verificadas: el informe queda como estaba'
          )
        ).toBeInTheDocument()
      })
      const contexto = screen.getByRole('region', { name: 'Contexto' })
      expect(within(contexto).queryByRole('alert')).not.toBeInTheDocument()
    })

    it('marca la sección editada a mano y la indicación de la reescrita', async () => {
      invokeMock.mockResolvedValue(
        cerradaPayload([
          informe('art-report-3', 3, [
            seccion({ version: 2, origen: 'historiador' }),
            seccion({
              id: 's2',
              version: 2,
              title: 'Contexto',
              text: 'La fábrica cerró en 1967.',
              indicacion: 'Más breve, sin adjetivos',
            }),
          ]),
        ])
      )
      renderView()

      await waitFor(() => {
        expect(screen.getByRole('region', { name: 'Hechos' })).toBeInTheDocument()
      })
      const hechos = screen.getByRole('region', { name: 'Hechos' })
      expect(within(hechos).getByText(/Editada por el historiador/)).toBeInTheDocument()

      const contexto = screen.getByRole('region', { name: 'Contexto' })
      expect(within(contexto).getByText(/Más breve, sin adjetivos/)).toBeInTheDocument()
      expect(within(contexto).queryByText(/Editada por el historiador/)).not.toBeInTheDocument()
    })
  })
})

describe('InvestigationView plan de un trabajo solo sobre el corpus', () => {
  it('no lista consultas bibliográficas que no se van a hacer', async () => {
    const payload = gatePlanPayload()
    invokeMock.mockResolvedValue({
      ...payload,
      artifacts: [
        ...payload.artifacts,
        {
          id: 'art-request',
          kind: 'request',
          version: 1,
          obsolete: false,
          content: { question: 'q', alcance: 'corpus' },
        },
      ],
    })
    render(InvestigationView, { props: { jobId: 'job-65972-0', title: 'Investigación' } })

    expect(await screen.findByText('huelga pescado 1966')).toBeInTheDocument()
    expect(screen.queryByText('historia sindical Mar del Plata')).not.toBeInTheDocument()
  })
})

describe('InvestigationView citas bibliográficas', () => {
  beforeEach(() => {
    locale.set('es')
    invokeMock.mockReset()
    navigateMock.mockClear()
    storeRef.current = createStore({})
  })

  const citaBibliografica = {
    n: 1,
    evidence_id: 'bib:user:123:chunk-1',
    item_id: '',
    chunk_id: 'chunk-1',
    title: 'Historia de los vencidos · pp. 3–4',
    text: 'un pasaje citable del expediente obrero',
    start: 0,
    end: 40,
    provenance: 'zotero',
    biblioteca: 'user:123',
    item_key: 'ABCD1234',
    autores: 'Bloch, Febvre',
    anio: 1949,
    ubicacion: { tipo: 'paginas', desde: 3, hasta: 4 },
  }

  function payloadConCitaBibliografica() {
    const base = detailPayload()
    return {
      ...base,
      job: { ...base.job, status: 'done', phase: 'report' },
      artifacts: [
        {
          id: 'art-request',
          kind: 'request',
          version: 1,
          obsolete: false,
          content: {
            title: 'Pregunta',
            alcance: 'ambos',
            bibliotecas: ['user:123'],
          },
        },
        {
          id: 'art-report',
          kind: 'report',
          version: 1,
          obsolete: false,
          content: {
            report: {
              title: 'Organización del trabajo',
              references: [{ ...citaBibliografica, text: '' }],
              sections: [
                {
                  title: 'Hechos',
                  text: 'El plenario dispuso un paro general.',
                  claim_ids: ['c1'],
                  quotes: [citaBibliografica],
                },
              ],
            },
          },
        },
      ],
    }
  }

  function backend() {
    invokeMock.mockImplementation((async (command: string, args?: unknown) => {
      const request = (args as { request?: { op?: string } } | undefined)?.request
      if (command === 'bibliography_library_status') {
        return {
          libraries: [
            {
              libraryType: 'user',
              libraryId: '123',
              name: 'Mi biblioteca',
              works: 2,
              passages: 30,
            },
          ],
          vectorReady: true,
        }
      }
      if (command === 'research_request' && request?.op === 'source') {
        throw new Error('una cita bibliográfica no tiene asset que abrir')
      }
      return payloadConCitaBibliografica()
    }) as typeof invokeMock)
  }

  function sourceCalls() {
    return invokeMock.mock.calls.filter(
      ([command, args]) =>
        command === 'research_request' &&
        (args as { request?: { op?: string } } | undefined)?.request?.op === 'source'
    )
  }

  it('muestra el alcance congelado y la cita bibliográfica sin cargar ningún asset', async () => {
    backend()
    render(InvestigationView, {
      props: { jobId: 'job-65972-0', title: 'Investigación' },
    })

    await waitFor(() => {
      expect(screen.getByText('Organización del trabajo')).toBeInTheDocument()
    })

    // El alcance que el trabajo congeló al crearse se lee en el encabezado.
    expect(screen.getByText('Ambos')).toBeInTheDocument()
    expect(screen.getAllByText('Mi biblioteca').length).toBeGreaterThan(0)

    // La cita bibliográfica trae autores · año · biblioteca y la ubicación,
    // compuesta en el título como la escribe el motor.
    expect(
      screen.getAllByText(
        'Mi biblioteca · Historia de los vencidos · pp. 3–4 · Bloch, Febvre · 1949'
      ).length
    ).toBeGreaterThan(0)
    expect(screen.getAllByText('pp. 3–4').length).toBeGreaterThan(0)

    // Abrirla no pide ninguna fuente del corpus: el pasaje se muestra en línea.
    await fireEvent.click(screen.getAllByRole('button', { name: /Bloch, Febvre/ })[0]!)
    await waitFor(() => {
      expect(screen.getAllByText('un pasaje citable del expediente obrero')).toHaveLength(2)
    })
    expect(sourceCalls()).toHaveLength(0)
  })
})

describe('InvestigationView modelo congelado', () => {
  beforeEach(() => {
    locale.set('es')
    invokeMock.mockReset()
    navigateMock.mockClear()
    storeRef.current = createStore({})
  })

  function payloadConModelo(modelo?: string) {
    const base = detailPayload()
    return {
      ...base,
      artifacts: [
        {
          id: 'art-request',
          kind: 'request',
          version: 1,
          obsolete: false,
          content: {
            title: 'Pregunta',
            alcance: 'corpus',
            bibliotecas: [],
            ...(modelo ? { modelo } : {}),
          },
        },
      ],
    }
  }

  function backend(modelo?: string) {
    invokeMock.mockImplementation((async (command: string) => {
      if (command === 'bibliography_library_status') {
        return { libraries: [], vectorReady: true }
      }
      return payloadConModelo(modelo)
    }) as typeof invokeMock)
  }

  it('muestra el modelo congelado junto al alcance del encabezado', async () => {
    backend('meta/llama-3.3-70b')
    render(InvestigationView, { props: { jobId: 'job-65972-0', title: 'Investigación' } })

    // El modelo que el trabajo congeló al crearse se lee en el encabezado,
    // en la misma pastilla que el alcance congelado.
    expect(await screen.findByText('meta/llama-3.3-70b')).toBeInTheDocument()
    expect(screen.getAllByText('Corpus').length).toBeGreaterThan(0)
  })

  it('un trabajo anterior al selector de modelo no muestra la pastilla', async () => {
    backend()
    render(InvestigationView, { props: { jobId: 'job-65972-0', title: 'Investigación' } })

    await waitFor(() => expect(screen.getAllByText('Corpus').length).toBeGreaterThan(0))
    expect(screen.queryByText('meta/llama-3.3-70b')).not.toBeInTheDocument()
  })

  function conCobertura(nombres: string[]) {
    const base = payloadConModelo()
    invokeMock.mockImplementation((async (command: string) => {
      if (command === 'bibliography_library_status') {
        return { libraries: [], vectorReady: true }
      }
      return {
        ...base,
        artifacts: [
          ...base.artifacts,
          {
            id: 'art-coverage',
            kind: 'coverage',
            version: 1,
            obsolete: false,
            content: {
              collections: nombres.map((name, index) => ({ id: `c-${index}`, name })),
              alcance: 'corpus',
            },
          },
        ],
      }
    }) as typeof invokeMock)
  }

  it('el encabezado nombra las colecciones que abarca el trabajo', async () => {
    conCobertura(['Conflicto SOIP 1965-66', 'Voces'])
    render(InvestigationView, { props: { jobId: 'job-65972-0', title: 'Investigación' } })

    const alcance = await screen.findByRole('group', { name: 'Buscar en' })
    expect(await within(alcance).findByText('Conflicto SOIP 1965-66 · Voces')).toBeInTheDocument()
  })

  it('con muchas colecciones el encabezado las cuenta y las nombra en el tooltip', async () => {
    const nombres = ['Voces', 'FACA', 'CORS', 'Navales', 'SOIP 1961']
    conCobertura(nombres)
    render(InvestigationView, { props: { jobId: 'job-65972-0', title: 'Investigación' } })

    const alcance = await screen.findByRole('group', { name: 'Buscar en' })
    const pastilla = await within(alcance).findByText('5 colecciones')
    expect(pastilla.closest('[title]')).toHaveAttribute('title', nombres.join(' · '))
  })
})

// ==========================================================================
// La investigación pausada por un error.
//
// Cuando un lote del archivo no entra ni partido, el motor deja de correr y
// deja el motivo en el evento `research_error`. Un «Continuar» pelado no dice
// qué pasó —y el motivo que trae el motor nombra el lote, los documentos y los
// intentos—: el bloque lo muestra tal cual y ofrece el reintento, como el
// «Reintentar» de los procesamientos por lotes.
// ==========================================================================
describe('InvestigationView pausada por un error', () => {
  const MENSAJE_PAUSA =
    'El lote de archivo 2 (documentos 43–84 de 177) no se pudo procesar después de 3 intentos con lotes más chicos: el modelo devolvió una respuesta vacía. La investigación quedó en pausa; reanudala para reintentar ese lote.'

  beforeEach(() => {
    locale.set('es')
    invokeMock.mockReset()
    navigateMock.mockClear()
    storeRef.current = createStore({})
  })

  /** Un job pausado con el motivo que escribe el motor en `research_error`. */
  function pausadaPor(message = MENSAJE_PAUSA) {
    const base = detailPayload()
    return {
      ...base,
      events: [{ id: 'ev-error', kind: 'research_error', payload: { message }, timestamp: 2 }],
    }
  }

  it('muestra el título, el motivo del motor tal cual y un solo botón de reintento', async () => {
    invokeMock.mockResolvedValue(pausadaPor())

    render(InvestigationView, { props: { jobId: 'job-65972-0', title: 'Investigación' } })

    await waitFor(() => {
      expect(screen.getByText('La investigación se detuvo por un error')).toBeInTheDocument()
    })

    // El mensaje del motor se pinta verbatim: ya viene en castellano y nombra
    // el lote, los documentos y los intentos.
    expect(screen.getByText(MENSAJE_PAUSA)).toBeInTheDocument()

    const bloque = screen.getByText('La investigación se detuvo por un error').closest('article')
    expect(bloque).not.toBeNull()
    expect(
      within(bloque as HTMLElement).getByRole('button', { name: 'Reintentar' })
    ).toBeInTheDocument()
    // Reintentar es reanudar: dos botones en el mismo bloque pedirían lo mismo
    // dos veces.
    expect(within(bloque as HTMLElement).getAllByRole('button')).toHaveLength(1)

    // La barra conserva su «Continuar»: el reintento se suma, no reemplaza.
    expect(screen.getByRole('button', { name: 'Continuar' })).toBeInTheDocument()
  })

  // Seen on the 5090: every event of a fast failure shares the same second,
  // and the engine names the last one `ev-…` while the rest are `event-…`.
  // Sorting ties by id put «created» last and hid the error.
  it('muestra el error aunque comparta el segundo con los demás eventos', async () => {
    const message =
      'OpenRouter devolvió el estado 400 Bad Request: qwen3:14b is not a valid model ID'
    invokeMock.mockResolvedValue({
      ...detailPayload(),
      events: [
        { id: 'event-73475-2', kind: 'artifact', payload: {}, timestamp: 42 },
        { id: 'event-73475-7', kind: 'created', payload: {}, timestamp: 42 },
        { id: 'event-73475-11', kind: 'research_error', payload: { message }, timestamp: 42 },
        { id: 'event-73475-12', kind: 'pause', payload: {}, timestamp: 42 },
        { id: 'ev-73475-13', kind: 'research_error', payload: { message }, timestamp: 42 },
      ],
    })

    render(InvestigationView, { props: { jobId: 'job-65972-0', title: 'Investigación' } })

    expect(await screen.findByText(message)).toBeInTheDocument()
    expect(screen.queryByText('Se detuvo. Continuá para que termine el informe.')).toBeNull()
  })

  it('«Reintentar» reanuda el trabajo una sola vez', async () => {
    invokeMock.mockResolvedValue(pausadaPor())

    render(InvestigationView, { props: { jobId: 'job-65972-0', title: 'Investigación' } })

    await waitFor(() => {
      expect(screen.getByRole('button', { name: 'Reintentar' })).toBeInTheDocument()
    })

    invokeMock.mockClear()
    await fireEvent.click(screen.getByRole('button', { name: 'Reintentar' }))

    await waitFor(() => {
      expect(invokeMock).toHaveBeenCalledWith('research_request', {
        request: { op: 'resume', job_id: 'job-65972-0' },
      })
    })

    const reanudaciones = invokeMock.mock.calls.filter(
      ([command, args]) =>
        command === 'research_request' &&
        (args as { request?: { op?: string } } | undefined)?.request?.op === 'resume'
    )
    expect(reanudaciones).toHaveLength(1)
  })

  it('un error crudo del proveedor se muestra sin tocarlo', async () => {
    const crudo =
      'OpenRouter devolvió el estado 502 Bad Gateway: upstream request failed (request id req-9)'
    invokeMock.mockResolvedValue(pausadaPor(crudo))

    render(InvestigationView, { props: { jobId: 'job-65972-0', title: 'Investigación' } })

    await waitFor(() => {
      expect(screen.getByText('La investigación se detuvo por un error')).toBeInTheDocument()
    })
    // Sin parsear: lo que el motor consideró el motivo se lee entero.
    expect(screen.getByText(crudo)).toBeInTheDocument()
    expect(screen.getByRole('button', { name: 'Reintentar' })).toBeInTheDocument()
  })

  it('un trabajo corriendo sin errores no muestra el bloque de error', async () => {
    const base = detailPayload()
    invokeMock.mockResolvedValue({
      ...base,
      job: { ...base.job, status: 'running', phase: 'execution' },
    })

    render(InvestigationView, { props: { jobId: 'job-65972-0', title: 'Investigación' } })

    await waitFor(() => {
      expect(screen.getByRole('button', { name: 'Pausar' })).toBeInTheDocument()
    })
    expect(screen.queryByText('La investigación se detuvo por un error')).not.toBeInTheDocument()
    expect(screen.queryByRole('button', { name: 'Reintentar' })).not.toBeInTheDocument()
  })

  it('una pausa sin error registrado sigue mostrando la pista de siempre', async () => {
    invokeMock.mockResolvedValue(detailPayload())

    render(InvestigationView, { props: { jobId: 'job-65972-0', title: 'Investigación' } })

    await waitFor(() => {
      expect(
        screen.getByText('Se detuvo. Continuá para que termine el informe.')
      ).toBeInTheDocument()
    })
    expect(screen.queryByText('La investigación se detuvo por un error')).not.toBeInTheDocument()
    // El único botón que reanuda es el de la barra, sin título ni bloque.
    expect(screen.getAllByRole('button', { name: 'Continuar' })).toHaveLength(1)
  })
})

// ==========================================================================
// Los reintentos de lote del archivo.
//
// Antes de pausar, el motor parte el pedido y avisa cada intento con
// `archive_retry`. Sin pintarlos, un lote que necesitó tres intentos se lee
// igual que uno que salió a la primera mientras la investigación corre.
// ==========================================================================
describe('InvestigationView reintentos de lote del archivo', () => {
  beforeEach(() => {
    locale.set('es')
    invokeMock.mockReset()
    navigateMock.mockClear()
    storeRef.current = createStore({})
  })

  /** Los dos reintentos del lote 2: 48 KB y después 24 KB. */
  const reintentos = [
    {
      id: 'ev-retry-1',
      kind: 'archive_retry',
      payload: {
        batch: 2,
        budget: 48000,
        items: 84,
        error: 'el modelo devolvió una respuesta vacía',
      },
      timestamp: 1,
    },
    {
      id: 'ev-retry-2',
      kind: 'archive_retry',
      payload: {
        batch: 2,
        budget: 24000,
        items: 42,
        error: 'el modelo devolvió una respuesta vacía',
      },
      timestamp: 2,
    },
  ]

  function corriendoCon(eventos: unknown[]) {
    const base = detailPayload()
    return { ...base, job: { ...base.job, status: 'running', phase: 'execution' }, events: eventos }
  }

  it('pinta una línea por reintento con el lote más chico en KB', async () => {
    invokeMock.mockResolvedValue(corriendoCon(reintentos))

    render(InvestigationView, { props: { jobId: 'job-65972-0', title: 'Investigación' } })

    await waitFor(() => {
      expect(screen.getByRole('button', { name: 'Pausar' })).toBeInTheDocument()
    })

    const actividad = screen.getByRole('list', { name: 'Actividad de la investigación' })
    const lineas = within(actividad).getAllByRole('listitem')
    expect(lineas).toHaveLength(2)
    expect(lineas[0]).toHaveTextContent(
      'Lote 2: reintento con un lote más chico (48 KB, 84 documentos) — el modelo devolvió una respuesta vacía'
    )
    expect(lineas[1]).toHaveTextContent(
      'Lote 2: reintento con un lote más chico (24 KB, 42 documentos) — el modelo devolvió una respuesta vacía'
    )
  })

  it('no los cuenta como fallas en las limitaciones del informe', async () => {
    const base = detailPayload()
    invokeMock.mockResolvedValue({
      ...base,
      job: { ...base.job, status: 'done', phase: 'report' },
      events: reintentos,
      artifacts: [
        {
          id: 'art-report',
          kind: 'report',
          version: 1,
          obsolete: false,
          content: {
            markdown: '# Organización del conflicto\n\nEl plenario dispuso un paro.',
            report: {
              title: 'Organización del conflicto',
              references: [],
              sections: [{ title: 'Hechos', text: 'El plenario dispuso un paro.', quotes: [] }],
            },
            coverage: { collections: [] },
            coverage_warning: { sufficient: true },
            archive_limitations: [],
            role_warnings: [],
          },
        },
      ],
    })

    render(InvestigationView, { props: { jobId: 'job-65972-0', title: 'Investigación' } })

    await waitFor(() => {
      expect(screen.getByText('Organización del conflicto')).toBeInTheDocument()
    })
    // Un lote que se recuperó partiéndolo no perdió evidencia: no es una falla.
    expect(screen.queryByText('Limitaciones')).not.toBeInTheDocument()
    expect(screen.queryByText(/Degradación del pipeline/)).not.toBeInTheDocument()
  })

  it('una sección que cita dos veces el mismo pasaje igual se muestra', async () => {
    const base = detailPayload()
    const cita = {
      n: 35,
      start: 237300,
      end: 237420,
      text: 'Entrábamos a las cinco de la mañana.',
      title: 'Entrevista 3',
      collection: 'Voces',
      chunk_id: 'ch-1',
    }
    invokeMock.mockResolvedValue({
      ...base,
      job: { ...base.job, status: 'done', phase: 'report' },
      events: [],
      artifacts: [
        {
          id: 'art-report',
          kind: 'report',
          version: 1,
          obsolete: false,
          content: {
            markdown: '# Memorias del frigorífico\n\nTexto.',
            report: {
              title: 'Memorias del frigorífico',
              references: [],
              sections: [{ id: 's1', title: 'Jornada', text: 'Texto.', quotes: [cita, cita] }],
            },
            coverage: { collections: [] },
            coverage_warning: { sufficient: false, gaps: ['Sin actas', 'Sin actas'] },
            archive_limitations: [],
            role_warnings: [],
          },
        },
      ],
    })

    render(InvestigationView, { props: { jobId: 'job-65972-0', title: 'Investigación' } })

    // The writer may quote one passage twice (and repeat a gap): a duplicate
    // key used to throw and leave the whole report blank.
    expect(await screen.findByRole('heading', { name: 'Jornada' })).toBeInTheDocument()
    expect(screen.getAllByText('Entrábamos a las cinco de la mañana.')).toHaveLength(2)
  })

  it('la sección «Limitaciones» del redactor recibe la lista automática', async () => {
    const base = detailPayload()
    invokeMock.mockResolvedValue({
      ...base,
      job: { ...base.job, status: 'done', phase: 'report' },
      events: [],
      artifacts: [
        {
          id: 'art-report',
          kind: 'report',
          version: 1,
          obsolete: false,
          content: {
            markdown: '# Organización del conflicto\n\nTexto.',
            report: {
              title: 'Organización del conflicto',
              references: [],
              sections: [
                { id: 's1', title: 'Hechos', text: 'El plenario dispuso un paro.', quotes: [] },
                {
                  id: 's2',
                  title: 'Limitaciones del informe',
                  text: 'Las entrevistas recuerdan desde el presente.',
                  quotes: [],
                },
              ],
            },
            coverage: { collections: [] },
            coverage_warning: { sufficient: true },
            archive_limitations: [{ text: 'Sin actas de 1931' }],
            role_warnings: [],
          },
        },
      ],
    })

    render(InvestigationView, { props: { jobId: 'job-65972-0', title: 'Investigación' } })

    // The engine asks the writer for a «Limitaciones» section and appends the
    // automatic list to it, as the exported markdown does: two headings would
    // be one chapter split in two.
    const titulo = await screen.findByRole('heading', { name: 'Limitaciones del informe' })
    expect(screen.queryByRole('heading', { name: 'Limitaciones' })).not.toBeInTheDocument()
    const seccion = titulo.closest('section')!
    expect(seccion).toHaveTextContent('Las entrevistas recuerdan desde el presente.')
    expect(within(seccion).getByRole('listitem')).toHaveTextContent('Sin actas de 1931')
  })

  it('explica en palabras claras una respuesta ilegible y pliega el error técnico', async () => {
    const base = detailPayload()
    const error = 'Salida inválida de asistente_archivo: la salida no contiene JSON recuperable'
    invokeMock.mockResolvedValue({
      ...base,
      job: { ...base.job, status: 'done', phase: 'report' },
      events: [],
      artifacts: [
        {
          id: 'art-report',
          kind: 'report',
          version: 1,
          obsolete: false,
          content: {
            markdown: '# Variantes del nombre\n\nTexto.',
            report: {
              title: 'Variantes del nombre',
              references: [],
              sections: [{ title: 'Hechos', text: 'Texto.', quotes: [] }],
            },
            coverage: { collections: [] },
            coverage_warning: { sufficient: true },
            archive_limitations: [{ text: 'Sin actas de 1931' }],
            role_warnings: [{ role: 'asistente_archivo', error, times: 2 }],
          },
        },
      ],
    })

    render(InvestigationView, { props: { jobId: 'job-65972-0', title: 'Investigación' } })

    await waitFor(() => {
      expect(screen.getByText('Limitaciones')).toBeInTheDocument()
    })
    const lista = screen.getByText('Limitaciones').closest('section')!
    const lineas = lista.querySelectorAll('li')
    expect(lineas).toHaveLength(2)
    expect(lineas[0]).toHaveTextContent(/^Sin actas de 1931$/)
    expect(lineas[1]).toHaveTextContent(
      'Lectura de documentos: el modelo devolvió una respuesta con un formato que el programa no entiende (2 veces), así que ese paso siguió sin su resultado.'
    )
    expect(screen.queryByText(/Degradación del pipeline/)).not.toBeInTheDocument()

    const detalle = within(lineas[1]! as HTMLElement).getByRole('button', {
      name: 'Detalle técnico',
    })
    expect(detalle).toHaveAttribute('aria-expanded', 'false')
    const region = lineas[1]!.querySelector(`#${detalle.getAttribute('aria-controls')}`)!
    expect(region).toHaveAttribute('hidden')
    expect(region.querySelector('code')).toHaveTextContent(error)
  })
})
