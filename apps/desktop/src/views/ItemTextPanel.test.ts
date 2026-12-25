import { cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/svelte'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import type { ComponentProps } from 'svelte'
import ItemTextPanel from './ItemTextPanel.svelte'
import { t, locale } from '$lib/i18n'
import { LOCAL_ML } from '$lib/capabilities'
import type { OcrMode, OcrStatus } from '$lib/ocr'
import { summarizeOcrAllPages } from '$lib/ocr-all-pages'

afterEach(cleanup)
beforeEach(() => {
  vi.clearAllMocks()
  locale.set('es')
})

type Props = ComponentProps<typeof ItemTextPanel>

function setup(
  edited = false,
  pendingEdit = false,
  overrides: Partial<Props> = {},
  /** What the backend answers from the moment the panel opens. */
  answer: () => void = () => vi.mocked(invoke).mockResolvedValue(edited)
) {
  answer()
  const onTranscribeAudio = vi.fn()
  const props: Props = {
    selectedAsset: {
      id: 'audio-1',
      type: 'audio',
      path: '/audio.wav',
      itemId: 'item-1',
      createdAt: 0,
      sortIndex: 0,
      size: null,
    },
    assetsCount: 1,
    allAssetsAreImages: false,
    selectedAssetIndex: 0,
    ocrState: null,
    ocrEditedText: '',
    transcriptionState: {
      status: 'done',
      progress: 100,
      text: 'original',
      editedByHand: pendingEdit,
    },
    transcriptionEditedText: 'original',
    llmState: { status: 'idle', activeJob: null, result: null, error: null },
    llmAvailable: false,
    ocrCorrectionEngine: null,
    isOcrCorrected: false,
    ocrEditingDisabled: false,
    currentSummary: null,
    isSummarizing: false,
    translate: t,
    onExtractText: vi.fn(),
    onCorrectOcr: vi.fn(),
    onSummarize: vi.fn(),
    onTranscribeAudio,
    onOcrTextInput: vi.fn(),
    onTranscriptionTextInput: vi.fn(),
    onRestoreTranscriptVersion: vi.fn().mockResolvedValue(undefined),
    ...overrides,
  }
  render(ItemTextPanel, props)
  return onTranscribeAudio
}

const imageAsset: Props['selectedAsset'] = {
  id: 'image-1',
  type: 'image',
  path: '/page.png',
  itemId: 'item-1',
  createdAt: 0,
  sortIndex: 0,
  size: null,
}

function ocrState(status: 'running' | 'done' | 'error', progress = 100): Props['ocrState'] {
  return { status, progress, method: 'tesseract', ...(status === 'error' ? { error: 'boom' } : {}) }
}

it('asks before replacing edited text and cancel does not transcribe', async () => {
  const transcribe = setup(true)
  await fireEvent.click(screen.getByRole('button', { name: 'STT' }))
  expect(await screen.findByRole('dialog')).toHaveTextContent(
    'La transcripción tiene correcciones hechas a mano. Si la volvés a transcribir, se reemplaza; la versión corregida queda en «Versiones anteriores». ¿Continuar?'
  )
  expect(transcribe).not.toHaveBeenCalled()
  await fireEvent.click(screen.getByRole('button', { name: 'Cancelar' }))
  expect(screen.queryByRole('dialog')).not.toBeInTheDocument()
  expect(transcribe).not.toHaveBeenCalled()
})

it('transcribes the edited asset only after confirmation', async () => {
  const transcribe = setup(true)
  await fireEvent.click(screen.getByRole('button', { name: 'STT' }))
  await fireEvent.click(await screen.findByRole('button', { name: 'Transcribir de nuevo' }))
  expect(transcribe).toHaveBeenCalledTimes(1)
  expect(transcribe).toHaveBeenCalledWith(expect.objectContaining({ id: 'audio-1' }))
})

it('asks for pending debounced edits even before history records them', async () => {
  const transcribe = setup(false, true)
  await fireEvent.click(screen.getByRole('button', { name: 'STT' }))
  expect(await screen.findByRole('dialog')).toBeInTheDocument()
  expect(transcribe).not.toHaveBeenCalled()
})

it('transcribes at once when the audio has no transcript yet', async () => {
  const transcribe = setup(false, false, {
    transcriptionState: { status: 'idle', progress: 0 },
    transcriptionEditedText: '',
  })
  await fireEvent.click(screen.getByRole('button', { name: 'STT' }))
  await waitFor(() => expect(transcribe).toHaveBeenCalledTimes(1))
  expect(screen.queryByRole('dialog')).not.toBeInTheDocument()
})

it('asks before replacing an existing transcript, even without hand edits', async () => {
  // A transcript with roles from AssemblyAI was replaced without a word (finding 14).
  const transcribe = setup(false)
  await fireEvent.click(screen.getByRole('button', { name: 'STT' }))
  expect(await screen.findByRole('dialog')).toHaveTextContent(
    'Este audio ya tiene una transcripción. Si lo volvés a transcribir, se reemplaza; la actual, con sus nombres de hablante, queda en «Versiones anteriores» y la podés restaurar. ¿Continuar?'
  )
  expect(transcribe).not.toHaveBeenCalled()
  await fireEvent.click(screen.getByRole('button', { name: 'Transcribir de nuevo' }))
  expect(transcribe).toHaveBeenCalledTimes(1)
})

it('shows a running OCR as moving work with its stage and elapsed time, not a percentage', async () => {
  vi.useFakeTimers()
  try {
    vi.setSystemTime(100_000)
    setup(false, false, {
      selectedAsset: imageAsset,
      ocrState: {
        status: 'running',
        progress: 55,
        stage: 'paddlevl_detection',
        startedAt: 100_000 - 72_000,
      },
    })
    const bar = screen.getByRole('progressbar', { name: 'Extracción de texto' })
    expect(bar).not.toHaveAttribute('aria-valuenow')
    expect(bar).toHaveClass('progress-bar--indeterminate')
    const status = screen.getByTestId('ocr-running-status')
    expect(status).toHaveTextContent('Analizando layout del documento')
    expect(status).toHaveTextContent('1:12')
    expect(status).not.toHaveTextContent('%')

    await vi.advanceTimersByTimeAsync(1_000)
    expect(status).toHaveTextContent('1:13')
  } finally {
    vi.useRealTimers()
  }
})

it('says plainly when a finished OCR found no text instead of leaving an empty field', () => {
  setup(false, false, {
    selectedAsset: imageAsset,
    ocrState: ocrState('done'),
    ocrEditedText: '   ',
  })
  expect(screen.getByTestId('ocr-empty-notice')).toHaveTextContent(
    'No se detectó texto en esta página'
  )
})

it('names a running OCR without a known stage plainly', () => {
  setup(false, false, { selectedAsset: imageAsset, ocrState: ocrState('running', 40) })
  expect(screen.getByTestId('ocr-running-status')).toHaveTextContent('Ejecutando…')
  expect(screen.getByTestId('ocr-running-status')).not.toHaveTextContent('%')
})

it('shows transcription progress as a progressbar carrying its value', () => {
  setup(false, false, {
    transcriptionState: { status: 'running', progress: 25, text: '', editedByHand: false },
  })
  const bar = screen.getByRole('progressbar', { name: 'Transcripción de audio' })
  expect(bar).toHaveAttribute('aria-valuenow', '25')
})

it('keeps the extracted text collapsed behind a disclosure and reports edits', async () => {
  const onOcrTextInput = vi.fn()
  setup(false, false, {
    selectedAsset: imageAsset,
    ocrState: ocrState('done'),
    ocrEditedText: 'texto',
    onOcrTextInput,
  })
  const header = screen.getByRole('button', { name: /Texto extraído/ })
  expect(header).toHaveAttribute('aria-expanded', 'false')
  expect(screen.queryByRole('textbox')).toBeNull()
  await fireEvent.click(header)
  expect(header).toHaveAttribute('aria-expanded', 'true')
  const field = screen.getByRole('textbox')
  expect(field).toHaveValue('texto')
  await fireEvent.input(field, { target: { value: 'texto corregido' } })
  expect(onOcrTextInput).toHaveBeenCalledWith('image-1', 'texto corregido')
})

it('opens the recovered text of a failed OCR run and honours the editing lock', () => {
  setup(false, false, {
    selectedAsset: imageAsset,
    ocrState: ocrState('error'),
    ocrEditedText: 'parcial',
    ocrEditingDisabled: true,
  })
  expect(screen.getByRole('button', { name: /Texto extraído/ })).toHaveAttribute(
    'aria-expanded',
    'true'
  )
  expect(screen.getByRole('textbox')).toBeDisabled()
})

// R21: the OCRC button says where the text goes before it is sent.
it.each([
  [
    { available: true, local: true, tool: 'Qwen3-VL local (llama-server)', model: 'qwen.gguf' },
    'Corrección OCR · corre en este equipo con qwen.gguf',
  ],
  [
    { available: true, local: false, tool: 'OpenRouter API', model: 'google/gemini' },
    'Corrección OCR · envía el texto a OpenRouter API (google/gemini)',
  ],
])('names the OCRC engine in the button tooltip', (engine, title) => {
  setup(false, false, {
    selectedAsset: imageAsset,
    ocrState: ocrState('done'),
    ocrCorrectionEngine: engine,
  })
  expect(screen.getByRole('button', { name: 'OCRC' })).toHaveAttribute('data-tooltip', title)
})

it('reports transcription edits from the disclosed field', async () => {
  const onTranscriptionTextInput = vi.fn()
  setup(false, false, { onTranscriptionTextInput })
  await fireEvent.click(screen.getByRole('button', { name: /Transcripción/ }))
  const field = screen.getByRole('textbox')
  expect(field).toHaveValue('original')
  await fireEvent.input(field, { target: { value: 'corregido' } })
  expect(onTranscriptionTextInput).toHaveBeenCalledWith('audio-1', 'corregido')
})

it('offers the previous versions of a done transcript', async () => {
  // Finding 14: a replaced transcript stays recoverable from the panel.
  setup(false)
  vi.mocked(invoke).mockResolvedValue([])
  await fireEvent.click(screen.getByRole('button', { name: 'Versiones anteriores' }))
  expect(invoke).toHaveBeenCalledWith('list_transcription_versions', { assetId: 'audio-1' })
})

it('puts the versions and speaker-rename toggles on one row, each opening its own content', async () => {
  setup(false, false, { transcriptionEditedText: 'Ana: hola\nBeto: chau' })
  vi.mocked(invoke).mockResolvedValue([])
  const row = screen.getByTestId('transcript-actions')
  const versions = within(row).getByRole('button', { name: 'Versiones anteriores' })
  const rename = within(row).getByRole('button', { name: 'Renombrar hablantes' })
  expect(versions).toBeInTheDocument()
  expect(rename).toBeInTheDocument()
  expect(versions.className).toBe(rename.className)

  await fireEvent.click(versions)
  expect(
    await within(row).findByText('Este audio no tiene versiones anteriores.')
  ).toBeInTheDocument()

  await fireEvent.click(rename)
  expect(within(row).getByText('Ana')).toBeInTheDocument()
  expect(within(row).getByText('Beto')).toBeInTheDocument()
  expect(within(row).getByRole('button', { name: 'Aplicar nombres' })).toBeInTheDocument()
  expect(
    within(row).getByRole('button', { name: 'Ocultar versiones anteriores' })
  ).toBeInTheDocument()
})

it('offers no speaker-rename toggle when the transcript has no speaker labels', () => {
  setup(false, false, { transcriptionEditedText: 'sin hablantes' })
  const row = screen.getByTestId('transcript-actions')
  expect(within(row).getByRole('button', { name: 'Versiones anteriores' })).toBeInTheDocument()
  expect(screen.queryByRole('button', { name: 'Renombrar hablantes' })).not.toBeInTheDocument()
})

it('offers OCR of every page of a multi-page document, with the chosen engine', async () => {
  const onExtractAllPages = vi.fn()
  setup(false, false, {
    selectedAsset: imageAsset,
    assetsCount: 3,
    ocrState: ocrState('done'),
    onExtractAllPages,
  })

  answerOcrl({ installed: true })
  const all = screen.getByRole('group', { name: 'Todas las páginas' })
  await fireEvent.click(within(all).getByRole('button', { name: 'OCRH' }))
  expect(onExtractAllPages).toHaveBeenCalledWith('high', false)
  await fireEvent.click(within(all).getByRole('button', { name: 'OCRL' }))
  await waitFor(() => expect(onExtractAllPages).toHaveBeenLastCalledWith('v6_tiny', false))
})

const tinyLabel = 'OCRL'
const tinyModel = 'PP-OCRv6 Tiny · Local'

/** What the backend answers about OCRL. Tests change it as they go. */
interface OcrlBackend {
  installed: boolean
  /** The stored `ocrl_engine`; Lite never reads it. */
  engine: string | null
  info: () => Promise<unknown>
  download: () => Promise<string>
}

function answerOcrl(answers: Partial<OcrlBackend> = {}): OcrlBackend {
  const backend: OcrlBackend = {
    installed: false,
    engine: 'tiny',
    info: async () => ({
      installed: backend.installed,
      download_bytes: 70_242_664,
      models_dir: '',
      repo_url: '',
    }),
    download: async () => 'complete',
    ...answers,
  }
  vi.mocked(invoke).mockImplementation(async (command: string) => {
    if (command === 'settings_get') return backend.engine
    if (command === 'ppocr_v6_local_info') return backend.info()
    if (command === 'ppocr_v6_download_models') return backend.download()
    return undefined
  })
  return backend
}

/** The package commands sent so far, in order. */
const packageCalls = () =>
  vi
    .mocked(invoke)
    .mock.calls.map(([command]) => command)
    .filter((command) => command.startsWith('ppocr_v6'))

function openTinyPanel(answers: Partial<OcrlBackend> = {}) {
  const onExtractText = vi.fn()
  const onExtractAllPages = vi.fn()
  let backend!: OcrlBackend
  setup(
    false,
    false,
    {
      selectedAsset: imageAsset,
      assetsCount: 3,
      ocrState: ocrState('done'),
      onExtractText,
      onExtractAllPages,
    },
    () => {
      backend = answerOcrl(answers)
    }
  )
  const group = screen.getByRole('group', { name: 'Todas las páginas' })
  const all = within(group)
  const page = screen
    .getAllByRole('button', { name: tinyLabel })
    .find((button) => !group.contains(button))!
  return { onExtractText, onExtractAllPages, page, all, backend }
}

it.each(['page', 'all'] as const)(
  'requires consent and a fresh Tiny click for %s',
  async (scope) => {
    const { onExtractText, onExtractAllPages, page, all, backend } = openTinyPanel()
    const button = scope === 'page' ? page : all.getByRole('button', { name: tinyLabel })
    await waitFor(() => expect(button).toHaveAttribute('data-tooltip', 'PP-OCRv6 Tiny en Local'))
    if (scope === 'all') {
      await fireEvent.click(
        all.getByRole('checkbox', { name: 'Forzar OCR en páginas con texto nativo' })
      )
    }

    await fireEvent.click(button)
    let dialog = await screen.findByRole('dialog', { name: tinyModel })
    expect(dialog).toHaveTextContent('PP-OCRv6 Tiny + PP-DocLayoutV4 (67 MiB)')
    expect(within(dialog).getByRole('button', { name: 'Descargar (67 MiB)' })).toBeEnabled()
    expect(packageCalls()).toEqual(['ppocr_v6_local_info'])
    expect(onExtractText).not.toHaveBeenCalled()
    expect(onExtractAllPages).not.toHaveBeenCalled()
    // Declining runs nothing: no download and no other engine.
    await fireEvent.click(within(dialog).getByRole('button', { name: 'Cancelar' }))
    expect(screen.queryByRole('dialog')).not.toBeInTheDocument()
    expect(packageCalls()).toEqual(['ppocr_v6_local_info'])
    expect(onExtractText).not.toHaveBeenCalled()
    expect(onExtractAllPages).not.toHaveBeenCalled()

    let finish!: (result: string) => void
    backend.download = () =>
      new Promise<string>((resolve) => {
        finish = resolve
      })
    await fireEvent.click(button)
    dialog = await screen.findByRole('dialog', { name: tinyModel })
    await fireEvent.click(within(dialog).getByRole('button', { name: 'Descargar (67 MiB)' }))
    await waitFor(() =>
      expect(packageCalls()).toEqual([
        'ppocr_v6_local_info',
        'ppocr_v6_local_info',
        'ppocr_v6_download_models',
      ])
    )
    expect(screen.getByRole('progressbar', { name: 'Descargando modelos…' })).toBeInTheDocument()
    expect(button).toBeDisabled()
    expect(all.getByRole('button', { name: 'OCRH' })).toBeEnabled()
    finish('complete')
    await screen.findByText('Paquete de OCRL instalado.')
    expect(onExtractText).not.toHaveBeenCalled()
    expect(onExtractAllPages).not.toHaveBeenCalled()

    backend.installed = true
    await fireEvent.click(button)
    if (scope === 'page') {
      await waitFor(() => expect(onExtractText.mock.calls).toEqual([[imageAsset, 'v6_tiny']]))
      expect(onExtractAllPages).not.toHaveBeenCalled()
    } else {
      await waitFor(() => expect(onExtractAllPages.mock.calls).toEqual([['v6_tiny', true]]))
      expect(onExtractText).not.toHaveBeenCalled()
    }
    expect(screen.queryByRole('dialog')).not.toBeInTheDocument()
  }
)

it('keeps Tiny local-only when inventory or the verified download fails', async () => {
  const { onExtractText, onExtractAllPages, page, backend } = openTinyPanel({
    info: () => Promise.reject('Inventario no disponible'),
    download: () => Promise.reject('Verificación fallida'),
  })
  await fireEvent.click(page)
  expect(await screen.findByRole('alert')).toHaveTextContent(
    'Falló la extracción: Inventario no disponible'
  )
  expect(screen.queryByRole('dialog')).not.toBeInTheDocument()
  expect(packageCalls()).toEqual(['ppocr_v6_local_info'])

  backend.info = async () => ({ installed: false, download_bytes: 70_242_664 })
  await fireEvent.click(page)
  const dialog = await screen.findByRole('dialog', { name: tinyModel })
  await fireEvent.click(within(dialog).getByRole('button', { name: 'Descargar (67 MiB)' }))
  expect(await screen.findByRole('alert')).toHaveTextContent(
    'Falló la extracción: Verificación fallida'
  )
  expect(page).toBeEnabled()
  expect(onExtractText).not.toHaveBeenCalled()
  expect(onExtractAllPages).not.toHaveBeenCalled()
})

it.runIf(LOCAL_ML)('follows the background download of Pro to its end', async () => {
  const handlers = new Map<string, (event: { payload: unknown }) => void>()
  vi.mocked(listen).mockImplementation((async (
    name: string,
    handler: (event: { payload: unknown }) => void
  ) => {
    handlers.set(name, handler)
    return vi.fn()
  }) as unknown as typeof listen)
  try {
    const { page, onExtractText, backend } = openTinyPanel({ download: async () => 'started' })
    const download = async () => {
      await fireEvent.click(page)
      const dialog = await screen.findByRole('dialog', { name: tinyModel })
      const downloads = packageCalls().length
      await fireEvent.click(within(dialog).getByRole('button', { name: 'Descargar (67 MiB)' }))
      await waitFor(() => expect(packageCalls().length).toBeGreaterThan(downloads))
    }

    await download()
    handlers.get('ppocr-v6:download_error')!({ payload: { error: 'Sin red' } })
    expect(await screen.findByRole('alert')).toHaveTextContent('Falló la extracción: Sin red')

    await download()
    expect(page).toBeDisabled()
    expect(screen.queryByText('Paquete de OCRL instalado.')).not.toBeInTheDocument()
    backend.installed = true
    handlers.get('ppocr-v6:download_complete')!({ payload: {} })
    await screen.findByText('Paquete de OCRL instalado.')
    expect(page).toBeEnabled()
    expect(onExtractText).not.toHaveBeenCalled()
  } finally {
    vi.mocked(listen).mockImplementation(() => Promise.resolve(vi.fn()))
  }
})

it.runIf(LOCAL_ML).each([null, '', 'something else'])(
  'reads with PP-OCRv5 Latin in Pro while no engine is chosen (%j)',
  async (engine) => {
    const { page, all, onExtractText, onExtractAllPages } = openTinyPanel({ engine })
    const allButton = all.getByRole('button', { name: tinyLabel })
    const tooltips = () => [page, allButton].map((button) => button.getAttribute('data-tooltip'))
    // From the first paint, before the setting is read.
    const v5 = ['Extraer texto', 'Leer con OCRL cada página que todavía no tiene texto']
    expect(tooltips()).toEqual(v5)

    await fireEvent.click(page)
    await waitFor(() => expect(onExtractText.mock.calls).toEqual([[imageAsset, 'light']]))
    await fireEvent.click(allButton)
    await waitFor(() => expect(onExtractAllPages.mock.calls).toEqual([['light', false]]))
    expect(tooltips()).toEqual(v5)
    expect(screen.queryByRole('dialog')).not.toBeInTheDocument()
    expect(packageCalls()).toEqual([])
  }
)

it.runIf(LOCAL_ML)('runs the engine chosen in Settings, read again at each click', async () => {
  const { page, all, onExtractText, onExtractAllPages, backend } = openTinyPanel({
    engine: 'v5_latin',
  })
  await fireEvent.click(page)
  await waitFor(() => expect(onExtractText.mock.calls).toEqual([[imageAsset, 'light']]))
  await waitFor(() => expect(page).toHaveAttribute('data-tooltip', 'Extraer texto'))
  await fireEvent.click(all.getByRole('button', { name: tinyLabel }))
  await waitFor(() => expect(onExtractAllPages.mock.calls).toEqual([['light', false]]))
  expect(screen.queryByRole('dialog')).not.toBeInTheDocument()
  expect(packageCalls()).toEqual([])

  // Changed in Settings with this panel still open.
  backend.engine = 'tiny'
  await fireEvent.click(page)
  await screen.findByRole('dialog', { name: tinyModel })
  expect(onExtractText).toHaveBeenCalledTimes(1)
  expect(page).toHaveAttribute('data-tooltip', 'PP-OCRv6 Tiny en Local')
})

it('offers forcing OCR over native text, off by default and captured at the start', async () => {
  const onExtractAllPages = vi.fn()
  setup(false, false, {
    selectedAsset: imageAsset,
    assetsCount: 3,
    ocrState: ocrState('done'),
    onExtractAllPages,
  })

  const all = screen.getByRole('group', { name: 'Todas las páginas' })
  const force = within(all).getByRole('checkbox', {
    name: 'Forzar OCR en páginas con texto nativo',
  })
  expect(force).not.toBeChecked()
  answerOcrl({ installed: true })
  await fireEvent.click(within(all).getByRole('button', { name: 'OCRL' }))
  await waitFor(() => expect(onExtractAllPages).toHaveBeenLastCalledWith('v6_tiny', false))

  await fireEvent.click(force)
  expect(force).toBeChecked()
  await fireEvent.click(within(all).getByRole('button', { name: 'OCRH' }))
  // The value travels with the click: toggling later cannot touch the run.
  expect(onExtractAllPages).toHaveBeenLastCalledWith('high', true)
})

it('disables the forced-OCR checkbox while a run is going', () => {
  setup(false, false, {
    selectedAsset: imageAsset,
    assetsCount: 3,
    ocrState: ocrState('done'),
    onExtractAllPages: vi.fn(),
    ocrAllPages: allPages({ a: 'done', b: 'running', c: 'pending' }),
  })

  const all = screen.getByRole('group', { name: 'Todas las páginas' })
  expect(
    within(all).getByRole('checkbox', { name: 'Forzar OCR en páginas con texto nativo' })
  ).toBeDisabled()
})

it('breaks the skipped pages down by reason', () => {
  setup(false, false, {
    selectedAsset: imageAsset,
    assetsCount: 3,
    ocrState: ocrState('done'),
    onExtractAllPages: vi.fn(),
    ocrAllPages: allPages(
      { a: 'done', b: 'running' },
      {
        skipped: 6,
        skippedByReason: {
          native: 2,
          previousOcr: 1,
          handEdited: 1,
          queued: 1,
          unreadable: 1,
        },
      }
    ),
  })

  expect(screen.getByTestId('ocr-all-pages-notice')).toHaveTextContent(
    'Salteadas: 6 (nativas: 2, OCR previo: 1, corregidas a mano: 1, en cola: 1, ilegibles: 1).'
  )
})

it('offers restoring the native text only when the page can go back to it', async () => {
  const onRestoreNativeText = vi.fn()
  setup(false, false, {
    selectedAsset: { ...imageAsset, type: 'pdf' },
    ocrState: ocrState('done'),
    canRestoreNativeText: true,
    onRestoreNativeText,
  })

  const restore = screen.getByRole('button', { name: 'Restaurar texto nativo' })
  expect(restore).toBeEnabled()
  await fireEvent.click(restore)
  expect(onRestoreNativeText).toHaveBeenCalledTimes(1)
})

it('hides the native-text restore when there is nothing to restore, and locks it while it runs', () => {
  setup(false, false, {
    selectedAsset: { ...imageAsset, type: 'pdf' },
    ocrState: ocrState('done'),
  })
  expect(screen.queryByRole('button', { name: 'Restaurar texto nativo' })).not.toBeInTheDocument()

  cleanup()
  setup(false, false, {
    selectedAsset: { ...imageAsset, type: 'pdf' },
    ocrState: ocrState('done'),
    canRestoreNativeText: true,
    restoringNativeText: true,
    onRestoreNativeText: vi.fn(),
  })
  expect(screen.getByRole('button', { name: 'Restaurar texto nativo' })).toBeDisabled()
})

const allPages = (
  statuses: Record<string, OcrStatus>,
  {
    mode = 'light',
    skipped = 1,
    skippedByReason = { native: 0, previousOcr: 0, handEdited: 0, queued: 0, unreadable: 0 },
  }: {
    mode?: OcrMode | 'unknown'
    skipped?: number
    skippedByReason?: {
      native: number
      previousOcr: number
      handEdited: number
      queued: number
      unreadable: number
    }
  } = {}
) => ({
  mode,
  skipped,
  skippedByReason,
  progress: summarizeOcrAllPages(
    { mode, assetIds: Object.keys(statuses), skipped, skippedByReason },
    (id) => statuses[id]
  ),
})

it('follows an every-page run page by page, with the beam on the engine that runs', () => {
  setup(false, false, {
    selectedAsset: imageAsset,
    assetsCount: 4,
    ocrState: ocrState('done'),
    onExtractAllPages: vi.fn(),
    onDismissOcrAllPagesNotice: vi.fn(),
    ocrAllPages: allPages(
      { a: 'done', b: 'running', c: 'pending' },
      {
        skippedByReason: {
          native: 1,
          previousOcr: 0,
          handEdited: 0,
          queued: 0,
          unreadable: 0,
        },
      }
    ),
  })

  expect(screen.getByRole('status')).toHaveTextContent('Leyendo con OCRL · página 2 de 3')
  expect(screen.getByTestId('ocr-all-pages-notice')).toHaveTextContent(
    'Salteadas: 1 (nativas: 1, OCR previo: 0, corregidas a mano: 0, en cola: 0, ilegibles: 0).'
  )
  const all = screen.getByRole('group', { name: 'Todas las páginas' })
  const ocrl = within(all).getByRole('button', { name: 'OCRL' })
  const ocrh = within(all).getByRole('button', { name: 'OCRH' })
  expect(ocrl).toHaveClass('btn--processing')
  expect(ocrl).toBeDisabled()
  expect(ocrh).not.toHaveClass('btn--processing')
  expect(ocrh).toBeDisabled()
  // A running batch cannot be closed: it ends on its own.
  expect(screen.queryByRole('button', { name: 'Cerrar aviso' })).not.toBeInTheDocument()
})

it('says the run ended well, and lets it be closed', async () => {
  const onDismissOcrAllPagesNotice = vi.fn()
  setup(false, false, {
    selectedAsset: imageAsset,
    assetsCount: 3,
    ocrState: ocrState('done'),
    onExtractAllPages: vi.fn(),
    onDismissOcrAllPagesNotice,
    ocrAllPages: allPages({ a: 'done', b: 'done' }, { mode: 'high' }),
  })

  expect(screen.getByRole('status')).toHaveTextContent('Listo: 2 páginas leídas con OCRH')
  const all = screen.getByRole('group', { name: 'Todas las páginas' })
  expect(within(all).getByRole('button', { name: 'OCRH' })).not.toHaveClass('btn--processing')
  expect(within(all).getByRole('button', { name: 'OCRH' })).toBeEnabled()
  await fireEvent.click(screen.getByRole('button', { name: 'Cerrar aviso' }))
  expect(onDismissOcrAllPagesNotice).toHaveBeenCalledOnce()
})

it('keeps a failed run and opens the page that failed', async () => {
  const onShowOcrPage = vi.fn()
  setup(false, false, {
    selectedAsset: imageAsset,
    assetsCount: 3,
    ocrState: ocrState('done'),
    onExtractAllPages: vi.fn(),
    onDismissOcrAllPagesNotice: vi.fn(),
    onShowOcrPage,
    ocrAllPages: allPages({ a: 'done', b: 'error', c: 'done' }),
  })

  expect(screen.getByRole('status')).toHaveTextContent('2 de 3 leídas · 1 con error')
  await fireEvent.click(screen.getByRole('button', { name: 'Ver detalle' }))
  expect(onShowOcrPage).toHaveBeenCalledWith('b')
})

it('says when there was no page left to read', () => {
  setup(false, false, {
    selectedAsset: imageAsset,
    assetsCount: 3,
    ocrState: ocrState('done'),
    onExtractAllPages: vi.fn(),
    ocrAllPages: allPages({}, { skipped: 3 }),
  })

  expect(screen.getByRole('status')).toHaveTextContent(
    'Todas las páginas ya tienen texto o están en cola.'
  )
})

it('runs the beam only on the engine the page was sent with', () => {
  setup(false, false, {
    selectedAsset: imageAsset,
    assetsCount: 1,
    ocrState: ocrState('running'),
    ocrRequestedMode: 'high',
  })

  expect(screen.getByRole('button', { name: 'OCRH' })).toHaveClass('btn--processing')
  expect(screen.getByRole('button', { name: 'OCRL' })).not.toHaveClass('btn--processing')
})

it('keeps the page buttons and the running bar still while "all pages" reads this page', () => {
  setup(false, false, {
    selectedAsset: imageAsset,
    assetsCount: 3,
    ocrState: ocrState('running'),
    onExtractAllPages: vi.fn(),
    ocrRequestedMode: 'light',
    ocrFromAllPages: true,
    ocrAllPages: allPages({ a: 'running', b: 'pending', c: 'pending' }),
  })

  const all = screen.getByRole('group', { name: 'Todas las páginas' })
  const pageButtons = screen
    .getAllByRole('button', { name: 'OCRL' })
    .filter((button) => !all.contains(button))
  expect(pageButtons).toHaveLength(1)
  expect(pageButtons[0]).not.toHaveClass('btn--processing')
  expect(pageButtons[0]).toBeDisabled()
  expect(within(all).getByRole('button', { name: 'OCRL' })).toHaveClass('btn--processing')
  expect(screen.queryByRole('progressbar', { name: 'Extracción de texto' })).not.toBeInTheDocument()
  // The page's own state chip still follows the work.
  expect(screen.getByText('en curso')).toBeInTheDocument()
})

it.each(['light', 'v6_tiny'] as const)('runs the beam on OCRL for a %s read', (mode) => {
  setup(false, false, {
    selectedAsset: imageAsset,
    assetsCount: 1,
    ocrState: ocrState('running'),
    ocrRequestedMode: mode,
  })

  expect(screen.getByRole('button', { name: 'OCRL' })).toHaveClass('btn--processing')
  expect(screen.getByRole('button', { name: 'OCRH' })).not.toHaveClass('btn--processing')
})

it('shows the running bar for a page read on its own', () => {
  setup(false, false, {
    selectedAsset: imageAsset,
    assetsCount: 3,
    ocrState: ocrState('running'),
    ocrRequestedMode: 'light',
  })

  expect(screen.getByRole('progressbar', { name: 'Extracción de texto' })).toBeInTheDocument()
})

it('runs the beam on OCRC while the correction runs', () => {
  setup(false, false, {
    selectedAsset: imageAsset,
    assetsCount: 1,
    ocrState: ocrState('done'),
    ocrCorrectionEngine: { available: true, local: false, tool: 'openai', model: 'm' },
    llmState: { status: 'running', activeJob: 'correct_ocr', result: null, error: null },
  })

  expect(screen.getByRole('button', { name: 'OCRC' })).toHaveClass('btn--processing')
})

it('does not offer every page for a single-page document', () => {
  setup(false, false, {
    selectedAsset: imageAsset,
    assetsCount: 1,
    ocrState: ocrState('done'),
    onExtractAllPages: vi.fn(),
  })

  expect(screen.queryByRole('group', { name: 'Todas las páginas' })).not.toBeInTheDocument()
})

it('shows the notice and locks the buttons while the pages are still being sent', () => {
  // The run starts at the click, not after every page is admitted: while the
  // queue fills, the notice is already there and a second click cannot start
  // another run.
  setup(false, false, {
    selectedAsset: imageAsset,
    assetsCount: 3,
    ocrState: ocrState('done'),
    onExtractAllPages: vi.fn(),
    ocrAllPagesStarting: 'high',
  })

  expect(screen.getByTestId('ocr-all-pages-notice')).toHaveTextContent(
    'Empezando a leer todas las páginas con OCRH…'
  )
  const all = screen.getByRole('group', { name: 'Todas las páginas' })
  expect(within(all).getByRole('button', { name: 'OCRL' })).toBeDisabled()
  expect(within(all).getByRole('button', { name: 'OCRH' })).toBeDisabled()
  expect(
    within(all).getByRole('checkbox', { name: 'Forzar OCR en páginas con texto nativo' })
  ).toBeDisabled()
})

it('names a rebuilt run by a neutral engine when the queue cannot say which one reads', () => {
  // After leaving and reopening the document the queue holds the work but
  // not the engine it was sent with: the notice still follows the pages.
  setup(false, false, {
    selectedAsset: imageAsset,
    assetsCount: 3,
    ocrState: ocrState('done'),
    onExtractAllPages: vi.fn(),
    onDismissOcrAllPagesNotice: vi.fn(),
    ocrAllPages: allPages({ a: 'running', b: 'pending' }, { mode: 'unknown' }),
  })

  expect(screen.getByRole('status')).toHaveTextContent('Leyendo con OCR · página 1 de 2')
  const all = screen.getByRole('group', { name: 'Todas las páginas' })
  expect(within(all).getByRole('button', { name: 'OCRL' })).toBeDisabled()
  expect(within(all).getByRole('button', { name: 'OCRH' })).toBeDisabled()
  expect(within(all).getByRole('button', { name: 'OCRL' })).not.toHaveClass('btn--processing')
  expect(within(all).getByRole('button', { name: 'OCRH' })).not.toHaveClass('btn--processing')
})

it('keeps the remembered total, engine and beam when reopening a high run', () => {
  // A run remembered when it started is restored with its full total and
  // its engine: pages read while the view was closed count as read, the
  // notice names the original total, and OCRH keeps its processing beam.
  setup(false, false, {
    selectedAsset: imageAsset,
    assetsCount: 6,
    ocrState: ocrState('done'),
    onExtractAllPages: vi.fn(),
    onDismissOcrAllPagesNotice: vi.fn(),
    ocrAllPages: allPages(
      { a: 'done', b: 'done', c: 'error', d: 'running', e: 'pending' },
      { mode: 'high', skipped: 0 }
    ),
  })

  expect(screen.getByRole('status')).toHaveTextContent('Leyendo con OCRH · página 4 de 5')
  const all = screen.getByRole('group', { name: 'Todas las páginas' })
  expect(within(all).getByRole('button', { name: 'OCRH' })).toHaveClass('btn--processing')
  expect(within(all).getByRole('button', { name: 'OCRH' })).toBeDisabled()
  expect(within(all).getByRole('button', { name: 'OCRL' })).not.toHaveClass('btn--processing')
  expect(within(all).getByRole('button', { name: 'OCRL' })).toBeDisabled()
})
