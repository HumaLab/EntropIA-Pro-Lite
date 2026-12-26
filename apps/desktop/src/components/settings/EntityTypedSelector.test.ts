import { fireEvent, render, screen } from '@testing-library/svelte'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { locale } from '$lib/i18n'
import EntityTypedSelector from './EntityTypedSelector.svelte'

beforeEach(() => locale.set('es'))

const labels = () => screen.getAllByRole('tab').map((tab) => tab.textContent?.trim())

describe('EntityTypedSelector', () => {
  it('offers people and the seven other kinds, and marks the current one', () => {
    render(EntityTypedSelector, { kind: 'place', onchange: vi.fn() })
    expect(screen.getByRole('tablist', { name: 'Tipo de entidad' })).toBeInTheDocument()
    expect(labels()).toEqual([
      'Personas',
      'Lugares',
      'Organizaciones',
      'Fechas',
      'Años',
      'Meses',
      'Días',
      'Horas',
    ])
    expect(screen.getByRole('tab', { selected: true })).toHaveTextContent('Lugares')
  })

  it.each([
    ['en', 'People', 'Times'],
    ['fr', 'Personnes', 'Heures'],
    ['pt', 'Pessoas', 'Horas'],
  ] as const)('is translated to %s', (language, first, last) => {
    locale.set(language)
    render(EntityTypedSelector, { kind: 'person', onchange: vi.fn() })
    expect(labels().at(0)).toBe(first)
    expect(labels().at(-1)).toBe(last)
  })

  it('reports another kind, but not the current one', async () => {
    const onchange = vi.fn()
    render(EntityTypedSelector, { kind: 'person', onchange })
    await fireEvent.click(screen.getByRole('tab', { name: 'Personas' }))
    expect(onchange).not.toHaveBeenCalled()
    await fireEvent.click(screen.getByRole('tab', { name: 'Horas' }))
    expect(onchange).toHaveBeenCalledExactlyOnceWith('time')
  })

  it('disables every kind', () => {
    render(EntityTypedSelector, { kind: 'person', onchange: vi.fn(), disabled: true })
    for (const tab of screen.getAllByRole('tab')) expect(tab).toBeDisabled()
  })
})
