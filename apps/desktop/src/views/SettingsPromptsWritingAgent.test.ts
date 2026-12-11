import { fireEvent, render, screen } from '@testing-library/svelte'
import { describe, expect, it, vi } from 'vitest'
import SettingsPromptsWritingAgent from './SettingsPromptsWritingAgent.svelte'
import writingAgentSource from './SettingsPromptsWritingAgent.svelte?raw'
import {
  DEFAULT_WRITING_AGENT_INSTRUCTIONS,
  DEFAULT_WRITING_AGENT_RULES,
  WRITING_AGENT_ACTION_IDS,
  WRITING_AGENT_OUTPUT_FORMAT,
} from '$lib/prompts'

/** Comments stripped: a check its own documentation can satisfy proves nothing. */
function stylesOf(source: string): string {
  return source.replace(/\/\*[\s\S]*?\*\//g, '')
}

function renderSection(
  overrides: {
    rules?: string
    instructions?: Partial<Record<string, string>>
    validation?: Record<string, { tone: 'success' | 'error'; text: string } | null>
  } = {}
) {
  const onValidate = vi.fn()
  const onReset = vi.fn()
  const view = render(SettingsPromptsWritingAgent, {
    props: {
      rules: overrides.rules ?? DEFAULT_WRITING_AGENT_RULES,
      instructions: {
        ...DEFAULT_WRITING_AGENT_INSTRUCTIONS,
        ...(overrides.instructions ?? {}),
      },
      validation: overrides.validation ?? {},
      onValidate,
      onReset,
    },
  })
  return { onValidate, onReset, view }
}

describe('SettingsPromptsWritingAgent', () => {
  it('renders 15 prompts with defaults', () => {
    renderSection()
    // Rules + 14 actions.
    expect(screen.getByLabelText('Reglas del agente')).toHaveValue(DEFAULT_WRITING_AGENT_RULES)
    expect(WRITING_AGENT_ACTION_IDS).toHaveLength(14)
    const boxes = screen.getAllByRole('textbox')
    expect(boxes).toHaveLength(15)
    // Read-only note shows the fixed output format.
    expect(screen.getByTestId('writing-agent-output-format')).toHaveTextContent(
      WRITING_AGENT_OUTPUT_FORMAT.slice(0, 20)
    )
  })

  it('shows modificado when a prompt differs from its default', async () => {
    const { view } = renderSection({
      instructions: { shorten: 'Custom short' },
    })
    expect(screen.getByTestId('modified-writingAgent-shorten')).toBeInTheDocument()
    expect(screen.queryByTestId('modified-writingAgent-expand')).toBeNull()
    view.unmount()
  })

  it('calls validate and reset with the prompt key', async () => {
    const { onValidate, onReset } = renderSection()
    const validateButtons = screen.getAllByRole('button', { name: 'Validar cambios' })
    expect(validateButtons.length).toBe(15)
    await fireEvent.click(validateButtons[0]!)
    expect(onValidate).toHaveBeenCalledWith('writingAgentRules')

    const resetButtons = screen.getAllByRole('button', { name: 'Restaurar default' })
    await fireEvent.click(resetButtons[1]!)
    expect(onReset).toHaveBeenCalledWith(`writingAgent-${WRITING_AGENT_ACTION_IDS[0]}`)
  })

  it('renders every prompt through the shared PromptCard component', () => {
    // Same card markup as Resumen/NER/etc. so the section cannot drift.
    expect(writingAgentSource).toContain('PromptCard')
    const { view } = renderSection()
    try {
      for (const box of screen.getAllByRole('textbox')) {
        const card = box.closest('.settings__prompt-card')
        expect(card).not.toBeNull()
        expect(card).toHaveClass('settings__field')
        expect(card).toHaveClass('settings__field--stacked')
      }
    } finally {
      view.unmount()
    }
  })

  it('keeps the deep-link anchor on the section', () => {
    const { view } = renderSection()
    try {
      const section = screen.getByTestId('prompts-writing-agent')
      expect(section).toHaveAttribute('id', 'prompts-writing-agent')
      expect(section).toHaveAttribute('tabindex', '-1')
    } finally {
      view.unmount()
    }
  })

  it('shows the fixed-output note as a wrapped info block inside the section', () => {
    const { view } = renderSection()
    try {
      const section = screen.getByTestId('prompts-writing-agent')
      const note = screen.getByTestId('writing-agent-output-format')
      expect(section.contains(note)).toBe(true)
      // Same info/notice block used elsewhere in Settings, not loose text.
      expect(note).toHaveClass('surface-message')
      // The monospace snippet must wrap instead of a single overflowing line.
      const styles = stylesOf(writingAgentSource)
      expect(styles).toMatch(/overflow-wrap|word-break:\s*break-word|white-space/)
    } finally {
      view.unmount()
    }
  })
})
