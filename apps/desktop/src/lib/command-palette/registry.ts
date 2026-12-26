import type { NavigationStore, View } from '../navigation'
import type { I18nKey } from '../i18n'
import { t } from '../i18n'
import { workspace } from '../workspace'
import { LOCAL_ML } from '../capabilities'
import { requestSettingsTab, type RequestableSettingsTab } from '../settings-tab-request'
import { writing, isReusableBlankDocument } from '../writing'
import { applyTheme, nextTheme, readPersistedTheme } from '../theme'

/**
 * The command palette's action catalogue (F03): every entry maps to a
 * navigation or UI operation that already exists in the frontend — no
 * spending, no deletes, no OCR/LLM runs.
 *
 * The context is captured once, when the palette opens, and frozen for the
 * whole session: nothing here re-reads "current" state at run time, so an
 * action can never land on a pane that became active after the palette
 * opened. The two exceptions are Writing and the Navegador, which the
 * workspace owns in a single tab each: like their TopBar buttons, those run
 * through `workspace.navigateActive`, which redirects to the owning tab
 * instead of opening a forbidden second copy.
 */

export type PaletteVariant = 'lite' | 'pro'

export type PaletteCategory = 'action' | 'navigation' | 'settings'

/**
 * The window event both open paths dispatch — the Ctrl/Cmd+K shortcut in
 * `$lib/keyboard` and the TopBar button — with the captured context in
 * `detail`. The button dispatches the literal name rather than importing
 * it: `$lib/keyboard` is mocked without the palette exports in App.test.ts,
 * so importing that module from TopBar would break the shell suite.
 */
export const OPEN_PALETTE_EVENT = 'entropia:open-palette'

export interface PaletteContext {
  /** The tab the palette was opened from — actions run here. */
  paneId: string
  /** That tab's navigation, captured at open. */
  navigation: NavigationStore
  /** The build variant, from the `$lib/capabilities` flag at open. */
  variant: PaletteVariant
}

/**
 * Freeze the palette's context at open: the tab in front then, that tab's
 * navigation, and the build variant. Chrome-safe — it reads the
 * workspace's active tab directly instead of the init-only pane-context
 * getters, which cannot run inside an event handler. Both open paths (the
 * Ctrl/Cmd+K shortcut in `$lib/keyboard` and the TopBar button) capture
 * through here, so the frozen moment is always the open itself.
 */
export function capturePaletteContext(): PaletteContext {
  return {
    paneId: workspace.activeTabId,
    navigation: workspace.activeNavigation,
    variant: LOCAL_ML ? 'pro' : 'lite',
  }
}

export interface PaletteAvailability {
  allowed: boolean
  /** Localized explanation, shown when the action is visible but denied. */
  reasonKey?: I18nKey
  /**
   * False hides the action outright (variant gating: Lite must not even
   * list Pro-only actions). True keeps it visible with its reason.
   */
  visibleWhenDenied?: boolean
}

export interface PaletteAction {
  id: string
  titleKey: I18nKey
  /** Language-agnostic search terms on top of the localized title. */
  aliases: string[]
  category: PaletteCategory
  availability: (ctx: PaletteContext) => PaletteAvailability
  run: (ctx: PaletteContext) => Promise<void> | void
}

const ALLOWED: PaletteAvailability = { allowed: true }

const PRO_ONLY: PaletteAvailability = {
  allowed: false,
  reasonKey: 'palette.unavailable.proOnly',
  visibleWhenDenied: false,
}

function proGated(availability: (ctx: PaletteContext) => PaletteAvailability) {
  return (ctx: PaletteContext): PaletteAvailability =>
    ctx.variant === 'pro' ? availability(ctx) : PRO_ONLY
}

function go(view: View): PaletteAction['run'] {
  return (ctx) => {
    ctx.navigation.navigate(view)
  }
}

function goSettingsTab(tab: RequestableSettingsTab): PaletteAction['run'] {
  // The same request the statusbar's shortcut uses: the first Settings view
  // that mounts consumes it and lands on the tab.
  return (ctx) => {
    requestSettingsTab(tab)
    ctx.navigation.navigate({ name: 'settings' })
  }
}

/**
 * Home's own "Escribir" flow (HomeView.createNewDocument): a blank document
 * nobody touched is reused instead of piling up empties; otherwise a fresh
 * document is created through the writing store and opened on the owning tab.
 */
async function runNewWritingDocument(): Promise<void> {
  const current = writing.snapshot
  if (isReusableBlankDocument(current)) {
    workspace.navigateActive({
      name: 'writing',
      documentId: current.open!.id,
      documentTitle: current.open!.title,
    })
    return
  }
  const title = t('writing.newDocumentTitle')
  const id = await writing.createDocument(title)
  if (id) {
    workspace.navigateActive({ name: 'writing', documentId: id, documentTitle: title })
  }
}

export function buildPaletteActions(): PaletteAction[] {
  return [
    {
      id: 'nav-home',
      titleKey: 'topbar.homeTitle',
      aliases: ['inicio', 'home', 'start'],
      category: 'navigation',
      availability: () => ALLOWED,
      run: go({ name: 'home' }),
    },
    {
      id: 'nav-collections',
      titleKey: 'topbar.collectionsTitle',
      aliases: ['colecciones', 'collections', 'corpus'],
      category: 'navigation',
      availability: () => ALLOWED,
      run: go({ name: 'collections' }),
    },
    {
      id: 'nav-biblioteca',
      titleKey: 'topbar.bibliotecaTitle',
      aliases: ['biblioteca', 'library', 'zotero'],
      category: 'navigation',
      availability: () => ALLOWED,
      run: go({ name: 'biblioteca' }),
    },
    {
      id: 'nav-chat',
      titleKey: 'topbar.ragChatTitle',
      aliases: ['chat', 'rag', 'recuperar', 'preguntar'],
      category: 'navigation',
      availability: () => ALLOWED,
      run: go({ name: 'rag-chat' }),
    },
    {
      id: 'nav-research',
      titleKey: 'topbar.researchTitle',
      aliases: ['investigacion', 'research', 'agente'],
      category: 'navigation',
      availability: () => ALLOWED,
      run: go({ name: 'research' }),
    },
    {
      id: 'laboratory-aliases',
      titleKey: 'settings.aliasesTab',
      aliases: ['alias', 'aliases', 'laboratorio', 'laboratory'],
      category: 'navigation',
      availability: () => ALLOWED,
      run: go({ name: 'laboratory', tab: 'aliases' }),
    },
    {
      // Preserve the ID already stored in palette recents.
      id: 'settings-batch',
      titleKey: 'settings.batchTab',
      aliases: ['lotes', 'batch', 'procesamiento', 'colas', 'laboratorio', 'laboratory'],
      category: 'navigation',
      availability: () => ALLOWED,
      run: go({ name: 'laboratory', tab: 'batch' }),
    },
    {
      id: 'nav-writing',
      titleKey: 'topbar.writingTitle',
      aliases: ['escritura', 'writing', 'escribir', 'redactar'],
      category: 'navigation',
      availability: () => ALLOWED,
      run: () => workspace.navigateActive({ name: 'writing' }),
    },
    {
      id: 'nav-navegador',
      titleKey: 'topbar.navegadorTitle',
      aliases: ['navegador', 'browser', 'web'],
      category: 'navigation',
      availability: () => ALLOWED,
      run: () => workspace.navigateActive({ name: 'navegador' }),
    },
    {
      id: 'nav-database',
      titleKey: 'topbar.dbBrowserTitle',
      aliases: ['base de datos', 'database', 'db', 'tablas'],
      category: 'navigation',
      availability: () => ALLOWED,
      run: go({ name: 'db-browser' }),
    },
    {
      id: 'settings',
      titleKey: 'topbar.settingsTitle',
      aliases: ['configuracion', 'settings', 'ajustes', 'preferencias'],
      category: 'settings',
      availability: () => ALLOWED,
      run: go({ name: 'settings' }),
    },
    {
      id: 'settings-sync',
      titleKey: 'settings.syncTab',
      aliases: ['sincronizacion', 'sync', 'sincronizar'],
      category: 'settings',
      availability: () => ALLOWED,
      run: goSettingsTab('sync'),
    },
    {
      id: 'settings-dependencias',
      titleKey: 'settings.dependenciesTab',
      aliases: ['dependencias', 'dependencies', 'ia', 'modelos', 'runtime'],
      category: 'settings',
      availability: proGated(() => ALLOWED),
      run: goSettingsTab('dependencias'),
    },
    {
      id: 'new-writing-document',
      titleKey: 'palette.action.newWritingDocument',
      aliases: ['nuevo documento', 'new document', 'escribir'],
      category: 'action',
      availability: () => ALLOWED,
      run: runNewWritingDocument,
    },
    {
      id: 'cycle-theme',
      titleKey: 'palette.action.cycleTheme',
      aliases: ['tema', 'theme', 'oscuro', 'claro', 'dark', 'apariencia'],
      category: 'action',
      availability: () => ALLOWED,
      // The Apariencia tab's own operation: advance the stored cycle.
      run: () => applyTheme(nextTheme(readPersistedTheme())),
    },
  ]
}
