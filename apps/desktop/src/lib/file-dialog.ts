/**
 * The system's file dialogs, with a sensible folder to start in.
 *
 * Without one, a Microsoft Store install opens them in `C:\Windows\System32`
 * until Windows has a folder to remember. Every dialog goes through here
 * instead of `@tauri-apps/plugin-dialog`: it starts in the last folder used,
 * or in Documents. Telling the system a folder replaces its own memory of the
 * last one, so this module keeps that memory.
 */
import { invoke } from '@tauri-apps/api/core'
import {
  open as openDialog,
  save as saveDialog,
  type OpenDialogOptions,
  type OpenDialogReturn,
  type SaveDialogOptions,
} from '@tauri-apps/plugin-dialog'

const LAST_FOLDER_KEY = 'entropia.dialog.lastFolder'
const ABSOLUTE = /^([a-z]:)?[\\/]/i

function lastFolder(): string | undefined {
  try {
    return localStorage.getItem(LAST_FOLDER_KEY) ?? undefined
  } catch {
    return undefined
  }
}

function rememberFolder(folder: string): void {
  try {
    localStorage.setItem(LAST_FOLDER_KEY, folder)
  } catch {
    // Best effort: the next dialog starts in Documents.
  }
}

/** The folder of a file, with its final separator, so `C:\` stays a root. */
function folderOf(path: string): string {
  return path.slice(0, Math.max(path.lastIndexOf('/'), path.lastIndexOf('\\')) + 1)
}

/** Completes a missing or name-only `defaultPath`; an absolute one is a choice. */
async function startPath(defaultPath: string | undefined): Promise<string | undefined> {
  if (defaultPath && ABSOLUTE.test(defaultPath)) return defaultPath
  try {
    const folder = await invoke<string | null>('dialog_start_folder', { last: lastFolder() })
    if (!folder) return defaultPath
    if (!defaultPath) return folder
    const separator = folder.includes('\\') ? '\\' : '/'
    return `${folder.replace(/[\\/]+$/, '')}${separator}${defaultPath}`
  } catch {
    return defaultPath
  }
}

async function withStartPath<T extends { defaultPath?: string }>(options: T): Promise<T> {
  const defaultPath = await startPath(options.defaultPath)
  return defaultPath === undefined ? options : { ...options, defaultPath }
}

export async function open<T extends OpenDialogOptions>(options: T): Promise<OpenDialogReturn<T>> {
  const picked = await openDialog(await withStartPath(options))
  const first: string | null | undefined = Array.isArray(picked) ? picked[0] : picked
  if (first) rememberFolder(options.directory ? first : folderOf(first))
  return picked
}

export async function save(options: SaveDialogOptions): Promise<string | null> {
  const path = await saveDialog(await withStartPath(options))
  if (path) rememberFolder(folderOf(path))
  return path
}
