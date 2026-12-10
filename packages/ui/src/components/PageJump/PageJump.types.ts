export interface PageJumpProps {
  /** The page on screen, 1-based. The input shows it and follows it. */
  page: number
  /** How many pages there are. Shown as plain text and bounds the jump. */
  total: number
  /** Accessible name of the input, in the caller's language. */
  label: string
  /** While the pager is loading, the input takes no jumps. */
  disabled?: boolean
  /** Forwards to the native input. */
  id?: string
  /** Runs on Enter with a valid integer in [1, total], straight to the target. */
  onNavigate: (page: number) => void
  /** Layout class for the whole control (placement in the pager's row). */
  class?: string
}
