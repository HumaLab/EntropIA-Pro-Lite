import { Editor } from '@tiptap/core'
import { afterEach, describe, expect, it } from 'vitest'
import { createWritingExtensions } from './extensions'
import {
  applySuggestion,
  insertBelow,
  locateText,
  needsSpaceBefore,
  stripLeadingEcho,
} from './apply-suggestion'

/**
 * Putting an agent's proposal into the manuscript (plan-editor.md §14.2).
 *
 * # Why the passage is located by its text and not by a position
 *
 * A proposal is made about words, and between making it and accepting it the
 * writer keeps typing. A stored `{from, to}` survives none of that: one
 * character added above it and the range points at different words, and the
 * replacement lands somewhere nobody chose. Spike S2 measured exactly this.
 *
 * So the target is found by looking for the passage itself. If it is still
 * there, that is the target; if it is not, the answer is `null` and nothing is
 * written — which is the outcome §14.2 asks for when the target has changed.
 *
 * # Why an ambiguous passage is refused
 *
 * A short passage can occur twice. Replacing the first occurrence because it is
 * first would silently edit a paragraph the writer was not looking at, and they
 * would find it much later. Refusing costs them one action; guessing costs them
 * the trust that the agent only touches what it was asked about.
 */

let editor: Editor | undefined

afterEach(() => {
  editor?.destroy()
  editor = undefined
})

const text = (value: string) => ({ type: 'text', text: value })
const p = (body: string) => ({ type: 'paragraph', content: [text(body)] })
const h = (body: string, level = 1) => ({
  type: 'heading',
  attrs: { level },
  content: [text(body)],
})

function mount(content: unknown[]) {
  const element = document.createElement('div')
  document.body.appendChild(element)
  editor = new Editor({
    element,
    extensions: createWritingExtensions(),
    content: { type: 'doc', content } as never,
  })
  return editor
}

const bodyOf = (instance: Editor) =>
  instance.state.doc.content.content.map((node) => node.textContent)

describe('needsSpaceBefore', () => {
  const at = (body: string) => {
    const instance = mount([p(body)])
    return needsSpaceBefore(instance.state.doc.resolve(1 + body.length))
  }

  it('asks for a space after a word or a full stop, and not where there is one', () => {
    expect(at('negrita.')).toBe(true)
    expect(at('palabra')).toBe(true)
    expect(at('palabra ')).toBe(false)
    expect(at('como dice (')).toBe(false)
  })

  it('asks for none at the start of a paragraph', () => {
    const instance = mount([p('texto')])
    expect(needsSpaceBefore(instance.state.doc.resolve(1))).toBe(false)
  })
})

describe('locating the passage a proposal was made about', () => {
  it('finds it where it still stands', () => {
    const instance = mount([p('primer parrafo'), p('el pasaje en cuestion')])

    const at = locateText(instance, 'el pasaje en cuestion')

    expect(at).not.toBeNull()
    expect(instance.state.doc.textBetween(at!.from, at!.to)).toBe('el pasaje en cuestion')
  })

  /** §14.2: a target that is gone is a target that changed. Nothing is written. */
  it('reports nothing when the passage is no longer there', () => {
    const instance = mount([p('el writer lo reescribio entero')])

    expect(locateText(instance, 'el pasaje en cuestion')).toBeNull()
  })

  /**
   * Guessing between two identical passages would edit one the writer was not
   * looking at, and they would find it much later.
   */
  it('refuses to choose when the passage occurs twice', () => {
    const instance = mount([p('lo mismo dos veces'), p('otra cosa'), p('lo mismo dos veces')])

    expect(locateText(instance, 'lo mismo dos veces')).toBeNull()
  })

  it('has nothing to find for an empty passage', () => {
    const instance = mount([p('algo')])

    expect(locateText(instance, '   ')).toBeNull()
  })

  /** A selection across paragraphs reaches the agent with its breaks kept. */
  it('finds a passage that spans paragraphs', () => {
    const instance = mount([p('antes'), p('uno'), p('dos'), p('despues')])

    const at = locateText(instance, 'uno\n\ndos')

    expect(at).not.toBeNull()
    expect(instance.state.doc.textBetween(at!.from, at!.to, '\n\n')).toBe('uno\n\ndos')
  })

  /** Joining the paragraphs with a space is text that is not on the page. */
  it('does not match paragraphs joined into one line', () => {
    const instance = mount([p('uno'), p('dos')])

    expect(locateText(instance, 'uno dos')).toBeNull()
  })
})

describe('replacing a passage with a proposal', () => {
  it('puts the proposed text exactly where the original was', () => {
    const instance = mount([p('primer parrafo'), p('el original'), p('ultimo parrafo')])

    const done = applySuggestion(instance, 'el original', 'el propuesto')

    expect(done).toBe(true)
    expect(bodyOf(instance)).toEqual(['primer parrafo', 'el propuesto', 'ultimo parrafo'])
  })

  it('replaces a passage spanning paragraphs with the proposed paragraphs', () => {
    const instance = mount([p('El escrito de prueva'), p('Es la ija.'), p('fin')])

    const done = applySuggestion(
      instance,
      'El escrito de prueva\n\nEs la ija.',
      'El escrito de prueba\n\nEs la hija.'
    )

    expect(done).toBe(true)
    expect(bodyOf(instance)).toEqual(['El escrito de prueba', 'Es la hija.', 'fin'])
  })

  /** Nothing is written when the target moved — not even partially. */
  it('changes nothing at all when the passage is gone', () => {
    const instance = mount([p('ya no dice eso')])

    const done = applySuggestion(instance, 'el original', 'el propuesto')

    expect(done).toBe(false)
    expect(bodyOf(instance)).toEqual(['ya no dice eso'])
  })

  /**
   * §14.2 offers replacing *or* inserting below, and the difference has to be
   * real: the original stays, so the writer can compare and choose afterwards.
   */
  it('inserts below without disturbing the original', () => {
    const instance = mount([p('el original'), p('lo que sigue')])

    const done = insertBelow(instance, 'el original', 'el propuesto')

    expect(done).toBe(true)
    expect(bodyOf(instance)).toEqual(['el original', 'el propuesto', 'lo que sigue'])
  })

  it('will not insert below a passage it cannot find either', () => {
    const instance = mount([p('otra cosa')])

    expect(insertBelow(instance, 'el original', 'el propuesto')).toBe(false)
    expect(bodyOf(instance)).toEqual(['otra cosa'])
  })

  /**
   * A proposal spanning several paragraphs comes back as several paragraphs,
   * not as one with line breaks inside it.
   */
  it('keeps a multi-paragraph proposal as several paragraphs', () => {
    const instance = mount([p('el original')])

    applySuggestion(instance, 'el original', 'primero\n\nsegundo')

    expect(bodyOf(instance)).toEqual(['primero', 'segundo'])
  })

  /**
   * A passage that is part of a sentence stays part of a sentence. Splitting a
   * clause in two because the model offered a break is worse than losing the
   * break it only suggested.
   */
  it('does not break a clause in two when the passage is mid-sentence', () => {
    const instance = mount([p('antes, el original, despues')])

    applySuggestion(instance, 'el original', 'primero\n\nsegundo')

    expect(bodyOf(instance)).toEqual(['antes, primero segundo, despues'])
  })

  /** And the paragraph it lives in is not left empty above the replacement. */
  it('leaves no empty paragraph where the original was', () => {
    const instance = mount([p('el original')])

    applySuggestion(instance, 'el original', 'el propuesto')

    expect(bodyOf(instance)).toEqual(['el propuesto'])
  })
})

/**
 * Owner report (b): after accepting, "Los fileteros de pescado" appeared
 * twice, followed by the generated paragraphs.
 *
 * What the app itself does is exactly once per direction: replacing swaps
 * the located passage for the proposal's blocks, and inserting below keeps
 * the original and adds only the proposal's paragraphs after it — minus a
 * leading echo. The duplicate in the report is the proposal's own text: a
 * model that echoes the passage at the start of an insert-below proposal.
 * That echo is model output, not an app re-insertion, and insert-below
 * strips exactly it (see `stripLeadingEcho`): the remainder is inserted,
 * and a proposal that only repeats the passage inserts nothing. Replacing
 * stays verbatim: it swaps the passage for the whole proposal.
 */
describe('the fileteros case: accepting never duplicates the passage itself', () => {
  it('replacing swaps the passage for the proposal, each exactly once', () => {
    const instance = mount([p('Los fileteros de pescado'), p('lo que sigue')])

    const done = applySuggestion(
      instance,
      'Los fileteros de pescado',
      'Los fileteros de pescado, fritos y dorados.\n\nSe los vende en el puerto.'
    )

    expect(done).toBe(true)
    expect(bodyOf(instance)).toEqual([
      'Los fileteros de pescado, fritos y dorados.',
      'Se los vende en el puerto.',
      'lo que sigue',
    ])
  })

  it('inserting below keeps the original once and adds only the proposal', () => {
    const instance = mount([p('Los fileteros de pescado'), p('lo que sigue')])

    const done = insertBelow(instance, 'Los fileteros de pescado', 'Párrafo generado.')

    expect(done).toBe(true)
    expect(bodyOf(instance)).toEqual([
      'Los fileteros de pescado',
      'Párrafo generado.',
      'lo que sigue',
    ])
  })
})

describe('the leading echo: insert-below strips a repeated passage', () => {
  it('strips the exact leading passage and inserts only the remainder', () => {
    expect(stripLeadingEcho('el original', 'el original\n\nla continuación')).toBe(
      'la continuación'
    )
  })

  it('ignores leading whitespace before the echo', () => {
    expect(stripLeadingEcho('  el original  ', '  \n  el original\n\nla continuación')).toBe(
      'la continuación'
    )
  })

  it('returns an empty remainder when the proposal only repeats the passage', () => {
    expect(stripLeadingEcho('el original', '  el original  \n  ')).toBe('')
  })

  it('leaves a non-echo proposal untouched', () => {
    expect(stripLeadingEcho('el original', 'otra cosa')).toBe('otra cosa')
  })

  it('leaves replacing untouched: only insert-below strips', () => {
    const instance = mount([p('el original')])

    const done = applySuggestion(instance, 'el original', 'el original ampliado')

    expect(done).toBe(true)
    expect(bodyOf(instance)).toEqual(['el original ampliado'])
  })

  it('inserts only the remainder below, keeping the original once', () => {
    const instance = mount([p('el original'), p('lo que sigue')])

    const done = insertBelow(instance, 'el original', 'el original\n\nla continuación')

    expect(done).toBe(true)
    expect(bodyOf(instance)).toEqual(['el original', 'la continuación', 'lo que sigue'])
  })

  it('inserts nothing when the proposal only repeats the passage', () => {
    const instance = mount([p('el original'), p('lo que sigue')])

    const done = insertBelow(instance, 'el original', '  el original  ')

    expect(done).toBe(false)
    expect(bodyOf(instance)).toEqual(['el original', 'lo que sigue'])
  })
})

/**
 * Owner bug: a selection spanning several paragraphs/headings ("Hola",
 * "Fileteros del pescado", long paragraphs) showed the stale notice on
 * Reemplazar and did nothing on Insertar debajo, without any edit.
 * Single-paragraph replace works, so the failure is specific to multi-block.
 */
describe('multi-block passages with headings (owner report)', () => {
  it('locates a passage spanning a heading and two paragraphs', () => {
    const instance = mount([
      p('antes'),
      h('Hola'),
      p('Fileteros del pescado'),
      p('Los fileteros de pescado'),
      p('despues'),
    ])

    const at = locateText(instance, 'Hola\n\nFileteros del pescado\n\nLos fileteros de pescado')

    expect(at).not.toBeNull()
    expect(instance.state.doc.textBetween(at!.from, at!.to, '\n\n')).toBe(
      'Hola\n\nFileteros del pescado\n\nLos fileteros de pescado'
    )
  })

  it('replaces the selected range of blocks with the proposal paragraphs in place', () => {
    const instance = mount([p('antes'), h('Hola'), p('Fileteros del pescado'), p('despues')])

    const done = applySuggestion(
      instance,
      'Hola\n\nFileteros del pescado',
      'Hola, mundo\n\nFileteros frescos'
    )

    expect(done).toBe(true)
    expect(bodyOf(instance)).toEqual(['antes', 'Hola, mundo', 'Fileteros frescos', 'despues'])
  })

  it('replacing across block types becomes paragraphs and undoes in one step', () => {
    const instance = mount([h('Hola'), p('Fileteros del pescado'), p('fin')])

    const done = applySuggestion(instance, 'Hola\n\nFileteros del pescado', 'Primero\n\nSegundo')

    expect(done).toBe(true)
    expect(bodyOf(instance)).toEqual(['Primero', 'Segundo', 'fin'])
    // One transaction: a single undo restores the heading and the paragraph.
    instance.commands.undo()
    expect(bodyOf(instance)).toEqual(['Hola', 'Fileteros del pescado', 'fin'])
  })

  it('inserts below after the last block of the selected passage', () => {
    const instance = mount([p('antes'), h('Hola'), p('Fileteros del pescado'), p('despues')])

    const done = insertBelow(instance, 'Hola\n\nFileteros del pescado', 'El propuesto')

    expect(done).toBe(true)
    expect(bodyOf(instance)).toEqual([
      'antes',
      'Hola',
      'Fileteros del pescado',
      'El propuesto',
      'despues',
    ])
  })

  it('refuses a duplicated multi-block passage rather than guessing', () => {
    const instance = mount([
      h('Hola'),
      p('Fileteros del pescado'),
      p('otra cosa'),
      h('Hola'),
      p('Fileteros del pescado'),
    ])

    expect(locateText(instance, 'Hola\n\nFileteros del pescado')).toBeNull()
    expect(applySuggestion(instance, 'Hola\n\nFileteros del pescado', 'Propuesto')).toBe(false)
    expect(insertBelow(instance, 'Hola\n\nFileteros del pescado', 'Propuesto')).toBe(false)
  })

  it('tolerates trailing whitespace differences per block', () => {
    const instance = mount([p('uno   '), p('dos\t'), p('despues')])

    const at = locateText(instance, 'uno\n\ndos')

    expect(at).not.toBeNull()
    expect(applySuggestion(instance, 'uno\n\ndos', 'nuevo')).toBe(true)
    expect(bodyOf(instance)).toEqual(['nuevo', 'despues'])
  })

  it('builds paragraphs from single line breaks in the proposal too', () => {
    const instance = mount([p('el original')])

    applySuggestion(instance, 'el original', 'primero\nsegundo')

    expect(bodyOf(instance)).toEqual(['primero', 'segundo'])
  })

  it('strips a multi-block leading echo on insert-below', () => {
    expect(
      stripLeadingEcho(
        'Hola\n\nFileteros del pescado',
        'Hola\n\nFileteros del pescado\n\nLa continuación'
      )
    ).toBe('La continuación')
  })
})
