import { fireEvent, render, screen, waitFor, within } from '@testing-library/svelte'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import BackupTab from './BackupTab.svelte'
import { locale } from '$lib/i18n'

/**
 * Copias de seguridad: the automatic-backup frequency is a choice the tab
 * reads from and writes to the settings store.
 */

const { invokeMock } = vi.hoisted(() => ({ invokeMock: vi.fn() }))

vi.mock('@tauri-apps/api/core', () => ({ invoke: invokeMock }))

const stored: Record<string, string | null> = {}

describe('BackupTab', () => {
  beforeEach(() => {
    locale.set('es')
    for (const key of Object.keys(stored)) delete stored[key]
    invokeMock.mockReset().mockImplementation((command: string, args?: { key?: string }) => {
      if (command === 'settings_get') return Promise.resolve(stored[args?.key ?? ''] ?? null)
      return Promise.resolve(undefined)
    })
  })

  it('shows the stored frequency on a SelectTrigger named by its label', async () => {
    stored.backup_frequency = 'weekly'
    render(BackupTab)

    const trigger = await screen.findByRole('button', {
      name: 'Copia automática Una vez por semana',
    })
    expect(trigger).toHaveClass('select-trigger', 'select-trigger--quiet', 'select-trigger--sm')
  })

  // Folders granted before 1.8.9 were stored with Windows' verbatim prefix.
  it('shows a folder stored with the \\\\?\\ prefix as a plain path', async () => {
    stored['backend_grant.backup_dir'] = '\\\\?\\E:\\EntropIA-BK'
    render(BackupTab)

    expect(await screen.findByText('E:\\EntropIA-BK')).toBeInTheDocument()
    expect(screen.queryByText(/\\\\\?\\/)).not.toBeInTheDocument()
  })

  it('persists the chosen frequency', async () => {
    render(BackupTab)
    const trigger = await screen.findByRole('button', { name: 'Copia automática Nunca' })

    await fireEvent.click(trigger)
    await fireEvent.click(screen.getByRole('menuitemradio', { name: 'Todos los días' }))

    expect(invokeMock).toHaveBeenCalledWith('settings_set', {
      key: 'backup_frequency',
      value: 'daily',
    })
    await waitFor(() =>
      expect(
        screen.getByRole('button', { name: 'Copia automática Todos los días' })
      ).toBeInTheDocument()
    )
  })

  // Audit item 17: the backup keeps running after the user leaves the tab.
  it('keeps the backup in progress after leaving and coming back, until it ends', async () => {
    stored['backend_grant.backup_dir'] = 'D:/copias'
    let finishBackup: (path: string) => void = () => {}
    invokeMock.mockImplementation((command: string, args?: { key?: string }) => {
      if (command === 'settings_get') return Promise.resolve(stored[args?.key ?? ''] ?? null)
      if (command === 'backup_run_now') {
        return new Promise<string>((resolve) => {
          finishBackup = resolve
        })
      }
      return Promise.resolve(undefined)
    })

    const first = render(BackupTab)
    const runNow = await screen.findByRole('button', { name: 'Hacer una copia ahora' })
    await waitFor(() => expect(runNow).toBeEnabled())
    await fireEvent.click(runNow)
    first.unmount()

    render(BackupTab)
    const again = await screen.findByRole('button', { name: 'Hacer una copia ahora' })
    await waitFor(() => expect(again).toBeDisabled())

    stored['backend_grant.backup_last_at'] = '1700000000000'
    finishBackup('D:/copias/entropia.zip')
    await waitFor(() => expect(again).toBeEnabled())
    expect(invokeMock.mock.calls.filter(([command]) => command === 'backup_run_now')).toHaveLength(
      1
    )
  })

  describe('kept-copy stepper', () => {
    function stepper() {
      const field = screen.getByRole('spinbutton', { name: 'Copias a guardar' })
      const buttons = within(field.closest('.number-field') as HTMLElement)
      return {
        field: field as HTMLInputElement,
        decrease: buttons.getByRole('button', { name: 'Disminuir' }),
        increase: buttons.getByRole('button', { name: 'Aumentar' }),
      }
    }

    function keepSets() {
      return invokeMock.mock.calls.filter(([command]) => command === 'settings_set')
    }

    it('steps the kept copies within 1–100 and saves every change', async () => {
      stored.backup_keep = '5'
      render(BackupTab)

      const { field, decrease, increase } = await waitFor(() => stepper())
      // The stored value arrives asynchronously; wait for it before stepping.
      await waitFor(() => expect(field).toHaveValue(5))

      // A button press saves through the field's change event.
      await fireEvent.click(increase)
      await waitFor(() =>
        expect(invokeMock).toHaveBeenCalledWith('settings_set', {
          key: 'backup_keep',
          value: '6',
        })
      )
      expect(field).toHaveValue(6)

      await fireEvent.click(decrease)
      await waitFor(() =>
        expect(invokeMock).toHaveBeenCalledWith('settings_set', {
          key: 'backup_keep',
          value: '5',
        })
      )
    })

    it('disables the buttons at the bounds and keeps the stored value', async () => {
      stored.backup_keep = '100'
      const maxed = render(BackupTab)
      const top = await waitFor(() => stepper())
      await waitFor(() => expect(top.field).toHaveValue(100))
      expect(top.increase).toHaveAttribute('aria-disabled', 'true')
      await fireEvent.click(top.increase)
      expect(keepSets()).toHaveLength(0)
      maxed.unmount()

      stored.backup_keep = '1'
      render(BackupTab)
      const bottom = await waitFor(() => stepper())
      await waitFor(() => expect(bottom.field).toHaveValue(1))
      expect(bottom.decrease).toHaveAttribute('aria-disabled', 'true')
      await fireEvent.click(bottom.decrease)
      expect(keepSets()).toHaveLength(0)
      expect(bottom.field).toHaveValue(1)
    })

    it('saves typed input, clamped to 1–100 with the default on empty', async () => {
      stored.backup_keep = '5'
      render(BackupTab)
      const { field } = await waitFor(() => stepper())
      await waitFor(() => expect(field).toHaveValue(5))

      await fireEvent.input(field, { target: { value: '42' } })
      await fireEvent.change(field)
      await waitFor(() =>
        expect(invokeMock).toHaveBeenCalledWith('settings_set', {
          key: 'backup_keep',
          value: '42',
        })
      )

      // Out of range clamps to the bound, as the old focusout save did.
      await fireEvent.input(field, { target: { value: '999' } })
      await fireEvent.change(field)
      await waitFor(() =>
        expect(invokeMock).toHaveBeenCalledWith('settings_set', {
          key: 'backup_keep',
          value: '100',
        })
      )
      expect(field).toHaveValue(100)

      await fireEvent.input(field, { target: { value: '' } })
      await fireEvent.change(field)
      await waitFor(() =>
        expect(invokeMock).toHaveBeenCalledWith('settings_set', {
          key: 'backup_keep',
          value: '5',
        })
      )
    })
  })
})
