import { fireEvent, render, screen } from '@testing-library/svelte'
import { describe, expect, it, vi } from 'vitest'
import TopicEditor from '../TopicEditor.svelte'
import topicEditorSource from '../TopicEditor.svelte?raw'

describe('TopicEditor', () => {
  it('renders remove-topic controls with accessible names and no textual multiplication sign', () => {
    render(TopicEditor, {
      props: {
        topics: ['ARCHIVE'],
      },
    })

    const removeButton = screen.getByRole('button', { name: 'Quitar tópico ARCHIVE' })
    expect(removeButton).toBeInTheDocument()
    expect(removeButton).not.toHaveTextContent('×')
  })

  it('removes a topic when its icon button is clicked', async () => {
    const onchange = vi.fn()
    render(TopicEditor, {
      props: {
        topics: ['ARCHIVE', 'LETTER'],
        onchange,
      },
    })

    await fireEvent.click(screen.getByRole('button', { name: 'Quitar tópico ARCHIVE' }))

    expect(onchange).toHaveBeenCalledWith(['LETTER'])
  })

  it('renders Spanish placeholders for empty and populated topic input', async () => {
    const { rerender } = render(TopicEditor, {
      props: {
        topics: [],
      },
    })

    expect(screen.getByPlaceholderText('Escribí un tópico...')).toBeInTheDocument()

    await rerender({ topics: ['ARCHIVE'] })

    expect(screen.getByPlaceholderText('Agregar más...')).toBeInTheDocument()
  })

  it('uses the placeholders and remove label it is given', async () => {
    const { rerender } = render(TopicEditor, {
      props: {
        topics: [],
        placeholder: 'Write a topic...',
        placeholderMore: 'Add more...',
        removeLabel: (topic: string) => `Remove topic ${topic}`,
      },
    })

    expect(screen.getByPlaceholderText('Write a topic...')).toBeInTheDocument()

    await rerender({ topics: ['ARCHIVE'] })

    expect(screen.getByPlaceholderText('Add more...')).toBeInTheDocument()
    expect(screen.getByRole('button', { name: 'Remove topic ARCHIVE' })).toBeInTheDocument()
  })

  it('draws each topic as a neutral StatusBadge, never an accent fill', () => {
    render(TopicEditor, { props: { topics: ['ARCHIVE'] } })

    const remove = screen.getByRole('button', { name: 'Quitar tópico ARCHIVE' })
    const chip = remove.closest('.topic-editor__chip')
    expect(chip).toHaveClass('status-badge', 'status-badge--neutral')
  })

  it('portals suggestions outside their editor and fixes them to the editor geometry', async () => {
    const { container } = render(TopicEditor, {
      props: { topics: [], suggestions: ['ARCHIVE', 'LETTER'] },
    })
    const input = screen.getByPlaceholderText('Escribí un tópico...')
    await fireEvent.focus(input)

    const popup = document.querySelector('.topic-editor__suggestions') as HTMLElement
    expect(popup).not.toBeNull()
    expect(container.contains(popup)).toBe(false)
    expect(popup.style.position).toBe('fixed')
    expect(popup.style.maxHeight).toMatch(/px$/)
  })

  it('marks a hovered suggestion by contrast and takes layers and motion from tokens', () => {
    const styles = topicEditorSource.slice(topicEditorSource.indexOf('<style>'))
    expect(styles).not.toMatch(/background(-color)?:\s*var\(--color-accent\)/)
    expect(styles).not.toMatch(/z-index:\s*\d/)
    expect(styles).not.toMatch(/transition:[^;]*\d+(\.\d+)?m?s\b/)
    expect(styles).not.toMatch(/line-height:\s*\d/)
    expect(styles).toMatch(
      /\.topic-editor__chip-remove:focus-visible\s*\{[^}]*var\(--focus-ring\)/s
    )
  })
})
