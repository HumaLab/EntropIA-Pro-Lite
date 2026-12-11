import { describe, expect, it } from 'vitest'
import {
  DEFAULT_WRITING_AGENT_INSTRUCTIONS,
  DEFAULT_WRITING_AGENT_RULES,
  WRITING_AGENT_ACTION_IDS,
  WRITING_AGENT_ACTION_KEYS,
  WRITING_AGENT_OUTPUT_FORMAT,
  WRITING_AGENT_PROMPT_KEYS,
  WRITING_AGENT_RULES_KEY,
} from './prompts'

describe('writing-agent prompts', () => {
  it('follows the existing prompt-key convention', () => {
    expect(WRITING_AGENT_RULES_KEY).toBe('prompt_writing_agent_rules')
    for (const id of WRITING_AGENT_ACTION_IDS) {
      const key = WRITING_AGENT_ACTION_KEYS[id]
      expect(key.startsWith('prompt_')).toBe(true)
      expect(key).toBe(`prompt_writing_agent_${id}`)
    }
    expect(WRITING_AGENT_PROMPT_KEYS).toHaveLength(15)
    expect(new Set(WRITING_AGENT_PROMPT_KEYS).size).toBe(15)
  })

  it('has a non-empty default for every prompt', () => {
    expect(DEFAULT_WRITING_AGENT_RULES.trim()).not.toBe('')
    for (const id of WRITING_AGENT_ACTION_IDS) {
      expect(DEFAULT_WRITING_AGENT_INSTRUCTIONS[id].trim()).not.toBe('')
    }
  })

  it('keeps the output contract out of the editable defaults', () => {
    expect(WRITING_AGENT_OUTPUT_FORMAT).toContain('"texto"')
    expect(WRITING_AGENT_OUTPUT_FORMAT).toContain('"justificacion"')
    expect(DEFAULT_WRITING_AGENT_RULES).not.toContain('"texto"')
  })

  it('covers the 14 actions of §14.1', () => {
    expect(WRITING_AGENT_ACTION_IDS).toHaveLength(14)
    expect(WRITING_AGENT_ACTION_IDS).toContain('fix_spelling')
    expect(WRITING_AGENT_ACTION_IDS).toContain('recall_notes')
    expect(WRITING_AGENT_ACTION_IDS).toContain('find_counterexamples')
  })
})
