import type { EntityType } from '@service-properties/generated/schemas/entityType';
import { type Accessor, createMemo, createSignal } from 'solid-js';
import { SYSTEM_PROPERTY_IDS } from '../identifiers';
import type { PropertyDefinitionDomain } from '../types';
import { isFrozenCompanyDealDefinition } from '../utils/company-deal-fields';
import { propertyNameMatches } from '../utils/transforms';

export function usePropertySelection(
  existingPropertyIds: () => string[],
  availableProperties: Accessor<PropertyDefinitionDomain[]>,
  searchQuery?: () => string,
  includeProject: Accessor<boolean> = () => false,
  forEntityType?: Accessor<EntityType | undefined>
) {
  const [selectedPropertyIds, setSelectedPropertyIds] = createSignal<
    Set<string>
  >(new Set());

  const existingPropertyIdsSet = createMemo(
    () => new Set(existingPropertyIds())
  );

  const filteredProperties = createMemo(() => {
    const query = searchQuery ? searchQuery().toLowerCase().trim() : '';
    const existingIds = existingPropertyIdsSet();
    const targetEntityType = forEntityType?.();

    const filtered = availableProperties().filter(
      (property) =>
        property &&
        property.id &&
        !existingIds.has(property.id) &&
        // Tag definitions are managed through the dedicated Tags UI, never the
        // generic property pickers.
        property.valueType !== 'TAG' &&
        // Entity panels show Project separately; explicit draft catalogs can include it.
        (property.id !== SYSTEM_PROPERTY_IDS.PROJECT || includeProject()) &&
        // Start Date has its own pill beside Due Date and its own row.
        property.id !== SYSTEM_PROPERTY_IDS.START_DATE &&
        // Time logged is the sum of a task's time entries, never set by hand.
        property.id !== SYSTEM_PROPERTY_IDS.TIME_LOGGED &&
        // Company deal fields live on pipeline entries and are write-frozen on companies.
        !isFrozenCompanyDealDefinition(targetEntityType, property)
    );

    // Then apply search filter
    if (!query) return filtered;

    return filtered.filter((property) => {
      const name = property.displayName.toLowerCase();
      if (
        name.includes(query) ||
        propertyNameMatches(property.id, property.displayName, query)
      ) {
        return true;
      }

      const dataType = property.valueType;
      let typeDisplay = dataType;

      if (dataType === 'ENTITY' && property.specificEntityType) {
        typeDisplay += ` ${property.specificEntityType}`;
      }

      return typeDisplay.toLowerCase().includes(query);
    });
  });

  const togglePropertySelection = (propertyId: string) => {
    setSelectedPropertyIds((prev) => {
      const newSelected = new Set(prev);
      if (newSelected.has(propertyId)) {
        newSelected.delete(propertyId);
      } else {
        newSelected.add(propertyId);
      }
      return newSelected;
    });
  };

  const clearSelection = () => {
    setSelectedPropertyIds(new Set<string>());
  };

  return {
    filteredProperties,
    selectedPropertyIds,
    togglePropertySelection,
    clearSelection,
  };
}
