import type { EntityType } from '@service-properties/generated/schemas/entityType';
import type { PropertyOwner } from '@service-properties/generated/schemas/propertyOwner';
import type { Property, PropertyDefinitionDomain } from '../types';

const LEGACY_COMPANY_DEAL_IDS = new Set([
  '00000001-0000-0000-0000-000000000010',
  '00000001-0000-0000-0000-000000000011',
  '00000001-0000-0000-0000-000000000012',
]);

function matchesCompanyDealStageShape(
  displayName: string,
  valueType: string,
  isMultiSelect: boolean
): boolean {
  return (
    displayName === 'Deal Stage' &&
    valueType === 'SELECT_STRING' &&
    !isMultiSelect
  );
}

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
      matchesCompanyDealStageShape(displayName, valueType, isMultiSelect))
  );
}

/**
 * GraphQL property reads omit `owner` and fill a placeholder `{ scope: 'system' }`
 * even for non-system definitions. Until the definition catalog supplies the
 * real owner, a non-system property carrying that placeholder has unresolved
 * ownership.
 */
export function hasUnresolvedPropertyOwner(
  property: Pick<Property, 'isSystemProperty' | 'owner'>
): boolean {
  return (
    property.isSystemProperty === false && property.owner.scope === 'system'
  );
}

/**
 * Matches a company `Deal Stage` whose ownership could not be resolved yet
 * (for example, when the catalog read failed with no cached definitions).
 * Keep it read-only until ownership is confirmed as team- or user-owned.
 */
export function isUnresolvedCompanyDealField(
  entityType: EntityType,
  property: Pick<
    Property,
    'isSystemProperty' | 'owner' | 'displayName' | 'valueType' | 'isMultiSelect'
  >
): boolean {
  return (
    entityType === 'COMPANY' &&
    hasUnresolvedPropertyOwner(property) &&
    matchesCompanyDealStageShape(
      property.displayName,
      property.valueType,
      property.isMultiSelect
    )
  );
}

/** Matches the backend write freeze for company deal fields. */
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

/** True when a company property must stay read-only (frozen or unresolved Deal Stage owner). */
export function isReadOnlyCompanyDealField(
  entityType: EntityType,
  property: Pick<
    Property,
    | 'propertyDefinitionId'
    | 'isSystemProperty'
    | 'owner'
    | 'displayName'
    | 'valueType'
    | 'isMultiSelect'
  >
): boolean {
  return (
    isFrozenCompanyDealField(entityType, property) ||
    isUnresolvedCompanyDealField(entityType, property)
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

/**
 * Filters out legacy company deal fields from a Properties panel's list using
 * the same write-freeze predicate as the server (system Stage, Owner, Revenue
 * and any team single-select `Deal Stage`). Non-company entities keep them.
 */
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
