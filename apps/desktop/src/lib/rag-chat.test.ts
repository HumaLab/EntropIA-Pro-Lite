import { beforeEach, describe, expect, it, vi } from 'vitest'
import { invoke } from '@tauri-apps/api/core'
import { locale } from './i18n'
import type { RagAnswer, RagConversation, RagConversationSummary } from './rag'
import { RagChatStore, type RagChatSnapshot } from './rag-chat'

const mockInvoke = vi.mocked(invoke)

function deferred<T>() {
  let resolve!: (value: T) => void
  let reject!: (reason?: unknown) => void
  const promise = new Promise<T>((res, rej) => {
    resolve = res
    reject = rej
  })

  return { promise, resolve, reject }
}

interface BackendState {
  route?: RagChatSnapshot['composer']
  storedActiveId: string | null
  summaries: RagConversationSummary[]
  conversations: Record<string, RagConversation>
  ask: (args: { question: string; conversationId?: string }) => Promise<RagAnswer> | RagAnswer
  cancel?: () => Promise<boolean>
  /** Holds the composer route back, to act before a question is sent. */
  routeGate?: () => Promise<void>
  rename?: (args: { conversationId: string; title: string }) => Promise<void> | void
  deleteConversation?: (args: { conversationId: string }) => Promise<void> | void
  /** Auto-title backend. Undefined behaves like "nothing was written". */
  autoTitle?: (args: { conversationId: string }) => Promise<string | null> | string | null
  /** Override opcional del listado (para diferir o fallar la carga). */
  list?: () => Promise<RagConversationSummary[]> | RagConversationSummary[]
}

function summary(id: string, title: string, updatedAt: number): RagConversationSummary {
  return { id, title, createdAt: updatedAt - 1000, updatedAt, messageCount: 2 }
}

function conversation(id: string, title: string): RagConversation {
  return {
    id,
    title,
    messages: [
      { id: `${id}-m1`, role: 'user', content: `pregunta de ${id}`, sources: [], createdAt: 1 },
      {
        id: `${id}-m2`,
        role: 'assistant',
        content: `respuesta de ${id}`,
        sources: [],
        createdAt: 2,
      },
    ],
  }
}

function answer(conversationId: string | null, text = 'La huelga comenzó en 1966 [1].'): RagAnswer {
  return { answer: text, sources: [], model: 'test-model', conversationId }
}

function setupBackend(overrides: Partial<BackendState> = {}): BackendState {
  const state: BackendState = {
    storedActiveId: null,
    summaries: [],
    conversations: {},
    ask: () => {
      throw new Error('unexpected rag_ask')
    },
    ...overrides,
  }

  mockInvoke.mockImplementation((async (command: string, args?: Record<string, unknown>) => {
    switch (command) {
      case 'rag_cancel':
        return state.cancel?.() ?? false
      case 'rag_composer_route':
        await state.routeGate?.()
        if (!state.route) throw new Error('provider_unavailable')
        return state.route
      case 'settings_get':
        return args?.key === 'rag_active_conversation' ? state.storedActiveId : null
      case 'settings_set':
      case 'settings_delete':
        return undefined
      case 'rag_list_conversations':
        return state.list ? state.list() : state.summaries
      case 'rag_get_conversation': {
        const found = state.conversations[args?.conversationId as string]
        if (!found) throw 'No se encontró la conversación.'
        return found
      }
      case 'rag_ask':
        return state.ask(args as { question: string; conversationId?: string })
      case 'rag_delete_conversation':
        await state.deleteConversation?.(args as { conversationId: string })
        return undefined
      case 'rag_update_conversation_title':
        await state.rename?.(args as { conversationId: string; title: string })
        return undefined
      case 'rag_generate_conversation_title':
        return (await state.autoTitle?.(args as { conversationId: string })) ?? null
      default:
        throw new Error(`unexpected command: ${command}`)
    }
  }) as typeof invoke)

  return state
}

function callsFor(command: string): unknown[][] {
  return mockInvoke.mock.calls.filter(([cmd]) => cmd === command)
}

function lastAskPayload(expectedCount: number): unknown {
  const calls = callsFor('rag_ask')
  expect(calls).toHaveLength(expectedCount)
  const last = calls.at(-1)
  if (!last) throw new Error('Expected a rag_ask call')
  return last[1]
}

function snapshotOf(store: RagChatStore): RagChatSnapshot {
  let snapshot!: RagChatSnapshot
  const unsubscribe = store.subscribe((value) => {
    snapshot = value
  })
  unsubscribe()
  return snapshot
}

beforeEach(() => {
  locale.set('es')
  mockInvoke.mockReset()
})

describe('RagChatStore composer', () => {
  it('uses only the pinned slot and sends explicit choices until changing chats', async () => {
    const usage = { modelId: 'chosen', inputTokens: 64000, contextLimit: 200000 }
    const state = setupBackend({
      route: { provider: 'custom', modelId: 'inherited', reasoning: 'low' },
      conversations: { other: conversation('other', 'Other') },
      ask: () => ({ ...answer(null), contextUsage: usage }),
    })
    const store = new RagChatStore()
    await store.refreshComposer()
    expect(snapshotOf(store).composer).toEqual({
      provider: 'custom',
      modelId: 'inherited',
      reasoning: 'low',
    })
    store.setModel('chosen')
    store.setReasoning('model')
    await store.send('one')
    expect(lastAskPayload(1)).toMatchObject({
      expectedProvider: 'custom',
      modelOverride: 'chosen',
      reasoning: 'model',
    })
    expect(callsFor('settings_set')).toEqual([])
    expect(snapshotOf(store).contextUsage).toEqual(usage)
    state.ask = () => answer(null)
    await store.send('two')
    expect(snapshotOf(store).contextUsage).toBeNull()
    await store.select('other')
    expect(snapshotOf(store).composer).toMatchObject({ modelId: 'inherited', reasoning: 'low' })
    store.setModel('another')
    store.startNew()
    await store.send('three')
    const payload = lastAskPayload(3)
    expect(payload).not.toHaveProperty('modelOverride')
    expect(payload).not.toHaveProperty('reasoning')
  })

  it('does not invent a route when the backend cannot resolve one', async () => {
    setupBackend()
    const store = new RagChatStore()
    await store.refreshComposer()
    expect(callsFor('rag_composer_route')).toHaveLength(1)
    expect(snapshotOf(store).composer).toBeNull()
  })

  it('guards the displayed custom server even without overrides', async () => {
    const route = { provider: 'custom', modelId: 'one', reasoning: 'low', endpointId: 'a' } as const
    const state = setupBackend({ route, ask: () => answer(null) })
    const store = new RagChatStore()
    await store.refreshComposer()
    state.route = { ...route, endpointId: 'b', modelId: 'two' }
    await store.send('question')
    expect(callsFor('rag_ask')).toHaveLength(0)
    expect(snapshotOf(store).errorSource).toBe('send')
    await store.send('question')
    expect(lastAskPayload(1)).toMatchObject({ expectedProvider: 'custom', expectedEndpointId: 'b' })
  })

  it('stops on a provider change and keeps the draft for a deliberate resend', async () => {
    const state = setupBackend({
      route: { provider: 'openrouter', modelId: 'remote', reasoning: 'medium' },
      ask: () => ({ ...answer(null), contextUsage: { modelId: 'remote', inputTokens: 10 } }),
    })
    const store = new RagChatStore()
    await store.refreshComposer()
    await store.send('one')
    expect(snapshotOf(store).contextUsage?.inputTokens).toBe(10)
    store.setModel('different')
    expect(snapshotOf(store).contextUsage).toBeNull()
    store.setReasoning('high')
    state.route = { provider: 'local', modelId: 'local-model', reasoning: 'medium' }
    state.ask = () => answer(null)
    store.setDraft(' two ')
    const messages = snapshotOf(store).messages
    await store.send(snapshotOf(store).draft)
    expect(callsFor('rag_ask')).toHaveLength(1)
    expect(snapshotOf(store)).toMatchObject({
      composer: { provider: 'local', modelId: 'local-model' },
      contextUsage: null,
      draft: ' two ',
      messages,
      loading: false,
      errorSource: 'send',
      error: 'Cambió el proveedor. Revisá el modelo y volvé a enviar la pregunta.',
    })
    await store.send(snapshotOf(store).draft)
    expect(snapshotOf(store).error).toBeNull()
    expect(snapshotOf(store).draft).toBe('')
    const payload = lastAskPayload(2)
    expect(payload).not.toHaveProperty('modelOverride')
    expect(payload).not.toHaveProperty('reasoning')
  })

  it('keeps usage from the actual answering model only in the current chat', async () => {
    const usage = { modelId: 'resolved-model', inputTokens: 64000, contextLimit: 200000 }
    setupBackend({
      route: { provider: 'openrouter', modelId: 'alias', reasoning: 'medium' },
      conversations: { other: conversation('other', 'Other') },
      ask: () => ({ ...answer(null), model: usage.modelId, contextUsage: usage }),
    })
    const store = new RagChatStore()
    await store.refreshComposer()
    await store.send('one')
    expect(snapshotOf(store).contextUsage).toEqual(usage)
    expect(snapshotOf(store).composer?.modelId).toBe('alias')
    await store.select('other')
    expect(snapshotOf(store).contextUsage).toBeNull()
  })
})

describe('RagChatStore.initialize', () => {
  it('restores the active id from settings and rehydrates its messages', async () => {
    setupBackend({
      storedActiveId: 'conv-1',
      summaries: [summary('conv-2', 'Última', 2000), summary('conv-1', 'Primera', 1000)],
      conversations: { 'conv-1': conversation('conv-1', 'Primera') },
    })
    const store = new RagChatStore()

    await store.initialize()

    expect(callsFor('rag_get_conversation')).toEqual([
      ['rag_get_conversation', { conversationId: 'conv-1' }],
    ])
    const snapshot = snapshotOf(store)
    expect(snapshot.initialized).toBe(true)
    expect(snapshot.activeConversationId).toBe('conv-1')
    expect(snapshot.conversations.map((c) => c.id)).toEqual(['conv-2', 'conv-1'])
    expect(snapshot.messages).toEqual([
      { role: 'user', content: 'pregunta de conv-1', sources: [] },
      { role: 'assistant', content: 'respuesta de conv-1', sources: [] },
    ])
  })

  it('falls back to the most recent conversation when no setting is stored', async () => {
    setupBackend({
      summaries: [summary('conv-2', 'Última', 2000), summary('conv-1', 'Primera', 1000)],
      conversations: { 'conv-2': conversation('conv-2', 'Última') },
    })
    const store = new RagChatStore()

    await store.initialize()

    const snapshot = snapshotOf(store)
    expect(snapshot.activeConversationId).toBe('conv-2')
    expect(snapshot.messages[0]?.content).toBe('pregunta de conv-2')
    expect(callsFor('settings_set')).toEqual([
      ['settings_set', { key: 'rag_active_conversation', value: 'conv-2' }],
    ])
  })

  it('falls back to the most recent conversation when the stored id is stale', async () => {
    setupBackend({
      storedActiveId: 'conv-gone',
      summaries: [summary('conv-2', 'Última', 2000)],
      conversations: { 'conv-2': conversation('conv-2', 'Última') },
    })
    const store = new RagChatStore()

    await store.initialize()

    expect(snapshotOf(store).activeConversationId).toBe('conv-2')
    expect(callsFor('rag_get_conversation')).toEqual([
      ['rag_get_conversation', { conversationId: 'conv-2' }],
    ])
  })

  it('starts empty when there are no conversations', async () => {
    setupBackend()
    const store = new RagChatStore()

    await store.initialize()

    const snapshot = snapshotOf(store)
    expect(snapshot.initialized).toBe(true)
    expect(snapshot.activeConversationId).toBeNull()
    expect(snapshot.messages).toEqual([])
    expect(snapshot.conversations).toEqual([])
    expect(callsFor('rag_get_conversation')).toHaveLength(0)
  })

  it('is idempotent — a second call does not reload anything', async () => {
    setupBackend({ summaries: [] })
    const store = new RagChatStore()

    await store.initialize()
    await store.initialize()

    expect(callsFor('rag_list_conversations')).toHaveLength(1)
  })

  it('retries the bootstrap after a failed list load instead of memoizing the failure', async () => {
    const state = setupBackend({
      summaries: [summary('conv-1', 'Primera', 1000)],
      conversations: { 'conv-1': conversation('conv-1', 'Primera') },
    })
    let listCalls = 0
    state.list = () => {
      listCalls += 1
      if (listCalls === 1) throw 'No se pudo cargar el listado.'
      return state.summaries
    }
    const store = new RagChatStore()

    await store.initialize()
    let snapshot = snapshotOf(store)
    expect(snapshot.initialized).toBe(false)
    expect(snapshot.error).toBe('No se pudo cargar el listado.')
    expect(snapshot.conversations).toEqual([])

    await store.initialize()
    snapshot = snapshotOf(store)
    expect(snapshot.initialized).toBe(true)
    expect(snapshot.activeConversationId).toBe('conv-1')
    expect(snapshot.messages[0]?.content).toBe('pregunta de conv-1')
    expect(callsFor('rag_list_conversations')).toHaveLength(2)
  })

  it('cleans the stale stored id when the conversation list is empty', async () => {
    setupBackend({ storedActiveId: 'conv-fantasma', summaries: [] })
    const store = new RagChatStore()

    await store.initialize()

    const snapshot = snapshotOf(store)
    expect(snapshot.initialized).toBe(true)
    expect(snapshot.activeConversationId).toBeNull()
    expect(callsFor('settings_delete')).toEqual([
      ['settings_delete', { key: 'rag_active_conversation' }],
    ])
  })
})

describe('RagChatStore.send', () => {
  it('adopts the returned conversationId, persists it and refreshes the list', async () => {
    const state = setupBackend({
      ask: ({ conversationId }) => {
        expect(conversationId).toBeUndefined()
        state.summaries = [summary('conv-new', '¿Cuándo comenzó la huelga?', 3000)]
        return answer('conv-new')
      },
    })
    const store = new RagChatStore()
    await store.initialize()

    await store.send('¿Cuándo comenzó la huelga?')

    expect(callsFor('rag_ask')).toEqual([
      [
        'rag_ask',
        {
          question: '¿Cuándo comenzó la huelga?',
          conversationId: undefined,
          topK: undefined,
          requestId: expect.any(String),
        },
      ],
    ])
    expect(callsFor('settings_set')).toEqual([
      ['settings_set', { key: 'rag_active_conversation', value: 'conv-new' }],
    ])
    // Initialize + post-send refresh.
    expect(callsFor('rag_list_conversations')).toHaveLength(2)

    const snapshot = snapshotOf(store)
    expect(snapshot.activeConversationId).toBe('conv-new')
    expect(snapshot.conversations.map((c) => c.id)).toEqual(['conv-new'])
    expect(snapshot.messages).toEqual([
      { role: 'user', content: '¿Cuándo comenzó la huelga?' },
      { role: 'assistant', content: 'La huelga comenzó en 1966 [1].', sources: [] },
    ])
    expect(snapshot.loading).toBe(false)
    expect(snapshot.draft).toBe('')
  })

  it('sends within the active conversation', async () => {
    const state = setupBackend({
      storedActiveId: 'conv-1',
      summaries: [summary('conv-1', 'Primera', 1000)],
      conversations: { 'conv-1': conversation('conv-1', 'Primera') },
    })
    state.ask = () => answer('conv-1', 'Liderada por la comisión interna.')
    const store = new RagChatStore()
    await store.initialize()

    await store.send('¿Quién la lideró?')

    expect(callsFor('rag_ask')).toEqual([
      [
        'rag_ask',
        {
          question: '¿Quién la lideró?',
          conversationId: 'conv-1',
          topK: undefined,
          requestId: expect.any(String),
        },
      ],
    ])
    const snapshot = snapshotOf(store)
    expect(snapshot.messages).toHaveLength(4)
    expect(snapshot.messages.at(-1)).toEqual({
      role: 'assistant',
      content: 'Liderada por la comisión interna.',
      sources: [],
    })
  })

  it('carries the reported engine into the assistant message', async () => {
    const state = setupBackend()
    state.ask = () => ({ ...answer('conv-new'), engineUsed: 'custom' })
    const store = new RagChatStore()
    await store.initialize()

    await store.send('¿Cuándo comenzó la huelga?')

    const snapshot = snapshotOf(store)
    expect(snapshot.messages.at(-1)).toEqual({
      role: 'assistant',
      content: 'La huelga comenzó en 1966 [1].',
      sources: [],
      engine: 'custom',
    })
  })

  it('leaves answers without an engine untouched (older cached data)', async () => {
    const state = setupBackend()
    state.ask = () => answer('conv-new')
    const store = new RagChatStore()
    await store.initialize()

    await store.send('¿Cuándo comenzó la huelga?')

    const last = snapshotOf(store).messages.at(-1)
    expect(last).toEqual({
      role: 'assistant',
      content: 'La huelga comenzó en 1966 [1].',
      sources: [],
    })
    expect(last).not.toHaveProperty('engine')
  })

  it('keeps sequential answer sources isolated per assistant message', async () => {
    const citedSource: RagAnswer['sources'][number] = {
      index: 1,
      assetId: 'asset-1',
      itemId: 'item-1',
      itemTitle: 'Acta del SOIP',
      collectionId: 'collection-1',
      collectionName: 'Archivo sindical',
      snippet: 'El acta registra el conflicto de abril.',
      score: 0.93,
      startSeconds: null,
      endSeconds: null,
      provenance: null,
    }
    let answerIndex = 0
    const state = setupBackend()
    state.ask = ({ conversationId }) => {
      if (answerIndex++ === 0) {
        expect(conversationId).toBeUndefined()
        return {
          ...answer('conv-thread', 'El acta registra el conflicto [1].'),
          sources: [citedSource],
        }
      }

      expect(conversationId).toBe('conv-thread')
      return answer('conv-thread', '¡De nada!')
    }
    const store = new RagChatStore()
    await store.initialize()

    await store.send('¿Qué dicen las fuentes sobre el conflicto de abril?')
    await store.send('Gracias')

    const assistantMessages = snapshotOf(store).messages.filter(
      (message) => message.role === 'assistant'
    )
    expect(assistantMessages).toEqual([
      {
        role: 'assistant',
        content: 'El acta registra el conflicto [1].',
        sources: [citedSource],
      },
      { role: 'assistant', content: '¡De nada!', sources: [] },
    ])
  })

  it('waits for initialization: rehydration lands first and the optimistic message survives', async () => {
    const pendingList = deferred<RagConversationSummary[]>()
    const state = setupBackend({
      storedActiveId: 'conv-1',
      summaries: [summary('conv-1', 'Primera', 1000)],
      conversations: { 'conv-1': conversation('conv-1', 'Primera') },
    })
    let listCalls = 0
    state.list = () => {
      listCalls += 1
      return listCalls === 1 ? pendingList.promise : state.summaries
    }
    state.ask = ({ conversationId }) => {
      // El send capturó el id DESPUÉS de la rehidratación.
      expect(conversationId).toBe('conv-1')
      return answer('conv-1', 'respuesta nueva')
    }
    const store = new RagChatStore()

    // Mount + envío inmediato, antes de que el bootstrap resuelva.
    const initPromise = store.initialize()
    const sendPromise = store.send('pregunta optimista')

    pendingList.resolve(state.summaries)
    await initPromise
    await sendPromise

    const snapshot = snapshotOf(store)
    expect(snapshot.loading).toBe(false)
    expect(snapshot.activeConversationId).toBe('conv-1')
    expect(snapshot.messages).toEqual([
      { role: 'user', content: 'pregunta de conv-1', sources: [] },
      { role: 'assistant', content: 'respuesta de conv-1', sources: [] },
      { role: 'user', content: 'pregunta optimista' },
      { role: 'assistant', content: 'respuesta nueva', sources: [] },
    ])
  })

  it('keeps the answer and the active id when persistence failed (null conversationId)', async () => {
    const state = setupBackend({
      storedActiveId: 'conv-1',
      summaries: [summary('conv-1', 'Primera', 1000)],
      conversations: { 'conv-1': conversation('conv-1', 'Primera') },
    })
    state.ask = () => answer(null, 'respuesta sin persistir')
    const store = new RagChatStore()
    await store.initialize()

    await store.send('pregunta')

    const snapshot = snapshotOf(store)
    expect(snapshot.activeConversationId).toBe('conv-1')
    expect(snapshot.messages.at(-1)).toEqual({
      role: 'assistant',
      content: 'respuesta sin persistir',
      sources: [],
    })
    expect(snapshot.loading).toBe(false)
    expect(snapshot.error).toBeNull()
    // No se persiste un id que el backend no pudo crear...
    expect(callsFor('settings_set')).toHaveLength(0)
    // ...pero el listado igual se refresca (init + post-send).
    expect(callsFor('rag_list_conversations')).toHaveLength(2)
  })

  it('surfaces backend errors and stops loading', async () => {
    const state = setupBackend()
    state.ask = () => Promise.reject('Falta la API key de OpenRouter.')
    const store = new RagChatStore()
    await store.initialize()

    await store.send('pregunta')

    const snapshot = snapshotOf(store)
    expect(snapshot.error).toBe('Falta la API key de OpenRouter.')
    expect(snapshot.loading).toBe(false)
    expect(snapshot.messages).toEqual([{ role: 'user', content: 'pregunta' }])
  })

  it('discards a stale response when another conversation was selected meanwhile', async () => {
    const pendingAsk = deferred<RagAnswer>()
    const state = setupBackend({
      storedActiveId: 'conv-a',
      summaries: [summary('conv-a', 'A', 2000), summary('conv-b', 'B', 1000)],
      conversations: {
        'conv-a': conversation('conv-a', 'A'),
        'conv-b': conversation('conv-b', 'B'),
      },
    })
    state.ask = () => pendingAsk.promise
    const store = new RagChatStore()
    await store.initialize()
    state.route = { provider: 'openrouter', modelId: 'test-model', reasoning: 'medium' }
    await store.refreshComposer()

    const sendPromise = store.send('pregunta tardía')
    // El envío arranca de verdad (rag_ask en vuelo) antes de cambiar de
    // conversación; si no, el select se adelanta y el send se descarta solo.
    await vi.waitFor(() => expect(callsFor('rag_ask')).toHaveLength(1))
    await store.select('conv-b')

    pendingAsk.resolve({
      ...answer('conv-a', 'respuesta tardía'),
      contextUsage: { modelId: 'test-model', inputTokens: 10 },
    })
    await sendPromise

    const snapshot = snapshotOf(store)
    expect(snapshot.contextUsage).toBeNull()
    expect(snapshot.activeConversationId).toBe('conv-b')
    expect(snapshot.messages).toEqual([
      { role: 'user', content: 'pregunta de conv-b', sources: [] },
      { role: 'assistant', content: 'respuesta de conv-b', sources: [] },
    ])
    expect(snapshot.loading).toBe(false)
  })

  it('discards a stale brand-new conversation response after selecting another one', async () => {
    const pendingAsk = deferred<RagAnswer>()
    const state = setupBackend({
      conversations: { 'conv-b': conversation('conv-b', 'B') },
    })
    state.ask = () => pendingAsk.promise
    const store = new RagChatStore()
    await store.initialize()

    const sendPromise = store.send('pregunta nueva')
    // Igual que arriba: esperamos a que rag_ask esté en vuelo antes del select.
    await vi.waitFor(() => expect(callsFor('rag_ask')).toHaveLength(1))
    await store.select('conv-b')

    pendingAsk.resolve(answer('conv-new'))
    await sendPromise

    const snapshot = snapshotOf(store)
    expect(snapshot.activeConversationId).toBe('conv-b')
    expect(
      callsFor('settings_set').some(([, args]) => {
        return (args as { value: string }).value === 'conv-new'
      })
    ).toBe(false)
    // La base SÍ cambió aunque la respuesta se descartó: el listado se
    // refresca igual para no mostrar conversaciones fantasma (init + discard).
    expect(callsFor('rag_list_conversations')).toHaveLength(2)
  })
})

describe('RagChatStore cancel', () => {
  async function pendingStore(cancel: () => Promise<boolean>) {
    const pendingAsk = deferred<RagAnswer>()
    setupBackend({ ask: () => pendingAsk.promise, cancel })
    const store = new RagChatStore()
    await store.initialize()
    const sendPromise = store.send('  ¿Cuándo comenzó la huelga?')
    await vi.waitFor(() => expect(callsFor('rag_ask')).toHaveLength(1))
    return { store, pendingAsk, sendPromise }
  }

  it('gives the question back to the composer without an error', async () => {
    const { store, pendingAsk, sendPromise } = await pendingStore(async () => {
      pendingAsk.reject('rag_cancelled')
      return true
    })

    await store.cancel()
    await sendPromise

    const { requestId } = callsFor('rag_ask')[0]![1] as { requestId: string }
    expect(callsFor('rag_cancel')).toEqual([['rag_cancel', { requestId }]])
    const snapshot = snapshotOf(store)
    expect(snapshot.loading).toBe(false)
    expect(snapshot.cancelling).toBe(false)
    expect(snapshot.askedAt).toBeNull()
    expect(snapshot.error).toBeNull()
    expect(snapshot.messages).toEqual([])
    expect(snapshot.draft).toBe('  ¿Cuándo comenzó la huelga?')
  })

  it('keeps waiting when the answer was already stored', async () => {
    const { store, pendingAsk, sendPromise } = await pendingStore(async () => false)

    await store.cancel()
    expect(snapshotOf(store).loading).toBe(true)
    expect(snapshotOf(store).cancelling).toBe(false)

    pendingAsk.resolve(answer('conv-new'))
    await sendPromise
    expect(snapshotOf(store).messages).toHaveLength(2)
  })

  it('stops a question that has not reached the backend yet', async () => {
    const route = deferred<void>()
    const state = setupBackend()
    const store = new RagChatStore()
    await store.initialize()
    state.route = { provider: 'openrouter', modelId: 'test-model', reasoning: 'medium' }
    await store.refreshComposer()
    state.routeGate = () => route.promise

    const sendPromise = store.send('pregunta')
    await vi.waitFor(() => expect(snapshotOf(store).loading).toBe(true))
    await store.cancel()
    route.resolve()
    await sendPromise

    expect(callsFor('rag_ask')).toHaveLength(0)
    expect(callsFor('rag_cancel')).toHaveLength(0)
    expect(snapshotOf(store).loading).toBe(false)
    expect(snapshotOf(store).messages).toEqual([])
    expect(snapshotOf(store).draft).toBe('pregunta')
  })

  it('does nothing without a pending question', async () => {
    setupBackend()
    const store = new RagChatStore()
    await store.initialize()
    await store.cancel()
    expect(callsFor('rag_cancel')).toHaveLength(0)
  })
})

describe('RagChatStore auto-title', () => {
  it('applies the generated title to the conversation created by the first exchange', async () => {
    const state = setupBackend({
      ask: ({ conversationId }) => {
        expect(conversationId).toBeUndefined()
        state.summaries = [summary('conv-new', '¿Cuándo comenzó la huelga?', 3000)]
        return answer('conv-new')
      },
      autoTitle: () => 'Huelga portuaria de 1966',
    })
    const store = new RagChatStore()
    await store.initialize()

    await store.send('¿Cuándo comenzó la huelga?')
    // El titulado corre fuera del camino crítico: la respuesta ya está y el
    // composer ya está habilitado antes de que el título llegue.
    expect(snapshotOf(store).loading).toBe(false)
    expect(snapshotOf(store).conversations[0]?.title).toBe('¿Cuándo comenzó la huelga?')

    await store.autoTitleSettled()

    expect(callsFor('rag_generate_conversation_title')).toEqual([
      ['rag_generate_conversation_title', { conversationId: 'conv-new' }],
    ])
    expect(snapshotOf(store).conversations[0]?.title).toBe('Huelga portuaria de 1966')
  })

  it('keeps the default title when the backend writes nothing', async () => {
    const state = setupBackend({
      ask: () => {
        state.summaries = [summary('conv-new', '¿Cuándo comenzó la huelga?', 3000)]
        return answer('conv-new')
      },
      autoTitle: () => null,
    })
    const store = new RagChatStore()
    await store.initialize()

    await store.send('¿Cuándo comenzó la huelga?')
    await store.autoTitleSettled()

    expect(snapshotOf(store).conversations[0]?.title).toBe('¿Cuándo comenzó la huelga?')
  })

  it('keeps the default title when the backend call rejects', async () => {
    const warn = vi.spyOn(console, 'warn').mockImplementation(() => {})
    const state = setupBackend({
      ask: () => {
        state.summaries = [summary('conv-new', '¿Cuándo comenzó la huelga?', 3000)]
        return answer('conv-new')
      },
      autoTitle: () => Promise.reject(new Error('OpenRouter caído')),
    })
    const store = new RagChatStore()
    await store.initialize()

    await store.send('¿Cuándo comenzó la huelga?')
    await store.autoTitleSettled()

    expect(snapshotOf(store).conversations[0]?.title).toBe('¿Cuándo comenzó la huelga?')
    expect(snapshotOf(store).error).toBeNull()
    warn.mockRestore()
  })

  it('never overwrites a manual rename that landed while the title was generating', async () => {
    const pending = deferred<string | null>()
    const state = setupBackend({
      ask: () => {
        state.summaries = [summary('conv-new', '¿Cuándo comenzó la huelga?', 3000)]
        return answer('conv-new')
      },
      autoTitle: () => pending.promise,
    })
    const store = new RagChatStore()
    await store.initialize()

    await store.send('¿Cuándo comenzó la huelga?')
    await store.rename('conv-new', 'Mi nombre propio')
    pending.resolve('Huelga portuaria de 1966')
    await store.autoTitleSettled()

    expect(snapshotOf(store).conversations[0]?.title).toBe('Mi nombre propio')
  })

  it('does not ask for a title on follow-up turns of an existing conversation', async () => {
    setupBackend({
      storedActiveId: 'conv-1',
      summaries: [summary('conv-1', 'Primera', 1000)],
      conversations: { 'conv-1': conversation('conv-1', 'Primera') },
      ask: () => answer('conv-1', 'Liderada por la comisión interna.'),
    })
    const store = new RagChatStore()
    await store.initialize()

    await store.send('¿Quién la lideró?')
    await store.autoTitleSettled()

    expect(callsFor('rag_generate_conversation_title')).toEqual([])
  })
})

describe('RagChatStore.select', () => {
  it('clears the active conversation gracefully when it no longer exists', async () => {
    const state = setupBackend({
      storedActiveId: 'conv-1',
      summaries: [summary('conv-1', 'Primera', 1000), summary('conv-gone', 'Borrada', 500)],
      conversations: { 'conv-1': conversation('conv-1', 'Primera') },
    })
    const store = new RagChatStore()
    await store.initialize()

    state.summaries = [summary('conv-1', 'Primera', 1000)]
    await store.select('conv-gone')

    const snapshot = snapshotOf(store)
    expect(snapshot.activeConversationId).toBeNull()
    expect(snapshot.messages).toEqual([])
    expect(snapshot.loading).toBe(false)
    expect(snapshot.conversations.map((c) => c.id)).toEqual(['conv-1'])
    expect(callsFor('settings_delete')).toEqual([
      ['settings_delete', { key: 'rag_active_conversation' }],
    ])
  })
})

describe('RagChatStore.remove', () => {
  it('behaves like startNew when the active conversation is removed', async () => {
    const state = setupBackend({
      storedActiveId: 'conv-1',
      summaries: [summary('conv-1', 'Primera', 1000)],
      conversations: { 'conv-1': conversation('conv-1', 'Primera') },
    })
    const store = new RagChatStore()
    await store.initialize()
    store.setDraft('borrador pendiente')

    state.summaries = []
    await store.remove('conv-1')

    expect(callsFor('rag_delete_conversation')).toEqual([
      ['rag_delete_conversation', { conversationId: 'conv-1' }],
    ])
    const snapshot = snapshotOf(store)
    expect(snapshot.activeConversationId).toBeNull()
    expect(snapshot.messages).toEqual([])
    expect(snapshot.draft).toBe('')
    expect(snapshot.conversations).toEqual([])
    expect(callsFor('settings_delete')).toEqual([
      ['settings_delete', { key: 'rag_active_conversation' }],
    ])
  })

  it('keeps the active conversation when another one is removed', async () => {
    const state = setupBackend({
      storedActiveId: 'conv-1',
      summaries: [summary('conv-1', 'Primera', 2000), summary('conv-2', 'Otra', 1000)],
      conversations: { 'conv-1': conversation('conv-1', 'Primera') },
    })
    const store = new RagChatStore()
    await store.initialize()

    state.summaries = [summary('conv-1', 'Primera', 2000)]
    await store.remove('conv-2')

    const snapshot = snapshotOf(store)
    expect(snapshot.activeConversationId).toBe('conv-1')
    expect(snapshot.messages).toHaveLength(2)
    expect(snapshot.conversations.map((c) => c.id)).toEqual(['conv-1'])
  })
})

describe('RagChatStore.rename', () => {
  it('updates only the matching title after persistence succeeds', async () => {
    setupBackend({
      storedActiveId: 'conv-1',
      summaries: [summary('conv-1', 'Título original', 1_000)],
      conversations: { 'conv-1': conversation('conv-1', 'Título original') },
    })
    const store = new RagChatStore()
    await store.initialize()
    store.setDraft('borrador')

    await store.rename('conv-1', '  Título renovado  ')

    expect(callsFor('rag_update_conversation_title')).toEqual([
      ['rag_update_conversation_title', { conversationId: 'conv-1', title: 'Título renovado' }],
    ])
    const snapshot = snapshotOf(store)
    expect(snapshot.conversations).toEqual([
      expect.objectContaining({
        id: 'conv-1',
        title: 'Título renovado',
        createdAt: 0,
        updatedAt: 1_000,
        messageCount: 2,
      }),
    ])
    expect(snapshot.activeConversationId).toBe('conv-1')
    expect(snapshot.messages).toEqual([
      { role: 'user', content: 'pregunta de conv-1', sources: [] },
      { role: 'assistant', content: 'respuesta de conv-1', sources: [] },
    ])
    expect(snapshot.draft).toBe('borrador')
  })
  it('rejects blank titles before invoking Tauri and records the localized rename error', async () => {
    const original = summary('conv-1', 'Título original', 1_000)
    setupBackend({
      storedActiveId: 'conv-1',
      summaries: [original],
      conversations: { 'conv-1': conversation('conv-1', 'Título original') },
    })
    const store = new RagChatStore()
    await store.initialize()

    const emptyTitleError = 'El nombre de la conversación no puede estar vacío.'
    await expect(store.rename('conv-1', ' \t\n ')).rejects.toThrow(emptyTitleError)

    expect(callsFor('rag_update_conversation_title')).toEqual([])
    expect(snapshotOf(store).conversations).toEqual([original])
    expect(snapshotOf(store).error).toBe(emptyTitleError)
    expect(snapshotOf(store).errorSource).toBe('rename')
  })

  it('preserves a later send error when a pending rename fails', async () => {
    const renameFailure = deferred<void>()
    const renameError = 'No se pudo guardar el nombre.'
    const sendError = 'No se pudo responder la pregunta.'
    setupBackend({
      storedActiveId: 'conv-1',
      summaries: [summary('conv-1', 'Título original', 1_000)],
      conversations: { 'conv-1': conversation('conv-1', 'Título original') },
      ask: () => Promise.reject(sendError),
      rename: () => renameFailure.promise,
    })
    const store = new RagChatStore()
    await store.initialize()

    const renamePromise = store.rename('conv-1', 'Título renovado')
    await vi.waitFor(() => expect(callsFor('rag_update_conversation_title')).toHaveLength(1))

    await store.send('pregunta')
    expect(snapshotOf(store).error).toBe(sendError)
    expect(snapshotOf(store).errorSource).toBe('send')

    renameFailure.reject(renameError)
    await expect(renamePromise).rejects.toBe(renameError)
    expect(snapshotOf(store).error).toBe(sendError)
    expect(snapshotOf(store).errorSource).toBe('send')
  })

  it('preserves a later remove error when a pending rename fails', async () => {
    const renameFailure = deferred<void>()
    const renameError = 'No se pudo guardar el nombre.'
    const removeError = 'No se pudo eliminar la conversación.'
    setupBackend({
      storedActiveId: 'conv-1',
      summaries: [
        summary('conv-1', 'Título original', 1_000),
        summary('conv-2', 'Otra conversación', 900),
      ],
      conversations: { 'conv-1': conversation('conv-1', 'Título original') },
      deleteConversation: () => Promise.reject(removeError),
      rename: () => renameFailure.promise,
    })
    const store = new RagChatStore()
    await store.initialize()

    const renamePromise = store.rename('conv-1', 'Título renovado')
    await vi.waitFor(() => expect(callsFor('rag_update_conversation_title')).toHaveLength(1))

    await store.remove('conv-2')
    expect(snapshotOf(store).error).toBe(removeError)
    expect(snapshotOf(store).errorSource).toBe('remove')

    renameFailure.reject(renameError)
    await expect(renamePromise).rejects.toBe(renameError)
    expect(snapshotOf(store).error).toBe(removeError)
    expect(snapshotOf(store).errorSource).toBe('remove')
  })

  it('records and rethrows persistence failures without changing the title', async () => {
    setupBackend({
      summaries: [summary('conv-1', 'Título original', 1_000)],
      rename: () => Promise.reject('No se pudo guardar el nombre.'),
    })
    const store = new RagChatStore()
    await store.initialize()

    await expect(store.rename('conv-1', 'Nuevo')).rejects.toBe('No se pudo guardar el nombre.')

    const snapshot = snapshotOf(store)
    expect(snapshot.conversations[0]?.title).toBe('Título original')
    expect(snapshot.error).toBe('No se pudo guardar el nombre.')
    expect(snapshot.errorSource).toBe('rename')
  })
  it('clears a previous rename error after a later rename succeeds', async () => {
    let renameAttempts = 0
    setupBackend({
      summaries: [summary('conv-1', 'Título original', 1_000)],
      rename: () => {
        renameAttempts += 1
        return renameAttempts === 1 ? Promise.reject('No se pudo guardar el nombre.') : undefined
      },
    })
    const store = new RagChatStore()
    await store.initialize()

    await expect(store.rename('conv-1', 'Primer intento')).rejects.toBe(
      'No se pudo guardar el nombre.'
    )
    await store.rename('conv-1', 'Segundo intento')

    expect(snapshotOf(store).error).toBeNull()
  })

  it('preserves an unrelated error when a later rename succeeds', async () => {
    const sharedError = 'No se pudo guardar el nombre.'
    let renameAttempts = 0
    setupBackend({
      storedActiveId: 'conv-1',
      summaries: [summary('conv-1', 'Título original', 1_000)],
      conversations: { 'conv-1': conversation('conv-1', 'Título original') },
      ask: () => Promise.reject(sharedError),
      rename: () => {
        renameAttempts += 1
        return renameAttempts === 1 ? Promise.reject(sharedError) : undefined
      },
    })
    const store = new RagChatStore()
    await store.initialize()

    await expect(store.rename('conv-1', 'Primer intento')).rejects.toBe(sharedError)
    await store.send('pregunta')
    expect(snapshotOf(store).error).toBe(sharedError)

    await store.rename('conv-1', 'Título renovado')

    expect(snapshotOf(store).error).toBe(sharedError)
  })

  it('applies unrelated stale refresh changes while preserving successful rename', async () => {
    const staleRefresh = deferred<RagConversationSummary[]>()
    const state = setupBackend({
      summaries: [
        summary('conv-1', 'Título original', 1_000),
        summary('conv-2', 'Conversación eliminada', 1_500),
      ],
      conversations: { 'conv-1': conversation('conv-1', 'Título original') },
    })
    let listCalls = 0
    state.list = () => {
      listCalls += 1
      return listCalls === 1 ? state.summaries : staleRefresh.promise
    }
    const store = new RagChatStore()
    await store.initialize()

    const refreshPromise = store.remove('conv-2')
    await vi.waitFor(() => expect(callsFor('rag_list_conversations')).toHaveLength(2))

    await store.rename('conv-1', 'Título renovado')
    staleRefresh.resolve([
      { ...summary('conv-1', 'Título original', 4_000), createdAt: 3_000, messageCount: 9 },
      summary('conv-3', 'Conversación nueva', 5_000),
    ])
    await refreshPromise

    expect(snapshotOf(store).conversations).toEqual([
      {
        ...summary('conv-1', 'Título renovado', 4_000),
        createdAt: 3_000,
        messageCount: 9,
      },
      summary('conv-3', 'Conversación nueva', 5_000),
    ])
  })
  it('applies overlapping refreshes in request order while retaining the renamed title', async () => {
    const olderRefresh = deferred<RagConversationSummary[]>()
    const newerRefresh = deferred<RagConversationSummary[]>()
    const state = setupBackend({
      summaries: [
        summary('conv-1', 'Título original', 1_000),
        summary('conv-2', 'Conversación anterior', 1_500),
      ],
      conversations: { 'conv-1': conversation('conv-1', 'Título original') },
    })
    let listCalls = 0
    state.list = () => {
      listCalls += 1
      if (listCalls === 1) return state.summaries
      if (listCalls === 2) return olderRefresh.promise
      return newerRefresh.promise
    }
    const store = new RagChatStore()
    await store.initialize()

    const olderPromise = store.remove('conv-2')
    await vi.waitFor(() => expect(callsFor('rag_list_conversations')).toHaveLength(2))

    await store.rename('conv-1', 'Título renovado')

    const newerPromise = store.remove('conv-3')
    await vi.waitFor(() => expect(callsFor('rag_list_conversations')).toHaveLength(3))

    newerRefresh.resolve([
      { ...summary('conv-1', 'Título renovado', 4_000), createdAt: 3_500, messageCount: 9 },
      summary('conv-3', 'Conversación nueva', 5_000),
    ])
    await newerPromise

    olderRefresh.resolve([
      { ...summary('conv-1', 'Título original', 2_000), createdAt: 1_500, messageCount: 1 },
      summary('conv-2', 'Conversación anterior', 1_500),
    ])
    await olderPromise

    expect(snapshotOf(store).conversations).toEqual([
      {
        ...summary('conv-1', 'Título renovado', 4_000),
        createdAt: 3_500,
        messageCount: 9,
      },
      summary('conv-3', 'Conversación nueva', 5_000),
    ])
  })

  it('accepts a canonical title from a newer applied refresh and clears the local override', async () => {
    const olderRefresh = deferred<RagConversationSummary[]>()
    const newerRefresh = deferred<RagConversationSummary[]>()
    const state = setupBackend({
      summaries: [
        summary('conv-1', 'Título original', 1_000),
        summary('conv-2', 'Conversación anterior', 1_500),
      ],
      conversations: { 'conv-1': conversation('conv-1', 'Título original') },
    })
    let listCalls = 0
    state.list = () => {
      listCalls += 1
      if (listCalls === 1) return state.summaries
      if (listCalls === 2) return olderRefresh.promise
      return newerRefresh.promise
    }
    const store = new RagChatStore()
    await store.initialize()

    const olderPromise = store.remove('conv-2')
    await vi.waitFor(() => expect(callsFor('rag_list_conversations')).toHaveLength(2))

    await store.rename('conv-1', 'Título local')

    const newerPromise = store.remove('conv-3')
    await vi.waitFor(() => expect(callsFor('rag_list_conversations')).toHaveLength(3))

    newerRefresh.resolve([
      { ...summary('conv-1', 'Título canónico', 4_000), createdAt: 3_500, messageCount: 9 },
      summary('conv-3', 'Conversación nueva', 5_000),
    ])
    await newerPromise

    expect(snapshotOf(store).conversations).toEqual([
      {
        ...summary('conv-1', 'Título canónico', 4_000),
        createdAt: 3_500,
        messageCount: 9,
      },
      summary('conv-3', 'Conversación nueva', 5_000),
    ])

    olderRefresh.resolve([
      { ...summary('conv-1', 'Título original', 2_000), createdAt: 1_500, messageCount: 1 },
      summary('conv-2', 'Conversación anterior', 1_500),
    ])
    await olderPromise

    expect(snapshotOf(store).conversations).toEqual([
      {
        ...summary('conv-1', 'Título canónico', 4_000),
        createdAt: 3_500,
        messageCount: 9,
      },
      summary('conv-3', 'Conversación nueva', 5_000),
    ])
  })

  it('does not apply a refresh that was invalidated by reset', async () => {
    const staleRefresh = deferred<RagConversationSummary[]>()
    const state = setupBackend({
      summaries: [summary('conv-1', 'Título original', 1_000)],
      conversations: { 'conv-1': conversation('conv-1', 'Título original') },
    })
    let listCalls = 0
    state.list = () => {
      listCalls += 1
      return listCalls === 1 ? state.summaries : staleRefresh.promise
    }
    const store = new RagChatStore()
    await store.initialize()

    const refreshPromise = store.remove('conv-2')
    await vi.waitFor(() => expect(callsFor('rag_list_conversations')).toHaveLength(2))

    store.reset()
    staleRefresh.resolve([summary('conv-1', 'Título original', 1_000)])
    await refreshPromise

    expect(snapshotOf(store).conversations).toEqual([])
  })
})

describe('RagChatStore persistence across unmounts', () => {
  it('keeps the stage and the start of the question for a view that comes back', async () => {
    let settle: (value: ReturnType<typeof answer>) => void = () => {}
    setupBackend({ ask: () => new Promise((resolve) => (settle = resolve)) as never })
    const store = new RagChatStore()
    const sending = store.send('¿Quién convocó la huelga?')
    await vi.waitFor(() => expect(callsFor('rag_ask')).toHaveLength(1))

    const before = snapshotOf(store)
    expect(before.askedAt).toEqual(expect.any(Number))
    expect(before.stage).toBe('understanding')
    expect(before.messages).toEqual([{ role: 'user', content: '¿Quién convocó la huelga?' }])
    // A second subscriber is the view mounted again: same start, not zero.
    expect(snapshotOf(store).askedAt).toBe(before.askedAt)

    settle(answer(null))
    await sending
    expect(snapshotOf(store).askedAt).toBeNull()
  })

  it('gives back the question the app was closed on, once', async () => {
    setupBackend()
    localStorage.setItem('entropia.ragChat.pendingQuestion', '¿Qué pasó en 1921?')
    const store = new RagChatStore()
    await store.initialize()
    expect(snapshotOf(store).draft).toBe('¿Qué pasó en 1921?')

    const next = new RagChatStore()
    await next.initialize()
    expect(snapshotOf(next).draft).toBe('')
  })

  it('keeps messages and state across subscribe/unsubscribe cycles', async () => {
    const state = setupBackend()
    state.ask = () => answer('conv-new')
    const store = new RagChatStore()
    await store.initialize()
    await store.send('¿Cuándo comenzó la huelga?')

    const first = snapshotOf(store)
    const second = snapshotOf(store)

    expect(first.messages).toHaveLength(2)
    expect(second.messages).toEqual(first.messages)
    expect(second.activeConversationId).toBe('conv-new')
  })

  it('keeps the draft across subscribe/unsubscribe cycles', async () => {
    setupBackend()
    const store = new RagChatStore()
    await store.initialize()

    store.setDraft('texto a medio escribir')

    expect(snapshotOf(store).draft).toBe('texto a medio escribir')
    expect(snapshotOf(store).draft).toBe('texto a medio escribir')
  })
})

describe('RagChatStore scope', () => {
  const libraryA = { libraryType: 'user', libraryId: '0' }
  const libraryB = { libraryType: 'group', libraryId: '77' }

  it('starts on the corpus with every library, as the chat always did', () => {
    setupBackend()
    const snapshot = snapshotOf(new RagChatStore())

    expect(snapshot.scope).toBe('corpus')
    expect(snapshot.libraries).toBeNull()
  })

  it('sends the scope and the chosen libraries with the question', async () => {
    const state = setupBackend({ ask: vi.fn(() => answer('conv-new')) })
    const store = new RagChatStore()
    store.setScope('both')
    store.setLibraries([libraryB])

    await store.send('¿Qué dice Bloch?')

    expect(state.ask).toHaveBeenCalledWith(
      expect.objectContaining({ scope: 'both', libraries: [libraryB] })
    )
  })

  it('sends the old payload on the corpus, even if libraries were picked', async () => {
    const state = setupBackend({ ask: vi.fn(() => answer('conv-new')) })
    const store = new RagChatStore()
    store.setLibraries([libraryA])

    await store.send('pregunta')

    const payload = (state.ask as ReturnType<typeof vi.fn>).mock.calls[0]![0]
    expect(payload.scope).toBeUndefined()
    expect(payload.libraries).toBeUndefined()
  })

  it('starts on every collection', () => {
    setupBackend()
    expect(snapshotOf(new RagChatStore()).collections).toBeNull()
  })

  it('sends only the chosen collections on the corpus', async () => {
    const state = setupBackend({ ask: vi.fn(() => answer('conv-new')) })
    const store = new RagChatStore()
    store.setCollections(['col-2'])

    await store.send('pregunta')

    const payload = (state.ask as ReturnType<typeof vi.fn>).mock.calls[0]![0]
    expect(payload.collections).toEqual(['col-2'])
    expect(payload.scope).toBeUndefined()
    expect(payload.libraries).toBeUndefined()
  })

  it('sends the chosen collections with both scopes, and none on the Biblioteca', async () => {
    const state = setupBackend({ ask: vi.fn(() => answer('conv-new')) })
    const store = new RagChatStore()
    store.setCollections(['col-1'])
    store.setScope('both')

    await store.send('primera')
    store.setScope('biblioteca')
    await store.send('segunda')

    const calls = (state.ask as ReturnType<typeof vi.fn>).mock.calls
    expect(calls[0]![0]).toEqual(expect.objectContaining({ scope: 'both', collections: ['col-1'] }))
    expect(calls[1]![0].scope).toBe('biblioteca')
    expect(calls[1]![0].collections).toBeUndefined()
  })

  it('keeps an explicitly empty collection choice as none', () => {
    setupBackend()
    const store = new RagChatStore()
    store.setCollections([])
    expect(snapshotOf(store).collections).toEqual([])
  })

  it('refuses to ask with no collection chosen on the corpus, without asking the backend', async () => {
    const state = setupBackend({ ask: vi.fn(() => answer('conv-new')) })
    const store = new RagChatStore()
    store.setCollections([])

    await store.send('pregunta')

    expect(state.ask).not.toHaveBeenCalled()
    expect(snapshotOf(store).messages).toEqual([])
  })

  it('refuses to ask with no collection chosen on both scopes, without asking the backend', async () => {
    const state = setupBackend({ ask: vi.fn(() => answer('conv-new')) })
    const store = new RagChatStore()
    store.setCollections([])
    store.setScope('both')

    await store.send('pregunta')

    expect(state.ask).not.toHaveBeenCalled()
    expect(snapshotOf(store).messages).toEqual([])
  })

  it('still sends on the Biblioteca with no collection chosen', async () => {
    const state = setupBackend({ ask: vi.fn(() => answer('conv-new')) })
    const store = new RagChatStore()
    store.setCollections([])
    store.setScope('biblioteca')

    await store.send('pregunta')

    const payload = (state.ask as ReturnType<typeof vi.fn>).mock.calls[0]![0]
    expect(payload.scope).toBe('biblioteca')
    expect(payload.collections).toBeUndefined()
  })

  it('keeps the choice when a new conversation starts, for the whole session', async () => {
    setupBackend({ ask: () => answer('conv-new') })
    const store = new RagChatStore()
    store.setScope('biblioteca')
    store.setLibraries([libraryA])
    store.setCollections(['col-1'])

    store.startNew()

    const snapshot = snapshotOf(store)
    expect(snapshot.scope).toBe('biblioteca')
    expect(snapshot.libraries).toEqual([libraryA])
    expect(snapshot.collections).toEqual(['col-1'])
  })

  it('shows the Biblioteca notice on the answer it belongs to', async () => {
    setupBackend({
      ask: () => ({ ...answer('conv-new', ''), bibliographyNotice: 'no_embeddings' }),
    })
    const store = new RagChatStore()
    store.setScope('biblioteca')

    await store.send('pregunta')

    const assistant = snapshotOf(store).messages[1]
    expect(assistant?.bibliographyNotice).toBe('no_embeddings')
  })

  it('keeps the cause of a failed Biblioteca leg next to its notice', async () => {
    setupBackend({
      ask: () => ({
        ...answer('conv-new', ''),
        bibliographyNotice: 'failed',
        bibliographyNoticeDetail: 'sql_error: Invalid column type Null',
      }),
    })
    const store = new RagChatStore()
    store.setScope('biblioteca')

    await store.send('pregunta')

    const assistant = snapshotOf(store).messages[1]
    expect(assistant?.bibliographyNoticeDetail).toBe('sql_error: Invalid column type Null')
  })

  it('reloads a persisted bibliography source untouched', async () => {
    const stored = {
      ...conversation('conv-1', 'Con biblioteca'),
    }
    stored.messages[1]!.sources = [
      {
        index: 1,
        assetId: '',
        itemId: 'item-1',
        itemTitle: 'Apología',
        collectionId: '',
        collectionName: 'Mi biblioteca',
        snippet: 'texto',
        score: 0.8,
        startSeconds: null,
        endSeconds: null,
        provenance: null,
        bibliography: {
          chunkId: 'chunk-1',
          itemKey: 'ABCD1234',
          libraryName: 'Mi biblioteca',
          libraryType: 'user',
          libraryNativeId: '0',
          authors: 'Bloch',
          year: 1949,
          location: { kind: 'paragraphs', from: 2, to: 3 },
        },
      },
    ]
    setupBackend({
      storedActiveId: 'conv-1',
      summaries: [summary('conv-1', 'Con biblioteca', 1000)],
      conversations: { 'conv-1': stored },
    })
    const store = new RagChatStore()

    await store.initialize()

    expect(snapshotOf(store).messages[1]?.sources?.[0]?.bibliography?.location).toEqual({
      kind: 'paragraphs',
      from: 2,
      to: 3,
    })
  })
})
