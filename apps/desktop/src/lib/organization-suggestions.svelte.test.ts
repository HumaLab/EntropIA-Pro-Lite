import { flushSync, tick } from 'svelte'
import { afterEach, expect, it, vi } from 'vitest'
import { emptyAuthorityState } from './entity-authorities'
import { organizationSuggestions } from './organization-suggestions.svelte'

const load = vi.hoisted(() => vi.fn())
vi.mock('./entity-organization-context', () => ({ loadOrganizationAcronyms: load }))
let destroy: () => void
function mount(values: string[], saved: { alias: string; canonical: string }[] = []) {
  let names = $state.raw(values)
  const references = emptyAuthorityState()
  const triples = vi.fn(async () => [])
  let source!: ReturnType<typeof organizationSuggestions>
  destroy = $effect.root(() => {
    source = organizationSuggestions(
      () => saved,
      () => references,
      () => names.map((value) => ({ value, mentions: 1 }))
    )
    source.start(triples)
  })
  flushSync()
  return {
    source,
    triples,
    replace(next: string[]) {
      flushSync(() => {
        names = next
      })
    },
  }
}
afterEach(() => {
  destroy()
  load.mockReset()
})

it.each([
  { values: ['A.E.', 'Agua y Energía'], saved: [] },
  {
    values: ['C.G.T. Argentina', 'Confederación General del Trabajo'],
    saved: [{ alias: 'C.G.T. Argentina', canonical: 'CGT' }],
  },
])('checks a possible expansion even in a small archive: $values', ({ values, saved }) => {
  load.mockResolvedValue([])
  const { triples } = mount(values, saved)
  expect(load).toHaveBeenCalledWith(expect.objectContaining({ loadTriples: triples }))
})

it('does not hide the other open groups while refreshing the evidence', async () => {
  load.mockResolvedValueOnce([]).mockReturnValueOnce(new Promise(() => {}))
  const { source, replace } = mount(['CGT', 'Confederación General del Trabajo'])
  await tick()
  expect(source.source.pending).toBe(false)
  replace(['C.G.T.', 'Confederación General del Trabajo'])
  expect(load).toHaveBeenCalledTimes(2)
  expect(source.source.pending).toBe(false)
})

it('does not keep the initial reader when no lookup was possible at first', () => {
  load.mockResolvedValue([])
  const { replace } = mount(['CGT'])
  expect(load).not.toHaveBeenCalled()
  replace(['CGT', 'Confederación General del Trabajo'])
  expect(load).toHaveBeenCalledWith(expect.objectContaining({ loadTriples: undefined }))
})
