import {
  enableEntityPropertyColumns,
  isFeatureEnabled,
} from '@core/constant/featureFlags';
import { useListPropertiesQuery } from '@queries/properties/definitions';
import { type Accessor, createMemo } from 'solid-js';
import type {
  EntityPropertyDefinitionsRead,
  EntityPropertyHost,
} from '../../database/context/entity-property-editing';
import type {
  EntityPropertyDefinitionChoice,
  SupportedEntityPropertySourceType,
} from '../../database/core/entity-property';

/** App-wired host capability providing the feature flag and GraphQL property catalog. */
export const APP_ENTITY_PROPERTY_HOST: EntityPropertyHost = {
  canCreate: () => isFeatureEnabled(enableEntityPropertyColumns),
  useDefinitions: useEntityPropertyDefinitions,
};

/**
 * Reads the viewer's accessible property definitions applicable to `entityType`
 * from the normalized GraphQL cache (`propertyDefinitions(forEntityType)`).
 */
export function useEntityPropertyDefinitions(
  entityType: Accessor<SupportedEntityPropertySourceType | undefined>,
  enabled: Accessor<boolean>
): EntityPropertyDefinitionsRead {
  const query = useListPropertiesQuery(
    () => ({
      scope: 'all',
      includeOptions: false,
      forEntityType: entityType(),
    }),
    () => enabled() && entityType() !== undefined
  );

  const definitions = createMemo<EntityPropertyDefinitionChoice[]>(() => {
    if (!query.isSuccess) return [];
    const data = Array.isArray(query.data) ? query.data : [];
    return data.map((item) => {
      const def = 'definition' in item ? item.definition : item;
      return {
        id: def.id,
        displayName: def.display_name,
        valueType: def.data_type,
        isMultiSelect: def.is_multi_select,
        isSystem: def.is_system,
        isMetadata: def.is_metadata,
        owner: def.owner,
        specificEntityType: def.specific_entity_type,
      };
    });
  });

  return {
    definitions,
    loading: () => enabled() && entityType() !== undefined && query.isPending,
  };
}
