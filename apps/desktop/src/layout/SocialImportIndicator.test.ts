import { fireEvent, render, screen } from '@testing-library/svelte'
import { tick } from 'svelte'
import { afterEach, describe, expect, it, vi } from 'vitest'

const { navigateActiveMock } = vi.hoisted(() => ({ navigateActiveMock: vi.fn() }))
vi.mock('$lib/workspace', () => ({ workspace: { navigateActive: navigateActiveMock } }))

import { socialImportProgress } from '$lib/social-import'
import SocialImportIndicator from './SocialImportIndicator.svelte'

describe('SocialImportIndicator', () => {
  afterEach(() => socialImportProgress.set(null))

  it('stays out of the footer while nothing is importing', () => {
    render(SocialImportIndicator)
    expect(screen.queryByRole('button')).not.toBeInTheDocument()
  })

  it('shows the running import and leads back to its collection', async () => {
    render(SocialImportIndicator)
    socialImportProgress.set({ collectionId: 'c1', collectionName: 'Redes', done: 30, total: 697 })
    await tick()

    const button = screen.getByRole('button')
    expect(button).toHaveTextContent('Importando publicaciones en «Redes»: 30 de 697')
    await fireEvent.click(button)
    expect(navigateActiveMock).toHaveBeenCalledWith({
      name: 'collection',
      id: 'c1',
      collectionName: 'Redes',
    })
  })
})
