/**
 * How often opening the Alias tab reads the archive (T2 of
 * `odd/tasks/organization-initials.md`, S2). Every loader here is the real one:
 * only the database underneath is replaced.
 */
import { fireEvent, render, screen, waitFor, within } from '@testing-library/svelte'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { invalidateEntityAliases } from '$lib/entity-aliases'
import { locale } from '$lib/i18n'
import EntityAliasesTab from './EntityAliasesTab.svelte'

const mocks = vi.hoisted(() => ({
  list: vi.fn(),
  upsert: vi.fn(),
  remove: vi.fn(),
  distinct: vi.fn(),
  select: vi.fn(),
}))

vi.mock('$lib/entity-geo', () => ({ geoEntries: () => [] }))
vi.mock('$lib/settings', async (importOriginal) => ({
  ...(await importOriginal<typeof import('$lib/settings')>()),
  settingsGet: async () => null,
  settingsSet: async () => undefined,
}))
vi.mock('$lib/tauri-db-client', () => ({ createTauriDbClient: () => ({ select: mocks.select }) }))
vi.mock('$lib/db', () => ({
  getStore: () => ({
    entityAliases: { list: mocks.list, upsert: mocks.upsert, delete: mocks.remove },
    entities: { listDistinctValues: mocks.distinct },
  }),
}))

const row = (alias: string, canonical: string) => ({
  id: alias,
  aliasKey: alias.toLowerCase(),
  alias,
  canonical,
  createdAt: 1,
  updatedAt: 1,
})

/** What the archive holds, by stored entity type, and the types that fail. */
let archive: Record<string, string[]>
let broken: Set<string>

beforeEach(() => {
  locale.set('es')
  vi.clearAllMocks()
  invalidateEntityAliases()
  archive = {
    person: ['Carmela Cuevas'],
    place: ['Buenos Aires'],
    organization: ['Y.P.F.', 'YPF'],
    date: ['1810'],
  }
  broken = new Set()
  mocks.list.mockResolvedValue([
    row('Bs. As.', 'Buenos Aires'),
    row('Mdme. Cuevas', 'Carmela Cuevas'),
  ])
  mocks.select.mockResolvedValue([])
  mocks.distinct.mockImplementation(async ({ types }: { types: string[] }) => {
    if (types.some((type) => broken.has(type))) throw new Error('db locked')
    return types.flatMap((type) => (archive[type] ?? []).map((value) => ({ value, mentions: 1 })))
  })
})

const block = () => screen.getByRole('region', { name: 'Alias de entidades' })
const typeSelect = () => within(block()).getByRole('button', { name: /^Tipo de entidad/ })

/** The stored types of each distinct read, in alphabetical order. */
const distinctReads = () =>
  mocks.distinct.mock.calls.map(([{ types }]) => [...types].sort().join('+')).sort()
const rawReads = (table: string) =>
  mocks.select.mock.calls.filter(([sql]) => sql.includes(`FROM ${table}`)).length

/** Everything was read: the types of the aliases come last. */
async function open(): Promise<void> {
  render(EntityAliasesTab)
  await waitFor(() => expect(typeSelect()).toBeEnabled())
}

async function shownAs(kind: string): Promise<string[]> {
  await fireEvent.click(typeSelect())
  await fireEvent.click(screen.getByRole('menuitemradio', { name: kind }))
  return within(block())
    .queryAllByRole('button', { name: /^Eliminar el alias/ })
    .map((element) => element.getAttribute('aria-label')!.replace('Eliminar el alias ', ''))
}

describe('Reads of the Alias tab', () => {
  it('reads each thing once when it opens', async () => {
    await open()

    expect(distinctReads()).toEqual(['date', 'institution+organization', 'person', 'place'])
    expect(rawReads('entities')).toBe(1)
    expect(rawReads('triples')).toBe(1)
    // The tab's own list, and the one of the resolver the whole app shares.
    expect(mocks.list).toHaveBeenCalledTimes(2)
    expect(await shownAs('Lugares')).toEqual(['Bs. As.'])
    expect(await shownAs('Personas')).toEqual(['Mdme. Cuevas'])
  })

  it('reads all of it again after a change, for the types of the aliases too', async () => {
    await open()
    mocks.distinct.mockClear()
    mocks.select.mockClear()
    archive.place = []
    archive.organization = ['Buenos Aires']
    mocks.list.mockResolvedValue([row('Bs. As.', 'Buenos Aires')])

    await fireEvent.click(screen.getByRole('button', { name: 'Eliminar el alias Mdme. Cuevas' }))
    const dialog = await screen.findByRole('dialog')
    await fireEvent.click(within(dialog).getByRole('button', { name: 'Eliminar' }))

    // Each reader on its own, as nothing is shared after the first load.
    await waitFor(() => expect(distinctReads()).toHaveLength(9))
    expect(new Set(distinctReads()).size).toBe(4)
    expect(rawReads('entities')).toBe(1)
    expect(rawReads('triples')).toBe(1)
    await waitFor(async () => expect(await shownAs('Organizaciones')).toEqual(['Bs. As.']))
    expect(await shownAs('Lugares')).toEqual([])
  })

  it('never uses the first reads for aliases that were read later', async () => {
    mocks.list.mockRejectedValue(new Error('db locked'))
    render(EntityAliasesTab)
    const retry = (await within(block()).findAllByRole('button', { name: 'Reintentar' }))[0]!
    await waitFor(() => expect(retry).toBeEnabled())
    mocks.list.mockResolvedValue([row('Bs. As.', 'Buenos Aires')])
    archive.place = []
    archive.organization = ['Buenos Aires']

    await fireEvent.click(retry)

    await waitFor(() => expect(typeSelect()).toBeEnabled())
    expect(await shownAs('Organizaciones')).toEqual(['Bs. As.'])
  })

  it('checks a merge against the archive as it is then, not as it was opened', async () => {
    await open()
    await fireEvent.click(await screen.findByRole('button', { name: /^Y\.P\.F\. / }))
    const accept = await screen.findByRole('button', { name: 'Aceptar la sugerencia Y.P.F.' })
    await waitFor(() => expect(accept).toBeEnabled())
    mocks.distinct.mockClear()
    archive.place = ['YPF', 'Y.P.F.']
    archive.person = ['YPF', 'Y.P.F.']

    await fireEvent.click(accept)

    expect(await screen.findByText(/^No se puede aceptar: alguna variante/)).toBeInTheDocument()
    expect(distinctReads()).toEqual(expect.arrayContaining(['person', 'place', 'misc', 'custom']))
    expect(mocks.upsert).not.toHaveBeenCalled()
  })

  it('retries the types of the aliases with new reads', async () => {
    broken.add('place')
    render(EntityAliasesTab)
    await within(block()).findByText(/No se pudieron leer los tipos/)
    // The suggestions of the other types do not depend on places.
    expect(await screen.findByText('Y.P.F.')).toBeInTheDocument()
    mocks.distinct.mockClear()
    broken.clear()

    await fireEvent.click(within(block()).getByRole('button', { name: 'Reintentar' }))

    await waitFor(() => expect(typeSelect()).toBeEnabled())
    expect(distinctReads()).toEqual(['date', 'institution+organization', 'person', 'place'])
    expect(await shownAs('Lugares')).toEqual(['Bs. As.'])
  })
})
