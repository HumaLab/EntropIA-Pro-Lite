/**
 * Deterministic ranking for the command palette (F03).
 *
 * Matching is accent- and case-insensitive, but normalization only ever
 * applies to the comparison: the displayed title is never rewritten.
 * Tiers, best first: exact title, title prefix, word/alias prefix,
 * substring, every-token prefix, fuzzy subsequence. Ties keep the registry
 * order they arrived in, so repeated queries over the same list always
 * produce the same list back.
 */

export interface RankableItem {
  id: string
  title: string
  aliases?: string[]
}

/** Lowercase, de-accented, single-spaced: for matching only. */
export function normalizePaletteText(value: string): string {
  return value
    .toLowerCase()
    .normalize('NFD')
    .replace(/[\u0300-\u036f]/g, '')
    .replace(/\s+/g, ' ')
    .trim()
}

function wordsOf(value: string): string[] {
  return value.split(' ').filter((word) => word.length > 0)
}

function isSubsequence(query: string, target: string): boolean {
  let cursor = 0
  for (const char of query) {
    cursor = target.indexOf(char, cursor)
    if (cursor === -1) return false
    cursor += 1
  }
  return true
}

/**
 * The tier a single item reaches for a normalized, non-empty query, or
 * `null` when it matches nothing. Lower is better.
 */
function matchTier(title: string, aliases: string[], query: string): number | null {
  if (title === query) return 0
  if (title.startsWith(query)) return 1

  const titleWords = wordsOf(title)
  const aliasWords = aliases.flatMap((alias) => wordsOf(alias))
  const allWords = [...titleWords, ...aliasWords]
  if (allWords.some((word) => word.startsWith(query))) return 2
  if (title.includes(query) || aliases.some((alias) => alias.includes(query))) return 3

  const tokens = wordsOf(query)
  if (
    tokens.length > 1 &&
    tokens.every((token) => allWords.some((word) => word.startsWith(token)))
  ) {
    return 4
  }

  const compactTitle = title.replace(/ /g, '')
  if (isSubsequence(query.replace(/ /g, ''), compactTitle)) return 5
  return null
}

export function rankPaletteItems<T extends RankableItem>(items: T[], query: string): T[] {
  const normalized = normalizePaletteText(query)
  if (!normalized) return [...items]

  const scored: Array<{ item: T; tier: number; index: number }> = []
  items.forEach((entry, index) => {
    const tier = matchTier(
      normalizePaletteText(entry.title),
      (entry.aliases ?? []).map((alias) => normalizePaletteText(alias)),
      normalized
    )
    if (tier !== null) scored.push({ item: entry, tier, index })
  })

  scored.sort((a, b) => (a.tier === b.tier ? a.index - b.index : a.tier - b.tier))
  return scored.map((entry) => entry.item)
}
