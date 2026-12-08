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

/** Matches the backend write freeze; uncopied values remain visible. */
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
