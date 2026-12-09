/** Sort entry saved in a CRM view (legacy ids-only strings still load). */
export type CrmViewSortEntry = string | { id: string; reversed?: boolean };

/** Snapshot of the Customers view state. Fields are all optional so old
 * links/views keep working as the shape evolves; fields older views still
 * carry (`groupBy`, `stageFilter`, `ownerFilter`) are ignored. */
export type CrmViewConfig = {
  kind: 'crm';
  /** Server query filters (soup `Query`). */
  filters?: unknown;
  /** Client predicate ids ({ and, or }). */
  clientFilters?: { and?: string[]; or?: string[] };
  searchText?: string;
  /** Sort entries (soup sort state, with optional reversed direction). */
  sort?: CrmViewSortEntry[];
  activeTab?: string;
  /** Personal views only: applied by default when opening the Customers view. */
  isDefault?: boolean;
};

const record = (value: unknown): value is Record<string, unknown> =>
  typeof value === 'object' && value !== null && !Array.isArray(value);
const optionalStrings = (value: unknown): boolean =>
  value === undefined ||
  (Array.isArray(value) && value.every((item) => typeof item === 'string'));
const isSortEntry = (item: unknown): boolean =>
  typeof item === 'string' ||
  (record(item) &&
    typeof item.id === 'string' &&
    (item.reversed === undefined || typeof item.reversed === 'boolean'));
const optionalSort = (value: unknown): boolean =>
  value === undefined || (Array.isArray(value) && value.every(isSortEntry));
/** Accept older snapshots and future fields, but never install malformed known state. */
export function isCrmViewConfig(value: unknown): value is CrmViewConfig {
  if (!record(value) || value.kind !== 'crm') return false;
  if (
    value.filters !== undefined &&
    value.filters !== null &&
    !record(value.filters)
  )
    return false;
  if (
    value.clientFilters !== undefined &&
    (!record(value.clientFilters) ||
      !optionalStrings(value.clientFilters.and) ||
      !optionalStrings(value.clientFilters.or))
  )
    return false;
  if (value.searchText !== undefined && typeof value.searchText !== 'string')
    return false;
  if (value.activeTab !== undefined && typeof value.activeTab !== 'string')
    return false;
  if (value.isDefault !== undefined && typeof value.isDefault !== 'boolean')
    return false;
  return optionalSort(value.sort);
}
