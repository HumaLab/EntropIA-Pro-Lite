import type { Editor } from '@tiptap/core'
import type { ResolvedPos } from '@tiptap/pm/model'
import { BLOCK_BREAK, findMatches } from './search'

/**
 * Putting an agent's proposal into the manuscript (plan-editor.md §14.2).
 *
 * # The target is the text, never a stored position
 *
 * A proposal is made about words, and between making it and accepting it the
 * writer keeps typing. A persisted `{from, to}` survives none of that — spike
 * S2 measured a stored range pointing at a different paragraph after a reload —
 * so the passage is found by looking for itself. Gone means changed, and §14.2
 * asks for a changed target to be reviewed again rather than written over.
 *
 * # Ambiguity is refused, not resolved
 *
 * A short passage can occur twice. Taking the first occurrence because it is
 * first would edit a paragraph the writer was not looking at, and they would
 * find it much later, with no way to tell what happened. Refusing costs one
 * action; guessing costs the premise that the agent touches only what it was
 * asked about.
 */

/**
 * The canonical separator between blocks in a captured passage.
 *
 * Single source for capture and locate: `selectedText` (WritingEditor.svelte)
 * serializes with this, and `locateText` splits on any run of line breaks back
 * into the same blocks. `"\\n\\n"` reads as a blank line between paragraphs,
 * which is what the proposal card also shows (with `pre-wrap`).
 */
export const PASSAGE_BLOCK_SEPARATOR = '\n\n'

/**
 * A passage as blocks, trailing whitespace per block ignored.
 *
 * Every run of line breaks stands for one block boundary (single `\\n` and
 * blank-line `\\n\\n` alike), and surrounding horizontal whitespace is part of
 * the boundary rather than of either block. Filtering empties keeps an empty
 * paragraph invisible, the way the flattened search does.
 */
export function passageBlocks(passage: string): string[] {
  return passage
    .trim()
    .split(/[^\S\n]*\n+[^\S\n]*/)
    .map((block) => block.trimEnd())
    .filter(Boolean)
}

/** Blocks back into the canonical passage text. */
export function serializeBlocks(blocks: string[]): string {
  return blocks
    .map((block) => block.trimEnd())
    .filter(Boolean)
    .join(PASSAGE_BLOCK_SEPARATOR)
}

/**
 * The passage currently selected, in canonical form.
 *
 * Shared by capture and locate: the editor calls this for `selectedText`, and
 * `locateText` compares through `passageBlocks`, so both sides normalize the
 * same way (including per-block trailing whitespace).
 */
export function serializeSelection(
  doc: { textBetween: (from: number, to: number, separator: string) => string },
  from: number,
  to: number
): string {
  const raw = doc.textBetween(from, to, PASSAGE_BLOCK_SEPARATOR)
  if (!raw.trim()) return ''
  return serializeBlocks(passageBlocks(raw))
}

/**
 * Where the passage currently stands, or `null` if it is gone or ambiguous.
 *
 * A passage that spans paragraphs arrives with line breaks between them (see
 * `selectedText`); each run of them stands for one block boundary, which is
 * how the search reads the document.
 */
export function locateText(editor: Editor, passage: string): { from: number; to: number } | null {
  const blocks = passageBlocks(passage)
  if (blocks.length === 0) return null
  const needle = blocks.join(BLOCK_BREAK)

  // Case-sensitive: the proposal was made about these exact words, and a match
  // that differs in case is a different passage, not the same one.
  const matches = findMatches(editor.state.doc, needle, { caseSensitive: true })
  if (matches.length === 1) return matches[0]!
  // Ambiguity is refused, not resolved: two exact matches never pick one.
  if (matches.length > 1) return null
  // No exact match. A trailing space at the end of a block ("uno " vs "uno")
  // keeps the words the same while shifting the flattened text by one, so an
  // exact search never finds it. Fall back to a block-wise comparison that
  // ignores trailing whitespace per block; single-block passages stay exact
  // (a substring is still found by the search above).
  if (blocks.length > 1) return locateBlocksTolerant(editor, blocks)
  return null
}

/**
 * Multi-block equality ignoring trailing whitespace per block.
 *
 * Compares whole textblocks (`paragraph`, `heading`, …) after trimming each
 * end, and skips empty ones the way the flattened search does. Returns the
 * content range from the first block's start to the last block's end, or
 * `null` when there is none or more than one contiguous occurrence (the
 * ambiguity rule stays: never guess).
 */
function locateBlocksTolerant(
  editor: Editor,
  needleBlocks: string[]
): { from: number; to: number } | null {
  const blocks: { text: string; from: number; to: number }[] = []
  editor.state.doc.descendants((node, pos) => {
    if (node.isTextblock) {
      const text = node.textContent.replace(/[ \t]+$/, '')
      if (text) blocks.push({ text, from: pos + 1, to: pos + node.nodeSize - 1 })
      return false
    }
    return true
  })
  const found: { from: number; to: number }[] = []
  for (let i = 0; i + needleBlocks.length <= blocks.length; i += 1) {
    let ok = true
    for (let j = 0; j < needleBlocks.length; j += 1) {
      if (blocks[i + j]!.text !== needleBlocks[j]) {
        ok = false
        break
      }
    }
    if (ok) found.push({ from: blocks[i]!.from, to: blocks[i + needleBlocks.length - 1]!.to })
  }
  return found.length === 1 ? found[0]! : null
}

/**
 * Whether a citation put here would touch the word before it. In the editor its
 * pill has air of its own; every export prints it right after the text.
 */
export function needsSpaceBefore(at: ResolvedPos): boolean {
  const before = at.nodeBefore
  if (!before) return false
  if (!before.isText) return before.type.name.endsWith('Citation')
  return !/[\s([{«“‘"'¿¡/–—-]$/.test(before.text ?? '')
}

/** The proposal's blocks, as the writer would have typed them. */
function blocksOf(proposal: string): string[] {
  return proposal
    .split(/\r?\n/)
    .map((block) => block.trim())
    .filter(Boolean)
}

const paragraphs = (blocks: string[]) =>
  blocks.map((block) => ({
    type: 'paragraph' as const,
    content: [{ type: 'text' as const, text: block }],
  }))

/**
 * Whether the passage covers whole blocks, and the range of the blocks it
 * covers.
 *
 * This is the distinction the replacement turns on. A passage that *is* a
 * paragraph is replaced by paragraphs: dropping block nodes into the inline
 * range instead leaves the emptied original standing above them. A passage
 * that is part of a sentence is replaced inline, because a paragraph break
 * inside a clause is not what anyone asked for.
 */
function wholeBlocks(editor: Editor, at: { from: number; to: number }) {
  const from = editor.state.doc.resolve(at.from)
  const to = editor.state.doc.resolve(at.to)
  if (from.parentOffset !== 0 || to.parentOffset !== to.parent.content.size) return null
  return { from: from.before(from.depth), to: to.after(to.depth) }
}

/**
 * Replaces the passage with the proposal. One transaction, so one undo.
 *
 * Returns false and writes nothing when the passage cannot be located — never
 * a partial application, which would leave the manuscript in a state neither
 * the writer nor the agent chose.
 */
export function applySuggestion(editor: Editor, passage: string, proposal: string): boolean {
  const at = locateText(editor, passage)
  const blocks = blocksOf(proposal)
  if (!at || blocks.length === 0) return false

  const covered = wholeBlocks(editor, at)
  if (covered) {
    return editor.chain().focus().insertContentAt(covered, paragraphs(blocks)).run()
  }

  // Part of a sentence. The blocks are joined rather than kept apart: breaking
  // a clause in two is a worse outcome than losing a break the proposal only
  // suggested.
  return editor
    .chain()
    .focus()
    .insertContentAt({ from: at.from, to: at.to }, blocks.join(' '))
    .run()
}

/**
 * The proposal's leading echo of the passage, if any.
 *
 * A model asked to continue a passage sometimes repeats it verbatim at the
 * start of an insert-below proposal. Inserting that verbatim below the
 * untouched original duplicates the passage on screen. When the proposal
 * starts with the exact original passage (after trimming whitespace),
 * only the remainder is new text: callers insert that. A remainder that is
 * empty (or whitespace only) means there is nothing to insert.
 *
 * Compared block-wise through the same canonical blocks as capture and locate,
 * so a multi-block echo with different line-break runs (`\\n` vs `\\n\\n`) or
 * trailing spaces per block still strips. Replacing is untouched: it swaps the
 * passage for the proposal, echo or not, so stripping there would change what
 * «Aceptar/Reemplazar» writes.
 */
export function stripLeadingEcho(passage: string, proposal: string): string {
  const passageParts = passageBlocks(passage)
  if (passageParts.length === 0) return proposal
  const proposalParts = passageBlocks(proposal)
  if (proposalParts.length < passageParts.length) return proposal
  for (let i = 0; i < passageParts.length; i += 1) {
    if (proposalParts[i] !== passageParts[i]) return proposal
  }
  return serializeBlocks(proposalParts.slice(passageParts.length))
}

/**
 * Puts the proposal after the passage, leaving the original in place.
 *
 * The difference from replacing has to be real: §14.2 offers both so that a
 * writer can keep what they wrote and compare it against what was proposed.
 */
export function insertBelow(editor: Editor, passage: string, proposal: string): boolean {
  const at = locateText(editor, passage)
  const content = paragraphs(blocksOf(stripLeadingEcho(passage, proposal)))
  if (!at || content.length === 0) return false

  // After the block the passage ends in, so the proposal is its own paragraph
  // rather than a continuation of the one it comments on.
  const end = editor.state.doc.resolve(at.to)
  const after = end.end(end.depth) + 1

  return editor.chain().focus().insertContentAt(after, content).run()
}
