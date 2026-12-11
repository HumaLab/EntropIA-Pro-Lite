import { fireEvent, render, screen } from '@testing-library/svelte'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import ModelParamsCard from './ModelParamsCard.svelte'
import { DEFAULT_MODEL_PARAMS_BY_FLOW } from '$lib/settings'

const { llmModelCatalogMock, llmModelReasoningSupportMock } = vi.hoisted(() => ({
  llmModelCatalogMock: vi.fn(),
  llmModelReasoningSupportMock: vi.fn(),
}))

vi.mock('$lib/settings', async () => {
  const actual = await vi.importActual<typeof import('$lib/settings')>('$lib/settings')
  return {
    ...actual,
    llmModelCatalog: llmModelCatalogMock,
    llmModelReasoningSupport: llmModelReasoningSupportMock,
  }
})

beforeEach(() => {
  llmModelCatalogMock.mockReset().mockResolvedValue([{ id: 'anthropic/claude-sonnet-5.5' }])
  llmModelReasoningSupportMock.mockReset().mockResolvedValue('levels')
})

function renderWritingAgent(overrides: Record<string, unknown> = {}) {
  return render(ModelParamsCard, {
    props: {
      flow: 'writingAgent',
      params: { ...DEFAULT_MODEL_PARAMS_BY_FLOW.writingAgent },
      custom: '',
      provider: 'openrouter',
      enabledProviders: ['openrouter', 'custom'],
      localOffered: false,
      customUrl: '',
      showAutoNote: false,
      reasoningSupport: 'levels',
      idSuffix: 'test',
      onModelPick: vi.fn(),
      onReset: vi.fn(),
      ...overrides,
    },
  })
}

describe('ModelParamsCard (writing agent)', () => {
  it('renders the writing-agent card with its model, numeric and reasoning controls', async () => {
    const { unmount } = renderWritingAgent()
    try {
      expect(await screen.findByText('Agente de escritura')).toBeInTheDocument()
      expect(screen.getByText('temperature (0-2)')).toBeInTheDocument()
      expect(screen.getByText(/maxTokens \(1024-131072\)/)).toBeInTheDocument()
      expect(screen.getByText('Razonamiento')).toBeInTheDocument()
      // The agent card never shows sampling controls.
      expect(screen.queryByText(/topP/)).toBeNull()
      expect(screen.queryByText(/stopSequences/)).toBeNull()
    } finally {
      unmount()
    }
  })

  it('calls onReset for this flow only', async () => {
    const onReset = vi.fn()
    const { unmount } = renderWritingAgent({ onReset })
    try {
      await fireEvent.click(await screen.findByRole('button', { name: /Restaurar/ }))
      expect(onReset).toHaveBeenCalledTimes(1)
    } finally {
      unmount()
    }
  })
})
