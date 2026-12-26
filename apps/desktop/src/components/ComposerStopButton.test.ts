import { fireEvent, render, screen } from '@testing-library/svelte'
import { expect, it, vi } from 'vitest'
import ComposerStopButton from './ComposerStopButton.svelte'

it('stops once and stays lit while the stop is on its way', async () => {
  const onstop = vi.fn()
  const { rerender } = render(ComposerStopButton, { label: 'Detener', onstop })
  const button = screen.getByRole('button', { name: 'Detener' })

  await fireEvent.click(button)
  expect(onstop).toHaveBeenCalledTimes(1)

  await rerender({ label: 'Detener', onstop, stopping: true })
  expect(button).toBeEnabled()
  expect(button).toHaveAttribute('aria-busy', 'true')
  await fireEvent.click(button)
  expect(onstop).toHaveBeenCalledTimes(1)
})
