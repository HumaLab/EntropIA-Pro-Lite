import { render, screen, waitFor, within } from '@testing-library/svelte'
import { tick } from 'svelte'
import { beforeEach, expect, it, vi } from 'vitest'
import { loadAliasRevisions, type AliasRevisions } from '$lib/alias-revisions'
import { invalidateEntityAliases } from '$lib/entity-aliases'
import { locale, t } from '$lib/i18n'
import EntityAliasesTab from './EntityAliasesTab.svelte'

const { listen } = vi.hoisted(() => ({ listen: vi.fn() }))
vi.mock('@tauri-apps/api/event', () => ({ listen }))
vi.mock('$lib/alias-revisions', () => ({ loadAliasRevisions: vi.fn() }))
vi.mock('$lib/entity-geo', () => ({ geoEntries: () => [] }))
vi.mock('$lib/settings', async (original) => ({
  ...(await original<typeof import('$lib/settings')>()),
  settingsGet: async () => null,
}))
vi.mock('$lib/tauri-db-client', () => ({ createTauriDbClient: () => ({ select: async () => [] }) }))
vi.mock('$lib/db', () => ({
  getStore: () => ({
    entityAliases: {
      list: async () => [
        { id: 'a', alias: 'Bs. As.', aliasKey: 'bs. as.', canonical: 'Buenos Aires' },
        { id: 'b', alias: 'Mdme. Cuevas', aliasKey: 'mdme. cuevas', canonical: 'Carmela Cuevas' },
      ],
    },
    entities: { listDistinctValues: async () => [] },
  }),
}))

const load = vi.mocked(loadAliasRevisions)
const snapshot: AliasRevisions = {
  unverified: true,
  changes: [],
  classify: ({ alias }) => (alias === 'Bs. As.' ? 'review' : 'noMentions'),
}
const row = (id: string) => within(screen.getByTestId(`entity-alias-row-${id}`))
function changed() {
  const subscription = listen.mock.calls.find(([name]) => name === 'alias-revisions-changed')
  subscription![1]({ payload: null })
}

beforeEach(() => {
  locale.set('es')
  invalidateEntityAliases()
  listen.mockReset().mockResolvedValue(vi.fn())
  load.mockReset()
})

it('keeps aliases usable while loading, then shows the warning and each saved alias status', async () => {
  let resolve!: (value: AliasRevisions) => void
  load.mockReturnValueOnce(
    new Promise((done) => {
      resolve = done
    })
  )
  render(EntityAliasesTab)
  await waitFor(() => expect(row('a').getByRole('button', { name: /Eliminar/ })).toBeEnabled())
  expect(screen.getByText(t('aliasRevisions.loading'))).toBeInTheDocument()
  resolve(snapshot)
  expect(await screen.findByText(t('aliasRevisions.unverified'))).toBeInTheDocument()
  expect(row('a').getByText('Para revisar')).toBeInTheDocument()
  expect(row('b').getByText('Sin menciones')).toBeInTheDocument()
  expect(load).toHaveBeenCalledTimes(1)
})

it('removes stale history immediately and ignores an older success after a newer failure', async () => {
  let resolve!: (value: AliasRevisions) => void
  load
    .mockResolvedValueOnce(snapshot)
    .mockReturnValueOnce(
      new Promise((done) => {
        resolve = done
      })
    )
    .mockRejectedValueOnce(new Error('locked'))
  render(EntityAliasesTab)
  await screen.findByText('Para revisar')
  changed()
  await tick()
  expect(screen.queryByText(t('aliasRevisions.title'))).toBeNull()
  expect(screen.queryByText('Para revisar')).toBeNull()
  expect(screen.getByText(t('aliasRevisions.loading'))).toBeInTheDocument()
  changed()
  await screen.findByText(t('aliasRevisions.failed'))
  resolve(snapshot)
  await tick()
  expect(screen.getByText(t('aliasRevisions.failed'))).toBeInTheDocument()
  expect(screen.queryByText(t('aliasRevisions.unverified'))).toBeNull()
  expect(row('a').getByText('Buenos Aires')).toBeInTheDocument()
})
