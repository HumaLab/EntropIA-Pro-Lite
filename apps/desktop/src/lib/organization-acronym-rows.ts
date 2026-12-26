/**
 * The acronyms with a possible full name, as rows of the suggestions (T3 of
 * `odd/tasks/organization-initials.md`, S1).
 */
import type { AcronymCandidate } from './entity-acronym'
import type { SuggestionRow } from './entity-suggestion-list'

export interface AcronymRow extends SuggestionRow {
  kind: 'organization'
  acronym: AcronymCandidate
}

/** One per proposal, in their order: two full names of one acronym stay apart. */
export function acronymRows(candidates: readonly AcronymCandidate[]): AcronymRow[] {
  return candidates.map((candidate) => {
    const { key, acronym, expansion, canonical, variants, totalMentions, competing } = candidate
    return {
      // The groups of a type start with the type: the same name can be in both.
      key: `acronym\n${key}`,
      kind: 'organization',
      canonical,
      // The letters too: «C.G.T» has to answer «CGT».
      names: [...new Set([acronym, expansion, canonical, ...variants])],
      preview: variants.join(' · '),
      variants: variants.length,
      mentions: totalMentions,
      // Each other meaning is a doubt to settle.
      toReview: competing.length,
      weight: totalMentions,
      acronym: candidate,
    }
  })
}
