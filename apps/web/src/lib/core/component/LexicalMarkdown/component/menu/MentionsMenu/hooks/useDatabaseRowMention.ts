import {
  type DatabaseRowSearchHit,
  useDatabaseRowSearchSource,
} from '@queries/storage/database-row-search';
import { createLazyMemo } from '@solid-primitives/memo';
import type { Accessor } from 'solid-js';
import type { DatabaseRowMentionItem } from '../../../../utils/mentionsUtils';

type UseDatabaseRowMentionOptions = {
  searchTerm: Accessor<string>;
  enabled: Accessor<boolean>;
};

/** Map cross-database row search hits to deduplicated mention items. */
export function databaseRowMentionItems(
  rows: readonly DatabaseRowSearchHit[]
): DatabaseRowMentionItem[] {
  const seen = new Set<string>();
  const items: DatabaseRowMentionItem[] = [];
  for (const row of rows) {
    if (seen.has(row.id)) continue;
    seen.add(row.id);
    items.push({
      kind: 'databaseRow',
      id: row.id,
      data: {
        id: row.id,
        tableId: row.tableId,
        databaseId: row.databaseId,
        title: row.title || 'Untitled row',
        tableName: row.tableName,
        databaseName: row.databaseName,
        databaseAppearance: row.databaseAppearance,
        updatedAt: row.updatedAt,
      },
    });
  }
  return items;
}

/**
 * Database rows for the `@` mentions menu, backed by server cross-database row
 * search over live databases the viewer can read.
 */
export function useDatabaseRowMention(options: UseDatabaseRowMentionOptions) {
  const source = useDatabaseRowSearchSource(
    options.searchTerm,
    options.enabled,
    { limit: 15, debounceMs: 150 }
  );

  const rows = createLazyMemo((): DatabaseRowMentionItem[] => {
    if (!options.enabled()) return [];
    return databaseRowMentionItems(source.rows());
  });

  return {
    rows,
    isLoading: source.isLoading,
    error: source.error,
    retry: source.retry,
  };
}
