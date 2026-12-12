import {
  entityPropertyRefKey,
  registerEntityPropertySoupReader,
} from '@queries/soup/graphql/entity-property-revalidation';
import { debounce } from '@solid-primitives/scheduled';
import {
  type Accessor,
  createEffect,
  createMemo,
  on,
  onCleanup,
  untrack,
} from 'solid-js';
import type { DatabaseViewColumn } from '../../database/core/database-view';
import type { DatabaseRow } from '../../database/core/table';

const ENTITY_PROPERTY_SYNC_DEBOUNCE_MS = 300;

/**
 * Computes the set of normalized Soup entity keys referenced by the source
 * columns of any entity-property columns currently shown on the loaded page.
 */
export function visibleReferencedEntityKeys(
  columns: readonly DatabaseViewColumn[],
  rows: readonly DatabaseRow[]
): Set<string> {
  const sourceColumnIds = new Set<string>();
  for (const column of columns) {
    if (column.entityProperty) {
      sourceColumnIds.add(column.entityProperty.sourceColumnId);
    }
  }
  if (sourceColumnIds.size === 0) return new Set();

  const sourceColumns = columns.filter(
    (column) =>
      sourceColumnIds.has(column.id) &&
      column.dataType === 'ENTITY' &&
      !column.relation &&
      column.specificEntityType != null
  );
  if (sourceColumns.length === 0) return new Set();

  const keys = new Set<string>();
  for (const row of rows) {
    for (const column of sourceColumns) {
      const value = row.cells[column.id];
      if (typeof value !== 'string' || !value || !column.specificEntityType) {
        continue;
      }
      const key = entityPropertyRefKey(column.specificEntityType, value);
      if (key) keys.add(key);
    }
  }
  return keys;
}

/**
 * Watches live `soupUpdates` and same-tab entity property mutations while the
 * active table has at least one entity-property column, triggering a debounced
 * background refresh whenever a visible referenced entity changes, is deleted,
 * or loses access.
 */
export function useEntityPropertySync(args: {
  columns: Accessor<readonly DatabaseViewColumn[]>;
  rows: Accessor<readonly DatabaseRow[]>;
  onRefresh: () => void;
  debounceMs?: number;
}): void {
  const hasEntityPropertyColumns = createMemo(() =>
    args.columns().some((column) => !!column.entityProperty)
  );
  const scheduleRefresh = debounce(
    args.onRefresh,
    args.debounceMs ?? ENTITY_PROPERTY_SYNC_DEBOUNCE_MS
  );
  onCleanup(() => scheduleRefresh.clear());

  createEffect(
    on(hasEntityPropertyColumns, (active) => {
      if (!active) return;
      const unsubscribe = registerEntityPropertySoupReader((changedKeys) => {
        const referenced = visibleReferencedEntityKeys(
          untrack(args.columns),
          untrack(args.rows)
        );
        for (const key of changedKeys) {
          if (referenced.has(key)) {
            scheduleRefresh();
            return;
          }
        }
      });
      onCleanup(unsubscribe);
    })
  );
}
