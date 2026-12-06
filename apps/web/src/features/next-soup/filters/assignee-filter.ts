import { isBotPrincipalId } from '@core/constant/macroAgent';
import { SYSTEM_PROPERTY_IDS } from '@property/identifiers';
import { NO_ASSIGNEE } from './configs/base';
import type { PropertyFilter } from './filter-store/types';

/** The `anyOf` key that makes one assignee filter's picks match any of them. */
export const ASSIGNEE_FILTER_GROUP = 'assignee';

/**
 * The property a row picked in an assignee filter matches. The filter lists
 * people and agents together, but an agent works on a task through its own
 * Agent property, never Assignees.
 */
export function assigneeFilterPropertyId(id: string): string {
  return isBotPrincipalId(id)
    ? SYSTEM_PROPERTY_IDS.AGENT
    : SYSTEM_PROPERTY_IDS.ASSIGNEES;
}

/**
 * The entity property filters for the rows picked in an assignee filter:
 * people on Assignees, agents on Agent. `NO_ASSIGNEE` has none; the client
 * applies it.
 */
export function assigneePropertyFilters(
  ids: readonly string[]
): PropertyFilter[] {
  return ids
    .filter((id) => id !== NO_ASSIGNEE)
    .map((id) => ({
      propertyId: assigneeFilterPropertyId(id),
      type: 'entity',
      value: id,
      // A person and an agent picked together match either.
      anyOf: ASSIGNEE_FILTER_GROUP,
    }));
}
