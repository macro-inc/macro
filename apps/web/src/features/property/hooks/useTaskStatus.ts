import { usePropertyOptionsQuery } from '@queries/properties/options';
import type { Accessor } from 'solid-js';
import { SYSTEM_PROPERTY_IDS } from '../identifiers';
import { isKnownTaskStatus, type TaskStatus } from '../utils/task-status';

/**
 * A Status option id with its category: system options resolve at once, a
 * catalog's own options from the loaded Status options. Only an id the
 * client can't place reads the catalog.
 */
export function useTaskStatus(
  id: Accessor<string | undefined>
): Accessor<TaskStatus | undefined> {
  const options = usePropertyOptionsQuery(
    () => SYSTEM_PROPERTY_IDS.STATUS,
    () => {
      const value = id();
      return !!value && !isKnownTaskStatus(value);
    }
  );
  return () => {
    const value = id();
    if (!value) return undefined;
    return options.data.find((option) => option.id === value) ?? value;
  };
}

/** Resolve many Status ids, as `useTaskStatus` does, while `enabled`. */
export function useTaskStatusLookup(
  enabled: Accessor<boolean>
): (id: string) => TaskStatus {
  const options = usePropertyOptionsQuery(
    () => SYSTEM_PROPERTY_IDS.STATUS,
    enabled
  );
  return (id) => options.data.find((option) => option.id === id) ?? id;
}
