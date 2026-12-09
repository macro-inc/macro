import { createProjectedValue } from '@app/lib/queries/soup/create-keyed-projection';
import { type Accessor, createMemo } from 'solid-js';

type SearchRows<T> = {
  /** One key per result, in order: the list a virtualizer keys its rows by. */
  keys: Accessor<string[]>;
  /** The current result for a key, undefined once it leaves the results. */
  item: (key: string) => T | undefined;
};

const sameKeys = (previous: string[], next: string[]) =>
  previous.length === next.length &&
  previous.every((key, index) => key === next[index]);

/**
 * Name results keyed by result key. Every keystroke answers new item objects,
 * and a list keyed by reference mounts each row, with its icon and that
 * icon's queries, again; a list of these keys keeps the row of a result that
 * stays. A key repeated in one list gets its own row per occurrence.
 */
export function createSearchRows<T>(
  items: Accessor<readonly T[]>,
  itemKey: (item: T) => string
): SearchRows<T> {
  const entries = createMemo(() => {
    const seen = new Map<string, number>();
    return items().map((item): [string, T] => {
      const key = itemKey(item);
      const occurrence = seen.get(key) ?? 0;
      seen.set(key, occurrence + 1);
      return [occurrence === 0 ? key : `${key}\u0000${occurrence}`, item];
    });
  });
  const keys = createMemo(() => entries().map(([key]) => key), undefined, {
    equals: sameKeys,
  });
  const byKey = createMemo(
    (): Record<string, T> => Object.fromEntries(entries())
  );
  return {
    keys,
    item: (key) => {
      const current = byKey();
      return Object.hasOwn(current, key) ? current[key] : undefined;
    },
  };
}

/**
 * One mounted row's result, kept as the same object while its fields update
 * in place, so what the row renders follows changes without mounting again.
 * Only mounted rows pay for it, not every result.
 */
export function createSearchRowItem<T>(item: Accessor<T>): Accessor<T> {
  return createProjectedValue(item, (current) => current);
}
