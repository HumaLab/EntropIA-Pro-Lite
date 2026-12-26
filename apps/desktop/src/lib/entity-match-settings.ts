/**
 * The owner's weights and thresholds for entity disambiguation (T6 of
 * `odd/tasks/entity-disambiguation.md`, S6/S8). One `app_settings` row of the
 * open archive, which device sync does not carry.
 */
import { DEFAULT_MATCH_SETTINGS, isMatchSettings, type MatchSettings } from './entity-match-score'
import { settingsGet, settingsSet } from './settings'

export const ENTITY_MATCH_SETTINGS_SETTING = 'entity_match_settings'

/** A copy holding only the known fields, so nothing else reaches storage. */
function cleanSettings({ weights, minScore, maxActivityGapYears }: MatchSettings): MatchSettings {
  const { name, relations, time, places, documents } = weights
  return { weights: { name, relations, time, places, documents }, minScore, maxActivityGapYears }
}

/**
 * Reads the stored criteria, or the defaults when none were ever saved. Rejects
 * when the read fails or the data is unusable, so the owner's criteria are never
 * replaced by others unnoticed; saving again repairs them.
 */
export async function loadMatchSettings(): Promise<MatchSettings> {
  const raw = await settingsGet(ENTITY_MATCH_SETTINGS_SETTING)
  if (raw === null) return cleanSettings(DEFAULT_MATCH_SETTINGS)
  const value: unknown = JSON.parse(raw)
  if (!isMatchSettings(value)) throw new RangeError('Invalid match settings')
  return cleanSettings(value)
}

/** Saves valid criteria and returns them; rejects with a `RangeError` otherwise. */
export async function saveMatchSettings(settings: MatchSettings): Promise<MatchSettings> {
  if (!isMatchSettings(settings)) throw new RangeError('Invalid match settings')
  const next = cleanSettings(settings)
  await settingsSet(ENTITY_MATCH_SETTINGS_SETTING, JSON.stringify(next))
  return next
}
