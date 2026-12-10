import { fireEvent, render, screen } from '@testing-library/svelte'
import { describe, expect, it, vi } from 'vitest'
import PageJump from '../PageJump.svelte'

function pageInput() {
  return screen.getByRole('textbox', { name: 'Ir a la página' }) as HTMLInputElement
}

describe('PageJump', () => {
  it('navigates straight to a valid page on Enter', async () => {
    const onNavigate = vi.fn()
    render(PageJump, { props: { page: 1, total: 10, label: 'Ir a la página', onNavigate } })

    await fireEvent.input(pageInput(), { target: { value: '5' } })
    await fireEvent.keyDown(pageInput(), { key: 'Enter' })

    expect(onNavigate).toHaveBeenCalledTimes(1)
    expect(onNavigate).toHaveBeenCalledWith(5)
    expect(pageInput()).toHaveValue('5')
  })

  it('restores the current page on out-of-range Enter without navigating', async () => {
    const onNavigate = vi.fn()
    render(PageJump, { props: { page: 3, total: 10, label: 'Ir a la página', onNavigate } })

    await fireEvent.input(pageInput(), { target: { value: '99' } })
    await fireEvent.keyDown(pageInput(), { key: 'Enter' })
    expect(onNavigate).not.toHaveBeenCalled()
    expect(pageInput()).toHaveValue('3')

    await fireEvent.input(pageInput(), { target: { value: '0' } })
    await fireEvent.keyDown(pageInput(), { key: 'Enter' })
    expect(onNavigate).not.toHaveBeenCalled()
    expect(pageInput()).toHaveValue('3')
  })

  it('restores the current page on empty or non-integer Enter without navigating', async () => {
    const onNavigate = vi.fn()
    render(PageJump, { props: { page: 4, total: 10, label: 'Ir a la página', onNavigate } })

    await fireEvent.input(pageInput(), { target: { value: '' } })
    await fireEvent.keyDown(pageInput(), { key: 'Enter' })
    expect(onNavigate).not.toHaveBeenCalled()
    expect(pageInput()).toHaveValue('4')

    for (const value of ['abc', '2.5', '  ', '-3', '3e2']) {
      await fireEvent.input(pageInput(), { target: { value } })
      await fireEvent.keyDown(pageInput(), { key: 'Enter' })
      expect(onNavigate, value).not.toHaveBeenCalled()
      expect(pageInput()).toHaveValue('4')
    }
  })

  it('restores the current page on Escape without navigating', async () => {
    const onNavigate = vi.fn()
    render(PageJump, { props: { page: 2, total: 10, label: 'Ir a la página', onNavigate } })

    await fireEvent.input(pageInput(), { target: { value: '7' } })
    await fireEvent.keyDown(pageInput(), { key: 'Escape' })

    expect(onNavigate).not.toHaveBeenCalled()
    expect(pageInput()).toHaveValue('2')
  })

  it('restores the current page on blur without navigating', async () => {
    const onNavigate = vi.fn()
    render(PageJump, { props: { page: 6, total: 10, label: 'Ir a la página', onNavigate } })

    await fireEvent.input(pageInput(), { target: { value: '8' } })
    await fireEvent.blur(pageInput())

    expect(onNavigate).not.toHaveBeenCalled()
    expect(pageInput()).toHaveValue('6')
  })

  it('shows the total as plain informative text', () => {
    render(PageJump, {
      props: { page: 1, total: 10, label: 'Ir a la página', onNavigate: vi.fn() },
    })

    expect(screen.getByText('/ 10')).toBeInTheDocument()
  })

  it('updates the input when the page changes from outside', async () => {
    const onNavigate = vi.fn()
    const { rerender } = render(PageJump, {
      props: { page: 1, total: 10, label: 'Ir a la página', onNavigate },
    })

    await rerender({ page: 4, total: 10, label: 'Ir a la página', onNavigate })

    expect(pageInput()).toHaveValue('4')
  })

  it('sizes the input to the total digit count', () => {
    const onNavigate = vi.fn()
    const { unmount } = render(PageJump, {
      props: { page: 1, total: 9, label: 'Ir a la página', onNavigate },
    })

    expect(pageInput().style.width).toBe('1ch')
    unmount()

    render(PageJump, { props: { page: 1, total: 120, label: 'Ir a la página', onNavigate } })

    expect(pageInput().style.width).toBe('3ch')
  })
})
