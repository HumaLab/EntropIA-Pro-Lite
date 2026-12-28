import { fireEvent, render, screen, waitFor } from '@testing-library/svelte'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import LaboratoryView from './LaboratoryView.svelte'
import { workspace } from '$lib/workspace'
import { batchStore } from '$lib/batch-processing'
import { locale, t } from '$lib/i18n'

const { aliasesListMock } = vi.hoisted(() => ({ aliasesListMock: vi.fn() }))

vi.mock('$lib/db', () => ({
  getStore: () => ({
    entityAliases: { list: aliasesListMock, upsert: vi.fn(), delete: vi.fn() },
    collections: { findAllWithItemCounts: vi.fn().mockResolvedValue([]) },
  }),
  getProcessingInitState: () => ({ summary: null, error: null }),
}))

const nav = () => workspace.activeNavigation

describe('LaboratoryView', () => {
  beforeEach(() => {
    locale.set('es')
    aliasesListMock.mockReset().mockResolvedValue([])
    nav().resetToPath([{ name: 'home' }, { name: 'laboratory' }])
  })

  it('opens on Lotes, with Lotes and Alias as its only tabs', () => {
    render(LaboratoryView)

    expect(
      screen.getByRole('heading', { level: 1, name: t('laboratory.title') })
    ).toBeInTheDocument()
    expect(screen.getByRole('tablist', { name: t('laboratory.tabsAria') })).toBeInTheDocument()
    expect(screen.getAllByRole('tab').map((tab) => tab.textContent?.trim())).toEqual([
      'Lotes',
      'Alias',
    ])
    expect(screen.getByRole('tab', { name: 'Lotes' })).toHaveAttribute('aria-selected', 'true')
    expect(screen.getByRole('heading', { name: 'Procesamiento por lote' })).toBeInTheDocument()
    expect(screen.queryByRole('heading', { name: 'Alias de entidades' })).not.toBeInTheDocument()
  })

  it('shows the Alias tab its route asks for, with the list loaded', async () => {
    render(LaboratoryView, { tab: 'aliases' })

    expect(screen.getByRole('tab', { name: 'Alias' })).toHaveAttribute('aria-selected', 'true')
    expect(screen.getByRole('heading', { name: 'Alias de entidades' })).toBeInTheDocument()
    expect(await screen.findByText(/Todavía no hay alias/)).toBeInTheDocument()
    expect(aliasesListMock).toHaveBeenCalled()
    expect(
      screen.queryByRole('heading', { name: 'Procesamiento por lote' })
    ).not.toBeInTheDocument()
  })

  it('moves the route on a tab click, without adding a history entry', async () => {
    const view = render(LaboratoryView)

    await fireEvent.click(screen.getByRole('tab', { name: 'Alias' }))
    expect(nav().current).toEqual({ name: 'laboratory', tab: 'aliases' })
    // The route decides: the panel follows the prop, not the click.
    expect(screen.getByRole('tab', { name: 'Lotes' })).toHaveAttribute('aria-selected', 'true')

    await view.rerender({ tab: 'aliases' })
    expect(screen.getByRole('tab', { name: 'Alias' })).toHaveAttribute('aria-selected', 'true')
    await fireEvent.click(screen.getByRole('tab', { name: 'Lotes' }))
    expect(nav().current).toEqual({ name: 'laboratory', tab: 'batch' })

    nav().back()
    expect(nav().current).toEqual({ name: 'home' })
  })

  it('starts a newly shown tab from the top of the pane', async () => {
    const pane = document.createElement('div')
    pane.className = 'work-pane__body'
    document.body.append(pane)
    const view = render(LaboratoryView, { target: pane, props: {} })
    pane.scrollTop = 300

    await view.rerender({ tab: 'aliases' })

    expect(pane.scrollTop).toBe(0)
    view.unmount()
    pane.remove()
  })

  // One click on the batch shortcut must not pin later visits to that batch.
  it('hands a requested batch to Lotes once', async () => {
    batchStore.requestFocus('batch-1')
    const first = render(LaboratoryView)
    await waitFor(() =>
      expect(screen.getByRole('heading', { name: 'Procesamiento por lote' })).toBeInTheDocument()
    )
    first.unmount()

    const later = vi.fn()
    batchStore.subscribeFocus(later)()
    expect(later).not.toHaveBeenCalled()
  })
})
