import { soupItemKey } from './reconciliation';

/** Bridge an email restore between list sources without undoing a completed
 * membership decision. Keep the base order and insert only missing restored
 * emails, before their next surviving neighbour in the other source. */
export function withRestoredEmailRows<
  T extends { __typename: string; id: string },
>(
  base: T[],
  other: readonly T[],
  restored: ReadonlySet<string>,
  evaluated?: ReadonlySet<string>
): T[] {
  if (restored.size === 0) return base;
  const keys = new Set(base.map(soupItemKey));
  const before = new Map<string, T[]>();
  let pending: T[] = [];
  for (const record of other) {
    const key = soupItemKey(record);
    if (keys.has(key)) {
      if (pending.length) before.set(key, pending);
      pending = [];
    } else if (
      record.__typename === 'GraphqlSoupEmailThread' &&
      restored.has(key) &&
      !evaluated?.has(key)
    )
      pending.push(record);
  }
  if (before.size === 0 && pending.length === 0) return base;
  return [
    ...base.flatMap((record) => [
      ...(before.get(soupItemKey(record)) ?? []),
      record,
    ]),
    ...pending,
  ];
}
