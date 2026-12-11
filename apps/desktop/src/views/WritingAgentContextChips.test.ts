import { fireEvent, render, screen } from '@testing-library/svelte'
import { describe, expect, it, vi } from 'vitest'
import { buildContext, DEFAULT_BUDGET, type ContextPiece } from '$lib/agent-context'
import WritingAgentContextChips from './WritingAgentContextChips.svelte'

/**
 * F05: the explicit context of the writing agent, visible and removable.
 *
 * The chips are the preview, not a description of it: they render the pieces
 * of the same `buildContext` output the next send will carry, so a chip per
 * piece is a promise about the payload, not a caption.
 */

const piece = (over: Partial<ContextPiece> = {}): ContextPiece => ({
  kind: 'note',
  label: 'Acta del gremio',
  text: 'los molineros pararon',
  ...over,
})

function renderChips(built: ReturnType<typeof buildContext>, onremove = vi.fn()) {
  return { onremove, ...render(WritingAgentContextChips, { props: { built, onremove } }) }
}

describe('the instruction is payload, not a chip', () => {
  it('shows no chip for the instruction but counts it in the budget', () => {
    // The instruction is already visible in the input it was typed in, and
    // clearing the input removes it — a chip would promise a removal that
    // changes nothing.
    const built = buildContext([
      { kind: 'instruction', label: 'Instrucción para el agente', text: 'acortá' },
      piece({ kind: 'selection', label: 'Lo seleccionado', text: 'el parrafo' }),
      piece({ kind: 'note', sourceId: 'n1' }),
    ])

    renderChips(built)

    expect(screen.queryByText('Instrucción para el agente')).toBeNull()
    expect(screen.getAllByRole('button', { name: /Quitar/ })).toHaveLength(2)
    // Chips plus instruction is what the send carries: the line counts both.
    expect(
      screen.getByText(`${built.chars} / ${DEFAULT_BUDGET.maxChars} caracteres · 3 / 24 piezas`)
    ).toBeInTheDocument()
  })
})

describe('one chip per piece that will be sent', () => {
  it('renders the pieces of the same buildContext output the send carries', () => {
    const built = buildContext([
      piece({ kind: 'selection', label: 'Lo seleccionado', text: 'el parrafo' }),
      piece({ kind: 'note', sourceId: 'n1' }),
    ])

    renderChips(built)

    expect(screen.getByText('Lo seleccionado')).toBeInTheDocument()
    expect(screen.getByText('Acta del gremio')).toBeInTheDocument()
    // Two pieces in, two chips out: nothing merged, nothing invented.
    expect(screen.getAllByRole('button', { name: /Quitar/ })).toHaveLength(2)
  })

  it('shows each piece with its kind icon, its localized size, and where it goes', async () => {
    const built = buildContext([piece({ kind: 'note', sourceId: 'n1' })])

    const { container } = renderChips(built)

    expect(container.querySelector('[data-action-icon="file-text"]')).not.toBeNull()
    // A bare number says nothing; the unit says it is characters going out.
    const size = screen.getByText('21 car.')
    expect(size.classList.contains('agent-context__size')).toBe(true)
    // The single tooltip system carries the accessible description: how many
    // characters this chip sends to the agent.
    expect(size.closest('.agent-context__chip')).toHaveAttribute(
      'data-tooltip',
      '21 caracteres que se envían al agente'
    )

    // Same chip, same meaning in English.
    const { locale } = await import('$lib/i18n')
    locale.set('en')
    try {
      expect(await screen.findByText('21 chars')).toBeInTheDocument()
      expect(screen.getByText('21 chars').closest('.agent-context__chip')).toHaveAttribute(
        'data-tooltip',
        '21 characters sent to the agent'
      )
    } finally {
      locale.set('es')
    }
  })

  it('shows the budget of the same result, not a second count', () => {
    const built = buildContext([piece({ text: '12345' })])

    renderChips(built)

    expect(
      screen.getByText(`${built.chars} / ${DEFAULT_BUDGET.maxChars} caracteres · 1 / 24 piezas`)
    ).toBeInTheDocument()
  })
})

describe('removing a chip', () => {
  it('reports which piece goes', async () => {
    const built = buildContext([
      piece({ kind: 'selection', label: 'Lo seleccionado', text: 'el parrafo', sourceId: null }),
      piece({ kind: 'note', label: 'Primera', sourceId: 'n1', text: 'una' }),
      piece({ kind: 'note', label: 'Segunda', sourceId: 'n2', text: 'otra' }),
    ])
    const { onremove } = renderChips(built)
    const [first] = screen.getAllByRole('button', { name: /Quitar/ })

    await fireEvent.click(first!)

    expect(onremove).toHaveBeenCalledTimes(1)
    expect(onremove.mock.calls[0]![0]).toMatchObject({ label: 'Lo seleccionado' })
  })

  it('labels every remove button with the piece it removes', () => {
    const built = buildContext([piece({ kind: 'note', label: 'Acta', sourceId: 'n1' })])

    renderChips(built)

    expect(screen.getByRole('button', { name: 'Quitar Acta' })).toBeInTheDocument()
  })
})

describe('what did not fit', () => {
  it('names a covered fragment with its localized reason, not as a chip', () => {
    const built = buildContext([
      piece({
        kind: 'note',
        label: 'La Capital',
        text: 'x'.repeat(40),
        sourceId: 'n1',
        documentId: 'it1',
        span: 'whole',
      }),
      piece({
        kind: 'corpus',
        label: 'La Capital · Prensa',
        text: 'y'.repeat(20),
        sourceId: 'as9',
        documentId: 'it1',
        span: 'fragment',
      }),
    ])
    expect(built.omitted.length).toBeGreaterThan(0)

    const { container } = renderChips(built)

    // The fragment is a line, never a chip with a remove button.
    expect(screen.getAllByRole('button', { name: /Quitar/ })).toHaveLength(built.pieces.length)
    expect(container.querySelector('.agent-context__omitted')).not.toBeNull()
    expect(screen.getByText(/ya está adjunto el documento completo/)).toBeInTheDocument()
  })

  it('names each omitted piece with its localized reason, not as chips', () => {
    const built = buildContext(
      [
        piece({ kind: 'selection', label: 'Lo seleccionado', text: 'el parrafo' }),
        piece({ kind: 'corpus', label: 'Repetido', sourceId: 'as1', text: 'evidencia' }),
        piece({ kind: 'corpus', label: 'El mismo', sourceId: 'as1', text: 'evidencia' }),
      ],
      { maxChars: 30, maxPieces: 10 }
    )
    expect(built.omitted.length).toBeGreaterThan(0)

    const { container } = renderChips(built)

    // Omitted pieces are a line, never chips with a remove button.
    expect(screen.getAllByRole('button', { name: /Quitar/ })).toHaveLength(built.pieces.length)
    expect(container.querySelector('.agent-context__omitted')).not.toBeNull()
    expect(screen.getByText(/El mismo/)).toBeInTheDocument()
    expect(screen.getByText(/repetida/)).toBeInTheDocument()
  })

  it('says nothing about omissions when everything fits', () => {
    const built = buildContext([piece({ sourceId: 'n1' })])

    const { container } = renderChips(built)

    expect(container.querySelector('.agent-context__omitted')).toBeNull()
  })
})
