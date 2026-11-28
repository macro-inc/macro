/**
 * Rows the viewer's notified and touched feeds show before the server lists
 * them: an entity a new notification is about, or one the viewer just created.
 *
 * Both feeds are server-sorted and the local cache cannot order them, so a
 * write never adds a row to them. Rather than refetching every mounted feed,
 * the entity is read once by id (from the device cache when it holds the row,
 * else one bounded by-id Soup read) and put at the top of each mounted feed
 * that does not hold it, as REST inserts into its first page. The row's
 * order time is the floor its writer raised (`notified-floor.ts`,
 * `own-touch.ts`); it settles on the server's stamp once a page lists it.
 */

import { readRecordsByKeys, selectRecords } from '@graphql-cache/index';
import { Telemetry } from '@macro-inc/observability';
import {
  SoupDocument,
  type SoupItemFieldsFragment,
  SoupItemFieldsFragmentDoc,
  type SoupQuery,
  type SoupQueryVariables,
} from '@service-storage/graphql/generated/graphql';
import {
  getGraphqlSoupCacheHost,
  getGraphqlSoupClient,
} from '@service-storage/graphql-soup';
import { createSignal } from 'solid-js';
import { match } from 'ts-pattern';
import type { SoupEntityTag } from '../normalized-cache/types';
import { graphqlSoupFeedsMissing } from './active-queries';
import {
  buildGraphqlEntitySoupInput,
  type SoupEntityRef,
  soupEntityRefKey,
} from './entity-input';

/** The server-sorted feeds a row can be inserted into. */
export type SoupFeedSort = 'notified_at' | 'touched_by_me';

type FeedInsert = {
  key: string;
  feed: SoupFeedSort;
  record: SoupItemFieldsFragment;
  insertedAt: number;
};

// A feed lists an inserted row once its next page does; the insert is only
// a bridge until then. Bound what a long session keeps.
const MAX_INSERTS = 50;
const RETAIN_MS = 5 * 60 * 1000;

const [inserts, setInserts] = createSignal<readonly FeedInsert[]>([]);
const inFlight = new Map<string, Promise<void>>();

/** The rows inserted into `feed`, newest first. */
export function feedInsertRecords(
  feed: SoupFeedSort
): readonly SoupItemFieldsFragment[] {
  return inserts()
    .filter((insert) => insert.feed === feed)
    .map((insert) => insert.record);
}

function addInsert(
  feed: SoupFeedSort,
  key: string,
  record: SoupItemFieldsFragment
): void {
  const now = Date.now();
  setInserts((current) => [
    { key, feed, record, insertedAt: now },
    ...current
      .filter(
        (insert) =>
          !(insert.key === key && insert.feed === feed) &&
          now - insert.insertedAt < RETAIN_MS
      )
      .slice(0, MAX_INSERTS - 1),
  ]);
}

function heldInsert(
  feed: SoupFeedSort,
  key: string
): SoupItemFieldsFragment | undefined {
  const now = Date.now();
  return inserts().find(
    (insert) =>
      insert.key === key &&
      insert.feed === feed &&
      now - insert.insertedAt < RETAIN_MS
  )?.record;
}

function entityType(
  tag: SoupEntityTag
): SoupEntityRef['entityType'] | undefined {
  return (
    match(tag)
      .with('document', () => 'DOCUMENT' as const)
      .with('chat', () => 'CHAT' as const)
      .with('project', () => 'PROJECT' as const)
      .with('emailThread', () => 'THREAD' as const)
      .with('channel', () => 'CHANNEL' as const)
      .with('call', () => 'CALL_RECORD' as const)
      .with('calendarEvent', () => 'CALENDAR_EVENT' as const)
      // Channel threads, agent sessions and foreign entities have no by-id
      // Soup input; their feeds list them on the next page as before.
      .otherwise(() => undefined)
  );
}

async function readEntity(
  type: SoupEntityRef['entityType'],
  entityId: string,
  key: string
): Promise<{
  record: SoupItemFieldsFragment | undefined;
  source: 'cache' | 'network' | 'none';
}> {
  const host = getGraphqlSoupCacheHost();
  if (host) {
    try {
      const { records } = await readRecordsByKeys<SoupItemFieldsFragment>(
        host,
        selectRecords(SoupItemFieldsFragmentDoc),
        [key]
      );
      if (records[0]) return { record: records[0].record, source: 'cache' };
    } catch {
      // An incomplete cached row reads from the network below.
    }
  }
  const input = buildGraphqlEntitySoupInput(type, entityId);
  if (!input) return { record: undefined, source: 'none' };
  const result = await getGraphqlSoupClient()
    .query<SoupQuery, SoupQueryVariables>(
      SoupDocument,
      { input },
      { requestPolicy: 'network-only' }
    )
    .toPromise();
  if (result.error) throw result.error;
  const record = result.data?.user.soup.items.find(
    (item) => `${item.__typename}:${item.id}` === key
  );
  return { record, source: 'network' };
}

/**
 * Put the entity at the top of every mounted `feed` list that does not hold
 * it yet. Reads nothing when no such list is mounted, and reads the entity
 * once however many lists miss it.
 */
export async function insertIntoMissingSoupFeeds(
  tag: SoupEntityTag,
  entityId: string,
  feed: SoupFeedSort
): Promise<void> {
  const type = entityType(tag);
  const key = type && soupEntityRefKey({ entityType: type, entityId });
  if (!type || !key || graphqlSoupFeedsMissing(feed, key) === 0) return;

  const held = heldInsert(feed, key);
  if (held) {
    addInsert(feed, key, held);
    return;
  }
  const flight = `${feed}|${key}`;
  const pending = inFlight.get(flight);
  if (pending) return pending;
  const read = Telemetry.span('soup.feed_insert', async (span) => {
    span.setAttr('soup.feed', feed);
    span.setAttr('soup.entity_type', type);
    span.setAttr('soup.entity_id', entityId);
    const { record, source } = await readEntity(type, entityId, key);
    span.setAttr('soup.read_source', source);
    span.setAttr('soup.found', Boolean(record));
    if (record) addInsert(feed, key, record);
  }).finally(() => inFlight.delete(flight));
  inFlight.set(flight, read);
  return read;
}

/** Test-only: forget every inserted row. */
export function clearSoupFeedInserts(): void {
  setInserts([]);
  inFlight.clear();
}
