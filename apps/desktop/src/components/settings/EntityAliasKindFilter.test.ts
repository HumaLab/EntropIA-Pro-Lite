import { fireEvent, render, screen, waitFor, within } from '@testing-library/svelte'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import type { AliasKind } from '$lib/entity-alias-kinds'
import { locale } from '$lib/i18n'
import EntityAliasesTab from './EntityAliasesTab.svelte'

const mocks = vi.hoisted(() => ({
  list: vi.fn(),
  upsert: vi.fn(),
  remove: vi.fn(),
  kinds: vi.fn(),
  geo: vi.fn(),
}))

vi.mock('$lib/entity-alias-kinds', () => ({ loadAliasKinds: mocks.kinds }))
vi.mock('$lib/tauri-db-client', () => ({ createTauriDbClient: () => ({ select: async () => [] }) }))
vi.mock('$lib/entity-match-context', async (importOriginal) => ({
  ...(await importOriginal<typeof import('$lib/entity-match-context')>()),
  loadMatchContext: async () => new Map(),
}))
vi.mock('$lib/entity-geo', () => ({ geoEntries: mocks.geo }))
vi.mock('$lib/settings', async (importOriginal) => ({
  ...(await importOriginal<typeof import('$lib/settings')>()),
  settingsGet: async () => null,
  settingsSet: async () => undefined,
}))
vi.mock('$lib/db', () => ({
  getStore: () => ({
    entityAliases: { list: mocks.list, upsert: mocks.upsert, delete: mocks.remove },
    entities: { listDistinctValues: async () => [] },
  }),
}))

interface Row {
  id: string
  aliasKey: string
  alias: string
  canonical: string
}
type Kinds = Map<string, Set<AliasKind>>

const row = (alias: string, canonical: string): Row => ({
  id: alias,
  aliasKey: alias.toLowerCase(),
  alias,
  canonical,
})

/** What the archive holds, and the types of each alias. */
let rows: Row[]
let types: Record<string, AliasKind[]>

const kindsOf = (asked: readonly { id: string }[]): Kinds =>
  new Map(asked.filter(({ id }) => types[id]).map(({ id }) => [id, new Set(types[id])]))

beforeEach(() => {
  locale.set('es')
  vi.clearAllMocks()
  mocks.geo.mockReturnValue([])
  rows = [
    row('Bs. As.', 'Buenos Aires'),
    row('Mdme. Cuevas', 'Carmela Cuevas'),
    row('Rosario', 'Rosario Vera'),
    row('Xyz', 'Zeta'),
  ]
  types = {
    'Bs. As.': ['place'],
    'Mdme. Cuevas': ['person'],
    Rosario: ['person', 'place'],
    Xyz: ['other'],
  }
  mocks.list.mockImplementation(async () => [...rows])
  mocks.remove.mockImplementation(async (id: string) => {
    rows = rows.filter((entry) => entry.id !== id)
  })
  mocks.upsert.mockImplementation(async ({ alias, canonical }: Row) => {
    rows = rows.map((entry) => (entry.alias === alias ? row(alias, canonical) : entry))
  })
  mocks.kinds.mockImplementation(async (asked: Row[]) => kindsOf(asked))
})

const block = () => screen.getByRole('region', { name: 'Alias de entidades' })
const typeSelect = () => within(block()).getByRole('button', { name: /^Tipo de entidad/ })
const search = (value: string) =>
  fireEvent.input(within(block()).getByRole('searchbox'), { target: { value } })
const pick = (name: string) => fireEvent.click(screen.getByRole('menuitemradio', { name }))

/** The aliases on screen, by the button every row of both screens has. */
const shown = () =>
  within(block())
    .queryAllByRole('button', { name: /^Eliminar el alias/ })
    .map((element) => element.getAttribute('aria-label')!.replace('Eliminar el alias ', ''))

async function choose(name: string): Promise<void> {
  await fireEvent.click(typeSelect())
  await pick(name)
}

async function deleteAlias(alias: string): Promise<void> {
  await fireEvent.click(screen.getByRole('button', { name: `Eliminar el alias ${alias}` }))
  const dialog = await screen.findByRole('dialog')
  await fireEvent.click(within(dialog).getByRole('button', { name: 'Eliminar' }))
}

it('filters references by the saved list type, independently of the tab above', async () => {
  mocks.geo.mockReturnValue([{ id: 'ba', name: 'Buenos Aires', kind: 'city' }])
  types['Bs. As.']!.push('person')
  render(EntityAliasesTab)
  await waitFor(() => expect(typeSelect()).toBeEnabled())
  await fireEvent.click(within(block()).getByRole('button', { name: /^Filtrar Alias/ }))
  await pick('Con nombre de referencia')
  expect(shown()).toEqual(['Bs. As.'])
  await choose('Lugares')
  await fireEvent.click(screen.getAllByRole('tab')[1]!)
  expect(shown()).toEqual(['Bs. As.'])
  await choose('Personas')
  expect(shown()).toEqual([])
  expect(mocks.kinds).toHaveBeenCalledOnce()
})

/** There is one list, whatever type the reference names above it are of. */
describe.each([
  ['Personas', 0],
  ['Lugares', 1],
  ['Fechas', 3],
])('Type filter of the saved aliases with %s above', (_, position) => {
  async function open(): Promise<void> {
    render(EntityAliasesTab)
    await fireEvent.click(screen.getAllByRole('tab')[position]!)
  }

  async function ready(): Promise<void> {
    await open()
    await waitFor(() => expect(typeSelect()).toBeEnabled())
  }

  it('starts with every type and offers the eight types plus the rest', async () => {
    await ready()
    expect(typeSelect()).toHaveAccessibleName('Tipo de entidad de los alias: Todos los tipos')
    expect(shown()).toEqual(['Bs. As.', 'Mdme. Cuevas', 'Rosario', 'Xyz'])
    await fireEvent.click(typeSelect())
    expect(screen.getAllByRole('menuitemradio').map((item) => item.textContent?.trim())).toEqual([
      'Todos los tipos',
      'Personas',
      'Lugares',
      'Organizaciones',
      'Fechas',
      'Años',
      'Meses',
      'Días',
      'Horas',
      'Otros / sin tipo',
    ])
  })

  it('shows an alias under each of its types', async () => {
    await ready()
    await choose('Personas')
    expect(shown()).toEqual(['Mdme. Cuevas', 'Rosario'])
    expect(typeSelect()).toHaveAccessibleName('Tipo de entidad de los alias: Personas')
    await choose('Lugares')
    expect(shown()).toEqual(['Bs. As.', 'Rosario'])
    await choose('Otros / sin tipo')
    expect(shown()).toEqual(['Xyz'])
    await choose('Horas')
    expect(shown()).toEqual([])
    expect(block()).toHaveTextContent('Ningún registro coincide')
    await choose('Todos los tipos')
    expect(shown()).toHaveLength(4)
  })

  it('combines with the search and the status, and reads the types only once', async () => {
    await ready()
    await choose('Lugares')
    await search('ros')
    expect(shown()).toEqual(['Rosario'])
    await search('cuevas')
    expect(shown()).toEqual([])
    await search('')
    await fireEvent.click(within(block()).getByRole('button', { name: /^Filtrar Alias/ }))
    await pick('Con nombre de referencia')
    expect(shown()).toEqual([])
    await fireEvent.click(within(block()).getByRole('button', { name: /^Filtrar Alias/ }))
    await pick('Sin nombre de referencia')
    expect(shown()).toEqual(['Bs. As.', 'Rosario'])
    expect(mocks.kinds).toHaveBeenCalledOnce()
  })

  it('goes back to the first page when the type changes', async () => {
    rows = Array.from({ length: 25 }, (_, i) => row(`A${String(i).padStart(2, '0')}`, 'Uno'))
    types = Object.fromEntries(rows.map(({ id }) => [id, ['person']]))
    await ready()
    await fireEvent.click(within(block()).getByRole('button', { name: /^Página siguiente/ }))
    expect(block()).toHaveTextContent('11–20 de 25')
    await choose('Personas')
    expect(block()).toHaveTextContent('1–10 de 25')
  })

  it('keeps the search and the status when the type changes', async () => {
    await ready()
    await search('ros')
    await fireEvent.click(within(block()).getByRole('button', { name: /^Filtrar Alias/ }))
    await pick('Sin nombre de referencia')
    await choose('Lugares')
    expect(within(block()).getByRole('searchbox')).toHaveValue('ros')
    expect(within(block()).getByRole('button', { name: /^Filtrar Alias/ })).toHaveAccessibleName(
      /: Sin nombre de referencia$/
    )
    expect(shown()).toEqual(['Rosario'])
    await choose('Todos los tipos')
    expect(shown()).toEqual(['Rosario'])
  })

  it('keeps the type after a deletion and reads the types of what is left', async () => {
    await ready()
    await choose('Personas')
    await deleteAlias('Rosario')
    await waitFor(() => expect(shown()).toEqual(['Mdme. Cuevas']))
    await waitFor(() => expect(mocks.kinds).toHaveBeenCalledTimes(2))
    const asked: Row[] = mocks.kinds.mock.lastCall![0]
    expect(asked.map(({ id }) => id)).toEqual(['Bs. As.', 'Mdme. Cuevas', 'Xyz'])
  })

  it('ignores a read that answers after a newer one', async () => {
    const answers: ((kinds: Kinds) => void)[] = []
    mocks.kinds.mockImplementation(() => new Promise<Kinds>((resolve) => answers.push(resolve)))
    await open()
    await waitFor(() => expect(answers).toHaveLength(1))
    expect(typeSelect()).toBeDisabled()
    await deleteAlias('Xyz')
    await waitFor(() => expect(answers).toHaveLength(2))

    answers[1]!(kindsOf(rows))
    await waitFor(() => expect(typeSelect()).toBeEnabled())
    await choose('Lugares')
    answers[0]!(new Map(rows.map(({ id }) => [id, new Set<AliasKind>(['time'])])))
    await Promise.resolve()
    await waitFor(() => expect(shown()).toEqual(['Bs. As.', 'Rosario']))
  })

  it('never hides an alias whose types are unknown', async () => {
    delete types['Xyz']
    await ready()
    await choose('Personas')
    expect(shown()).toEqual(['Mdme. Cuevas', 'Rosario', 'Xyz'])
  })

  it('shows every alias and says so when the types cannot be read, until a retry', async () => {
    mocks.kinds.mockRejectedValueOnce(new Error('db locked'))
    await open()
    expect(await within(block()).findByText(/No se pudieron leer los tipos/)).toHaveTextContent(
      'db locked'
    )
    expect(shown()).toHaveLength(4)
    expect(typeSelect()).toBeDisabled()

    await fireEvent.click(within(block()).getByRole('button', { name: 'Reintentar' }))
    await waitFor(() => expect(typeSelect()).toBeEnabled())
    expect(within(block()).queryByText(/No se pudieron leer los tipos/)).toBeNull()
    await choose('Personas')
    expect(shown()).toEqual(['Mdme. Cuevas', 'Rosario'])
  })

  it('shows every alias again when a later read fails with a type chosen', async () => {
    await ready()
    await choose('Personas')
    mocks.kinds.mockRejectedValueOnce(new Error('db locked'))
    await deleteAlias('Mdme. Cuevas')
    await within(block()).findByText(/No se pudieron leer los tipos/)
    expect(shown()).toEqual(['Bs. As.', 'Rosario', 'Xyz'])
  })

  it.each([
    ['es', 'Tipo de entidad de los alias: Todos los tipos', 'Otros / sin tipo'],
    ['en', 'Entity type of the aliases: All types', 'Other / no type'],
    ['pt', 'Tipo de entidade dos aliases: Todos os tipos', 'Outros / sem tipo'],
    ['fr', 'Type d’entité des alias : Tous les types', 'Autres / sans type'],
  ] as const)('is labelled in %s', async (language, name, other) => {
    locale.set(language)
    await open()
    const select = await screen.findByRole('button', { name })
    await waitFor(() => expect(select).toBeEnabled())
    await fireEvent.click(select)
    expect(screen.getByRole('menuitemradio', { name: other })).toBeInTheDocument()
  })
})

describe('Type filter after an edit', () => {
  it('uses the types of the new name, not the ones of the old', async () => {
    render(EntityAliasesTab)
    await waitFor(() => expect(typeSelect()).toBeEnabled())
    await choose('Personas')
    let answer!: (kinds: Kinds) => void
    mocks.kinds.mockImplementation(() => new Promise<Kinds>((resolve) => (answer = resolve)))
    await fireEvent.click(screen.getByTestId('entity-alias-edit-Rosario'))
    await fireEvent.input(
      within(screen.getByTestId('entity-alias-row-Rosario')).getByRole('textbox'),
      { target: { value: 'Rosario (Santa Fe)' } }
    )
    await fireEvent.click(screen.getByRole('button', { name: 'Guardar' }))
    expect(await screen.findByText('Rosario (Santa Fe)')).toBeInTheDocument()
    await waitFor(() => expect(mocks.kinds).toHaveBeenCalledTimes(2))

    types.Rosario = ['place']
    answer(kindsOf(rows))
    await waitFor(() => expect(shown()).toEqual(['Mdme. Cuevas']))
  })
})
