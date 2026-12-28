import { fireEvent, render, screen, waitFor, within } from '@testing-library/svelte'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { ENTITY_AUTHORITIES_SETTING, type AuthorityState } from '$lib/entity-authorities'
import type { TypedKind } from '$lib/entity-typed-match'
import { locale } from '$lib/i18n'
import EntityAliasesTab from './EntityAliasesTab.svelte'

const mocks = vi.hoisted(() => ({
  list: vi.fn(),
  upsert: vi.fn(),
  remove: vi.fn(),
  distinct: vi.fn(),
  settingsSet: vi.fn(),
  geo: vi.fn(),
  /** The archive's `app_settings` rows. */
  stored: new Map<string, string>(),
}))

vi.mock('$lib/settings', async (importOriginal) => ({
  ...(await importOriginal<typeof import('$lib/settings')>()),
  settingsGet: async (key: string) => mocks.stored.get(key) ?? null,
  settingsSet: mocks.settingsSet,
}))
vi.mock('$lib/db', () => ({
  getStore: () => ({
    entityAliases: { list: mocks.list, upsert: mocks.upsert, delete: mocks.remove },
    entities: { listDistinctValues: mocks.distinct },
  }),
}))
// Its own reads are covered in EntityAliasKindFilter.test.ts.
vi.mock('$lib/entity-alias-kinds', () => ({ loadAliasKinds: async () => new Map() }))
vi.mock('$lib/tauri-db-client', () => ({ createTauriDbClient: () => ({ select: async () => [] }) }))
vi.mock('$lib/entity-match-context', async (importOriginal) => ({
  ...(await importOriginal<typeof import('$lib/entity-match-context')>()),
  loadMatchContext: async () => new Map(),
}))
vi.mock('$lib/entity-geo', () => ({ geoEntries: mocks.geo }))

interface Row {
  id: string
  aliasKey: string
  alias: string
  canonical: string
}

const row = (alias: string, canonical: string): Row => ({
  id: `alias:${alias.toLowerCase()}`,
  aliasKey: alias.toLowerCase(),
  alias,
  canonical,
})

const GEO = [
  { id: 'ar', name: 'Argentina', country: 'AR', kind: 'country', variants: [] },
  { id: 'us', name: 'Estados Unidos', country: 'US', kind: 'country', variants: ['EE.UU.', 'USA'] },
  { id: 'bue', name: 'Buenos Aires', country: 'AR', kind: 'capital', variants: ['Bs. As.'] },
  ...Array.from({ length: 12 }, (_, i) => ({
    id: `c${i}`,
    name: `Pueblo ${i}`,
    country: 'AR',
    kind: 'city',
    variants: [],
  })),
]

/** What the archive holds: alias rows, and names by stored type. */
let rows: Row[]
let archive: Record<string, string[]>

beforeEach(() => {
  locale.set('es')
  vi.clearAllMocks()
  mocks.stored.clear()
  rows = []
  archive = {}
  mocks.list.mockImplementation(async () => [...rows])
  mocks.upsert.mockImplementation(async (entry: { alias: string; canonical: string }) => {
    rows = [
      ...rows.filter(({ aliasKey }) => aliasKey !== entry.alias.toLowerCase()),
      row(entry.alias, entry.canonical),
    ]
  })
  mocks.remove.mockImplementation(async (id: string) => {
    rows = rows.filter((entry) => entry.id !== id)
  })
  mocks.distinct.mockImplementation(async ({ types }: { types: string[] }) =>
    // The first name of each type is the most mentioned one.
    types.flatMap((type) =>
      (archive[type] ?? []).map((value, index, { length }) => ({ value, mentions: length - index }))
    )
  )
  mocks.settingsSet.mockImplementation(async (key: string, value: string) => {
    mocks.stored.set(key, value)
  })
  mocks.geo.mockReturnValue(GEO)
})

const COMPANIES = ['Loma Negra S.A.', 'LOMA NEGRA SA', 'Loma Negra S. A.']

const saved = (kind: TypedKind): AuthorityState =>
  JSON.parse(mocks.stored.get(`${ENTITY_AUTHORITIES_SETTING}_${kind}`) ?? '{"exclusions":[]}')

const button = (name: string | RegExp) => screen.getByRole('button', { name })
const click = (name: string | RegExp) => fireEvent.click(button(name))
const merges = () => mocks.upsert.mock.calls.map(([entry]) => entry)
const suggestions = () => screen.getByRole('region', { name: 'Sugerencias' })

const TABS: Record<TypedKind, string> = {
  place: 'Lugares',
  organization: 'Organizaciones',
  date: 'Fechas',
  year: 'Años',
  month: 'Meses',
  day: 'Días',
  time: 'Horas',
}

/** The whole Alias tab, with the reference names of one type; it suggests every type. */
async function open(kind: TypedKind): Promise<void> {
  render(EntityAliasesTab)
  await fireEvent.click(screen.getByRole('tab', { name: TABS[kind] }))
}

/** Opens the group called `canonical` and waits until its names were checked. */
async function openGroup(canonical: string): Promise<void> {
  await fireEvent.click(await screen.findByRole('button', { name: new RegExp(`^${canonical} `) }))
  await waitFor(() => expect(screen.queryByText(/^Comprobando si/)).not.toBeInTheDocument())
}

async function openCompanies(): Promise<void> {
  archive.organization = COMPANIES
  await open('organization')
  await openGroup('Loma Negra S.A.')
}

describe('EntityTypedTab suggestions', () => {
  it('merges every variant of a group once the owner accepts it', async () => {
    await openCompanies()
    expect(mocks.upsert).not.toHaveBeenCalled()
    await click('Aceptar la sugerencia Loma Negra S.A.')

    await waitFor(() => expect(rows).toHaveLength(2))
    expect(merges()).toEqual(
      expect.arrayContaining([
        { alias: 'LOMA NEGRA SA', canonical: 'Loma Negra S.A.' },
        { alias: 'Loma Negra S. A.', canonical: 'Loma Negra S.A.' },
      ])
    )
    expect(await screen.findByText(/^Sin sugerencias por ahora/)).toBeInTheDocument()
  })

  it('merges a single variant and leaves the other one suggested', async () => {
    await openCompanies()
    await click('Unir LOMA NEGRA SA a Loma Negra S.A.')
    await waitFor(() =>
      expect(merges()).toEqual([{ alias: 'LOMA NEGRA SA', canonical: 'Loma Negra S.A.' }])
    )
    expect(
      await screen.findByRole('button', { name: 'Unir Loma Negra S. A. a Loma Negra S.A.' })
    ).toBeEnabled()
  })

  it('merges into the canonical name the owner picks', async () => {
    await openCompanies()
    await click(/^Nombre canónico: Loma Negra S\.A\./)
    await fireEvent.click(screen.getByRole('menuitemradio', { name: 'LOMA NEGRA SA' }))
    await click('Unir Loma Negra S.A. a LOMA NEGRA SA')
    await waitFor(() =>
      expect(merges()).toEqual([{ alias: 'Loma Negra S.A.', canonical: 'LOMA NEGRA SA' }])
    )
  })

  it('discards a variant for good, for this kind only, and can suggest it again', async () => {
    await openCompanies()
    await click('Descartar LOMA NEGRA SA como variante de Loma Negra S.A.')
    await waitFor(() =>
      expect(screen.queryByRole('button', { name: /^Unir LOMA NEGRA SA/ })).not.toBeInTheDocument()
    )
    expect(saved('organization').exclusions).toHaveLength(2)
    expect([...mocks.stored.keys()]).toEqual([`${ENTITY_AUTHORITIES_SETTING}_organization`])

    await click('Volver a sugerir: LOMA NEGRA SA ≠ Loma Negra S.A.')
    await waitFor(() => expect(saved('organization').exclusions).toHaveLength(1))
  })

  it('discards the whole group', async () => {
    await openCompanies()
    await click('Descartar la sugerencia Loma Negra S.A.')
    expect(await screen.findByText(/^Sin sugerencias por ahora/)).toBeInTheDocument()
    expect(saved('organization').exclusions).toHaveLength(3)
    expect(mocks.upsert).not.toHaveBeenCalled()
  })

  it('keeps the suggestion and says so when a discard cannot be saved', async () => {
    await openCompanies()
    mocks.settingsSet.mockRejectedValue(new Error('disk full'))
    await click('Descartar la sugerencia Loma Negra S.A.')
    expect(await screen.findByRole('alert')).toHaveTextContent('disk full')
    expect(button('Aceptar la sugerencia Loma Negra S.A.')).toBeEnabled()
  })
})

describe('EntityTypedTab guards', () => {
  it('leaves out the variant another type of entity uses, and merges the rest', async () => {
    archive.person = ['Loma Negra SA']
    await openCompanies()
    expect(button('Unir LOMA NEGRA SA a Loma Negra S.A.')).toBeDisabled()
    expect(screen.getByText(/^«LOMA NEGRA SA» también figura/)).toBeInTheDocument()
    await click('Aceptar la sugerencia Loma Negra S.A.')
    await waitFor(() =>
      expect(merges()).toEqual([{ alias: 'Loma Negra S. A.', canonical: 'Loma Negra S.A.' }])
    )
  })

  it('merges into a canonical name that another type started to use meanwhile', async () => {
    await openCompanies()
    archive.place = ['Loma Negra S.A.']
    await click('Aceptar la sugerencia Loma Negra S.A.')
    await waitFor(() => expect(merges()).toHaveLength(2))
    expect(merges().map(({ canonical }) => canonical)).toEqual(Array(2).fill('Loma Negra S.A.'))
    expect(screen.queryByRole('alert')).not.toBeInTheDocument()
  })

  it.each([
    ['the first variant', 'LOMA NEGRA SA'],
    ['the last variant', 'Loma Negra S. A.'],
  ])('checks again before writing, and writes nothing if %s became ambiguous', async (_, name) => {
    await openCompanies()
    archive.person = [name]
    await click('Aceptar la sugerencia Loma Negra S.A.')
    expect(await screen.findByRole('alert')).toHaveTextContent(/otro tipo de entidad/)
    expect(mocks.upsert).not.toHaveBeenCalled()
    expect(await screen.findByText(new RegExp(`^«${name}» también figura`))).toBeInTheDocument()
  })

  it('never points elsewhere an alias created meanwhile', async () => {
    await openCompanies()
    rows = [row('Loma Negra S. A.', 'Otra empresa')]
    await click('Aceptar la sugerencia Loma Negra S.A.')
    expect(await screen.findByRole('alert')).toHaveTextContent(/ya es un alias de Otra empresa/)
    expect(mocks.upsert).not.toHaveBeenCalled()
    expect(rows).toEqual([row('Loma Negra S. A.', 'Otra empresa')])
  })

  it('merges nothing into a name that became an alias meanwhile', async () => {
    await openCompanies()
    rows = [row('Loma Negra S.A.', 'Otra empresa')]
    await click('Aceptar la sugerencia Loma Negra S.A.')
    expect(await screen.findByRole('alert')).toHaveTextContent(/ya es un alias de otro nombre/)
    expect(mocks.upsert).not.toHaveBeenCalled()
  })

  it('merges nothing while the check cannot be made, and lets the owner retry', async () => {
    archive.organization = COMPANIES
    await open('organization')
    const header = await screen.findByRole('button', { name: /^Loma Negra S\.A\. / })
    mocks.distinct.mockRejectedValue(new Error('db locked'))
    await fireEvent.click(header)
    expect(await screen.findByText(/db locked/)).toBeInTheDocument()
    expect(button('Aceptar la sugerencia Loma Negra S.A.')).toBeDisabled()

    mocks.distinct.mockResolvedValue([])
    await click('Reintentar')
    await waitFor(() => expect(button('Aceptar la sugerencia Loma Negra S.A.')).toBeEnabled())
  })

  it('shows what was saved when a merge fails halfway', async () => {
    await openCompanies()
    const upsert = mocks.upsert.getMockImplementation()!
    mocks.upsert.mockImplementationOnce(upsert).mockRejectedValueOnce(new Error('disk full'))
    await click('Aceptar la sugerencia Loma Negra S.A.')
    expect(await screen.findByRole('alert')).toHaveTextContent('No se pudo guardar el alias.')
    expect(await screen.findByRole('button', { name: /^Eliminar el alias/ })).toBeInTheDocument()
  })

  it('shows no suggestions when the discarded matches cannot be read', async () => {
    archive.organization = COMPANIES
    mocks.stored.set(`${ENTITY_AUTHORITIES_SETTING}_organization`, '{')
    await open('organization')
    expect(await screen.findByRole('alert')).toHaveTextContent(/no se muestran sugerencias/)
    expect(screen.queryByText('LOMA NEGRA SA')).not.toBeInTheDocument()
  })
})

describe('EntityTypedTab aliases', () => {
  it('can be edited and deleted, after confirming, whatever type is shown', async () => {
    rows = [row('Mdme. Cuevas', 'Carmela Cuevas')]
    await open('date')
    const list = await screen.findByRole('region', { name: 'Alias de entidades' })
    expect(await within(list).findByText('Carmela Cuevas')).toBeInTheDocument()

    await click('Editar el alias Mdme. Cuevas')
    await fireEvent.input(within(list).getByRole('textbox', { name: 'Nombre canónico' }), {
      target: { value: 'Carmen Cuevas' },
    })
    await fireEvent.click(within(list).getByRole('button', { name: 'Guardar' }))
    expect(await within(list).findByText('Carmen Cuevas')).toBeInTheDocument()
    expect(merges()).toEqual([{ alias: 'Mdme. Cuevas', canonical: 'Carmen Cuevas' }])

    await waitFor(() => expect(button('Eliminar el alias Mdme. Cuevas')).toBeEnabled())
    await click('Eliminar el alias Mdme. Cuevas')
    expect(mocks.remove).not.toHaveBeenCalled()
    const dialog = await screen.findByRole('dialog')
    await fireEvent.click(within(dialog).getByRole('button', { name: 'Eliminar' }))
    expect(await within(list).findByText(/^Todavía no hay alias/)).toBeInTheDocument()
    expect(mocks.remove).toHaveBeenCalledExactlyOnceWith('alias:mdme. cuevas')
  })

  it('offers to retry next to the list that failed', async () => {
    mocks.list.mockRejectedValueOnce(new Error('db locked'))
    archive.organization = COMPANIES
    await open('organization')
    const list = await screen.findByRole('region', { name: 'Alias de entidades' })
    const retry = await within(list).findByRole('button', { name: 'Reintentar' })
    await waitFor(() => expect(retry).toBeEnabled())
    // Without the aliases there is no telling what is already merged.
    expect(within(suggestions()).queryByText('Loma Negra S.A.')).toBeNull()
    await fireEvent.click(retry)
    expect(await within(list).findByText(/^Todavía no hay alias/)).toBeInTheDocument()
    expect(within(suggestions()).getByText('Loma Negra S.A.')).toBeInTheDocument()
  })

  it('repeats no id with a group and the confirmation open', async () => {
    archive.organization = COMPANIES
    rows = [row('Mdme. Cuevas', 'Carmela Cuevas')]
    archive.place = ['Estancia La Unión', 'Estancia La Union']
    await open('organization')
    await openGroup('Loma Negra S.A.')
    await openGroup('Estancia La Unión')
    // The confirmation has a title of its own.
    await fireEvent.click(screen.getAllByRole('button', { name: /^Eliminar el alias/ })[0]!)
    await screen.findByRole('dialog')

    const targets = [...document.querySelectorAll('[aria-labelledby]')].flatMap((element) =>
      element.getAttribute('aria-labelledby')!.split(/\s+/)
    )
    expect(targets.length).toBeGreaterThan(4)
    for (const id of targets) {
      expect(document.querySelectorAll(`[id="${id}"]`), id).toHaveLength(1)
    }
    const ids = [...document.querySelectorAll('[id]')].map(({ id }) => id)
    expect(new Set(ids).size).toBe(ids.length)
  })
})

describe('EntityTypedTab reference names', () => {
  it('adds one name per line, commas included, without asking for years', async () => {
    await open('place')
    await fireEvent.click(await screen.findByRole('button', { name: 'Nombres de referencia' }))
    expect(screen.queryByRole('spinbutton')).not.toBeInTheDocument()

    await fireEvent.input(screen.getByRole('textbox', { name: 'Agregar nombres' }), {
      target: { value: 'Paraje Las Lilas, Salta\n\nEstancia La Unión\nestancia la unión' },
    })
    await click('Agregar')
    expect(await screen.findByText(/^Agregados: 2\. Ya estaban: 1\./)).toBeInTheDocument()
    expect(saved('place').authorities.map(({ name }) => name)).toEqual([
      'Paraje Las Lilas, Salta',
      'Estancia La Unión',
    ])

    await click('Quitar Estancia La Unión')
    const dialog = await screen.findByRole('dialog')
    await fireEvent.click(within(dialog).getByRole('button', { name: 'Quitar' }))
    await waitFor(() => expect(saved('place').authorities).toHaveLength(1))
  })

  it('says when there is nothing to add', async () => {
    await open('organization')
    await fireEvent.click(await screen.findByRole('button', { name: 'Nombres de referencia' }))
    await click('Agregar')
    expect(await screen.findByText('No hay nombres para importar.')).toBeInTheDocument()
    expect(mocks.settingsSet).not.toHaveBeenCalled()
  })
})

describe('EntityTypedTab place catalogue', () => {
  it('suggests catalogue names, and shows them to read, search and page', async () => {
    archive.place = ['EEUU']
    await open('place')
    expect(await within(suggestions()).findByText('Estados Unidos')).toBeInTheDocument()

    await click('Catálogo de lugares')
    const catalogue = await screen.findByRole('region', { name: 'Catálogo de lugares' })
    expect(within(catalogue).getAllByRole('listitem')).toHaveLength(10)
    expect(catalogue).toHaveTextContent(/GeoNames \(geonames\.org\), licencia CC BY 4\.0/)
    expect(catalogue).toHaveTextContent('1–10 de 15')

    await click('Página siguiente de Catálogo de lugares')
    expect(catalogue).toHaveTextContent('11–15 de 15')

    // Accents aside, and by any other name; back on the first page.
    const search = within(catalogue).getByRole('searchbox')
    await fireEvent.input(search, { target: { value: 'bs. as' } })
    expect(within(catalogue).getAllByRole('listitem')).toHaveLength(1)
    expect(catalogue).toHaveTextContent('Capital · Argentina')

    await fireEvent.input(search, { target: { value: '' } })
    await click(/^Filtrar Catálogo de lugares/)
    await fireEvent.click(screen.getByRole('menuitemradio', { name: 'Países' }))
    expect(catalogue).toHaveTextContent('1–2 de 2')
  })

  it('sorts each kind of place by name without touching the shared list', async () => {
    const shared = ['Zambia', 'África', 'Bélgica'].map((name) => ({ ...GEO[0]!, id: name, name }))
    mocks.geo.mockReturnValue(shared)
    await open('place')
    await click('Catálogo de lugares')
    const catalogue = await screen.findByRole('region', { name: 'Catálogo de lugares' })
    const names = (await within(catalogue).findAllByRole('listitem')).map((item) =>
      item.textContent!.replace('País', '').trim()
    )
    expect(names).toEqual(['África', 'Bélgica', 'Zambia'])
    expect(shared.map(({ name }) => name)).toEqual(['Zambia', 'África', 'Bélgica'])
  })

  it('still suggests from the local names when the catalogue fails', async () => {
    mocks.geo.mockImplementation(() => {
      throw new Error('bad data')
    })
    archive.place = ['Estancia La Unión', 'Estancia La Union']
    await open('place')
    expect(await within(suggestions()).findByText('Estancia La Unión')).toBeInTheDocument()
    expect(screen.getByText(/^No se pudo cargar el catálogo/)).toHaveTextContent('bad data')
  })
})

describe('EntityTypedTab blocks per kind', () => {
  it.each(['date', 'year', 'month', 'day', 'time'] as const)(
    'explains the forms of %s and asks for no names',
    async (kind) => {
      await open(kind)
      await fireEvent.click(await screen.findByRole('button', { name: 'Formas equivalentes' }))
      expect(screen.getByText(/^Sin resolver/)).toBeInTheDocument()
      expect(screen.queryByRole('button', { name: 'Nombres de referencia' })).toBeNull()
      expect(screen.queryByRole('button', { name: 'Catálogo de lugares' })).toBeNull()
      expect(mocks.geo).not.toHaveBeenCalled()
    }
  )

  it('shows neither the catalogue nor the forms for organizations', async () => {
    await open('organization')
    await screen.findByRole('button', { name: 'Nombres de referencia' })
    expect(screen.queryByRole('button', { name: 'Catálogo de lugares' })).toBeNull()
    expect(screen.queryByRole('button', { name: 'Formas equivalentes' })).toBeNull()
    expect(mocks.geo).not.toHaveBeenCalled()
  })
})
