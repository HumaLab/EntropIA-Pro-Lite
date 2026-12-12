export { default as WritingEditor } from './WritingEditor.svelte'
export { createWritingExtensions, DocumentCitation } from './extensions'
export { outlineFromDocument, outlineDepth } from './outline'
export { documentSections, findSection, sectionChanges, restoreSection } from './section-history'
export type { SectionKey, DocumentSection } from './section-history'
export {
  citationProjection,
  citationsFromDocument,
  duplicatedCitationIds,
  isLongQuote,
  zoteroCitationProjection,
  zoteroCitationsFromDocument,
} from './citations'
export { newCitationId } from './unique-citation-ids'
export { FONT_SIZE_SCALE, parseFontSize } from './font-size'
export {
  INDENT_MAX,
  LINE_HEIGHTS,
  PARAGRAPH_TYPES,
  TEXT_ALIGNMENTS,
  parseIndent,
  parseLineHeight,
  parseTextAlign,
} from './paragraph-format'
export type { LineHeight, TextAlignment } from './paragraph-format'
export { PRINT_COLORS, WRITING_COLORS, parseWritingColor } from './writing-colors'
export type { WritingColor } from './writing-colors'
export { citeWork, worksOf } from './citation-cluster'
export { findMatches } from './search'
export type { SearchMatch, SearchOptions } from './search'
export {
  PASSAGE_BLOCK_SEPARATOR,
  applySuggestion,
  insertBelow,
  locateText,
  passageBlocks,
  serializeBlocks,
  serializeSelection,
  stripLeadingEcho,
} from './apply-suggestion'
export type { DocumentCitationRow, ZoteroCitationRow } from './citations'
export type { OutlineEntry } from './outline'
export {
  WRITING_SCHEMA_VERSION,
  emptyDocument,
  parseCanonical,
  repairCanonical,
  needsRepair,
  validateCanonical,
  writingSchema,
} from './document-contract'
export type {
  CanonicalDocument,
  ParseResult,
  ValidationFailure,
  ValidationResult,
  RepairReport,
} from './document-contract'
export { DEFAULT_WRITING_EDITOR_LABELS, refusalMessage } from './WritingEditor.types'
export type { WritingEditorLabels, WritingEditorProps } from './WritingEditor.types'
