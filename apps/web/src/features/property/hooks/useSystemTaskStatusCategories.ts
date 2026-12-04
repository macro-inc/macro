import { useListPropertiesQuery } from '@queries/properties/definitions';
import { type Accessor, createMemo } from 'solid-js';
import { SYSTEM_PROPERTY_IDS } from '../identifiers';
import { taskStatusCategories } from '../utils/task-status';

/** One authorized catalog snapshot per owner; never fetch metadata for individual rows. */
export function useSystemTaskStatusCategories(
  enabled: Accessor<boolean> = () => true
) {
  const definitions = useListPropertiesQuery(
    () => ({ scope: 'system', includeOptions: true }),
    enabled
  );
  return createMemo(() => {
    const available = definitions.isSuccess ? definitions.data : [];
    const status = available?.find(
      (item) =>
        ('definition' in item ? item.definition.id : item.id) ===
        SYSTEM_PROPERTY_IDS.STATUS
    );
    return taskStatusCategories(
      status && 'property_options' in status ? status.property_options : []
    );
  });
}
