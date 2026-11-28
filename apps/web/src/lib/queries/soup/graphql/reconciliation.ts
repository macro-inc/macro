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
export const updatedAtMicros = (record: SoupRecord): number =>
  'updatedAt' in record && typeof record.updatedAt === 'string'
    ? instantMicros(record.updatedAt)
    : Number.NaN;

/**
 * Picks between the cache's copy of a record and a direct read's. `pending`
 * says a write still in flight shaped the cache's copy.
 */
export type DirectRecordChoice<Item> = (
  cached: Item,
  server: Item,
  pending?: boolean
) => Item;

/**
 * Fields the cache keeps apart from a record's time: the notification edges
 * it evaluates, and the appearance and visibility it writes locally (the
 * `*-cache-write.graphql` entrypoints). The record's time says nothing about
 * them, so a newer server copy does not outrank the cache's.
 */
const CACHE_KEPT_FIELDS: ReadonlySet<string> = new Set([
  'unreadNotifications',
  'unreadMentions',
  'appearance',
  'hidden',
]);

/**
 * Times that only move forward, whichever copy saw the later one: a view
 * written here, or one on another device that the server's copy carries.
 */
const LATEST_TIME_FIELDS: ReadonlySet<string> = new Set(['viewedAt']);

const timeMicros = (value: unknown): number =>
  typeof value === 'string' ? instantMicros(value) : Number.NaN;

/** The later of two times; a missing or unreadable one never wins. */
function laterTime(cached: unknown, server: unknown): unknown {
  const cachedAt = timeMicros(cached);
  const serverAt = timeMicros(server);
  if (Number.isNaN(serverAt)) return cached;
  return !(cachedAt >= serverAt) ? server : cached;
}

/**
 * The cache's copy, with the server's later `LATEST_TIME_FIELDS`: the cache
 * wrote its own fields, but a view on another device reaches only the server.
 */
function withLaterTimes<Item extends SoupRecord>(
  cached: Item,
  server: Item
): Item {
  const current = unwrap(cached) as Item & Record<string, unknown>;
  const later: Record<string, unknown> = {};
  for (const field of LATEST_TIME_FIELDS) {
    const value = (server as Record<string, unknown>)[field];
    if (laterTime(current[field], value) !== current[field])
      later[field] = value;
  }
  return Object.keys(later).length ? { ...current, ...later } : cached;
}

/**
 * The choice for the records of one direct read, whose pages bypassed the
 * cache and never reached it. The cache's copy wins unless the server's is
 * strictly newer: on a tie, or a record without a time, it carries local
 * edits the server's lacks, and so does a copy a pending write shaped, which
 * that write's settlement replaces. Whichever copy wins shows the later of
 * the two views. A newer server copy shows its record fields and the cache's
 * copy of the fields it keeps itself (`CACHE_KEPT_FIELDS`). Any other field
 * the cache changed while the record's time stayed put is its own write too,
 * and shows, even once a later write puts back the first value; a change that
 * moved the time came from an older server copy (a lagging replica, an older
 * replacement cache) and does not. Cache rows update in place, so the first
 * copy at each time is kept as a clone.
 */
export function createDirectRecordChoice<
  Item extends SoupRecord,
>(): DirectRecordChoice<Item> {
  const copiesAtTime = new Map<
    string,
    { first: Item; written: Set<keyof Item & string> }
  >();
  return (cached, server, pending = false) => {
    const current = unwrap(cached);
    // A pending write's copy is not one to compare later copies against.
    if (pending || !(updatedAtMicros(server) > updatedAtMicros(current)))
      return withLaterTimes(cached, server);
    const key = soupItemKey(current);
    let atTime = copiesAtTime.get(key);
    if (
      atTime === undefined ||
      updatedAtMicros(atTime.first) !== updatedAtMicros(current)
    ) {
      atTime = { first: structuredClone(current), written: new Set() };
      copiesAtTime.set(key, atTime);
    }
    for (const field of Object.keys(current) as (keyof Item & string)[])
      if (!deepEqual(current[field], atTime.first[field]))
        atTime.written.add(field);
    let chosen = server;
    for (const field of Object.keys(current) as (keyof Item & string)[]) {
      if (LATEST_TIME_FIELDS.has(field)) {
        const later = laterTime(current[field], server[field]);
        if (later === server[field]) continue;
        if (chosen === server) chosen = { ...server };
        chosen[field] = current[field];
        continue;
      }
      const cacheWrote =
        CACHE_KEPT_FIELDS.has(field) || atTime.written.has(field);
      if (!cacheWrote || deepEqual(current[field], server[field])) continue;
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
  selected: readonly {
    recordKey: string;
    record: Item;
    identity?: { pending: boolean };
  }[],
  baseline: readonly Item[],
  choose: DirectRecordChoice<Item> = (record) => record
): Item[] {
  const records = new Map(
    baseline.map((record) => [soupItemKey(record), record])
  );
  for (const row of selected) {
    const { recordKey, record } = row;
    const server = records.get(recordKey);
    // Unwrapped: the caller rereads the rows whenever the cache answers, and
    // a tracked read would hold a signal per row.
    const pending = server ? unwrap(row).identity?.pending : undefined;
    records.set(recordKey, server ? choose(record, server, pending) : record);
  }
  return [...new Set(keys)].flatMap((key) => {
    const record = records.get(key);
    return record ? [record] : [];
  });
}
