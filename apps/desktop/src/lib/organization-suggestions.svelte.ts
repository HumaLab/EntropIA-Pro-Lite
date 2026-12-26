import type { AcronymCandidate, AcronymInput } from './entity-acronym'
import { excludePair, type AuthorityState } from './entity-authorities'
import {
  loadOrganizationAcronyms,
  type OrganizationContextOptions,
} from './entity-organization-context'
import type { SuggestionSource } from './entity-suggestion-list'
import { t } from './i18n'
import { acronymRows, type AcronymRow } from './organization-acronym-rows'

/** Reject the expansion, not the spelling variants within either side. */
export function rejectExpansion(
  state: AuthorityState,
  candidate: AcronymCandidate
): AuthorityState {
  const short = candidate.shortForms
  const full = [candidate.canonical, ...candidate.variants].filter((name) => !short.includes(name))
  let next = state
  for (const a of short) for (const b of full) next = excludePair(next, a, b)
  return next
}

/** Each mounted tab owns its request. An old response cannot revive a discarded pair. */
export function organizationSuggestions(
  aliases: () => AcronymInput['aliases'] | null,
  state: () => AuthorityState | null,
  organizations: () => AcronymInput['values'] | undefined
) {
  const request = $derived.by(() => {
    const saved = aliases()
    const references = state()
    const names = organizations()
    if (!saved || !references || !names) return null
    // Case can hide an acronym in distinct values, but not the separators of a full name.
    const multipleWords = (name: string) =>
      /[\p{L}\p{N}]{2}[^\p{L}\p{N}]+[\p{L}\p{N}]{2}/u.test(name.normalize('NFC'))
    if (
      !names.some(({ value }) => multipleWords(value)) &&
      !references.authorities.some(({ name }) => multipleWords(name))
    )
      return null
    const possibleInitials = (name: string) => {
      const compact = name.normalize('NFC').replace(/[.\s]+/gu, '')
      return /^\p{L}{2,10}$/u.test(compact) && !/\p{L}{3}\s+\p{L}/u.test(name)
    }
    if (
      !names.some(({ value }) => possibleInitials(value)) &&
      !references.authorities.some(({ name }) => possibleInitials(name))
    )
      return null
    return { aliases: saved, state: references }
  })
  let response = $state.raw<{
    request: typeof request
    rows: readonly AcronymRow[]
    error: string | null
  } | null>(null)
  let firstRead: OrganizationContextOptions['loadTriples']

  $effect(() => {
    const input = request
    if (!input) return
    let current = true
    const loadTriples = firstRead
    firstRead = undefined
    void loadOrganizationAcronyms({ ...input, loadTriples })
      .then((result) => {
        if (current) response = { request: input, rows: acronymRows(result), error: null }
      })
      .catch((failure: unknown) => {
        const error = failure instanceof Error ? failure.message : String(failure)
        if (current) response = { request: input, rows: [], error }
      })
    return () => {
      current = false
    }
  })

  return {
    start(loadTriples: OrganizationContextOptions['loadTriples']) {
      firstRead = loadTriples
    },
    get source(): SuggestionSource<AcronymRow> {
      const result = response?.request === request ? response : null
      const error = result?.error ?? null
      return {
        kind: 'organization',
        rows: result?.rows ?? [],
        pending: request !== null && !result,
        failures: [],
        notices:
          error === null ? [] : [{ message: t('entityAcronym.error', { error }), alert: true }],
      }
    },
  }
}
