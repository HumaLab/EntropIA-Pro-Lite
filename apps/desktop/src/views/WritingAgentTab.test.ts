import { readFileSync } from 'node:fs'
import { resolve } from 'node:path'
import { fireEvent, render, screen } from '@testing-library/svelte'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { invoke } from '@tauri-apps/api/core'
import { buildContext, type ContextPiece } from '$lib/agent-context'
import { writingAgent } from '$lib/writing-agent'
import WritingAgentTab from './WritingAgentTab.svelte'

/**
 * F05: the agent's explicit context, visible and controllable.
 *
 * What the writer sees above the input is what the next send carries: the
 * chips render the `buildContext` output of the same piece list `ask` sends,
 * so removing a chip removes it from the payload and attaching through `@`
 * adds to it. The store, the backend and the wire contract are untouched —
 * the tab only composes the list it was already composing.
 */

const { searchNotes, relatedNotes } = vi.hoisted(() => ({
  searchNotes: vi.fn(),
  relatedNotes: vi.fn(),
}))
vi.mock('$lib/db', () => ({
  getStore: () => ({ notes: { search: searchNotes, related: relatedNotes } }),
}))

const { settingsGetManyMock, settingsSetMock, reasoningSupportMock } = vi.hoisted(() => ({
  settingsGetManyMock: vi.fn(),
  settingsSetMock: vi.fn(),
  reasoningSupportMock: vi.fn(),
}))
vi.mock('$lib/settings', async () => {
  const actual = await vi.importActual<typeof import('$lib/settings')>('$lib/settings')
  return {
    ...actual,
    settingsGetMany: settingsGetManyMock,
    settingsSet: settingsSetMock,
    llmModelReasoningSupport: reasoningSupportMock,
  }
})

const { requestSettingsTabMock, navigateActiveMock } = vi.hoisted(() => ({
  requestSettingsTabMock: vi.fn(),
  navigateActiveMock: vi.fn(),
}))
vi.mock('$lib/settings-tab-request', () => ({
  requestSettingsTab: requestSettingsTabMock,
}))
vi.mock('$lib/workspace', () => ({
  workspace: { navigateActive: navigateActiveMock },
}))

const mockInvoke = vi.mocked(invoke)

const NOTE_HIT = {
  id: 'n1',
  itemId: 'it1',
  itemTitle: 'Acta del gremio',
  collectionId: 'col1',
  assetId: null,
  content: '<p>los molineros pararon</p>',
  createdAt: 0,
  updatedAt: 0,
}

function backend() {
  mockInvoke.mockImplementation(async (command: string) => {
    switch (command) {
      case 'writing_agent_actions':
        return [
          {
            id: 'improve_clarity',
            requires: 'chat',
            available: true,
            unavailable_reason: '',
          },
        ]
      case 'writing_agent_pending':
        return []
      case 'writing_corpus_retrieve':
        return []
      case 'writing_agent_ask':
        return {
          id: 's1',
          document_id: 'doc1',
          selection_anchor_json: null,
          source_revision: 1,
          selected_content_hash: 'h',
          action_type: 'improve_clarity',
          original_text: 'el parrafo',
          suggested_text: 'propuesta',
          rationale: null,
          evidence_json: '{}',
          status: 'pending',
          provider: 'p',
          model: 'm',
          created_at: 0,
          resolved_at: null,
        }
      default:
        throw new Error(`unexpected command ${command}`)
    }
  })
}

function renderTab() {
  return render(WritingAgentTab, {
    props: { documentId: 'doc1', hasChat: true, selection: () => 'el parrafo' },
  })
}

const sentPayloads = () =>
  mockInvoke.mock.calls
    .filter(([command]) => command === 'writing_agent_ask')
    .map(([, payload]) => payload as { input: { context: ContextPiece[] } })

const selectionPiece = (): ContextPiece => ({
  kind: 'selection',
  label: 'Lo seleccionado',
  text: 'el parrafo',
})

function instructionInput(): HTMLInputElement {
  return screen.getByLabelText('Instrucción para el agente') as HTMLInputElement
}

async function pressClarity() {
  await fireEvent.click(await screen.findByRole('button', { name: 'Claridad' }))
  await vi.waitFor(() => expect(sentPayloads()).toHaveLength(1))
  return sentPayloads()[0]!.input.context
}

beforeEach(() => {
  mockInvoke.mockReset()
  searchNotes.mockReset()
  relatedNotes.mockReset()
  searchNotes.mockResolvedValue([NOTE_HIT])
  relatedNotes.mockResolvedValue([])
  backend()
  settingsGetManyMock.mockReset()
  settingsSetMock.mockReset()
  reasoningSupportMock.mockReset()
  settingsGetManyMock.mockResolvedValue({})
  settingsSetMock.mockResolvedValue(undefined)
  reasoningSupportMock.mockResolvedValue('levels')
  // The store is a module singleton: a previous test's send leaves its
  // record behind, and since the record now carries the same chip labels
  // the chips show, an uncleared record would make every label ambiguous.
  writingAgent.prepare([])
})

describe('the chips are the payload, not a caption of it', () => {
  it('renders one chip per sent piece and nothing else', async () => {
    renderTab()
    expect(await screen.findByText('Lo seleccionado')).toBeInTheDocument()

    const context = await pressClarity()

    // The send carried exactly the preview: same builder, same list.
    expect(context).toEqual(buildContext([selectionPiece()]).pieces)
    expect(screen.getAllByRole('button', { name: /Quitar/ })).toHaveLength(context.length)
  })

  it('carries a typed instruction as the instruction piece', async () => {
    renderTab()
    await fireEvent.input(instructionInput(), { target: { value: 'acortá a la mitad' } })

    const context = await pressClarity()

    expect(context).toEqual(
      buildContext([
        { kind: 'instruction', label: 'Instrucción para el agente', text: 'acortá a la mitad' },
        selectionPiece(),
      ]).pieces
    )
  })

  it('shows the budget of the same buildContext result', async () => {
    renderTab()
    await screen.findByText('Lo seleccionado')

    const built = buildContext([selectionPiece()])

    expect(
      screen.getByText(`${built.chars} / 12000 caracteres · 1 / 24 piezas`)
    ).toBeInTheDocument()
  })
})

describe('removing a chip', () => {
  it('excludes the piece from the next send', async () => {
    renderTab()
    await screen.findByText('Lo seleccionado')
    await fireEvent.click(screen.getByRole('button', { name: /Quitar Lo seleccionado/ }))

    const context = await pressClarity()

    expect(context).toEqual([])
  })

  it('moves focus to the next chip, and to the input when none is left', async () => {
    renderTab()
    const input = instructionInput()
    await fireEvent.input(input, { target: { value: '@acta' } })
    await screen.findByRole('listbox')
    await vi.waitFor(() => expect(searchNotes).toHaveBeenCalled())
    await fireEvent.click(await screen.findByRole('option', { name: /Acta del gremio/ }))
    expect(await screen.findByText('Acta del gremio')).toBeInTheDocument()
    const chips = screen.getAllByRole('button', { name: /Quitar/ })
    expect(chips).toHaveLength(2)

    await fireEvent.click(chips[0]!)
    await vi.waitFor(() =>
      expect(document.activeElement?.getAttribute('aria-label')).toMatch(/Quitar/)
    )

    await fireEvent.click(screen.getByRole('button', { name: /Quitar/ }))
    await vi.waitFor(() => expect(document.activeElement).toBe(input))
  })
})

describe('the @ mention picker', () => {
  it('opens, filters accent-insensitively, and inserts a chip on Enter', async () => {
    searchNotes.mockResolvedValue([
      NOTE_HIT,
      { ...NOTE_HIT, id: 'n2', itemTitle: 'Producción harinera', content: '<p>otra nota</p>' },
    ])
    renderTab()
    const input = instructionInput()

    await fireEvent.input(input, { target: { value: 'relacioná @prod' } })

    const listbox = await screen.findByRole('listbox')
    expect(listbox).toBeInTheDocument()
    // Folded match: "prod" finds "Producción".
    expect(await screen.findByRole('option', { name: /Producción/ })).toBeInTheDocument()
    expect(input.getAttribute('aria-activedescendant')).toBeNull()

    await fireEvent.keyDown(input, { key: 'ArrowDown' })
    expect(input.getAttribute('aria-activedescendant')).toMatch(/option-0$/)
    await fireEvent.keyDown(input, { key: 'Enter' })

    // A chip, not text: the query is gone, the note is attached, and the
    // rest of the line stays as the instruction piece.
    expect(input.value).toBe('relacioná ')
    expect(screen.queryByRole('listbox')).toBeNull()
    expect(await screen.findByText('Producción harinera')).toBeInTheDocument()

    const context = await pressClarity()
    expect(context.map((piece) => piece.kind)).toEqual(['instruction', 'selection', 'note'])
    expect(context[2]).toMatchObject({ sourceId: 'n2' })
  })

  it('does not open while an IME composition is in flight, nor select on its Enter', async () => {
    renderTab()
    const input = instructionInput()

    await fireEvent.compositionStart(input)
    await fireEvent.input(input, { target: { value: '@acta' } })
    expect(screen.queryByRole('listbox')).toBeNull()
    await fireEvent.keyDown(input, { key: 'Enter' })
    expect(screen.queryByRole('listbox')).toBeNull()
    expect(sentPayloads()).toEqual([])

    // Once committed, the same text opens the list as usual.
    await fireEvent.compositionEnd(input)
    await fireEvent.input(input, { target: { value: '@acta' } })
    expect(await screen.findByRole('listbox')).toBeInTheDocument()
  })

  it('closes on Escape and keeps focus in the input', async () => {
    renderTab()
    const input = instructionInput()
    await fireEvent.input(input, { target: { value: '@acta' } })
    await screen.findByRole('listbox')

    await fireEvent.keyDown(input, { key: 'Escape' })

    expect(screen.queryByRole('listbox')).toBeNull()
    expect(document.activeElement).toBe(input)
    expect(input.value).toBe('@acta')
  })

  it('opens from the attach button with the same list', async () => {
    renderTab()
    await fireEvent.click(screen.getByRole('button', { name: 'Adjuntar contexto' }))

    expect(await screen.findByRole('listbox')).toBeInTheDocument()
    await fireEvent.click(await screen.findByRole('option', { name: /Acta del gremio/ }))
    expect(await screen.findByText('Acta del gremio')).toBeInTheDocument()
  })

  it('portals the mention list outside its input row, scrolls its active option, and closes outside', async () => {
    const original = Object.getOwnPropertyDescriptor(HTMLElement.prototype, 'scrollIntoView')
    const scrollIntoView = vi.fn()
    Object.defineProperty(HTMLElement.prototype, 'scrollIntoView', {
      configurable: true,
      value: scrollIntoView,
    })

    try {
      renderTab()
      const input = instructionInput()
      await fireEvent.input(input, { target: { value: '@acta' } })
      const listbox = await screen.findByRole('listbox')
      await screen.findByRole('option', { name: /Acta del gremio/ })
      const popup = listbox.closest('.agent__mention') as HTMLElement

      expect(popup.closest('.agent__context-edit')).toBeNull()
      expect(popup.style.position).toBe('fixed')
      expect(input).toHaveAttribute('aria-controls', listbox.id)

      input.focus()
      await fireEvent.keyDown(input, { key: 'ArrowDown' })
      expect(scrollIntoView).toHaveBeenCalledWith({ block: 'nearest' })
      expect(document.activeElement).toBe(input)

      await fireEvent.pointerDown(document.body)
      expect(screen.queryByRole('listbox')).toBeNull()
    } finally {
      if (original) Object.defineProperty(HTMLElement.prototype, 'scrollIntoView', original)
      else Reflect.deleteProperty(HTMLElement.prototype, 'scrollIntoView')
    }
  })

  it('says when nothing matches, in words', async () => {
    searchNotes.mockResolvedValue([])
    renderTab()
    await fireEvent.input(instructionInput(), { target: { value: '@zzz' } })

    expect(await screen.findByText(/Nada coincide/)).toBeInTheDocument()
  })
})

describe('what did not fit', () => {
  it('names the omitted piece with its localized reason', async () => {
    searchNotes.mockResolvedValue([{ ...NOTE_HIT, content: `<p>${'x'.repeat(12_001)}</p>` }])
    renderTab()
    const input = instructionInput()
    await fireEvent.input(input, { target: { value: '@acta' } })
    await screen.findByRole('listbox')
    await fireEvent.click(await screen.findByRole('option', { name: /Acta del gremio/ }))

    expect(await screen.findByText(/fuera del límite/)).toBeInTheDocument()
    expect(screen.queryByText('Acta del gremio')).toBeNull()

    // And the send carries the same verdict: the piece is reported, not sent.
    const context = await pressClarity()
    expect(context.map((piece) => piece.kind)).toEqual(['selection'])
  })
})

describe('the instruction is payload, not a chip', () => {
  it('counts a typed instruction in the payload and the budget without a chip', async () => {
    renderTab()
    await screen.findByText('Lo seleccionado')
    await fireEvent.input(instructionInput(), { target: { value: 'acortá' } })

    // No new chip: still only the selection's remove button.
    expect(screen.getAllByRole('button', { name: /Quitar/ })).toHaveLength(1)
    const built = buildContext([
      { kind: 'instruction', label: 'Instrucción para el agente', text: 'acortá' },
      selectionPiece(),
    ])
    expect(
      screen.getByText(`${built.chars} / 12000 caracteres · 2 / 24 piezas`)
    ).toBeInTheDocument()

    const context = await pressClarity()
    expect(context).toEqual(built.pieces)
  })
})

describe('the interaction model: the buttons act, the input only instructs', () => {
  it('explains itself under the input, above the actions', async () => {
    renderTab()

    expect(instructionInput().placeholder).toBe(
      'Instrucción opcional para la acción; @ adjunta una fuente…'
    )
    expect(
      await screen.findByText(
        'Elegí una acción para pedir una propuesta sobre el pasaje seleccionado.'
      )
    ).toBeInTheDocument()
  })

  it('moves focus to the first runnable action on Enter, and never runs one', async () => {
    renderTab()
    const input = instructionInput()
    await screen.findByText('Lo seleccionado')
    input.focus()

    await fireEvent.keyDown(input, { key: 'Enter' })

    // Focus moves so the writer can choose — a press, not a run.
    expect(document.activeElement).toBe(await screen.findByRole('button', { name: 'Claridad' }))
    expect(sentPayloads()).toEqual([])
  })

  it('keeps focus in the input when no action can run', async () => {
    mockInvoke.mockImplementation(async (command: string) => {
      switch (command) {
        case 'writing_agent_actions':
          return [
            {
              id: 'improve_clarity',
              requires: 'chat',
              available: false,
              unavailable_reason: 'no_credential',
            },
          ]
        case 'writing_agent_pending':
          return []
        default:
          throw new Error(`unexpected command ${command}`)
      }
    })
    render(WritingAgentTab, {
      props: { documentId: 'doc1', hasChat: false, selection: () => 'el parrafo' },
    })
    const input = instructionInput()
    input.focus()
    // The store is shared: the previous test's enabled actions render until
    // this mount's loadActions(false) lands. Wait for the disabled state the
    // test is about before pressing Enter.
    const clarity = await screen.findByRole('button', { name: 'Claridad' })
    await vi.waitFor(() => expect(clarity).toBeDisabled())

    await fireEvent.keyDown(input, { key: 'Enter' })

    // Nowhere to go: the notice above already says why.
    expect(document.activeElement).toBe(input)
    expect(screen.getByText(/No hay un modelo de chat configurado/)).toBeInTheDocument()
    expect(sentPayloads()).toEqual([])
  })

  it('ignores Enter while an IME composition is in flight', async () => {
    renderTab()
    const input = instructionInput()
    await screen.findByText('Lo seleccionado')
    input.focus()

    await fireEvent.compositionStart(input)
    await fireEvent.keyDown(input, { key: 'Enter' })

    // An IME commit is text, not a shortcut: focus stays where the text goes.
    expect(document.activeElement).toBe(input)
    expect(sentPayloads()).toEqual([])
    await fireEvent.compositionEnd(input)
  })
})

describe('a fragment of the attached document', () => {
  const fragment = {
    asset_id: 'as9',
    item_id: 'it1',
    item_title: 'La Capital, 31 de marzo de 1965 — fileteros',
    collection_id: 'col1',
    collection_name: 'Prensa',
    text: 'los fileteros pararon el puerto',
    start_char: 120,
  }

  /** Retrieval answers with the given passages; every other command as usual. */
  function withRetrieval(passages: unknown[]): void {
    const base = mockInvoke.getMockImplementation()!
    mockInvoke.mockImplementation((...call: Parameters<typeof invoke>) =>
      call[0] === 'writing_corpus_retrieve' ? Promise.resolve(passages) : base(...call)
    )
  }

  async function attachNote(): Promise<void> {
    const input = instructionInput()
    await fireEvent.input(input, { target: { value: '@acta' } })
    await screen.findByRole('listbox')
    await vi.waitFor(() => expect(searchNotes).toHaveBeenCalled())
    await fireEvent.click(await screen.findByRole('option', { name: /Acta del gremio/ }))
    expect(await screen.findByText('Acta del gremio')).toBeInTheDocument()
  }

  async function attachFragment(): Promise<void> {
    const input = instructionInput()
    await fireEvent.input(input, { target: { value: '@fileteros' } })
    await screen.findByRole('listbox')
    await fireEvent.click(await screen.findByRole('option', { name: /fileteros/ }))
  }

  it('is not sent while the whole document is attached, and says so', async () => {
    withRetrieval([fragment])
    renderTab()
    await screen.findByText('Lo seleccionado')
    await attachNote()
    await attachFragment()

    // No chip for the fragment: the omitted line says the document it comes
    // from is already attached whole.
    await screen.findByText(/ya está adjunto el documento completo/)
    expect(screen.getAllByRole('button', { name: /Quitar/ })).toHaveLength(2)

    const context = await pressClarity()
    expect(context.map((piece) => piece.kind)).toEqual(['selection', 'note'])
  })

  it('replaces attached fragments when the whole document is attached after them', async () => {
    searchNotes.mockResolvedValueOnce([])
    withRetrieval([fragment])
    renderTab()
    await screen.findByText('Lo seleccionado')
    await attachFragment()
    expect(await screen.findByText(/fileteros · Prensa/)).toBeInTheDocument()

    await attachNote()

    await screen.findByText(/ya está adjunto el documento completo/)
    // The fragment's chip is gone — only the selection and the note remain —
    // while its label lives on in the omitted line, which is why the count
    // (not the text) proves the replacement.
    expect(screen.getAllByRole('button', { name: /Quitar/ })).toHaveLength(2)

    const context = await pressClarity()
    expect(context.map((piece) => piece.kind)).toEqual(['selection', 'note'])
  })

  it('keeps a fragment of another document beside the attached whole', async () => {
    withRetrieval([{ ...fragment, item_id: 'it2', asset_id: 'as10' }])
    renderTab()
    await screen.findByText('Lo seleccionado')
    await attachNote()
    await attachFragment()

    // Different documents: three chips, nothing omitted.
    expect(screen.getAllByRole('button', { name: /Quitar/ })).toHaveLength(3)
    expect(screen.queryByText(/ya está adjunto el documento completo/)).toBeNull()

    const context = await pressClarity()
    expect(context.map((piece) => piece.kind)).toEqual(['selection', 'corpus', 'note'])
  })

  it('leaves auto-retrieved evidence out when the whole document is attached', async () => {
    mockInvoke.mockImplementation(async (command: string) => {
      if (command === 'writing_agent_actions') {
        return [
          { id: 'find_evidence', requires: 'retrieval', available: true, unavailable_reason: '' },
        ]
      }
      if (command === 'writing_corpus_retrieve')
        return [{ ...fragment, text: 'evidencia automática' }]
      if (command === 'writing_agent_pending') return []
      if (command === 'writing_agent_ask') {
        return {
          id: 's1',
          document_id: 'doc1',
          selection_anchor_json: null,
          source_revision: 1,
          selected_content_hash: 'h',
          action_type: 'find_evidence',
          original_text: 'el parrafo',
          suggested_text: 'propuesta',
          rationale: null,
          evidence_json: '{}',
          status: 'pending',
          provider: 'p',
          model: 'm',
          created_at: 0,
          resolved_at: null,
        }
      }
      throw new Error(`unexpected command ${command}`)
    })
    render(WritingAgentTab, {
      props: {
        documentId: 'doc1',
        hasChat: true,
        hasRetrieval: true,
        selection: () => 'el parrafo',
      },
    })
    await screen.findByText('Lo seleccionado')
    await attachNote()

    await fireEvent.click(await screen.findByRole('button', { name: 'Evidencia' }))
    await vi.waitFor(() => expect(sentPayloads()).toHaveLength(1))

    // The automatic fragment comes from the attached document: covered.
    expect(sentPayloads()[0]!.input.context.map((piece) => piece.kind)).toEqual([
      'selection',
      'note',
    ])
  })
})

describe('after a send', () => {
  it('the explicit context resets: attachments and removals applied to one send only', async () => {
    renderTab()
    const input = instructionInput()
    await fireEvent.input(input, { target: { value: '@acta' } })
    await screen.findByRole('listbox')
    await fireEvent.click(await screen.findByRole('option', { name: /Acta del gremio/ }))
    expect(await screen.findByText('Acta del gremio')).toBeInTheDocument()

    await pressClarity()

    // The next preview is the selection alone again: the record below keeps
    // the labels of what was sent, but no chip promises them for the next
    // send — so the assertion reads the chips, not the whole panel.
    await vi.waitFor(() => expect(screen.queryByRole('button', { name: /Quitar Acta/ })).toBeNull())
    expect(screen.getByRole('button', { name: 'Quitar Lo seleccionado' })).toBeInTheDocument()
  })
})

/**
 * Owner report (a): the editor selection is lost once the writer touches the
 * agent panel, yet the proposal must still target what was selected when the
 * action was pressed — and the chips must follow the selection as it changes.
 *
 * The tab learns the selection through no store and no event: `selection` is
 * a pull function the view reads from the editor (`() =>
 * editorRef?.selectedText() ?? ''`), and the preview recomputes only when the
 * writer types, attaches, removes, focuses the input, or settles a send.
 */
describe('the passage an action is about', () => {
  it('says that the citations of the passage are not sent', async () => {
    render(WritingAgentTab, {
      props: {
        documentId: 'doc1',
        hasChat: true,
        selection: () => 'el parrafo',
        selectionCitations: () => 1,
      },
    })

    expect(await screen.findByText(/La selección tiene una cita/)).toBeInTheDocument()
  })

  it('keeps the citations notice below the actions, so they do not move', async () => {
    render(WritingAgentTab, {
      props: {
        documentId: 'doc1',
        hasChat: true,
        selection: () => 'el parrafo',
        selectionCitations: () => 1,
      },
    })

    const action = await screen.findByRole('button', { name: 'Claridad' })
    const notice = await screen.findByText(/La selección tiene una cita/)
    expect(action.compareDocumentPosition(notice)).toBe(Node.DOCUMENT_POSITION_FOLLOWING)
  })

  it('sends the passage captured when the action was pressed, even if the selection collapses mid-flight', async () => {
    let sel = 'el parrafo'
    render(WritingAgentTab, {
      props: { documentId: 'doc1', hasChat: true, selection: () => sel },
    })
    await screen.findByText('Lo seleccionado')

    // The handler reads the selection synchronously on press; what happens
    // afterwards — the blur hiding the paint, the caret moving — is too late.
    const clicked = fireEvent.click(await screen.findByRole('button', { name: 'Claridad' }))
    sel = ''
    await clicked
    await vi.waitFor(() => expect(sentPayloads()).toHaveLength(1))

    const payload = sentPayloads()[0]! as {
      input: { selection: string; context: ContextPiece[] }
    }
    expect(payload.input.selection).toBe('el parrafo')
    expect(payload.input.context.map((piece) => piece.kind)).toEqual(['selection'])
  })

  /**
   * The tab learns the selection through no store and no event — `selection`
   * is a pull function — so the preview needs a version the editor bumps on
   * every selection change. Source-level: the test harness refreshes every
   * prop on `rerender`, which would hide the very staleness this pins.
   */
  it('declares the selection version the editor bumps', () => {
    const source = readFileSync(resolve(import.meta.dirname, 'WritingAgentTab.svelte'), 'utf-8')

    expect(source).toContain('selectionVersion')
  })

  it('recomputes the preview from the version, not from a new closure', () => {
    const source = readFileSync(resolve(import.meta.dirname, 'WritingAgentTab.svelte'), 'utf-8')
    const at = source.indexOf('function explicitPieces')
    expect(at).toBeGreaterThan(-1)
    const body = source.slice(at, source.indexOf('\n  }', at))

    // Beside the existing refresh token: same preview, same send.
    expect(body).toContain('selectionVersion')
  })
})

/**
 * Owner report (c): after the action settles the chips still show
 * "Lo seleccionado" although nothing is selected, and the instruction stays
 * in the input. The explicit context resets attachments and removals, but it
 * never touched the instruction — and nothing rereads the selection after a
 * proposal resolves.
 */
describe('after the action settles, nothing of the last send lingers', () => {
  it('clears the typed instruction when the send succeeds', async () => {
    renderTab()
    const input = instructionInput()
    await fireEvent.input(input, { target: { value: 'acortá a la mitad' } })
    expect(input.value).toBe('acortá a la mitad')

    await pressClarity()

    await vi.waitFor(() => expect(instructionInput().value).toBe(''))
  })

  it('clears the typed instruction when the send fails too', async () => {
    const base = mockInvoke.getMockImplementation()!
    mockInvoke.mockImplementation((...call: Parameters<typeof invoke>) =>
      call[0] === 'writing_agent_ask'
        ? Promise.reject({ code: 'agent_no_credential', message: 'falta la credencial' })
        : base!(...call)
    )
    renderTab()
    const input = instructionInput()
    await fireEvent.input(input, { target: { value: 'acortá a la mitad' } })

    await fireEvent.click(await screen.findByRole('button', { name: 'Claridad' }))
    await screen.findByText(/falta la credencial|No hay un modelo/)

    await vi.waitFor(() => expect(instructionInput().value).toBe(''))
  })

  it('rereads the selection after a proposal resolves, so no stale chip survives the apply', async () => {
    const base = mockInvoke.getMockImplementation()!
    mockInvoke.mockImplementation((...call: Parameters<typeof invoke>) =>
      call[0] === 'writing_agent_resolve'
        ? Promise.resolve({
            apply: true,
            status: 'accepted',
            suggested_text: 'el texto propuesto',
          })
        : base!(...call)
    )
    let sel = 'el parrafo'
    const view = render(WritingAgentTab, {
      props: { documentId: 'doc1', hasChat: true, selection: () => sel },
    })
    const chips = () => view.container.querySelector('.agent-context__chips')?.textContent ?? ''
    await screen.findByText('Lo seleccionado')
    await fireEvent.click(await screen.findByRole('button', { name: 'Claridad' }))
    await vi.waitFor(() => expect(sentPayloads()).toHaveLength(1))

    // Applying moves the caret: the editor holds no selection anymore.
    sel = ''
    const buttons = screen.getAllByRole('button', { name: 'Reemplazar' })
    await fireEvent.click(buttons[buttons.length - 1]!)

    await vi.waitFor(() => expect(chips()).not.toContain('Lo seleccionado'))
  })
})

/**
 * Owner report (d): "Esto es lo que se envió" shows raw kind ids
 * ("instruction", "selection", "corpus") instead of localized labels.
 * The record iterates the very pieces the chips preview, which already carry
 * their chip labels — it just renders `kind` where the chips render `label`.
 */
describe('the record of what was sent', () => {
  it('names sent pieces with their chip labels, never with raw kind ids', async () => {
    const base = mockInvoke.getMockImplementation()!
    mockInvoke.mockImplementation((...call: Parameters<typeof invoke>) =>
      call[0] === 'writing_corpus_retrieve'
        ? Promise.resolve([
            {
              asset_id: 'as9',
              item_id: 'it1',
              item_title: 'La Capital, 31 de marzo de 1965 — fileteros',
              collection_id: 'col1',
              collection_name: 'Prensa',
              text: 'los fileteros pararon el puerto',
              start_char: 120,
            },
          ])
        : base!(...call)
    )
    const view = renderTab()
    const kinds = () =>
      [...view.container.querySelectorAll('.agent__piece-kind')].map(
        (element) => element.textContent
      )
    const record = () => view.container.querySelector('.agent__context')?.textContent ?? ''

    // An instruction, the selection, a note and a corpus fragment: one piece
    // per kind the owner saw raw in the screenshot. Each @ attach is typed
    // alone, exactly as the mention picker expects it — a query followed by
    // more prose is not a query at the caret.
    await fireEvent.input(instructionInput(), { target: { value: '@acta' } })
    await screen.findByRole('listbox')
    await fireEvent.click(await screen.findByRole('option', { name: /Acta del gremio/ }))
    await fireEvent.input(instructionInput(), { target: { value: '@fileteros' } })
    await screen.findByRole('listbox')
    await fireEvent.click(await screen.findByRole('option', { name: /fileteros/ }))
    await fireEvent.input(instructionInput(), {
      target: { value: 'qué dice sobre los fileteros' },
    })

    await pressClarity()
    await vi.waitFor(() => expect(kinds().length).toBeGreaterThan(0))

    expect(record()).toContain('Lo seleccionado')
    expect(record()).toContain('Instrucción para el agente')
    expect(record()).toContain('Acta del gremio')
    expect(kinds()).not.toContain('selection')
    expect(kinds()).not.toContain('instruction')
    expect(kinds()).not.toContain('note')
    expect(kinds()).not.toContain('corpus')
  })
})

/**
 * Owner report (follow-up): the dev app logged `each_key_duplicate` for
 * `corpus:<assetId>` — two fragments of the SAME asset reach the @ mention
 * list, and the option key is the asset id alone, so both options share one
 * key. Svelte throws on the duplicate; the list never opens.
 */
describe('fragments of one asset in the mention list', () => {
  const FRAGMENTS = [120, 480].map((start_char, index) => ({
    asset_id: 'as9',
    item_id: 'it1',
    item_title: 'La Capital, 31 de marzo de 1965 — fileteros',
    collection_id: 'col1',
    collection_name: 'Prensa',
    text: `los fileteros pararon el puerto, parte ${index + 1}`,
    start_char,
  }))

  it('offers both fragments instead of throwing on a duplicate key', async () => {
    searchNotes.mockResolvedValue([])
    const base = mockInvoke.getMockImplementation()!
    mockInvoke.mockImplementation((...call: Parameters<typeof invoke>) =>
      call[0] === 'writing_corpus_retrieve' ? Promise.resolve(FRAGMENTS) : base(...call)
    )
    renderTab()

    await fireEvent.input(instructionInput(), { target: { value: '@fileteros' } })
    await screen.findByRole('listbox')

    // Same asset twice, two options: the key carries the fragment, not just
    // the asset, so the keyed each never sees `corpus:as9` twice.
    const options = await screen.findAllByRole('option', { name: /fileteros/ })
    expect(options).toHaveLength(2)
    expect(screen.getByRole('option', { name: /parte 1/ })).toBeInTheDocument()
    expect(screen.getByRole('option', { name: /parte 2/ })).toBeInTheDocument()
  })
})

describe('the inline Model Params panel', () => {
  it('toggles an inline disclosure with aria-expanded and aria-controls', async () => {
    const { unmount } = render(WritingAgentTab, {
      props: { documentId: 'doc1', hasChat: true, selection: () => 'el parrafo' },
    })
    try {
      const gear = await screen.findByRole('button', { name: 'Parámetros del modelo' })
      expect(gear.getAttribute('aria-expanded')).toBe('false')
      expect(gear.getAttribute('aria-controls')).toBe('writing-agent-params-panel')
      expect(screen.queryByText('Agente de escritura')).toBeNull()

      await fireEvent.click(gear)

      expect(gear.getAttribute('aria-expanded')).toBe('true')
      expect(await screen.findByText('Agente de escritura')).toBeInTheDocument()

      await fireEvent.click(gear)
      expect(gear.getAttribute('aria-expanded')).toBe('false')
    } finally {
      unmount()
    }
  })

  it('reads the current values through the settings API', async () => {
    settingsGetManyMock.mockResolvedValue({
      llm_writing_agent_model: 'anthropic/claude-test',
      llm_writing_agent_temperature: '0.7',
      llm_writing_agent_max_tokens: '20000',
      llm_writing_agent_reasoning: 'low',
    })
    const { unmount } = render(WritingAgentTab, {
      props: { documentId: 'doc1', hasChat: true, selection: () => 'el parrafo' },
    })
    try {
      await fireEvent.click(await screen.findByRole('button', { name: 'Parámetros del modelo' }))
      await screen.findByText('Agente de escritura')
      await vi.waitFor(() => expect(settingsGetManyMock).toHaveBeenCalled())
      const keys = settingsGetManyMock.mock.calls[0]?.[0] as string[]
      expect(keys).toContain('llm_writing_agent_model')
      expect(keys).toContain('llm_writing_agent_temperature')
      expect(await screen.findByDisplayValue('anthropic/claude-test')).toBeInTheDocument()
    } finally {
      unmount()
    }
  })

  it('writes a value through the same settings key the Settings card uses', async () => {
    const { unmount } = render(WritingAgentTab, {
      props: { documentId: 'doc1', hasChat: true, selection: () => 'el parrafo' },
    })
    try {
      await fireEvent.click(await screen.findByRole('button', { name: 'Parámetros del modelo' }))
      await screen.findByText('Agente de escritura')
      await vi.waitFor(() => expect(settingsGetManyMock).toHaveBeenCalled())

      const temp = document.getElementById('model-param-temperature-writingAgent-agent')
      expect(temp).not.toBeNull()
      await fireEvent.input(temp!, { target: { value: '0.9' } })

      const save = await screen.findByRole('button', { name: 'Guardar cambios' })
      await vi.waitFor(() => expect(save).not.toBeDisabled())
      await fireEvent.click(save)

      await vi.waitFor(() =>
        expect(settingsSetMock).toHaveBeenCalledWith('llm_writing_agent_temperature', '0.9')
      )
      expect(settingsSetMock).toHaveBeenCalledWith('llm_writing_agent_model', expect.any(String))
    } finally {
      unmount()
    }
  })

  it('restores defaults for this flow only', async () => {
    settingsGetManyMock.mockResolvedValue({
      llm_writing_agent_model: 'anthropic/claude-test',
      llm_writing_agent_temperature: '0.9',
      llm_writing_agent_max_tokens: '20000',
    })
    const { unmount } = render(WritingAgentTab, {
      props: { documentId: 'doc1', hasChat: true, selection: () => 'el parrafo' },
    })
    try {
      await fireEvent.click(await screen.findByRole('button', { name: 'Parámetros del modelo' }))
      await screen.findByText('Agente de escritura')
      await screen.findByDisplayValue('anthropic/claude-test')

      await fireEvent.click(await screen.findByRole('button', { name: /Restaurar/ }))
      await screen.findByDisplayValue('anthropic/claude-sonnet-5.5')

      await fireEvent.click(await screen.findByRole('button', { name: 'Guardar cambios' }))
      await vi.waitFor(() =>
        expect(settingsSetMock).toHaveBeenCalledWith(
          'llm_writing_agent_model',
          'anthropic/claude-sonnet-5.5'
        )
      )
      // Only the writing-agent keys travel: the OCR correction model is untouched.
      expect(settingsSetMock).not.toHaveBeenCalledWith(
        expect.stringContaining('ocr_correction'),
        expect.anything()
      )
    } finally {
      unmount()
    }
  })
})

describe('the no-model state', () => {
  it('shows an attention dot and opens the panel automatically, once per session', async () => {
    const { __resetAgentParamsAutoOpenForTests } = await import('./WritingAgentTab.svelte')
    __resetAgentParamsAutoOpenForTests()
    const first = render(WritingAgentTab, {
      props: { documentId: 'doc1', hasChat: false, selection: () => 'el parrafo' },
    })
    try {
      expect(await screen.findByTestId('agent-params-dot')).toBeInTheDocument()
      expect(await screen.findByText('Agente de escritura')).toBeInTheDocument()
    } finally {
      first.unmount()
    }

    const second = render(WritingAgentTab, {
      props: { documentId: 'doc1', hasChat: false, selection: () => 'el parrafo' },
    })
    try {
      expect(await screen.findByTestId('agent-params-dot')).toBeInTheDocument()
      // Second mount in the same session: no automatic second opening.
      expect(screen.queryByText('Agente de escritura')).toBeNull()
    } finally {
      second.unmount()
    }
    const { __resetAgentParamsAutoOpenForTests: reset } = await import('./WritingAgentTab.svelte')
    reset()
  })

  it('enables the actions after a valid model is saved, without reloading', async () => {
    const { __resetAgentParamsAutoOpenForTests } = await import('./WritingAgentTab.svelte')
    __resetAgentParamsAutoOpenForTests()
    const { unmount } = render(WritingAgentTab, {
      props: { documentId: 'doc1', hasChat: false, selection: () => 'el parrafo' },
    })
    try {
      // The panel opens on its own; editing makes the explicit Save available.
      await screen.findByText('Agente de escritura')
      await vi.waitFor(() => expect(settingsGetManyMock).toHaveBeenCalled())
      const temp = document.getElementById('model-param-temperature-writingAgent-agent')
      await fireEvent.input(temp!, { target: { value: '0.9' } })
      const save = await screen.findByRole('button', { name: 'Guardar cambios' })
      await vi.waitFor(() => expect(save).not.toBeDisabled())
      await fireEvent.click(save)
      await vi.waitFor(() =>
        expect(settingsSetMock).toHaveBeenCalledWith('llm_writing_agent_model', expect.any(String))
      )

      // The availability the tab computes refreshes: the action runs now.
      const clarity = await screen.findByRole('button', { name: 'Claridad' })
      await vi.waitFor(() => expect(clarity).not.toBeDisabled())
    } finally {
      unmount()
    }
  })
})

describe('the insert-below echo', () => {
  async function resolveWith(proposal: string) {
    const base = mockInvoke.getMockImplementation()!
    mockInvoke.mockImplementation((...call) =>
      call[0] === 'writing_agent_resolve'
        ? Promise.resolve({ apply: true, status: 'inserted_below', suggested_text: proposal })
        : base!(...call)
    )
  }

  it('inserts only the remainder when the proposal echoes the passage', async () => {
    const onapply = vi.fn()
    await resolveWith('el parrafo\n\nla continuación')
    const { unmount } = render(WritingAgentTab, {
      props: { documentId: 'doc1', hasChat: true, selection: () => 'el parrafo', onapply },
    })
    try {
      await screen.findByText('Lo seleccionado')
      await fireEvent.click(await screen.findByRole('button', { name: 'Claridad' }))
      const insert = (await screen.findAllByRole('button', { name: 'Insertar debajo' })).pop()!
      await fireEvent.click(insert)
      await vi.waitFor(() => expect(onapply).toHaveBeenCalled())
      expect(onapply.mock.calls[0]![1]).toBe('la continuación')
      expect(onapply.mock.calls[0]![2]).toBe(true)
    } finally {
      unmount()
    }
  })

  it('inserts nothing and says so when the proposal only repeats the passage', async () => {
    const onapply = vi.fn()
    await resolveWith('  el parrafo  ')
    const { unmount } = render(WritingAgentTab, {
      props: { documentId: 'doc1', hasChat: true, selection: () => 'el parrafo', onapply },
    })
    try {
      await screen.findByText('Lo seleccionado')
      await fireEvent.click(await screen.findByRole('button', { name: 'Claridad' }))
      const insert = (await screen.findAllByRole('button', { name: 'Insertar debajo' })).pop()!
      await fireEvent.click(insert)
      await vi.waitFor(() =>
        expect(screen.getByText('La propuesta repite el pasaje')).toBeInTheDocument()
      )
      expect(onapply).not.toHaveBeenCalled()
    } finally {
      unmount()
    }
  })

  it('leaves replace verbatim, echo and all', async () => {
    const onapply = vi.fn()
    const base = mockInvoke.getMockImplementation()!
    mockInvoke.mockImplementation((...call) =>
      call[0] === 'writing_agent_resolve'
        ? Promise.resolve({
            apply: true,
            status: 'accepted',
            suggested_text: 'el parrafo ampliado',
          })
        : base!(...call)
    )
    const { unmount } = render(WritingAgentTab, {
      props: { documentId: 'doc1', hasChat: true, selection: () => 'el parrafo', onapply },
    })
    try {
      await screen.findByText('Lo seleccionado')
      await fireEvent.click(await screen.findByRole('button', { name: 'Claridad' }))
      const replace = (await screen.findAllByRole('button', { name: 'Reemplazar' })).pop()!
      await fireEvent.click(replace)
      await vi.waitFor(() => expect(onapply).toHaveBeenCalled())
      expect(onapply.mock.calls[0]![1]).toBe('el parrafo ampliado')
      expect(onapply.mock.calls[0]![2]).toBe(false)
    } finally {
      unmount()
    }
  })
})

describe('the prompts link', () => {
  it('requests the Prompts tab with the writing-agent section and navigates to Settings', async () => {
    requestSettingsTabMock.mockClear()
    navigateActiveMock.mockClear()
    const { unmount } = render(WritingAgentTab, {
      props: { documentId: 'doc1', hasChat: true, selection: () => 'el parrafo' },
    })
    try {
      await fireEvent.click(await screen.findByRole('button', { name: 'Parámetros del modelo' }))
      await screen.findByText('Agente de escritura')
      await fireEvent.click(await screen.findByRole('button', { name: 'Ver y editar los prompts' }))
      expect(requestSettingsTabMock).toHaveBeenCalledWith('prompts', 'writing-agent')
      expect(navigateActiveMock).toHaveBeenCalledWith({ name: 'settings' })
    } finally {
      unmount()
    }
  })
})
