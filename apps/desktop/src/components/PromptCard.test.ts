import { fireEvent, render, screen } from '@testing-library/svelte'
import { describe, expect, it, vi } from 'vitest'
import PromptCard from './PromptCard.svelte'

function renderCard(
  overrides: {
    modified?: boolean
    validation?: { tone: 'success' | 'error'; text: string } | null
  } = {}
) {
  const onValidate = vi.fn()
  const onReset = vi.fn()
  const view = render(PromptCard, {
    props: {
      label: 'Summary prompt',
      value: 'Hello',
      rows: 14,
      modified: overrides.modified ?? false,
      modifiedTestId: 'modified-summaryPrompt',
      validation: overrides.validation ?? null,
      onValidate,
      onReset,
    },
  })
  return { onValidate, onReset, view }
}

describe('PromptCard', () => {
  it('renders the shared prompt-card markup with textarea and button row', () => {
    const { view } = renderCard()
    try {
      const box = screen.getByLabelText('Summary prompt')
      expect(box).toHaveValue('Hello')
      const card = box.closest('.settings__prompt-card')
      expect(card).not.toBeNull()
      expect(card).toHaveClass('settings__field')
      expect(card).toHaveClass('settings__field--stacked')
      expect(screen.getByRole('button', { name: 'Validar cambios' })).toBeInTheDocument()
      expect(screen.getByRole('button', { name: 'Restaurar default' })).toBeInTheDocument()
    } finally {
      view.unmount()
    }
  })

  it('shows the modificado indicator only when modified', () => {
    const first = renderCard({ modified: false })
    expect(screen.queryByTestId('modified-summaryPrompt')).toBeNull()
    first.view.unmount()

    const second = renderCard({ modified: true })
    try {
      expect(screen.getByTestId('modified-summaryPrompt')).toHaveTextContent('Modificado')
    } finally {
      second.view.unmount()
    }
  })

  it('forwards validate and reset clicks', async () => {
    const { onValidate, onReset, view } = renderCard()
    try {
      await fireEvent.click(screen.getByRole('button', { name: 'Validar cambios' }))
      expect(onValidate).toHaveBeenCalledTimes(1)
      await fireEvent.click(screen.getByRole('button', { name: 'Restaurar default' }))
      expect(onReset).toHaveBeenCalledTimes(1)
    } finally {
      view.unmount()
    }
  })
})
