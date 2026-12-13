import type { PropertyOwner } from '@service-properties/generated/schemas/propertyOwner';
import { PROPERTY_OPTION_IDS, SYSTEM_PROPERTY_IDS } from '../identifiers';
import type { Property, PropertyOption } from '../types';

const PROJECT_STATUS_OPTION_IDS = [
  PROPERTY_OPTION_IDS.STATUS.NOT_STARTED,
  PROPERTY_OPTION_IDS.STATUS.IN_PROGRESS,
  PROPERTY_OPTION_IDS.STATUS.COMPLETED,
];

function sameOwner(left: PropertyOwner, right: PropertyOwner): boolean {
  if (left === right) return true;
  if (left.scope !== right.scope) return false;
  switch (left.scope) {
    case 'system':
      return true;
    case 'user':
      return right.scope === 'user' && left.user_id === right.user_id;
    case 'team':
      return right.scope === 'team' && left.team_id === right.team_id;
    case 'database':
      return (
        right.scope === 'database' && left.database_id === right.database_id
      );
  }
}

/** Projects share status identifiers with tasks, but have a smaller lifecycle. */
export function withProjectStatusOptions(property: Property): Property {
  return property.propertyDefinitionId === SYSTEM_PROPERTY_IDS.STATUS
    ? { ...property, allowedOptionIds: PROJECT_STATUS_OPTION_IDS }
    : property;
}

/** A select whose labels come from its definition rather than its own copy. */
export function needsDefinitionOptions(property: Property): boolean {
  return (
    (property.valueType === 'SELECT_STRING' ||
      property.valueType === 'SELECT_NUMBER') &&
    property.options === undefined &&
    property.isTag !== true
  );
}

/**
 * An item's GraphQL copy of a custom property carries neither options nor the
 * definition's owner; Status and Priority get their options where they are
 * mapped. Give the rest their definition's options (so values show by name)
 * and owner (so rules like the company deal-field freeze see team ownership).
 * Returns the same array when nothing changes.
 */
export function withDefinitionOptions(
  properties: Property[],
  optionsByDefinition: ReadonlyMap<string, PropertyOption[]>,
  ownersByDefinition?: ReadonlyMap<string, PropertyOwner>
): Property[] {
  let changed = false;
  const resolved = properties.map((property) => {
    const options = needsDefinitionOptions(property)
      ? optionsByDefinition.get(property.propertyDefinitionId)
      : undefined;
    const owner = ownersByDefinition?.get(property.propertyDefinitionId);
    const nextOwner =
      owner && !sameOwner(property.owner, owner) ? owner : undefined;
    if (!options && !nextOwner) return property;
    changed = true;
    return {
      ...property,
      ...(options ? { options } : {}),
      ...(nextOwner ? { owner: nextOwner } : {}),
    };
  });
  return changed ? resolved : properties;
}

/** The options a picker offers: archived ones stay only on values that hold them. */
export function selectablePropertyOptions(
  property: Property,
  options: PropertyOption[] = property.options ?? []
): PropertyOption[] {
  const allowed = property.allowedOptionIds;
  return options.filter(
    (option) => !option.archived && (!allowed || allowed.includes(option.id))
  );
}

/**
 * Status options without the built-ins a listed option was copied from, so a
 * catalog's copy (renamed, say) stands in for its built-in instead of beside
 * it. A built-in in `selected` stays.
 */
export function withoutCopiedStatuses(
  options: PropertyOption[],
  selected: readonly string[] = []
): PropertyOption[] {
  const copied = new Set(
    options.flatMap((option) =>
      option.source_option_id ? [option.source_option_id] : []
    )
  );
  if (copied.size === 0) return options;
  return options.filter(
    (option) => !copied.has(option.id) || selected.includes(option.id)
  );
}
