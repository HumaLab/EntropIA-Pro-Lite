/**
 * Stored page text as one readable line: OCR keeps tables as HTML and titles as
 * Markdown, and a preview that is not going to render them must not show their
 * marks. Only for display: the stored text stays as it is.
 */
export function previewText(text: string | null | undefined): string {
  if (!text) return ''
  return text
    .replace(/<\/?[a-z][^<>]*(?:>|$)/gi, ' ')
    .replace(/!\[[^\]]*\]\([^)]*\)/g, ' ')
    .replace(/^[ \t]*#{1,6}[ \t]+/gm, '')
    .replace(/\*\*([^*\n]+)\*\*/g, '$1')
    .replace(/&nbsp;/g, ' ')
    .replace(/&lt;/g, '<')
    .replace(/&gt;/g, '>')
    .replace(/&amp;/g, '&')
    .replace(/\s+/g, ' ')
    .trim()
}
