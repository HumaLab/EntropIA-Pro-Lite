/**
 * The suggestions of every type as one list (T7 of
 * `odd/tasks/laboratory-navigation.md`, S5). Each type brings its groups ready
 * to show, and fails on its own.
 */
import type { EntityViewKind } from './entity-typed-ui'

/** What the list shows of a group; opening it is up to whoever brought it. */
export interface SuggestionRow {
  /** Unique across types: two of them can suggest the same name. */
  key: string
  kind: EntityViewKind
  canonical: string
  /** Every name of the group, for the search. */
  names: readonly string[]
  /** Names a closed group shows. */
  preview: string
  variants: number
  mentions: number
  /** Matters to settle before the whole group can be merged. */
  toReview: number
  /** Mentions of the group as it was suggested, which decide its place. */
  weight: number
}

export interface SuggestionNotice {
  message: string
  /** Something of the owner's could not be read, not just an aid. */
  alert: boolean
}

export interface SuggestionSource<T> {
  kind: EntityViewKind
  rows: readonly T[]
  /** It was neither read nor failed yet. */
  pending: boolean
  /** Why its suggestions are missing. */
  failures: readonly string[]
  /** What its suggestions could not take into account. */
  notices: readonly SuggestionNotice[]
}

/** Most mentioned first, as each type sorts its own; ties keep the order of the types. */
export function joinSuggestions<T extends { weight: number }>(
  sources: readonly SuggestionSource<T>[]
): readonly T[] {
  // One type keeps exactly the order it brings.
  if (sources.length === 1) return sources[0]!.rows
  return sources.flatMap(({ rows }) => rows).sort((a, b) => b.weight - a.weight)
}

/** Each cause once, with the types it affects: all dates and times share one read. */
export function joinFailures(
  sources: readonly SuggestionSource<unknown>[]
): { error: string; kinds: EntityViewKind[] }[] {
  const byError = new Map<string, EntityViewKind[]>()
  for (const { kind, failures } of sources) {
    for (const error of failures) byError.set(error, [...(byError.get(error) ?? []), kind])
  }
  return [...byError].map(([error, kinds]) => ({ error, kinds }))
}
