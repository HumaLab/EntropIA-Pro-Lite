/** @vitest-environment jsdom */

import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/svelte'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { locale } from '$lib/i18n'
import type { ModelInfo } from '$lib/settings'

const { invokeMock } = vi.hoisted(() => ({ invokeMock: vi.fn() }))

vi.mock('@tauri-apps/api/core', () => ({
  invoke: invokeMock,
}))

import OpenrouterModelList from './OpenrouterModelList.svelte'

function catalog(): ModelInfo[] {
  return [
    { id: 'openai/gpt-5.6-luna-pro', name: 'GPT Luna Pro', context_length: 1048576 },
    { id: 'qwen/qwen-2.5-7b', name: 'Qwen 2.5 7B', context_length: 32768 },
  ]
}

beforeEach(() => {
  locale.set('es')
  invokeMock.mockReset()
  invokeMock.mockImplementation(async (command: string) => {
    if (command === 'llm_model_catalog') return catalog()
    throw new Error(`unexpected invoke ${command}`)
  })
})

afterEach(() => {
  cleanup()
})

describe('OpenrouterModelList (ModelPicker wrapper)', () => {
  it('muestra el modelo elegido en un campo de texto y la etiqueta del campo', async () => {
    render(OpenrouterModelList, {
      props: {
        selected: 'qwen/qwen-2.5-7b',
        onchoose: vi.fn(),
        label: 'Modelo',
        emptyLabel: 'google/gemma-4-26b-a4b-it',
      },
    })
    await waitFor(() => expect(invokeMock).toHaveBeenCalled())

    expect(screen.getByText('Modelo')).toBeInTheDocument()
    expect(screen.getByRole('combobox', { name: 'Modelo' })).toHaveValue('qwen/qwen-2.5-7b')
  })

  it('elige una entrada del catálogo y ofrece la opción vacía', async () => {
    const onchoose = vi.fn()
    render(OpenrouterModelList, {
      props: { selected: '', onchoose, label: 'Modelo', emptyLabel: 'Heredar general' },
    })
    await waitFor(() => expect(invokeMock).toHaveBeenCalled())

    const box = screen.getByRole('combobox', { name: 'Modelo' }) as HTMLInputElement
    await fireEvent.focus(box)
    await waitFor(() => expect(screen.getByRole('listbox')).toBeInTheDocument())
    expect(screen.getAllByRole('option')[0]).toHaveTextContent('Heredar general')

    await fireEvent.input(box, { target: { value: 'luna' } })
    await waitFor(() => expect(screen.getAllByRole('option')).toHaveLength(1))
    await fireEvent.keyDown(box, { key: 'Enter' })

    expect(onchoose).toHaveBeenCalledTimes(1)
    expect(onchoose).toHaveBeenCalledWith('openai/gpt-5.6-luna-pro')
  })
})
