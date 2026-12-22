import { fireEvent, render, screen, waitFor } from '@testing-library/svelte'
import { beforeEach, expect, it, vi } from 'vitest'
import CollectionAnalysisPanel from './CollectionAnalysisPanel.svelte'

const findText = vi.hoisted(() => vi.fn().mockResolvedValue([]))
vi.mock('$lib/db', () => ({
  getStore: () => ({
    extractions: { findTextByCollection: findText },
    transcriptions: { findTextByCollection: findText },
  }),
}))
vi.mock('../components/RelationGraph3D.svelte', () => ({ default: () => {} }))

const prefetch = vi.hoisted(() => vi.fn())
vi.mock('$lib/graph-passages', () => ({ prefetchGraphPassages: prefetch }))
const prefetchAliases = vi.hoisted(() => vi.fn(() => Promise.resolve()))
vi.mock('$lib/graph-alias-prefetch', () => ({ prefetchGraphAliases: prefetchAliases }))
const loadRenderer = vi.hoisted(() => vi.fn(() => Promise.resolve({})))
vi.mock('$lib/graph-renderer', () => ({ loadGraphRenderer: loadRenderer }))

beforeEach(() => {
  vi.clearAllMocks()
})

it('starts the graph read after text queries without holding up the cloud', async () => {
  let finish!: (rows: unknown[]) => void
  findText.mockReturnValueOnce(
    new Promise((resolve) => {
      finish = resolve
    })
  )
  prefetch.mockReturnValueOnce(new Promise<void>(() => {}))
  render(CollectionAnalysisPanel, { collectionId: 'text', refreshToken: 0 })
  await waitFor(() => expect(findText).toHaveBeenCalledTimes(2))
  expect(prefetch).not.toHaveBeenCalled()
  expect(loadRenderer).not.toHaveBeenCalled()
  finish([{ assetId: 'file', textContent: 'fábrica fábrica', createdAt: 1 }])
  await screen.findAllByText('fábrica')
  expect(prefetch).toHaveBeenCalledExactlyOnceWith('text')
  expect(loadRenderer).toHaveBeenCalledOnce()
})

it('does not prefetch after an early visit to the graph while texts are pending', async () => {
  let finish!: (rows: unknown[]) => void
  findText.mockReturnValueOnce(
    new Promise((resolve) => {
      finish = resolve
    })
  )
  render(CollectionAnalysisPanel, { collectionId: 'early', refreshToken: 0 })
  await waitFor(() => expect(findText).toHaveBeenCalledTimes(2))
  await fireEvent.click(screen.getByRole('tab', { name: 'Relaciones 3D' }))
  await fireEvent.click(screen.getByRole('tab', { name: 'Visualización' }))
  finish([{ assetId: 'file', textContent: 'huelga', createdAt: 1 }])
  await screen.findAllByText('huelga')
  expect(prefetchAliases).not.toHaveBeenCalled()
  expect(prefetch).not.toHaveBeenCalled()
  expect(loadRenderer).not.toHaveBeenCalled()
})

it('does not start speculative work after the panel closes', async () => {
  let finish!: (rows: unknown[]) => void
  findText.mockReturnValueOnce(
    new Promise((resolve) => {
      finish = resolve
    })
  )
  const panel = render(CollectionAnalysisPanel, { collectionId: 'closed', refreshToken: 0 })
  await waitFor(() => expect(findText).toHaveBeenCalledTimes(2))
  panel.unmount()
  finish([])
  await Promise.resolve()
  await Promise.resolve()
  expect(prefetchAliases).not.toHaveBeenCalled()
  expect(prefetch).not.toHaveBeenCalled()
  expect(loadRenderer).not.toHaveBeenCalled()
})

it('ignores a failed speculative renderer load', async () => {
  loadRenderer.mockReturnValueOnce(Promise.reject(new Error('chunk')))
  render(CollectionAnalysisPanel, { collectionId: 'chunk', refreshToken: 0 })
  await waitFor(() => expect(loadRenderer).toHaveBeenCalledOnce())
  expect(screen.queryByRole('alert')).toBeNull()
})

it('restores the graph without reading the corpus until the text tab opens', async () => {
  render(CollectionAnalysisPanel, {
    collectionId: 'collection',
    refreshToken: 0,
    restore: { tab: 'graph', graph: null },
  })
  expect(await screen.findByRole('tab', { name: 'Relaciones 3D' })).toHaveAttribute(
    'aria-selected',
    'true'
  )
  expect(findText).not.toHaveBeenCalled()
  expect(prefetch).not.toHaveBeenCalled()
  await fireEvent.click(screen.getByRole('tab', { name: 'Visualización' }))
  await waitFor(() => expect(findText).toHaveBeenCalledTimes(2))
  await fireEvent.click(screen.getByRole('tab', { name: 'Relaciones 3D' }))
  await fireEvent.click(screen.getByRole('tab', { name: 'Visualización' }))
  expect(findText).toHaveBeenCalledTimes(2)
  expect(prefetch).not.toHaveBeenCalled()
})

it('reads the aliases before the passages, which would hold the shared connection', async () => {
  let finish!: () => void
  prefetchAliases.mockReturnValueOnce(
    new Promise<void>((resolve) => {
      finish = resolve
    })
  )
  findText.mockResolvedValueOnce([{ assetId: 'file', textContent: 'taller', createdAt: 1 }])
  render(CollectionAnalysisPanel, { collectionId: 'ordered', refreshToken: 0 })
  // The cloud and the renderer do not wait for the aliases.
  await screen.findAllByText('taller')
  expect(prefetchAliases).toHaveBeenCalledExactlyOnceWith('ordered')
  expect(loadRenderer).toHaveBeenCalledOnce()
  expect(prefetch).not.toHaveBeenCalled()
  finish()
  await waitFor(() => expect(prefetch).toHaveBeenCalledExactlyOnceWith('ordered'))
})

it.each(['visited', 'closed'] as const)(
  'skips the passages if the graph is %s during the alias read',
  async (change) => {
    let finish!: () => void
    prefetchAliases.mockReturnValueOnce(
      new Promise<void>((resolve) => {
        finish = resolve
      })
    )
    const panel = render(CollectionAnalysisPanel, {
      collectionId: `aliases-${change}`,
      refreshToken: 0,
    })
    await waitFor(() => expect(prefetchAliases).toHaveBeenCalledOnce())
    if (change === 'visited')
      await fireEvent.click(screen.getByRole('tab', { name: 'Relaciones 3D' }))
    else panel.unmount()
    finish()
    await new Promise((resolve) => setTimeout(resolve))
    expect(prefetch).not.toHaveBeenCalled()
  }
)

it.each([{ collectionId: 'switch-b' }, { refreshToken: 1 }])(
  'starts only the current passages read after %j during the alias read',
  async (change) => {
    let finish!: () => void
    prefetchAliases.mockReturnValueOnce(
      new Promise<void>((resolve) => {
        finish = resolve
      })
    )
    const panel = render(CollectionAnalysisPanel, { collectionId: 'switch-a', refreshToken: 0 })
    await waitFor(() => expect(prefetchAliases).toHaveBeenCalledOnce())
    await panel.rerender(change)
    const current = change.collectionId ?? 'switch-a'
    await waitFor(() => expect(prefetch).toHaveBeenCalledExactlyOnceWith(current))
    finish()
    await new Promise((resolve) => setTimeout(resolve))
    expect(prefetch).toHaveBeenCalledExactlyOnceWith(current)
  }
)
