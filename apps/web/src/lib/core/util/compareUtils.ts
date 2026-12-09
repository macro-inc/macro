export function setEquals<T>(a: ReadonlySet<T>, b: ReadonlySet<T>): boolean {
  if (a.size !== b.size) return false;
  for (const item of a.values()) {
    if (!b.has(item)) return false;
  }
  return true;
}

export function arrayEquals<T>(a: readonly T[], b: readonly T[]): boolean;
export function arrayEquals<T>(a: ArrayLike<T>, b: ArrayLike<T>): boolean;
export function arrayEquals(
  a: ArrayLike<unknown>,
  b: ArrayLike<unknown>
): boolean {
  if (a.length !== b.length) return false;
  for (let i = 0; i < a.length; i++) {
    if (a[i] !== b[i]) return false;
  }
  return true;
}

function _mergeByKey<T extends Record<string, any>, K extends keyof T>(
  key: K,
  ...lists: T[][]
): T[] {
  const map = new Map<T[K], T>();
  for (const list of lists) {
    for (const item of list) {
      const id = item[key];
      if (!map.has(id)) map.set(id, item);
    }
  }
  return Array.from(map.values());
}

function _mapFromListsByKey<T extends Record<string, any>>(
  extractor: (item: T) => string,
  ...lists: T[][]
): Map<string, T> {
  const map = new Map<string, T>();
  for (const list of lists) {
    for (const item of list) {
      const id = extractor(item);
      if (!map.has(id)) map.set(id, item);
    }
  }
  return map;
}

/** First-occurrence-wins dedup by a string key, preserving input order. */
export function uniqueByKey<T>(
  items: readonly T[],
  keyOf: (item: T) => string
): T[] {
  const map = new Map<string, T>();
  for (const item of items) {
    const key = keyOf(item);
    if (!map.has(key)) map.set(key, item);
  }
  return [...map.values()];
}

function _uniqueByKeySorted<T>(
  items: readonly T[],
  keyOf: (item: T) => string
): T[] {
  return uniqueByKey(items, keyOf).toSorted((a, b) =>
    keyOf(a).localeCompare(keyOf(b))
  );
}

// Dates, Maps and Sets keep their values out of their own keys.
const hasHiddenValue = (value: unknown) =>
  value instanceof Date || value instanceof Map || value instanceof Set;

function hiddenValuesEqual(a: unknown, b: unknown): boolean {
  if (a instanceof Date && b instanceof Date) {
    return a.getTime() === b.getTime();
  }
  if (a instanceof Set && b instanceof Set) return setEquals(a, b);
  if (!(a instanceof Map && b instanceof Map) || a.size !== b.size) {
    return false;
  }
  for (const [key, value] of a) {
    if (!b.has(key) || !deepEqual(value, b.get(key))) return false;
  }
  return true;
}

/**
 * Deep equality check for two values.
 * Handles primitives, dates, maps, sets, arrays, objects, null, and undefined.
 * Set members compare by identity.
 * Arrays are compared by value (order matters).
 */
export function deepEqual(a: unknown, b: unknown): boolean {
  // Same reference or both primitives with same value
  if (a === b) return true;

  // Handle null/undefined
  if (a == null || b == null) return a === b;

  // Different types
  if (typeof a !== typeof b) return false;

  // Compare the instants dates hold, and map and set contents.
  if (hasHiddenValue(a) || hasHiddenValue(b)) return hiddenValuesEqual(a, b);

  // Arrays
  if (Array.isArray(a) && Array.isArray(b)) {
    if (a.length !== b.length) return false;
    return a.every((val, i) => deepEqual(val, b[i]));
  }

  // One is array, one is not
  if (Array.isArray(a) !== Array.isArray(b)) return false;

  // Objects
  if (typeof a === 'object' && typeof b === 'object') {
    const aKeys = Object.keys(a as object);
    const bKeys = Object.keys(b as object);

    // Get all unique keys from both objects
    const allKeys = new Set([...aKeys, ...bKeys]);

    for (const key of allKeys) {
      const aVal = (a as Record<string, unknown>)[key];
      const bVal = (b as Record<string, unknown>)[key];

      // Treat undefined and missing keys as equivalent
      if (aVal === undefined && bVal === undefined) continue;

      if (!deepEqual(aVal, bVal)) return false;
    }

    return true;
  }

  // Primitives that aren't equal (already handled by ===)
  return false;
}

/**
 * Keep the previous object for each item whose ID and value are unchanged,
 * and the previous list when no item changed. Lists rebuilt from several
 * sources often hold equal copies of the same records; keeping the objects
 * lets readers that compare by identity skip unchanged items.
 */
export function keepEqualItems<T extends { id: string }>(
  previous: readonly T[],
  next: readonly T[]
): readonly T[] {
  if (previous === next) return previous;
  const previousById = new Map(previous.map((item) => [item.id, item]));
  const items = next.map((item) => {
    const kept = previousById.get(item.id);
    return kept !== undefined && deepEqual(kept, item) ? kept : item;
  });
  return arrayEquals(items, previous) ? previous : items;
}
