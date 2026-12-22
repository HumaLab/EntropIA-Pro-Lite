// Design tokens
export { colors, spacing, typography, radius, shadows } from './tokens/index'

// Shared helpers
export { createDictation } from './components/Dictation/dictation.svelte'
export { pdfDocumentOptions } from './lib/pdf-document-options'
export type { PdfDocumentOptions } from './lib/pdf-document-options'

// Components — Fase 0
export { Button } from './components/Button/index'
export { ActionIcon } from './components/Button/index'
export { ACTION_ICON_NAMES, ACTION_ICON_SIZES } from './components/Button/index'
export type {
  ButtonProps,
  ButtonVariant,
  ButtonSize,
  ActionIconName,
  ActionIconSize,
} from './components/Button/index'

export { Input } from './components/Input/index'
export type { InputFont, InputProps, InputSize, InputType } from './components/Input/index'
export { NumberField } from './components/NumberField/index'
export type { NumberFieldProps } from './components/NumberField/index'

export { Checkbox } from './components/Checkbox/index'
export type { CheckboxProps, CheckboxSize, CheckboxVariant } from './components/Checkbox/index'

export { Card } from './components/Card/index'
export type { CardProps, CardPadding } from './components/Card/index'

export { Panel } from './components/Panel/index'
export type { PanelPadding, PanelProps, PanelVariant } from './components/Panel/index'

export { TabButton, TabList } from './components/Tabs/index'
export type { TabButtonProps, TabListProps } from './components/Tabs/index'

export { TooltipLayer, tooltip } from './components/Tooltip/index'
export { OVERLAY_ROOT_ATTRIBUTE, portal } from './components/Portal/index'
export type { TooltipAnchor, TooltipState } from './components/Tooltip/index'
export {
  floatingPopup,
  placeFloatingPopup,
  scrollOptionIntoView,
} from './components/FloatingPopup/floating-popup'
export type {
  FloatingAlign,
  FloatingPopupOptions,
  FloatingPopupPlacement,
  FloatingPopupPlacementInput,
  FloatingRect,
  FloatingSize,
} from './components/FloatingPopup/floating-popup'

export { IconButton } from './components/IconButton/index'
export type {
  IconButtonProps,
  IconButtonSize,
  IconButtonVariant,
  IconButtonHoverTone,
} from './components/IconButton/index'
export { ToolbarMenu, ToolbarMenuList, placeMenu } from './components/ToolbarMenu/index'
export type {
  MenuAlign,
  MenuPlacement,
  MenuPlacementInput,
  ToolbarMenuCloseReason,
  ToolbarMenuContentApi,
  ToolbarMenuEntry,
  ToolbarMenuHeading,
  ToolbarMenuItem,
  ToolbarMenuItemKind,
  ToolbarMenuProps,
  ToolbarMenuSeparator,
  ToolbarMenuTriggerProps,
} from './components/ToolbarMenu/index'
export { SearchClearButton } from './components/SearchClearButton/index'
export type { SearchClearButtonProps } from './components/SearchClearButton/index'

export { StatusBadge } from './components/StatusBadge/index'
export type {
  StatusBadgeProps,
  StatusBadgeSize,
  StatusBadgeTone,
  StatusBadgeVariant,
} from './components/StatusBadge/index'

export { PageJump } from './components/PageJump/index'
export type { PageJumpProps } from './components/PageJump/index'

export { ConfirmDialog } from './components/ConfirmDialog/index'
export type {
  ConfirmDialogProps,
  ConfirmDialogSize,
  ConfirmDialogVariant,
} from './components/ConfirmDialog/index'

// Components — Fase 1
export { CollectionCard } from './components/CollectionCard/index'
export type { CollectionCardProps } from './components/CollectionCard/index'
export { formatRelativeDate } from './components/CollectionCard/index'

export { ItemCard } from './components/ItemCard/index'
export type { ItemCardProps } from './components/ItemCard/index'

export { DocumentViewer } from './components/DocumentViewer/index'
export type {
  DocumentViewerProps,
  ViewerType,
  ViewerAnnotation,
  ViewerLayoutRegion,
  AnnotationKind,
  DocumentEditKind,
  ViewerAnnotationKind,
  AnnotationTool,
  EditTool,
  ImageEditResult,
} from './components/DocumentViewer/index'

export * from './components/PdfMarkup/index'

export { AudioPlayer } from './components/AudioPlayer/index'

export { SearchBar } from './components/SearchBar/index'
export type { SearchBarProps, SearchBarSize } from './components/SearchBar/index'

export { MetadataEditor } from './components/MetadataEditor/index'
export type { MetadataEditorProps } from './components/MetadataEditor/index'

export { TopicEditor } from './components/TopicEditor/index'
export type { TopicEditorProps } from './components/TopicEditor/index'

export type { NoteEditorProps } from './components/NoteEditor/index'
export {
  convertLegacyNoteTextToHtml,
  hasNoteEditorMeaningfulChanges,
  isLegacyPlainTextNoteContent,
  isNoteHtmlEffectivelyEmpty,
  normalizeNoteLinkHref,
  normalizeNoteContentForEditor,
  normalizeNoteContentForRender,
  sanitizeNoteHtml,
  shouldDisableNoteEditorSave,
} from './components/NoteEditor/index'

// Components — Fase 3
export { EntityViewer } from './components/EntityViewer/index'
export type { Entity, EntityType, EntityViewerProps } from './components/EntityViewer/index'

export type {
  MapLocationOption,
  MapViewerLabels,
  MapViewerProps,
  MapMarker,
} from './components/MapViewer/index'

// Virtualized collection grid
export { VirtualGrid } from './components/VirtualGrid/index'
export {
  computeVirtualGridWindow,
  resolveColumnCount,
  resolveFocusTarget,
} from './components/VirtualGrid/index'
export type {
  FocusTarget,
  VirtualGridWindow,
  VirtualGridWindowInput,
} from './components/VirtualGrid/index'

export { ResizeHandle } from './components/ResizeHandle/index'
export {
  EDITOR_MIN_WIDTH,
  OUTLINE_BOUNDS,
  RESEARCH_BOUNDS,
  clampPanel,
  readPanelWidth,
} from './components/ResizeHandle/index'
export type { PanelBounds, PanelSide } from './components/ResizeHandle/index'
export { WritingEditor } from './components/WritingEditor/index'
export {
  createWritingExtensions,
  DocumentCitation,
  outlineFromDocument,
  documentSections,
  findSection,
  sectionChanges,
  restoreSection,
  outlineDepth,
  citationProjection,
  zoteroCitationProjection,
  zoteroCitationsFromDocument,
  newCitationId,
  worksOf,
  findMatches,
  citationsFromDocument,
  duplicatedCitationIds,
  isLongQuote,
  WRITING_SCHEMA_VERSION,
  emptyDocument,
  parseCanonical,
  repairCanonical,
  needsRepair,
  validateCanonical,
  writingSchema,
  FONT_SIZE_SCALE,
  parseFontSize,
  INDENT_MAX,
  LINE_HEIGHTS,
  PARAGRAPH_TYPES,
  TEXT_ALIGNMENTS,
  parseIndent,
  parseLineHeight,
  parseTextAlign,
  PRINT_COLORS,
  WRITING_COLORS,
  parseWritingColor,
  DEFAULT_WRITING_EDITOR_LABELS,
  refusalMessage,
} from './components/WritingEditor/index'
export type {
  SectionKey,
  DocumentSection,
  CanonicalDocument,
  WritingColor,
  LineHeight,
  TextAlignment,
  ParseResult,
  ValidationFailure,
  ValidationResult,
  RepairReport,
  SearchMatch,
  SearchOptions,
  OutlineEntry,
  DocumentCitationRow,
  ZoteroCitationRow,
  WritingEditorLabels,
  WritingEditorProps,
} from './components/WritingEditor/index'
export { Textarea } from './components/Textarea/index'
export type { TextareaFont, TextareaProps } from './components/Textarea/index'
export { RadioCard, RadioGroup } from './components/RadioGroup/index'
export type {
  RadioCardProps,
  RadioGroupProps,
  RadioGroupVariant,
} from './components/RadioGroup/index'
export { Select, SelectTrigger } from './components/SelectTrigger/index'
export type {
  SelectOption,
  SelectProps,
  SelectTriggerProps,
  SelectTriggerSize,
  SelectTriggerVariant,
} from './components/SelectTrigger/index'
export { ProgressBar } from './components/ProgressBar/index'
export type {
  ProgressBarProps,
  ProgressBarSize,
  ProgressBarTone,
} from './components/ProgressBar/index'

export { Switch } from './components/Switch/index'
export type { SwitchProps, SwitchSize } from './components/Switch/index'

export { Disclosure } from './components/Disclosure/index'
export type {
  DisclosureProps,
  DisclosureSize,
  DisclosureVariant,
} from './components/Disclosure/index'

export { Dialog } from './components/Dialog/index'
export type { DialogProps, DialogSize } from './components/Dialog/index'
