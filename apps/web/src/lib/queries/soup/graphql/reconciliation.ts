import { MAX_RECONCILIATION_BASELINE } from '@app/lib/graphql-cache/protocol';

/** What reconciliation reads of a Soup record, whichever selection it came from. */
type SoupRecord = { __typename: string; id: string };

/** Normalized identity, shared by every Soup entity variant. */
export const soupItemKey = (item: SoupRecord): string =>
  `${item.__typename}:${item.id}`;

/** A sort the local index can order a Soup list by. */
export type LocalSoupSort = 'CREATED_AT' | 'UPDATED_AT' | 'VIEWED_UPDATED';

/** The sorts the local cache can order a list by; any other reads the network only.
 * Only CRM records carry `VIEWED_UPDATED` evidence (see `soupSortTimestamp`). */
export const isLocallySortable = (
  sortMethod: string | null | undefined
): sortMethod is LocalSoupSort =>
  sortMethod === 'CREATED_AT' ||
  sortMethod === 'UPDATED_AT' ||
  sortMethod === 'VIEWED_UPDATED';

/** The server sorts contacts by interaction, not by record lifecycle times. */
const SORT_FIELDS: Readonly<Record<string, readonly [string, string]>> = {
  GraphqlSoupCrmCompany: ['createdAt', 'updatedAt'],
  GraphqlSoupCrmContact: ['firstInteraction', 'lastInteraction'],
};

/** The server's sort key of `record`, as the local index stores it. */
function soupSortTimestamp(
  record: SoupRecord,
  sortMethod: LocalSoupSort
): string | undefined {
  const fields: Record<string, unknown> = record;
  const text = (field: string) => {
    const value = fields[field];
    return typeof value === 'string' ? value : undefined;
  };
  const [created, updated] = SORT_FIELDS[record.__typename] ?? [
    'createdAt',
    'updatedAt',
  ];
  if (sortMethod === 'CREATED_AT') return text(created);
  if (sortMethod === 'UPDATED_AT') return text(updated);
  // The viewer's last view, else the update key; only CRM lists index it.
  if (!(record.__typename in SORT_FIELDS) || !('viewedAt' in fields)) return;
  return text('viewedAt') ?? text(updated);
}

/** Same-query server membership and sort evidence; filtering stays in Rust. */
export function soupReconciliationBaseline(
  records: readonly SoupRecord[],
  sortMethod: LocalSoupSort
): Array<{ key: string; sortTimestamp: string }> | undefined {
  const entries = new Map<string, { key: string; sortTimestamp: string }>();
  for (const record of records) {
    const sortTimestamp = soupSortTimestamp(record, sortMethod);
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

/** Materialize only reconciled survivors, preserving baseline display data if
 * a selected record is incomplete. Unrenderable new candidates are omitted. */
export function materializeReconciledSoup<Item extends SoupRecord>(
  keys: readonly string[],
  selected: readonly { recordKey: string; record: Item }[],
  baseline: readonly Item[]
): Item[] {
  const records = new Map(
    baseline.map((record) => [soupItemKey(record), record])
  );
  for (const { recordKey, record } of selected) records.set(recordKey, record);
  return [...new Set(keys)].flatMap((key) => {
    const record = records.get(key);
    return record ? [record] : [];
  });
}
