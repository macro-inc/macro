import { createKeyedProjection } from '@app/lib/queries/soup/create-keyed-projection';
import { type Accessor, createMemo } from 'solid-js';

type KeyedRow<T> = { key: string; item: T };

/**
 * Name results with stable row identity by result key. Every keystroke ranks
 * new item objects, and a list keyed by reference mounts each row, with its
 * icon and that icon's queries, again; here a row that stays in the results
 * keeps its object, and changed fields update in place. A key repeated in one
 * list gets its own row per occurrence.
 */
export function createSearchRowStore<T>(
  items: Accessor<readonly T[]>,
  itemKey: (item: T) => string
): Accessor<T[]> {
  const keyed = createMemo(() => {
    const seen = new Map<string, number>();
    return items().map((item): KeyedRow<T> => {
      const key = itemKey(item);
      const occurrence = seen.get(key) ?? 0;
      seen.set(key, occurrence + 1);
      return {
        key: occurrence === 0 ? key : `${key}\u0000${occurrence}`,
        item,
      };
    });
  });
  return createKeyedProjection(
    keyed,
    (row) => row.key,
    (row) => row.item
  );
}
