import { MAX_RECONCILIATION_BASELINE } from '@app/lib/graphql-cache/protocol';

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

const updatedAtMs = (record: SoupRecord): number =>
  'updatedAt' in record && typeof record.updatedAt === 'string'
    ? Date.parse(record.updatedAt)
    : Number.NaN;

/**
 * The cached record, unless the server's copy is strictly newer. For pages
 * that bypassed the cache, whose records never reached it: the cache's copy
 * can be older, and on a tie or a record without a time it carries local
 * edits the server's lacks.
 */
export function newerSoupRecord<Item extends SoupRecord>(
  cached: Item,
  server: Item
): Item {
  return updatedAtMs(server) > updatedAtMs(cached) ? server : cached;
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
