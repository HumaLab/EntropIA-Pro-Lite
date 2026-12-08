import type { Snippet } from 'svelte'
import type { HTMLButtonAttributes } from 'svelte/elements'

/** `link` is text-only: accent text, underline on hover and focus, sized to its text. */
export type ButtonVariant =
  'primary' | 'secondary' | 'outline' | 'ghost' | 'subtle' | 'danger' | 'link'
export type ButtonSize = 'sm' | 'md' | 'lg'

export interface ButtonProps extends HTMLButtonAttributes {
  variant?: ButtonVariant
  size?: ButtonSize
  iconOnly?: boolean
  /**
   * The label may take more than one line: an action card in a grid. The
   * button keeps its size's floor, drops the height cap and starts the text
   * at the leading edge.
   */
  wrap?: boolean
  disabled?: boolean
  loading?: boolean
  /**
   * Work this button started is running: a light trail circles the border.
   * Unlike `loading`, the label stays and nothing is disabled for you; pair
   * it with `disabled` when the action cannot run twice.
   */
  processing?: boolean
  type?: 'button' | 'submit' | 'reset'
  children?: Snippet
}
