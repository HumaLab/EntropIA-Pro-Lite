import { fireEvent, render, screen, waitFor, within } from '@testing-library/svelte'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { invoke } from '@tauri-apps/api/core'
import { locale } from '$lib/i18n'
import { helpAsk, HELP_MANUAL_URL } from '$lib/help'
import { dictate, startLivePreview } from '$lib/dictation-test'
import HelpView from './HelpView.svelte'
import { webPeek } from '$lib/web-peek'
import { get } from 'svelte/store'

const mockInvoke = vi.mocked(invoke)

const { navigationRef } = vi.hoisted(() => ({
  navigationRef: { navigate: vi.fn(), openRootSection: vi.fn() },
}))

vi.mock('$lib/pane-context', () => ({
  getNavigation: () => navigationRef,
  getPaneId: () => 'pane-test',
}))

const PREVIEW_TEXT = 'Producto: EntropIA Lite\n- llaves: configurada / no configurada'

const DEFAULT_FAQ = [
  { group: 'Primeros pasos', firstSteps: true, question: '¿Cómo importo un PDF?' },
  { group: 'Primeros pasos', firstSteps: true, question: '¿Cómo creo mi primera colección?' },
  {
    group: 'Preguntas frecuentes',
    firstSteps: false,
    question: '¿Cómo hago una copia de seguridad?',
  },
]

function answer(
  text: string,
  sources: Array<{ chapter: string; title: string }> = [],
  local = false
) {
  return { answer: text, sources, local }
}

/** Answers each command on its own, as the real backend does. */
function backend(options: {
  hasKey: boolean
  /** Extra `help_status` fields (R22: localEngine, localModelReady, model). */
  status?: Record<string, unknown>
  ask?: unknown
  preview?: string
  faq?: unknown
  askCalls?: unknown[]
  historyCalls?: unknown[]
  list?: unknown
  detail?: unknown
}) {
  const askCalls: unknown[] = options.askCalls ?? []
  const historyCalls: unknown[] = options.historyCalls ?? []
  // A faithful fake of the history store: list serves the live rows, so
  // delete and clear are visible to the panel like against the backend.
  const liveList: Array<{ id: string }> = Array.isArray(options.list)
    ? [...(options.list as Array<{ id: string }>)]
    : []
  mockInvoke.mockImplementation(async (command: string, args?: unknown) => {
    if (command === 'help_status') return { hasOpenrouterKey: options.hasKey, ...options.status }
    if (command === 'help_diagnostics_preview') return options.preview ?? PREVIEW_TEXT
    if (command === 'help_history_list') return liveList
    if (command === 'help_history_get') {
      const detail = options.detail
      if (detail instanceof Error) throw detail
      return detail ?? { id: 'c-1', title: 'Guardada', messages: [] }
    }
    if (command === 'help_history_delete') {
      historyCalls.push({ command, args })
      const id = (args as { id?: string } | undefined)?.id
      const at = liveList.findIndex((item) => item.id === id)
      if (at !== -1) liveList.splice(at, 1)
      return undefined
    }
    if (command === 'help_history_clear' || command === 'help_history_append') {
      historyCalls.push({ command, args })
      if (command === 'help_history_clear') liveList.length = 0
      return undefined
    }
    if (command === 'help_faq_list') {
      const faq = options.faq
      if (faq instanceof Error) throw faq
      return faq ?? DEFAULT_FAQ
    }
    if (command === 'llm_local_model_ids') {
      return { generation: 'otro-modelo.gguf', ocrCorrection: 'otro-corrector.gguf' }
    }
    if (command === 'llm_model_catalog') {
      return [{ id: 'vendor/reported', name: 'Reported', context_length: 8000 }]
    }
    if (command === 'help_ask') {
      askCalls.push(args)
      const asked = options.ask
      if (asked instanceof Error) throw asked
      return asked ?? answer('Respuesta de ayuda', [])
    }
    return undefined
  })
  return askCalls
}

async function composer(): Promise<HTMLElement> {
  return await screen.findByRole('textbox', { name: 'Escribí tu pregunta…' })
}

/** The <pre> keeps the exact preview text, whitespace included. */
async function previewBlock(): Promise<HTMLElement> {
  return await screen.findByText((_content, element) => element?.textContent === PREVIEW_TEXT)
}

/** Opens the collapsed «Fuentes y pasos» disclosure of an answer (S20). */
async function expandMeta(name: string | RegExp): Promise<void> {
  await fireEvent.click(await screen.findByRole('button', { name }))
}

async function sendQuestion(text: string) {
  const input = await composer()
  await fireEvent.input(input, { target: { value: text } })
  await fireEvent.click(screen.getByRole('button', { name: 'Enviar' }))
}

describe('HelpView', () => {
  beforeEach(() => {
    locale.set('es')
    navigationRef.navigate.mockReset()
    navigationRef.openRootSection.mockReset()
    mockInvoke.mockReset()
  })

  it('keeps the empty field and caret visible during live speech', async () => {
    backend({ hasKey: true })
    render(HelpView)
    const input = await composer()
    const preview = await startLivePreview('Hola')
    preview('Hola')
    await waitFor(() =>
      expect(input.parentElement?.querySelector('[role=status]')).toHaveTextContent('Hola')
    )
    input.focus()
    expect(input).toBeVisible()
    expect(input).toHaveFocus()
    expect(input).not.toHaveAttribute('placeholder')
  })

  it('keeps speech aligned when scrolling and editing an earlier line', async () => {
    backend({ hasKey: true })
    render(HelpView)
    const input = await composer()
    const draft = 'Una línea\n'.repeat(15)
    await fireEvent.input(input, { target: { value: draft } })
    const preview = await startLivePreview('fin')
    preview('primera')
    const layer = () => input.parentElement?.querySelector('[role=status]')
    await waitFor(() => expect(layer()?.textContent).toBe(draft + 'primera'))
    input.focus()
    input.scrollTop = 40
    await fireEvent.scroll(input)
    expect(layer()?.scrollTop).toBe(40)
    preview('segunda')
    await waitFor(() => expect(layer()?.textContent).toBe(draft + 'segunda'))
    expect(layer()?.scrollTop).toBe(input.scrollTop)
    expect(input).toHaveValue(draft)
  })

  it('shows cumulative speech inline without sending or committing provisional words', async () => {
    const asks = backend({ hasKey: true })
    render(HelpView)
    const input = await composer()
    await fireEvent.input(input, { target: { value: 'Mi duda' } })
    const preview = await startLivePreview('sobre notas.')
    const visible = () => input.parentElement?.querySelector('[role=status]')?.textContent
    preview('sobre')
    await waitFor(() => expect(visible()).toBe('Mi duda sobre'))
    expect(
      input.closest('.chat-composer')?.querySelector('.chat-composer__actions')
    ).not.toHaveTextContent('sobre')
    expect(input).not.toHaveAttribute('readonly')
    await fireEvent.focus(input)
    expect(visible()).toBe('Mi duda sobre')
    preview('sobre el tema')
    await waitFor(() => expect(visible()).toBe('Mi duda sobre el tema'))
    expect(input).toHaveValue('Mi duda')
    await fireEvent.input(input, { target: { value: 'Otra duda' } })
    await waitFor(() => expect(visible()).toBe('Otra duda sobre el tema'))
    await fireEvent.blur(input)
    const long = 'sobre las notas de investigación '.repeat(4).trim()
    preview(long)
    await waitFor(() => expect(visible()).toBe(`Otra duda ${long}`))
    expect(input).toHaveValue('Otra duda')
    await fireEvent.click(screen.getByRole('button', { name: 'Detener dictado' }))
    await waitFor(() => expect(input).toHaveValue('Otra duda sobre notas.'))
    expect(input).not.toHaveAttribute('readonly')
    expect(asks).toHaveLength(0)
  })

  it('appends dictation to the live draft without asking', async () => {
    const asks = backend({ hasKey: true })
    render(HelpView)
    const input = await composer()
    let finish!: (text: string) => void
    await dictate(
      new Promise<string>((resolve) => {
        finish = resolve
      })
    )
    expect(screen.getByRole('button', { name: 'Procesando dictado...' })).toBeDisabled()
    await fireEvent.input(input, { target: { value: 'Mi duda' } })
    finish('  sobre notas  ')
    await waitFor(() => expect(input).toHaveValue('Mi duda sobre notas'))
    expect(asks).toHaveLength(0)
  })

  // R22: `llm_mode = local` in Pro answers with the configured local model,
  // from the manual only, so the panel needs no key and does not offer documents.
  it('answers with the configured local model without a key and keeps documents off', async () => {
    const askCalls = backend({
      hasKey: false,
      status: { localEngine: true, localModelReady: true, model: 'openai/gpt-5.6-luna' },
      ask: { ...answer('Desde el manual'), localModel: true },
    })
    render(HelpView)
    expect((await screen.findByText('otro-modelo.gguf')).closest('button')).toBeDisabled()
    expect(screen.getByText('No razona').closest('button')).toBeDisabled()
    expect(mockInvoke.mock.calls.filter(([cmd]) => cmd.startsWith('llm_model_'))).toEqual([])

    expect(
      await screen.findByText(
        'Responde otro-modelo.gguf en local, en este equipo y solo con el manual: no hace acciones ni lee tus documentos.'
      )
    ).toBeInTheDocument()
    expect(screen.queryByText(/Gemma/)).toBeNull()
    expect(screen.queryByText('La ayuda usa tu cuenta de OpenRouter')).not.toBeInTheDocument()
    expect(screen.queryByLabelText('OpenRouter')).not.toBeInTheDocument()
    expect(screen.getByRole('checkbox', { name: 'Mis documentos' })).toBeDisabled()

    await sendQuestion('¿Cómo cambio el idioma?')

    expect(
      await screen.findByText('Respuesta de otro-modelo.gguf local, solo con el manual')
    ).toBeInTheDocument()
    expect(screen.queryByText(/Gemma/)).toBeNull()
    expect(askCalls[0]).not.toHaveProperty('remote')
    expect(askCalls[0]).not.toHaveProperty('composer')
    expect(mockInvoke.mock.calls.some(([cmd]) => cmd === 'llm_model_catalog')).toBe(false)
    expect(askCalls[0]).not.toHaveProperty('documents')
  })

  it('sends one question to OpenRouter when asked, documents included', async () => {
    const askCalls = backend({
      hasKey: true,
      status: {
        provider: 'openrouter',
        localEngine: true,
        localModelReady: true,
        model: 'vendor/requested',
      },
      ask: {
        ...answer('Respuesta de ayuda'),
        usage: { modelId: 'vendor/reported', inputTokens: 4000 },
      },
    })
    render(HelpView)

    await fireEvent.click(
      await screen.findByRole('checkbox', {
        name: 'OpenRouter',
      })
    )
    const documents = screen.getByRole('checkbox', { name: 'Mis documentos' })
    expect(documents).toBeEnabled()
    await fireEvent.click(documents)
    await sendQuestion('¿Qué dice el acta?')

    await waitFor(() => expect(askCalls).toHaveLength(1))
    expect(askCalls[0]).toMatchObject({ remote: true, documents: true })
    // One question only: the next one goes back to the local Gemma.
    await screen.findByText('Respuesta de ayuda')
    expect(screen.getByRole('checkbox', { name: 'OpenRouter' })).not.toBeChecked()
    const meter = await screen.findByRole('img', { name: /\(50%\)/ })
    expect(meter.getAttribute('aria-label')).toContain('vendor/reported')
    await sendQuestion('¿Y la fecha?')
    await waitFor(() => expect(askCalls).toHaveLength(2))
    expect(askCalls[1]).not.toHaveProperty('remote')
  })

  it('names the configured local model when it is missing instead of a generic error', async () => {
    backend({
      hasKey: false,
      status: { localEngine: true, localModelReady: true },
      ask: new Error('help_local_model_missing'),
    })
    render(HelpView)

    await sendQuestion('¿Cómo cambio el idioma?')

    expect(
      await screen.findAllByText(
        'Falta el modelo de texto local (otro-modelo.gguf): descargalo en Configuración › Modelos locales.'
      )
    ).not.toHaveLength(0)
    expect(screen.queryByText(/Gemma/)).toBeNull()
  })

  it('names the configured local model in the diagnostics and documents hints', async () => {
    backend({
      hasKey: false,
      status: { localEngine: true, localModelReady: true },
    })
    render(HelpView)
    await composer()

    await screen.findByText(
      'Responde otro-modelo.gguf en local, en este equipo y solo con el manual: no hace acciones ni lee tus documentos.'
    )
    expect(
      screen.getByRole('button', { name: 'Más información sobre Diagnóstico' })
    ).toHaveAttribute(
      'data-tooltip',
      'Lo lee otro-modelo.gguf local en este equipo: no viaja a ningún servicio. No incluye claves.'
    )
    expect(
      screen.getByRole('button', { name: 'Más información sobre Mis documentos' })
    ).toHaveAttribute(
      'data-tooltip',
      'otro-modelo.gguf local no puede leer tus documentos. Para usarlos, configurá OpenRouter o un servidor propio para la Ayuda en Configuración.'
    )
    expect(screen.queryByText(/Gemma/)).toBeNull()
  })

  it.each([
    ['es', 'Mis documentos', 'Configuración', { provider: null, hasKey: false }],
    ['en', 'My documents', 'Settings', { provider: null, hasKey: false }],
    ['fr', 'Mes documents', 'Paramètres', { provider: null, hasKey: false }],
    ['pt', 'Meus documentos', 'Configurações', { provider: null, hasKey: false }],
    // Help pinned to the local model: a key alone offers no way out.
    ['es', 'Mis documentos', 'Configuración', { provider: 'local', hasKey: true }],
  ] as const)(
    'points at Settings, not at a checkbox, when nothing remote is offered (%s %s %s %o)',
    async (language, documentsLabel, settings, { provider, hasKey }) => {
      locale.set(language)
      backend({ hasKey, status: { provider, localEngine: true, localModelReady: true } })
      render(HelpView)

      const hint = (await screen.findByRole('checkbox', { name: documentsLabel }))
        .closest('.help-view__optin')!
        .querySelector('.help-view__info')!
      await waitFor(() =>
        expect(hint).toHaveAttribute('data-tooltip', expect.stringContaining(settings))
      )
      expect(hint).not.toHaveAttribute('data-tooltip', expect.stringMatching(/«|Cochez/))
      expect(screen.queryByRole('checkbox', { name: 'OpenRouter' })).not.toBeInTheDocument()
    }
  )

  it('points at the OpenRouter checkbox when it is there', async () => {
    backend({
      hasKey: true,
      status: { provider: 'openrouter', localEngine: true, localModelReady: true },
    })
    render(HelpView)

    await screen.findByRole('checkbox', { name: 'OpenRouter' })
    expect(
      screen.getByRole('button', { name: 'Más información sobre Mis documentos' })
    ).toHaveAttribute(
      'data-tooltip',
      'otro-modelo.gguf local no puede leer tus documentos. Marcá «OpenRouter» para esta pregunta.'
    )
  })

  it('names the OpenRouter model when the agent answers remotely', async () => {
    backend({
      hasKey: true,
      status: { provider: 'openrouter', localEngine: false, model: 'openai/gpt-5.6-luna' },
    })
    render(HelpView)

    const actions = (await composer())
      .closest('.chat-composer')
      ?.querySelector('.chat-composer__actions')
    await waitFor(() => expect(actions).toHaveTextContent(/gpt-5.6-luna/i))
    expect(screen.queryByText('Responde openai/gpt-5.6-luna vía OpenRouter.')).toBeNull()
  })

  it('uses the final reported model for fallback usage and clears it on a new conversation', async () => {
    backend({
      hasKey: true,
      status: { provider: 'openrouter', model: 'vendor/requested' },
      ask: {
        ...answer('Respuesta sin herramientas'),
        toolsUnavailable: true,
        usage: { modelId: 'vendor/reported', inputTokens: 4000 },
      },
    })
    render(HelpView)
    await sendQuestion('Necesito ayuda')
    await screen.findByText('Respuesta sin herramientas')
    const meter = screen.getByRole('img', { name: /\(50%\)/ })
    expect(meter.getAttribute('aria-label')).toContain('vendor/reported')
    await fireEvent.click(screen.getByRole('button', { name: 'Nueva conversación' }))
    expect(screen.queryByRole('img', { name: /\(50%\)/ })).toBeNull()
  })

  it('sends only the requested Help override without changing the next request', async () => {
    const calls = backend({ hasKey: true })
    const composer = { provider: 'custom', modelId: 'my-model', reasoning: 'medium' } as const
    await helpAsk('primera', [], null, { composer })
    await helpAsk('segunda')
    expect(calls).toEqual([
      { question: 'primera', history: [], composer },
      { question: 'segunda', history: [] },
    ])
  })

  it('checks for an OpenRouter key and loads the faq starters on mount', async () => {
    backend({ hasKey: true })
    render(HelpView)

    await waitFor(() => expect(mockInvoke).toHaveBeenCalledWith('help_status'))
    await waitFor(() => expect(mockInvoke).toHaveBeenCalledWith('help_faq_list', { locale: 'es' }))
    await composer()
  })

  it('the no-key page keeps the key explanation and still offers starters and input', async () => {
    backend({
      hasKey: false,
      status: { provider: null, localEngine: false, model: 'openai/gpt-5.6-luna' },
    })
    render(HelpView)

    expect(await screen.findByText('La ayuda usa tu cuenta de OpenRouter')).toBeInTheDocument()
    expect(
      screen.getByText(/Configuración › APIs remotas › OpenRouter/, { exact: false })
    ).toBeInTheDocument()
    expect(screen.getByRole('button', { name: 'Abrir Configuración' })).toBeInTheDocument()
    expect(screen.getByRole('button', { name: 'Ver el manual en línea' })).toBeInTheDocument()
    const actions = within(document.querySelector<HTMLElement>('.chat-composer__actions')!)
    expect(actions.getByText('Modelo').closest('button')).toBeDisabled()
    expect(actions.getByText('Razonamiento').closest('button')).toBeDisabled()
    expect(actions.getByRole('img', { name: /Ventana de contexto: —/ })).toBeInTheDocument()
    expect(mockInvoke.mock.calls.filter(([cmd]) => cmd.startsWith('llm_model_'))).toEqual([])
    // Local answers still work without a key (S6, S10): the input stays.
    expect(await composer()).toBeInTheDocument()
    expect(await screen.findByRole('button', { name: '¿Cómo importo un PDF?' })).toBeInTheDocument()
  })

  it('the no-key page opens Configuración and the online manual', async () => {
    backend({ hasKey: false })
    render(HelpView)

    await fireEvent.click(await screen.findByRole('button', { name: 'Abrir Configuración' }))
    expect(navigationRef.openRootSection).toHaveBeenCalledWith({ name: 'settings' })

    await fireEvent.click(screen.getByRole('button', { name: 'Ver el manual en línea' }))
    expect(get(webPeek)).toEqual({ url: HELP_MANUAL_URL })
    webPeek.set(null)
  })

  it('sends the question with history and no diagnostics when the checkbox is off', async () => {
    const askCalls = backend({ hasKey: true })
    render(HelpView)

    await sendQuestion('¿Cómo importo un PDF?')

    await waitFor(() => expect(askCalls).toHaveLength(1))
    expect(askCalls[0]).toEqual({
      question: '¿Cómo importo un PDF?',
      history: [],
      requestId: expect.any(String),
      conversationId: expect.any(String),
      locale: 'es',
      screenContext: { view: 'home' },
    })
    expect('diagnostics' in (askCalls[0] as Record<string, unknown>)).toBe(false)
    expect(await screen.findByText('Respuesta de ayuda')).toBeInTheDocument()
  })

  it('the documents checkbox is off by default', async () => {
    backend({ hasKey: true })
    render(HelpView)
    await composer()

    expect(screen.getByRole('checkbox', { name: 'Mis documentos' })).not.toBeChecked()
  })

  it('hints at the document opt-in through its info icon tooltip, not a paragraph', async () => {
    backend({ hasKey: true })
    render(HelpView)
    await composer()

    expect(
      screen.getByRole('button', { name: 'Más información sobre Mis documentos' })
    ).toHaveAttribute(
      'data-tooltip',
      'Fragmentos de tus documentos viajarán a OpenRouter solo por esta pregunta.'
    )
  })

  it.each([
    ['es', 'Diagnóstico', 'Mis documentos', /tu servidor propio/],
    ['en', 'Diagnostics', 'My documents', /your own server/],
    ['fr', 'Diagnostic', 'Mes documents', /votre propre serveur/],
    ['pt', 'Diagnóstico', 'Meus documentos', /seu servidor próprio/],
  ] as const)(
    'both opt-ins name the own server when it answers (%s)',
    async (language, diagnosticsLabel, documentsLabel, ownServer) => {
      locale.set(language)
      backend({
        hasKey: true,
        status: { provider: 'custom', localEngine: false, model: 'my-model' },
      })
      render(HelpView)
      await screen.findByText('my-model')

      for (const name of [diagnosticsLabel, documentsLabel]) {
        const hint = screen
          .getByRole('checkbox', { name })
          .closest('.help-view__optin')!
          .querySelector('.help-view__info')!
        expect(hint).toHaveAttribute('data-tooltip', expect.stringMatching(ownServer))
        expect(hint).not.toHaveAttribute('data-tooltip', expect.stringMatching(/OpenRouter/))
        expect(hint).toHaveAccessibleDescription(ownServer)
      }
    }
  )

  it.each([
    [
      'es',
      'Servidor propio',
      'Mis documentos',
      'Usar tu servidor propio (my-model) para esta pregunta',
    ],
    ['en', 'Own server', 'My documents', 'Use your own server (my-model) for this question'],
    [
      'fr',
      'Serveur propre',
      'Mes documents',
      'Utiliser votre propre serveur (my-model) pour cette question',
    ],
    [
      'pt',
      'Servidor próprio',
      'Meus documentos',
      'Usar o seu servidor próprio (my-model) para esta pergunta',
    ],
  ] as const)(
    'the opt-in out of the local model names the own server it asks (%s)',
    async (language, ownServer, documentsLabel, useHint) => {
      locale.set(language)
      backend({
        hasKey: true,
        status: {
          provider: 'custom',
          localEngine: true,
          localModelReady: true,
          model: 'my-model',
        },
      })
      render(HelpView)

      const box = await screen.findByRole('checkbox', { name: ownServer })
      expect(screen.queryByRole('checkbox', { name: 'OpenRouter' })).not.toBeInTheDocument()
      expect(box.closest('.help-view__optin')).toHaveAttribute('data-tooltip', useHint)
      expect(
        screen
          .getByRole('checkbox', { name: documentsLabel })
          .closest('.help-view__optin')!
          .querySelector('.help-view__info')
      ).toHaveAttribute('data-tooltip', expect.stringContaining(ownServer))
    }
  )

  it('offers the own server without an OpenRouter key, and asks it', async () => {
    const askCalls = backend({
      hasKey: false,
      status: { provider: 'custom', localEngine: true, localModelReady: true, model: 'my-model' },
    })
    render(HelpView)

    await fireEvent.click(await screen.findByRole('checkbox', { name: 'Servidor propio' }))
    await fireEvent.click(screen.getByRole('checkbox', { name: 'Mis documentos' }))
    await sendQuestion('¿Qué dice el acta?')

    await waitFor(() => expect(askCalls).toHaveLength(1))
    expect(askCalls[0]).toMatchObject({ remote: true, documents: true })
  })

  it('checkbox on: the send passes documents:true, then resets to off', async () => {
    const askCalls = backend({ hasKey: true })
    render(HelpView)
    await composer()

    await fireEvent.click(screen.getByRole('checkbox', { name: 'Mis documentos' }))
    await sendQuestion('¿Qué dice mi acta?')

    await waitFor(() => expect(askCalls).toHaveLength(1))
    expect(askCalls[0]).toEqual({
      question: '¿Qué dice mi acta?',
      history: [],
      documents: true,
      requestId: expect.any(String),
      conversationId: expect.any(String),
      locale: 'es',
      screenContext: { view: 'home' },
    })
    expect(screen.getByRole('checkbox', { name: 'Mis documentos' })).not.toBeChecked()
  })

  it('lists the used document titles under the answer', async () => {
    backend({
      hasKey: true,
      ask: {
        answer: 'Dice esto',
        sources: [],
        local: false,
        documents: [{ title: 'Acta del cabildo' }, { title: 'Crónica del puerto' }],
      },
    })
    render(HelpView)

    await sendQuestion('¿Qué dice mi acta?')

    expect(await screen.findByText('Dice esto')).toBeInTheDocument()
    await expandMeta('Fuentes y pasos (2)')
    expect(
      screen.getByText('De tus documentos: Acta del cabildo; Crónica del puerto')
    ).toBeInTheDocument()
  })

  it('no document titles when the box is off', async () => {
    backend({ hasKey: true, ask: answer('Respuesta de ayuda', []) })
    render(HelpView)

    await sendQuestion('¿Cómo importo?')

    expect(await screen.findByText('Respuesta de ayuda')).toBeInTheDocument()
    expect(screen.queryByText(/De tus documentos/)).not.toBeInTheDocument()
  })

  it('renders the assistant answer as markdown and lists the manual sections used', async () => {
    backend({
      hasKey: true,
      ask: answer('**Importá** así', [
        { chapter: 'Capítulo 1. Inicio rápido', title: '1.1 Importar archivos' },
      ]),
    })
    render(HelpView)

    await sendQuestion('¿Cómo importo?')

    const strong = await screen.findByText('Importá')
    expect(strong.tagName).toBe('STRONG')
    await expandMeta('Fuentes y pasos (1)')
    expect(
      screen.getByText('Del manual: Capítulo 1. Inicio rápido › 1.1 Importar archivos')
    ).toBeInTheDocument()
  })

  it('labels a screen-map source as the map and a manual one as the manual', async () => {
    // S17/D15: screen-map hits are labelled «Del mapa de pantallas», not
    // «Del manual»; a `manual` kind and a missing kind both render manual.
    backend({
      hasKey: true,
      ask: {
        answer: 'Listo',
        sources: [
          { chapter: 'Sincronización', title: 'card', kind: 'screenMap' },
          { chapter: 'Capítulo 1. Inicio rápido', title: '1.1 Importar archivos', kind: 'manual' },
          { chapter: 'Capítulo 4', title: '4.2' },
        ],
        local: false,
      },
    })
    render(HelpView)

    await sendQuestion('¿Dónde está el botón Guardar cambios?')

    await expandMeta('Fuentes y pasos (3)')
    expect(screen.getByText('Del mapa de pantallas: Sincronización › card')).toBeInTheDocument()
    expect(
      screen.getByText('Del manual: Capítulo 1. Inicio rápido › 1.1 Importar archivos')
    ).toBeInTheDocument()
    expect(screen.getByText('Del manual: Capítulo 4 › 4.2')).toBeInTheDocument()
  })

  it('marks local answers with the no-OpenRouter badge', async () => {
    backend({
      hasKey: true,
      ask: answer('Pasos locales', [{ chapter: 'Capítulo 4', title: '4.2' }], true),
    })
    render(HelpView)

    await sendQuestion('¿Cómo importo un PDF?')

    expect(await screen.findByText('Pasos locales')).toBeInTheDocument()
    expect(screen.getByText('Respuesta local, sin consultar a OpenRouter')).toBeInTheDocument()
  })

  it('a model answer carries no local badge', async () => {
    backend({
      hasKey: true,
      ask: answer('Respuesta del modelo', [], false),
    })
    render(HelpView)

    await sendQuestion('¿Cómo importo un PDF?')

    expect(await screen.findByText('Respuesta del modelo')).toBeInTheDocument()
    expect(
      screen.queryByText('Respuesta local, sin consultar a OpenRouter')
    ).not.toBeInTheDocument()
  })

  it('a local answer works with no key', async () => {
    backend({
      hasKey: false,
      ask: answer('Pasos locales', [{ chapter: 'Capítulo 4', title: '4.2' }], true),
    })
    render(HelpView)

    await sendQuestion('¿Cómo importo un PDF?')

    expect(await screen.findByText('Pasos locales')).toBeInTheDocument()
    expect(screen.getByText('Respuesta local, sin consultar a OpenRouter')).toBeInTheDocument()
  })

  it('a non-local question with no key shows the key message instead of a generic error', async () => {
    backend({ hasKey: false, ask: new Error('help_no_openrouter_key') })
    render(HelpView)

    await sendQuestion('¿Quién escribió el Facundo?')

    const alert = await screen.findByRole('alert')
    expect(alert).toHaveTextContent('Cargá tu clave en Configuración')
    // The input stays so a local question can still be asked.
    expect(screen.getByRole('textbox', { name: 'Escribí tu pregunta…' })).toHaveValue(
      '¿Quién escribió el Facundo?'
    )
  })

  it('marks local answers in english too', async () => {
    locale.set('en')
    backend({
      hasKey: true,
      ask: answer('Local steps', [], true),
    })
    render(HelpView)

    const input = await screen.findByRole('textbox', { name: 'Type your question…' })
    await fireEvent.input(input, { target: { value: 'How do I import a PDF?' } })
    await fireEvent.click(screen.getByRole('button', { name: 'Send' }))

    expect(await screen.findByText('Local steps')).toBeInTheDocument()
    expect(screen.getByText('Local answer, without consulting OpenRouter')).toBeInTheDocument()
  })

  it('starter buttons come from the Primeros pasos faq list', async () => {
    backend({ hasKey: true })
    render(HelpView)
    await composer()

    expect(
      await screen.findByRole('button', { name: '¿Cómo creo mi primera colección?' })
    ).toBeInTheDocument()
    expect(
      screen.queryByRole('button', { name: '¿Cómo hago una copia de seguridad?' })
    ).not.toBeInTheDocument()
  })

  it('S18: a starter button asks its question at once, without copying it into the composer', async () => {
    const calls = backend({ hasKey: true, ask: answer('Pasos locales', [], true) })
    render(HelpView)
    await composer()

    await fireEvent.click(
      await screen.findByRole('button', { name: '¿Cómo creo mi primera colección?' })
    )

    await waitFor(() => expect(calls).toHaveLength(1))
    expect((calls[0] as { question: string }).question).toBe('¿Cómo creo mi primera colección?')
    expect(await screen.findByText('Pasos locales')).toBeInTheDocument()
    expect(
      screen.getByText('¿Cómo creo mi primera colección?', { selector: '.help-view__bubble--user' })
    ).toBeInTheDocument()
    expect(screen.getByRole('textbox', { name: 'Escribí tu pregunta…' })).toHaveValue('')
  })

  it('S18: a starter button keeps a draft the user was typing', async () => {
    const calls = backend({ hasKey: true, ask: answer('Pasos locales', [], true) })
    render(HelpView)
    const input = await composer()
    await fireEvent.input(input, { target: { value: 'mi borrador' } })

    await fireEvent.click(
      await screen.findByRole('button', { name: '¿Cómo creo mi primera colección?' })
    )

    await waitFor(() => expect(calls).toHaveLength(1))
    expect((calls[0] as { question: string }).question).toBe('¿Cómo creo mi primera colección?')
    expect(input).toHaveValue('mi borrador')
  })

  it('falls back to built-in suggestions when the faq list fails', async () => {
    mockInvoke.mockImplementation(async (command: string) => {
      if (command === 'help_status') return { hasOpenrouterKey: true }
      if (command === 'help_faq_list') throw new Error('denied')
      return undefined
    })
    render(HelpView)
    await composer()

    expect(await screen.findByRole('button', { name: '¿Cómo importo un PDF?' })).toBeInTheDocument()
  })

  it('«Ver input» comes after «Mis documentos», as the last option', async () => {
    backend({ hasKey: true })
    render(HelpView)
    await composer()

    const documents = screen.getByRole('checkbox', { name: 'Mis documentos' })
    const toggle = screen.getByRole('button', { name: 'Ver input' })
    expect(
      documents.compareDocumentPosition(toggle) & Node.DOCUMENT_POSITION_FOLLOWING
    ).toBeTruthy()
    const row = toggle.closest('.help-view__optins') as HTMLElement
    expect(row.lastElementChild).toBe(toggle)
  })

  it('preview shows the exact diagnostic text', async () => {
    backend({ hasKey: true })
    render(HelpView)
    await composer()

    await fireEvent.click(screen.getByRole('button', { name: 'Ver input' }))

    expect(await previewBlock()).toBeInTheDocument()
    expect(mockInvoke).toHaveBeenCalledWith('help_diagnostics_preview')
  })

  it('checkbox on: the send passes exactly the previewed text, then resets to off', async () => {
    const askCalls = backend({ hasKey: true })
    render(HelpView)
    await composer()

    await fireEvent.click(screen.getByRole('checkbox', { name: 'Diagnóstico' }))
    await fireEvent.click(screen.getByRole('button', { name: 'Ver input' }))
    await previewBlock()

    const previewCalls = mockInvoke.mock.calls.filter(
      ([command]) => command === 'help_diagnostics_preview'
    ).length

    await sendQuestion('Falla la transcripción')

    await waitFor(() => expect(askCalls).toHaveLength(1))
    expect(askCalls[0]).toEqual({
      question: 'Falla la transcripción',
      history: [],
      diagnostics: PREVIEW_TEXT,
      requestId: expect.any(String),
      conversationId: expect.any(String),
      locale: 'es',
      screenContext: { view: 'home' },
    })
    // The preview is reused, not fetched again for the send.
    expect(
      mockInvoke.mock.calls.filter(([command]) => command === 'help_diagnostics_preview')
    ).toHaveLength(previewCalls)
    expect(screen.getByRole('checkbox', { name: 'Diagnóstico' })).not.toBeChecked()
  })

  it('checkbox on without a preview fetches it for the send', async () => {
    const askCalls = backend({ hasKey: true })
    render(HelpView)
    await composer()

    await fireEvent.click(screen.getByRole('checkbox', { name: 'Diagnóstico' }))
    await sendQuestion('Falla algo')

    await waitFor(() => expect(askCalls).toHaveLength(1))
    expect(askCalls[0]).toEqual({
      question: 'Falla algo',
      history: [],
      diagnostics: PREVIEW_TEXT,
      requestId: expect.any(String),
      conversationId: expect.any(String),
      locale: 'es',
      screenContext: { view: 'home' },
    })
  })

  it('leaves diagnostics out when the checkbox is off even after previewing', async () => {
    const askCalls = backend({ hasKey: true })
    render(HelpView)
    await composer()

    await fireEvent.click(screen.getByRole('button', { name: 'Ver input' }))
    await previewBlock()
    await sendQuestion('Otra pregunta')

    await waitFor(() => expect(askCalls).toHaveLength(1))
    expect('diagnostics' in (askCalls[0] as Record<string, unknown>)).toBe(false)
  })

  it('a missing-key rejection mid-chat shows the key message and keeps the draft', async () => {
    backend({ hasKey: true, ask: new Error('help_no_openrouter_key') })
    render(HelpView)

    await sendQuestion('¿Cómo importo?')

    const alert = await screen.findByRole('alert')
    expect(alert).toHaveTextContent('Cargá tu clave en Configuración')
    expect(screen.getByRole('textbox', { name: 'Escribí tu pregunta…' })).toHaveValue(
      '¿Cómo importo?'
    )
  })

  it('a generic failure shows a notice and keeps the typed question', async () => {
    backend({ hasKey: true, ask: new Error('boom') })
    render(HelpView)

    await sendQuestion('¿Cómo importo?')

    expect(await screen.findByRole('alert')).toHaveTextContent(
      'No se pudo responder. Probá de nuevo.'
    )
    expect(screen.getByRole('textbox', { name: 'Escribí tu pregunta…' })).toHaveValue(
      '¿Cómo importo?'
    )
  })

  it('a failed status check is not reported as a missing key', async () => {
    mockInvoke.mockImplementation(async (command: string) => {
      if (command === 'help_status') throw new Error('Command help_status not allowed by ACL')
      if (command === 'help_faq_list') return DEFAULT_FAQ
      return undefined
    })
    render(HelpView)

    expect(await screen.findByRole('textbox')).toBeInTheDocument()
    expect(screen.queryByText('La ayuda usa tu cuenta de OpenRouter')).not.toBeInTheDocument()
  })

  it('shows a loading state while waiting for the answer', async () => {
    let release!: (value: unknown) => void
    mockInvoke.mockImplementation(async (command: string) => {
      if (command === 'help_status') return { hasOpenrouterKey: true }
      if (command === 'help_faq_list') return DEFAULT_FAQ
      if (command === 'help_ask') return new Promise((resolve) => (release = resolve))
      return undefined
    })
    render(HelpView)

    await sendQuestion('¿Cómo importo?')

    expect(await screen.findByText('Buscando en el manual…')).toBeInTheDocument()
    release(answer('listo', []))
    await waitFor(() =>
      expect(screen.queryByText('Buscando en el manual…')).not.toBeInTheDocument()
    )
  })

  it('S12: does not resend document-derived answers without renewed consent', async () => {
    const secret = 'El cabildo aprobó el presupuesto reservado.'
    const calls = backend({
      hasKey: true,
      ask: { answer: secret, sources: [], local: false, documents: [{ title: 'Acta privada' }] },
    })
    render(HelpView)
    await composer()
    await fireEvent.click(screen.getByRole('checkbox', { name: 'Mis documentos' }))
    await sendQuestion('¿Qué dice mi acta?')
    await screen.findByText(secret)

    await sendQuestion('Explicame las opciones de ayuda')
    await waitFor(() => expect(calls).toHaveLength(2))
    const next = calls[1] as { documents?: boolean; history: Array<{ content: string }> }
    expect(next.documents).not.toBe(true)
    expect(next.history.map((turn) => turn.content).join('\n')).not.toContain(secret)
    expect(next.history.map((turn) => turn.content)).toContain('¿Qué dice mi acta?')
  })

  it('caps the history sent at 12 turns, the most the settings allow', async () => {
    let n = 0
    const askCalls = backend({ hasKey: true })
    mockInvoke.mockImplementation(async (command: string, args?: unknown) => {
      if (command === 'help_status') return { hasOpenrouterKey: true }
      if (command === 'help_faq_list') return DEFAULT_FAQ
      if (command === 'help_diagnostics_preview') return PREVIEW_TEXT
      if (command === 'help_ask') {
        askCalls.push(args)
        n += 1
        return answer(`respuesta ${n}`, [])
      }
      return undefined
    })
    render(HelpView)
    await composer()

    for (let i = 0; i < 8; i += 1) {
      const input = screen.getByRole('textbox', { name: 'Escribí tu pregunta…' })
      await fireEvent.input(input, { target: { value: `pregunta ${i}` } })
      await fireEvent.click(screen.getByRole('button', { name: 'Enviar' }))
      await screen.findByText(`respuesta ${i + 1}`)
    }

    expect(askCalls).toHaveLength(8)
    const last = askCalls[7] as { history: Array<{ content: string }> }
    expect(last.history).toHaveLength(12)
    expect(last.history[0]?.content).toBe('pregunta 1')
  })

  it('hints at the diagnostics opt-in through its info icon tooltip, not a paragraph', async () => {
    backend({ hasKey: true })
    render(HelpView)
    await composer()

    expect(
      screen.getByRole('button', { name: 'Más información sobre Diagnóstico' })
    ).toHaveAttribute(
      'data-tooltip',
      'Viaja a OpenRouter junto con tu pregunta. No incluye claves ni el contenido de tus documentos.'
    )
  })

  describe('embedded in the floating panel (T15)', () => {
    it('hides the big header card but keeps the chat usable', async () => {
      backend({ hasKey: true })
      render(HelpView, { props: { embedded: true } })
      await composer()

      expect(document.querySelector('.help-view--embedded')).not.toBeNull()
      expect(document.querySelector('.help-view__header')).toBeNull()
      expect(
        screen.queryByText('Preguntá cómo usar EntropIA o qué hacer cuando algo falla')
      ).not.toBeInTheDocument()
    })

    it('without the prop the full-page header card stays', async () => {
      backend({ hasKey: true })
      render(HelpView)
      await composer()

      expect(document.querySelector('.help-view__header')).not.toBeNull()
      expect(
        screen.getByText('Preguntá cómo usar EntropIA o qué hacer cuando algo falla')
      ).toBeInTheDocument()
    })

    it('the composer lives in the fixed footer region', async () => {
      backend({ hasKey: true })
      render(HelpView)
      const input = await composer()

      expect(input.closest('.help-view__composer')).not.toBeNull()
      const send = screen.getByRole('button', { name: 'Enviar' })
      expect(send.closest('.help-view__composer')).not.toBeNull()
      expect(input).toHaveAttribute('rows', '1')
      expect(send.querySelector('[data-action-icon="arrow-up"]')).not.toBeNull()
    })

    it('the diagnostics preview renders inside the scrolling messages region', async () => {
      backend({ hasKey: true })
      render(HelpView)
      await composer()

      await fireEvent.click(screen.getByRole('button', { name: 'Ver input' }))

      const pre = await previewBlock()
      expect(pre.closest('.help-view__messages')).not.toBeNull()
      expect(pre.closest('.help-view__composer')).toBeNull()
    })
  })

  describe('agent approvals and steps (T22)', () => {
    it('lists the tool steps under the answer', async () => {
      backend({
        hasKey: true,
        ask: {
          answer: 'Listo',
          sources: [],
          local: false,
          documents: [],
          steps: [
            { tool: 'collections_list', args: '{}', status: 'ok' },
            { tool: 'collections_create', args: '{"name":"SIMAPE"}', status: 'ok' },
          ],
          roundLimitReached: false,
          toolsUnavailable: false,
        },
      })
      render(HelpView)

      await sendQuestion('Creá una colección SIMAPE')

      await screen.findByText('Listo')
      await expandMeta('Fuentes y pasos (2)')
      expect(
        screen.getByText('Usó: Listó colecciones, Creó la colección «SIMAPE»')
      ).toBeInTheDocument()
    })

    it('no steps line when the answer ran no tools', async () => {
      backend({ hasKey: true, ask: answer('Respuesta de ayuda', []) })
      render(HelpView)

      await sendQuestion('¿Cómo importo?')

      expect(await screen.findByText('Respuesta de ayuda')).toBeInTheDocument()
      expect(screen.queryByText(/Usó:/)).not.toBeInTheDocument()
      // No metadata at all: not even the disclosure toggle renders.
      expect(screen.queryByRole('button', { name: /Fuentes y pasos/ })).not.toBeInTheDocument()
    })

    it('notes the round limit and unavailable tools', async () => {
      backend({
        hasKey: true,
        ask: {
          answer: 'A medias',
          sources: [],
          local: false,
          documents: [],
          steps: [{ tool: 'search_items', args: '{"query":"x"}', status: 'ok' }],
          roundLimitReached: true,
          toolsUnavailable: true,
        },
      })
      render(HelpView)

      await sendQuestion('Hacé muchas cosas')

      expect(await screen.findByText('A medias')).toBeInTheDocument()
      expect(screen.getByText(/límite de rondas/)).toBeInTheDocument()
      expect(screen.getByText(/sin usar herramientas/)).toBeInTheDocument()
    })
  })

  describe('live steps and Detener (T24)', () => {
    /** The last help://step handler, the way the approval tests read theirs. */
    async function fireStep(step: {
      requestId: string
      tool: string
      args: string
      status: string
    }) {
      const { listen } = await import('@tauri-apps/api/event')
      const handlers = vi
        .mocked(listen)
        .mock.calls.filter(([name]) => name === 'help://step')
        .map(([, handler]) => handler) as Array<(event: { payload: typeof step }) => void>
      const handler = handlers.at(-1)
      if (!handler) throw new Error('HelpView is not listening to help://step')
      handler({ payload: step })
    }

    /** An ask that stays in flight until the test releases it. */
    function deferredBackend(askCalls: unknown[]) {
      let release!: (value: unknown) => void
      mockInvoke.mockImplementation(async (command: string, args?: unknown) => {
        if (command === 'help_status') return { hasOpenrouterKey: true }
        if (command === 'help_faq_list') return DEFAULT_FAQ
        if (command === 'help_ask') {
          askCalls.push(args)
          return new Promise((resolve) => (release = resolve))
        }
        return undefined
      })
      return (value: unknown) => release(value)
    }

    it('sends a requestId generated per question', async () => {
      const askCalls: unknown[] = []
      backend({ hasKey: true })
      const calls = askCalls
      mockInvoke.mockImplementation(async (command: string, args?: unknown) => {
        if (command === 'help_status') return { hasOpenrouterKey: true }
        if (command === 'help_faq_list') return DEFAULT_FAQ
        if (command === 'help_ask') {
          calls.push(args)
          return answer('listo', [])
        }
        return undefined
      })
      render(HelpView)

      await sendQuestion('¿Cómo importo?')

      await waitFor(() => expect(calls).toHaveLength(1))
      const first = calls[0] as { requestId?: unknown }
      expect(typeof first.requestId).toBe('string')
      expect((first.requestId as string).length).toBeGreaterThan(0)
    })

    it('shows live steps in order under Pensando as they arrive, then the final list', async () => {
      const askCalls: unknown[] = []
      const release = deferredBackend(askCalls)
      render(HelpView)

      await sendQuestion('Creá una colección SIMAPE')

      expect(await screen.findByText('Buscando en el manual…')).toBeInTheDocument()
      const requestId = (askCalls[0] as { requestId: string }).requestId
      expect(requestId).toBeTruthy()

      await fireStep({ requestId, tool: 'collections_list', args: '{}', status: 'ok' })
      await fireStep({
        requestId,
        tool: 'collections_create',
        args: '{"name":"SIMAPE"}',
        status: 'ok',
      })

      expect(await screen.findByText('Listó colecciones')).toBeInTheDocument()
      expect(screen.getByText('Creó la colección «SIMAPE»')).toBeInTheDocument()

      // Steps from another run never leak into this question.
      await fireStep({ requestId: 'other-run', tool: 'items_list', args: '{}', status: 'ok' })
      expect(screen.queryByText('Listó documentos')).not.toBeInTheDocument()

      release({
        answer: 'Listo',
        sources: [],
        local: false,
        documents: [],
        steps: [
          { tool: 'collections_list', args: '{}', status: 'ok' },
          { tool: 'collections_create', args: '{"name":"SIMAPE"}', status: 'ok' },
        ],
        roundLimitReached: false,
        toolsUnavailable: false,
      })

      expect(await screen.findByText('Listo')).toBeInTheDocument()
      // The final list stays under the answer; the live list is gone, so no
      // label shows twice. The final list lives behind the disclosure.
      await expandMeta('Fuentes y pasos (2)')
      expect(screen.queryByText('Buscando en el manual…')).not.toBeInTheDocument()
      expect(document.querySelectorAll('.help-view__live-steps li')).toHaveLength(0)
      expect(
        screen.getByText('Usó: Listó colecciones, Creó la colección «SIMAPE»')
      ).toBeInTheDocument()
    })

    it('marks a denied live step', async () => {
      const askCalls: unknown[] = []
      const release = deferredBackend(askCalls)
      render(HelpView)

      await sendQuestion('Creá una colección SIMAPE')
      await screen.findByText('Buscando en el manual…')
      const requestId = (askCalls[0] as { requestId: string }).requestId

      await fireStep({
        requestId,
        tool: 'collections_create',
        args: '{"name":"SIMAPE"}',
        status: 'denied',
      })

      expect(await screen.findByText('Creó la colección «SIMAPE» (denegado)')).toBeInTheDocument()
      release({
        answer: 'No puedo sin tu aprobación.',
        sources: [],
        local: false,
        documents: [],
        steps: [{ tool: 'collections_create', args: '{"name":"SIMAPE"}', status: 'denied' }],
        roundLimitReached: false,
        toolsUnavailable: false,
      })
      expect(await screen.findByText('No puedo sin tu aprobación.')).toBeInTheDocument()
    })

    it('Detener swaps the send button and invokes help_stop with the run id', async () => {
      const askCalls: unknown[] = []
      const release = deferredBackend(askCalls)
      render(HelpView)

      await sendQuestion('Hacé muchas cosas')

      const stop = await screen.findByRole('button', { name: 'Detener' })
      expect(screen.queryByRole('button', { name: 'Enviar' })).not.toBeInTheDocument()
      const requestId = (askCalls[0] as { requestId: string }).requestId

      await fireEvent.click(stop)

      await waitFor(() => expect(mockInvoke).toHaveBeenCalledWith('help_stop', { requestId }))
      release({
        answer: 'Detenido.',
        sources: [],
        local: false,
        documents: [],
        steps: [{ tool: 'collections_list', args: '{}', status: 'ok' }],
        roundLimitReached: false,
        toolsUnavailable: false,
      })
      expect(await screen.findByText('Detenido.')).toBeInTheDocument()
      // The send button is back once the run settles.
      expect(await screen.findByRole('button', { name: 'Enviar' })).toBeInTheDocument()
    })
  })

  describe('MCP approval outcomes (T26)', () => {
    const UUID = '29189757-1545-411c-b1cc-93132f7aaab7'

    /** Fires a help://approval-outcome event the way the backend emits it. */
    async function fireOutcome(outcome: { approvalId: string; status: string; message: string }) {
      const { listen } = await import('@tauri-apps/api/event')
      const handlers = vi
        .mocked(listen)
        .mock.calls.filter(([name]) => name === 'help://approval-outcome')
        .map(([, handler]) => handler) as Array<(event: { payload: typeof outcome }) => void>
      const handler = handlers.at(-1)
      if (!handler) throw new Error('HelpView is not listening to help://approval-outcome')
      handler({ payload: outcome })
    }

    it('shows the pending request label while the owner decides, with the name', async () => {
      backend({
        hasKey: true,
        ask: {
          answer: 'Pedí borrarla; aprobala en el diálogo.',
          sources: [],
          local: false,
          documents: [],
          steps: [
            {
              tool: 'collections_delete',
              args: `{"collectionId":"${UUID}"}`,
              status: 'pending',
              target: 'SIMAPE',
              approvalId: 'apr_1',
            },
          ],
          roundLimitReached: false,
          toolsUnavailable: false,
        },
      })
      render(HelpView)

      await sendQuestion('Borrá la colección SIMAPE')

      expect(await screen.findByText('Pedí borrarla; aprobala en el diálogo.')).toBeInTheDocument()
      await expandMeta('Fuentes y pasos (1)')
      const label = await screen.findByText('Usó: Pidió borrar la colección «SIMAPE»')
      expect(label).toBeInTheDocument()
      expect(screen.queryByText(new RegExp(UUID))).not.toBeInTheDocument()
    })

    it('appends the outcome notice after the right answer and flips the step label', async () => {
      backend({
        hasKey: true,
        ask: {
          answer: 'Pedí borrarla; aprobala en el diálogo.',
          sources: [],
          local: false,
          documents: [],
          steps: [
            {
              tool: 'collections_delete',
              args: `{"collectionId":"${UUID}"}`,
              status: 'pending',
              target: 'SIMAPE',
              approvalId: 'apr_1',
            },
          ],
          roundLimitReached: false,
          toolsUnavailable: false,
        },
      })
      render(HelpView)

      await sendQuestion('Borrá la colección SIMAPE')
      await expandMeta('Fuentes y pasos (1)')
      await screen.findByText('Usó: Pidió borrar la colección «SIMAPE»')

      await fireOutcome({
        approvalId: 'apr_1',
        status: 'approved',
        message: 'Se eliminó la colección «SIMAPE».',
      })

      expect(await screen.findByText('Se eliminó la colección «SIMAPE».')).toBeInTheDocument()
      expect(await screen.findByText('Usó: Borró la colección «SIMAPE»')).toBeInTheDocument()
      expect(screen.queryByText('Usó: Pidió borrar la colección «SIMAPE»')).not.toBeInTheDocument()
      expect(screen.queryByText(new RegExp(UUID))).not.toBeInTheDocument()
      // The original answer stays: it was true when written.
      expect(screen.getByText('Pedí borrarla; aprobala en el diálogo.')).toBeInTheDocument()
    })

    it('marks a rejected outcome and keeps the raw id out of the label', async () => {
      backend({
        hasKey: true,
        ask: {
          answer: 'Pedí borrarla.',
          sources: [],
          local: false,
          documents: [],
          steps: [
            {
              tool: 'collections_delete',
              args: `{"collectionId":"${UUID}"}`,
              status: 'pending',
              target: 'SIMAPE',
              approvalId: 'apr_2',
            },
          ],
          roundLimitReached: false,
          toolsUnavailable: false,
        },
      })
      render(HelpView)

      await sendQuestion('Borrá la colección SIMAPE')
      await expandMeta('Fuentes y pasos (1)')
      await screen.findByText('Usó: Pidió borrar la colección «SIMAPE»')

      await fireOutcome({
        approvalId: 'apr_2',
        status: 'rejected',
        message: 'Rechazaste borrar la colección «SIMAPE»; no se borró nada.',
      })

      expect(
        await screen.findByText('Rechazaste borrar la colección «SIMAPE»; no se borró nada.')
      ).toBeInTheDocument()
      expect(
        await screen.findByText('Usó: Borrado rechazado: la colección «SIMAPE»')
      ).toBeInTheDocument()
      expect(screen.queryByText(new RegExp(UUID))).not.toBeInTheDocument()
    })

    it('an outcome for another answer does not touch this one', async () => {
      backend({
        hasKey: true,
        ask: {
          answer: 'Pedí borrarla.',
          sources: [],
          local: false,
          documents: [],
          steps: [
            {
              tool: 'collections_delete',
              args: `{"collectionId":"${UUID}"}`,
              status: 'pending',
              target: 'SIMAPE',
              approvalId: 'apr_3',
            },
          ],
          roundLimitReached: false,
          toolsUnavailable: false,
        },
      })
      render(HelpView)

      await sendQuestion('Borrá la colección SIMAPE')
      await expandMeta('Fuentes y pasos (1)')
      await screen.findByText('Usó: Pidió borrar la colección «SIMAPE»')

      await fireOutcome({
        approvalId: 'apr-other',
        status: 'approved',
        message: 'Se eliminó la colección «Otra».',
      })

      expect(screen.queryByText('Se eliminó la colección «Otra».')).not.toBeInTheDocument()
      expect(screen.getByText('Usó: Pidió borrar la colección «SIMAPE»')).toBeInTheDocument()
    })
  })

  describe('inline approvals as a dialog (T27)', () => {
    /** Fires a help://approval request the way the backend emits it. */
    async function approvalRequest(request: { id: string; tool: string; summary: string }) {
      const { listen } = await import('@tauri-apps/api/event')
      const handlers = vi
        .mocked(listen)
        .mock.calls.filter(([name]) => name === 'help://approval')
        .map(([, handler]) => handler) as Array<(event: { payload: typeof request }) => void>
      const handler = handlers.at(-1)
      if (!handler) throw new Error('HelpView is not listening to help://approval')
      handler({ payload: request })
    }

    it('the approval arrives as a modal dialog, not a card in the conversation', async () => {
      backend({ hasKey: true })
      render(HelpView)
      await composer()

      await approvalRequest({
        id: 'help-apr-1',
        tool: 'collections_create',
        summary: 'Crear la colección «SIMAPE»',
      })

      const dialog = await screen.findByRole('dialog')
      expect(dialog).toHaveTextContent('La ayuda pide aprobación')
      expect(dialog).toHaveTextContent('Crear la colección «SIMAPE»')
      expect(screen.getByRole('button', { name: 'Aprobar' })).toBeInTheDocument()
      // No card stays pinned in the conversation.
      expect(document.querySelector('.help-view__bubble--approval')).toBeNull()
      await waitFor(() => expect(screen.getByRole('button', { name: 'Rechazar' })).toHaveFocus())
    })

    it('Aprobar answers, closes the dialog and adds an approved line', async () => {
      backend({ hasKey: true })
      render(HelpView)
      await composer()

      await approvalRequest({
        id: 'help-apr-2',
        tool: 'collections_create',
        summary: 'Crear la colección «SIMAPE»',
      })
      await fireEvent.click(await screen.findByRole('button', { name: 'Aprobar' }))

      await waitFor(() =>
        expect(mockInvoke).toHaveBeenCalledWith('help_approval_answer', {
          id: 'help-apr-2',
          approved: true,
        })
      )
      await waitFor(() => expect(screen.queryByRole('dialog')).not.toBeInTheDocument())
      expect(await screen.findByText('Aprobaste: Crear la colección «SIMAPE»')).toBeInTheDocument()
      expect(document.querySelector('.help-view__bubble--approval')).toBeNull()
    })

    it('Rechazar answers negatively and adds a rejected line', async () => {
      backend({ hasKey: true })
      render(HelpView)
      await composer()

      await approvalRequest({
        id: 'help-apr-3',
        tool: 'collections_create',
        summary: 'Crear la colección «SIMAPE»',
      })
      await fireEvent.click(await screen.findByRole('button', { name: 'Rechazar' }))

      await waitFor(() =>
        expect(mockInvoke).toHaveBeenCalledWith('help_approval_answer', {
          id: 'help-apr-3',
          approved: false,
        })
      )
      await waitFor(() => expect(screen.queryByRole('dialog')).not.toBeInTheDocument())
      expect(await screen.findByText('Rechazaste: Crear la colección «SIMAPE»')).toBeInTheDocument()
      expect(document.querySelector('.help-view__bubble--approval')).toBeNull()
    })

    it('Escape rejects, closes the dialog and adds a rejected line', async () => {
      backend({ hasKey: true })
      render(HelpView)
      await composer()

      await approvalRequest({
        id: 'help-apr-4',
        tool: 'collections_create',
        summary: 'Crear la colección «SIMAPE»',
      })
      await screen.findByRole('dialog')
      await fireEvent.keyDown(window, { key: 'Escape' })

      await waitFor(() =>
        expect(mockInvoke).toHaveBeenCalledWith('help_approval_answer', {
          id: 'help-apr-4',
          approved: false,
        })
      )
      await waitFor(() => expect(screen.queryByRole('dialog')).not.toBeInTheDocument())
      expect(await screen.findByText('Rechazaste: Crear la colección «SIMAPE»')).toBeInTheDocument()
    })
  })

  describe('responsive opt-ins (T28)', () => {
    const DIAG_HINT =
      'Viaja a OpenRouter junto con tu pregunta. No incluye claves ni el contenido de tus documentos.'
    const DOCS_HINT = 'Fragmentos de tus documentos viajarán a OpenRouter solo por esta pregunta.'

    it('the three opt-ins share one row and the engine note sits below the question box', async () => {
      backend({
        hasKey: true,
        status: { localEngine: true, localModelReady: true, model: 'openai/gpt-5.6-luna' },
      })
      render(HelpView)
      await composer()

      const remote = await screen.findByRole('checkbox', {
        name: 'OpenRouter',
      })
      const row = document.querySelector('.help-view__optins') as HTMLElement
      expect(row).not.toBeNull()
      expect(row.contains(remote)).toBe(true)
      expect(within(row).getByRole('checkbox', { name: 'Diagnóstico' })).toBeInTheDocument()
      expect(within(row).getByRole('checkbox', { name: 'Mis documentos' })).toBeInTheDocument()

      const note = screen.getByText(
        /Responde otro-modelo\.gguf en local, en este equipo y solo con el manual/
      )
      const box = screen.getByRole('textbox', { name: 'Escribí tu pregunta…' })
      expect(box.compareDocumentPosition(note) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy()
    })

    it('normal and maximized sizes keep the opt-ins in one row container', async () => {
      backend({ hasKey: true })
      const { unmount } = render(HelpView, { props: { embedded: true } })
      await composer()
      expect(document.querySelectorAll('.help-view__optins')).toHaveLength(1)
      expect(document.querySelector('.help-view__optins')).toHaveClass('help-view__optins--compact')
      unmount()

      backend({ hasKey: true })
      render(HelpView, { props: { embedded: true, maximized: true } })
      await composer()
      expect(document.querySelectorAll('.help-view__optins')).toHaveLength(1)
      expect(document.querySelector('.help-view__optins')).not.toHaveClass(
        'help-view__optins--compact'
      )
    })

    it('hints live on superscript info icons as tooltips, not in paragraphs', async () => {
      backend({ hasKey: true })
      render(HelpView)
      await composer()

      expect(document.querySelector('.help-view__hint')).toBeNull()

      const diagIcon = screen.getByRole('button', {
        name: 'Más información sobre Diagnóstico',
      })
      const docsIcon = screen.getByRole('button', {
        name: 'Más información sobre Mis documentos',
      })
      expect(diagIcon).toHaveAttribute('data-tooltip', DIAG_HINT)
      expect(docsIcon).toHaveAttribute('data-tooltip', DOCS_HINT)
      for (const [icon, hint] of [
        [diagIcon, DIAG_HINT],
        [docsIcon, DOCS_HINT],
      ] as const) {
        const describedBy = icon.getAttribute('aria-describedby')
        expect(describedBy).toBeTruthy()
        expect(document.getElementById(describedBy!)?.textContent).toBe(hint)
      }
      expect(diagIcon.querySelector('svg[data-action-icon="info"]')).not.toBeNull()
      expect(docsIcon.querySelector('svg[data-action-icon="info"]')).not.toBeNull()
    })

    it('the floating panel keeps all four controls on one line (stylesheet contract)', async () => {
      const { readFileSync } = await import('node:fs')
      const { resolve } = await import('node:path')
      const styles = readFileSync(resolve(import.meta.dirname, 'HelpView.svelte'), 'utf-8')
        .split('<style>')[1]
        ?.replace(/\/\*[\s\S]*?\*\//g, '')
      const rule = (selector: string): string => {
        const match = new RegExp(
          `(^|\\n)\\s*${selector.replace(/[.]/g, '\\.')}\\s*\\{([^}]*)\\}`
        ).exec(styles ?? '')
        expect(match, `${selector} is no longer in the stylesheet`).not.toBeNull()
        return match?.[2] ?? ''
      }
      const row = rule('.help-view__optins')
      expect(row).toMatch(/flex-wrap:\s*wrap\b/)
      const floating = rule('.help-view__optins--compact')
      expect(floating).toMatch(/flex-wrap:\s*nowrap\b/)
      expect(floating).toMatch(/white-space:\s*nowrap\b/)
      expect(row + floating).not.toMatch(/overflow(-x)?:\s*(auto|scroll|hidden|clip)/)
      const option = rule('.help-view__optin')
      expect(option).toMatch(/white-space:\s*nowrap/)
      expect(option).toMatch(/flex-shrink:\s*0/)
      // The hint icon reads as a superscript, not a paragraph.
      expect(rule('.help-view__info')).toMatch(/vertical-align:\s*super/)
      // ENT-005: the glyph sits right after the label's last letter. Its
      // 24px target starts at the glyph and is pulled back over the
      // checkbox's inline-end padding and the row gap.
      expect(rule('.help-view__info')).toMatch(/justify-content:\s*flex-start/)
      expect(rule('.help-view__info')).toMatch(
        /margin-inline-start:\s*calc\(-1 \* \(var\(--space-3\) \+ var\(--space-1\)\)\)/
      )
    })
  })

  describe('maximized conversation column (S21)', () => {
    it('maximized: the empty state, the bubbles and the preview render inside one column', async () => {
      backend({ hasKey: true, ask: answer('Respuesta de ayuda', []) })
      render(HelpView, { props: { embedded: true, maximized: true } })
      await composer()

      const messages = document.querySelector('.help-view__messages') as HTMLElement
      const column = within(messages).getByText('Probá con:').closest('.help-view__column')
      expect(column).not.toBeNull()
      // The empty-state card lives in the column.
      expect(
        within(column as HTMLElement).getByRole('button', { name: '¿Cómo importo un PDF?' })
      ).toBeInTheDocument()

      await sendQuestion('¿Cómo importo?')

      expect(
        within(column as HTMLElement).getByText('¿Cómo importo?', {
          selector: '.help-view__bubble--user',
        })
      ).toBeInTheDocument()
      expect(within(column as HTMLElement).getByText('Respuesta de ayuda')).toBeInTheDocument()

      // The diagnostics preview renders inside the column too.
      await fireEvent.click(screen.getByRole('button', { name: 'Ver input' }))
      const pre = await previewBlock()
      expect(pre.closest('.help-view__column')).not.toBeNull()
    })

    it('maximized: live steps render inside the column while the answer is in flight', async () => {
      let release!: (value: unknown) => void
      mockInvoke.mockImplementation(async (command: string) => {
        if (command === 'help_status') return { hasOpenrouterKey: true }
        if (command === 'help_faq_list') return DEFAULT_FAQ
        if (command === 'help_ask') return new Promise((resolve) => (release = resolve))
        return undefined
      })
      render(HelpView, { props: { embedded: true, maximized: true } })
      const input = await composer()
      await fireEvent.input(input, { target: { value: '¿Cómo importo?' } })
      await fireEvent.click(screen.getByRole('button', { name: 'Enviar' }))

      const column = document.querySelector('.help-view__column') as HTMLElement
      expect(within(column).getByText('Buscando en el manual…')).toBeInTheDocument()
      release(answer('listo', []))
      expect(await within(column).findByText('listo')).toBeInTheDocument()
    })

    it('floating: no column wrapper, the messages keep their layout', async () => {
      backend({ hasKey: true })
      render(HelpView)
      await composer()

      expect(document.querySelector('.help-view--maximized')).toBeNull()
      expect(document.querySelector('.help-view__column')).toBeNull()
      expect(screen.getByText('Probá con:')).toBeInTheDocument()
    })
  })
})

describe('answer metadata disclosure (S20)', () => {
  // Like the `HelpView` block above: this top-level describe needs its own
  // reset, otherwise the English test below leaks `en` into the history
  // block that runs after it.
  beforeEach(() => {
    locale.set('es')
    navigationRef.navigate.mockReset()
    navigationRef.openRootSection.mockReset()
    mockInvoke.mockReset()
  })
  const MIXED = {
    answer: 'Pasos locales',
    sources: [
      { chapter: 'Capítulo 4', title: '4.2' },
      { chapter: 'Sincronización', title: 'card', kind: 'screenMap' },
    ],
    local: true,
    documents: [{ title: 'Acta del cabildo' }],
    steps: [
      { tool: 'collections_list', args: '{}', status: 'ok' },
      { tool: 'collections_create', args: '{"name":"SIMAPE"}', status: 'ok' },
    ],
    roundLimitReached: false,
    toolsUnavailable: false,
  }

  it('is collapsed by default: one quiet line with the count, metadata hidden', async () => {
    backend({ hasKey: true, ask: MIXED })
    render(HelpView)

    await sendQuestion('¿Cómo importo un PDF?')

    expect(await screen.findByText('Pasos locales')).toBeInTheDocument()
    // 2 sources + 1 document + 2 steps.
    const toggle = screen.getByRole('button', { name: 'Fuentes y pasos (5)' })
    expect(toggle).toHaveAttribute('aria-expanded', 'false')
    // The local badge stays visible above the disclosure; the details do not.
    expect(screen.getByText('Respuesta local, sin consultar a OpenRouter')).toBeInTheDocument()
    expect(screen.queryByText(/Del manual/)).not.toBeInTheDocument()
    expect(screen.queryByText(/De tus documentos/)).not.toBeInTheDocument()
    expect(screen.queryByText(/Usó:/)).not.toBeInTheDocument()
  })

  it('expands on click and collapses again, with an accessible group label', async () => {
    backend({ hasKey: true, ask: MIXED })
    render(HelpView)

    await sendQuestion('¿Cómo importo un PDF?')

    const toggle = await screen.findByRole('button', { name: 'Fuentes y pasos (5)' })
    await fireEvent.click(toggle)

    expect(toggle).toHaveAttribute('aria-expanded', 'true')
    const details = screen.getByRole('group', { name: 'Detalle de fuentes y pasos' })
    expect(details).toBeInTheDocument()
    expect(within(details).getByText('Del manual: Capítulo 4 › 4.2')).toBeInTheDocument()
    expect(
      within(details).getByText('Del mapa de pantallas: Sincronización › card')
    ).toBeInTheDocument()
    expect(within(details).getByText('De tus documentos: Acta del cabildo')).toBeInTheDocument()
    expect(
      within(details).getByText('Usó: Listó colecciones, Creó la colección «SIMAPE»')
    ).toBeInTheDocument()

    await fireEvent.click(toggle)
    expect(toggle).toHaveAttribute('aria-expanded', 'false')
    expect(screen.queryByText(/Del manual/)).not.toBeInTheDocument()
  })

  it('labels the toggle in English too', async () => {
    locale.set('en')
    backend({
      hasKey: true,
      ask: {
        answer: 'Local steps',
        sources: [{ chapter: 'Chapter 4', title: '4.2' }],
        local: true,
      },
    })
    render(HelpView)

    const input = await screen.findByRole('textbox', { name: 'Type your question…' })
    await fireEvent.input(input, { target: { value: 'How do I import a PDF?' } })
    await fireEvent.click(screen.getByRole('button', { name: 'Send' }))

    expect(await screen.findByText('Local steps')).toBeInTheDocument()
    expect(screen.getByRole('button', { name: 'Sources and steps (1)' })).toHaveAttribute(
      'aria-expanded',
      'false'
    )
  })

  it('S21: the maximized conversation lives in one centred 70% column (stylesheet contract)', async () => {
    const { readFileSync } = await import('node:fs')
    const { resolve } = await import('node:path')
    const styles = readFileSync(resolve(import.meta.dirname, 'HelpView.svelte'), 'utf-8')
      .split('<style>')[1]
      ?.replace(/\/\*[\s\S]*?\*\//g, '')
    const rule = (selector: string): string => {
      const match = new RegExp(
        `(^|\\n)\\s*${selector.replace(/[.]/g, '\\.')}\\s*\\{([^}]*)\\}`
      ).exec(styles ?? '')
      expect(match, `${selector} is no longer in the stylesheet`).not.toBeNull()
      return match?.[2] ?? ''
    }
    // The T31 per-bubble ch cap is gone: no bubble is measured in ch any more.
    expect(styles).not.toMatch(/72ch/)
    // One centred column, 70% of the panel (15% margin each side), never
    // narrower than the floating panel's content.
    expect(rule('.help-view--maximized .help-view__column')).toMatch(/width:\s*70%/)
    expect(rule('.help-view--maximized .help-view__column')).toMatch(/margin-inline:\s*auto/)
    expect(rule('.help-view--maximized .help-view__column')).toMatch(/min-width:/)
    // Inside the column the zig-zag: the user bubble docks at the column's
    // right edge, the assistant at the left, each capped so the alternation
    // reads clearly.
    expect(rule('.help-view--maximized .help-view__column .help-view__bubble')).toMatch(
      /max-width:\s*85%/
    )
    expect(rule('.help-view--maximized .help-view__column .help-view__bubble--user')).toMatch(
      /align-self:\s*flex-end/
    )
    expect(rule('.help-view--maximized .help-view__column .help-view__bubble--assistant')).toMatch(
      /align-self:\s*flex-start/
    )
  })

  it('the starters read as a list and the quiet controls keep the shared focus ring', async () => {
    const { readFileSync } = await import('node:fs')
    const { resolve } = await import('node:path')
    const styles = readFileSync(resolve(import.meta.dirname, 'HelpView.svelte'), 'utf-8')
      .split('<style>')[1]
      ?.replace(/\/\*[\s\S]*?\*\//g, '')
    const rule = (selector: string): string => {
      const match = new RegExp(
        `(^|\\n)\\s*${selector.replace(/[.]/g, '\\.')}\\s*\\{([^}]*)\\}`
      ).exec(styles ?? '')
      expect(match, `${selector} is no longer in the stylesheet`).not.toBeNull()
      return match?.[2] ?? ''
    }
    // A tidy column of full-width rows, not wrapping pills.
    expect(rule('.help-view__suggestions-list')).toMatch(/flex-direction:\s*column/)
    expect(rule('.help-view__suggestions-list')).toMatch(/align-items:\s*stretch/)
    // Every keyboard-reachable quiet control draws the shared ring.
    expect(rule('.help-view__meta-toggle:focus-visible')).toMatch(/box-shadow:\s*var\(--focus-ring/)
    expect(rule('.help-view__preview-toggle:focus-visible')).toMatch(
      /box-shadow:\s*var\(--focus-ring/
    )
    // The superscript hint is a 12px glyph on a 24px target.
    expect(rule('.help-view__info')).toMatch(/min-width:\s*24px/)
    expect(rule('.help-view__info')).toMatch(/min-height:\s*24px/)
  })
})

describe('conversation history (S19)', () => {
  const NOW = Date.UTC(2026, 5, 15, 12, 0, 0)
  const SAVED = [
    { id: 'c-1', title: '¿Cómo importo un PDF?', updatedAt: NOW - 5 * 60_000, messageCount: 2 },
    { id: 'c-2', title: 'Falló la transcripción', updatedAt: NOW - 3 * 3_600_000, messageCount: 4 },
  ]

  beforeEach(() => {
    vi.spyOn(Date, 'now').mockReturnValue(NOW)
  })

  async function toggleHistory() {
    await composer()
    await fireEvent.click(screen.getByRole('button', { name: /Historial/ }))
  }

  it('is collapsed by default, with the count on the toggle', async () => {
    backend({ hasKey: true, list: SAVED })
    render(HelpView)
    await composer()

    expect(screen.getByRole('button', { name: 'Historial (2)' })).toBeInTheDocument()
    expect(document.querySelector('.help-view__history-list')).toBeNull()
    // The starter shares the title; the collapsed list shows no date.
    expect(screen.queryByText(/hace 5/)).not.toBeInTheDocument()
  })

  it('the toggle shows the list with title and relative date', async () => {
    backend({ hasKey: true, list: SAVED })
    render(HelpView)
    await toggleHistory()

    const list = document.querySelector('.help-view__history-list') as HTMLElement
    expect(list).not.toBeNull()
    // Scoped to the list: the starters share these titles.
    expect(within(list).getByText('¿Cómo importo un PDF?')).toBeInTheDocument()
    expect(within(list).getByText('Falló la transcripción')).toBeInTheDocument()
    // A relative date next to the title, in the UI language.
    expect(within(list).getByText(/hace 5/)).toBeInTheDocument()
  })

  it('opening a conversation loads its messages and the next question continues it', async () => {
    const askCalls: unknown[] = []
    backend({
      hasKey: true,
      list: SAVED,
      detail: {
        id: 'c-1',
        title: '¿Cómo importo un PDF?',
        messages: [
          { role: 'user', content: '¿Cómo importo un PDF?', meta: {} },
          {
            role: 'assistant',
            content: 'Arrastrá el PDF.',
            meta: {
              kind: 'answer',
              sources: [{ chapter: 'Capítulo 1', title: '1.1', kind: 'manual' }],
              documents: [],
              steps: [],
              local: true,
            },
          },
        ],
      },
      ask: answer('Otra respuesta', []),
      askCalls,
    })
    render(HelpView)
    await toggleHistory()

    // Scoped to the list: «¿Cómo importo un PDF?» is also a starter button.
    const list = document.querySelector('.help-view__history-list') as HTMLElement
    await fireEvent.click(within(list).getByRole('button', { name: /¿Cómo importo un PDF\?/ }))

    expect(await screen.findByText('Arrastrá el PDF.')).toBeInTheDocument()
    expect(screen.getByText('Respuesta local, sin consultar a OpenRouter')).toBeInTheDocument()
    // The list collapses once the conversation is open.
    expect(document.querySelector('.help-view__history-list')).toBeNull()

    await sendQuestion('¿Y después?')

    await waitFor(() => expect(askCalls).toHaveLength(1))
    expect((askCalls[0] as { conversationId?: unknown }).conversationId).toBe('c-1')
  })

  it('S12: a reopened document answer is not resent as history', async () => {
    // A stored answer built from the user's documents (S12) carries its
    // titles in `meta.documents`. Reopening it and asking again must not
    // resend that answer: its consent covered one question only. The
    // user's own question travels.
    const askCalls: unknown[] = []
    backend({
      hasKey: true,
      list: [
        {
          id: 'c-1',
          title: '¿Qué dice mi acta?',
          updatedAt: NOW - 5 * 60_000,
          messageCount: 2,
        },
      ],
      detail: {
        id: 'c-1',
        title: '¿Qué dice mi acta?',
        messages: [
          { role: 'user', content: '¿Qué dice mi acta?', meta: {} },
          {
            role: 'assistant',
            content: 'El acta dice esto.',
            meta: {
              kind: 'answer',
              sources: [],
              documents: [{ title: 'Acta' }],
              steps: [],
              local: false,
            },
          },
        ],
      },
      ask: answer('Otra respuesta', []),
      askCalls,
    })
    render(HelpView)
    await toggleHistory()

    const list = document.querySelector('.help-view__history-list') as HTMLElement
    await fireEvent.click(within(list).getByRole('button', { name: /¿Qué dice mi acta/ }))

    expect(await screen.findByText('El acta dice esto.')).toBeInTheDocument()

    await sendQuestion('¿Y después?')

    await waitFor(() => expect(askCalls).toHaveLength(1))
    const sent = askCalls[0] as { history: Array<{ role: string; content: string }> }
    expect(sent.history.map((turn) => turn.content)).toContain('¿Qué dice mi acta?')
    expect(sent.history.map((turn) => turn.content).join('\n')).not.toContain('El acta dice esto.')
  })

  it('the first answer brings the conversation id and later questions continue it', async () => {
    const askCalls: unknown[] = []
    backend({
      hasKey: true,
      ask: { answer: 'Listo', sources: [], conversationId: 'c-9' },
      askCalls,
    })
    render(HelpView)
    await composer()

    await sendQuestion('Primera pregunta')
    await screen.findByText('Listo')
    await sendQuestion('Segunda pregunta')

    await waitFor(() => expect(askCalls).toHaveLength(2))
    // The first question generated the id it sent: a non-empty string.
    const first = (askCalls[0] as { conversationId?: unknown }).conversationId
    expect(typeof first).toBe('string')
    expect((first as string).length).toBeGreaterThan(0)
    // The answer echoed the stored id; the second question continues it.
    expect((askCalls[1] as { conversationId?: unknown }).conversationId).toBe('c-9')
  })

  it('a new conversation starts empty and drops the stored id', async () => {
    const askCalls: unknown[] = []
    backend({
      hasKey: true,
      ask: { answer: 'Listo', sources: [], conversationId: 'c-9' },
      askCalls,
    })
    render(HelpView)
    await composer()

    await sendQuestion('Primera pregunta')
    await screen.findByText('Listo')

    await fireEvent.click(screen.getByRole('button', { name: 'Nueva conversación' }))

    expect(screen.queryByText('Listo')).not.toBeInTheDocument()
    expect(screen.getByText('Probá con:')).toBeInTheDocument()

    await sendQuestion('Otra cosa')

    await waitFor(() => expect(askCalls).toHaveLength(2))
    const second = (askCalls[1] as { conversationId?: unknown }).conversationId
    expect(typeof second).toBe('string')
    expect(second).not.toBe('c-9')
  })

  it('deleting the open conversation clears the panel', async () => {
    const historyCalls: unknown[] = []
    backend({
      hasKey: true,
      list: SAVED,
      detail: {
        id: 'c-1',
        title: '¿Cómo importo un PDF?',
        messages: [{ role: 'user', content: '¿Cómo importo un PDF?', meta: {} }],
      },
      historyCalls,
    })
    render(HelpView)
    await toggleHistory()
    const list = document.querySelector('.help-view__history-list') as HTMLElement
    await fireEvent.click(within(list).getByRole('button', { name: /¿Cómo importo un PDF\?/ }))
    await screen.findByText('¿Cómo importo un PDF?', { selector: '.help-view__bubble--user' })

    await toggleHistory()
    const deletes = screen.getAllByRole('button', { name: 'Eliminar conversación' })
    await fireEvent.click(deletes[0] as HTMLElement)

    await waitFor(() =>
      expect(historyCalls).toContainEqual({
        command: 'help_history_delete',
        args: { id: 'c-1' },
      })
    )
    expect(
      screen.queryByText('¿Cómo importo un PDF?', { selector: '.help-view__bubble--user' })
    ).not.toBeInTheDocument()
  })

  it('clear asks for confirmation and then deletes everything', async () => {
    const historyCalls: unknown[] = []
    backend({ hasKey: true, list: SAVED, historyCalls })
    render(HelpView)
    await toggleHistory()

    await fireEvent.click(screen.getByRole('button', { name: 'Borrar historial' }))

    const dialog = await screen.findByRole('dialog')
    expect(dialog).toHaveTextContent('¿Borrar el historial?')
    await fireEvent.click(within(dialog).getByRole('button', { name: 'Borrar' }))

    await waitFor(() =>
      expect(historyCalls).toContainEqual({ command: 'help_history_clear', args: undefined })
    )
    await waitFor(() =>
      expect(screen.getByRole('button', { name: 'Historial (0)' })).toBeInTheDocument()
    )
  })

  it('an inline approval decision is appended to the stored conversation', async () => {
    const historyCalls: unknown[] = []
    backend({
      hasKey: true,
      ask: { answer: 'Listo', sources: [], conversationId: 'c-7' },
      historyCalls,
    })
    render(HelpView)
    await composer()

    await sendQuestion('Creá una colección SIMAPE')
    await screen.findByText('Listo')

    const { listen } = await import('@tauri-apps/api/event')
    const handlers = vi
      .mocked(listen)
      .mock.calls.filter(([name]) => name === 'help://approval')
      .map(([, handler]) => handler) as Array<(event: { payload: unknown }) => void>
    handlers.at(-1)?.({
      payload: { id: 'help-apr-9', tool: 'collections_create', summary: 'Crear «SIMAPE»' },
    })
    await fireEvent.click(await screen.findByRole('button', { name: 'Aprobar' }))

    await waitFor(() =>
      expect(historyCalls).toContainEqual({
        command: 'help_history_append',
        args: { conversationId: 'c-7', role: 'assistant', content: 'Aprobaste: Crear «SIMAPE»' },
      })
    )
  })
})

describe('messages follow the newest answer', () => {
  beforeEach(() => {
    locale.set('es')
    navigationRef.navigate.mockReset()
    navigationRef.openRootSection.mockReset()
    mockInvoke.mockReset()
  })

  // happy-dom does no layout: the region is given a fixed box whose content
  // is taller than it, and scrollTop is clamped like a browser's.
  const VIEW_PX = 300
  const CONTENT_PX = 2000
  function simulateOverflow(): HTMLElement {
    const region = document.querySelector('.help-view__messages') as HTMLElement
    let top = 0
    Object.defineProperty(region, 'clientHeight', { get: () => VIEW_PX })
    Object.defineProperty(region, 'scrollHeight', { get: () => CONTENT_PX })
    Object.defineProperty(region, 'scrollTop', {
      get: () => top,
      set: (value: number) => {
        top = Math.max(0, Math.min(value, CONTENT_PX - VIEW_PX))
      },
    })
    return region
  }
  function readerScrollsTo(region: HTMLElement, top: number) {
    region.scrollTop = top
    region.dispatchEvent(new Event('scroll'))
  }

  it('keeps the first question visible when the compact panel loads its FAQ', async () => {
    let loadFaq!: (faq: typeof DEFAULT_FAQ) => void
    backend({ hasKey: true, faq: new Promise((resolve) => (loadFaq = resolve)) })
    render(HelpView, { props: { embedded: true } })
    await composer()
    const region = simulateOverflow()

    loadFaq(DEFAULT_FAQ)
    await screen.findByRole('button', { name: '¿Cómo creo mi primera colección?' })
    await new Promise((resolve) => setTimeout(resolve, 0))
    expect(region.scrollTop).toBe(0)
  })

  it('returns to the first FAQ when the mounted compact panel reopens', async () => {
    backend({ hasKey: true })
    const { rerender } = render(HelpView, { props: { embedded: true, open: true } })
    await composer()
    const region = simulateOverflow()
    readerScrollsTo(region, CONTENT_PX - VIEW_PX)

    await rerender({ embedded: true, open: false })
    expect(region.scrollTop).toBe(CONTENT_PX - VIEW_PX)
    await rerender({ embedded: true, open: true })
    expect(region.scrollTop).toBe(0)
  })

  it('shows the whole answer: sending scrolls to the end and the answer keeps it there', async () => {
    backend({ hasKey: true, ask: answer('Respuesta completa', []) })
    render(HelpView, { props: { embedded: true } })
    await composer()
    const region = simulateOverflow()
    readerScrollsTo(region, 0)

    await sendQuestion('¿Cómo importo?')
    expect(region.scrollTop).toBe(CONTENT_PX - VIEW_PX)

    expect(await screen.findByText('Respuesta completa')).toBeInTheDocument()
    await waitFor(() => expect(region.scrollTop).toBe(CONTENT_PX - VIEW_PX))
  })

  it('leaves the reader in older messages when they scroll up while the answer is generated', async () => {
    let release!: (value: unknown) => void
    mockInvoke.mockImplementation(async (command: string) => {
      if (command === 'help_status') return { hasOpenrouterKey: true }
      if (command === 'help_faq_list') return DEFAULT_FAQ
      if (command === 'help_ask') return new Promise((resolve) => (release = resolve))
      return undefined
    })
    render(HelpView, { props: { embedded: true } })
    await composer()
    const region = simulateOverflow()

    await sendQuestion('¿Cómo importo?')
    expect(await screen.findByText('Buscando en el manual…')).toBeInTheDocument()
    readerScrollsTo(region, 120)

    release(answer('Respuesta tardía', []))
    expect(await screen.findByText('Respuesta tardía')).toBeInTheDocument()
    await new Promise((resolve) => setTimeout(resolve, 0))
    expect(region.scrollTop).toBe(120)
  })
})
