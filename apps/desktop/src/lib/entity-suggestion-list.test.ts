import { describe, expect, it } from 'vitest'
import { joinFailures, joinSuggestions, type SuggestionSource } from './entity-suggestion-list'
import type { EntityViewKind } from './entity-typed-ui'

const source = (
  kind: EntityViewKind,
  weights: number[],
  failures: string[] = []
): SuggestionSource<{ key: string; weight: number }> => ({
  kind,
  rows: weights.map((weight, index) => ({ key: `${kind}${index}`, weight })),
  pending: false,
  failures,
  notices: [],
})

const keys = (rows: readonly { key: string }[]) => rows.map(({ key }) => key)

describe('joinSuggestions', () => {
  it('puts the most mentioned group first, and equal ones in the order of the types', () => {
    const sources = [source('person', [5, 2]), source('place', [9, 5]), source('date', [5])]
    expect(keys(joinSuggestions(sources))).toEqual([
      'place0',
      'person0',
      'place1',
      'date0',
      'person1',
    ])
    expect(keys(sources[0]!.rows)).toEqual(['person0', 'person1'])
  })

  it('keeps the order a single type brings', () => {
    expect(keys(joinSuggestions([source('person', [1, 7])]))).toEqual(['person0', 'person1'])
  })
})

describe('joinFailures', () => {
  it('names once a cause several types share', () => {
    expect(
      joinFailures([
        source('person', []),
        source('place', [], ['b']),
        source('date', [], ['a']),
        source('year', [], ['a', 'b']),
      ])
    ).toEqual([
      { error: 'b', kinds: ['place', 'year'] },
      { error: 'a', kinds: ['date', 'year'] },
    ])
  })
})
