<script lang="ts">
  import { fromAction } from 'svelte/attachments'
  import { tick } from 'svelte'
  import { ActionIcon, IconButton, tooltip } from '@entropia/ui'
  import type { ActionIconName } from '@entropia/ui'
  import {
    DEFAULT_BUDGET,
    type BuiltContext,
    type ContextKind,
    type ContextPiece,
  } from '$lib/agent-context'
  import { t } from '$lib/i18n'

  /**
   * The explicit context of the writing agent, as chips (F05).
   *
   * # The preview is the payload
   *
   * These chips render the pieces of the `buildContext` output the next send
   * will carry — not a description of it. A chip per piece is therefore a
   * promise about the payload, which is what makes removing one meaningful.
   * The budget line reads the same result: `built.chars` against the budget
   * the send uses, never a second count.
   *
   * # What is not a chip
   *
   * A piece the budget left behind is reported in the secondary line with its
   * localized reason, because a chip with a remove button would promise a
   * removal that changes nothing: the piece was never going to be sent. The
   * instruction is no chip either: it is payload, counted in the budget line,
   * but it is shown — and removed — in the input, not here.
   */

  interface Props {
    /** The same `buildContext` output the next send will carry. */
    built: BuiltContext
    /** Which piece goes. The parent owns the list; this only reports. */
    onremove?: (piece: ContextPiece) => void
    /** Called when removing leaves no chip behind, so focus can leave the list. */
    onempty?: () => void
  }

  let { built, onremove, onempty }: Props = $props()

  /**
   * One icon per kind the contract models, from the shared catalogue — no new
   * glyphs for this panel. The three the tab actually attaches today
   * (selection, note, corpus) are the ones that had to read at 12px; the rest
   * are here so an omitted piece never renders icon-less.
   */
  const KIND_ICON: Record<ContextKind, ActionIconName> = {
    instruction: 'message-circle',
    selection: 'text-quote',
    heading: 'heading-1',
    surrounding: 'align-left',
    outline: 'list',
    corpus: 'database',
    citation: 'link',
    note: 'file-text',
    zotero: 'books',
  }

  let root: HTMLDivElement | undefined = $state()

  /**
   * What the chips render: the pieces of the build, minus the instruction.
   *
   * The instruction is already visible in the input it was typed in, and it
   * cannot meaningfully be removed — clearing the input removes it. It still
   * counts in the budget line below, which reads the whole build: chips plus
   * the instruction is what the next send carries.
   */
  let shown: ContextPiece[] = $derived(built.pieces.filter((piece) => piece.kind !== 'instruction'))

  /**
   * How big the chip is, in characters going out — a bare number says nothing
   * about what it counts, and a chip that hides its cost is not a preview.
   */
  function sizeOf(piece: ContextPiece): string {
    return t('writing.agentContext.sizeShort', { count: String(piece.text.length) })
  }

  /**
   * What the chip sends: the single tooltip system carries it as the
   * accessible description, replacing the raw text the chip used to preview.
   */
  function hintOf(piece: ContextPiece): string {
    return t('writing.agentContext.chipHint', { count: String(piece.text.length) })
  }

  function reasonOf(reason: 'duplicate' | 'over_budget' | 'covered'): string {
    return t(`writing.agentContext.omittedReason.${reason}`)
  }

  /**
   * A removal takes its button with it. Focus moves to the chip that slid
   * into its place — or, when none is left, the caller takes focus somewhere
   * sensible (the input), because `body` is where a keyboard user gets lost.
   */
  async function removeAt(index: number): Promise<void> {
    const piece = shown[index]
    if (!piece) return
    onremove?.(piece)
    await tick()
    const buttons = root?.querySelectorAll('.agent-context__chip button') ?? []
    const next = buttons[Math.min(index, buttons.length - 1)]
    if (next instanceof HTMLElement) next.focus()
    else onempty?.()
  }
</script>

<div class="agent-context" bind:this={root}>
  <p class="agent-context__title">{t('writing.agentContext.title')}</p>
  <!-- The row keeps its place while empty: selecting text must not push the
       action buttons down under the pointer. -->
  <div class="agent-context__row">
    {#if shown.length > 0}
      <ul class="agent-context__chips">
        {#each shown as piece, index (piece.kind + piece.label + piece.text)}
          <li class="agent-context__chip" {@attach fromAction(tooltip, () => hintOf(piece))}>
            <ActionIcon name={KIND_ICON[piece.kind]} size={12} />
            <span class="agent-context__label">{piece.label}</span>
            <span class="agent-context__size">{sizeOf(piece)}</span>
            <IconButton
              variant="ghost"
              size="xs"
              label={t('writing.agentContext.remove', { label: piece.label })}
              onclick={() => removeAt(index)}
            >
              <ActionIcon name="close" size={12} />
            </IconButton>
          </li>
        {/each}
      </ul>
    {/if}
  </div>
  <p class="agent-context__budget">
    {t('writing.agentContext.budget', {
      chars: String(built.chars),
      maxChars: String(DEFAULT_BUDGET.maxChars),
      pieces: String(built.pieces.length),
      maxPieces: String(DEFAULT_BUDGET.maxPieces),
    })}
  </p>
  {#if built.omitted.length > 0}
    <p class="agent-context__omitted">
      {t('writing.agentContext.omitted', {
        items: built.omitted
          .map((entry) => `${entry.piece.label} (${reasonOf(entry.reason)})`)
          .join(' · '),
      })}
    </p>
  {/if}
</div>

<style>
  .agent-context {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
  }

  .agent-context__title {
    margin: 0;
    color: var(--color-text-muted);
    font-size: var(--font-size-2xs);
    text-transform: uppercase;
    letter-spacing: var(--letter-spacing-caps);
  }

  /* The height of one chip: its extra-small button, padding and border. */
  .agent-context__row {
    min-height: 30px;
  }

  .agent-context__chips {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-1);
    margin: 0;
    padding: 0;
    list-style: none;
  }

  /* A chip is local chrome: label, size and remove control in one row, using
     only tokens so all seven themes and both contrast modes hold without a
     per-theme rule. */
  .agent-context__chip {
    display: inline-flex;
    align-items: center;
    gap: var(--space-1);
    max-width: 100%;
    padding: 2px var(--space-1) 2px var(--space-2);
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-full);
    background: var(--surface-card);
    color: var(--color-text-secondary);
    font-size: var(--font-size-xs);
    line-height: var(--line-height-base);
  }

  .agent-context__label {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .agent-context__size {
    color: var(--color-text-muted);
    font-variant-numeric: tabular-nums;
  }

  .agent-context__budget,
  .agent-context__omitted {
    margin: 0;
    font-size: var(--font-size-xs);
    line-height: var(--line-height-base);
  }

  .agent-context__budget {
    color: var(--color-text-muted);
  }

  .agent-context__omitted {
    color: var(--color-warning);
  }
</style>
