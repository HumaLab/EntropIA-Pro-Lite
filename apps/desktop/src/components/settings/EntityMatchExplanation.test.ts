import { render, screen, within } from '@testing-library/svelte'
import { beforeEach, describe, expect, it } from 'vitest'
import { DEFAULT_MATCH_SETTINGS, scoreMatch, type MatchProfile } from '$lib/entity-match-score'
import { formatNumber, locale } from '$lib/i18n'
import EntityMatchExplanation from './EntityMatchExplanation.svelte'

beforeEach(() => locale.set('en'))

function explain(a: MatchProfile, b: MatchProfile, settings = DEFAULT_MATCH_SETTINGS) {
  const result = scoreMatch(a, b, settings)
  render(EntityMatchExplanation, { result })
  return result
}

const factor = (name: string) => within(screen.getByTestId(`entity-match-factor-${name}`))

describe('EntityMatchExplanation', () => {
  it('shows the points of each factor, for and against, and what is missing', () => {
    const result = explain(
      { name: 'Juan Crossitto', documents: ['d1'], places: ['Rosario'] },
      { name: 'Juan Crosito', documents: ['d1'], places: ['Santa Fe'] }
    )
    const points = (name: string) =>
      formatNumber(result.factors.find((entry) => entry.factor === name)!.contribution, {
        maximumFractionDigits: 1,
        signDisplay: 'exceptZero',
      })

    expect(screen.getByText(`Score ${Math.round(result.score)} of 100`)).toBeInTheDocument()
    expect(
      screen.getByText(`Evidence available: ${Math.round(result.coverage * 100)}%`)
    ).toBeInTheDocument()
    expect(factor('name').getByText('In favour')).toBeInTheDocument()
    expect(factor('name').getByText(points('name'))).toBeInTheDocument()
    expect(factor('documents').getByText('In favour')).toBeInTheDocument()
    expect(factor('places').getByText('Against')).toBeInTheDocument()
    expect(factor('places').getByText(points('places'))).toBeInTheDocument()
    for (const missing of ['relations', 'time']) {
      expect(factor(missing).getByText('No data')).toBeInTheDocument()
      expect(factor(missing).queryByText('0')).not.toBeInTheDocument()
    }
    expect(screen.getByText('Missing data does not count against the match.')).toBeInTheDocument()
    expect(screen.queryByRole('alert')).not.toBeInTheDocument()
  })

  it('explains a blocking gap between periods as a veto', () => {
    explain(
      { name: 'Juan Pérez', activity: { from: 1850, to: 1850 } },
      { name: 'Juan Pérez', activity: { from: 2002, to: 2002 } }
    )
    expect(screen.getByText('Score 0 of 100')).toBeInTheDocument()
    expect(
      screen.getByText(
        'Ruled out: their known activity is 152 years apart. This blocks the match whatever the other factors say.'
      )
    ).toBeInTheDocument()
    expect(factor('time').getByText('Blocks the match')).toBeInTheDocument()
    expect(factor('name').getByText('Not counted')).toBeInTheDocument()
  })

  it('says when the names contradict each other', () => {
    const result = explain({ name: 'Mario Pérez' }, { name: 'María Pérez' })
    expect(result.contradictory).toBe(true)
    expect(
      screen.getByText('The names point to different people, so shared context adds nothing.')
    ).toBeInTheDocument()
  })

  it('says when the score is below the configured minimum', () => {
    explain(
      { name: 'Juan Crossitto' },
      { name: 'Juan Crosito' },
      { ...DEFAULT_MATCH_SETTINGS, minScore: 100 }
    )
    expect(screen.getByText('Below the minimum score you set.')).toBeInTheDocument()
  })
})
