import { type Accessor, createSignal } from 'solid-js';

export type SortConfig<T, TId extends string = string> = {
  id: TId;
  fn: (a: T, b: T) => number;
  desc?: boolean;
  /** True when the comparator output is negated relative to its natural order. */
  reversed?: boolean;
  /**
   * The reversed comparator, for a sort that keeps part of its order when
   * reversed (unnamed rows last, ties newest first); otherwise `fn` negated.
   */
  reversedFn?: (a: T, b: T) => number;
};

/**
 * A sort entry as stored in preferences or saved views. Plain ID strings from
 * earlier versions load in their natural order; objects preserve direction.
 */
export type SavedSortEntry<TId extends string = string> =
  | TId
  | { id: TId; reversed?: boolean };

/** Sort state return type with strongly typed IDs */
type SortState<T, TId extends string = string> = {
  /** Currently active sort configs (ordered by priority) */
  active: Accessor<SortConfig<T, TId>[]>;
  isActive: (id: TId) => boolean;
  /** Toggle a sort on/off */
  toggle: (id: TId, value?: boolean) => void;
  /** Set multiple sorts (in priority order); plain IDs reset reversed state, objects preserve direction. */
  setAll: (entries: readonly SavedSortEntry<TId>[]) => void;
  /** Snapshot active sorts for preferences and saved views, keeping reversed direction. */
  serialize: () => SavedSortEntry<TId>[];
  /** Negate the comparator for an active sort. No-op if not active. */
  flip: (id: TId) => void;
  clear: () => void;
  /** Available sort configs */
  available: Record<TId, SortConfig<T>>;
};

type SortItem<TConfigs> =
  TConfigs[keyof TConfigs] extends SortConfig<infer T> ? T : never;

export const createSortState = <
  TConfigs extends Record<string, SortConfig<never>>,
>(
  configs: TConfigs & Record<keyof TConfigs, SortConfig<SortItem<TConfigs>>>,
  initialSort?: readonly SavedSortEntry<keyof TConfigs & string>[]
): SortState<SortItem<TConfigs>, keyof TConfigs & string> => {
  type T = SortItem<TConfigs>;
  type TId = keyof TConfigs & string;
  type Entry = { id: TId; reversed: boolean };

  const hasConfig = (id: string): id is TId => Object.hasOwn(configs, id);

  const parseEntries = (
    input: readonly SavedSortEntry<TId>[] | undefined
  ): Entry[] => {
    if (!Array.isArray(input)) return [];
    const parsed: Entry[] = [];
    const seen = new Set<TId>();
    for (const item of input) {
      let id: string | undefined;
      let reversed = false;
      if (typeof item === 'string') {
        id = item;
      } else if (
        typeof item === 'object' &&
        item !== null &&
        typeof item.id === 'string'
      ) {
        id = item.id;
        reversed = item.reversed === true;
      }
      if (id !== undefined && hasConfig(id) && !seen.has(id)) {
        seen.add(id);
        parsed.push({ id, reversed });
      }
    }
    return parsed;
  };

  const [entries, setEntries] = createSignal<Entry[]>(
    parseEntries(initialSort)
  );

  const buildConfig = (entry: Entry): SortConfig<T, TId> => {
    const base = configs[entry.id];
    if (!entry.reversed) return base;
    return {
      ...base,
      fn: base.reversedFn ?? ((a, b) => -base.fn(a, b)),
      reversed: true,
    };
  };

  const active = () => entries().map(buildConfig);

  const isActive = (id: TId): boolean => entries().some((e) => e.id === id);

  const add = (id: TId) => {
    if (!hasConfig(id) || isActive(id)) return;
    setEntries((prev) => [...prev, { id, reversed: false }]);
  };

  const remove = (id: TId) => {
    if (!hasConfig(id) || !isActive(id)) return;
    setEntries((prev) => prev.filter((e) => e.id !== id));
  };

  const toggle = (id: TId, value?: boolean) => {
    if (value === true) {
      add(id);
    } else if (value === false) {
      remove(id);
    } else if (isActive(id)) {
      remove(id);
    } else {
      add(id);
    }
  };

  const setAll = (next: readonly SavedSortEntry<TId>[]) => {
    const parsed = parseEntries(next);
    setEntries((prev) =>
      prev.length === parsed.length &&
      prev.every(
        (entry, index) =>
          entry.id === parsed[index].id &&
          entry.reversed === parsed[index].reversed
      )
        ? prev
        : parsed
    );
  };

  const serialize = (): SavedSortEntry<TId>[] =>
    entries().map((e) => (e.reversed ? { id: e.id, reversed: true } : e.id));

  const flip = (id: TId) => {
    setEntries((prev) =>
      prev.map((e) => (e.id === id ? { ...e, reversed: !e.reversed } : e))
    );
  };

  const clear = () => setEntries([]);

  return {
    active,
    isActive,
    toggle,
    setAll,
    serialize,
    flip,
    clear,
    available: configs,
  };
};
