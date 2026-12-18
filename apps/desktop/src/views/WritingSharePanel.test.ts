import { fireEvent, render, screen, waitFor } from '@testing-library/svelte'
import { beforeEach, describe, expect, it, vi } from 'vitest'

const { invoke, settingsGet } = vi.hoisted(() => ({ invoke: vi.fn(), settingsGet: vi.fn() }))
vi.mock('@tauri-apps/api/core', () => ({ invoke: (...args: unknown[]) => invoke(...args) }))
vi.mock('$lib/settings', async (original) => ({
  ...(await original<typeof import('$lib/settings')>()),
  settingsGet: (...args: unknown[]) => settingsGet(...args),
}))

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
    documentId: 'doc-1',
    title: 'Conserveros',
    articleHtml: () => Promise.resolve('<p>Texto</p>'),
    onclose: () => {},
  })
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
    await fireEvent.click(screen.getByRole('button', { name: 'Publicar en mi sitio' }))
    await fireEvent.click(await screen.findByRole('button', { name: 'Enviar a mi sitio' }))

    expect(await screen.findByText(/oculto hasta que lo publiques/)).toBeInTheDocument()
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
    await fireEvent.click(screen.getByRole('button', { name: 'Publicar en mi sitio' }))
    expect(await screen.findByLabelText('Nombre del sitio')).toHaveValue('Conserveros')
    await fireEvent.click(screen.getByRole('button', { name: 'Enviar a mi sitio' }))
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
    await fireEvent.click(screen.getByRole('button', { name: 'Publicar en mi sitio' }))
    await fireEvent.click(await screen.findByRole('button', { name: 'Enviar a mi sitio' }))
    expect(await screen.findByText(/oculto hasta que lo publiques/)).toBeInTheDocument()
    expect(screen.queryByRole('alert')).not.toBeInTheDocument()
  })

  it('shows what the site answered when it refuses', async () => {
    answer({
      entropia_web_sites: () => Promise.reject('EntropIA Web respondió 404: No existe.'),
    })
    open()
    await fireEvent.click(screen.getByRole('button', { name: 'Publicar en mi sitio' }))
    expect(await screen.findByRole('alert')).toHaveTextContent('No existe.')
  })

  it('shows the HLab blog only where its key was saved', async () => {
    answer({})
    const { unmount } = open()
    await waitFor(() => expect(settingsGet).toHaveBeenCalled())
    expect(screen.queryByRole('button', { name: 'Enviar a hlab.com.ar' })).not.toBeInTheDocument()
    unmount()

    settingsGet.mockResolvedValue('clave')
    open()
    expect(await screen.findByRole('button', { name: 'Enviar a hlab.com.ar' })).toBeInTheDocument()
  })
})
