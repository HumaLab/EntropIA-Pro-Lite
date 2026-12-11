import { fireEvent, render, screen } from '@testing-library/svelte'
import { describe, expect, it, vi } from 'vitest'
import SettingsPromptsWritingAgent from './SettingsPromptsWritingAgent.svelte'
import {
  DEFAULT_WRITING_AGENT_INSTRUCTIONS,
  DEFAULT_WRITING_AGENT_RULES,
  WRITING_AGENT_ACTION_IDS,
  WRITING_AGENT_OUTPUT_FORMAT,
} from '$lib/prompts'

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
})
