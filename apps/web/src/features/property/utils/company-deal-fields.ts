import type { EntityType } from '@service-properties/generated/schemas/entityType';
import type { Property } from '../types';

const LEGACY_COMPANY_DEAL_IDS = new Set([
  '00000001-0000-0000-0000-000000000010',
  '00000001-0000-0000-0000-000000000011',
  '00000001-0000-0000-0000-000000000012',
]);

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
    (LEGACY_COMPANY_DEAL_IDS.has(property.propertyDefinitionId) ||
      (property.owner.scope === 'team' &&
        property.displayName === 'Deal Stage' &&
        property.valueType === 'SELECT_STRING' &&
        !property.isMultiSelect))
  );
}
