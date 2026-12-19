import { fireEvent, render, screen, waitFor } from '@testing-library/svelte'
import { expect, it, vi } from 'vitest'
import CollectionAnalysisPanel from './CollectionAnalysisPanel.svelte'

const findText = vi.hoisted(() => vi.fn().mockResolvedValue([]))
vi.mock('$lib/db', () => ({
  getStore: () => ({
    extractions: { findTextByCollection: findText },
    transcriptions: { findTextByCollection: findText },
  }),
}))
vi.mock('../components/RelationGraph3D.svelte', () => ({ default: () => {} }))

it('restores the graph without reading the corpus until the text tab opens', async () => {
  render(CollectionAnalysisPanel, {
    collectionId: 'collection', refreshToken: 0, restore: { tab: 'graph', graph: null },
  })
  expect(await screen.findByRole('tab', { name: 'Relaciones 3D' })).toHaveAttribute('aria-selected', 'true')
  expect(findText).not.toHaveBeenCalled()
  await fireEvent.click(screen.getByRole('tab', { name: 'Visualización' }))
  await waitFor(() => expect(findText).toHaveBeenCalledTimes(2))
  await fireEvent.click(screen.getByRole('tab', { name: 'Relaciones 3D' }))
  await fireEvent.click(screen.getByRole('tab', { name: 'Visualización' }))
  expect(findText).toHaveBeenCalledTimes(2)
})
