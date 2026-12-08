import type { TaskEntityWithProperties } from '../types/entity';

// This module imports types only, so a feature's `core/` can use it.
// `task-properties.ts` has the readers that need flags and Solid.

export const getTaskPropertyByDefinitionId = (
  entity: TaskEntityWithProperties,
  definitionId: string
) => {
  return entity.properties?.find((property) => {
    return property.definition.id === definitionId;
  });
};

export const isEntityReferenceArray = (
  value: unknown
): value is Array<{ entity_type: string; entity_id: string }> => {
  return (
    Array.isArray(value) &&
    value.every((item) => {
      return (
        typeof item === 'object' &&
        item !== null &&
        'entity_type' in item &&
        'entity_id' in item &&
        typeof item.entity_type === 'string' &&
        typeof item.entity_id === 'string'
      );
    })
  );
};

/**
 * Ids of the entities a task's entity-reference property points at, e.g.
 * the CRM companies in its Companies property.
 */
export const getTaskReferencedEntityIds = (
  entity: TaskEntityWithProperties,
  propertyDefinitionId: string
): string[] => {
  const value = getTaskPropertyByDefinitionId(
    entity,
    propertyDefinitionId
  )?.value;
  if (
    value?.type !== 'EntityReference' ||
    !isEntityReferenceArray(value.value)
  ) {
    return [];
  }
  return value.value.map((reference) => reference.entity_id);
};
