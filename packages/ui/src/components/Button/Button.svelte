<script lang="ts">
  import { fromAction } from 'svelte/attachments'
  import { tooltip } from '../Tooltip/tooltip'
  import type { ButtonProps } from './Button.types'
  import BorderBeam from './BorderBeam.svelte'

  let {
    variant = 'primary',
    size = 'md',
    iconOnly = false,
    wrap = false,
    disabled = false,
    loading = false,
    processing = false,
    type = 'button',
    children,
    class: className = '',
    title,
    ...rest
  }: ButtonProps = $props()

  let isDisabled = $derived(disabled || loading)
</script>

<button
  class={[
    'btn',
    `btn--${variant}`,
    `btn--${size}`,
    className,
    {
      'btn--icon-only': iconOnly,
      'btn--wrap': wrap,
      'btn--loading': loading,
      'btn--processing': processing,
    },
  ]}
  {type}
  disabled={isDisabled}
  aria-busy={loading || processing}
  {...rest}
  {@attach fromAction(tooltip, () => title)}
>
  {#if loading}
    <span class="btn__spinner" aria-hidden="true"></span>
  {/if}
  {#if processing}
    <BorderBeam />
  {/if}
  <span class={['btn__label', { 'btn__label--hidden': loading }]}>
    {#if children}
      {@render children()}
    {/if}
  </span>
</button>

<style>
  .btn {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: var(--space-2);
    /* The height is the token, never what a flex or grid parent offers: a
       stretched row, a column flex basis or a `height: 100%` stops at the
       cap (control-block-size.test.ts). Width may still grow when a layout
       asks for a full-width button. */
    min-height: var(--control-height-md);
    max-height: var(--control-height-md);
    box-sizing: border-box;
    padding: 0 var(--space-4);
    border: 1px solid transparent;
    border-radius: var(--radius-control);
    font-family: var(--font-ui);
    font-size: var(--font-size-sm);
    font-weight: var(--font-weight-medium);
    line-height: var(--line-height-tight);
    cursor: pointer;
    transition:
      background-color var(--transition-smooth),
      border-color var(--transition-smooth),
      color var(--transition-smooth),
      box-shadow var(--transition-smooth),
      opacity var(--transition-smooth);
    position: relative;
    white-space: nowrap;
    user-select: none;
    box-shadow: none;
    /* Never wider than the box it sits in. A nowrap label longer than its
       container (a long Spanish label in a research panel squeezed to its
       floor) used to push the whole button, border and all, past the edge;
       the cap keeps the button inside and lets the label below clip. It only
       bites when the label alone outgrows the container: in a row, wrapping
       and shrinking still decide first. */
    max-width: 100%;
  }

  .btn:disabled {
    cursor: not-allowed;
    transform: none;
  }

  /* The running action is not dimmed: it stays legible while it cannot be
     clicked again (see .btn--processing). */
  .btn:disabled:not(.btn--processing) {
    opacity: var(--opacity-disabled);
  }
  /* A principal button that is off must still be seen (and hovered for its
     tooltip); at 48 % it melted into the surface. */
  .btn--primary:disabled:not(.btn--processing) {
    opacity: var(--opacity-disabled-primary);
  }

  .btn:focus-visible {
    outline: none;
    box-shadow: var(--focus-ring);
  }

  /* ─── Variants ─── */
  .btn--primary {
    background: var(--control-primary-bg);
    color: var(--control-primary-text);
    border-color: var(--control-primary-border);
    font-weight: var(--font-weight-semibold);
    box-shadow: var(--shadow-highlight);
  }
  .btn--primary:hover:not(:disabled) {
    background: var(--control-primary-bg-hover);
    border-color: var(--control-primary-border);
  }
  .btn--primary:active:not(:disabled) {
    background: var(--control-primary-bg-active);
  }

  .btn--secondary {
    background: var(--color-surface-raised);
    color: var(--color-text-primary);
    border-color: var(--color-hairline);
  }
  .btn--secondary:hover:not(:disabled) {
    background: var(--color-surface-elevated);
    border-color: var(--color-border-strong);
  }

  .btn--outline {
    background: transparent;
    color: var(--color-text-primary);
    border-color: var(--color-border);
  }
  .btn--outline:hover:not(:disabled) {
    background: var(--color-accent-faint);
    border-color: var(--color-border-hover);
  }

  .btn--ghost {
    background-color: transparent;
    color: var(--color-text-secondary);
    border-color: transparent;
  }
  .btn--ghost:hover:not(:disabled) {
    background-color: var(--color-accent-faint);
    color: var(--color-text-primary);
  }

  .btn--subtle {
    background: var(--color-accent-faint);
    color: var(--color-text-primary);
    border-color: transparent;
  }
  .btn--subtle:hover:not(:disabled) {
    background: var(--color-accent-soft);
    border-color: color-mix(in srgb, var(--color-accent) 18%, transparent);
  }

  .btn--danger {
    background: var(--color-danger-soft);
    color: var(--color-danger);
    border-color: color-mix(in srgb, var(--color-danger) 34%, transparent);
    box-shadow: none;
  }
  .btn--danger:hover:not(:disabled) {
    background: color-mix(in srgb, var(--color-danger) 16%, transparent);
    border-color: color-mix(in srgb, var(--color-danger) 48%, transparent);
    color: var(--color-danger-hover);
  }

  /* ─── Sizes ─── */
  .btn--sm {
    min-height: var(--control-height-sm);
    max-height: var(--control-height-sm);
    padding: 0 var(--space-3);
    font-size: var(--font-size-xs);
  }
  .btn--md {
    min-height: var(--control-height-md);
    max-height: var(--control-height-md);
    padding: 0 var(--space-4);
    font-size: var(--font-size-sm);
  }
  .btn--lg {
    min-height: var(--control-height-lg);
    max-height: var(--control-height-lg);
    padding: 0 var(--space-5);
    font-size: var(--font-size-sm);
  }

  /* A label that may take more than one line. Declared after the sizes so it
     wins over their caps at equal specificity; each size keeps its floor. */
  .btn--wrap {
    max-height: none;
    padding-block: var(--space-2);
    justify-content: flex-start;
    text-align: start;
    white-space: normal;
  }

  /* ─── Link ─── */
  /* Text that acts: the accent colours the label, never the surface, and the
     underline shows on hover and keyboard focus. It sizes to its text and
     takes the type of the line it sits in, so it is not capped at a control
     height and a stretching parent cannot grow it. Declared after the sizes
     so it wins over the `.btn--{size}` caps at equal specificity. */
  .btn--link {
    min-height: 0;
    max-height: none;
    flex: none;
    align-self: baseline;
    vertical-align: baseline;
    padding: 0;
    border: none;
    border-radius: var(--radius-control);
    background: transparent;
    color: var(--color-accent);
    font-family: inherit;
    font-size: inherit;
    font-weight: inherit;
    line-height: inherit;
    text-decoration: none;
    box-shadow: none;
  }
  .btn--link:hover:not(:disabled) {
    color: var(--color-accent-hover);
    text-decoration: underline;
  }
  .btn--link:focus-visible {
    text-decoration: underline;
  }

  /* ─── Spinner ─── */
  .btn__spinner {
    --btn-spinner-size: 14px;
    width: var(--btn-spinner-size);
    height: var(--btn-spinner-size);
    border: 2px solid currentColor;
    border-right-color: transparent;
    border-radius: var(--radius-full);
    animation: spin calc(var(--duration-slow) * 2) linear infinite;
    position: absolute;
  }

  .btn__label {
    display: inline-flex;
    align-items: center;
    gap: var(--space-2);
    /* Clipped on the inline axis only: `overflow: hidden` would also cut the
       descenders a tight line-height lets hang below the label's box. */
    min-width: 0;
    overflow-x: clip;
  }

  .btn__label--hidden {
    visibility: hidden;
  }

  .btn--loading {
    cursor: wait;
  }

  .btn--processing:disabled {
    cursor: progress;
  }

  /* A fixed square at its size's token: no `aspect-ratio` (a stretched width
     used to drag the height along with it) and no flexing, so a toolbar rule
     giving every `.btn` the full width leaves this one alone. */
  .btn--icon-only {
    gap: 0;
    padding: 0;
    flex: none;
  }

  .btn--icon-only.btn--sm {
    width: var(--control-height-sm);
    min-width: var(--control-height-sm);
    max-width: var(--control-height-sm);
  }

  .btn--icon-only.btn--md {
    width: var(--control-height-md);
    min-width: var(--control-height-md);
    max-width: var(--control-height-md);
  }

  .btn--icon-only.btn--lg {
    width: var(--control-height-lg);
    min-width: var(--control-height-lg);
    max-width: var(--control-height-lg);
  }

  .btn--icon-only :global(svg) {
    flex-shrink: 0;
    pointer-events: none;
  }

  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .btn {
      transition: none;
    }
  }
</style>
