import { fireEvent, render, screen, within } from '@testing-library/svelte'
import { tick } from 'svelte'
import { beforeEach, expect, it, vi } from 'vitest'
import type { AliasRevisionChange, AliasRevisions } from '$lib/alias-revisions'
import { locale, t } from '$lib/i18n'
import EntityAliasRevisions from './EntityAliasRevisions.svelte'

const invoke = vi.hoisted(() => vi.fn())
vi.mock('@tauri-apps/api/core', () => ({ invoke }))

const page = { itemId: 'i', assetId: 'a', changeId: 11, stream: 'entities' } as const
const whole = { ...page, assetId: null, stream: 'triples' } as const
const preview = {
  provider: 'OpenAI',
  endpoint: 'https://example.test',
  model: 'model-x',
  endpointId: 'opaque',
}
const change: AliasRevisionChange = {
  ...page,
  title: 'Notebook',
  changedAt: Date.UTC(2026, 4, 1),
  page: 3,
  reason: 'extraction_update',
  pending: [page, whole],
  completed: [],
}
const snapshot: AliasRevisions = { changes: [change], unverified: true, classify: () => 'active' }
const click = (name: string | RegExp) => fireEvent.click(screen.getByRole('button', { name }))
const confirm = () => screen.queryByRole('button', { name: 'Confirm and send' })

async function open(changes = [change]) {
  const view = render(EntityAliasRevisions, { snapshot: { ...snapshot, changes } })
  expect(screen.getByText(t('aliasRevisions.unverified'))).toBeVisible()
  await fireEvent.click(screen.getByText('Change history'))
  expect(invoke).not.toHaveBeenCalled()
  return view
}

beforeEach(() => {
  locale.set('en')
  invoke.mockReset()
})

it('pages the history and keeps superseded and completed streams read-only', async () => {
  const older = Array.from({ length: 10 }, (_, changeId): AliasRevisionChange => ({
    ...change,
    changeId,
    title: null,
    page: null,
    reason: null,
    pending: [],
    completed: ['entities'],
  }))
  await open([change, ...older])
  const rows = screen.getAllByRole('listitem')
  expect(rows).toHaveLength(10)
  expect(rows[0]).toHaveTextContent(/Notebook.*Page 3.*2026.*Extracted text edited/)
  expect(rows[0]).toHaveTextContent(/Entities.*Pending.*Triples.*Pending/)
  expect(screen.getAllByRole('button', { name: /Review request/ })).toHaveLength(2)
  await click(/^Next page/)
  expect(screen.getByRole('listitem')).toHaveTextContent(
    /Unknown change.*Entities.*Completed.*Triples.*Superseded/
  )
  expect(screen.queryByText('Review request')).not.toBeInTheDocument()
  expect(invoke).not.toHaveBeenCalled()
})

it('discloses the exact target and sends only the separately confirmed scope once', async () => {
  await open()
  invoke.mockResolvedValueOnce(preview).mockResolvedValueOnce(true)
  await click(/Review request.*Triples/)
  expect(invoke.mock.calls).toEqual([['alias_revision_preview', { scope: whole }]])
  const panel = within(screen.getByRole('group', { name: /Notebook.*Document.*Triples/ }))
  expect(panel.getByText(t('aliasRevisions.disclosure'))).toBeVisible()
  for (const value of [preview.provider, preview.endpoint, preview.model]) {
    expect(panel.getByText(value)).toBeVisible()
  }
  expect(screen.queryByText(preview.endpointId)).not.toBeInTheDocument()
  const button = panel.getByRole('button', { name: 'Confirm and send' })
  button.click()
  button.click()
  await screen.findByText(/Triples.*Completed/)
  expect(invoke.mock.calls.slice(1)).toEqual([
    ['alias_revision_confirm', { scope: whole, confirmed: preview }],
  ])
  expect(confirm()).toBeNull()
  expect(screen.getByRole('listitem')).toHaveTextContent(/Entities.*Pending.*Triples.*Completed/)
})

it('drops cancelled and late previews, and revokes an open confirmation on refresh', async () => {
  const { rerender } = await open()
  let resolve!: (value: typeof preview) => void
  invoke.mockReturnValueOnce(new Promise((done) => (resolve = done))).mockResolvedValue(preview)
  await click(/Review request.*Entities/)
  await rerender({ snapshot: { ...snapshot } })
  await click(/Review request.*Triples/)
  resolve({ ...preview, model: 'stale' })
  await tick()
  expect(screen.queryByText('stale')).toBeNull()
  await click('Cancel')
  expect(confirm()).toBeNull()
  await click(/Review request.*Entities/)
  expect(screen.getByRole('group', { name: /Notebook.*Page 3.*Entities/ })).toBeVisible()
  await rerender({ snapshot: { ...snapshot } })
  expect(confirm()).toBeNull()
  expect(invoke.mock.calls).toEqual(
    [page, whole, page].map((scope) => ['alias_revision_preview', { scope }])
  )
})

it('requires another preview after failure or rejection and never exposes IPC errors', async () => {
  await open()
  invoke
    .mockRejectedValueOnce('private')
    .mockResolvedValueOnce(preview)
    .mockResolvedValueOnce(false)
  await click(/Review request.*Entities/)
  expect(screen.getByRole('alert')).toHaveTextContent(t('aliasRevisions.failed'))
  expect(screen.queryByText(/private/)).toBeNull()
  expect(confirm()).toBeNull()
  await click(/Review request.*Entities/)
  await click('Confirm and send')
  expect(screen.getByRole('alert')).toHaveTextContent(t('aliasRevisions.changed'))
  expect(confirm()).toBeNull()
  expect(invoke).toHaveBeenCalledTimes(3)
})
