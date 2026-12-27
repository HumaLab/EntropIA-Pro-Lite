import { fireEvent, render, screen, waitFor, within } from '@testing-library/svelte'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import EntityAliasesTab from './EntityAliasesTab.svelte'
import {
  ENTITY_AUTHORITIES_SETTING,
  emptyAuthorityState,
  type Authority,
  type AuthorityState,
} from '$lib/entity-authorities'
import { DEFAULT_MATCH_SETTINGS } from '$lib/entity-match-score'
import { ENTITY_MATCH_SETTINGS_SETTING } from '$lib/entity-match-settings'
import { locale } from '$lib/i18n'

const {
  listMock,
  upsertMock,
  deleteMock,
  distinctValuesMock,
  contextMock,
  stored,
  settingsGetMock,
  settingsSetMock,
} = vi.hoisted(() => ({
  listMock: vi.fn(),
  upsertMock: vi.fn(),
  deleteMock: vi.fn(),
  distinctValuesMock: vi.fn(),
  contextMock: vi.fn(),
  /** The archive's `app_settings` rows. */
  stored: new Map<string, string>(),
  settingsGetMock: vi.fn(),
  settingsSetMock: vi.fn(),
}))

vi.mock('$lib/entity-match-context', () => ({ loadMatchContext: contextMock }))
vi.mock('$lib/settings', async (importOriginal) => ({
  ...(await importOriginal<typeof import('$lib/settings')>()),
  settingsGet: settingsGetMock,
  settingsSet: settingsSetMock,
}))

vi.mock('$lib/db', () => ({
  getStore: () => ({
    entityAliases: { list: listMock, upsert: upsertMock, delete: deleteMock },
    entities: { listDistinctValues: distinctValuesMock },
  }),
}))

type AliasRow = {
  id: string
  aliasKey: string
  alias: string
  canonical: string
  createdAt: number
  updatedAt: number
}

function row(
  id: string,
  alias: string,
  canonical: string,
  aliasKey = alias.toLowerCase()
): AliasRow {
  return { id, aliasKey, alias, canonical, createdAt: 1, updatedAt: 1 }
}

const ROWS = [
  row('a1', 'Mdme. Cuevas', 'Carmela Cuevas'),
  row('a2', 'Sra. Gómez', 'Ana Gómez'),
  row('a3', 'C. Cuevas', 'Carmela Cuevas'),
]

beforeEach(() => {
  locale.set('es')
  vi.clearAllMocks()
  listMock.mockResolvedValue(ROWS)
  distinctValuesMock.mockResolvedValue([])
  upsertMock.mockImplementation(
    async ({ alias, canonical }: { alias: string; canonical: string }) =>
      row('a9', alias, canonical)
  )
  deleteMock.mockResolvedValue(undefined)
  contextMock.mockResolvedValue(new Map())
  stored.clear()
  settingsGetMock.mockImplementation(async (key: string) => stored.get(key) ?? null)
  settingsSetMock.mockImplementation(async (key: string, value: string) => {
    stored.set(key, value)
  })
})

function savedState(): AuthorityState {
  const raw = stored.get(ENTITY_AUTHORITIES_SETTING)
  return raw ? JSON.parse(raw) : emptyAuthorityState()
}

/** Every discarded pair, each side in alphabetical order. */
function savedPairs(): string[] {
  return savedState()
    .exclusions.map(({ a, b }) => [a, b].sort().join(' | '))
    .sort()
}

function storeCatalogue(...authorities: (Partial<Authority> & { name: string })[]): void {
  const state = {
    ...emptyAuthorityState(),
    authorities: authorities.map((entry, index) => ({ id: `id${index}`, ...entry })),
  }
  stored.set(ENTITY_AUTHORITIES_SETTING, JSON.stringify(state))
}

function rowOrder(): string[] {
  return screen
    .getAllByTestId(/^entity-alias-row-/)
    .map((element) => element.getAttribute('data-testid')?.replace('entity-alias-row-', '') ?? '')
}

/** The canonical name being edited; the reference names have a field like it. */
function canonicalField(id: string): HTMLElement {
  const aliasRow = screen.getByTestId(`entity-alias-row-${id}`)
  return within(aliasRow).getByLabelText('Nombre canónico')
}

/** The names a suggestion would turn into aliases, in display order. */
function variantNames(suggestion: HTMLElement): string[] {
  return within(suggestion)
    .queryAllByTestId('entity-alias-suggestion-variant')
    .map((element) => element.textContent?.trim() ?? '')
}

describe('EntityAliasesTab', () => {
  it('lists every alias sorted by canonical name, then by alias', async () => {
    render(EntityAliasesTab)

    await waitFor(() => expect(listMock).toHaveBeenCalledOnce())
    // Ana Gómez first; then the two Carmela Cuevas rows, alias order.
    expect(await screen.findByTestId('entity-alias-row-a2')).toBeInTheDocument()
    expect(rowOrder()).toEqual(['a2', 'a3', 'a1'])
    expect(screen.getByText('Mdme. Cuevas')).toBeInTheDocument()
    expect(screen.getAllByText('Carmela Cuevas').length).toBeGreaterThan(0)
  })

  it('edits the canonical name through the repo and reloads the list', async () => {
    render(EntityAliasesTab)
    await screen.findByTestId('entity-alias-row-a1')

    await fireEvent.click(screen.getByTestId('entity-alias-edit-a1'))
    const input = canonicalField('a1')
    expect(input).toHaveValue('Carmela Cuevas')
    await fireEvent.input(input, { target: { value: 'Carmen Cuevas' } })
    await fireEvent.click(screen.getByRole('button', { name: 'Guardar' }))

    await waitFor(() => {
      expect(upsertMock).toHaveBeenCalledWith({
        alias: 'Mdme. Cuevas',
        canonical: 'Carmen Cuevas',
      })
    })
    // Edits refresh the shared resolver, like the dialog does: the refresh
    // reloads the list once and the tab reads it again right after.
    await waitFor(() => expect(listMock).toHaveBeenCalledTimes(3))
  })

  it('shows a readable message when the edit is rejected and keeps it open', async () => {
    upsertMock.mockRejectedValue(
      new Error(
        'Cannot alias "Mdme. Cuevas" to itself: alias and canonical normalize to the same value.'
      )
    )
    render(EntityAliasesTab)
    await screen.findByTestId('entity-alias-row-a1')

    await fireEvent.click(screen.getByTestId('entity-alias-edit-a1'))
    await fireEvent.input(canonicalField('a1'), {
      target: { value: 'Mdme. Cuevas' },
    })
    await fireEvent.click(screen.getByRole('button', { name: 'Guardar' }))

    expect(await screen.findByText(/ya es el nombre correcto/)).toBeInTheDocument()
    expect(screen.getByText(/desde esa otra mención/)).toBeInTheDocument()
    expect(screen.queryByText(/normalize to the same value/)).toBeNull()
    // The edit stays open with the typed value; the list is not reloaded.
    expect(canonicalField('a1')).toHaveValue('Mdme. Cuevas')
    expect(listMock).toHaveBeenCalledTimes(1)
  })

  it('asks for confirmation before deleting, then deletes and reloads', async () => {
    render(EntityAliasesTab)
    await screen.findByTestId('entity-alias-row-a1')

    await fireEvent.click(screen.getByTestId('entity-alias-delete-a1'))
    // The confirm step names the alias being removed.
    const dialog = await screen.findByRole('dialog')
    expect(within(dialog).getByText(/Mdme\. Cuevas/)).toBeInTheDocument()
    expect(deleteMock).not.toHaveBeenCalled()

    await fireEvent.click(within(dialog).getByRole('button', { name: 'Eliminar' }))

    await waitFor(() => expect(deleteMock).toHaveBeenCalledWith('a1'))
    await waitFor(() => expect(listMock).toHaveBeenCalledTimes(3))
  })

  it('deletes nothing when the confirmation is cancelled', async () => {
    render(EntityAliasesTab)
    await screen.findByTestId('entity-alias-row-a1')

    await fireEvent.click(screen.getByTestId('entity-alias-delete-a1'))
    const dialog = await screen.findByRole('dialog')
    await fireEvent.click(within(dialog).getByRole('button', { name: 'Cancelar' }))

    expect(deleteMock).not.toHaveBeenCalled()
    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull())
  })

  it('builds the row actions on IconButton and the edit actions on Button', async () => {
    render(EntityAliasesTab)
    await screen.findByTestId('entity-alias-row-a1')

    expect(screen.getByTestId('entity-alias-edit-a1')).toHaveClass('icon-button', 'icon-button--sm')
    expect(screen.getByTestId('entity-alias-delete-a1')).toHaveClass(
      'icon-button',
      'icon-button--sm'
    )

    await fireEvent.click(screen.getByTestId('entity-alias-edit-a1'))
    expect(screen.getByRole('button', { name: 'Guardar' })).toHaveClass('btn', 'btn--sm')
    expect(screen.getByRole('button', { name: 'Cancelar' })).toHaveClass('btn', 'btn--sm')
  })

  it('explains aliases in one sentence when the list is empty', async () => {
    listMock.mockResolvedValue([])
    render(EntityAliasesTab)

    expect(await screen.findByText(/Todavía no hay alias/)).toBeInTheDocument()
    expect(screen.queryByTestId(/^entity-alias-row-/)).toBeNull()
  })
})

describe('EntityAliasesTab suggestions (T5)', () => {
  const VALUES = [
    { value: 'Carmela Cuevas', mentions: 5 },
    { value: 'Mdme. Cuevas', mentions: 3 },
    { value: 'C. Cuevas', mentions: 2 },
  ]

  beforeEach(() => {
    listMock.mockResolvedValue([])
    distinctValuesMock.mockResolvedValue(VALUES)
  })

  it('lists each suggestion as canonical ← variants', async () => {
    render(EntityAliasesTab)

    const suggestion = await screen.findByTestId('entity-alias-suggestion-0')
    expect(within(suggestion).getByText('Carmela Cuevas')).toBeInTheDocument()
    expect(within(suggestion).getByText(/Mdme\. Cuevas/)).toBeInTheDocument()
    expect(within(suggestion).getByText(/C\. Cuevas/)).toBeInTheDocument()
    expect(distinctValuesMock).toHaveBeenCalledWith({ types: ['person'] })
  })

  it('accept creates one alias per variant, refreshes and removes the suggestion', async () => {
    render(EntityAliasesTab)
    await screen.findByTestId('entity-alias-suggestion-0')
    const before = listMock.mock.calls.length
    // After the accept the store lists the two new rows, so the recomputed
    // suggestions no longer include the accepted group.
    listMock.mockResolvedValue([
      {
        id: 'n1',
        aliasKey: 'c. cuevas',
        alias: 'C. Cuevas',
        canonical: 'Carmela Cuevas',
        createdAt: 1,
        updatedAt: 1,
      },
      {
        id: 'n2',
        aliasKey: 'mdme. cuevas',
        alias: 'Mdme. Cuevas',
        canonical: 'Carmela Cuevas',
        createdAt: 1,
        updatedAt: 1,
      },
    ])

    await fireEvent.click(screen.getByTestId('entity-alias-suggestion-accept-0'))

    await waitFor(() => expect(upsertMock).toHaveBeenCalledTimes(2))
    expect(upsertMock).toHaveBeenNthCalledWith(1, {
      alias: 'C. Cuevas',
      canonical: 'Carmela Cuevas',
    })
    expect(upsertMock).toHaveBeenNthCalledWith(2, {
      alias: 'Mdme. Cuevas',
      canonical: 'Carmela Cuevas',
    })
    // The accept refreshes the shared resolver and reloads the alias list.
    await waitFor(() => expect(listMock.mock.calls.length).toBeGreaterThan(before))
    await waitFor(() => expect(screen.queryByTestId('entity-alias-suggestion-0')).toBeNull())
  })

  it('lets the owner pick another name of the group as canonical before accepting', async () => {
    render(EntityAliasesTab)
    const suggestion = await screen.findByTestId('entity-alias-suggestion-0')

    await fireEvent.click(
      within(suggestion).getByRole('button', { name: /Nombre canónico.*Carmela Cuevas/ })
    )
    const options = screen.getAllByRole('menuitemradio')
    expect(options.map((option) => option.textContent?.trim())).toEqual([
      'Carmela Cuevas',
      'C. Cuevas',
      'Mdme. Cuevas',
    ])
    await fireEvent.click(screen.getByRole('menuitemradio', { name: 'Mdme. Cuevas' }))

    // The chosen name leaves the variants and the suggested one joins them.
    expect(variantNames(suggestion)).toEqual(['Carmela Cuevas', 'C. Cuevas'])
    await fireEvent.click(screen.getByTestId('entity-alias-suggestion-accept-0'))

    await waitFor(() => expect(upsertMock).toHaveBeenCalledTimes(2))
    expect(upsertMock).toHaveBeenNthCalledWith(1, {
      alias: 'Carmela Cuevas',
      canonical: 'Mdme. Cuevas',
    })
    expect(upsertMock).toHaveBeenNthCalledWith(2, {
      alias: 'C. Cuevas',
      canonical: 'Mdme. Cuevas',
    })
  })

  it('a refusal shows the readable message and keeps the suggestion', async () => {
    upsertMock.mockRejectedValue(
      new Error(
        'Cannot alias "Mdme. Cuevas" to itself: alias and canonical normalize to the same value.'
      )
    )
    render(EntityAliasesTab)
    await screen.findByTestId('entity-alias-suggestion-0')

    await fireEvent.click(screen.getByTestId('entity-alias-suggestion-accept-0'))

    expect(await screen.findByText(/ya es el nombre correcto/)).toBeInTheDocument()
    expect(screen.getByText(/desde esa otra mención/)).toBeInTheDocument()
    expect(screen.queryByText(/normalize to the same value/)).toBeNull()
    expect(screen.getByTestId('entity-alias-suggestion-0')).toBeInTheDocument()
  })

  it('builds the accept and discard actions on IconButton', async () => {
    render(EntityAliasesTab)
    await screen.findByTestId('entity-alias-suggestion-0')

    for (const id of ['entity-alias-suggestion-accept-0', 'entity-alias-suggestion-discard-0']) {
      expect(screen.getByTestId(id)).toHaveClass('icon-button', 'icon-button--sm')
    }
  })

  it('discard hides the suggestion for the session', async () => {
    render(EntityAliasesTab)
    await screen.findByTestId('entity-alias-suggestion-0')

    await fireEvent.click(screen.getByTestId('entity-alias-suggestion-discard-0'))

    await waitFor(() => expect(screen.queryByTestId('entity-alias-suggestion-0')).toBeNull())
    expect(upsertMock).not.toHaveBeenCalled()
  })
})

describe('EntityAliasesTab: removing single names from a suggestion', () => {
  const CROCITTO = [
    { value: 'Roberto H. Crocitto', mentions: 5 },
    { value: 'Roberto Crocitto', mentions: 4 },
    { value: 'Sr. Roberto Crocitto', mentions: 2 },
    { value: 'Crocitto', mentions: 1 },
    // Same normalized name as the row above: both counts belong to it.
    { value: 'CROCITTO', mentions: 3 },
  ]

  beforeEach(() => {
    listMock.mockResolvedValue([])
    distinctValuesMock.mockResolvedValue(CROCITTO)
  })

  /** Removes a name and waits until the discarded match is saved. */
  async function removeName(name: string, canonical = 'Roberto H. Crocitto'): Promise<void> {
    const label = `Quitar ${name} de la sugerencia ${canonical}`
    await fireEvent.click(screen.getByRole('button', { name: label }))
    await waitFor(() => expect(screen.queryByRole('button', { name: label })).toBeNull())
  }

  async function chooseCanonical(suggestion: HTMLElement, name: string): Promise<void> {
    await fireEvent.click(within(suggestion).getByRole('button', { name: /^Nombre canónico/ }))
    await fireEvent.click(screen.getByRole('menuitemradio', { name }))
  }

  async function canonicalOptions(suggestion: HTMLElement): Promise<string[]> {
    await fireEvent.click(within(suggestion).getByRole('button', { name: /^Nombre canónico/ }))
    return screen.getAllByRole('menuitemradio').map((option) => option.textContent?.trim() ?? '')
  }

  it('removes one name, also from the canonical menu, and accepts only the rest', async () => {
    render(EntityAliasesTab)
    const suggestion = await screen.findByTestId('entity-alias-suggestion-0')
    expect(variantNames(suggestion)).toEqual([
      'Crocitto',
      'Roberto Crocitto',
      'Sr. Roberto Crocitto',
    ])
    expect(within(suggestion).getByText('15 menciones')).toBeInTheDocument()

    await removeName('Crocitto')

    expect(variantNames(suggestion)).toEqual(['Roberto Crocitto', 'Sr. Roberto Crocitto'])
    expect(within(suggestion).getByText('11 menciones')).toBeInTheDocument()
    expect(upsertMock).not.toHaveBeenCalled()
    expect(deleteMock).not.toHaveBeenCalled()
    expect(await canonicalOptions(suggestion)).toEqual([
      'Roberto H. Crocitto',
      'Roberto Crocitto',
      'Sr. Roberto Crocitto',
    ])

    await fireEvent.click(screen.getByTestId('entity-alias-suggestion-accept-0'))
    await waitFor(() => expect(listMock.mock.calls.length).toBeGreaterThan(1))
    expect(upsertMock.mock.calls.map(([input]) => input)).toEqual([
      { alias: 'Roberto Crocitto', canonical: 'Roberto H. Crocitto' },
      { alias: 'Sr. Roberto Crocitto', canonical: 'Roberto H. Crocitto' },
    ])
  })

  it('hides the group when its last name is removed', async () => {
    render(EntityAliasesTab)
    await screen.findByTestId('entity-alias-suggestion-0')

    await removeName('Crocitto')
    await removeName('Roberto Crocitto')
    await removeName('Sr. Roberto Crocitto')

    expect(screen.queryByTestId('entity-alias-suggestion-0')).toBeNull()
    expect(screen.getByText(/Sin sugerencias por ahora/)).toBeInTheDocument()
    expect(upsertMock).not.toHaveBeenCalled()
  })

  it('removes the originally suggested name once another canonical is chosen', async () => {
    render(EntityAliasesTab)
    await chooseCanonical(
      await screen.findByTestId('entity-alias-suggestion-0'),
      'Roberto Crocitto'
    )
    await removeName('Roberto H. Crocitto', 'Roberto Crocitto')
    const suggestion = screen.getByTestId('entity-alias-suggestion-0')

    expect(variantNames(suggestion)).toEqual(['Crocitto', 'Sr. Roberto Crocitto'])
    expect(
      screen.getByRole('button', { name: 'Aceptar la sugerencia Roberto Crocitto' })
    ).toBeInTheDocument()
    expect(await canonicalOptions(suggestion)).toEqual([
      'Roberto Crocitto',
      'Crocitto',
      'Sr. Roberto Crocitto',
    ])

    await fireEvent.click(screen.getByTestId('entity-alias-suggestion-accept-0'))
    await waitFor(() => expect(listMock.mock.calls.length).toBeGreaterThan(1))
    expect(upsertMock.mock.calls.map(([input]) => input)).toEqual([
      { alias: 'Crocitto', canonical: 'Roberto Crocitto' },
      { alias: 'Sr. Roberto Crocitto', canonical: 'Roberto Crocitto' },
    ])
  })

  it('keeps a name removed when the canonical changes and after a reload', async () => {
    listMock.mockResolvedValue(ROWS)
    render(EntityAliasesTab)
    const suggestion = await screen.findByTestId('entity-alias-suggestion-0')

    await removeName('Crocitto')
    await chooseCanonical(suggestion, 'Sr. Roberto Crocitto')
    expect(variantNames(suggestion)).toEqual(['Roberto H. Crocitto', 'Roberto Crocitto'])

    // Deleting an alias reloads the list and recomputes the suggestions.
    await fireEvent.click(screen.getByTestId('entity-alias-delete-a1'))
    const dialog = await screen.findByRole('dialog')
    await fireEvent.click(within(dialog).getByRole('button', { name: 'Eliminar' }))
    await waitFor(() => expect(distinctValuesMock).toHaveBeenCalledTimes(2))

    expect(variantNames(await screen.findByTestId('entity-alias-suggestion-0'))).toEqual([
      'Roberto H. Crocitto',
      'Roberto Crocitto',
    ])
  })

  it('still discards the whole group after its original canonical was removed', async () => {
    listMock.mockResolvedValue(ROWS)
    render(EntityAliasesTab)
    const suggestion = await screen.findByTestId('entity-alias-suggestion-0')
    await chooseCanonical(suggestion, 'Roberto Crocitto')
    await removeName('Roberto H. Crocitto', 'Roberto Crocitto')

    await fireEvent.click(screen.getByTestId('entity-alias-suggestion-discard-0'))
    await waitFor(() => expect(screen.queryByTestId('entity-alias-suggestion-0')).toBeNull())

    await fireEvent.click(screen.getByTestId('entity-alias-delete-a1'))
    const dialog = await screen.findByRole('dialog')
    await fireEvent.click(within(dialog).getByRole('button', { name: 'Eliminar' }))
    await waitFor(() => expect(distinctValuesMock).toHaveBeenCalledTimes(2))
    expect(await screen.findByText(/Sin sugerencias por ahora/)).toBeInTheDocument()
  })

  it.each([
    ['es', 'Quitar Crocitto de la sugerencia Roberto H. Crocitto'],
    ['en', 'Remove Crocitto from the suggestion Roberto H. Crocitto'],
    ['fr', 'Retirer Crocitto de la suggestion Roberto H. Crocitto'],
    ['pt', 'Remover Crocitto da sugestão Roberto H. Crocitto'],
  ] as const)('labels the remove control in %s', async (language, name) => {
    locale.set(language)
    render(EntityAliasesTab)
    expect(await screen.findByRole('button', { name })).toBeInTheDocument()
  })
})

describe('EntityAliasesTab: adding manual variants to a suggestion', () => {
  const CANONICAL = 'Roberto H. Crocitto'
  const VALUES = [
    { value: CANONICAL, mentions: 5 },
    { value: 'Roberto Crocitto', mentions: 4 },
    { value: 'Carmela Cuevas', mentions: 3 },
    { value: 'C. Cuevas', mentions: 1 },
  ]

  beforeEach(() => {
    listMock.mockResolvedValue(ROWS.slice(1, 2))
    distinctValuesMock.mockResolvedValue(VALUES)
  })

  function field(canonical = CANONICAL): HTMLElement {
    return screen.getByRole('textbox', { name: `Nueva variante para la sugerencia ${canonical}` })
  }

  async function type(name: string, canonical = CANONICAL): Promise<void> {
    await fireEvent.input(field(canonical), { target: { value: name } })
  }

  async function add(name: string, canonical = CANONICAL): Promise<void> {
    await type(name, canonical)
    await fireEvent.click(
      screen.getByRole('button', { name: `Agregar variante a la sugerencia ${canonical}` })
    )
  }

  async function remove(name: string): Promise<void> {
    const label = `Quitar ${name} de la sugerencia ${CANONICAL}`
    await fireEvent.click(screen.getByRole('button', { name: label }))
    await waitFor(() => expect(screen.queryByRole('button', { name: label })).toBeNull())
  }

  async function reloadByDeletingAlias(): Promise<void> {
    const loads = distinctValuesMock.mock.calls.length
    await fireEvent.click(screen.getByTestId('entity-alias-delete-a2'))
    const dialog = await screen.findByRole('dialog')
    await fireEvent.click(within(dialog).getByRole('button', { name: 'Eliminar' }))
    await waitFor(() => expect(distinctValuesMock).toHaveBeenCalledTimes(loads + 1))
  }

  it('adds an undetected variant, writes nothing until accept, then saves it', async () => {
    render(EntityAliasesTab)
    const suggestion = await screen.findByTestId('entity-alias-suggestion-0')

    await add('  Roberto   Crossitto ')

    expect(variantNames(suggestion)).toEqual(['Roberto Crocitto', 'Roberto Crossitto'])
    expect(field()).toHaveValue('')
    expect(upsertMock).not.toHaveBeenCalled()

    await fireEvent.click(screen.getByTestId('entity-alias-suggestion-accept-0'))
    await waitFor(() => expect(distinctValuesMock).toHaveBeenCalledTimes(2))
    expect(upsertMock.mock.calls.map(([input]) => input)).toEqual([
      { alias: 'Roberto Crocitto', canonical: CANONICAL },
      { alias: 'Roberto Crossitto', canonical: CANONICAL },
    ])
    // Accepted drafts are spent: a group suggested again starts without them.
    expect(variantNames(await screen.findByTestId('entity-alias-suggestion-0'))).toEqual([
      'Roberto Crocitto',
    ])
  })

  it('adds with the form submit and offers the manual name as canonical', async () => {
    render(EntityAliasesTab)
    const suggestion = await screen.findByTestId('entity-alias-suggestion-0')
    await type('Crossitto')
    await fireEvent.submit(field().closest('form')!)

    await fireEvent.click(within(suggestion).getByRole('button', { name: /^Nombre canónico/ }))
    await fireEvent.click(screen.getByRole('menuitemradio', { name: 'Crossitto' }))
    expect(variantNames(suggestion)).toEqual([CANONICAL, 'Roberto Crocitto'])
  })

  it.each([
    ['an empty name', '   ', 'El alias no puede estar vacío.'],
    [
      'the canonical, normalized',
      ' ROBERTO  h. crocitto ',
      `«ROBERTO h. crocitto» ya está en la sugerencia ${CANONICAL}.`,
    ],
    [
      'a variant of the group',
      'roberto crocitto',
      `«roberto crocitto» ya está en la sugerencia ${CANONICAL}.`,
    ],
    [
      'a name of another group',
      'c. cuevas',
      '«c. cuevas» ya está en la sugerencia Carmela Cuevas.',
    ],
    [
      'an existing alias',
      'SRA.  Gómez',
      '«SRA. Gómez» ya es un alias de Ana Gómez. Para cambiarlo, editalo en la lista de alias.',
    ],
    [
      'the canonical name of an existing alias',
      'ana gómez',
      '«ana gómez» ya se usa como nombre canónico de otra entrada: cada unión se decide por separado.',
    ],
  ])('rejects %s and keeps the typed text', async (_case, typed, message) => {
    render(EntityAliasesTab)
    const suggestion = await screen.findByTestId('entity-alias-suggestion-0')

    await add(typed)

    expect(within(suggestion).getByRole('alert')).toHaveTextContent(message)
    expect(field()).toHaveValue(typed)
    expect(variantNames(suggestion)).toEqual(['Roberto Crocitto'])
    expect(upsertMock).not.toHaveBeenCalled()

    await type('Crossitto')
    expect(within(suggestion).queryByRole('alert')).toBeNull()
  })

  it('rejects a draft that was already added', async () => {
    render(EntityAliasesTab)
    const suggestion = await screen.findByTestId('entity-alias-suggestion-0')
    await add('Crossitto')
    await add('CROSSITTO')
    expect(within(suggestion).getByRole('alert')).toHaveTextContent('«CROSSITTO» ya está')
    expect(variantNames(suggestion)).toEqual(['Roberto Crocitto', 'Crossitto'])
  })

  it('removes a manual draft without rejecting it: it can be added again', async () => {
    render(EntityAliasesTab)
    const suggestion = await screen.findByTestId('entity-alias-suggestion-0')
    await add('Crossitto')
    await remove('Crossitto')
    expect(variantNames(suggestion)).toEqual(['Roberto Crocitto'])

    await add('Crossitto')
    expect(variantNames(suggestion)).toEqual(['Roberto Crocitto', 'Crossitto'])
    expect(upsertMock).not.toHaveBeenCalled()
    expect(deleteMock).not.toHaveBeenCalled()
  })

  it('brings back a removed detected name when it is typed again', async () => {
    render(EntityAliasesTab)
    const suggestion = await screen.findByTestId('entity-alias-suggestion-0')
    await add('Crossitto')
    await remove('Roberto Crocitto')
    expect(savedPairs()).toEqual(['Roberto Crocitto | Roberto H. Crocitto'])

    await add('roberto crocitto')
    await waitFor(() => expect(variantNames(suggestion)).toEqual(['Roberto Crocitto', 'Crossitto']))
    expect(savedPairs()).toEqual([])
  })

  it('keeps drafts and unfinished text after a reload', async () => {
    render(EntityAliasesTab)
    await screen.findByTestId('entity-alias-suggestion-0')
    await add('Crossitto')
    await type('Croccitto')

    await reloadByDeletingAlias()

    expect(variantNames(await screen.findByTestId('entity-alias-suggestion-0'))).toEqual([
      'Roberto Crocitto',
      'Crossitto',
    ])
    expect(field()).toHaveValue('Croccitto')
  })

  it('keeps drafts when a reload no longer detects their group', async () => {
    render(EntityAliasesTab)
    await screen.findByTestId('entity-alias-suggestion-0')
    await add('Crossitto')
    distinctValuesMock.mockResolvedValue(VALUES.slice(0, 1))

    await reloadByDeletingAlias()

    const suggestion = await screen.findByTestId('entity-alias-suggestion-0')
    expect(within(suggestion).getByText(CANONICAL)).toBeInTheDocument()
    expect(variantNames(suggestion)).toEqual(['Crossitto'])
  })

  it('never retargets an alias created elsewhere after the draft was added', async () => {
    render(EntityAliasesTab)
    const suggestion = await screen.findByTestId('entity-alias-suggestion-0')
    await add('Crossitto')
    // For example, another device synced it in the meantime.
    listMock.mockResolvedValue([row('a7', 'Crossitto', 'Juan Crossitto')])

    await fireEvent.click(screen.getByTestId('entity-alias-suggestion-accept-0'))

    expect(await screen.findByRole('alert')).toHaveTextContent(
      '«Crossitto» ya es un alias de Juan Crossitto.'
    )
    expect(upsertMock).not.toHaveBeenCalled()
    expect(variantNames(suggestion)).toEqual(['Roberto Crocitto', 'Crossitto'])
  })

  it('asks to finish a typed variant before accepting', async () => {
    render(EntityAliasesTab)
    const suggestion = await screen.findByTestId('entity-alias-suggestion-0')
    await type('Crossitto')
    await fireEvent.click(screen.getByTestId('entity-alias-suggestion-accept-0'))
    expect(within(suggestion).getByRole('alert')).toHaveTextContent(
      'Agregá esta variante o vaciá el campo antes de aceptar.'
    )
    expect(upsertMock).not.toHaveBeenCalled()
  })

  it('discarding the group drops its drafts', async () => {
    render(EntityAliasesTab)
    await screen.findByTestId('entity-alias-suggestion-0')
    await add('Crossitto')
    await fireEvent.click(screen.getByTestId('entity-alias-suggestion-discard-0'))
    await waitFor(() => expect(screen.queryByText('Crossitto')).toBeNull())
    // Only the detected association is remembered, never the typed name.
    expect(savedPairs()).toEqual(['Roberto Crocitto | Roberto H. Crocitto'])

    await reloadByDeletingAlias()
    await screen.findByTestId('entity-alias-suggestion-0')
    expect(screen.queryByText('Crossitto')).toBeNull()
    expect(upsertMock).not.toHaveBeenCalled()
  })

  it.each([
    ['es', 'Nueva variante para la sugerencia', 'Agregar variante'],
    ['en', 'New variant for the suggestion', 'Add variant'],
    ['fr', 'Nouvelle variante pour la suggestion', 'Ajouter la variante'],
    ['pt', 'Nova variante para a sugestão', 'Adicionar variante'],
  ] as const)('localizes the form in %s', async (language, label, button) => {
    locale.set(language)
    render(EntityAliasesTab)
    const suggestion = await screen.findByTestId('entity-alias-suggestion-0')
    expect(
      within(suggestion).getByRole('textbox', { name: `${label} ${CANONICAL}` })
    ).toBeInTheDocument()
    expect(within(suggestion).getByText(button)).toBeInTheDocument()
  })
})

describe('EntityAliasesTab: scored suggestions', () => {
  const at = (name: string, year: number) => ({ name, activity: { from: year, to: year } })

  beforeEach(() => {
    listMock.mockResolvedValue([])
    distinctValuesMock.mockResolvedValue([
      { value: 'Crosito', mentions: 3 },
      { value: 'Ana Gómez', mentions: 1 },
    ])
  })

  function leftOut(suggestion: HTMLElement): string[] {
    return within(suggestion)
      .queryAllByTestId('entity-alias-suggestion-left-out')
      .map((element) => element.textContent?.trim() ?? '')
  }

  async function firstSuggestion(): Promise<HTMLElement> {
    return screen.findByTestId('entity-alias-suggestion-0')
  }

  async function chooseCanonical(suggestion: HTMLElement, name: string): Promise<void> {
    await fireEvent.click(within(suggestion).getByRole('button', { name: /^Nombre canónico/ }))
    await fireEvent.click(screen.getByRole('menuitemradio', { name }))
  }

  async function addManual(suggestion: HTMLElement, name: string): Promise<void> {
    await fireEvent.input(within(suggestion).getByRole('textbox'), { target: { value: name } })
    await fireEvent.click(within(suggestion).getByRole('button', { name: /^Agregar variante/ }))
  }

  it('suggests a misspelled mention for a reference name, explains it and saves on accept', async () => {
    storeCatalogue({ name: 'Juan Crossitto' })
    render(EntityAliasesTab)
    const suggestion = await firstSuggestion()

    expect(variantNames(suggestion)).toEqual(['Crosito'])
    expect(within(suggestion).getByLabelText(/^Puntaje \d+: Crosito/)).toHaveAccessibleName(
      /Crosito como variante de Juan Crossitto/
    )
    expect(within(suggestion).getByTestId('entity-match-factor-name')).toHaveAttribute(
      'data-effect',
      'for'
    )
    expect(upsertMock).not.toHaveBeenCalled()

    await fireEvent.click(screen.getByTestId('entity-alias-suggestion-accept-0'))
    await waitFor(() => expect(upsertMock).toHaveBeenCalledOnce())
    expect(upsertMock).toHaveBeenCalledWith({ alias: 'Crosito', canonical: 'Juan Crossitto' })
  })

  it('recomputes when a reference name is added in the panel', async () => {
    render(EntityAliasesTab)
    await screen.findByText(/Sin sugerencias por ahora/)

    const name = screen.getByLabelText('Nombre canónico')
    await fireEvent.input(name, { target: { value: 'Juan Crossitto' } })
    await fireEvent.submit(name.closest('form')!)

    expect(variantNames(await firstSuggestion())).toEqual(['Crosito'])
    expect(savedState().authorities).toMatchObject([{ name: 'Juan Crossitto' }])
  })

  it('applies the stored minimum score', async () => {
    storeCatalogue({ name: 'Juan Crossitto' })
    stored.set(
      ENTITY_MATCH_SETTINGS_SETTING,
      JSON.stringify({ ...DEFAULT_MATCH_SETTINGS, minScore: 100 })
    )
    render(EntityAliasesTab)
    expect(await screen.findByText(/Sin sugerencias por ahora/)).toBeInTheDocument()
  })

  it('counts the context of both names', async () => {
    storeCatalogue({ name: 'Juan Crossitto' })
    const evidence = { documents: ['d1'], relations: [], places: ['rosario'] }
    contextMock.mockResolvedValue(
      new Map([
        ['juan crossitto', { name: 'Juan Crossitto', ...evidence }],
        ['crosito', { name: 'Crosito', ...evidence }],
      ])
    )
    render(EntityAliasesTab)
    const suggestion = await firstSuggestion()
    for (const factor of ['places', 'documents']) {
      expect(within(suggestion).getByTestId(`entity-match-factor-${factor}`)).toHaveAttribute(
        'data-effect',
        'for'
      )
    }
  })

  it('remembers a removed name and a discarded group after closing the tab', async () => {
    distinctValuesMock.mockResolvedValue([
      { value: 'Roberto H. Crocitto', mentions: 5 },
      { value: 'Roberto Crocitto', mentions: 4 },
      { value: 'Crocitto', mentions: 1 },
    ])
    const first = render(EntityAliasesTab)
    await firstSuggestion()
    await fireEvent.click(screen.getByRole('button', { name: /^Quitar Crocitto de/ }))
    await waitFor(() =>
      expect(savedPairs()).toEqual([
        'Crocitto | Roberto Crocitto',
        'Crocitto | Roberto H. Crocitto',
      ])
    )
    first.unmount()

    const second = render(EntityAliasesTab)
    expect(variantNames(await firstSuggestion())).toEqual(['Roberto Crocitto'])
    await fireEvent.click(screen.getByTestId('entity-alias-suggestion-discard-0'))
    await waitFor(() => expect(screen.queryByTestId('entity-alias-suggestion-0')).toBeNull())
    expect(savedState().exclusions.filter(({ groupId }) => groupId)).toHaveLength(1)
    second.unmount()

    render(EntityAliasesTab)
    expect(await screen.findByText(/Sin sugerencias por ahora/)).toBeInTheDocument()

    // The panel gives the group back.
    await fireEvent.click(
      screen.getByRole('button', {
        name: /^Volver a sugerir: .*Roberto H\. Crocitto.*Roberto Crocitto/,
      })
    )
    expect(variantNames(await firstSuggestion())).toEqual(['Roberto Crocitto'])
    expect(upsertMock).not.toHaveBeenCalled()
  })

  it('keeps the suggestion and says so when a discard cannot be saved', async () => {
    storeCatalogue({ name: 'Juan Crossitto' })
    render(EntityAliasesTab)
    const suggestion = await firstSuggestion()
    settingsSetMock.mockRejectedValue(new Error('disk full'))

    await fireEvent.click(within(suggestion).getByRole('button', { name: /^Quitar Crosito/ }))
    expect(await screen.findByRole('alert')).toHaveTextContent(/No se pudo guardar.*disk full/)
    await fireEvent.click(screen.getByTestId('entity-alias-suggestion-discard-0'))
    await waitFor(() => expect(settingsSetMock).toHaveBeenCalledTimes(2))
    expect(variantNames(await firstSuggestion())).toEqual(['Crosito'])
    expect(savedPairs()).toEqual([])
  })

  it('refuses a typed name whose known period is incompatible', async () => {
    storeCatalogue(at('Juan Crossitto', 1850), at('J. Crossitto', 2002))
    render(EntityAliasesTab)
    const suggestion = await firstSuggestion()

    await addManual(suggestion, 'J. Crossitto')
    expect(within(suggestion).getByRole('alert')).toHaveTextContent(
      '«J. Crossitto» no puede ser Juan Crossitto: hay 152 años entre sus actividades conocidas.'
    )
    expect(variantNames(suggestion)).not.toContain('J. Crossitto')
  })

  it('leaves out a name vetoed by the canonical chosen by hand', async () => {
    distinctValuesMock.mockResolvedValue([])
    // Each is close enough to the suggested canonical, but not to each other.
    storeCatalogue(
      at('Juan A. Crossitto', 1900),
      at('Juan Crossitto', 1850),
      at('J. Crossitto', 1950)
    )
    render(EntityAliasesTab)
    const suggestion = await firstSuggestion()
    expect(leftOut(suggestion)).toEqual(['J. Crossitto', 'Juan Crossitto'])

    await chooseCanonical(suggestion, 'Juan Crossitto')
    expect(leftOut(suggestion)).toEqual(['J. Crossitto'])
    expect(within(suggestion).getByText(/épocas son incompatibles/)).toBeInTheDocument()

    await fireEvent.click(screen.getByTestId('entity-alias-suggestion-accept-0'))
    await waitFor(() => expect(upsertMock).toHaveBeenCalled())
    await waitFor(() => expect(distinctValuesMock).toHaveBeenCalledTimes(2))
    expect(upsertMock.mock.calls.map(([input]) => input.alias)).not.toContain('J. Crossitto')
  })

  it('merges a name that fits two people only after the owner says which', async () => {
    storeCatalogue({ name: 'Juan Crossitto' }, { name: 'Pedro Crossitto' })
    render(EntityAliasesTab)
    const suggestion = await firstSuggestion()
    expect(leftOut(suggestion)).toEqual(['Crosito'])
    expect(within(suggestion).getByText(/también podría ser Pedro Crossitto/)).toBeInTheDocument()
    expect(screen.getByTestId('entity-alias-suggestion-accept-0')).toBeDisabled()

    await fireEvent.click(
      within(suggestion).getByRole('button', { name: 'Incluir Crosito: es Juan Crossitto' })
    )
    expect(variantNames(suggestion)).toEqual(['Crosito'])
    await fireEvent.click(screen.getByTestId('entity-alias-suggestion-accept-0'))
    await waitFor(() =>
      expect(upsertMock).toHaveBeenCalledWith({ alias: 'Crosito', canonical: 'Juan Crossitto' })
    )
  })

  it('does not join two different people through a shorter canonical', async () => {
    storeCatalogue({ name: 'J. Crossitto' })
    distinctValuesMock.mockResolvedValue([
      { value: 'Juan Crossitto', mentions: 2 },
      { value: 'José Crossitto', mentions: 1 },
    ])
    render(EntityAliasesTab)
    const suggestion = await firstSuggestion()
    expect(leftOut(suggestion)).toEqual(['José Crossitto', 'Juan Crossitto'])
    expect(screen.getByTestId('entity-alias-suggestion-accept-0')).toBeDisabled()

    await fireEvent.click(
      within(suggestion).getByRole('button', { name: 'Incluir Juan Crossitto: es J. Crossitto' })
    )
    expect(variantNames(suggestion)).toEqual(['Juan Crossitto'])
    expect(leftOut(suggestion)).toEqual(['José Crossitto'])
  })

  it('never joins incompatible periods through a canonical without years', async () => {
    storeCatalogue(
      { name: 'Juan Alberto Crossitto' },
      at('Juan Crossitto', 1850),
      at('J. Crossitto', 2002)
    )
    distinctValuesMock.mockResolvedValue([])
    // The first one was accepted before.
    listMock.mockResolvedValue([row('a7', 'Juan Crossitto', 'Juan Alberto Crossitto')])
    render(EntityAliasesTab)
    const suggestion = await firstSuggestion()
    expect(leftOut(suggestion)).toEqual(['J. Crossitto'])
    expect(within(suggestion).queryByRole('button', { name: /^Incluir/ })).toBeNull()
    expect(screen.getByTestId('entity-alias-suggestion-accept-0')).toBeDisabled()
  })

  it('never merges into a name that several reference people share', async () => {
    storeCatalogue(at('Juan Crossitto', 1850), at('Juan Crossitto', 1990))
    render(EntityAliasesTab)
    await firstSuggestion()
    expect(screen.getByTestId('entity-alias-suggestion-homonyms')).toHaveTextContent(
      'hay 2 personas llamadas «Juan Crossitto»'
    )
    expect(screen.getByTestId('entity-alias-suggestion-accept-0')).toBeDisabled()
    await fireEvent.click(screen.getByTestId('entity-alias-suggestion-accept-0'))
    expect(upsertMock).not.toHaveBeenCalled()
  })

  it('leaves out a typed name that several reference people share', async () => {
    storeCatalogue({ name: 'Juan Crossitto' }, { name: 'Tito' }, { name: 'Tito' })
    render(EntityAliasesTab)
    const suggestion = await firstSuggestion()
    await addManual(suggestion, 'Tito')
    expect(leftOut(suggestion)).toEqual(['Tito'])
    expect(variantNames(suggestion)).toEqual(['Crosito'])
  })

  it('never retargets a detected name that became an alias meanwhile', async () => {
    storeCatalogue({ name: 'Juan Crossitto' })
    render(EntityAliasesTab)
    await firstSuggestion()
    listMock.mockResolvedValue([row('a7', 'Crosito', 'Luis Crosito')])

    await fireEvent.click(screen.getByTestId('entity-alias-suggestion-accept-0'))
    expect(await screen.findByRole('alert')).toHaveTextContent(
      '«Crosito» ya es un alias de Luis Crosito.'
    )
    expect(upsertMock).not.toHaveBeenCalled()
  })

  it('shows no suggestions while the discarded matches cannot be read, and can retry', async () => {
    storeCatalogue({ name: 'Juan Crossitto' })
    const valid = stored.get(ENTITY_AUTHORITIES_SETTING)!
    stored.set(ENTITY_AUTHORITIES_SETTING, '{broken')
    listMock.mockResolvedValue(ROWS)
    render(EntityAliasesTab)

    expect(await screen.findByRole('alert')).toHaveTextContent(/no se muestran sugerencias/)
    expect(screen.getByTestId('entity-alias-row-a1')).toBeInTheDocument()
    expect(screen.queryByTestId('entity-alias-suggestion-0')).toBeNull()
    expect(screen.queryByText('Nombres de referencia')).toBeNull()
    expect(settingsSetMock).not.toHaveBeenCalled()

    stored.set(ENTITY_AUTHORITIES_SETTING, valid)
    await fireEvent.click(await screen.findByRole('button', { name: 'Reintentar' }))
    expect(variantNames(await firstSuggestion())).toEqual(['Crosito'])
    expect(screen.queryByRole('alert')).toBeNull()
  })

  it('falls back to the initial criteria with a warning, and the panel repairs them', async () => {
    storeCatalogue({ name: 'Juan Crossitto' })
    stored.set(ENTITY_MATCH_SETTINGS_SETTING, '{"weights":{}}')
    render(EntityAliasesTab)

    expect(await screen.findByRole('alert')).toHaveTextContent(/criterios de coincidencia/)
    expect(variantNames(await firstSuggestion())).toEqual(['Crosito'])

    await fireEvent.click(screen.getByRole('button', { name: 'Guardar criterios' }))
    await waitFor(() => expect(screen.queryByRole('alert')).toBeNull())
    expect(JSON.parse(stored.get(ENTITY_MATCH_SETTINGS_SETTING)!)).toEqual(DEFAULT_MATCH_SETTINGS)
  })

  it('still suggests by name when the context cannot be read', async () => {
    storeCatalogue({ name: 'Juan Crossitto' })
    contextMock.mockRejectedValue(new Error('database is locked'))
    render(EntityAliasesTab)
    expect(variantNames(await firstSuggestion())).toEqual(['Crosito'])
    expect(screen.getByText(/No se pudo leer el contexto/)).toBeInTheDocument()
  })

  it.each([
    ['en', /as a variant of Juan Crossitto/],
    ['fr', /comme variante de Juan Crossitto/],
    ['pt', /como variante de Juan Crossitto/],
  ] as const)('labels the score in %s', async (language, label) => {
    locale.set(language)
    storeCatalogue({ name: 'Juan Crossitto' })
    render(EntityAliasesTab)
    expect(within(await firstSuggestion()).getByLabelText(label)).toBeInTheDocument()
  })
})
