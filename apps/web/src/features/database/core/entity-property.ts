import { isFrozenCompanyDealDefinition } from '@property/utils/company-deal-fields';
import type { DataType } from '@service-properties/generated/schemas/dataType';
import type { EntityType } from '@service-properties/generated/schemas/entityType';
import type { PropertyOwner } from '@service-properties/generated/schemas/propertyOwner';
import type {
  DatabaseViewColumn,
  EntityPropertyTargetStatus,
} from './database-view';
import { isDatabaseNameTaken } from './property-creation';

/** Entity types supported as the source of an entity-property column in v1. */
export type SupportedEntityPropertySourceType =
  | 'DOCUMENT'
  | 'TASK'
  | 'INITIATIVE'
  | 'COMPANY'
  | 'CONTACT';

const SUPPORTED_SOURCE_TYPES = new Set<string>([
  'DOCUMENT',
  'TASK',
  'INITIATIVE',
  'COMPANY',
  'CONTACT',
]);

/** Whether an entity type can serve as the source of an entity-property column. */
export function isSupportedEntityPropertySourceType(
  entityType: string | null | undefined
): entityType is SupportedEntityPropertySourceType {
  return (
    typeof entityType === 'string' && SUPPORTED_SOURCE_TYPES.has(entityType)
  );
}

/** A stored single-entity column on the table that an entity-property column can read from. */
export type EntityPropertySourceColumn = DatabaseViewColumn & {
  specificEntityType: SupportedEntityPropertySourceType;
};

/** Whether `column` is a compatible single-entity source column on the same table. */
export function isEntityPropertySourceColumn(
  column: DatabaseViewColumn
): column is EntityPropertySourceColumn {
  return (
    !column.relation &&
    !column.entityProperty &&
    !column.isMultiSelect &&
    column.dataType === 'ENTITY' &&
    isSupportedEntityPropertySourceType(column.specificEntityType)
  );
}

/** Compatible single-entity source columns on the table, in table order. */
export function entityPropertySourceColumns(
  columns: readonly DatabaseViewColumn[],
  excludeColumnId?: string
): EntityPropertySourceColumn[] {
  return columns.filter(
    (column): column is EntityPropertySourceColumn =>
      column.id !== excludeColumnId && isEntityPropertySourceColumn(column)
  );
}

/**
 * Default name for a new entity-property column: the property's display name
 * when unused on the table, otherwise `{Source} · {Property}`, numbered if taken.
 */
export function defaultEntityPropertyColumnName(
  sourceColumnName: string,
  propertyName: string,
  existingNames: readonly string[]
): string {
  const cleanProperty = propertyName.trim() || 'Property';
  if (!isDatabaseNameTaken(cleanProperty, existingNames)) return cleanProperty;

  const cleanSource = sourceColumnName.trim();
  const base = cleanSource
    ? `${cleanSource} · ${cleanProperty}`
    : cleanProperty;
  if (!isDatabaseNameTaken(base, existingNames)) return base;

  let suffix = 2;
  let candidate = `${base} ${suffix}`;
  while (isDatabaseNameTaken(candidate, existingNames)) {
    suffix += 1;
    candidate = `${base} ${suffix}`;
  }
  return candidate;
}

/** Minimal property definition shape needed to pick an entity-property target. */
export type EntityPropertyDefinitionChoice = {
  id: string;
  displayName: string;
  valueType: DataType;
  isMultiSelect: boolean;
  isSystem: boolean;
  isMetadata: boolean;
  owner: PropertyOwner;
  specificEntityType?: EntityType | null;
};

/** Custom and system property definitions available for an entity-property column. */
export type GroupedEntityPropertyDefinitions<
  T extends EntityPropertyDefinitionChoice = EntityPropertyDefinitionChoice,
> = {
  custom: T[];
  system: T[];
};

/**
 * Filters property definitions for `entityType` to valid entity-property targets
 * (excluding database-owned, metadata, and frozen company deal fields) and groups
 * them into Custom and System properties.
 */
export function groupEntityPropertyDefinitions<
  T extends EntityPropertyDefinitionChoice,
>(
  entityType: SupportedEntityPropertySourceType,
  definitions: readonly T[],
  search = ''
): GroupedEntityPropertyDefinitions<T> {
  const query = search.trim().toLocaleLowerCase();
  const custom: T[] = [];
  const system: T[] = [];

  for (const definition of definitions) {
    if (definition.owner.scope === 'database') continue;
    if (definition.isMetadata) continue;
    if (isFrozenCompanyDealDefinition(entityType, definition)) continue;
    if (query && !definition.displayName.toLocaleLowerCase().includes(query)) {
      continue;
    }
    if (definition.isSystem) system.push(definition);
    else custom.push(definition);
  }

  return { custom, system };
}

/** Whether a property definition is personal (user-owned) and only visible to its owner. */
export function isPersonalPropertyDefinition(
  definition: Pick<EntityPropertyDefinitionChoice, 'owner'>
): boolean {
  return definition.owner.scope === 'user';
}

/** Subtle link subtitle for an entity-property column header/menu, e.g. `Spec Doc → Role`. */
export function entityPropertyLinkLabel(
  column: DatabaseViewColumn,
  columns: readonly DatabaseViewColumn[],
  targetPropertyName?: string
): string | undefined {
  const link = column.entityProperty;
  if (!link) return undefined;
  const source = columns.find((entry) => entry.id === link.sourceColumnId);
  if (!source) {
    return targetPropertyName && targetPropertyName !== column.name
      ? targetPropertyName
      : undefined;
  }
  return targetPropertyName
    ? `${source.name} → ${targetPropertyName}`
    : `From ${source.name}`;
}

/** Short header warning text when the target property definition is unavailable. */
export function entityPropertyStatusMessage(
  status: EntityPropertyTargetStatus | undefined
): string | undefined {
  if (status === 'deleted') {
    return 'Source property was deleted. Edit the property link or delete this column.';
  }
  if (status === 'restricted') {
    return 'You do not have access to this property definition.';
  }
  return undefined;
}
