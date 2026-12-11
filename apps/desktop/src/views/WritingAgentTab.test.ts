import { fireEvent, render, screen } from '@testing-library/svelte'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { invoke } from '@tauri-apps/api/core'
import { buildContext, type ContextPiece } from '$lib/agent-context'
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

describe('after a send', () => {
  it('the explicit context resets: attachments and removals applied to one send only', async () => {
    renderTab()
    const input = instructionInput()
    await fireEvent.input(input, { target: { value: '@acta' } })
    await screen.findByRole('listbox')
    await fireEvent.click(await screen.findByRole('option', { name: /Acta del gremio/ }))
    expect(await screen.findByText('Acta del gremio')).toBeInTheDocument()

    await pressClarity()

    // The next preview is the selection alone again.
    await vi.waitFor(() => expect(screen.queryByText('Acta del gremio')).toBeNull())
    expect(screen.getByText('Lo seleccionado')).toBeInTheDocument()
  })
})
