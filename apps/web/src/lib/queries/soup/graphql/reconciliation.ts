import {
  type EntityFilterPropertySort,
  MAX_RECONCILIATION_BASELINE,
} from '@app/lib/graphql-cache/protocol';
import { match } from 'ts-pattern';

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
  if (record.__typename === 'GraphqlSoupCall') {
    // Match Soup's call ordering. Only an explicit null end time permits
    // falling back to the start time.
    return match(sortMethod)
      .with('CREATED_AT', () => text('startedAt'))
      .with('UPDATED_AT', () =>
        fields.endedAt === null ? text('startedAt') : text('endedAt')
      )
      .with('VIEWED_UPDATED', () => undefined)
      .exhaustive(() => undefined);
  }
  const [created, updated] = SORT_FIELDS[record.__typename] ?? [
    'createdAt',
    'updatedAt',
  ];
  return match(sortMethod)
    .with('CREATED_AT', () => text(created))
    .with('UPDATED_AT', () => text(updated))
    .with('VIEWED_UPDATED', () =>
      // The viewer's last view, else the update key; only CRM lists index it.
      record.__typename in SORT_FIELDS && 'viewedAt' in fields
        ? (text('viewedAt') ?? text(updated))
        : undefined
    )
    .exhaustive(() => undefined);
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

const MINUTE_MS = 60_000;
const DAY_MS = 24 * 60 * MINUTE_MS;

/** A Soup record's property values, as `SoupPropertyFields` selects them. */
type SoupPropertyRecord = {
  propertyDefinitionId?: unknown;
  value?: {
    __typename?: unknown;
    dateValue?: unknown;
    dateHasTime?: unknown;
    optionIds?: unknown;
  } | null;
};

/**
 * A record's key in a property sort, as the cache computes it
 * (`predicate_index::SortKey`): a date in whole minutes, a date without a
 * time at UTC midnight read as midnight `offsetMinutes` east of UTC; an
 * option property's lowest rank. `undefined` when it has none.
 */
export function propertySortPrimary(
  record: SoupRecord,
  sort: EntityFilterPropertySort
): number | undefined {
  const properties = (record as { properties?: unknown }).properties;
  if (!Array.isArray(properties)) return;
  const property = (properties as SoupPropertyRecord[]).find(
    (item) => item?.propertyDefinitionId === sort.definitionId
  );
  const value = property?.value;
  if (!value) return;
  if (sort.kind === 'date') {
    if (typeof value.dateValue !== 'string') return;
    const instant = Date.parse(value.dateValue);
    if (!Number.isFinite(instant)) return;
    const minutes = Math.floor(instant / MINUTE_MS);
    const wholeDay =
      value.dateHasTime !== true &&
      ((instant % DAY_MS) + DAY_MS) % DAY_MS === 0;
    return wholeDay ? minutes - sort.offsetMinutes : minutes;
  }
  if (!Array.isArray(value.optionIds)) return;
  const ranks = sort.ranks
    .filter((rank) => (value.optionIds as unknown[]).includes(rank.optionId))
    .map((rank) => rank.rank);
  return ranks.length ? Math.min(...ranks) : undefined;
}

/**
 * Same-query server evidence for a property-sorted page: each row's update
 * time and key, which the cache packs as its sort key does.
 */
export function soupPropertySortBaseline(
  records: readonly SoupRecord[],
  sort: EntityFilterPropertySort
):
  | Array<{ key: string; sortTimestamp: string; sortPrimary?: number }>
  | undefined {
  const entries = new Map<
    string,
    { key: string; sortTimestamp: string; sortPrimary?: number }
  >();
  for (const record of records) {
    const sortTimestamp = soupSortTimestamp(record, 'UPDATED_AT');
    if (typeof sortTimestamp !== 'string') return undefined;
    const key = soupItemKey(record);
    const sortPrimary = propertySortPrimary(record, sort);
    entries.set(
      key,
      sortPrimary === undefined
        ? { key, sortTimestamp }
        : { key, sortTimestamp, sortPrimary }
    );
  }
  return entries.size <= MAX_RECONCILIATION_BASELINE
    ? [...entries.values()]
    : undefined;
}

/**
 * The UTC offset of `timeZone` now, in minutes east; 0 without a zone (the
 * server then reads whole days at UTC midnight), `undefined` for a zone this
 * runtime does not know.
 */
export function utcOffsetMinutes(
  timeZone: string | undefined,
  at: Date = new Date()
): number | undefined {
  if (!timeZone) return 0;
  let parts: Intl.DateTimeFormatPart[];
  try {
    parts = new Intl.DateTimeFormat('en-US', {
      timeZone,
      timeZoneName: 'longOffset',
    }).formatToParts(at);
  } catch {
    return undefined;
  }
  const name = parts.find((part) => part.type === 'timeZoneName')?.value;
  const offset = /GMT([+-])(\d{2}):(\d{2})/.exec(name ?? '');
  if (!offset) return 0;
  const minutes = Number(offset[2]) * 60 + Number(offset[3]);
  return offset[1] === '-' ? -minutes : minutes;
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

/** The server lists one CRM contact per email address, trimmed of spaces and
 * lower-cased; contacts without one never collapse. */
function contactEmailKey(record: SoupRecord): string | undefined {
  if (record.__typename !== 'GraphqlSoupCrmContact') return;
  const email = (record as { contactEmail?: unknown }).contactEmail;
  return typeof email === 'string'
    ? email.replace(/^ +| +$/g, '').toLowerCase()
    : undefined;
}

/** Materialize only reconciled survivors, preserving baseline display data if
 * a selected record is incomplete. Unrenderable new candidates are omitted.
 * Of contacts sharing an email only the first is kept: contact lists compile
 * only by latest interaction, first (`item_filter_index` `crm.rs`), so it is
 * the one the server keeps. The server drops them before its limit and the
 * index after, so a window that dropped one (`droppedDuplicates`) can be
 * short of rows the server would list. */
export function materializeReconciledSoup<Item extends SoupRecord>(
  keys: readonly string[],
  selected: readonly { recordKey: string; record: Item }[],
  baseline: readonly Item[]
): { records: Item[]; droppedDuplicates: boolean } {
  const records = new Map(
    baseline.map((record) => [soupItemKey(record), record])
  );
  for (const { recordKey, record } of selected) records.set(recordKey, record);
  const emails = new Set<string>();
  let droppedDuplicates = false;
  const materialized = [...new Set(keys)].flatMap((key) => {
    const record = records.get(key);
    if (!record) return [];
    const email = contactEmailKey(record);
    if (email !== undefined) {
      if (emails.has(email)) {
        droppedDuplicates = true;
        return [];
      }
      emails.add(email);
    }
    return [record];
  });
  return { records: materialized, droppedDuplicates };
}
