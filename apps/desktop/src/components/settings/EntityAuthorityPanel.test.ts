import { fireEvent, render, screen, waitFor, within } from '@testing-library/svelte'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import {
  ENTITY_AUTHORITIES_SETTING,
  emptyAuthorityState,
  excludePair,
  type Authority,
  type AuthorityState,
} from '$lib/entity-authorities'
import { DEFAULT_MATCH_SETTINGS, type MatchSettings } from '$lib/entity-match-score'
import { ENTITY_MATCH_SETTINGS_SETTING, loadMatchSettings } from '$lib/entity-match-settings'
import { locale } from '$lib/i18n'
import EntityAuthorityPanel from './EntityAuthorityPanel.svelte'

const { stored, setMock } = vi.hoisted(() => ({
  stored: new Map<string, string>(),
  setMock: vi.fn(),
}))
vi.mock('$lib/settings', async (importOriginal) => ({
  ...(await importOriginal<typeof import('$lib/settings')>()),
  settingsGet: async (key: string) => stored.get(key) ?? null,
  settingsSet: setMock,
}))

const JUAN: Authority = { id: 'j1', name: 'Juan Pérez', places: ['Rosario'] }

beforeEach(() => {
  locale.set('en')
  stored.clear()
  setMock.mockReset()
  setMock.mockImplementation(async (key: string, value: string) => void stored.set(key, value))
})

function savedState(): AuthorityState {
  return JSON.parse(stored.get(ENTITY_AUTHORITIES_SETTING) ?? 'null') as AuthorityState
}

const BLOCKS = ['Reference names', 'Paste or import a list', 'Matching criteria']
const header = (name: string) => screen.getByRole('button', { name })

/** Renders the panel over a stored state, feeding callbacks back as the parent does. */
function renderPanel(state: Partial<AuthorityState> = {}) {
  const initial = { ...emptyAuthorityState(), ...state }
  stored.set(ENTITY_AUTHORITIES_SETTING, JSON.stringify(initial))
  const onstate = vi.fn((next: AuthorityState) => {
    // Whatever the parent receives is already saved.
    expect(savedState()).toEqual(next)
    void view.rerender({ state: next })
  })
  const onsettings = vi.fn((next: MatchSettings) => {
    expect(JSON.parse(stored.get(ENTITY_MATCH_SETTINGS_SETTING)!)).toEqual(next)
    void view.rerender({ settings: next })
  })
  const view = render(EntityAuthorityPanel, {
    state: initial,
    settings: DEFAULT_MATCH_SETTINGS,
    onstate,
    onsettings,
  })
  return { onstate, onsettings }
}

/** The panel with its three blocks unfolded. */
async function open(state: Partial<AuthorityState> = {}) {
  const callbacks = renderPanel(state)
  for (const name of BLOCKS) await fireEvent.click(header(name))
  return callbacks
}

const addForm = () => within(screen.getByRole('form', { name: 'New reference name' }))
const type = (field: HTMLElement, value: string | number) =>
  fireEvent.input(field, { target: { value: String(value) } })
const click = (name: string | RegExp) => fireEvent.click(screen.getByRole('button', { name }))

async function addAuthority(name: string, from = '', to = ''): Promise<void> {
  await type(addForm().getByLabelText('Canonical name'), name)
  await type(addForm().getByLabelText('Active from (year)'), from)
  await type(addForm().getByLabelText('Active until (year)'), to)
  await fireEvent.click(addForm().getByRole('button', { name: 'Add' }))
}

describe('EntityAuthorityPanel blocks', () => {
  it('starts with the three blocks folded, in order, and nothing else', () => {
    const { exclusions } = excludePair(emptyAuthorityState(), 'Ana', 'Anna')
    renderPanel({ exclusions })
    const buttons = screen.getAllByRole('button')
    expect(buttons.map((button) => button.textContent?.trim())).toEqual(BLOCKS)
    for (const button of buttons) expect(button).toHaveAttribute('aria-expanded', 'false')
    expect(screen.queryByText('Ana ≠ Anna')).not.toBeInTheDocument()
  })

  it.each(BLOCKS)('unfolds and folds «%s» without moving the others', async (name) => {
    renderPanel()
    const others = BLOCKS.filter((other) => other !== name)
    await fireEvent.click(header(name))
    expect(screen.getByRole('region', { name })).toBeVisible()
    for (const other of others) expect(header(other)).toHaveAttribute('aria-expanded', 'false')
    await fireEvent.click(header(name))
    expect(screen.queryByRole('region', { name })).not.toBeInTheDocument()
  })

  it('keeps what was typed while a block is folded', async () => {
    await open()
    await type(addForm().getByLabelText('Canonical name'), 'Juan')
    await type(screen.getByLabelText('List of names'), 'Ana')
    await type(screen.getByLabelText('Minimum score'), 42)
    for (const name of BLOCKS) await fireEvent.click(header(name))
    for (const name of BLOCKS) await fireEvent.click(header(name))
    expect(addForm().getByLabelText('Canonical name')).toHaveValue('Juan')
    expect(screen.getByLabelText('List of names')).toHaveValue('Ana')
    expect(screen.getByLabelText('Minimum score')).toHaveValue(42)
  })
})

describe('EntityAuthorityPanel catalogue', () => {
  it('says that everything stays on this device', async () => {
    await open()
    expect(screen.getByText(/saved only on this device/)).toBeInTheDocument()
  })

  it('adds a name with a single year of activity, saved before it is reported', async () => {
    const { onstate } = await open()
    await addAuthority('  Juan   Crossitto ', '1850', '1850')
    await waitFor(() => expect(onstate).toHaveBeenCalledOnce())
    expect(savedState().authorities).toEqual([
      { id: expect.any(String), name: 'Juan Crossitto', activity: { from: 1850, to: 1850 } },
    ])
    expect(await screen.findByText('Juan Crossitto')).toBeInTheDocument()
    expect(addForm().getByLabelText('Canonical name')).toHaveValue('')
  })

  it.each([
    ['', '', '', 'The name must not be empty.'],
    ['Juan', '1850', '', /both years/],
    ['Juan', '1860', '1850', /both years/],
  ])('refuses «%s» %s–%s and saves nothing', async (name, from, to, message) => {
    const { onstate } = await open()
    await addAuthority(name, from, to)
    expect(await screen.findByRole('alert')).toHaveTextContent(message)
    expect(setMock).not.toHaveBeenCalled()
    expect(onstate).not.toHaveBeenCalled()
    expect(addForm().getByLabelText('Canonical name')).toHaveValue(name)
  })

  it('adds a homonym only after it is confirmed as someone else, and points it out', async () => {
    const { onstate } = await open({ authorities: [JUAN] })
    await addAuthority('juan pérez', '1900', '1910')
    expect(await screen.findByRole('alert')).toHaveTextContent(/already in the list/)
    expect(setMock).not.toHaveBeenCalled()

    await click('It is someone else: save anyway')
    await waitFor(() => expect(onstate).toHaveBeenCalledOnce())
    expect(savedState().authorities).toHaveLength(2)
    expect(await screen.findAllByText('Homonym')).toHaveLength(2)
    expect(screen.getByText(/never merged automatically/)).toHaveTextContent('Juan Pérez')
  })

  it('edits name and years without losing the id or the imported details', async () => {
    const { onstate } = await open({ authorities: [JUAN] })
    await click('Edit Juan Pérez')
    const form = within(screen.getByRole('form', { name: 'Edit Juan Pérez' }))
    await type(form.getByLabelText('Canonical name'), 'Juan B. Pérez')
    await type(form.getByLabelText('Active from (year)'), 1901)
    await type(form.getByLabelText('Active until (year)'), 1920)
    await fireEvent.click(form.getByRole('button', { name: 'Save' }))
    await waitFor(() => expect(onstate).toHaveBeenCalledOnce())
    expect(savedState().authorities).toEqual([
      { ...JUAN, name: 'Juan B. Pérez', activity: { from: 1901, to: 1920 } },
    ])
    expect(await screen.findByText('1901–1920')).toBeInTheDocument()
    expect(screen.queryByRole('form', { name: /^Edit/ })).not.toBeInTheDocument()
  })

  it('removes a name after confirmation', async () => {
    const { onstate } = await open({ authorities: [JUAN] })
    await click('Remove Juan Pérez')
    expect(setMock).not.toHaveBeenCalled()
    await click('Remove')
    await waitFor(() => expect(onstate).toHaveBeenCalledOnce())
    expect(savedState().authorities).toEqual([])
  })

  it('reports a failed save and does not tell the parent', async () => {
    const { onstate } = await open()
    setMock.mockRejectedValue(new Error('disk full'))
    await addAuthority('Juan')
    expect(await screen.findByRole('alert')).toHaveTextContent('disk full')
    expect(onstate).not.toHaveBeenCalled()
    expect(addForm().getByLabelText('Canonical name')).toHaveValue('Juan')
  })
})

describe('EntityAuthorityPanel import', () => {
  const list = () => screen.getByLabelText('List of names')

  it('imports a pasted table and accounts for every line left out', async () => {
    const { onstate } = await open({ authorities: [JUAN] })
    const text = [
      'name,from,to,notes',
      'Ana Gómez,1850,1850,x',
      'Juan Pérez,1900,1910,x',
      'Luis Soto,1900,1800,x',
    ].join('\n')
    await type(list(), text)
    await click('Import')
    await waitFor(() => expect(onstate).toHaveBeenCalledOnce())
    expect(savedState().authorities.map(({ name }) => name)).toEqual(['Juan Pérez', 'Ana Gómez'])
    const status = await screen.findByText('Added: 1. Already there: 0. Not imported: 2.')
    expect(status).toBeInTheDocument()
    expect(screen.getByText(/^Line 3 \(Juan Pérez\): /)).toHaveTextContent(/already in the list/)
    expect(screen.getByText(/^Line 4: /)).toHaveTextContent(/both years/)
    expect(screen.getByText('Columns ignored: notes')).toBeInTheDocument()
    // Kept, so the refused lines can be corrected.
    expect(list()).toHaveValue(text)
  })

  it('reports imported homonyms and clears the list once all is in', async () => {
    await open({ authorities: [{ ...JUAN, activity: { from: 1850, to: 1860 } }] })
    await type(list(), 'Juan Pérez,1950,1960')
    await click('Import')
    expect(await screen.findByText('Homonyms added: Juan Pérez')).toBeInTheDocument()
    expect(list()).toHaveValue('')
  })

  it('takes a TXT file as one name per line, for review before importing', async () => {
    const { onstate } = await open()
    const file = new File(['Crossitto, Juan\nAna Gómez\n'], 'names.TXT')
    await fireEvent.change(screen.getByLabelText('Choose a CSV or TXT file'), {
      target: { files: [file] },
    })
    await waitFor(() => expect(list()).toHaveValue('Crossitto, Juan\nAna Gómez\n'))
    expect(screen.getByRole('checkbox', { name: 'One name per line' })).toBeChecked()
    expect(setMock).not.toHaveBeenCalled()
    await click('Import')
    await waitFor(() => expect(onstate).toHaveBeenCalledOnce())
    expect(savedState().authorities.map(({ name }) => name)).toEqual([
      'Crossitto, Juan',
      'Ana Gómez',
    ])
  })

  it('reads a CSV file saved with the old Windows encoding', async () => {
    await open()
    const bytes = Uint8Array.from('nombre;desde;hasta\nAna Gómez;1850;1851', (char) =>
      char.charCodeAt(0)
    )
    await fireEvent.change(screen.getByLabelText('Choose a CSV or TXT file'), {
      target: { files: [new File([bytes], 'names.csv')] },
    })
    await waitFor(() => expect(list()).toHaveValue('nombre;desde;hasta\nAna Gómez;1850;1851'))
    expect(screen.getByRole('checkbox', { name: 'One name per line' })).not.toBeChecked()
  })

  it('says when there is nothing to import', async () => {
    await open()
    await click('Import')
    expect(await screen.findByRole('alert')).toHaveTextContent('There are no names to import.')
    expect(setMock).not.toHaveBeenCalled()
  })
})

describe('EntityAuthorityPanel criteria', () => {
  it('saves weights and thresholds, then reports them', async () => {
    const { onsettings } = await open()
    await type(screen.getByLabelText('Relationships'), 0)
    await type(screen.getByLabelText('Minimum score'), 42)
    await type(screen.getByLabelText('Maximum gap between periods (years)'), 25)
    await click('Save criteria')
    const expected = {
      weights: { ...DEFAULT_MATCH_SETTINGS.weights, relations: 0 },
      minScore: 42,
      maxActivityGapYears: 25,
    }
    await waitFor(() => expect(onsettings).toHaveBeenCalledExactlyOnceWith(expected))
    expect(await loadMatchSettings()).toEqual(expected)
    expect(await screen.findByText('Criteria saved.')).toBeInTheDocument()

    await click('Restore defaults')
    expect(screen.getByLabelText('Minimum score')).toHaveValue(DEFAULT_MATCH_SETTINGS.minScore)
    await click('Save criteria')
    await waitFor(() => expect(onsettings).toHaveBeenLastCalledWith(DEFAULT_MATCH_SETTINGS))
  })

  it.each([
    ['Name', '0'],
    ['Minimum score', ''],
    ['Minimum score', '101'],
  ])('refuses %s = «%s» and saves nothing', async (label, value) => {
    const { onsettings } = await open()
    await type(screen.getByLabelText(label), value)
    await click('Save criteria')
    expect(await screen.findByRole('alert')).toHaveTextContent(/from 0 to 100/)
    expect(setMock).not.toHaveBeenCalled()
    expect(onsettings).not.toHaveBeenCalled()
  })
})

it.each(['es', 'en', 'pt', 'fr'] as const)('has every text in %s', (language) => {
  locale.set(language)
  const { exclusions } = excludePair(emptyAuthorityState(), 'Ana', 'Anna')
  renderPanel({ authorities: [JUAN, { id: 'j2', name: 'Juan Pérez' }], exclusions })
  expect(document.body.textContent).not.toMatch(/entity(Authorities|Match)\./)
})
