import { fireEvent, render, screen, waitFor } from '@testing-library/svelte'
import { beforeEach, describe, expect, it, vi } from 'vitest'

const { invoke } = vi.hoisted(() => ({ invoke: vi.fn() }))
vi.mock('@tauri-apps/api/core', () => ({ invoke: (...args: unknown[]) => invoke(...args) }))

import WritingShareMenu from './WritingShareMenu.svelte'
import WritingSharePanel from './WritingSharePanel.svelte'
import { webPeek } from '$lib/web-peek'
import { get } from 'svelte/store'
import { syncStore } from '$lib/sync-store'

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

function open(mode: 'site' | 'share' = 'site') {
  return render(WritingSharePanel, {
    mode,
    documentId: 'doc-1',
    title: 'Conserveros',
    articleHtml: () => Promise.resolve('<p>Texto</p>'),
    onclose: () => {},
    onmode,
  })
}

const onmode = vi.fn()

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
      blog: false,
    })
    await fireEvent.click(screen.getByRole('button', { name: 'Ver cómo queda' }))
    expect(get(webPeek)).toEqual({ url: chapter.url })
    webPeek.set(null)
  })

  it('offers the HLab blog only to an account that may write there', async () => {
    const replies = (blog: unknown) => ({
      entropia_web_sites: {
        cuenta: 'yo@ejemplo.org',
        sitios: [{ ...site, tiene_documento: false }],
        blog,
      },
      entropia_web_publish_writing: { ...chapter, sitio: 'Blog del HLab' },
    })
    answer(replies(null))
    const { unmount } = open()
    await fireEvent.click(await screen.findByRole('button', { name: 'Mi tesis' }))
    const names = screen.getAllByRole('menuitemradio').map((option) => option.textContent?.trim())
    expect(names).toEqual(['Mi tesis', 'Crear un sitio nuevo'])
    unmount()

    // Already sent there: it comes chosen.
    answer(replies({ tiene_documento: true }))
    open()
    expect(await screen.findByText('Blog del HLab')).toBeInTheDocument()
    await send()
    await waitFor(() =>
      expect(sent()[0]?.[1]).toMatchObject({ siteId: null, newSite: null, blog: true })
    )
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
      entropia_web_connect_url: 'https://hlab.com.ar/conectar-entropia/x?puerto=50123',
      entropia_web_connect: () => {
        connected = true
        return Promise.resolve('yo@ejemplo.org')
      },
    })
    open()
    const button = await screen.findByRole('button', { name: 'Ya tengo cuenta' })
    await waitFor(() => expect(button).toBeEnabled())
    expect(get(webPeek)).toBeNull()
    await fireEvent.click(button)
    expect(await screen.findByText(/ya estás conectado/)).toBeInTheDocument()
    await send()
    await waitFor(() => expect(sent()).toHaveLength(1))
  })

  it('opens the sign-up for a new account, and brings a closed window back', async () => {
    const page = 'https://hlab.com.ar/conectar-entropia/x?puerto=50123'
    answer({
      entropia_web_sites: () => Promise.reject('entropia_web_not_connected'),
      entropia_web_connect_url: page,
      entropia_web_connect: () => new Promise(() => {}),
    })
    open()
    const create = await screen.findByRole('button', { name: 'Crear cuenta y seguir' })
    await waitFor(() => expect(create).toBeEnabled())
    await fireEvent.click(create)
    await waitFor(() => expect(get(webPeek)?.url).toBe(`${page}&cuenta=nueva`))
    webPeek.set(null)
    await fireEvent.click(screen.getByRole('button', { name: 'Ya tengo cuenta' }))
    await waitFor(() => expect(get(webPeek)?.url).toBe(page))
  })
})

describe('WritingShareMenu', () => {
  it('lists the two choices', async () => {
    const onselect = vi.fn()
    render(WritingShareMenu, { mode: null, onselect })
    await fireEvent.click(screen.getByRole('button', { name: 'Compartir o enviar a mi sitio' }))
    expect(screen.getAllByRole('menuitem')).toHaveLength(2)
    await fireEvent.click(screen.getByRole('menuitem', { name: 'Enviar a mi sitio' }))
    expect(onselect).toHaveBeenCalledWith('site')
  })
})

describe('WritingSharePanel: share with another account', () => {
  const off = {
    state: 'disabled' as const,
    last_sync_at: null,
    pending: 0,
    blobs_pending: 0,
    pending_blob_bytes: 0,
    conflicts: 0,
    clock_warning: false,
  }
  const shared = {
    document_id: 'doc-1',
    owner_email: 'yo@ejemplo.org',
    members: ['otra@ejemplo.org'],
    is_owner: true,
  }

  beforeEach(() => {
    invoke.mockReset()
    onmode.mockReset()
    syncStore.reset()
  })

  async function shareWith(address: string) {
    await fireEvent.input(await screen.findByLabelText('Mail de su cuenta de EntropIA'), {
      target: { value: address },
    })
    await fireEvent.click(screen.getByRole('button', { name: 'Compartir' }))
  }

  it('creates the cloud account first, shares, and leads on to publishing', async () => {
    answer({ sync_status: off, sync_writing_shares: [], sync_writing_share: shared })
    open('share')

    expect(await screen.findByText(/necesitás una cuenta de EntropIA Cloud/)).toBeInTheDocument()
    await fireEvent.input(screen.getByLabelText('Tu mail'), {
      target: { value: 'yo@ejemplo.org' },
    })
    await fireEvent.input(screen.getByLabelText('Contraseña'), {
      target: { value: 'una-clave-larga' },
    })
    await fireEvent.click(screen.getByRole('button', { name: 'Crear cuenta y seguir' }))

    expect(await screen.findByText(/Tu cuenta está lista/)).toBeInTheDocument()
    const commands = invoke.mock.calls.map(([command]) => command as string)
    expect(commands.indexOf('sync_register_account')).toBeGreaterThan(-1)
    expect(commands.indexOf('sync_login')).toBeGreaterThan(
      commands.indexOf('sync_register_account')
    )

    await shareWith('otra@ejemplo.org')
    expect(await screen.findByText(/Listo: otra@ejemplo\.org lo recibe/)).toBeInTheDocument()
    await fireEvent.click(screen.getByRole('button', { name: /También querés ver/ }))
    expect(onmode).toHaveBeenCalledWith('site')
  })

  it('uploads a document the server does not have yet, then shares it', async () => {
    let uploaded = false
    answer({
      sync_status: { ...off, state: 'idle' },
      sync_writing_shares: [],
      sync_writing_share: () =>
        uploaded
          ? Promise.resolve(shared)
          : Promise.reject(
              'Ese documento todavía no llegó al servidor: sincronizá y volvé a probar.'
            ),
      sync_now: () => {
        uploaded = true
        queueMicrotask(() => syncStore.setStatus({ ...off, state: 'idle', last_sync_at: 5 }))
        return Promise.resolve(null)
      },
    })
    open('share')
    await shareWith('otra@ejemplo.org')
    expect(await screen.findByText(/Listo: otra@ejemplo\.org lo recibe/)).toBeInTheDocument()
  })

  it('says what to do when the other person has no account', async () => {
    answer({
      sync_status: { ...off, state: 'idle' },
      sync_writing_shares: [],
      sync_writing_share: () =>
        Promise.reject('api error 400 (bad_request): no existe una cuenta con ese email'),
    })
    open('share')
    await shareWith('otra@ejemplo.org')
    expect(
      await screen.findByText(/otra@ejemplo\.org todavía no tiene cuenta de EntropIA Cloud/)
    ).toBeInTheDocument()
  })

  // What `sync_writing_share` answers to the server's 404 (src-tauri sync/commands.rs).
  const NOT_ON_SERVER = 'Ese documento todavía no llegó al servidor: sincronizá y volvé a probar.'
  const idle = { ...off, state: 'idle' as const, last_sync_at: 1 }
  const shares = () => invoke.mock.calls.filter(([command]) => command === 'sync_writing_share')

  /** Shares a document the server lacks; `then` is what it answers after the sync. */
  async function shareMissing(
    then: () => Promise<unknown>,
    syncNow: () => Promise<unknown> = () => Promise.resolve(idle)
  ) {
    let calls = 0
    answer({
      sync_status: idle,
      sync_writing_shares: [],
      sync_now: syncNow,
      sync_writing_share: () => (calls++ === 0 ? Promise.reject(NOT_ON_SERVER) : then()),
    })
    open('share')
    await shareWith('otra@ejemplo.org')
    await waitFor(() => expect(invoke).toHaveBeenCalledWith('sync_now'))
    // The queued pass answered; it has not run yet.
    await new Promise((resolve) => setTimeout(resolve))
  }

  function failSync() {
    syncStore.setStatus({ ...idle, state: 'syncing' })
    syncStore.setStatus({ ...idle, state: 'error', message: 'el servidor no respondió' })
  }

  it('retries a missing document only once the sync has finished', async () => {
    await shareMissing(() => Promise.resolve(shared))
    syncStore.setStatus({ ...idle, state: 'syncing' })
    expect(shares()).toHaveLength(1)
    expect(screen.getByText(/Subiendo a la nube antes de compartir/)).toBeInTheDocument()

    syncStore.setStatus({ ...idle, last_sync_at: 2 })
    expect(await screen.findByText(/Listo: otra@ejemplo\.org lo recibe/)).toBeInTheDocument()
    expect(shares()).toHaveLength(2)
  })

  it('shares anyway when the sync fails: the document may already be there', async () => {
    await shareMissing(() => Promise.resolve(shared))
    expect(shares()).toHaveLength(1)
    failSync()

    expect(await screen.findByText(/Listo: otra@ejemplo\.org lo recibe/)).toBeInTheDocument()
    expect(shares()).toHaveLength(2)
    expect(screen.queryByRole('alert')).not.toBeInTheDocument()
  })

  it('shows the share error when both fail for different reasons', async () => {
    await shareMissing(() =>
      Promise.reject('api error 400 (bad_request): no podés compartir con vos mismo')
    )
    failSync()

    const alert = await screen.findByRole('alert')
    expect(alert).toHaveTextContent(/^no podés compartir con vos mismo$/)
    expect(shares()).toHaveLength(2)
  })

  it('shows the sync error when the document never arrived', async () => {
    await shareMissing(() => Promise.reject(NOT_ON_SERVER))
    failSync()

    const alert = await screen.findByRole('alert')
    expect(alert).toHaveTextContent('el servidor no respondió')
    expect(alert).not.toHaveTextContent('todavía no llegó')
    expect(shares()).toHaveLength(2)
    expect(screen.queryByText(/Subiendo a la nube/)).not.toBeInTheDocument()
  })

  it('explains a sync that times out, never showing «sync_timeout»', async () => {
    await shareMissing(
      () => Promise.reject(NOT_ON_SERVER),
      () => Promise.reject('sync_timeout')
    )

    const alert = await screen.findByRole('alert')
    expect(alert).toHaveTextContent('La sincronización está tardando más de lo esperado.')
    expect(alert).not.toHaveTextContent('sync_timeout')
    expect(shares()).toHaveLength(2)
  })
})
