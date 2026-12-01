/**
 * Rows the viewer's notified and touched feeds show before the server lists
 * them: an entity a new notification is about, or one the viewer just created.
 *
 * Both feeds are server-sorted and the local cache cannot order them, so a
 * write never adds a row to them. Rather than refetching every mounted feed,
 * the entity is read once by id into the device cache (or found there), and
 * each mounted feed that did not hold it then shows it at the top, as REST
 * inserts into its first page. The row's order time is the floor its writer
 * raised (`notified-floor.ts`, `own-touch.ts`); it settles on the server's
 * stamp once a page lists it.
 *
 * An insert keeps no copy of the row: each feed reads it through the cache,
 * evaluated against the feed's own filters (`feed-insert-rows.ts`), so a
 * rename shows, and a row that was deleted, marked done or no longer matches
 * the feed goes away and stays away. Without a cache host nothing is
 * inserted, because nothing could show the row.
 *
 * A list takes an insert only when it could show the row: a flat list whose
 * filters select the row's kind, which the cache can evaluate for that kind
 * (`takesInserts`). A list grouped on the server places a row by its group's
 * server bins, which an insert cannot know. Such lists list the row on their
 * next read; for an own-touch write, which read every touched feed again
 * before inserts, that read is now (`refresh`), and so is the read of a list
 * the insert would have reached when the row cannot be read. A notified
 * feed is read again by no write: it lists the row on its next page.
 *
 * A cache busy as the page loads can fail or time out what an insert asks it.
 * A list it could not answer for takes the insert, and its own read of the
 * row decides whether the row shows; a row it could not read is read by id
 * from the server, unless an own-touch write reads the lists again instead
 * or the cache is paused, which could not show it either.
 *
 * The notified sort also filters: the server lists an entity while the
 * viewer holds a notification about it that is not deleted, in any state.
 * The cache evaluates a list's filters, not that sort, so a notification
 * marked seen or done elsewhere drops the row only from a list whose
 * filters leave it out, and a deleted notification (a `GraphqlCacheDeletion`
 * of the `GraphqlNotification`, the entity's record staying) leaves it, as
 * it leaves the rows the list's pages listed, until the list's next page.
 */

import { TRACE_PARENT_CONTEXT_KEY } from '@app/lib/urql-solid/trace-parent-exchange';
import {
  type Span,
  Telemetry,
  type TraceContext,
} from '@macro-inc/observability';
import {
  SoupDocument,
  SoupItemFieldsFragmentDoc,
  type SoupQuery,
  type SoupQueryVariables,
} from '@service-storage/graphql/generated/graphql';
import {
  getGraphqlSoupCacheHost,
  getGraphqlSoupClient,
} from '@service-storage/graphql-soup';
import { graphqlSoupProjectionSupported } from '@service-storage/graphql-soup-transport';
import { ResultAsync } from 'neverthrow';
import { createSignal, untrack } from 'solid-js';
import {
  readRecordsByKeys,
  selectRecords,
} from '../../../graphql-cache/exchange/record-selection';
import type { SoupEntityTag } from '../normalized-cache/types';
import {
  type GraphqlSoupFeedLists,
  graphqlSoupFeedLists,
} from './active-queries';
import {
  buildGraphqlEntitySoupInput,
  type SoupEntityRef,
  soupEntityRefKey,
  soupTagEntityType,
} from './entity-input';
import { FEED_SORT_METHODS } from './input-readers';
import { soupItemKey } from './reconciliation';

/** The server-sorted feeds a row can be inserted into. */
export type SoupFeedSort = 'notified_at' | 'touched_by_me';

/**
 * One mounted flat list, under one of its inputs, that can take inserted
 * rows. An insert reaches the input the list showed when it arrived (a Home
 * tab, a Drive location), and only a page of that input ends it.
 */
export type FeedInsertTarget = string;

type FeedInsert = {
  key: string;
  feed: SoupFeedSort;
  /** The lists that were mounted and did not hold the row when it arrived. */
  targets: readonly FeedInsertTarget[];
  insertedAt: number;
  /** When each target took the row; a page it requested earlier may predate it. */
  reachedAt: Readonly<Record<FeedInsertTarget, number>>;
};

type ReadSource = 'cache' | 'network' | 'cache_error' | 'network_error';

// An insert is a bridge until each list it reached fetches a first page that
// lists the row, or one requested long enough after it that the server has
// the row (`settleSoupFeedInserts`); that page then decides whether the list
// shows it. Bound what a long session keeps, for a list that never fetches
// again.
const MAX_INSERTS = 50;
export const FEED_INSERT_RETAIN_MS = 60 * 60 * 1000;
// A page requested sooner after an insert can come from a replica without
// the row (a list's load-time read, a revalidation as the page loads).
export const FEED_INSERT_GRACE_MS = 30 * 1000;

const [inserts, setInserts] = createSignal<readonly FeedInsert[]>([]);
const inFlight = new Map<string, Promise<void>>();
let session = 0;
let lastList = 0;
let prune: { at: number } | undefined;

const isLive = (insert: FeedInsert, now: number) =>
  now - insert.insertedAt < FEED_INSERT_RETAIN_MS;

/** The feed a list's GraphQL `sortMethod` names, if it takes inserts. */
export function soupFeedSort(sortMethod: unknown): SoupFeedSort | undefined {
  if (sortMethod === FEED_SORT_METHODS.notified_at) return 'notified_at';
  if (sortMethod === FEED_SORT_METHODS.touched_by_me) return 'touched_by_me';
  return undefined;
}

/** A new mounted list's insert targets, one for each input key it shows. */
export function createFeedInsertList(): (inputKey: string) => FeedInsertTarget {
  lastList += 1;
  const list = lastList;
  return (inputKey) => `${list}|${inputKey}`;
}

/** Keys of the rows inserted into `feed` for `target`, newest first. */
export function feedInsertKeys(
  feed: SoupFeedSort,
  target: FeedInsertTarget
): string[] {
  const now = Date.now();
  return inserts()
    .filter(
      (insert) =>
        insert.feed === feed &&
        insert.targets.includes(target) &&
        isLive(insert, now)
    )
    .map((insert) => insert.key);
}

/**
 * Whether an own-touch write of `tag` reaches touched feeds as an insert;
 * when it does not, the writer reads those feeds again as before.
 */
export function canInsertIntoSoupFeeds(tag: SoupEntityTag): boolean {
  return (
    soupTagEntityType(tag) !== undefined &&
    Boolean(getGraphqlSoupCacheHost()?.liveQueries) &&
    // While the server cannot answer the cache's projection (a mixed
    // deploy), the cache cannot evaluate a feed's filters, so no inserted
    // row could show.
    graphqlSoupProjectionSupported()
  );
}

// Reads stay reactive without a clock: drop each insert once it expires, so
// a quiet session lets go of it too. One prune is due at a time, at the
// oldest insert's expiry; a reset forgets it, and its timer then does nothing.
function schedulePrune(): void {
  const current = untrack(inserts);
  if (current.length === 0) return;
  const at =
    Math.min(...current.map((insert) => insert.insertedAt)) +
    FEED_INSERT_RETAIN_MS;
  if (prune && prune.at <= at) return;
  const due = { at };
  prune = due;
  setTimeout(
    () => {
      if (prune !== due) return;
      prune = undefined;
      const now = Date.now();
      setInserts((current) => {
        const kept = current.filter((insert) => isLive(insert, now));
        return kept.length === current.length ? current : kept;
      });
      schedulePrune();
    },
    Math.max(0, at - Date.now())
  );
}

// A repeat moves the row to the top of the rows inserted before it, in the
// lists it reached and any new ones (a list whose page lists the row keeps
// it where the page has it), but keeps its first time, so a busy entity
// cannot keep an insert alive.
function addInsert(
  feed: SoupFeedSort,
  key: string,
  targets: readonly FeedInsertTarget[]
): void {
  const now = Date.now();
  setInserts((current) => {
    const same = (insert: FeedInsert) =>
      insert.key === key && insert.feed === feed;
    const previous = current.find(
      (insert) => same(insert) && isLive(insert, now)
    );
    return [
      {
        key,
        feed,
        targets: [...new Set([...(previous?.targets ?? []), ...targets])],
        insertedAt: previous?.insertedAt ?? now,
        reachedAt: {
          ...Object.fromEntries(targets.map((target) => [target, now])),
          ...previous?.reachedAt,
        },
      },
      ...current
        .filter((insert) => !same(insert) && isLive(insert, now))
        .slice(0, MAX_INSERTS - 1),
    ];
  });
  schedulePrune();
}

/** A list's first page as the server answered it. */
type FetchedFirstPage = {
  /** When the request left (epoch milliseconds). */
  requestedAt: number;
  /** The `soupItemKey` keys of the rows it lists. */
  keys: ReadonlySet<string>;
};

/**
 * `target`'s list fetched its first page of `feed`. An inserted row the page
 * lists leaves the insert for that list at once, so the page decides from
 * then. A row it lacks leaves only when the request left at least
 * `FEED_INSERT_GRACE_MS` after the insert reached that list: an earlier page
 * may predate the row, and keeps it.
 */
export function settleSoupFeedInserts(
  feed: SoupFeedSort,
  target: FeedInsertTarget,
  page: FetchedFirstPage
): void {
  let settled = false;
  const unlisted: { key: string; waitedMs: number }[] = [];
  const kept = untrack(inserts).flatMap((insert) => {
    if (insert.feed !== feed || !insert.targets.includes(target))
      return [insert];
    const waited =
      page.requestedAt - (insert.reachedAt[target] ?? insert.insertedAt);
    if (!page.keys.has(insert.key)) {
      if (waited < FEED_INSERT_GRACE_MS) return [insert];
      unlisted.push({ key: insert.key, waitedMs: waited });
    }
    settled = true;
    const targets = insert.targets.filter((other) => other !== target);
    const { [target]: _settled, ...reachedAt } = insert.reachedAt;
    return targets.length > 0 ? [{ ...insert, targets, reachedAt }] : [];
  });
  if (!settled) return;
  setInserts(kept);
  // The server left out a row the client was told of: its notification went,
  // or the row no longer matches the list. Rare enough for a span each, found
  // by the row's opaque key.
  for (const { key, waitedMs } of unlisted) {
    const span = Telemetry.span('soup.feed_insert.unlisted');
    span.setAttr('soup.feed', feed);
    span.setAttr('soup.entity_key', key);
    span.setAttr('soup.waited_ms', Math.round(waitedMs));
    span.end();
  }
}

function holdsInsert(feed: SoupFeedSort, key: string): boolean {
  const now = Date.now();
  return untrack(inserts).some(
    (insert) =>
      insert.key === key && insert.feed === feed && isLive(insert, now)
  );
}

/**
 * Put the row into the device cache unless it is there already. When the
 * cache fails the read (one busy as the page loads can time it out), the row
 * is read by id from the server, unless `refresh` reads the lists instead or
 * the cache is paused, which could not show the row either. A cached row that
 * does not list the notification that brought it came from a push built before
 * that notification existed (a new channel arrives so; the cache does not link
 * a new notification into its entity's row), and a notified list, which shows
 * a row by its notifications, would hide it: it is read by id too. If that
 * read fails, the cached row still serves the lists that do not ask.
 */
async function readIntoCache(
  span: Span,
  insert: Insert
): Promise<{ source: ReadSource; found: boolean }> {
  const { type, entityId, key } = insert;
  const host = getGraphqlSoupCacheHost();
  if (!host) return { source: 'cache_error', found: false };
  let stale = false;
  const cached = await ResultAsync.fromPromise(
    readRecordsByKeys(host, selectRecords(SoupItemFieldsFragmentDoc), [key]),
    (error) => error
  );
  if (cached.isErr()) {
    span.setAttr('soup.cache_failed', true);
    // The read by id below recovers the row; only a read that ends here fails.
    if (insert.refresh || host.paused) {
      span.error(cached.error);
      return { source: 'cache_error', found: false };
    }
  } else {
    const [row] = cached.value.records;
    if (row && listsNotification(row.record, insert.notificationId))
      return { source: 'cache', found: true };
    if (row) {
      span.setAttr('soup.cache_stale', true);
      stale = true;
    }
  }

  const input = buildGraphqlEntitySoupInput(type, entityId);
  if (!input) return { source: 'network', found: false };
  const fetched = await ResultAsync.fromPromise(
    getGraphqlSoupClient()
      .query<SoupQuery, SoupQueryVariables>(
        SoupDocument,
        { input },
        {
          requestPolicy: 'network-only',
          // The await above dropped the ambient context; the read joins the insert.
          [TRACE_PARENT_CONTEXT_KEY]: span,
        }
      )
      .toPromise(),
    (error) => error
  );
  if (fetched.isErr()) {
    span.error(fetched.error);
    return { source: 'network_error', found: stale };
  }
  const { data, error } = fetched.value;
  if (error) {
    span.error(error);
    return { source: 'network_error', found: stale };
  }
  const item = (data?.user.soup.items ?? []).find(
    (candidate) => soupItemKey(candidate) === key
  );
  // A server answer without the notification leaves the row hidden in a
  // notified list until a later push or page; say so.
  if (item && insert.notificationId !== undefined)
    span.setAttr(
      'soup.lists_notification',
      listsNotification(item, insert.notificationId)
    );
  return { source: 'network', found: item !== undefined };
}

/** Whether a cached row lists notification `id`, or no notification is asked. */
function listsNotification(
  record: { notifications?: readonly { id: string }[] | null },
  id: string | undefined
): boolean {
  return (
    id === undefined ||
    (record.notifications ?? []).some((notification) => notification.id === id)
  );
}

type Insert = {
  feed: SoupFeedSort;
  type: SoupEntityRef['entityType'];
  entityId: string;
  key: string;
  flight: string;
  session: number;
  refresh: boolean;
  notificationId: string | undefined;
  context: TraceContext;
};

/** How a write hands its entity to the mounted feeds. */
export type FeedInsertOptions = {
  /**
   * Read again the lists the row cannot be inserted into, and the ones it
   * would have been when the row cannot be read: the writer read every
   * mounted list again before inserts, and these still need it.
   */
  refresh?: boolean;
  /** The trace of the write, taken before it awaited anything. */
  context?: TraceContext;
  /** The notification that brought the row, which its cached copy must list. */
  notificationId?: string;
};

const targetsOf = (lists: GraphqlSoupFeedLists) =>
  lists.targets.map(({ target }) => target);

/** Read the row and insert it, answering whether it was found. */
async function readAndInsert(
  span: Span,
  insert: Insert,
  lists: GraphqlSoupFeedLists
): Promise<boolean> {
  const { feed, key } = insert;
  // A repeat: the cache already holds the row the first insert read. A
  // repeat for a new notification reads it again unless the row lists it.
  if (insert.notificationId === undefined && holdsInsert(feed, key)) {
    span.setAttr('soup.read_source', 'insert');
    addInsert(feed, key, targetsOf(lists));
    return true;
  }
  const { source, found } = await readIntoCache(span, insert);
  span.setAttr('soup.read_source', source);
  span.setAttr('soup.found', found);
  if (!found || insert.session !== session) return found;
  // Lists may have mounted, or listed the row, while the read ran.
  const targets = targetsOf(await graphqlSoupFeedLists(feed, key));
  if (insert.session === session && targets.length > 0)
    addInsert(feed, key, targets);
  return true;
}

async function insertInto(
  span: Span,
  insert: Insert,
  lists: GraphqlSoupFeedLists
): Promise<void> {
  span.setAttr('soup.feed', insert.feed);
  span.setAttr('soup.entity_type', insert.type);
  span.setAttr('soup.entity_id', insert.entityId);
  span.setAttr('soup.targets', lists.targets.length);
  span.setAttr(
    'soup.unanswered',
    lists.targets.filter(({ unanswered }) => unanswered).length
  );
  span.setAttr('soup.untaken', lists.others.length);
  // A list the cache could not answer for may not be able to show the row
  // either, so a writer that read every list before inserts reads it too. Its
  // page inside the grace keeps the insert, and one that lists the row ends it.
  const refreshes = insert.refresh
    ? [
        ...lists.others,
        ...lists.targets
          .filter(({ unanswered }) => unanswered)
          .map(({ refresh }) => refresh),
      ]
    : [];
  const refreshed = refreshes.map((refresh) => refresh());
  if (lists.targets.length > 0) {
    const found = await readAndInsert(span, insert, lists);
    // A sign-in or sign-out while the read ran: it belongs to the old session.
    if (insert.session !== session) span.setAttr('soup.discarded', true);
    else if (!found && insert.refresh)
      for (const { refresh, unanswered } of lists.targets)
        if (!unanswered) refreshed.push(refresh());
  }
  span.setAttr('soup.refreshed', refreshed.length);
  await Promise.all(refreshed);
}

async function insertOnce(insert: Insert): Promise<void> {
  try {
    const lists = await graphqlSoupFeedLists(insert.feed, insert.key);
    if (insert.session !== session) return;
    // Every list that takes the row shows it already: a repeat, which still
    // moves it up.
    if (lists.targets.length === 0 && holdsInsert(insert.feed, insert.key))
      addInsert(insert.feed, insert.key, []);
    const untaken = insert.refresh ? lists.others.length : 0;
    if (lists.targets.length === 0 && untaken === 0) return;
    await insert.context.run(() =>
      Telemetry.span('soup.feed_insert', (span) =>
        insertInto(span, insert, lists)
      )
    );
  } finally {
    if (insert.session === session) inFlight.delete(insert.flight);
  }
}

/**
 * Show the entity at the top of every mounted `feed` list that does not hold
 * it yet and could show it. Reads nothing when no such list is mounted, and
 * reads the entity at most once however many lists miss it. Reads a list
 * again only with `refresh`, where an insert cannot show the row.
 */
export async function insertIntoMissingSoupFeeds(
  tag: SoupEntityTag,
  entityId: string,
  feed: SoupFeedSort,
  options: FeedInsertOptions = {}
): Promise<void> {
  const type = soupTagEntityType(tag);
  const key = type && soupEntityRefKey({ entityType: type, entityId });
  if (!type || !key || !canInsertIntoSoupFeeds(tag)) return;
  // Each notification checks the row lists it; one notification reads once.
  const flight = `${feed}|${key}|${options.notificationId ?? ''}`;
  const pending = inFlight.get(flight);
  if (pending) return pending;
  const run = insertOnce({
    feed,
    type,
    entityId,
    key,
    flight,
    session,
    refresh: options.refresh === true,
    notificationId: options.notificationId,
    context: options.context ?? Telemetry.captureContext(),
  });
  inFlight.set(flight, run);
  return run;
}

/** Forget every insert, and fence reads still running, at a session change. */
export function resetSoupFeedInserts(): void {
  session += 1;
  prune = undefined;
  setInserts([]);
  inFlight.clear();
}
