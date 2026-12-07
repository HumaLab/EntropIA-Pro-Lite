export type EntityType =
  'person' | 'place' | 'date' | 'institution' | 'organization' | 'misc' | 'custom'

export interface Entity {
  id: string
  itemId: string
  entityType: EntityType
  value: string
  startOffset: number | null
  endOffset: number | null
  confidence: number | null
  createdAt: number
}

export interface EntityViewerProps {
  entities: Entity[]
  editingEntityId?: string | null
  editingValue?: string
  /**
   * Types offered by the trailing add chip. Passing a non-empty list is what
   * turns manual creation on; leave it out for a read-only viewer.
   */
  creatableTypes?: EntityType[]
  newEntityType?: EntityType
  newEntityValue?: string
  /**
   * Read-time canonical name for a mention (entity aliases, T2): when it
   * returns a different name, the pill shows the canonical name with the
   * original surface form as secondary text. Omitted means current
   * rendering, exactly as before.
   */
  resolveAlias?: (value: string) => string
  /**
   * Alias action for a mention (entity aliases, T3, S8): "Es la misma
   * entidad que…" next to the existing mention actions. Omitted means no
   * alias action, exactly as before.
   */
  onaliasentity?: (entity: Entity) => void
  onhighlight?: (detail: { startOffset: number; endOffset: number }) => void
  onentityclick?: (entity: Entity) => void
  oneditvaluechange?: (value: string) => void
  /** Saves an edit: its value, and its type when `creatableTypes` offers a choice. */
  onsaveentity?: (entityId: string, value: string, entityType: EntityType) => void | Promise<void>
  oncancelentityedit?: () => void
  ondeleteentity?: (entityId: string) => void | Promise<void>
  onnewentitytypechange?: (entityType: EntityType) => void
  onnewentityvaluechange?: (value: string) => void
  /** Resolves to false when the entity could not be created, keeping the draft open. */
  oncreateentity?: () => boolean | Promise<boolean>
  labels?: Partial<EntityViewerLabels>
}

export interface EntityViewerLabels {
  emptyText: string
  editValueAria: string
  entityAriaLabel: (value: string) => string
  editEntityAria: (value: string) => string
  editEntityTitle: string
  saveEntityAria: string
  saveEntityTitle: string
  cancelEntityEditAria: string
  cancelEntityEditTitle: string
  deleteEntityAria: (value: string) => string
  confirmDeleteEntityAria: (value: string) => string
  deleteEntityTitle: string
  confirmDeleteEntityTitle: string
  deletePrompt: string
  aliasEntityAria: (value: string) => string
  aliasEntityTitle: string
  addEntity: string
  newEntityTypeAria: string
  editEntityTypeAria: string
  newEntityValueAria: string
  newEntityValuePlaceholder: string
  saveNewEntityAria: string
  cancelNewEntityAria: string
}

export const ENTITY_TYPE_TAGS: Record<EntityType, string> = {
  person: 'PER',
  place: 'LOC',
  date: 'DATE',
  institution: 'ORG',
  organization: 'ORG',
  misc: 'MISC',
  custom: 'CUSTOM',
}

/** CSS class suffix per entity type for color-coding */
export const ENTITY_TYPE_COLORS: Record<EntityType, string> = {
  person: 'person',
  place: 'place',
  date: 'date',
  institution: 'institution',
  organization: 'organization',
  misc: 'misc',
  custom: 'custom',
}
