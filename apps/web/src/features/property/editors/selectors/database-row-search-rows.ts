import { keepUnchangedRows } from '@core/context/quickAccess/unchanged-rows';
import { debouncedDependent } from '@core/util/debounce';
import { useDatabaseRowSearchSource } from '@queries/storage/database-row-search';
import type { EntityType } from '@service-properties/generated/schemas/entityType';
import { type Accessor, createMemo } from 'solid-js';
import {
  allowsEntityType,
  type CombinedEntity,
  databaseRowToEntity,
} from './entityUtils';

const SERVER_SEARCH_DEBOUNCE_MS = 250;

/**
 * Database rows come from server-backed search rather than Quick Access.
 * A dedicated `DATABASE_ROW` picker lists recent rows immediately on open and
 * filters on typed search; generic untyped entity pickers include database rows
 * once the user types a search term, mirroring CRM company/contact search.
 */
export function createDatabaseRowSearchRows(
  specificEntityType: Accessor<EntityType | EntityType[] | null | undefined>,
  search: Accessor<string>
) {
  const dedicated = () => specificEntityType() === 'DATABASE_ROW';
  const allowed = () => allowsEntityType(specificEntityType(), 'DATABASE_ROW');
  const typed = () => (allowed() ? search().trim() : '');
  const settledSearch = debouncedDependent(typed, SERVER_SEARCH_DEBOUNCE_MS);
  const query = () =>
    dedicated() && typed().length === 0 ? '' : settledSearch();
  const enabled = () =>
    allowed() &&
    (dedicated() || (typed().length > 0 && settledSearch().length > 0));

  const source = useDatabaseRowSearchSource(query, enabled, { debounceMs: 0 });

  const pending = () => {
    if (!allowed()) return false;
    if (dedicated()) {
      return (
        (typed().length > 0 && typed() !== settledSearch()) ||
        source.isLoading()
      );
    }
    return (
      typed().length > 0 && (typed() !== settledSearch() || source.isLoading())
    );
  };

  const entities = createMemo((previous: CombinedEntity[]) => {
    if (!enabled()) return [];
    const rows = source.rows().map(databaseRowToEntity);
    return keepUnchangedRows(previous, rows);
  }, []);

  return { dedicated, enabled, pending, entities, source };
}
