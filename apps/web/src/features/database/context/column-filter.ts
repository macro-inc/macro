import { type Accessor, createContext, useContext } from 'solid-js';
import type { FilterGroup } from '../../../lib/core/database-sql/generated/types';
import type { DatabaseViewColumn } from '../core/database-view';

/** The view's filter as a column header reads and changes it. */
export type ColumnFilter = {
  /** Whether the viewer may change the view's filter. */
  enabled: Accessor<boolean>;
  columns: Accessor<DatabaseViewColumn[]>;
  filter: Accessor<FilterGroup | null | undefined>;
  change: (filter: FilterGroup | null) => void;
};

export const ColumnFilterContext = createContext<ColumnFilter>();

/** Present where the host offers filtering from column headers. */
export function useColumnFilter(): ColumnFilter | undefined {
  return useContext(ColumnFilterContext);
}
