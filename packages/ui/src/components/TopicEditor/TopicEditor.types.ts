export interface TopicEditorProps {
  /** Current topic names for this item (normalized UPPERCASE). */
  topics?: string[]
  /** Autocomplete suggestions from the global topic pool. */
  suggestions?: string[]
  /** Called when topics change (added or removed). Returns the full updated list. */
  onchange?: (topics: string[]) => void | Promise<void>
  /** Input placeholder while there are no topics. Defaults to Spanish. */
  placeholder?: string
  /** Input placeholder once at least one topic exists. Defaults to Spanish. */
  placeholderMore?: string
  /** Accessible name of a chip's remove button. Defaults to Spanish. */
  removeLabel?: (topic: string) => string
}
