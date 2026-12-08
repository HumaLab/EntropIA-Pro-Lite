import { fireEvent, render, screen } from '@testing-library/svelte'
import { describe, expect, it, vi } from 'vitest'
import ButtonTestHost from './ButtonTestHost.svelte'
import borderBeamSource from '../BorderBeam.svelte?raw'

describe('Button', () => {
  it('marks a button whose label may wrap', () => {
    render(ButtonTestHost, { props: { wrap: true, label: 'Find evidence against' } })

    expect(screen.getByRole('button', { name: 'Find evidence against' })).toHaveClass('btn--wrap')
  })

  it('keeps a label on one line by default', () => {
    render(ButtonTestHost, { props: { label: 'Save' } })

    expect(screen.getByRole('button', { name: 'Save' })).not.toHaveClass('btn--wrap')
  })

  it('keeps its own classes when the caller adds one', () => {
    render(ButtonTestHost, {
      props: {
        label: 'Delete',
        class: 'item-card__delete',
      },
    })

    const button = screen.getByRole('button', { name: 'Delete' })
    expect(button.className).toContain('item-card__delete')
    expect(button.className).toContain('btn')
    expect(button.className).toContain('btn--primary')
  })

  it('renders icon-only buttons with an accessible name', () => {
    render(ButtonTestHost, {
      props: {
        iconOnly: true,
        label: 'Edit collection',
      },
    })

    const button = screen.getByRole('button', { name: 'Edit collection' })
    expect(button).toBeInTheDocument()
    expect(button.className).toContain('btn--icon-only')
  })

  it('keeps icon-only controls square across sizes', () => {
    render(ButtonTestHost, {
      props: {
        iconOnly: true,
        size: 'sm',
        label: 'Delete collection',
      },
    })

    expect(screen.getByRole('button', { name: 'Delete collection' }).className).toContain('btn--sm')
  })
})

describe('Button variant="link"', () => {
  it('renders a native button with the link variant class', () => {
    render(ButtonTestHost, { props: { variant: 'link', label: 'Open settings' } })

    const button = screen.getByRole('button', { name: 'Open settings' })
    expect(button.tagName).toBe('BUTTON')
    expect(button).toHaveAttribute('type', 'button')
    expect(button.className).toContain('btn--link')
    expect(button.className).not.toContain('btn--primary')
  })

  it('disables the link like any other button', async () => {
    const onclick = vi.fn()
    render(ButtonTestHost, {
      props: { variant: 'link', disabled: true, label: 'Dismiss', onclick },
    })

    const button = screen.getByRole('button', { name: 'Dismiss' })
    expect(button).toBeDisabled()
    await fireEvent.click(button)
    expect(onclick).not.toHaveBeenCalled()
  })

  it('runs a border beam while processing, keeping its label and size', () => {
    render(ButtonTestHost, { props: { label: 'OCRL', processing: true, disabled: true } })

    const button = screen.getByRole('button', { name: 'OCRL' })
    expect(button).toHaveClass('btn--processing')
    expect(button).toHaveAttribute('aria-busy', 'true')
    const beam = button.querySelector('.border-beam')
    expect(beam).not.toBeNull()
    expect(beam).toHaveAttribute('aria-hidden', 'true')
    // The beam sits over the border: the label stays, no spinner replaces it.
    expect(button.querySelector('.btn__spinner')).toBeNull()
    expect(button.querySelector('.btn__label')).not.toHaveClass('btn__label--hidden')
  })

  it('has no beam when nothing runs', () => {
    render(ButtonTestHost, { props: { label: 'OCRH' } })

    const button = screen.getByRole('button', { name: 'OCRH' })
    expect(button).not.toHaveClass('btn--processing')
    expect(button.querySelector('.border-beam')).toBeNull()
  })

  it('animates the beam with fixed keyframe numbers', () => {
    // var() inside calc() in a keyframe is not interpolated: the beam jumped
    // between two offsets that are the same point of the path and stood still.
    const keyframes = borderBeamSource.match(/@keyframes[^{]*\{([\s\S]*?\})\s*\}/)
    expect(keyframes).not.toBeNull()
    expect(keyframes![1]).not.toMatch(/var\(/)
    expect(keyframes![1]).toMatch(/stroke-dashoffset:\s*-100/)
  })

  it('keeps each trail segment behind one shared bright head', () => {
    // The shared rule outranks each segment's class: an `animation` shorthand
    // there resets every animation-delay to 0, so the segments shared their
    // back end and the brightest one trailed behind.
    const shared = borderBeamSource.match(/\.border-beam rect\s*\{([^}]*)\}/)
    expect(shared).not.toBeNull()
    expect(shared![1]).not.toMatch(/(^|[\s;])animation\s*:/)
    expect(shared![1]).not.toMatch(/animation-delay/)
    expect(shared![1]).toMatch(/animation-name:\s*border-beam-run/)
    for (const [segment, delay] of [
      ['glow', '-0.86'],
      ['tail--far', '-0.78'],
      ['tail--mid', '-0.86'],
      ['tail--near', '-0.92'],
      ['head', '-0.97'],
    ]) {
      const rule = borderBeamSource.match(new RegExp(`\\.border-beam__${segment}\\s*\\{([^}]*)\\}`))
      expect(rule, segment).not.toBeNull()
      expect(rule![1], segment).toContain(
        `animation-delay: calc(var(--border-beam-period) * ${delay})`
      )
    }
  })
})
