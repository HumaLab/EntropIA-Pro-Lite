<!--
  The current page of a paginator as an editable input, the total as plain
  text ("3 / 12"). Enter with a valid integer in [1, total] jumps straight to
  it through the caller's navigation; anything else on Enter, Escape, and a
  blur without Enter put the current page back and navigate nowhere.
-->
<script lang="ts">
  import type { PageJumpProps } from './PageJump.types'

  let {
    page,
    total,
    label,
    disabled = false,
    id,
    onNavigate,
    class: className = '',
  }: PageJumpProps = $props()

  let input = $state<HTMLInputElement | undefined>(undefined)

  const safeTotal = $derived(Number.isFinite(total) ? Math.max(1, Math.floor(total)) : 1)
  /** The input fits the total: one `ch` per digit, padding outside the box. */
  const digits = $derived(String(safeTotal).length)

  // What the person typed, or null while the field shows the current page.
  // A null draft reads straight off the prop, so the arrows and keys around
  // the pager move the input with no initial capture to keep in sync.
  let draft = $state<string | null>(null)
  let lastPage = $state(0)
  const shown = $derived(draft ?? String(page))

  // The arrows and keys around the pager move `page`; the input follows them.
  $effect(() => {
    if (page !== lastPage) {
      lastPage = page
      draft = null
    }
  })

  function restore() {
    draft = null
  }

  function commit() {
    const text = (draft ?? String(page)).trim()
    if (!/^\d+$/.test(text)) {
      restore()
      return
    }
    const target = Number(text)
    if (!Number.isSafeInteger(target) || target < 1 || target > safeTotal) {
      restore()
      return
    }
    draft = String(target)
    onNavigate(target)
  }

  function handleKeyDown(event: KeyboardEvent) {
    // The pager around the input flips pages on arrows and owns Escape:
    // while the caret is here, keys edit the draft and nothing else.
    event.stopPropagation()
    if (event.key === 'Enter') {
      event.preventDefault()
      commit()
    } else if (event.key === 'Escape') {
      event.preventDefault()
      restore()
      input?.blur()
    }
  }
</script>

<span class="page-jump {className}">
  <input
    bind:this={input}
    class="page-jump__input"
    type="text"
    inputmode="numeric"
    autocomplete="off"
    spellcheck={false}
    {id}
    aria-label={label}
    {disabled}
    size={digits}
    style:width={`${digits}ch`}
    value={shown}
    oninput={(event) => {
      draft = event.currentTarget.value
    }}
    onkeydown={handleKeyDown}
    onblur={restore}
  />
  <span class="page-jump__total">/ {safeTotal}</span>
</span>

<style>
  .page-jump {
    display: inline-flex;
    flex: none;
    align-items: baseline;
    gap: var(--space-1);
    min-width: 0;
    color: var(--color-text-secondary);
    font-size: var(--font-size-xs);
    font-variant-numeric: tabular-nums;
  }

  .page-jump__input {
    /* The width counts digits only; the padding sits outside that box. */
    box-sizing: content-box;
    padding: 0 var(--space-1);
    border: 1px solid transparent;
    border-radius: var(--radius-input);
    background: transparent;
    color: inherit;
    font: inherit;
    text-align: center;
  }

  .page-jump__input:hover:not(:disabled) {
    border-color: var(--color-hairline);
  }

  .page-jump__input:focus {
    outline: none;
    border-color: var(--color-accent);
    box-shadow: var(--focus-ring);
    background: var(--surface-input);
    color: var(--color-text-primary);
  }

  .page-jump__input:disabled {
    cursor: not-allowed;
    opacity: var(--opacity-disabled);
  }

  .page-jump__total {
    white-space: nowrap;
  }
</style>
