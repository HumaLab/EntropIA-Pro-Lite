/** @vitest-environment jsdom */

import { cleanup, fireEvent, render, screen } from '@testing-library/svelte'
import { afterEach, beforeEach, describe, expect, it, vi, type Mock } from 'vitest'
import { locale } from '$lib/i18n'
import type { SchemaFieldDraft } from '$lib/extraction-schemas'
import SchemaFieldCard from './SchemaFieldCard.svelte'

function field(overrides: Partial<SchemaFieldDraft> = {}): SchemaFieldDraft {
  return {
    key: 'field-1',
    name: 'sujeto',
    description: 'Quién aparece',
    repeatable: false,
    type: 'text',
    required: true,
    allowed_values: ['a', 'b'],
    ...overrides,
  }
}

interface CardCallbacks {
  onmoveup: Mock<() => void>
  onmovedown: Mock<() => void>
  oninsertbelow: Mock<() => void>
  onduplicate: Mock<() => void>
  onremove: Mock<() => void>
  onallowedinput: Mock<(text: string) => void>
  onfielddragstart: Mock<(event: DragEvent) => void>
  onfielddragover: Mock<(event: DragEvent) => void>
  onfielddragleave: Mock<(event: DragEvent) => void>
  onfielddrop: Mock<(event: DragEvent) => void>
  onfielddragend: Mock<(event: DragEvent) => void>
}

function callbacks(): CardCallbacks {
  return {
    onmoveup: vi.fn(),
    onmovedown: vi.fn(),
    oninsertbelow: vi.fn(),
    onduplicate: vi.fn(),
    onremove: vi.fn(),
    onallowedinput: vi.fn(),
    onfielddragstart: vi.fn(),
    onfielddragover: vi.fn(),
    onfielddragleave: vi.fn(),
    onfielddrop: vi.fn(),
    onfielddragend: vi.fn(),
  }
}

function props(overrides: Record<string, unknown> = {}) {
  const actions = callbacks()
  return {
    props: {
      field: field(),
      index: 0,
      total: 3,
      allowedText: 'a, b',
      typeLabel: 'Texto',
      typeItems: [],
      ...actions,
      ...overrides,
    },
    actions,
  }
}

beforeEach(() => {
  locale.set('es')
})

afterEach(() => {
  cleanup()
})

describe('SchemaFieldCard', () => {
  it('nombra el grupo con su posición y su nombre', () => {
    const { props: cardProps } = props({
      field: field({ name: 'sujeto' }),
      index: 1,
      total: 3,
    })
    render(SchemaFieldCard, { props: cardProps })
    expect(screen.getByRole('group', { name: 'Campo 2: sujeto' })).toBeInTheDocument()
  })

  it('usa «Sin nombre» cuando el campo todavía no tiene nombre', () => {
    const { props: cardProps } = props({ field: field({ name: '  ' }), index: 0 })
    render(SchemaFieldCard, { props: cardProps })
    expect(screen.getByRole('group', { name: 'Campo 1: Sin nombre' })).toBeInTheDocument()
  })

  it('expone las cinco acciones con etiquetas accesibles y ayuda emergente', () => {
    const { props: cardProps } = props()
    render(SchemaFieldCard, { props: cardProps })
    for (const name of ['Subir', 'Bajar', 'Insertar campo debajo', 'Duplicar', 'Eliminar campo']) {
      const button = screen.getByRole('button', { name })
      expect(button).toBeInTheDocument()
      // IconButton shows `title` through the app tooltip layer, which
      // traces itself as `data-tooltip` for tests.
      expect(button).toHaveAttribute('data-tooltip', name)
    }
  })

  it('deshabilita Subir en la primera, Bajar en la última y Eliminar cuando es única', async () => {
    const first = props({ index: 0, total: 3 })
    const { unmount } = render(SchemaFieldCard, { props: first.props })
    expect(screen.getByRole('button', { name: 'Subir' })).toBeDisabled()
    expect(screen.getByRole('button', { name: 'Bajar' })).toBeEnabled()
    expect(screen.getByRole('button', { name: 'Eliminar campo' })).toBeEnabled()
    unmount()
    cleanup()

    const last = props({ index: 2, total: 3 })
    render(SchemaFieldCard, { props: last.props })
    expect(screen.getByRole('button', { name: 'Subir' })).toBeEnabled()
    expect(screen.getByRole('button', { name: 'Bajar' })).toBeDisabled()
    cleanup()

    const only = props({ index: 0, total: 1 })
    render(SchemaFieldCard, { props: only.props })
    expect(screen.getByRole('button', { name: 'Subir' })).toBeDisabled()
    expect(screen.getByRole('button', { name: 'Bajar' })).toBeDisabled()
    expect(screen.getByRole('button', { name: 'Eliminar campo' })).toBeDisabled()
  })

  it('llama a cada acción al pulsar su botón', async () => {
    const { props: cardProps, actions } = props()
    render(SchemaFieldCard, { props: cardProps })
    await fireEvent.click(screen.getByRole('button', { name: 'Subir' }))
    await fireEvent.click(screen.getByRole('button', { name: 'Bajar' }))
    await fireEvent.click(screen.getByRole('button', { name: 'Insertar campo debajo' }))
    await fireEvent.click(screen.getByRole('button', { name: 'Duplicar' }))
    await fireEvent.click(screen.getByRole('button', { name: 'Eliminar campo' }))
    expect(actions.onmoveup).toHaveBeenCalledTimes(1)
    expect(actions.onmovedown).toHaveBeenCalledTimes(1)
    expect(actions.oninsertbelow).toHaveBeenCalledTimes(1)
    expect(actions.onduplicate).toHaveBeenCalledTimes(1)
    expect(actions.onremove).toHaveBeenCalledTimes(1)
  })

  it('ofrece un asa de arrastre con etiqueta y reenvía los eventos de DnD', async () => {
    const { props: cardProps, actions } = props()
    render(SchemaFieldCard, { props: cardProps })
    const handle = screen.getByRole('button', { name: 'Arrastrar para reordenar' })
    expect(handle).toHaveAttribute('draggable', 'true')
    // The app tooltip layer traces itself as `data-tooltip` for tests.
    expect(handle).toHaveAttribute('data-tooltip', 'Arrastrar para reordenar')
    const dataTransfer = { setData: vi.fn(), effectAllowed: '' }
    await fireEvent.dragStart(handle, { dataTransfer })
    expect(actions.onfielddragstart).toHaveBeenCalledTimes(1)
  })

  it('marca el objetivo del arrastre con una clase visible', () => {
    const { props: cardProps } = props({ dropTarget: true, dropPosition: 'after' })
    const { container } = render(SchemaFieldCard, { props: cardProps })
    const card = container.querySelector('[data-field-key="field-1"]')
    expect(card?.classList.contains('schema-field-card--drop-target')).toBe(true)
    expect(card?.classList.contains('schema-field-card--drop-after')).toBe(true)
  })

  it('muestra los valores permitidos solo en campos de texto', () => {
    const text = props({ field: field({ type: 'text' }) })
    render(SchemaFieldCard, { props: text.props })
    expect(
      screen.getByRole('textbox', { name: 'Valores permitidos (separados por comas)' })
    ).toBeInTheDocument()
    cleanup()

    const numeric = props({ field: field({ type: 'number' }) })
    render(SchemaFieldCard, { props: numeric.props })
    expect(
      screen.queryByRole('textbox', { name: 'Valores permitidos (separados por comas)' })
    ).not.toBeInTheDocument()
  })
})
