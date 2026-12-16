import { fireEvent, render, screen } from '@testing-library/svelte'
import { describe, expect, it, vi } from 'vitest'
import { t } from '$lib/i18n'
import type { StoredSocialThread } from '$lib/social-import'
import SocialThreadView from './SocialThreadView.svelte'

const thread: StoredSocialThread = {
  platform: 'facebook',
  author: '0223com',
  published: '2026-08-27 20:42',
  url: null,
  linkedUrl: null,
  reactions: 9,
  comments: [
    { page: 2, author: 'Ana', published: null, reactions: 3, replyTo: null, url: null },
    { page: 3, author: 'Beto', published: null, reactions: null, replyTo: 'Ana', url: null },
  ],
}
const texts = ['Rompieron alambrado', 'Qué vergüenza 😡', 'Coincido']

describe('SocialThreadView', () => {
  it('shows the post, then each comment with its author and whom it answers', () => {
    render(SocialThreadView, {
      thread,
      pageCount: 3,
      textOf: (index: number) => texts[index] ?? '',
      selectedIndex: 0,
      onSelect: vi.fn(),
      translate: t,
    })
    expect(screen.getByText('Rompieron alambrado')).toBeInTheDocument()
    expect(screen.getByText('Qué vergüenza 😡')).toBeInTheDocument()
    expect(screen.getByText('Responde a Ana')).toBeInTheDocument()
    expect(screen.getByText('Comentarios (2)')).toBeInTheDocument()
  })

  it('selects the page of the comment that was chosen', async () => {
    const onSelect = vi.fn()
    render(SocialThreadView, {
      thread,
      pageCount: 3,
      textOf: (index: number) => texts[index] ?? '',
      selectedIndex: 0,
      onSelect,
      translate: t,
    })
    await fireEvent.click(screen.getByText('Coincido'))
    expect(onSelect).toHaveBeenCalledWith(2)
  })
})
