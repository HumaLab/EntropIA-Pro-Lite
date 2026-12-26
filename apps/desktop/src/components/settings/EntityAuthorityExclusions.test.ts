import { fireEvent, render, screen, waitFor } from '@testing-library/svelte'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import {
  emptyAuthorityState,
  excludeGroup,
  excludePair,
  type AuthorityState,
  type PairExclusion,
} from '$lib/entity-authorities'
import { locale } from '$lib/i18n'
import EntityAuthorityExclusions from './EntityAuthorityExclusions.svelte'

beforeEach(() => locale.set('en'))

/** Renders the block over a state its parent keeps, as the tab does. */
function open(exclusions: PairExclusion[]) {
  let state: AuthorityState = { ...emptyAuthorityState(), exclusions }
  const apply = vi.fn(async (change: (state: AuthorityState) => AuthorityState) => {
    state = change(state)
    await view.rerender({ exclusions: state.exclusions })
  })
  const view = render(EntityAuthorityExclusions, { exclusions, apply })
  return { apply, saved: () => state.exclusions }
}

function groupAndPair(): PairExclusion[] {
  const group = excludeGroup(emptyAuthorityState(), ['Ana', 'Anna', 'Hanna'])
  return excludePair(group.state, 'Ana', 'Anna').exclusions
}

/** `count` pairs discarded one by one. */
function pairs(count: number): PairExclusion[] {
  let state = emptyAuthorityState()
  for (let i = 0; i < count; i++) state = excludePair(state, `Name ${i}`, `Other ${i}`)
  return state.exclusions
}

const click = (name: string | RegExp) => fireEvent.click(screen.getByRole('button', { name }))

describe('EntityAuthorityExclusions', () => {
  it('labels each category with its own heading when the people panel stays mounted', () => {
    open([])
    open([])
    const panels = screen.getAllByRole('region', { name: 'Discarded matches' })
    expect(panels).toHaveLength(2)
    for (const panel of panels) {
      const id = panel.getAttribute('aria-labelledby')!
      expect(document.getElementById(id)).toBe(panel.querySelector('h2'))
    }
  })

  it('is a titled block that says when it is empty, without controls', () => {
    open([])
    expect(screen.getByRole('region', { name: 'Discarded matches' })).toHaveTextContent(
      'There are no discarded matches.'
    )
    expect(screen.queryByRole('searchbox')).not.toBeInTheDocument()
  })

  it('restores a whole group without touching the pair discarded on its own', async () => {
    const { apply, saved } = open(groupAndPair())
    await click('Suggest again: Ana · Anna · Hanna')
    await waitFor(() => expect(apply).toHaveBeenCalledOnce())
    expect(saved()).toEqual([{ a: 'Ana', b: 'Anna' }])
  })

  it('restores a pair and shows what is left of a group that held it', async () => {
    const { saved } = open(groupAndPair())
    await click('Suggest again: Ana ≠ Anna')
    expect(await screen.findByText('Ana ≠ Hanna, Anna ≠ Hanna')).toBeInTheDocument()
    expect(saved()).toHaveLength(2)
  })

  it('reports a failed restore and keeps the record', async () => {
    const { apply } = open(pairs(1))
    apply.mockRejectedValue(new Error('disk full'))
    await click('Suggest again: Name 0 ≠ Other 0')
    expect(await screen.findByRole('alert')).toHaveTextContent('disk full')
    expect(screen.getByText('Name 0 ≠ Other 0')).toBeInTheDocument()
  })

  it('goes back a page once the last record of the last page is restored', async () => {
    open(pairs(11))
    expect(screen.getAllByRole('listitem')).toHaveLength(10)
    await click(/^Next page/)
    expect(screen.getAllByRole('listitem')).toHaveLength(1)
    await click(/^Suggest again/)
    await waitFor(() => expect(screen.getAllByRole('listitem')).toHaveLength(10))
  })

  it('searches the names and tells groups from pairs', async () => {
    open([...groupAndPair(), ...pairs(2)])
    await fireEvent.input(screen.getByRole('searchbox'), { target: { value: 'hanna' } })
    expect(screen.getAllByRole('listitem')).toHaveLength(1)
    await fireEvent.input(screen.getByRole('searchbox'), { target: { value: '' } })
    await click(/^Filter /)
    await fireEvent.click(screen.getByRole('menuitemradio', { name: 'Pairs' }))
    expect(screen.getAllByRole('listitem')).toHaveLength(3)
    expect(screen.queryByText('Ana · Anna · Hanna')).not.toBeInTheDocument()
  })
})
