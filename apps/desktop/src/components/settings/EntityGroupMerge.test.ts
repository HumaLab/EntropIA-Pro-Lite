/** Merging several suggested groups by hand, through the whole Alias tab. */
import { buildAliasResolver, normalizeEntityAliasKey } from '@entropia/store'
import { fireEvent, render, screen, waitFor, within } from '@testing-library/svelte'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { ENTITY_AUTHORITIES_SETTING, emptyAuthorityState } from '$lib/entity-authorities'
import { locale, t } from '$lib/i18n'
import EntityAliasesTab from './EntityAliasesTab.svelte'

const mocks = vi.hoisted(() => ({
  listen: vi.fn(),
  list: vi.fn(),
  upsert: vi.fn(),
  distinct: vi.fn(),
  geo: vi.fn(),
  stored: new Map<string, string>(),
  select: vi.fn(),
}))

vi.mock('@tauri-apps/api/event', () => ({ listen: mocks.listen }))
vi.mock('$lib/tauri-db-client', () => ({ createTauriDbClient: () => ({ select: mocks.select }) }))
vi.mock('$lib/entity-alias-kinds', () => ({ loadAliasKinds: async () => new Map() }))
vi.mock('$lib/entity-match-context', () => ({
  loadAliasMentions: async () => [],
  loadMatchContext: async () => new Map(),
  loadDistinctTriples: async () => [],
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
type Row = { id: string; aliasKey: string; alias: string; canonical: string }

const value = (name: string, mentions = 1): Value => ({ value: name, mentions })
const row = (alias: string, canonical: string): Row => ({
  id: alias,
  aliasKey: normalizeEntityAliasKey(alias),
  alias,
  canonical,
})

const FULL = 'Confederación General del Trabajo'
const PLAIN = 'Confederacion General del Trabajo'
const REGIONAL = 'C.G.T. Regional Mar del Plata'

let rows: Row[]
let archive: Record<string, Value[]>

beforeEach(() => {
  locale.set('es')
  vi.clearAllMocks()
  mocks.listen.mockResolvedValue(vi.fn())
  mocks.stored.clear()
  mocks.select.mockReset().mockResolvedValue([])
  rows = []
  archive = {
    person: [value('C.G.T', 1), value('C. G. T', 14)],
    organization: [
      value('C.G.T', 538),
      value('CGT', 277),
      value('C. G. T', 55),
      value(FULL, 132),
      value(PLAIN, 12),
      value(REGIONAL, 104),
      value('CGT Regional Mar del Plata', 5),
    ],
  }
  mocks.geo.mockReturnValue([])
  mocks.list.mockImplementation(async () => [...rows])
  mocks.upsert.mockImplementation(async ({ alias, canonical }: Row) => {
    rows = [...rows, row(alias, canonical)]
  })
  mocks.distinct.mockImplementation(async ({ types }: { types: string[] }) =>
    types.flatMap((type) => archive[type] ?? [])
  )
})

const card = () => within(screen.getByRole('region', { name: 'Sugerencias' }))
const dialog = () => within(screen.getByRole('dialog', { name: 'Unir grupos de entidades' }))
const button = (name: string | RegExp) => dialog().getByRole('button', { name })
const confirm = () => button('Unir variantes')
const items = (name: string) =>
  within(dialog().getByRole('region', { name }))
    .queryAllByRole('listitem')
    .map((item) => item.textContent!.replace(/\s+/g, ' ').trim())
const offered = () => items('Grupos disponibles').map((text) => text.split(' Agregar')[0])
const add = (name: string) => fireEvent.click(button(`Agregar ${name}`))
const choose = (name: string) => fireEvent.click(dialog().getByRole('radio', { name }))
const search = (text: string) =>
  fireEvent.input(dialog().getByRole('searchbox', { name: 'Buscar grupos' }), {
    target: { value: text },
  })
const merges = () => mocks.upsert.mock.calls.map(([entry]) => entry)
const into = (canonical: string, ...names: string[]) => names.map((alias) => ({ alias, canonical }))

function store(kind: string, change: Partial<ReturnType<typeof emptyAuthorityState>>): void {
  mocks.stored.set(
    `${ENTITY_AUTHORITIES_SETTING}_${kind}`,
    JSON.stringify({ ...emptyAuthorityState(), ...change })
  )
}

/** Opens the dialog from the suggestion with this canonical name. */
async function open(canonical = FULL): Promise<void> {
  render(EntityAliasesTab)
  await waitFor(() => expect(card().queryByText('Buscando sugerencias…')).toBeNull())
  const group = card()
    .getAllByTestId(/^entity-alias-suggestion-\d+$/)
    .find(
      (item) => within(item).getByTestId('entity-suggestion-name').textContent!.trim() === canonical
    )!
  await fireEvent.click(within(group).getAllByRole('button')[0]!)
  await fireEvent.click(within(group).getByRole('button', { name: /^Unir grupos/ }))
  await ready()
}

const ready = () =>
  waitFor(() =>
    expect(dialog().queryByText('Comprobando qué variantes se pueden unir…')).toBeNull()
  )

describe('Reviewing organization initials', () => {
  async function seeEvidence() {
    mocks.select.mockImplementation(async (sql: string) => {
      if (sql.includes('GROUP BY value')) return archive.organization
      if (sql.includes('json_each')) return [{ pair: 0, total: 61 }]
      return []
    })
    render(EntityAliasesTab)
    const badge = await card().findByText('Posible sigla')
    await fireEvent.click(badge.closest('button')!)
    expect(card().getByText('Documentos compartidos: 61')).toBeVisible()
    expect(card().getByText('Sin períodos para comparar')).toBeVisible()
    expect(merges()).toEqual([])
  }

  it('shows evidence and lets the owner decide the canonical before any alias is saved', async () => {
    await seeEvidence()
    await fireEvent.click(card().getByRole('button', { name: 'Revisar unión' }))
    await ready()
    expect(confirm()).toBeDisabled()
    expect(dialog().queryByRole('radio', { name: REGIONAL })).toBeNull()
    await choose(FULL)
    expect(merges()).toEqual([])
    await fireEvent.click(confirm())
    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull())
    expect(merges()).toEqual(into(FULL, 'CGT', PLAIN))
  })

  it('reviews an alias-only organization target without redirecting it', async () => {
    rows = [row('La Central', 'C.G.T')]
    archive = { organization: [value('La Central'), value(FULL)] }
    await seeEvidence()
    await fireEvent.click(card().getByRole('button', { name: 'Revisar unión' }))
    await ready()
    await choose(FULL)
    expect(confirm()).toBeDisabled()
    await choose('C.G.T')
    await fireEvent.click(confirm())
    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull())
    expect(merges()).toEqual(into('C.G.T', FULL))
  })

  it('does not infer organization targets from shared or unrelated sources', async () => {
    rows = [row('La Central', 'ABC'), row('Otra', 'DEF')]
    archive.person = [value('La Central'), value('Otra')]
    archive.organization!.push(value('La Central'))
    await open()
    expect(offered().join(' ')).not.toMatch(/ABC|DEF/)
  })

  it('dismisses the expansion, not spelling variants on either side', async () => {
    await seeEvidence()
    await fireEvent.click(card().getByRole('button', { name: 'Descartar coincidencia' }))
    await waitFor(() => expect(card().queryByText('Posible sigla')).toBeNull())
    const state = JSON.parse(mocks.stored.get(`${ENTITY_AUTHORITIES_SETTING}_organization`)!)
    expect(state.exclusions).toHaveLength(6)
    for (const { a, b } of state.exclusions) {
      expect([a, b].filter((name) => [FULL, PLAIN].includes(name))).toHaveLength(1)
    }
    expect(card().getByText('C.G.T')).toBeVisible()
    expect(card().getByText(FULL)).toBeVisible()
    expect(merges()).toEqual([])
  })
})

describe('Merging groups by hand', () => {
  it('merges the acronym into the full name, and leaves out what people also use', async () => {
    await open()
    expect(items('Grupos seleccionados')).toHaveLength(1)
    // An acronym is not expanded and a regional is not added by itself.
    expect(dialog().queryByRole('radio', { name: 'CGT' })).toBeNull()

    await search('CGT')
    expect(offered().map((text) => text!.split(' ·')[0])).toEqual([
      expect.stringMatching(/^C\.G\.T /),
      expect.stringMatching(/^C\.G\.T\. Regional/),
      expect.stringMatching(/^C\. G\. T /),
    ])
    await add('C.G.T')
    await add('C. G. T')
    await search('confederacion')
    expect(items('Grupos disponibles')).toEqual([])
    // What was chosen survives another search.
    expect(items('Grupos seleccionados')).toHaveLength(3)

    expect(
      dialog()
        .getAllByRole('radio')
        .some((radio) => (radio as HTMLInputElement).checked)
    ).toBe(false)
    expect(confirm()).toBeDisabled()
    await choose(FULL)
    expect(items('Variantes que se van a unir')).toEqual([`CGT → ${FULL}`, `${PLAIN} → ${FULL}`])
    const pending = items('Pendientes: no se unen')
    expect(pending).toHaveLength(2)
    for (const name of ['C.G.T', 'C. G. T']) {
      expect(pending).toContainEqual(expect.stringContaining(`«${name}» también figura`))
    }
    expect(mocks.upsert).not.toHaveBeenCalled()

    await fireEvent.click(confirm())
    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull())
    expect(merges()).toEqual(into(FULL, 'CGT', PLAIN))
    expect(screen.getByText('Variantes unidas.')).toBeInTheDocument()
    const resolve = buildAliasResolver(rows)
    expect(['CGT', PLAIN, 'C.G.T', 'C. G. T', REGIONAL].map(resolve)).toEqual([
      FULL,
      FULL,
      'C.G.T',
      'C. G. T',
      REGIONAL,
    ])
  })

  it('searches every group of the type whatever the list shows', async () => {
    archive.place = [value('Estancia La Unión', 9), value('Estancia La Union')]
    archive.organization!.push(
      ...Array.from({ length: 15 }, (_, i) => value(`Club ${String(i).padStart(2, '0')}`, 900 - i))
    )
    await open()
    expect(items('Grupos disponibles')).toHaveLength(10)
    await fireEvent.click(button('Mostrar más'))
    expect(items('Grupos disponibles')).toHaveLength(18)
    expect(dialog().queryByRole('button', { name: 'Mostrar más' })).toBeNull()
    await search('union')
    expect(dialog().getByText(t('entityGroupMerge.empty'))).toBeInTheDocument()
    await search('c. g. t.')
    expect(items('Grupos disponibles')).toHaveLength(3)
  })

  it.each(['Cancelar', 'Escape'])('writes nothing on %s', async (way) => {
    await open()
    await add('C.G.T')
    await choose(FULL)
    if (way === 'Escape') await fireEvent.keyDown(window, { key: 'Escape' })
    else await fireEvent.click(button(way))
    expect(screen.queryByRole('dialog')).toBeNull()
    expect(mocks.upsert).not.toHaveBeenCalled()
    expect(mocks.stored.size).toBe(0)
  })

  it('needs a variant that joins two groups', async () => {
    archive.person!.push(value('CGT'))
    await open()
    await choose(FULL)
    expect(items('Variantes que se van a unir')).toEqual([`${PLAIN} → ${FULL}`])
    expect(confirm()).toBeDisabled()
    await add('C.G.T')
    expect(dialog().getByText(t('entityGroupMerge.noBridge'))).toBeInTheDocument()
    expect(confirm()).toBeDisabled()
    // The shared name stays as it is, so it can be the one the others lead to.
    await choose('C.G.T')
    expect(confirm()).toBeEnabled()
    await fireEvent.click(button(/^Quitar Confederación/))
    expect(confirm()).toBeDisabled()
  })

  it('keeps chains, discarded matches and reference names out', async () => {
    rows = [row('Central obrera', 'CGT')]
    archive.organization!.push(value('Central Obrera Argentina'), value('Gremio'))
    store('organization', {
      authorities: [{ id: 'a', name: 'Gremio' }],
      exclusions: [{ a: FULL, b: 'Central Obrera Argentina' }],
    })
    await open()
    await add('CGT')
    await add('Central Obrera Argentina')
    await add('Gremio')
    await choose(FULL)
    expect(items('Variantes que se van a unir')).toEqual([`${PLAIN} → ${FULL}`])
    const pending = items('Pendientes: no se unen').join('\n')
    expect(pending).toMatch(/«CGT» ya se usa como nombre canónico/)
    expect(pending).toContain(`Central Obrera Argentina ${t('entityGroupMerge.excluded')}`)
    expect(pending).toContain(`Gremio ${t('entityGroupMerge.reference')}`)
    expect(confirm()).toBeDisabled()
  })

  it.each<[string, () => void]>([
    ['another type starts using a variant', () => archive.person!.push(value('CGT'))],
    ['a new spelling joins a chosen group', () => archive.organization!.push(value('C.G.T..'))],
    ['a variant gets an alias', () => (rows = [row('CGT', 'Otra central')])],
    ['a pair is discarded', () => store('organization', { exclusions: [{ a: 'CGT', b: FULL }] })],
  ])('writes nothing when %s after the preview', async (_, change) => {
    await open()
    await add('C.G.T')
    await choose(FULL)
    expect(confirm()).toBeEnabled()
    change()
    await fireEvent.click(confirm())
    expect(await dialog().findByRole('alert')).toHaveTextContent(t('entityGroupMerge.changed'))
    await ready()
    expect(mocks.upsert).not.toHaveBeenCalled()
    expect(items('Grupos seleccionados')).toHaveLength(2)
  })

  it('blocks every other change while it saves, and shows a failure', async () => {
    let fail!: () => void
    mocks.upsert.mockImplementationOnce(
      () => new Promise((_, reject) => (fail = () => reject(new Error('db locked'))))
    )
    rows = [row('Bs. As.', 'Buenos Aires')]
    await open()
    await add('C.G.T')
    await choose(FULL)
    await fireEvent.click(confirm())
    await waitFor(() => expect(mocks.upsert).toHaveBeenCalledOnce())
    expect(confirm()).toBeDisabled()
    expect(button('Cancelar')).toBeDisabled()
    await fireEvent.keyDown(window, { key: 'Escape' })
    expect(screen.getByRole('button', { name: 'Eliminar el alias Bs. As.' })).toBeDisabled()

    fail()
    expect(await dialog().findByRole('alert')).toHaveTextContent('No se pudo guardar el alias.')
    await ready()
    expect(confirm()).toBeEnabled()
    await fireEvent.click(confirm())
    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull())
    expect(rows.map(({ alias }) => alias)).toEqual(['Bs. As.', 'CGT', PLAIN])
  })

  it('reports the saved alias after a revision closes the merge preview mid-save', async () => {
    await open()
    await add('C.G.T')
    await choose(FULL)
    const subscription = mocks.listen.mock.calls.find(
      ([name]) => name === 'alias-revisions-changed'
    )!
    mocks.upsert.mockImplementationOnce(async ({ alias, canonical }: Row) => {
      rows.push(row(alias, canonical))
      subscription[1]()
    })
    await fireEvent.click(confirm())
    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull())
    expect(await card().findByText(/Ya se guardó:/)).toBeVisible()
    expect(card().getByRole('alert')).toHaveTextContent(`Ya se guardó: CGT → ${FULL}`)
    expect(merges()).toEqual(into(FULL, 'CGT'))
    expect(rows).toEqual([row('CGT', FULL)])
  })

  it('names the aliases already saved when a later variant fails', async () => {
    mocks.upsert
      .mockImplementationOnce(async () => rows.push(row('CGT', FULL)))
      .mockRejectedValueOnce(new Error('db locked'))
    await open()
    await add('C.G.T')
    await choose(FULL)
    await fireEvent.click(confirm())
    expect(await dialog().findByRole('alert')).toHaveTextContent(`Ya se guardó: CGT → ${FULL}`)
    expect(rows).toEqual([row('CGT', FULL)])
  })

  it('merges nothing until the names could be checked', async () => {
    await open()
    await fireEvent.click(button('Cancelar'))
    mocks.list.mockRejectedValueOnce(new Error('db locked'))
    await fireEvent.click(card().getByRole('button', { name: /^Unir grupos/ }))
    expect(await dialog().findByRole('alert')).toHaveTextContent('db locked')
    expect(confirm()).toBeDisabled()
    await fireEvent.click(button('Reintentar'))
    await waitFor(() => expect(items('Grupos seleccionados')).toHaveLength(1))
    expect(dialog().queryByRole('alert')).toBeNull()
  })

  it('is offered for places too, never for people or dates', async () => {
    archive = {
      person: [value('Roberto H. Crocitto', 30), value('Roberto Crocitto')],
      place: [value('Estancia La Unión', 20), value('Estancia La Union')],
      date: [value('año 1810', 8), value('Año 1810.')],
    }
    render(EntityAliasesTab)
    await waitFor(() => expect(card().queryByText('Buscando sugerencias…')).toBeNull())
    for (const group of card().getAllByTestId(/^entity-alias-suggestion-\d+$/)) {
      await fireEvent.click(within(group).getAllByRole('button')[0]!)
    }
    const offers = card().getAllByRole('button', { name: /^Unir grupos/ })
    expect(offers.map((offer) => offer.getAttribute('aria-label'))).toEqual([
      'Unir grupos: Estancia La Unión',
    ])
  })
})
