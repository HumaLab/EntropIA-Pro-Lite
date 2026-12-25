import { fireEvent, render, screen } from '@testing-library/svelte'
import { describe, expect, it, vi } from 'vitest'
import { t } from '$lib/i18n'
import type { StoredSocialThread } from '$lib/social-import'
import SocialThreadView from './SocialThreadView.svelte'
import { webPeek } from '$lib/web-peek'
import { get } from 'svelte/store'

const invokeMock = vi.hoisted(() => vi.fn().mockResolvedValue(undefined))
vi.mock('@tauri-apps/api/core', () => ({ invoke: invokeMock }))

const thread: StoredSocialThread = {
  platform: 'facebook',
  author: '0223com',
  published: '2026-08-27 20:42',
  url: 'https://www.facebook.com/0223com/posts/1',
  linkedUrl: 'https://www.0223.com.ar/nota/1',
  reactions: 9,
  comments: [
    { page: 2, author: 'Ana', published: null, reactions: 3, replyTo: null, url: null },
    {
      page: 3,
      author: 'Beto',
      published: null,
      reactions: null,
      replyTo: 'Ana',
      url: 'https://www.facebook.com/c/3',
    },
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

  it('opens a comment on its own, with the comment it answers, and walks to the next', async () => {
    let selected = 0
    const onSelect = vi.fn((index: number) => (selected = index))
    const view = render(SocialThreadView, {
      thread,
      pageCount: 3,
      textOf: (index: number) => texts[index] ?? '',
      selectedIndex: selected,
      onSelect,
      translate: t,
    })
    await fireEvent.click(screen.getByText('Coincido'))
    await view.rerender({ selectedIndex: selected })
    expect(screen.getByTestId('social-detail')).toBeInTheDocument()
    expect(screen.getByText('Comentario 2 de 2')).toBeInTheDocument()
    expect(screen.getByText('Responde a este comentario')).toBeInTheDocument()
    expect(screen.getByText('Qué vergüenza 😡')).toBeInTheDocument()
    await fireEvent.click(screen.getByText('Ver comentario original'))
    expect(get(webPeek)).toEqual({
      url: 'https://www.facebook.com/c/3',
    })
    webPeek.set(null)
    await fireEvent.click(screen.getByLabelText('Anterior'))
    expect(onSelect).toHaveBeenLastCalledWith(1)
    await fireEvent.click(screen.getByText('Volver a la conversación'))
    expect(screen.getByTestId('social-thread')).toBeInTheDocument()
  })

  it('opens the post and the article in the browser', async () => {
    render(SocialThreadView, {
      thread,
      pageCount: 3,
      textOf: (index: number) => texts[index] ?? '',
      selectedIndex: 0,
      onSelect: vi.fn(),
      translate: t,
    })
    await fireEvent.click(screen.getByText('Abrir la nota'))
    expect(get(webPeek)).toEqual({
      url: 'https://www.0223.com.ar/nota/1',
    })
    webPeek.set(null)
  })
})
