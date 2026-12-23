import { fireEvent, render, screen, waitFor } from '@testing-library/svelte'
import { beforeEach, describe, expect, it, vi } from 'vitest'

const { invoke, settingsGet } = vi.hoisted(() => ({ invoke: vi.fn(), settingsGet: vi.fn() }))
vi.mock('@tauri-apps/api/core', () => ({ invoke: (...args: unknown[]) => invoke(...args) }))
vi.mock('$lib/settings', async (original) => ({
  ...(await original<typeof import('$lib/settings')>()),
  settingsGet: (...args: unknown[]) => settingsGet(...args),
}))

import type { SyncStatus } from '$lib/sync'
import { syncStore } from '$lib/sync-store'
import WritingShareMenu from './WritingShareMenu.svelte'
import WritingSharePanel from './WritingSharePanel.svelte'

const site = { id: 12, titulo: 'Mi tesis', publicado: false, tiene_documento: true }
const chapter = {
  sitio: 'Mi tesis',
  capitulo: 'Conserveros',
  url: 'https://hlab.com.ar/sitios/mi-tesis/1-conserveros',
  publicado: false,
  creado: true,
}

function answer(replies: Record<string, unknown>) {
  invoke.mockImplementation((command: string) => {
    const reply = replies[command]
    return typeof reply === 'function' ? reply() : Promise.resolve(reply ?? null)
  })
}

function open() {
  return render(WritingSharePanel, {
    mode: 'site',
    documentId: 'doc-1',
    title: 'Conserveros',
    articleHtml: () => Promise.resolve('<p>Texto</p>'),
    onclose: () => {},
  })
}

async function send() {
  const button = await screen.findByRole('button', { name: 'Enviar a mi sitio' })
  await waitFor(() => expect(button).toBeEnabled())
  await fireEvent.click(button)
}

const sent = () =>
  invoke.mock.calls.filter(([command]) => command === 'entropia_web_publish_writing')

describe('WritingSharePanel: publish to my site', () => {
  beforeEach(() => {
    invoke.mockReset()
    settingsGet.mockReset().mockResolvedValue(null)
  })

  it('sends to the site that already has the manuscript', async () => {
    const other = { id: 3, titulo: 'Otro', publicado: true, tiene_documento: false }
    answer({
      entropia_web_sites: { cuenta: 'yo@ejemplo.org', sitios: [other, site] },
      entropia_web_publish_writing: chapter,
    })
    open()
    await send()

    expect(await screen.findByText(/Tu texto ya está en «Mi tesis»/)).toBeInTheDocument()
    expect(screen.queryByRole('button', { name: 'Enviar a mi sitio' })).not.toBeInTheDocument()
    expect(sent()[0]?.[1]).toEqual({
      documentId: 'doc-1',
      title: 'Conserveros',
      html: '<p>Texto</p>',
      siteId: 12,
      newSite: null,
    })
    await fireEvent.click(screen.getByRole('button', { name: 'Revisar en mi sitio' }))
    expect(invoke).toHaveBeenCalledWith('open_external_url', { url: chapter.url })
  })

  it('offers a new site, named after the manuscript, to someone who has none', async () => {
    answer({
      entropia_web_sites: { cuenta: 'yo@ejemplo.org', sitios: [] },
      entropia_web_publish_writing: chapter,
    })
    open()
    expect(await screen.findByLabelText('Nombre del sitio')).toHaveValue('Conserveros')
    await send()
    await waitFor(() =>
      expect(sent()[0]?.[1]).toMatchObject({ siteId: null, newSite: 'Conserveros' })
    )
  })

  it('keeps the result when only the refresh after sending fails', async () => {
    let calls = 0
    answer({
      entropia_web_sites: () =>
        calls++ === 0
          ? Promise.resolve({ cuenta: 'yo@ejemplo.org', sitios: [site] })
          : Promise.reject('sin red'),
      entropia_web_publish_writing: chapter,
    })
    open()
    await send()
    expect(await screen.findByText(/Tu texto ya está en «Mi tesis»/)).toBeInTheDocument()
    expect(screen.queryByRole('alert')).not.toBeInTheDocument()
  })

  it('shows what the site answered when it refuses', async () => {
    answer({
      entropia_web_sites: () => Promise.reject('EntropIA Web respondió 404: No existe.'),
    })
    open()
    expect(await screen.findByRole('alert')).toHaveTextContent('No existe.')
  })

  it('asks to connect without opening the browser, then says the account is connected', async () => {
    let connected = false
    answer({
      entropia_web_sites: () =>
        connected
          ? Promise.resolve({ cuenta: 'yo@ejemplo.org', sitios: [site] })
          : Promise.reject('entropia_web_not_connected'),
      entropia_web_connect_url: 'https://hlab.com.ar/conectar-entropia/x',
      entropia_web_connect: () => {
        connected = true
        return Promise.resolve('yo@ejemplo.org')
      },
    })
    open()
    const button = await screen.findByRole('button', { name: 'Conectar mi cuenta' })
    await waitFor(() => expect(button).toBeEnabled())
    expect(invoke).not.toHaveBeenCalledWith('open_external_url', expect.anything())
    await fireEvent.click(button)
    expect(await screen.findByText(/ya estás conectado/)).toBeInTheDocument()
    await send()
    await waitFor(() => expect(sent()).toHaveLength(1))
  })
})

describe('WritingSharePanel: share with another account (S8)', () => {
  const status = (overrides: Partial<SyncStatus>): SyncStatus => ({
    state: 'idle',
    last_sync_at: 1,
    pending: 0,
    blobs_pending: 0,
    pending_blob_bytes: 0,
    conflicts: 0,
    clock_warning: false,
    ...overrides,
  })
  const shared = () => invoke.mock.calls.filter(([command]) => command === 'sync_writing_share')

  beforeEach(() => {
    invoke.mockReset()
    syncStore.setStatus(status({}))
    answer({
      sync_writing_shares: [],
      sync_now: status({}),
      sync_writing_share: {
        document_id: 'doc-1',
        owner_email: 'yo@ejemplo.org',
        is_owner: true,
        members: ['ana@ejemplo.org'],
      },
    })
  })

  async function share() {
    render(WritingSharePanel, {
      mode: 'share',
      documentId: 'doc-1',
      title: 'Conserveros',
      articleHtml: () => Promise.resolve(''),
      onclose: () => {},
    })
    await fireEvent.input(await screen.findByRole('textbox'), {
      target: { value: 'ana@ejemplo.org' },
    })
    await fireEvent.click(screen.getByRole('button', { name: 'Compartir' }))
    await waitFor(() => expect(invoke).toHaveBeenCalledWith('sync_now'))
    // The queued pass answered; it has not run yet.
    await new Promise((resolve) => setTimeout(resolve))
  }

  it('shares only once the sync has finished', async () => {
    await share()
    syncStore.setStatus(status({ state: 'syncing' }))
    expect(shared()).toHaveLength(0)

    syncStore.setStatus(status({ last_sync_at: 2 }))
    expect(await screen.findByText('ana@ejemplo.org')).toBeInTheDocument()
    expect(shared()).toHaveLength(1)
  })

  // What `sync_writing_share` answers to the server's 404 (src-tauri sync/commands.rs).
  const NOT_ON_SERVER = 'Ese documento todavía no llegó al servidor: sincronizá y volvé a probar.'
  const shareFails = (reason: string, replies: Record<string, unknown> = {}) =>
    answer({
      sync_writing_shares: [],
      sync_now: status({}),
      sync_writing_share: () => Promise.reject(reason),
      ...replies,
    })

  function failSync() {
    syncStore.setStatus(status({ state: 'syncing' }))
    syncStore.setStatus(status({ state: 'error', message: 'el servidor no respondió' }))
  }

  it('shares anyway when the sync fails: the document may already be there', async () => {
    await share()
    expect(shared()).toHaveLength(0)
    failSync()

    expect(await screen.findByText('ana@ejemplo.org')).toBeInTheDocument()
    expect(shared()).toHaveLength(1)
    expect(screen.queryByRole('alert')).not.toBeInTheDocument()
  })

  it('shows the share error when both fail for different reasons', async () => {
    shareFails('api error 400 (bad_request): no hay una cuenta con ese email')
    await share()
    failSync()

    const alert = await screen.findByRole('alert')
    expect(alert).toHaveTextContent('no hay una cuenta con ese email')
    expect(alert).not.toHaveTextContent('el servidor no respondió')
    expect(shared()).toHaveLength(1)
  })

  it('shows the sync error when the share fails because the document never arrived', async () => {
    shareFails(NOT_ON_SERVER)
    await share()
    failSync()

    const alert = await screen.findByRole('alert')
    expect(alert).toHaveTextContent('el servidor no respondió')
    expect(alert).not.toHaveTextContent('todavía no llegó')
    expect(shared()).toHaveLength(1)
  })

  it('shows the share error, never «sync_timeout», when the sync times out', async () => {
    shareFails(NOT_ON_SERVER, { sync_now: () => Promise.reject('sync_timeout') })
    await share()

    const alert = await screen.findByRole('alert')
    expect(alert).toHaveTextContent(NOT_ON_SERVER)
    expect(alert).not.toHaveTextContent('sync_timeout')
    expect(shared()).toHaveLength(1)
  })
})

describe('WritingShareMenu', () => {
  it('lists the choices, with the HLab blog only where its key was saved', async () => {
    settingsGet.mockReset().mockResolvedValue(null)
    const onselect = vi.fn()
    const { unmount } = render(WritingShareMenu, { mode: null, onselect })
    await fireEvent.click(screen.getByRole('button', { name: 'Compartir y publicar' }))
    expect(screen.getAllByRole('menuitem')).toHaveLength(2)
    await fireEvent.click(screen.getByRole('menuitem', { name: 'Publicar en mi sitio' }))
    expect(onselect).toHaveBeenCalledWith('site')
    unmount()

    settingsGet.mockResolvedValue('clave')
    render(WritingShareMenu, { mode: null, onselect })
    await fireEvent.click(screen.getByRole('button', { name: 'Compartir y publicar' }))
    expect(
      await screen.findByRole('menuitem', { name: 'Enviar a hlab.com.ar' })
    ).toBeInTheDocument()
  })
})
