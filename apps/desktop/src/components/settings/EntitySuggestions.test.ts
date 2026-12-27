import { buildAliasResolver } from '@entropia/store'
import { fireEvent, render, screen, waitFor, within } from '@testing-library/svelte'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { ENTITY_AUTHORITIES_SETTING, emptyAuthorityState } from '$lib/entity-authorities'
import { locale } from '$lib/i18n'
import EntityAliasesTab from './EntityAliasesTab.svelte'

const mocks = vi.hoisted(() => ({
  list: vi.fn(),
  upsert: vi.fn(),
  distinct: vi.fn(),
  geo: vi.fn(),
  /** The archive's `app_settings` rows. */
  stored: new Map<string, string>(),
}))

vi.mock('$lib/entity-alias-kinds', () => ({ loadAliasKinds: async () => new Map() }))
vi.mock('$lib/tauri-db-client', () => ({ createTauriDbClient: () => ({ select: async () => [] }) }))
vi.mock('$lib/entity-match-context', async (importOriginal) => ({
  ...(await importOriginal<typeof import('$lib/entity-match-context')>()),
  loadMatchContext: async () => new Map(),
}))
vi.mock('$lib/entity-geo', () => ({ geoEntries: mocks.geo }))
vi.mock('$lib/settings', async (importOriginal) => ({
  ...(await importOriginal<typeof import('$lib/settings')>()),
  settingsGet: async (key: string) => mocks.stored.get(key) ?? null,
  settingsSet: async (key: string, value: string) => void mocks.stored.set(key, value),
}))
vi.mock('$lib/db', () => ({
  getStore: () => ({
    entityAliases: { list: mocks.list, upsert: mocks.upsert, delete: vi.fn() },
    entities: { listDistinctValues: mocks.distinct },
  }),
}))

type Value = { value: string; mentions: number }
interface Row {
  id: string
  aliasKey: string
  alias: string
  canonical: string
}

const row = (alias: string, canonical: string): Row => ({
  id: alias,
  aliasKey: alias.toLowerCase(),
  alias,
  canonical,
})
const value = (name: string, mentions: number): Value => ({ value: name, mentions })

let rows: Row[]
let archive: Record<string, Value[]>
/** Stored types whose names cannot be read. */
let broken: Set<string>

beforeEach(() => {
  locale.set('es')
  vi.clearAllMocks()
  mocks.stored.clear()
  rows = [row('Bs. As.', 'Buenos Aires')]
  broken = new Set()
  archive = {
    person: [value('Roberto H. Crocitto', 30), value('Roberto Crocitto', 1)],
    place: [value('Estancia La Unión', 20), value('Estancia La Union', 1)],
    organization: [value('Y.P.F.', 40), value('YPF', 1)],
    date: [
      value('25/5/1810', 10),
      value('25 de Mayo, 1810', 1),
      value('año 1810', 8),
      value('Año 1810.', 1),
    ],
  }
  mocks.geo.mockReturnValue([])
  mocks.list.mockImplementation(async () => [...rows])
  mocks.upsert.mockImplementation(async ({ alias, canonical }: Row) => {
    rows = [...rows, row(alias, canonical)]
  })
  mocks.distinct.mockImplementation(async ({ types }: { types: string[] }) => {
    if (types.some((type) => broken.has(type))) throw new Error('db locked')
    return types.flatMap((type) => archive[type] ?? [])
  })
})

const card = () => screen.getByRole('region', { name: 'Sugerencias' })
const inCard = () => within(card())
const kindSelect = () => inCard().getByRole('button', { name: /^Tipo de entidad/ })
const groups = () => inCard().queryAllByTestId(/^entity-alias-suggestion-\d+$/)
const header = (group: HTMLElement) => within(group).getAllByRole('button')[0]!
/** Canonical name and type of every group on screen, in order. */
const shown = () =>
  groups().map((group) => {
    const kind = within(group).getByTestId('entity-suggestion-kind').textContent!.trim()
    return `${within(group).getByTestId('entity-suggestion-name').textContent!.trim()} (${kind})`
  })
const pick = (name: string) => fireEvent.click(screen.getByRole('menuitemradio', { name }))
const showReferences = (name: string) => fireEvent.click(screen.getByRole('tab', { name }))

async function choose(name: string): Promise<void> {
  await fireEvent.click(kindSelect())
  await pick(name)
}

async function filterStatus(name: string): Promise<void> {
  await fireEvent.click(inCard().getByRole('button', { name: /^Filtrar Sugerencias/ }))
  await pick(name)
}

const search = (text: string) =>
  fireEvent.input(inCard().getByRole('searchbox'), { target: { value: text } })

async function ready(): Promise<void> {
  render(EntityAliasesTab)
  await waitFor(() => expect(inCard().queryByText('Buscando sugerencias…')).toBeNull())
}

const ALL = [
  'Y.P.F. (Organizaciones)',
  'Roberto H. Crocitto (Personas)',
  'Estancia La Unión (Lugares)',
  '25 de mayo de 1810 (Fechas)',
  '1810 (Años)',
]

describe('Suggestions of every type in one list', () => {
  it('starts with every type together, each group with its own type', async () => {
    await ready()
    expect(kindSelect()).toHaveAccessibleName('Tipo de entidad de las sugerencias: Todos los tipos')
    expect(shown()).toEqual(ALL)
    await fireEvent.click(kindSelect())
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
    ])
  })

  it('shows one type without touching the saved aliases or the reference names', async () => {
    await ready()
    await choose('Años')
    expect(shown()).toEqual(['1810 (Años)'])
    expect(kindSelect()).toHaveAccessibleName('Tipo de entidad de las sugerencias: Años')
    expect(screen.getByRole('tab', { selected: true })).toHaveTextContent('Personas')
    expect(screen.getByRole('button', { name: 'Eliminar el alias Bs. As.' })).toBeInTheDocument()

    await showReferences('Lugares')
    expect(screen.getByRole('tab', { selected: true })).toHaveTextContent('Lugares')
    expect(shown()).toEqual(['1810 (Años)'])
    expect(screen.getByRole('button', { name: 'Eliminar el alias Bs. As.' })).toBeInTheDocument()

    await choose('Todos los tipos')
    expect(shown()).toEqual(ALL)
  })

  it('says when the chosen types have no suggestions, and keeps the search', async () => {
    await ready()
    await search('ypf')
    expect(shown()).toEqual(['Y.P.F. (Organizaciones)'])
    await choose('Horas')
    expect(groups()).toEqual([])
    expect(card()).toHaveTextContent('Sin sugerencias por ahora para este tipo de entidad.')
    await choose('Personas')
    expect(groups()).toEqual([])
    expect(card()).toHaveTextContent('Ningún registro coincide')
    await choose('Todos los tipos')
    expect(inCard().getByRole('searchbox')).toHaveValue('ypf')
    expect(shown()).toEqual(['Y.P.F. (Organizaciones)'])
  })

  it('says when nothing at all is suggested', async () => {
    archive = {}
    await ready()
    expect(card()).toHaveTextContent('Sin sugerencias por ahora para esta selección.')
  })

  it('combines the type with the search and the status', async () => {
    // «YPF» is already the canonical name of an alias of another name.
    rows = [row('Petrolera', 'YPF'), row('Fiscales', 'Y.P.F.')]
    await ready()
    await filterStatus('Sin dudas')
    expect(shown()).toEqual(ALL.filter((name) => !name.startsWith('Y.P.F.')))
    await choose('Lugares')
    expect(shown()).toEqual(['Estancia La Unión (Lugares)'])
    await search('crocitto')
    expect(shown()).toEqual([])
    await choose('Personas')
    expect(shown()).toEqual(['Roberto H. Crocitto (Personas)'])
  })

  it('pages by ten over every type, and goes back to the first page with the type', async () => {
    const many = (prefix: string) =>
      Array.from({ length: 8 }, (_, i) => [
        value(`${prefix} Unión ${i}`, 20 - i),
        value(`${prefix} Union ${i}`, 1),
      ]).flat()
    archive = { place: many('Estancia'), organization: many('Club') }
    await ready()
    expect(groups()).toHaveLength(10)
    expect(card()).toHaveTextContent('1–10 de 16')
    await fireEvent.click(inCard().getByRole('button', { name: /^Página siguiente/ }))
    expect(card()).toHaveTextContent('11–16 de 16')
    await choose('Lugares')
    expect(card()).toHaveTextContent('1–8 de 8')
    await choose('Todos los tipos')
    expect(card()).toHaveTextContent('1–10 de 16')
  })

  it('reads each stored type once, and nothing more when the type changes', async () => {
    await ready()
    const asked = () => mocks.distinct.mock.calls.map(([{ types }]) => types.join('+')).sort()
    const once = ['date', 'organization+institution', 'person', 'place']
    expect(asked()).toEqual(once)
    await choose('Meses')
    await showReferences('Fechas')
    await choose('Todos los tipos')
    expect(asked()).toEqual(once)
    expect(mocks.list).toHaveBeenCalledOnce()
  })

  it.each([
    ['es', 'Tipo de entidad de las sugerencias: Todos los tipos'],
    ['en', 'Entity type of the suggestions: All types'],
    ['pt', 'Tipo de entidade das sugestões: Todos os tipos'],
    ['fr', 'Type d’entité des suggestions : Tous les types'],
  ] as const)('labels the filter in %s', async (language, name) => {
    locale.set(language)
    render(EntityAliasesTab)
    expect(await screen.findByRole('button', { name })).toBeInTheDocument()
  })
})

describe('Suggestions when a type cannot be read', () => {
  it('shows the other types and names those that failed once, until a retry', async () => {
    broken.add('date')
    await ready()
    expect(shown()).toEqual(ALL.slice(0, 3))
    expect(inCard().getByRole('alert')).toHaveTextContent(
      'No se pudieron cargar las sugerencias (Fechas, Años, Meses, Días, Horas): db locked'
    )
    await choose('Personas')
    expect(inCard().queryByRole('alert')).toBeNull()
    await choose('Años')
    expect(inCard().getByRole('alert')).toHaveTextContent('(Años): db locked')
    expect(card()).not.toHaveTextContent('Sin sugerencias por ahora')

    broken.clear()
    await fireEvent.click(inCard().getByRole('button', { name: 'Reintentar' }))
    await waitFor(() => expect(shown()).toEqual(['1810 (Años)']))
    expect(inCard().queryByRole('alert')).toBeNull()
  })

  it('keeps the rest when people fail', async () => {
    broken.add('person')
    await ready()
    expect(shown()).toEqual(ALL.filter((name) => !name.endsWith('(Personas)')))
    expect(inCard().getByRole('alert')).toHaveTextContent('(Personas): db locked')
  })

  it('explains missing reference names even when the suggestions show another type', async () => {
    mocks.stored.set(`${ENTITY_AUTHORITIES_SETTING}_place`, '{')
    await ready()
    expect(screen.getAllByRole('alert')).toHaveLength(1)
    await choose('Personas')
    expect(screen.queryByRole('alert')).toBeNull()
    await showReferences('Lugares')
    expect(screen.getByRole('alert')).toHaveTextContent('No se pudieron leer los nombres')

    mocks.stored.clear()
    await fireEvent.click(screen.getByRole('button', { name: 'Reintentar' }))
    expect(await screen.findByRole('button', { name: 'Nombres de referencia' })).toBeInTheDocument()
    expect(screen.queryByRole('alert')).toBeNull()
  })
})

describe('Suggestion actions across types', () => {
  it('keeps apart two groups with the same name and another type', async () => {
    const same = [value('San Martín', 5), value('San Martin', 1)]
    archive = { place: same, organization: same }
    await ready()
    expect(shown()).toEqual(['San Martín (Lugares)', 'San Martín (Organizaciones)'])
    await fireEvent.click(header(groups()[0]!))
    expect(header(groups()[0]!)).toHaveAttribute('aria-expanded', 'true')
    expect(header(groups()[1]!)).toHaveAttribute('aria-expanded', 'false')
    // Both types use the variant, so neither can turn it into an alias.
    expect(await inCard().findAllByText(/también figura en el archivo/)).not.toHaveLength(0)
    expect(inCard().getByRole('button', { name: /^Aceptar la sugerencia/ })).toBeDisabled()

    await fireEvent.click(inCard().getByRole('button', { name: /^Descartar la sugerencia/ }))
    await waitFor(() => expect(shown()).toEqual(['San Martín (Organizaciones)']))
    expect([...mocks.stored.keys()]).toEqual([`${ENTITY_AUTHORITIES_SETTING}_place`])
    expect(header(groups()[0]!)).toHaveAttribute('aria-expanded', 'false')
  })

  it('suggests a discarded group again from the discarded matches of its type', async () => {
    await ready()
    await fireEvent.click(header(groups()[2]!))
    await fireEvent.click(
      inCard().getByRole('button', { name: 'Descartar la sugerencia Estancia La Unión' })
    )
    await waitFor(() => expect(shown()).toHaveLength(4))
    expect(screen.queryByRole('button', { name: /^Volver a sugerir/ })).toBeNull()
    await showReferences('Lugares')
    await fireEvent.click(screen.getByRole('button', { name: /^Volver a sugerir/ }))
    await waitFor(() => expect(shown()).toEqual(ALL))
  })

  it('follows a reference name added for a type that is not the one filtered above', async () => {
    await ready()
    await showReferences('Organizaciones')
    await fireEvent.click(screen.getByRole('button', { name: 'Nombres de referencia' }))
    await fireEvent.input(screen.getByRole('textbox', { name: 'Agregar nombres' }), {
      target: { value: 'YPF' },
    })
    await fireEvent.click(screen.getByRole('button', { name: 'Agregar' }))
    await waitFor(() => expect(shown()[0]).toBe('YPF (Organizaciones)'))
  })

  it('starts no other change of any type while a merge is being saved', async () => {
    let finish!: () => void
    mocks.upsert.mockImplementationOnce(
      ({ alias, canonical }: Row) =>
        new Promise<void>((resolve) => {
          finish = () => {
            rows = [...rows, row(alias, canonical)]
            resolve()
          }
        })
    )
    await ready()
    await fireEvent.click(header(groups()[0]!))
    await fireEvent.click(header(groups()[1]!))
    const accept = inCard().getByRole('button', { name: 'Aceptar la sugerencia Y.P.F.' })
    await waitFor(() => expect(accept).toBeEnabled())
    await fireEvent.click(accept)
    await waitFor(() => expect(mocks.upsert).toHaveBeenCalledOnce())

    for (const name of [
      'Aceptar la sugerencia Roberto H. Crocitto',
      'Descartar la sugerencia Roberto H. Crocitto',
    ]) {
      const other = inCard().getByRole('button', { name })
      expect(other).toBeDisabled()
      await fireEvent.click(other)
    }
    expect(screen.getByRole('button', { name: 'Eliminar el alias Bs. As.' })).toBeDisabled()

    finish()
    await waitFor(() => expect(shown()).toEqual(ALL.slice(1)))
    expect(mocks.upsert).toHaveBeenCalledOnce()
    expect(mocks.stored.size).toBe(0)
    // The one alias list shows it, whatever type is chosen above.
    await waitFor(() =>
      expect(screen.getByRole('button', { name: 'Eliminar el alias YPF' })).toBeEnabled()
    )
    expect(
      inCard().getByRole('button', { name: 'Aceptar la sugerencia Roberto H. Crocitto' })
    ).toBeEnabled()
  })
})

/**
 * An alias renames the name it is saved under, never the one it leads to, so a
 * canonical name may be used by another type as long as its own type has it.
 */
describe('Merging into a name another type also uses', () => {
  const CGT = 'C.G.T. Regional Mar del Plata'
  const SOURCES = [
    'C.G.T. - Regional Mar del Plata',
    'C.G.T. REGIONAL - MAR DEL PLATA',
    'C.G.T.REGIONAL MAR DEL PLATA',
    'CGT Regional Mar del Plata',
    'CGT-Regional Mar del Plata',
  ]
  const MENTIONS = [1, 2, 1, 5, 1]

  const merges = () => mocks.upsert.mock.calls.map(([entry]) => entry)
  const into = (canonical: string, names: string[]) => names.map((alias) => ({ alias, canonical }))
  const action = (name: string | RegExp) => inCard().getByRole('button', { name })
  const join = (name: string, canonical: string) => action(`Unir ${name} a ${canonical}`)

  function storeReference(setting: string, name: string): void {
    const state = { ...emptyAuthorityState(), authorities: [{ id: 'ref', name }] }
    mocks.stored.set(setting, JSON.stringify(state))
  }

  /** Opens the only group and waits until its names were checked. */
  async function openOnly(): Promise<void> {
    await ready()
    expect(groups()).toHaveLength(1)
    await fireEvent.click(header(groups()[0]!))
    await waitFor(() => expect(card()).not.toHaveTextContent('Comprobando si'))
  }

  async function chooseCanonical(name: string): Promise<void> {
    await fireEvent.click(action(/^Nombre canónico:/))
    await pick(name)
  }

  beforeEach(() => {
    rows = []
    archive = {
      organization: [value(CGT, 104), ...SOURCES.map((name, i) => value(name, MENTIONS[i]!))],
      place: [value(CGT, 3)],
    }
  })

  it('offers every variant and warns of nothing, reading each type once', async () => {
    await ready()
    expect(shown()).toEqual([`${CGT} (Organizaciones)`])
    expect(header(groups()[0]!)).toHaveTextContent('5 variantes')
    expect(header(groups()[0]!)).toHaveTextContent('114 menciones')
    mocks.distinct.mockClear()

    await fireEvent.click(header(groups()[0]!))
    await waitFor(() => expect(join(SOURCES[0]!, CGT)).toBeEnabled())
    for (const name of SOURCES) expect(join(name, CGT)).toBeEnabled()
    expect(action(`Aceptar la sugerencia ${CGT}`)).toBeEnabled()
    expect(card()).not.toHaveTextContent('otro tipo de entidad')
    expect(card()).not.toHaveTextContent('Ninguna variante')
    expect(mocks.distinct).toHaveBeenCalledTimes(6)
  })

  it('merges one variant with a single write', async () => {
    await openOnly()
    await fireEvent.click(join(SOURCES[3]!, CGT))
    await waitFor(() => expect(header(groups()[0]!)).toHaveTextContent('4 variantes'))
    expect(merges()).toEqual(into(CGT, [SOURCES[3]!]))
    expect(inCard().queryByRole('alert')).toBeNull()
  })

  it('accepts the five variants, and leaves the canonical name as it was', async () => {
    await openOnly()
    await fireEvent.click(action(`Aceptar la sugerencia ${CGT}`))
    await waitFor(() => expect(groups()).toEqual([]))
    expect(merges()).toEqual(into(CGT, SOURCES))
    expect(inCard().queryByRole('alert')).toBeNull()

    // The mentions of the place read the same as before.
    const resolve = buildAliasResolver(rows)
    expect([CGT, ...SOURCES].map(resolve)).toEqual(Array(6).fill(CGT))
    expect(rows.map(({ alias }) => alias)).not.toContain(CGT)
  })

  it('never renames the shared name once another one is chosen as canonical', async () => {
    const next = SOURCES[3]!
    await openOnly()
    await chooseCanonical(next)
    expect(join(CGT, next)).toBeDisabled()
    expect(card()).toHaveTextContent(`«${CGT}» también figura en el archivo como otro tipo`)
    await chooseCanonical(CGT)
    expect(join(next, CGT)).toBeEnabled()
    expect(card()).not.toHaveTextContent('otro tipo de entidad')

    await chooseCanonical(next)
    await fireEvent.click(action(`Aceptar la sugerencia ${CGT}`))
    const others = SOURCES.filter((name) => name !== next)
    await waitFor(() => expect(merges()).toEqual(into(next, others)))
  })

  it('merges nothing into a name only another type has', async () => {
    storeReference(`${ENTITY_AUTHORITIES_SETTING}_organization`, CGT)
    archive.organization!.shift()
    await openOnly()
    expect(card()).toHaveTextContent(`«${CGT}» solo figura en el archivo como otro tipo de entidad`)
    expect(card()).not.toHaveTextContent('el alias lo cambiaría')
    expect(action(`Aceptar la sugerencia ${CGT}`)).toBeDisabled()
    for (const name of SOURCES) expect(join(name, CGT)).toBeDisabled()

    // Its own type has this one, so the rest can be merged there.
    await chooseCanonical(SOURCES[3]!)
    expect(join(SOURCES[0]!, SOURCES[3]!)).toBeEnabled()
    expect(join(CGT, SOURCES[3]!)).toBeDisabled()
  })

  it('refuses a name that only another type has by the time it is accepted', async () => {
    storeReference(`${ENTITY_AUTHORITIES_SETTING}_organization`, CGT)
    archive.organization!.shift()
    archive.place = []
    await openOnly()
    archive.place = [value(CGT, 3)]
    await fireEvent.click(action(`Aceptar la sugerencia ${CGT}`))
    expect(await inCard().findByRole('alert')).toHaveTextContent(
      'el nombre canónico solo figura como otro tipo'
    )
    expect(mocks.upsert).not.toHaveBeenCalled()
  })

  describe('for people', () => {
    const FULL = 'Roberto H. Crocitto'
    const SHORT = 'Roberto Crocitto'
    const accept = () => fireEvent.click(action(`Aceptar la sugerencia ${FULL}`))

    it('accepts a canonical name that is also a place', async () => {
      archive = { person: [value(FULL, 30), value(SHORT, 1)], place: [value(FULL, 3)] }
      await openOnly()
      await accept()
      await waitFor(() => expect(groups()).toEqual([]))
      expect(merges()).toEqual(into(FULL, [SHORT]))
      expect(inCard().queryByRole('alert')).toBeNull()
    })

    it.each([
      ['a variant that is also a place', [FULL, SHORT], SHORT],
      ['a canonical name that is only a place', [SHORT], FULL],
    ])('refuses %s', async (_, people, place) => {
      storeReference(ENTITY_AUTHORITIES_SETTING, FULL)
      archive = { person: people.map((name) => value(name, 2)), place: [value(place, 3)] }
      await openOnly()
      await accept()
      expect(await inCard().findByRole('alert')).toHaveTextContent('otro tipo de entidad')
      expect(mocks.upsert).not.toHaveBeenCalled()
    })
  })
})
