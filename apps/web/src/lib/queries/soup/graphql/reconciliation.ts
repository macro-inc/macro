import { MAX_RECONCILIATION_BASELINE } from '@app/lib/graphql-cache/protocol';
import { deepEqual } from '@core/util/compareUtils';
import { unwrap } from 'solid-js/store';
import { instantMicros } from '../../channel/directory-core';

/** What reconciliation reads of a Soup record, whichever selection it came from. */
type SoupRecord = { __typename: string; id: string };

/** Normalized identity, shared by every Soup entity variant. */
export const soupItemKey = (item: SoupRecord): string =>
  `${item.__typename}:${item.id}`;

/** The sorts the local cache can order a list by; any other reads the network only. */
export const isLocallySortable = (
  sortMethod: string | null | undefined
): sortMethod is 'CREATED_AT' | 'UPDATED_AT' =>
  sortMethod === 'CREATED_AT' || sortMethod === 'UPDATED_AT';

/** Same-query server membership and sort evidence; filtering stays in Rust. */
export function soupReconciliationBaseline(
  records: readonly SoupRecord[],
  sortMethod: 'CREATED_AT' | 'UPDATED_AT'
): Array<{ key: string; sortTimestamp: string }> | undefined {
  const entries = new Map<string, { key: string; sortTimestamp: string }>();
  for (const record of records) {
    const sortTimestamp =
      sortMethod === 'CREATED_AT'
        ? 'createdAt' in record && record.createdAt
        : 'updatedAt' in record && record.updatedAt;
    // Do not silently drop baseline rows whose sort evidence is unavailable.
    if (typeof sortTimestamp !== 'string') return undefined;
    const key = soupItemKey(record);
    entries.set(key, { key, sortTimestamp });
  }
  return entries.size <= MAX_RECONCILIATION_BASELINE
    ? [...entries.values()]
    : undefined;
}

/** Rows discovered by server pagination after an overlay was computed. Do not
 * re-add covered baseline rows (including confirmed non-matches), or duplicate
 * local candidates that pagination now also returns. */
export function unreconciledServerRecords<Item extends SoupRecord>(
  records: readonly Item[],
  baselineKeys: ReadonlySet<string>,
  displayedKeys: ReadonlySet<string>
): Item[] {
  const seen = new Set([...baselineKeys, ...displayedKeys]);
  return records.filter((record) => {
    const key = soupItemKey(record);
    if (seen.has(key)) return false;
    seen.add(key);
    return true;
  });
}

// The server sends microseconds; two writes in one millisecond still order.
const updatedAtMicros = (record: SoupRecord): number =>
  'updatedAt' in record && typeof record.updatedAt === 'string'
    ? instantMicros(record.updatedAt)
    : Number.NaN;

/** Picks between the cache's copy of a record and a direct read's. */
export type DirectRecordChoice<Item> = (cached: Item, server: Item) => Item;

/**
 * The choice for the records of one direct read, whose pages bypassed the
 * cache and never reached it. The cache's copy wins unless the server's is
 * strictly newer: on a tie, or a record without a time, it carries local
 * edits the server's lacks. The cache also changes fields without advancing
 * the record's time (an unread edge it writes itself), so every field that
 * changed in the cache's copy since it first answered for the record shows
 * over the server's. A copy older than that first answer (a replacement owner
 * with an older cache) starts over from itself. Cache rows update in place,
 * so the first answer is kept as a copy.
 */
export function createDirectRecordChoice<
  Item extends SoupRecord,
>(): DirectRecordChoice<Item> {
  const firstAnswers = new Map<string, Item>();
  return (cached, server) => {
    const current = unwrap(cached);
    if (!(updatedAtMicros(server) > updatedAtMicros(current))) return cached;
    const key = soupItemKey(current);
    const first = firstAnswers.get(key);
    if (!first || updatedAtMicros(current) < updatedAtMicros(first)) {
      firstAnswers.set(key, structuredClone(current));
      return server;
    }
    let chosen = server;
    for (const field of Object.keys(current) as (keyof Item & string)[]) {
      if (deepEqual(current[field], first[field])) continue;
      if (chosen === server) chosen = { ...server };
      chosen[field] = current[field];
    }
    return chosen;
  };
}

/** Materialize only reconciled survivors, preserving baseline display data if
 * a selected record is incomplete. Unrenderable new candidates are omitted.
 * A selected record replaces the baseline's unless `choose` picks otherwise. */
export function materializeReconciledSoup<Item extends SoupRecord>(
  keys: readonly string[],
  selected: readonly { recordKey: string; record: Item }[],
  baseline: readonly Item[],
  choose: (selected: Item, baseline: Item) => Item = (record) => record
): Item[] {
  const records = new Map(
    baseline.map((record) => [soupItemKey(record), record])
  );
  for (const { recordKey, record } of selected) {
    const server = records.get(recordKey);
    records.set(recordKey, server ? choose(record, server) : record);
  }
  return [...new Set(keys)].flatMap((key) => {
    const record = records.get(key);
    return record ? [record] : [];
  });
}
