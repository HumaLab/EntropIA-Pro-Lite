import { fireEvent, render, screen } from '@testing-library/svelte'
import { tick } from 'svelte'
import { afterEach, describe, expect, it, vi } from 'vitest'

const { navigateActiveMock } = vi.hoisted(() => ({ navigateActiveMock: vi.fn() }))
vi.mock('$lib/workspace', () => ({ workspace: { navigateActive: navigateActiveMock } }))

import { webSending } from '$lib/entropia-web'
import WebSendingIndicator from './WebSendingIndicator.svelte'

describe('WebSendingIndicator', () => {
  afterEach(() => webSending.set(null))

  it('stays out of the footer while nothing is being sent', () => {
    render(WebSendingIndicator)
    expect(screen.queryByRole('button')).not.toBeInTheDocument()
  })

  it('shows the upload and leads back to the manuscript', async () => {
    render(WebSendingIndicator)
    webSending.set({ kind: 'writing', id: 'w1', name: 'Tesis', sent: 1, total: 4 })
    await tick()

    const button = screen.getByRole('button')
    expect(button).toHaveTextContent('Enviando «Tesis» a EntropIA Web: 25 %')
    await fireEvent.click(button)
    expect(navigateActiveMock).toHaveBeenCalledWith({
      name: 'writing',
      documentId: 'w1',
      documentTitle: 'Tesis',
    })
  })
})
