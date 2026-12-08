import type { EntityType } from '@service-properties/generated/schemas/entityType';
import type { PropertyOwner } from '@service-properties/generated/schemas/propertyOwner';
import type { Property, PropertyDefinitionDomain } from '../types';

const LEGACY_COMPANY_DEAL_IDS = new Set([
  '00000001-0000-0000-0000-000000000010',
  '00000001-0000-0000-0000-000000000011',
  '00000001-0000-0000-0000-000000000012',
]);

function matchesFrozenCompanyDealShape(
  definitionId: string,
  owner: PropertyOwner,
  displayName: string,
  valueType: string,
  isMultiSelect: boolean
): boolean {
  return (
    LEGACY_COMPANY_DEAL_IDS.has(definitionId) ||
    (owner.scope === 'team' &&
      displayName === 'Deal Stage' &&
      valueType === 'SELECT_STRING' &&
      !isMultiSelect)
  );
}

/** Matches the legacy company deal fields omitted from company Properties. */
export function isFrozenCompanyDealField(
  entityType: EntityType,
  property: Pick<
    Property,
    | 'propertyDefinitionId'
    | 'owner'
    | 'displayName'
    | 'valueType'
    | 'isMultiSelect'
  >
): boolean {
  return (
    entityType === 'COMPANY' &&
    matchesFrozenCompanyDealShape(
      property.propertyDefinitionId,
      property.owner,
      property.displayName,
      property.valueType,
      property.isMultiSelect
    )
  );
}

/** Matches the backend write freeze for catalog definitions offered to companies. */
export function isFrozenCompanyDealDefinition(
  entityType: EntityType | undefined,
  definition: Pick<
    PropertyDefinitionDomain,
    'id' | 'owner' | 'displayName' | 'valueType' | 'isMultiSelect'
  >
): boolean {
  return (
    entityType === 'COMPANY' &&
    matchesFrozenCompanyDealShape(
      definition.id,
      definition.owner,
      definition.displayName,
      definition.valueType,
      definition.isMultiSelect
    )
  );
}

/** Filters out legacy company deal fields from a Properties panel's list. */
export function omitLegacyCompanyDealFields<
  T extends Pick<
    Property,
    | 'propertyDefinitionId'
    | 'owner'
    | 'displayName'
    | 'valueType'
    | 'isMultiSelect'
  >,
>(entityType: EntityType, properties: readonly T[]): T[] {
  if (entityType !== 'COMPANY') return [...properties];
  return properties.filter(
    (property) => !isFrozenCompanyDealField(entityType, property)
  );
}
