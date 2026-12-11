/** @vitest-environment jsdom */

import { cleanup, fireEvent, render, screen } from '@testing-library/svelte'
import { readFileSync } from 'node:fs'
import { resolve } from 'node:path'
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
  onreorderstart: Mock<(event: PointerEvent) => void>
  onreordermove: Mock<(event: PointerEvent) => void>
  onreorderend: Mock<(event: PointerEvent) => void>
  onreordercancel: Mock<() => void>
}

function callbacks(): CardCallbacks {
  return {
    onmoveup: vi.fn(),
    onmovedown: vi.fn(),
    oninsertbelow: vi.fn(),
    onduplicate: vi.fn(),
    onremove: vi.fn(),
    onallowedinput: vi.fn(),
    onreorderstart: vi.fn(),
    onreordermove: vi.fn(),
    onreorderend: vi.fn(),
    onreordercancel: vi.fn(),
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

  it('no muestra la línea de cabecera «Campo N:» como texto visible', () => {
    const { props: cardProps } = props({ field: field({ name: 'sujeto' }), index: 0 })
    const { container } = render(SchemaFieldCard, { props: cardProps })
    // El grupo conserva el nombre accesible (posición + nombre)…
    expect(screen.getByRole('group', { name: 'Campo 1: sujeto' })).toBeInTheDocument()
    // …pero ya no hay un encabezado visible redundante con el nombre.
    expect(container.querySelector('.schema-field-card__title')).toBeNull()
    expect(screen.queryByText('Campo 1: sujeto')).not.toBeInTheDocument()
  })

  it('conserva los nombres accesibles de los tres cuadros de texto', () => {
    const { props: cardProps } = props()
    render(SchemaFieldCard, { props: cardProps })
    expect(screen.getByRole('textbox', { name: 'Campo' })).toBeInTheDocument()
    expect(screen.getByRole('textbox', { name: 'Qué es (ayuda al modelo)' })).toBeInTheDocument()
    expect(
      screen.getByRole('textbox', { name: 'Valores permitidos (separados por comas)' })
    ).toBeInTheDocument()
  })

  it('alinea el selector de tipo y las casillas con la misma altura de control', () => {
    const { props: cardProps } = props()
    const { container } = render(SchemaFieldCard, { props: cardProps })
    // Entradas y selector comparten el tamaño compacto (`sm`, 30px por token).
    for (const input of container.querySelectorAll('.input-field')) {
      expect(input.classList.contains('input-field--sm')).toBe(true)
    }
    expect(
      container.querySelector('.select-trigger')?.classList.contains('select-trigger--sm')
    ).toBe(true)
    // Las casillas llevan la clase que fija su altura al mismo token.
    const checks = container.querySelectorAll('.schema-field-card__check')
    expect(checks).toHaveLength(2)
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

  it('el asa reordena con puntero (sin HTML5 DnD) y con el teclado', async () => {
    const { props: cardProps, actions } = props()
    render(SchemaFieldCard, { props: cardProps })
    const handle = screen.getByRole('button', { name: 'Arrastrar para reordenar' })
    // Tauri deja `dragDropEnabled` activo y WebView2 nunca dispara el DnD
    // HTML5: el asa no es arrastrable, solo captura el puntero.
    expect(handle.getAttribute('draggable')).not.toBe('true')
    expect(handle).toHaveAttribute('data-handle', 'true')
    // The app tooltip layer traces itself as `data-tooltip` for tests.
    expect(handle).toHaveAttribute('data-tooltip', 'Arrastrar para reordenar')

    await fireEvent.pointerDown(handle, { clientY: 10 })
    expect(actions.onreorderstart).toHaveBeenCalledTimes(1)
    await fireEvent.pointerMove(handle, { clientY: 60 })
    expect(actions.onreordermove).toHaveBeenCalledTimes(1)
    await fireEvent.pointerUp(handle, { clientY: 60 })
    expect(actions.onreorderend).toHaveBeenCalledTimes(1)

    // El teclado mueve el campo con las mismas acciones de los botones.
    await fireEvent.keyDown(handle, { key: 'ArrowDown' })
    expect(actions.onmovedown).toHaveBeenCalledTimes(1)
    await fireEvent.keyDown(handle, { key: 'ArrowUp' })
    expect(actions.onmoveup).toHaveBeenCalledTimes(1)
    await fireEvent.keyDown(handle, { key: 'Escape' })
    expect(actions.onreordercancel).toHaveBeenCalledTimes(1)
  })

  it('marca el objetivo del arrastre y la tarjeta arrastrada con clases visibles', () => {
    const { props: cardProps } = props({ dropIndicator: 'after' })
    const { container } = render(SchemaFieldCard, { props: cardProps })
    const card = container.querySelector('[data-field-key="field-1"]')
    expect(card?.classList.contains('schema-field-card--drop-target')).toBe(true)
    expect(card?.classList.contains('schema-field-card--drop-after')).toBe(true)

    cleanup()
    const lifted = props({ dragging: true })
    const { container: liftedDom } = render(SchemaFieldCard, { props: lifted.props })
    expect(
      liftedDom
        .querySelector('[data-field-key="field-1"]')
        ?.classList.contains('schema-field-card--dragging')
    ).toBe(true)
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

  it('muestra un ejemplo en el marcador de valores permitidos', () => {
    const { props: cardProps } = props()
    const { container } = render(SchemaFieldCard, { props: cardProps })
    expect(container.querySelector('[data-field="allowed"]')).toHaveAttribute(
      'placeholder',
      'Valores permitidos, p. ej.: huelga, paro, toma'
    )
  })

  it.each([
    [
      'en',
      'Allowed values, e.g.: strike, walkout, takeover',
      'Comma-separated; leave it empty to accept any value',
    ],
    [
      'fr',
      'Valeurs autorisées, p. ex. : grève, débrayage, occupation',
      'Séparés par des virgules ; laissez vide pour accepter toute valeur',
    ],
    [
      'pt',
      'Valores permitidos, p. ex.: greve, paralisação, ocupação',
      'Separados por vírgula; deixe vazio para aceitar qualquer valor',
    ],
  ] as const)(
    'localiza el ejemplo y la ayuda de valores permitidos en %s',
    (lang, placeholder, hint) => {
      locale.set(lang)
      try {
        const { props: cardProps } = props()
        const { container } = render(SchemaFieldCard, { props: cardProps })
        expect(container.querySelector('[data-field="allowed"]')).toHaveAttribute(
          'placeholder',
          placeholder
        )
        expect(container.querySelector('.schema-field-card__allowed')).toHaveAttribute(
          'data-tooltip',
          hint
        )
      } finally {
        locale.set('es')
      }
    }
  )

  it('expone la ayuda de valores permitidos como ayuda emergente', () => {
    const { props: cardProps } = props()
    const { container } = render(SchemaFieldCard, { props: cardProps })
    // The app tooltip layer traces itself as `data-tooltip` for tests.
    expect(container.querySelector('.schema-field-card__allowed')).toHaveAttribute(
      'data-tooltip',
      'Separados por comas; dejalo vacío para aceptar cualquier valor'
    )
  })

  it('no usa la variante tarjeta en las casillas', () => {
    const { props: cardProps } = props()
    const { container } = render(SchemaFieldCard, { props: cardProps })
    const boxes = container.querySelectorAll('.schema-field-card__check .checkbox')
    expect(boxes).toHaveLength(2)
    for (const box of boxes) {
      expect(box.classList.contains('checkbox--card')).toBe(false)
    }
  })

  it('iguala las casillas marcadas y sin marcar con una regla del alcance de la tarjeta', () => {
    // The checked chip (background + border on `:has(input:checked)`) lives
    // in the child Checkbox component, out of reach of the card's scoped CSS
    // without `:global`; the card neutralizes it here so both states share
    // the plain inline look. Never a global component change.
    const cardSource = readFileSync(resolve(import.meta.dirname, 'SchemaFieldCard.svelte'), 'utf-8')
    const selector = '.schema-field-card__check :global(.checkbox:has(input:checked))'
    expect(cardSource).toContain(selector)
    const rule = cardSource.slice(cardSource.indexOf(selector))
    expect(rule.slice(0, rule.indexOf('}'))).toMatch(/background:\s*transparent/)
    expect(rule.slice(0, rule.indexOf('}'))).toMatch(/border-color:\s*transparent/)
  })
})
