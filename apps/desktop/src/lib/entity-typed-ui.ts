/** What the typed views of Configuración → Alias need besides their components (T4). */
import { normalizeEntityAliasKey, type AliasResolverRow } from '@entropia/store'
import type { TypedKind } from './entity-typed-match'
import { t } from './i18n'

export type EntityViewKind = 'person' | TypedKind

export const ENTITY_VIEW_KINDS: readonly EntityViewKind[] = [
  'person',
  'place',
  'organization',
  'date',
  'year',
  'month',
  'day',
  'time',
]

export type TemporalViewKind = Exclude<TypedKind, 'place' | 'organization'>

export function isTemporalKind(kind: TypedKind): kind is TemporalViewKind {
  return kind !== 'place' && kind !== 'organization'
}

/** Written forms to explain each temporal kind; the parser says what they mean. */
export const TEMPORAL_EXAMPLES: Record<
  TemporalViewKind,
  { forms: readonly string[]; ambiguous: string }
> = {
  date: {
    forms: ['25/5/1810', '1810-05-25', '25 de Mayo, 1810', 'mayo de 1810', '05/1810'],
    ambiguous: '03/04',
  },
  year: { forms: ['1810', 'año 1810', 'Año 1810.'], ambiguous: '810' },
  month: { forms: ['Mayo', 'may.', 'mes de mayo'], ambiguous: 'mar' },
  day: { forms: ['día 25', 'Dia 25', 'Lunes', 'lun.'], ambiguous: '25' },
  time: { forms: ['14:30', '14.30 hs', '2:30 p. m.', '14 h', '14 hs'], ambiguous: '14.30' },
}

export interface AliasGuard {
  /** Why nothing can be merged into this name, or null. */
  canonicalProblem: (name: string) => string | null
  /** Why this name cannot become an alias of `canonical`, or null. */
  variantProblem: (name: string, canonical: string) => string | null
  /** The alias already says exactly this, so there is nothing to write. */
  isMerged: (name: string, canonical: string) => boolean
}

/**
 * Checks a merge against the alias rows. The store would silently point an
 * existing alias at the new canonical name, so that case is refused here.
 */
export function createAliasGuard(rows: readonly AliasResolverRow[]): AliasGuard {
  const targets = new Map(rows.map(({ aliasKey, canonical }) => [aliasKey, canonical]))
  const canonicals = new Set(rows.map(({ canonical }) => normalizeEntityAliasKey(canonical)))
  return {
    canonicalProblem(name) {
      return targets.has(normalizeEntityAliasKey(name))
        ? t('entityAliases.error.chainCanonical', { canonical: name })
        : null
    },
    variantProblem(name, canonical) {
      const key = normalizeEntityAliasKey(name)
      const target = targets.get(key)
      if (target !== undefined && target !== canonical) {
        return t('entityAliases.suggestions.manualExists', { name, canonical: target })
      }
      return canonicals.has(key) ? t('entityAliases.error.chainAlias', { alias: name }) : null
    },
    isMerged(name, canonical) {
      return targets.get(normalizeEntityAliasKey(name)) === canonical
    },
  }
}

export function messageOf(failure: unknown): string {
  return failure instanceof Error ? failure.message : String(failure ?? '')
}
