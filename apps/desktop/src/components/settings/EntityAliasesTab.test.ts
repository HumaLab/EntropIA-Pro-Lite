import { fireEvent, render, screen, waitFor, within } from '@testing-library/svelte'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import EntityAliasesTab from './EntityAliasesTab.svelte'
import { locale } from '$lib/i18n'

const { listMock, upsertMock, deleteMock, distinctValuesMock } = vi.hoisted(() => ({
  listMock: vi.fn(),
  upsertMock: vi.fn(),
  deleteMock: vi.fn(),
  distinctValuesMock: vi.fn(),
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
})

function rowOrder(): string[] {
  return screen
    .getAllByTestId(/^entity-alias-row-/)
    .map((element) => element.getAttribute('data-testid')?.replace('entity-alias-row-', '') ?? '')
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
    const input = screen.getByLabelText('Nombre canónico')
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
    await fireEvent.input(screen.getByLabelText('Nombre canónico'), {
      target: { value: 'Mdme. Cuevas' },
    })
    await fireEvent.click(screen.getByRole('button', { name: 'Guardar' }))

    expect(await screen.findByText(/ya es el nombre correcto/)).toBeInTheDocument()
    expect(screen.getByText(/desde esa otra mención/)).toBeInTheDocument()
    expect(screen.queryByText(/normalize to the same value/)).toBeNull()
    // The edit stays open with the typed value; the list is not reloaded.
    expect(screen.getByLabelText('Nombre canónico')).toHaveValue('Mdme. Cuevas')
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

  async function removeName(name: string, canonical = 'Roberto H. Crocitto'): Promise<void> {
    await fireEvent.click(
      screen.getByRole('button', { name: `Quitar ${name} de la sugerencia ${canonical}` })
    )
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
    const suggestion = await screen.findByTestId('entity-alias-suggestion-0')

    await chooseCanonical(suggestion, 'Roberto Crocitto')
    await removeName('Roberto H. Crocitto', 'Roberto Crocitto')

    expect(variantNames(suggestion)).toEqual(['Crocitto', 'Sr. Roberto Crocitto'])
    expect(
      screen.getByRole('button', { name: 'Aceptar la sugerencia Roberto Crocitto' })
    ).toBeInTheDocument()
    expect(await canonicalOptions(suggestion)).toEqual([
      'Crocitto',
      'Roberto Crocitto',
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
    expect(screen.queryByTestId('entity-alias-suggestion-0')).toBeNull()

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
