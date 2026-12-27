import { beforeEach, describe, expect, it, vi } from 'vitest'
import { DEFAULT_MATCH_SETTINGS, type MatchSettings } from './entity-match-score'
import {
  ENTITY_MATCH_SETTINGS_SETTING,
  loadMatchSettings,
  saveMatchSettings,
} from './entity-match-settings'

const { getMock, setMock } = vi.hoisted(() => ({ getMock: vi.fn(), setMock: vi.fn() }))
vi.mock('./settings', () => ({ settingsGet: getMock, settingsSet: setMock }))

const CUSTOM: MatchSettings = {
  weights: { name: 50, relations: 20, time: 0, places: 10, documents: 5 },
  minScore: 41,
  maxActivityGapYears: 30,
}

beforeEach(() => {
  vi.resetAllMocks()
  setMock.mockResolvedValue(undefined)
})

describe('entity match settings', () => {
  it('starts from a copy of the defaults when nothing is stored', async () => {
    getMock.mockResolvedValue(null)
    const settings = await loadMatchSettings()
    expect(getMock).toHaveBeenCalledWith(ENTITY_MATCH_SETTINGS_SETTING)
    expect(settings).toEqual(DEFAULT_MATCH_SETTINGS)
    settings.weights.name = 1
    expect(await loadMatchSettings()).toEqual(DEFAULT_MATCH_SETTINGS)
  })

  it('reads back exactly what it saved', async () => {
    expect(await saveMatchSettings(CUSTOM)).toEqual(CUSTOM)
    const [key, raw] = setMock.mock.calls[0]!
    expect(key).toBe(ENTITY_MATCH_SETTINGS_SETTING)
    getMock.mockResolvedValue(raw)
    expect(await loadMatchSettings()).toEqual(CUSTOM)
  })

  it.each(['{', 'null', '{"minScore":10}', JSON.stringify({ ...CUSTOM, minScore: 101 })])(
    'rejects unusable data and leaves it stored: %s',
    async (raw) => {
      getMock.mockResolvedValue(raw)
      await expect(loadMatchSettings()).rejects.toThrow()
      expect(setMock).not.toHaveBeenCalled()
    }
  )

  it('rejects when the setting cannot be read', async () => {
    getMock.mockRejectedValue(new Error('locked'))
    await expect(loadMatchSettings()).rejects.toThrow('locked')
  })

  it('never writes invalid settings', async () => {
    const invalid = { ...CUSTOM, weights: { ...CUSTOM.weights, name: 0 } }
    await expect(saveMatchSettings(invalid)).rejects.toThrow(RangeError)
    expect(setMock).not.toHaveBeenCalled()
  })
})
