import { invoke } from '@tauri-apps/api/core'
import type { Node } from './export-document'
import type { ExportPreferences } from './export-preferences'
import { citationsForFormat } from './export-preferences'
import type { StyleSource } from './writing-csl'
import { exportDocument, isExportFailure } from './writing-export'

/**
 * Sharing a manuscript with another account (T-33), through the sync server
 * (EntropIA-Cloud "Documentos compartidos de Escritura"), and the HTML that
 * goes to EntropIA Web (`entropia-web.ts`).
 */

export interface WritingShare {
  document_id: string
  owner_email: string
  members: string[]
  is_owner: boolean
}

/** `null` when the server predates sharing: the Share section stays hidden. */
export function listWritingShares(): Promise<WritingShare[] | null> {
  return invoke<WritingShare[] | null>('sync_writing_shares')
}

export function shareWriting(documentId: string, email: string): Promise<WritingShare> {
  return invoke<WritingShare>('sync_writing_share', { documentId, email })
}

export function unshareWriting(documentId: string, email: string): Promise<void> {
  return invoke('sync_writing_unshare', { documentId, email })
}

/**
 * The article body as the site stores it: the same HTML as "Descargar HTML",
 * without the page around it and without the title heading (the site prints
 * the title itself). A citation kept as a comment has no place in a blog post,
 * so it goes out as a footnote.
 */
export async function articleHtml(
  doc: Node,
  preferences: ExportPreferences,
  style: StyleSource,
  bibliographyHeading: string,
  sourcesHeading: string
): Promise<string> {
  const citations =
    preferences.citations === 'comment'
      ? 'footnote'
      : citationsForFormat(preferences.citations, 'html')
  const result = await exportDocument(doc, {
    format: 'html',
    citations,
    bibliography: preferences.bibliography,
    style,
    title: '',
    bibliographyHeading,
    sourcesHeading,
  })
  if (isExportFailure(result)) throw new Error(result.elements.join(', '))
  return bodyOf(new TextDecoder().decode(result.bytes))
}

export function bodyOf(page: string): string {
  const body = /<body>\n?([\s\S]*?)\n?<\/body>/.exec(page)?.[1] ?? page
  return body.trim()
}
