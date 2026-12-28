import { beforeEach, describe, expect, it, vi } from 'vitest'
import { get } from 'svelte/store'

const { settingsGetMock, settingsSetMock } = vi.hoisted(() => ({
  settingsGetMock: vi.fn(),
  settingsSetMock: vi.fn(),
}))

vi.mock('$lib/settings', async () => {
  const actual = await vi.importActual<typeof import('$lib/settings')>('$lib/settings')
  return {
    ...actual,
    settingsGet: settingsGetMock,
    settingsSet: settingsSetMock,
  }
})

describe('i18n', () => {
  beforeEach(async () => {
    settingsGetMock.mockReset().mockResolvedValue(null)
    settingsSetMock.mockReset().mockResolvedValue(undefined)

    const { locale } = await import('./i18n')
    locale.set('es')
  })

  it('defaults to spanish when no preference is stored', async () => {
    const { initLocale, locale, t } = await import('./i18n')

    await initLocale()

    expect(settingsGetMock).toHaveBeenCalledWith('language')
    expect(get(locale)).toBe('es')
    expect(t('app.initializing')).toBe('Inicializando...')
  })

  it('loads a saved language preference when it exists', async () => {
    settingsGetMock.mockResolvedValueOnce('en')

    const { initLocale, locale, t } = await import('./i18n')

    await initLocale()

    expect(get(locale)).toBe('en')
    expect(t('app.initializing')).toBe('Initializing...')
  })

  it('persists locale changes through frontend settings', async () => {
    const { setLocale, locale } = await import('./i18n')

    await setLocale('en')

    expect(settingsSetMock).toHaveBeenCalledWith('language', 'en')
    expect(get(locale)).toBe('en')
  })

  it('loads saved portuguese and french preferences', async () => {
    const { initLocale, locale, t } = await import('./i18n')

    settingsGetMock.mockResolvedValueOnce('pt')
    await initLocale()
    expect(get(locale)).toBe('pt')
    expect(t('app.initializing')).toBe('Inicializando...')
    expect(t('home.title')).toBe('Início')

    settingsGetMock.mockResolvedValueOnce('fr')
    await initLocale()
    expect(get(locale)).toBe('fr')
    expect(t('home.title')).toBe('Accueil')
  })

  it('falls back to spanish for an unknown stored language', async () => {
    settingsGetMock.mockResolvedValueOnce('de')

    const { initLocale, locale } = await import('./i18n')

    await initLocale()

    expect(get(locale)).toBe('es')
  })

  it('shows english for a key portuguese or french lacks', async () => {
    const { locale, t } = await import('./i18n')
    const { pt } = await import('./i18n-pt')
    const { fr } = await import('./i18n-fr')
    const savedPt = pt['dbBrowser.copyCell']
    const savedFr = fr['dbBrowser.copyCell']
    delete pt['dbBrowser.copyCell']
    delete fr['dbBrowser.copyCell']
    try {
      locale.set('pt')
      expect(t('dbBrowser.copyCell')).toBe('Copy')
      locale.set('fr')
      expect(t('dbBrowser.copyCell')).toBe('Copy')
    } finally {
      pt['dbBrowser.copyCell'] = savedPt
      fr['dbBrowser.copyCell'] = savedFr
    }
  })

  it('interpolates parameters in portuguese and french copy', async () => {
    const { locale, t } = await import('./i18n')

    locale.set('pt')
    expect(t('collections.visibleCount.other', { count: 3 })).toBe('3 coleções')
    locale.set('fr')
    expect(t('collections.visibleCount.other', { count: 3 })).toBe('3 collections')
  })

  it('persists portuguese and french through frontend settings', async () => {
    const { setLocale, locale } = await import('./i18n')

    await setLocale('fr')

    expect(settingsSetMock).toHaveBeenCalledWith('language', 'fr')
    expect(get(locale)).toBe('fr')
    expect(document.documentElement.lang).toBe('fr')
  })

  it('maps every locale to an Intl tag and to a copy language', async () => {
    const { copyLocale, intlLocale } = await import('./i18n')

    expect(intlLocale('es')).toBe('es-AR')
    expect(intlLocale('en')).toBe('en-US')
    expect(intlLocale('pt')).toBe('pt-BR')
    expect(intlLocale('fr')).toBe('fr-FR')
    expect(copyLocale('es')).toBe('es')
    expect(copyLocale('en')).toBe('en')
    expect(copyLocale('pt')).toBe('en')
    expect(copyLocale('fr')).toBe('en')
  })

  // E2E 5090 finding: a note dated 8 December read «12/8/2026» in the
  // Spanish app, because `toLocaleDateString()` follows the OS, not the app.
  it('formats dates in the app language, not the system one', async () => {
    const { formatDate, formatDateTime, locale } = await import('./i18n')
    const eighthOfDecember = new Date(2026, 11, 8, 15, 30)

    locale.set('es')
    expect(formatDate(eighthOfDecember)).toBe('8/12/2026')
    expect(formatDateTime(eighthOfDecember)).toBe('8/12/2026, 15:30:00')

    locale.set('en')
    expect(formatDate(eighthOfDecember)).toBe('12/8/2026')
    expect(formatDate(eighthOfDecember.getTime(), { month: 'long' })).toBe('December')
  })

  it('exposes db browser action copy in both locales', async () => {
    const { locale, t } = await import('./i18n')

    expect(t('dbBrowser.copyCell')).toBe('Copiar')
    expect(t('dbBrowser.pageSizeLabel')).toBe('Filas por página')
    expect(t('dbBrowser.exportJson')).toBe('Exportar JSON')
    expect(t('dbBrowser.exportCsv')).toBe('Exportar CSV')

    locale.set('en')

    expect(t('dbBrowser.copyCell')).toBe('Copy')
    expect(t('dbBrowser.pageSizeLabel')).toBe('Rows per page')
    expect(t('dbBrowser.exportJson')).toBe('Export JSON')
    expect(t('dbBrowser.exportCsv')).toBe('Export CSV')
  })

  it('exposes bibliography derived-progress copy in both locales', async () => {
    const { locale, t } = await import('./i18n')
    const counts = {
      worksDone: 120,
      worksTotal: 450,
      passagesDone: 30,
      passagesTotal: 400,
    }

    expect(t('writing.zoteroBibliographySyncIndexing', { ...counts, eta: '12 min' })).toBe(
      'Fichas 120/450 · Pasajes 30/400 · ~12 min restantes'
    )
    expect(t('writing.zoteroBibliographySyncIndexingNoEta', counts)).toBe(
      'Fichas 120/450 · Pasajes 30/400'
    )
    expect(t('writing.zoteroEtaUnderMinute')).toBe('<1 min')
    expect(t('writing.zoteroEtaMinutes', { minutes: 12 })).toBe('12 min')
    expect(t('writing.zoteroEtaHoursMinutes', { hours: 2, minutes: 5 })).toBe('2 h 5 min')
    expect(t('batch.statusBibliography', counts)).toBe(
      'Bibliografía: fichas 120/450 · pasajes 30/400'
    )

    // The blocked backlog is said out loud, with what unblocks it — per
    // kind: embeddings wait on OpenRouter, pasajes on GLM-OCR, and both are
    // named briefly when both are parked.
    const waiting = { ...counts, blocked: 2812, reason: 'configurá OpenRouter en Configuración' }
    expect(t('writing.zoteroBlockedReasonEmbedding')).toBe('configurá OpenRouter en Configuración')
    expect(t('writing.zoteroBlockedReasonOcr')).toBe('configurá GLM-OCR en Configuración › OCR')
    expect(t('writing.zoteroBlockedReasonEmbeddingAndOcr')).toBe(
      'configurá OpenRouter en Configuración y GLM-OCR en Configuración › OCR'
    )
    expect(t('writing.zoteroBibliographySyncBlockedBacklog', waiting)).toBe(
      'Fichas 120/450 · Pasajes 30/400 · 2812 en espera: configurá OpenRouter en Configuración'
    )
    expect(
      t('writing.zoteroBibliographySyncIndexingWaiting', {
        ...counts,
        eta: '12 min',
        blocked: 70,
        reason: 'configurá OpenRouter en Configuración',
      })
    ).toBe(
      'Fichas 120/450 · Pasajes 30/400 · ~12 min restantes · 70 en espera: configurá OpenRouter en Configuración'
    )
    expect(t('batch.statusBibliographyWaiting', { ...counts, blocked: 70 })).toBe(
      'Bibliografía: fichas 120/450 · pasajes 30/400 · 70 en espera'
    )
    expect(t('batch.statusBibliographyBlocked', waiting)).toBe(
      'Bibliografía: 2812 en espera: configurá OpenRouter en Configuración'
    )
    // S5 / plan §2.6: the pull-before-pay gate's wait is one exact sentence.
    expect(t('batch.statusBibliographyWaitingSync')).toBe(
      'Bibliografía: esperando resultados de tus otros dispositivos…'
    )

    locale.set('en')

    expect(t('writing.zoteroBibliographySyncIndexing', { ...counts, eta: '12 min' })).toBe(
      'Works 120/450 · Passages 30/400 · ~12 min left'
    )
    expect(t('writing.zoteroBibliographySyncIndexingNoEta', counts)).toBe(
      'Works 120/450 · Passages 30/400'
    )
    expect(t('writing.zoteroEtaUnderMinute')).toBe('<1 min')
    expect(t('writing.zoteroEtaMinutes', { minutes: 12 })).toBe('12 min')
    expect(t('writing.zoteroEtaHoursMinutes', { hours: 2, minutes: 5 })).toBe('2 h 5 min')
    expect(t('batch.statusBibliography', counts)).toBe(
      'Bibliography: works 120/450 · passages 30/400'
    )

    const waitingEn = {
      ...counts,
      blocked: 2812,
      reason: 'configure OpenRouter in Settings',
    }
    expect(t('writing.zoteroBlockedReasonEmbedding')).toBe('configure OpenRouter in Settings')
    expect(t('writing.zoteroBlockedReasonOcr')).toBe('configure GLM-OCR in Settings › OCR')
    expect(t('writing.zoteroBlockedReasonEmbeddingAndOcr')).toBe(
      'configure OpenRouter in Settings and GLM-OCR in Settings › OCR'
    )
    expect(t('writing.zoteroBibliographySyncBlockedBacklog', waitingEn)).toBe(
      'Works 120/450 · Passages 30/400 · 2812 waiting: configure OpenRouter in Settings'
    )
    expect(
      t('writing.zoteroBibliographySyncIndexingWaiting', {
        ...counts,
        eta: '12 min',
        blocked: 70,
        reason: 'configure OpenRouter in Settings',
      })
    ).toBe(
      'Works 120/450 · Passages 30/400 · ~12 min left · 70 waiting: configure OpenRouter in Settings'
    )
    expect(t('batch.statusBibliographyWaiting', { ...counts, blocked: 70 })).toBe(
      'Bibliography: works 120/450 · passages 30/400 · 70 waiting'
    )
    expect(t('batch.statusBibliographyBlocked', waitingEn)).toBe(
      'Bibliography: 2812 waiting: configure OpenRouter in Settings'
    )
    expect(t('batch.statusBibliographyWaitingSync')).toBe(
      'Bibliography: waiting for results from your other devices…'
    )
  })

  it('exposes the running-work, OCR counter and sync tooltip copy in both locales', async () => {
    const { locale, t } = await import('./i18n')
    const current = { title: 'El problema del yute', done: 117, total: 1537 }
    const ocr = {
      worksDone: 13,
      worksTotal: 13,
      passagesDone: 10,
      passagesTotal: 26,
      pagesDone: 117,
      pagesTotal: 1537,
    }

    expect(t('writing.zoteroBibliographyCurrentPages', current)).toBe(
      'Procesando «El problema del yute»: página 117 de 1537'
    )
    expect(t('writing.zoteroBibliographyCurrentPagesEta', { ...current, eta: '3 h 40 min' })).toBe(
      'Procesando «El problema del yute»: página 117 de 1537 · ~3 h 40 min restantes'
    )
    expect(t('writing.zoteroBibliographyCurrent', { title: 'El problema del yute' })).toBe(
      'Procesando «El problema del yute»'
    )
    expect(
      t('writing.zoteroBibliographyCurrentEta', { title: 'El problema del yute', eta: '12 min' })
    ).toBe('Procesando «El problema del yute» · ~12 min restantes')
    expect(t('batch.statusBibliographyOcr', ocr)).toBe(
      'Bibliografía: fichas 13/13 · pasajes 10/26 · OCR 117/1537'
    )
    expect(t('batch.statusBibliographyWaitingOcr', { ...ocr, blocked: 2 })).toBe(
      'Bibliografía: fichas 13/13 · pasajes 10/26 · OCR 117/1537 · 2 en espera'
    )
    expect(t('writing.zoteroBibliographySyncReread')).toBe(
      'Vuelve a leer el catálogo de Zotero; no reinicia el procesamiento en curso'
    )

    locale.set('en')

    expect(t('writing.zoteroBibliographyCurrentPages', current)).toBe(
      'Processing “El problema del yute”: page 117 of 1537'
    )
    expect(t('writing.zoteroBibliographyCurrentPagesEta', { ...current, eta: '3 h 40 min' })).toBe(
      'Processing “El problema del yute”: page 117 of 1537 · ~3 h 40 min left'
    )
    expect(t('writing.zoteroBibliographyCurrent', { title: 'El problema del yute' })).toBe(
      'Processing “El problema del yute”'
    )
    expect(
      t('writing.zoteroBibliographyCurrentEta', { title: 'El problema del yute', eta: '12 min' })
    ).toBe('Processing “El problema del yute” · ~12 min left')
    expect(t('batch.statusBibliographyOcr', ocr)).toBe(
      'Bibliography: works 13/13 · passages 10/26 · OCR 117/1537'
    )
    expect(t('batch.statusBibliographyWaitingOcr', { ...ocr, blocked: 2 })).toBe(
      'Bibliography: works 13/13 · passages 10/26 · OCR 117/1537 · 2 waiting'
    )
    expect(t('writing.zoteroBibliographySyncReread')).toBe(
      'Re-reads the Zotero catalog; it does not restart the processing in course'
    )
  })

  it('exposes the research scope copy in both locales, reusing the chat keys', async () => {
    const { locale, t } = await import('./i18n')

    expect(t('ragChat.scopeLabel')).toBe('Buscar en')
    expect(t('ragChat.scopeCorpus')).toBe('Corpus')
    expect(t('ragChat.scopeBiblioteca')).toBe('Biblioteca')
    expect(t('ragChat.scopeBoth')).toBe('Ambos')
    expect(t('research.needLibrary')).toContain('biblioteca de Zotero sincronizada')

    locale.set('en')

    expect(t('ragChat.scopeLabel')).toBe('Search in')
    expect(t('ragChat.scopeBiblioteca')).toBe('Library')
    expect(t('ragChat.scopeBoth')).toBe('Both')
    expect(t('research.needLibrary')).toContain('synced Zotero library')
  })

  it('exposes the research model copy in both locales', async () => {
    const { locale, t } = await import('./i18n')

    // El selector de modelo de Investigación reusa el título de sugerencias
    // de Configuración: es la misma lista de OpenRouter.
    expect(t('research.modelLabel')).toBe('Modelo')
    expect(t('settings.suggestedModels')).toBe('Modelos sugeridos desde OpenRouter')

    locale.set('en')

    expect(t('research.modelLabel')).toBe('Model')
    expect(t('settings.suggestedModels')).toBe('Suggested models from OpenRouter')
  })

  it('exposes rag chat copy in both locales', async () => {
    const { locale, t } = await import('./i18n')

    expect(t('nav.ragChat')).toBe('Chat')
    expect(t('topbar.ragChatAria')).toBe('Abrir chat de investigación')
    expect(t('topbar.ragChatTitle')).toBe('Chat de investigación')
    expect(t('ragChat.title')).toBe('Chat de investigación')
    expect(t('ragChat.subtitle')).toBe(
      'Consultá la base de conocimiento de transcripciones y documentos OCR'
    )
    expect(t('ragChat.placeholder')).toBe('Escribí tu pregunta…')
    expect(t('ragChat.send')).toBe('Enviar')
    expect(t('ragChat.thinking')).toBe('Buscando en la base de conocimiento…')
    expect(t('ragChat.sources')).toBe('Fuentes')
    expect(t('ragChat.noResults')).toBe(
      'No encontré contenido relevante en la base de conocimiento para esa pregunta.'
    )
    expect(t('ragChat.emptyState')).toBe(
      'Hacé una pregunta sobre tus transcripciones y documentos. Las respuestas citan las fuentes.'
    )
    expect(t('ragChat.errorGeneric')).toBe('Ocurrió un error al consultar.')
    expect(t('ragChat.clear')).toBe('Nueva conversación')
    expect(t('ragChat.openSource')).toBe('Abrir fuente')
    expect(t('ragChat.conversations')).toBe('Conversaciones')
    expect(t('ragChat.noConversations')).toBe('Sin conversaciones todavía')
    expect(t('ragChat.deleteConversation')).toBe('Eliminar conversación')
    expect(t('ragChat.deleteConversationTitle')).toBe('¿Eliminar esta conversación?')
    expect(t('ragChat.deleteConversationMessage')).toBe(
      'Se va a eliminar la conversación y sus mensajes. Esta acción no se puede deshacer.'
    )
    expect(t('ragChat.confirmDelete')).toBe('Eliminar')
    expect(t('ragChat.editConversationName')).toBe('Editar nombre de la conversación')
    expect(t('ragChat.emptyConversationTitle')).toBe(
      'El nombre de la conversación no puede estar vacío.'
    )
    expect(t('ragChat.updateConversationTitleError')).toBe(
      'No se pudo guardar el nombre de la conversación.'
    )

    locale.set('en')

    expect(t('nav.ragChat')).toBe('Chat')
    expect(t('topbar.ragChatAria')).toBe('Open research chat')
    expect(t('topbar.ragChatTitle')).toBe('Research chat')
    expect(t('ragChat.title')).toBe('Research chat')
    expect(t('ragChat.subtitle')).toBe(
      'Query the knowledge base of transcriptions and OCR documents'
    )
    expect(t('ragChat.placeholder')).toBe('Type your question…')
    expect(t('ragChat.send')).toBe('Send')
    expect(t('ragChat.thinking')).toBe('Searching the knowledge base…')
    expect(t('ragChat.sources')).toBe('Sources')
    expect(t('ragChat.noResults')).toBe(
      'I did not find relevant content in the knowledge base for that question.'
    )
    expect(t('ragChat.emptyState')).toBe(
      'Ask a question about your transcriptions and documents. Answers cite their sources.'
    )
    expect(t('ragChat.errorGeneric')).toBe('Something went wrong while querying.')
    expect(t('ragChat.clear')).toBe('New conversation')
    expect(t('ragChat.openSource')).toBe('Open source')
    expect(t('ragChat.conversations')).toBe('Conversations')
    expect(t('ragChat.noConversations')).toBe('No conversations yet')
    expect(t('ragChat.deleteConversation')).toBe('Delete conversation')
    expect(t('ragChat.deleteConversationTitle')).toBe('Delete this conversation?')
    expect(t('ragChat.deleteConversationMessage')).toBe(
      'The conversation and its messages will be deleted. This action cannot be undone.'
    )
    expect(t('ragChat.confirmDelete')).toBe('Delete')
    expect(t('ragChat.editConversationName')).toBe('Edit conversation name')
    expect(t('ragChat.emptyConversationTitle')).toBe('The conversation name cannot be empty.')
    expect(t('ragChat.updateConversationTitleError')).toBe(
      'The conversation name could not be saved.'
    )
  })

  it('exposes settings prompts and model params copy in both locales', async () => {
    const { locale, t } = await import('./i18n')

    expect(t('settings.prompts.validate')).toBe('Validar cambios')
    expect(t('settings.promptValidation.valid')).toBe('Prompt válido.')
    expect(t('settings.promptValidation.missingText')).toBe('Debe incluir el placeholder {text}.')
    expect(t('settings.getApiKeyLink', { provider: 'OpenRouter' })).toBe(
      'Obtener API key en OpenRouter'
    )
    expect(t('settings.modelParams.invalidParam', { flow: 'Summary', param: 'topP' })).toBe(
      'Parámetro inválido en Summary: topP'
    )
    expect(t('settings.modelParams.hint.temperature')).toBe(
      'Temperatura: gradúa la creatividad de la respuesta generada (0-2)'
    )
    expect(t('settings.modelParams.hint.model')).toBe(
      'Modelo de este proceso, del proveedor elegido en el catálogo'
    )
    expect(t('settings.modelParams.hint.stopSequences')).toBe(
      'Secuencias de parada: hasta 4 coincidencias exactas, una por línea'
    )
    expect(t('settings.ragParamsTab')).toBe('RAG Params')
    expect(t('settings.ragParams.title')).toBe('RAG Params')
    expect(t('settings.ragParams.description')).toBe(
      'Estos parámetros ajustan la recuperación del chat de investigación. Los valores mostrados son los vigentes.'
    )
    expect(t('settings.ragParams.hint.temperature')).toBe(
      'Temperatura: gradúa la creatividad del modelo (0-2)'
    )
    expect(t('settings.ragParams.hint.maxTokens')).toBe(
      'Respuesta: limita tokens generados por el modelo (64-16000)'
    )
    expect(t('settings.ragParams.invalidParam', { param: 'topK' })).toBe(
      'Parámetro RAG inválido: topK'
    )
    expect(t('settings.ragParams.snippetVsContext')).toBe(
      'snippetMaxChars no puede superar contextMaxChars.'
    )
    expect(t('settings.ragParams.restoreDefaults')).toBe('Restaurar defaults')
    expect(t('settings.helpTab')).toBe('Ayuda')
    expect(t('settings.help.title')).toBe('Ayuda')
    expect(t('settings.help.description')).toBe(
      'Modelo, contexto y límites de la ayuda en la app. Los valores mostrados son los vigentes.'
    )
    expect(t('settings.help.hint.model')).toBe(
      'Modelo de la ayuda: vacío usa el modelo general de Configuración'
    )
    expect(t('settings.help.hint.contextChars')).toBe(
      'Contexto: caracteres del manual y del mapa de pantallas enviados al modelo (4000-60000)'
    )
    expect(t('settings.help.localAnswers')).toBe('Respuestas locales')
    expect(t('settings.help.label.maxRounds')).toBe('Vueltas máximas del agente')
    expect(t('settings.help.hint.maxRounds')).toBe(
      'Cada vuelta es una consulta paga a OpenRouter (1-20)'
    )
    expect(t('settings.help.invalidParam', { param: 'contextChars' })).toBe(
      'Parámetro de ayuda inválido: contextChars'
    )
    expect(t('settings.help.restoreDefaults')).toBe('Restaurar defaults')
    expect(t('help.includeDocuments')).toBe('Mis documentos')
    expect(t('help.useRemote')).toBe('OpenRouter')
    expect(t('help.includeDiagnostics')).toBe('Diagnóstico')
    expect(t('help.previewToggle')).toBe('Ver input')
    expect(t('help.documentsHint')).toBe(
      'Fragmentos de tus documentos viajarán a OpenRouter solo por esta pregunta.'
    )
    expect(t('help.documentsLabel')).toBe('De tus documentos')
    expect(t('help.metaToggle', { count: 5 })).toBe('Fuentes y pasos (5)')
    expect(t('help.metaDetails')).toBe('Detalle de fuentes y pasos')
    expect(t('help.stop')).toBe('Detener')
    expect(t('help.sourceManual')).toBe('Del manual')
    expect(t('help.sourceScreenMap')).toBe('Del mapa de pantallas')
    expect(t('help.approvalOutcomeApproved')).toBe('Aprobado')
    expect(t('help.approvalOutcomeRejected')).toBe('Rechazado')
    expect(t('help.approvalOutcomeFailed')).toBe('No se pudo hacer')
    expect(t('help.approvalOutcomeExpired')).toBe('Venció')
    expect(t('help.approvalApproved', { summary: 'Crear la colección «SIMAPE»' })).toBe(
      'Aprobaste: Crear la colección «SIMAPE»'
    )
    expect(t('help.approvalRejected', { summary: 'Crear la colección «SIMAPE»' })).toBe(
      'Rechazaste: Crear la colección «SIMAPE»'
    )
    expect(t('help.diagnosticsInfo')).toBe('Más información sobre Diagnóstico')
    expect(t('help.documentsInfo')).toBe('Más información sobre Mis documentos')

    locale.set('en')

    expect(t('settings.prompts.validate')).toBe('Validate changes')
    expect(t('settings.promptValidation.valid')).toBe('Prompt is valid.')
    expect(t('settings.promptValidation.missingText')).toBe(
      'It must include the {text} placeholder.'
    )
    expect(t('settings.getApiKeyLink', { provider: 'OpenRouter' })).toBe(
      'Get an API key at OpenRouter'
    )
    expect(t('settings.modelParams.invalidParam', { flow: 'Summary', param: 'topP' })).toBe(
      'Invalid parameter in Summary: topP'
    )
    expect(t('settings.modelParams.hint.temperature')).toBe(
      'Temperature: controls creativity in the generated response (0-2)'
    )
    expect(t('settings.modelParams.hint.model')).toBe(
      'Model for this process, from the provider chosen in the catalog'
    )
    expect(t('settings.modelParams.hint.stopSequences')).toBe(
      'Stop sequences: up to 4 exact matches, one per line'
    )
    expect(t('settings.ragParamsTab')).toBe('RAG Params')
    expect(t('settings.ragParams.title')).toBe('RAG Params')
    expect(t('settings.ragParams.description')).toBe(
      'These parameters tune retrieval for the research chat. The values shown are the ones currently in effect.'
    )
    expect(t('settings.ragParams.hint.temperature')).toBe(
      "Temperature: controls the model's creativity level (0-2)"
    )
    expect(t('settings.ragParams.hint.maxTokens')).toBe(
      'Response: limits tokens generated by the model (64-16000)'
    )
    expect(t('settings.ragParams.invalidParam', { param: 'topK' })).toBe(
      'Invalid RAG parameter: topK'
    )
    expect(t('settings.ragParams.snippetVsContext')).toBe(
      'snippetMaxChars cannot exceed contextMaxChars.'
    )
    expect(t('settings.ragParams.restoreDefaults')).toBe('Restore defaults')
    expect(t('settings.helpTab')).toBe('Help')
    expect(t('settings.help.title')).toBe('Help')
    expect(t('settings.help.description')).toBe(
      'Model, context and limits for in-app help. The values shown are the ones in effect.'
    )
    expect(t('settings.help.hint.model')).toBe('Help model: empty uses the general Settings model')
    expect(t('settings.help.hint.contextChars')).toBe(
      'Context: manual and screen-map characters sent to the model (4000-60000)'
    )
    expect(t('settings.help.localAnswers')).toBe('Local answers')
    expect(t('settings.help.label.maxRounds')).toBe('Maximum agent rounds')
    expect(t('settings.help.hint.maxRounds')).toBe('Each round is a paid OpenRouter call (1-20)')
    expect(t('settings.help.invalidParam', { param: 'contextChars' })).toBe(
      'Invalid help parameter: contextChars'
    )
    expect(t('settings.help.restoreDefaults')).toBe('Restore defaults')
    expect(t('help.includeDocuments')).toBe('My documents')
    expect(t('help.useRemote')).toBe('OpenRouter')
    expect(t('help.includeDiagnostics')).toBe('Diagnostics')
    expect(t('help.previewToggle')).toBe('View input')
    expect(t('help.documentsHint')).toBe(
      'Excerpts from your documents go to OpenRouter for this question only.'
    )
    expect(t('help.documentsLabel')).toBe('From your documents')
    expect(t('help.metaToggle', { count: 5 })).toBe('Sources and steps (5)')
    expect(t('help.metaDetails')).toBe('Source and step details')
    expect(t('help.stop')).toBe('Stop')
    expect(t('help.sourceManual')).toBe('From the manual')
    expect(t('help.sourceScreenMap')).toBe('From the screen map')
    expect(t('help.approvalOutcomeApproved')).toBe('Approved')
    expect(t('help.approvalOutcomeRejected')).toBe('Rejected')
    expect(t('help.approvalOutcomeFailed')).toBe('Failed')
    expect(t('help.approvalOutcomeExpired')).toBe('Expired')
    expect(t('help.approvalApproved', { summary: 'Create the "SIMAPE" collection' })).toBe(
      'You approved: Create the "SIMAPE" collection'
    )
    expect(t('help.approvalRejected', { summary: 'Create the "SIMAPE" collection' })).toBe(
      'You rejected: Create the "SIMAPE" collection'
    )
    expect(t('help.diagnosticsInfo')).toBe('More about Diagnostics')
    expect(t('help.documentsInfo')).toBe('More about My documents')
  })

  it('exposes the API key clearing copy in both locales', async () => {
    const { locale, t } = await import('./i18n')

    expect(t('settings.clearKey', { service: 'OpenRouter' })).toBe('Quitar clave de OpenRouter')
    expect(t('settings.clearKeyTitle', { service: 'OpenRouter' })).toBe(
      '¿Quitar la clave de OpenRouter?'
    )
    expect(t('settings.clearKeyMessage', { service: 'OpenRouter' })).toContain('OpenRouter')
    expect(t('settings.clearKeyConfirm')).toBe('Quitar clave')
    expect(t('settings.keyNotConfigured')).toBe('Sin clave guardada')

    locale.set('en')

    expect(t('settings.clearKey', { service: 'OpenRouter' })).toBe('Clear OpenRouter key')
    expect(t('settings.clearKeyTitle', { service: 'OpenRouter' })).toBe(
      'Remove the OpenRouter key?'
    )
    expect(t('settings.clearKeyMessage', { service: 'OpenRouter' })).toContain('OpenRouter')
    expect(t('settings.clearKeyConfirm')).toBe('Remove key')
    expect(t('settings.keyNotConfigured')).toBe('No key stored')
  })

  it('preserves local model wiring copy in both locales', async () => {
    const { locale, t } = await import('./i18n')

    // LLM mode
    expect(t('settings.llmModeTitle')).toBe('Modo LLM')
    expect(t('settings.llmMode.local.label')).toBe('Local')
    expect(t('settings.llmMode.local.description')).toBe(
      'Motor LLM local vía llama.cpp. Sin conexión a internet.'
    )
    expect(t('settings.llmMode.auto.label')).toBe('Automático')
    // Embeddings local provider
    expect(t('settings.embeddingProvider.local.label')).toBe('Local ONNX')
    expect(t('settings.embeddingProvider.localPath')).toBe('Carpeta del modelo local BGE-M3')
    expect(t('settings.embeddingProvider.installLocal')).toBe('Instalar BGE-M3 local')
    // STT / OCRH local modes
    expect(t('settings.sttMode.local.label')).toBe('Local')
    expect(t('settings.ocrhMode.local.label')).toBe('Local')
    // Badges + local model download UI
    expect(t('settings.badge.available')).toBe('Disponible')
    expect(t('settings.badge.downloadable')).toBe('Descargable')
    expect(t('settings.localModel.title', { model: 'otro-modelo.gguf' })).toBe(
      'Modelo local (otro-modelo.gguf)'
    )
    expect(t('settings.localModel.download')).toBe('Descargar modelo')
    expect(t('settings.localModel.downloadError')).toBe('Error en la descarga')

    locale.set('en')

    expect(t('settings.llmModeTitle')).toBe('LLM mode')
    expect(t('settings.llmMode.local.label')).toBe('Local')
    expect(t('settings.llmMode.local.description')).toBe(
      'Local LLM engine via llama.cpp. No internet required.'
    )
    expect(t('settings.llmMode.auto.label')).toBe('Automatic')
    expect(t('settings.embeddingProvider.local.label')).toBe('Local ONNX')
    expect(t('settings.embeddingProvider.localPath')).toBe('Local BGE-M3 model folder')
    expect(t('settings.embeddingProvider.installLocal')).toBe('Install local BGE-M3')
    expect(t('settings.sttMode.local.label')).toBe('Local')
    expect(t('settings.ocrhMode.local.label')).toBe('Local')
    expect(t('settings.badge.available')).toBe('Available')
    expect(t('settings.badge.downloadable')).toBe('Downloadable')
    expect(t('settings.localModel.title', { model: 'otro-modelo.gguf' })).toBe(
      'Local model (otro-modelo.gguf)'
    )
    expect(t('settings.localModel.download')).toBe('Download model')
    expect(t('settings.localModel.downloadError')).toBe('Download failed')
  })
  it('names the configured local model in the help and settings copy, never a fixed one', async () => {
    const { locale, t } = await import('./i18n')
    const model = 'otro-modelo.gguf'

    locale.set('es')
    expect(t('settings.localModel.title', { model })).toBe(`Modelo local (${model})`)
    expect(t('help.engineLocal', { model })).toBe(
      `Responde ${model} en local, en este equipo y solo con el manual: no hace acciones ni lee tus documentos.`
    )
    expect(t('help.engineLocalMissing', { model })).toBe(
      `Falta el modelo de texto local (${model}): descargalo en Configuración › Modelos locales.`
    )
    expect(t('help.localModelAnswer', { model })).toBe(
      `Respuesta de ${model} local, solo con el manual`
    )
    expect(t('help.diagnosticsHintLocal', { model })).toBe(
      `Lo lee ${model} local en este equipo: no viaja a ningún servicio. No incluye claves.`
    )
    expect(t('help.documentsNeedRemote', { model, service: 'OpenRouter' })).toBe(
      `${model} local no puede leer tus documentos. Marcá «OpenRouter» para esta pregunta.`
    )

    locale.set('en')
    expect(t('settings.localModel.title', { model })).toBe(`Local model (${model})`)
    expect(t('help.engineLocal', { model })).toBe(
      `Local ${model} answers, on this computer and from the manual only: it takes no actions and does not read your documents.`
    )
    expect(t('help.engineLocalMissing', { model })).toBe(
      `The local text model (${model}) is missing: download it in Settings › Local models.`
    )
    expect(t('help.localModelAnswer', { model })).toBe(
      `Answer from local ${model}, from the manual only`
    )
    expect(t('help.diagnosticsHintLocal', { model })).toBe(
      `Local ${model} reads it on this computer: it goes to no service. It includes no keys.`
    )
    expect(t('help.documentsNeedRemote', { model, service: 'OpenRouter' })).toBe(
      `Local ${model} cannot read your documents. Tick «OpenRouter» for this question.`
    )
  })
  it('translates extracted-text actions, states, and export formats in Spanish and English', async () => {
    const { locale, t } = await import('./i18n')

    locale.set('es')
    expect(t('item.extractedTextTab')).toBe('Texto extraído')
    expect(t('item.copyExtractedText')).toBe('Copiar')
    expect(t('item.copyExtractedTextAria')).toBe('Copiar texto extraído')
    expect(t('item.copyExtractedTextSuccess')).toBe('Texto extraído copiado')
    expect(t('item.copyExtractedTextError')).toBe('No se pudo copiar el texto extraído')
    expect(t('item.downloadExtractedText')).toBe('Descargar')
    expect(t('item.downloadExtractedTextAria')).toBe('Descargar texto extraído')
    expect(t('item.downloadExtractedTextMenu')).toBe('Formatos de descarga del texto extraído')
    expect(t('item.exportExtractedTextMarkdown')).toBe('Markdown (.md)')
    expect(t('item.exportExtractedTextPdf')).toBe('PDF (.pdf)')
    expect(t('item.exportExtractedTextDocx')).toBe('Word (.docx)')
    expect(t('item.exportExtractedTextWorking')).toBe('Generando exportación…')
    expect(t('item.exportExtractedTextError')).toBe('No se pudo generar la exportación')
    expect(t('item.ocrImageUnavailable')).toBe('Imagen OCR no disponible')
    expect(t('item.extractedText')).toBe('Texto extraído')
    expect(t('item.audioTranscription')).toBe('Transcripción de audio')
    expect(t('item.noExtractedText')).toBe('Todavía no hay texto extraído para este documento.')
    expect(t('item.extractionFailed', { error: 'boom' })).toBe('Falló la extracción: boom')
    expect(t('item.transcriptionFailed', { error: 'boom' })).toBe('Falló la transcripción: boom')
    expect(t('item.ocrMethodUnknown')).toBe('desconocido')
    expect(t('item.characters', { count: 12 })).toBe('12 caracteres')
    expect(t('item.audioDurationSeconds', { count: 9 })).toBe('9s')
    expect(t('item.transcription')).toBe('Transcripción')

    locale.set('en')
    expect(t('item.extractedTextTab')).toBe('Extracted text')
    expect(t('item.copyExtractedText')).toBe('Copy')
    expect(t('item.copyExtractedTextAria')).toBe('Copy extracted text')
    expect(t('item.copyExtractedTextSuccess')).toBe('Extracted text copied')
    expect(t('item.copyExtractedTextError')).toBe('Could not copy extracted text')
    expect(t('item.downloadExtractedText')).toBe('Download')
    expect(t('item.downloadExtractedTextAria')).toBe('Download extracted text')
    expect(t('item.downloadExtractedTextMenu')).toBe('Extracted text download formats')
    expect(t('item.exportExtractedTextMarkdown')).toBe('Markdown (.md)')
    expect(t('item.exportExtractedTextPdf')).toBe('PDF (.pdf)')
    expect(t('item.exportExtractedTextDocx')).toBe('Word (.docx)')
    expect(t('item.exportExtractedTextWorking')).toBe('Generating export…')
    expect(t('item.exportExtractedTextError')).toBe('Could not generate export')
    expect(t('item.ocrImageUnavailable')).toBe('OCR image unavailable')
    expect(t('item.extractedText')).toBe('Extracted text')
    expect(t('item.audioTranscription')).toBe('Audio transcription')
    expect(t('item.noExtractedText')).toBe('There is no extracted text for this document yet.')
    expect(t('item.extractionFailed', { error: 'boom' })).toBe('Extraction failed: boom')
    expect(t('item.transcriptionFailed', { error: 'boom' })).toBe('Transcription failed: boom')
    expect(t('item.ocrMethodUnknown')).toBe('unknown')
    expect(t('item.characters', { count: 12 })).toBe('12 chars')
    expect(t('item.audioDurationSeconds', { count: 9 })).toBe('9s')
    expect(t('item.transcription')).toBe('Transcription')
  })
})

describe('i18n — biblioteca copy', () => {
  beforeEach(async () => {
    settingsGetMock.mockReset().mockResolvedValue(null)
    settingsSetMock.mockReset().mockResolvedValue(undefined)

    const { locale } = await import('./i18n')
    locale.set('es')
  })

  it('exposes the Biblioteca and work-view copy in both locales', async () => {
    const { locale, t } = await import('./i18n')

    expect(t('nav.biblioteca')).toBe('Biblioteca')
    expect(t('topbar.bibliotecaTitle')).toBe('Biblioteca')
    expect(t('topbar.bibliotecaAria')).toBe('Abrir Biblioteca')
    expect(t('biblioteca.libraryAll')).toBe('Todas las bibliotecas')
    expect(t('biblioteca.emptySearch', { query: 'bloch' })).toBe('Sin resultados para "bloch"')
    expect(t('bibliographyWork.tabOriginal')).toBe('Original')
    expect(t('bibliographyWork.tabText')).toBe('Texto')
    expect(t('bibliographyWork.tabMetadata')).toBe('Metadatos')

    locale.set('en')

    expect(t('nav.biblioteca')).toBe('Library')
    expect(t('topbar.bibliotecaTitle')).toBe('Library')
    expect(t('topbar.bibliotecaAria')).toBe('Open Library')
    expect(t('biblioteca.libraryAll')).toBe('All libraries')
    expect(t('biblioteca.emptySearch', { query: 'bloch' })).toBe('No results for "bloch"')
    expect(t('bibliographyWork.tabOriginal')).toBe('Original')
    expect(t('bibliographyWork.tabText')).toBe('Text')
    expect(t('bibliographyWork.tabMetadata')).toBe('Metadata')
    expect(t('bibliographyWork.textPage', { page: 3 })).toBe('Page 3')
  })
})

describe('i18n — help history copy (S19)', () => {
  it('exposes the history copy in both locales', async () => {
    const { locale, t } = await import('./i18n')

    locale.set('es')

    expect(t('help.history')).toBe('Historial')
    expect(t('help.historyCount', { count: 2 })).toBe('Historial (2)')
    expect(t('help.historyEmpty')).toBe('Todavía no hay conversaciones guardadas.')
    expect(t('help.historyLoading')).toBe('Cargando el historial…')
    expect(t('help.historyError')).toBe('No se pudo cargar el historial.')
    expect(t('help.historyNow')).toBe('ahora mismo')
    expect(t('help.newConversation')).toBe('Nueva conversación')
    expect(t('help.deleteConversation')).toBe('Eliminar conversación')
    expect(t('help.clearHistory')).toBe('Borrar historial')
    expect(t('help.clearHistoryTitle')).toBe('¿Borrar el historial?')
    expect(t('help.clearHistoryMessage')).toBe(
      'Se eliminan todas las conversaciones guardadas en este equipo. No se puede deshacer.'
    )
    expect(t('help.confirmDelete')).toBe('Borrar')
    expect(t('help.cancel')).toBe('Cancelar')

    locale.set('en')

    expect(t('help.history')).toBe('History')
    expect(t('help.historyCount', { count: 2 })).toBe('History (2)')
    expect(t('help.historyEmpty')).toBe('No saved conversations yet.')
    expect(t('help.historyLoading')).toBe('Loading history…')
    expect(t('help.historyError')).toBe('Could not load the history.')
    expect(t('help.historyNow')).toBe('just now')
    expect(t('help.newConversation')).toBe('New conversation')
    expect(t('help.deleteConversation')).toBe('Delete conversation')
    expect(t('help.clearHistory')).toBe('Clear history')
    expect(t('help.clearHistoryTitle')).toBe('Clear the history?')
    expect(t('help.clearHistoryMessage')).toBe(
      'All conversations saved on this device will be deleted. This cannot be undone.'
    )
    expect(t('help.confirmDelete')).toBe('Delete')
    expect(t('help.cancel')).toBe('Cancel')
  })
})

describe('i18n — laboratory copy', () => {
  it.each([
    ['es', 'Laboratorio', 'Secciones de Laboratorio', 'Lotes', 'Alias'],
    ['en', 'Laboratory', 'Laboratory sections', 'Batches', 'Aliases'],
    ['pt', 'Laboratório', 'Seções do Laboratório', 'Lotes', 'Aliases'],
    ['fr', 'Laboratoire', 'Sections du Laboratoire', 'Lots', 'Alias'],
  ] as const)(
    'names the section, its tabs and where batches live in %s',
    async (language, name, tabs, batches, aliases) => {
      const { locale, t } = await import('./i18n')
      locale.set(language)

      expect(t('nav.laboratory')).toBe(name)
      expect(t('laboratory.title')).toBe(name)
      expect(t('laboratory.tabsAria')).toBe(tabs)
      expect(t('settings.batchTab')).toBe(batches)
      expect(t('settings.aliasesTab')).toBe(aliases)

      // Batches left Settings: both hints must send people to the new section.
      const settings = t('settings.title')
      const doneBatch = t('bibliography.reprocess.doneBatch', { tab: batches })
      expect(doneBatch).toContain(batches)
      expect(doneBatch).toContain(name)
      expect(doneBatch).not.toContain(settings)
      expect(t('collectionAnalysis.graphEmpty')).toContain(`${name} → ${batches}`)
      expect(t('collectionAnalysis.graphEmpty')).not.toContain(settings)
    }
  )

  it('describes the section in every language, without falling back to English', async () => {
    const { locale, t } = await import('./i18n')
    const subtitles = (['es', 'en', 'pt', 'fr'] as const).map((language) => {
      locale.set(language)
      return t('laboratory.subtitle')
    })

    expect(subtitles).toEqual([
      'Procesá documentos por lotes y unificá los nombres de una misma entidad.',
      'Process documents in batches and unify the names of the same entity.',
      'Processe documentos em lotes e unifique os nomes de uma mesma entidade.',
      'Traitez des documents par lots et unifiez les noms d’une même entité.',
    ])
  })
})
