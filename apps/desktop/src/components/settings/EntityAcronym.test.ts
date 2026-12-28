/** Proposing the full name of an acronym: its row, its evidence and its review. */
import { fireEvent, render, screen, waitFor, within } from '@testing-library/svelte'
import { createRawSnippet } from 'svelte'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import {
  acronymPairs,
  scoreAcronymPairs,
  type AcronymCandidate,
  type OrganizationEvidence,
} from '$lib/entity-acronym'
import { emptyAuthorityState } from '$lib/entity-authorities'
import type { SuggestionRow } from '$lib/entity-suggestion-list'
import type { TypedSuggestions } from '$lib/entity-typed-suggestions.svelte'
import { locale } from '$lib/i18n'
import { acronymRows } from '$lib/organization-acronym-rows'
import EntityAcronym from './EntityAcronym.svelte'
import EntityGroupMerge from './EntityGroupMerge.svelte'
import EntitySuggestions from './EntitySuggestions.svelte'

const mocks = vi.hoisted(() => ({ distinct: vi.fn() }))

vi.mock('$lib/settings', async (importOriginal) => ({
  ...(await importOriginal<typeof import('$lib/settings')>()),
  settingsGet: async () => null,
}))
vi.mock('$lib/db', () => ({
  getStore: () => ({
    entityAliases: { list: async () => [] },
    entities: { listDistinctValues: mocks.distinct },
  }),
}))

const CGT = 'Confederación General del Trabajo'
const PLAIN = 'Confederacion General del Trabajo'
const RIVAL = 'Comisión Gremial Textil'
const OTHER = 'Unión Industrial Argentina'

const VALUES = [
  { value: 'CGT', mentions: 277 },
  { value: 'C.G.T', mentions: 538 },
  { value: CGT, mentions: 132 },
  { value: PLAIN, mentions: 12 },
]

type Period = { from: number; to: number }

/** The proposals the matcher makes of these names with this evidence. */
function candidates(
  values = VALUES,
  evidence: OrganizationEvidence = { documents: 2, neighbors: 0 },
  periods: Record<string, Period> = {}
): AcronymCandidate[] {
  const authorities = Object.entries(periods).map(([name, activity]) => ({
    id: name,
    name,
    activity,
  }))
  const pairs = acronymPairs({
    values,
    aliases: [],
    state: { ...emptyAuthorityState(), authorities },
  })
  return scoreAcronymPairs(pairs, new Map(pairs.map(({ key }) => [key, evidence])))
}

const withRival = () => candidates([...VALUES, { value: RIVAL, mentions: 3 }])

beforeEach(() => {
  locale.set('en')
  mocks.distinct
    .mockReset()
    .mockImplementation(async ({ types }: { types: string[] }) =>
      types.includes('organization') ? [...VALUES, { value: OTHER, mentions: 9 }] : []
    )
})

describe('acronymRows', () => {
  it('makes one row per proposal, with its real names and mentions', () => {
    const [candidate] = candidates()
    const [row, ...more] = acronymRows([candidate!])
    expect(more).toEqual([])
    expect(row).toMatchObject({
      kind: 'organization',
      canonical: CGT,
      variants: 3,
      mentions: 959,
      weight: 959,
      toReview: 0,
    })
    expect(row!.acronym).toBe(candidate)
    expect([...row!.names].sort()).toEqual(['C.G.T', 'CGT', PLAIN, CGT].sort())
    for (const name of ['C.G.T', 'CGT', PLAIN]) expect(row!.preview).toContain(name)
  })

  it('finds the acronym by its letters, though it is only written with periods', () => {
    const [row] = acronymRows(candidates(VALUES.filter(({ value }) => value !== 'CGT')))
    expect(row!.names).toContain('CGT')
    // Only for the search: it is not one of the names to merge.
    expect(row!.variants).toBe(2)
  })

  it('keeps keys apart from each other and from the groups of the type', () => {
    const rows = acronymRows(withRival())
    expect(rows).toHaveLength(2)
    expect(new Set(rows.map(({ key }) => key)).size).toBe(2)
    for (const { key } of rows) expect(key).toMatch(/^acronym\n/)
    // Another meaning is something to settle first.
    expect(rows.map(({ toReview }) => toReview)).toEqual([1, 1])
  })

  it('has no rows without proposals', () => {
    expect(acronymRows([])).toEqual([])
  })
})

describe('EntityAcronym', () => {
  function show(candidate: AcronymCandidate, busy = false) {
    const onreview = vi.fn()
    const ondiscard = vi.fn()
    render(EntityAcronym, { candidate, busy, onreview, ondiscard })
    return { onreview, ondiscard }
  }
  const factor = (name: string) => screen.getByTestId(`entity-acronym-factor-${name}`)
  const textOf = (name: string) => factor(name).textContent!.replace(/\s+/g, ' ').trim()

  it('shows the guidance and what each factor counted and added', () => {
    show(candidates(VALUES, { documents: 2, neighbors: 1 })[0]!)
    expect(screen.getByRole('group', { name: `CGT · ${CGT}` })).toBeVisible()
    expect(screen.getByText(/not a probability.*nothing is merged automatically/)).toBeVisible()
    expect(textOf('initials')).toBe('Matching initials: 3 +30')
    expect(textOf('documents')).toBe('Shared documents: 2 +23')
    expect(textOf('relations')).toBe('Related entities in common: 1 +10')
    expect(screen.queryByTestId('entity-acronym-factor-competition')).toBeNull()
    expect(screen.queryByText(/may also stand for/)).toBeNull()
    expect(screen.queryByText(/Both are reference names/)).toBeNull()
  })

  it('leaves unknown periods neutral, without points', () => {
    show(candidates()[0]!)
    expect(textOf('chronology')).toBe('No periods to compare')
    expect(factor('chronology')).toHaveAttribute('data-effect', 'unknown')
  })

  it('counts periods that meet, and warns when both are reference names', () => {
    const periods = { CGT: { from: 1930, to: 1990 }, [CGT]: { from: 1940, to: 2000 } }
    show(candidates(VALUES, undefined, periods)[0]!)
    expect(textOf('chronology')).toBe('Compatible periods +10')
    expect(screen.getByText(/Both are reference names/)).toBeVisible()
  })

  it('names the other meanings and what they take away', () => {
    show(withRival().find(({ expansion }) => expansion === CGT)!)
    expect(textOf('competition')).toBe('Other possible meanings: 1 -15')
    expect(factor('competition')).toHaveAttribute('data-effect', 'against')
    expect(screen.getByText(`It may also stand for: ${RIVAL}`)).toBeVisible()
  })

  it('reviews or discards only when asked to', async () => {
    const { onreview, ondiscard } = show(candidates()[0]!)
    expect(onreview).not.toHaveBeenCalled()
    await fireEvent.click(screen.getByRole('button', { name: 'Review merge' }))
    expect(onreview).toHaveBeenCalledOnce()
    expect(ondiscard).not.toHaveBeenCalled()
    await fireEvent.click(screen.getByRole('button', { name: 'Dismiss match' }))
    expect(ondiscard).toHaveBeenCalledOnce()
    expect(onreview).toHaveBeenCalledOnce()
  })

  it('offers nothing while something is being saved', () => {
    show(candidates()[0]!, true)
    for (const button of screen.getAllByRole('button')) expect(button).toBeDisabled()
  })
})

describe('Acronyms among the suggestions', () => {
  it('shows the badge and the score of a proposal, and of no other group', async () => {
    const [proposal] = acronymRows(candidates())
    const plain: SuggestionRow = {
      key: 'organization\nY.P.F.',
      kind: 'organization',
      canonical: 'Y.P.F.',
      names: ['Y.P.F.', 'YPF'],
      preview: 'YPF',
      variants: 1,
      mentions: 41,
      toReview: 0,
      weight: 41,
    }
    render(EntitySuggestions, {
      sources: [
        {
          kind: 'organization',
          rows: [proposal!, plain],
          pending: false,
          failures: [],
          notices: [],
        },
      ],
      chosen: 'all',
      error: null,
      retryDisabled: false,
      onretry: vi.fn(),
      isOpen: () => false,
      setOpen: vi.fn(),
      details: createRawSnippet(() => ({ render: () => '<p></p>' })),
    })
    const [first, second] = screen.getAllByTestId(/^entity-alias-suggestion-\d+$/)
    expect(within(first!).getByText('Possible acronym')).toBeVisible()
    expect(within(first!).getByText(`Score: ${proposal!.acronym.score}/100`)).toBeVisible()
    expect(second).toHaveTextContent('Y.P.F.')
    expect(second).not.toHaveTextContent(/Possible acronym|Score/)
  })
})

describe('Reviewing an acronym in the merge dialog', () => {
  async function open(related?: readonly string[]) {
    const mergeGroups = vi.fn()
    render(EntityGroupMerge, {
      kind: 'organization',
      start: CGT,
      ...(related && { related }),
      typed: { mergeGroups } as unknown as TypedSuggestions,
      busy: false,
      onclose: vi.fn(),
    })
    const selected = await screen.findByRole('region', { name: 'Selected groups' })
    await waitFor(() => expect(within(selected).queryAllByRole('listitem')).not.toHaveLength(0))
    return { mergeGroups, chosen: () => within(selected).getAllByRole('listitem') }
  }
  const radios = () => screen.getAllByRole<HTMLInputElement>('radio')

  it('starts with every group of the proposal, and decides nothing', async () => {
    const [{ canonical, variants }] = candidates() as [AcronymCandidate]
    const { mergeGroups, chosen } = await open([canonical, ...variants])
    const names = radios().map((radio) => radio.value)
    expect(names.sort()).toEqual(['C.G.T', 'CGT', PLAIN, CGT].sort())
    expect(chosen().length).toBeGreaterThan(1)
    expect(radios().some(({ checked }) => checked)).toBe(false)
    expect(screen.getByRole('button', { name: 'Merge variants' })).toBeDisabled()
    expect(mergeGroups).not.toHaveBeenCalled()

    // What was brought in can be taken out like any other group.
    await fireEvent.click(screen.getByRole('button', { name: `Remove ${CGT}` }))
    expect(radios().map(({ value }) => value)).not.toContain(CGT)
  })

  it('starts with one group when nothing is related', async () => {
    const { chosen } = await open()
    expect(chosen()).toHaveLength(1)
    expect(radios().map(({ value }) => value)).not.toContain('CGT')
  })
})
