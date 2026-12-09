import { isNativeMobilePlatform } from '@core/mobile/isNativeMobilePlatform';
import { deepEqual } from '@core/util/compareUtils';
import { fireAndForget } from '@core/util/fireAndForget';
import { isTauri } from '@core/util/platform';
import { visibleStopwatch } from '@graphql-cache/host/visible-timeout';
import type { CacheHost } from '@graphql-cache/index';
import { Telemetry } from '@macro-inc/observability';
import { queryClient } from '@queries/client';
import { subscribeToVisibleCacheChanges } from '@queries/subscribe-to-visible-cache-changes';
import type { CalendarOccurrenceItem } from '@service-storage/generated/schemas/calendarOccurrenceItem';
import type { CalendarOccurrenceResponse } from '@service-storage/generated/schemas/calendarOccurrenceResponse';
import { CalendarSyncStatus } from '@service-storage/generated/schemas/calendarSyncStatus';
import type { EventTime } from '@service-storage/generated/schemas/eventTime';
import { CalendarOccurrencesDocument } from '@service-storage/graphql/generated/graphql';
import {
  hashKey,
  matchQuery,
  type Query,
  type QueryClient,
  type QueryKey,
  queryOptions,
  useQuery,
  useQueryClient,
} from '@tanstack/solid-query';
import { type Result, ResultAsync } from 'neverthrow';
import { type Accessor, createEffect, on, onCleanup, untrack } from 'solid-js';
import { match } from 'ts-pattern';
import {
  isCurrentQueryAccount,
  type QueryAccount,
  queryAccountSession,
} from '../auth/account-scope';
import { cacheReadSummary, withinReadDeadline } from '../cache-read';
import {
  markCalendarCacheUnsupported,
  useGraphqlCalendarHost,
} from './graphql/flag';
import { mapCalendarOccurrence, mapCalendarSyncStatus } from './graphql/map';
import { fetchUncached } from './graphql/network';
import {
  CALENDAR_CACHE_CHANGES,
  fetchCalendarOccurrencePageUntilAborted,
} from './graphql/range';
import {
  cacheHostOpen,
  calendarCacheAnswered,
  markCalendarCacheServed,
  recordCalendarDirectAnswer,
} from './graphql/readiness';
import {
  activeCalendarSyncController,
  type CalendarSyncController,
  calendarSyncSource,
} from './graphql/sync-controller';
import {
  type CalendarViewportRead,
  readCalendarViewport,
  readFailureKind,
  startDirectRead,
} from './graphql/viewport';
import {
  type CalendarOccurrenceQueryRange,
  calendarKeys,
  isCalendarOccurrenceQueryRange,
} from './keys';

export type { CalendarOccurrenceQueryRange } from './keys';

const CALENDAR_OCCURRENCE_PAGE_SIZE = 2000;
const CALENDAR_SYNC_POLL_INTERVAL = 5000;
const CALENDAR_STALE_TIME = 60_000;

export interface CalendarOccurrencesQueryInput {
  userId: string | undefined;
  range: CalendarOccurrenceQueryRange | undefined;
}

export interface CalendarOccurrencesQueryOptions {
  enabled?: boolean;
  pollWhileSyncing?: boolean;
  refetchOnWindowFocus?: boolean;
}

type CalendarOccurrencesQueryKey =
  | ReturnType<typeof calendarKeys.occurrences>['queryKey']
  | ReturnType<typeof calendarKeys.occurrences>['_ctx']['graphql']['queryKey'];

export interface CalendarOccurrencesData {
  items: CalendarOccurrenceItem[];
  syncStatus: CalendarOccurrenceResponse['syncStatus'];
}

const formatLocalDate = (date: Date) =>
  `${date.getFullYear()}-${String(date.getMonth() + 1).padStart(2, '0')}-${String(date.getDate()).padStart(2, '0')}`;

/** Creates the UTC and local boundaries required by the occurrence endpoint. */
export function createCalendarOccurrenceQueryRange(
  start: Date,
  end: Date
): CalendarOccurrenceQueryRange {
  return {
    start: start.toISOString(),
    end: end.toISOString(),
    startDate: formatLocalDate(start),
    endDate: formatLocalDate(end),
  };
}

const occurrenceIdentity = (item: CalendarOccurrenceItem) =>
  JSON.stringify([item.event.id, item.occurrence.occurrenceKey]);

/**
 * Reads and deduplicates every occurrence page of one viewport from the
 * server's GraphQL calendar, without the cache.
 */
export async function fetchCalendarOccurrences(
  range: CalendarOccurrenceQueryRange,
  signal?: AbortSignal
): Promise<CalendarOccurrencesData> {
  const itemsById = new Map<string, CalendarOccurrenceItem>();
  const seenCursors = new Set<string>();
  let after: string | undefined;
  let syncStatus: CalendarOccurrenceResponse['syncStatus'] =
    CalendarSyncStatus.ready;

  for (;;) {
    const page = (
      await fetchUncached(
        CalendarOccurrencesDocument,
        {
          input: {
            start: range.start,
            end: range.end,
            startDate: range.startDate,
            endDate: range.endDate,
            first: CALENDAR_OCCURRENCE_PAGE_SIZE,
            ...(after ? { after } : {}),
          },
        },
        signal
      )
    ).user.calendarOccurrences;

    if (mapCalendarSyncStatus(page.syncStatus) === CalendarSyncStatus.syncing) {
      syncStatus = CalendarSyncStatus.syncing;
    }

    for (const node of page.nodes) {
      const item = mapCalendarOccurrence(node);
      itemsById.set(occurrenceIdentity(item), item);
    }

    if (!page.hasNextPage) break;

    if (!page.endCursor || seenCursors.has(page.endCursor)) {
      throw new Error(
        'Calendar occurrence pagination returned an invalid cursor'
      );
    }

    seenCursors.add(page.endCursor);
    after = page.endCursor;
  }

  return {
    items: [...itemsById.values()],
    syncStatus,
  };
}

/**
 * A viewport read from the server while calendars do not read the cache,
 * failed after `DIRECT_READ_DEADLINE_MS` of visible time as a cache fallback
 * is. The read summary counts it with how long it took, or as a failed or
 * timed-out direct read; a read the query cancelled counts nothing.
 */
async function fetchDirectViewport(
  range: CalendarOccurrenceQueryRange,
  signal: AbortSignal
): Promise<CalendarOccurrencesData> {
  const startedAt = performance.now();
  const visible = visibleStopwatch();
  const read = startDirectRead(fetchCalendarOccurrences, range, signal);
  let result: Result<CalendarOccurrencesData, unknown>;
  try {
    result = await read.result;
  } finally {
    read.release();
    visible.stop();
  }
  if (result.isErr()) {
    if (!signal.aborted) {
      cacheReadSummary.record('calendar', {
        kind: 'direct',
        event: read.timedOut() ? 'timed-out' : 'failed',
      });
    }
    throw result.error;
  }
  signal.throwIfAborted();
  const data = result.value;
  cacheReadSummary.record('calendar', {
    kind: 'ready',
    source: 'no-cache',
    waitedMs: visible.elapsedMs(),
    elapsedMs: performance.now() - startedAt,
  });
  // The cache taking over later seeds from this answer.
  recordCalendarDirectAnswer();
  return data;
}

/**
 * Keeps every native calendar read while the local cache has not opened or
 * answered yet, so an unready-cache report never depends on perf sampling.
 */
export function calendarOccurrencesReadSampling(
  host: Pick<CacheHost, 'disabled' | 'isReady'>,
  native = isTauri()
): 'always' | 'perf' {
  return native && (!cacheHostOpen(host) || !calendarCacheAnswered(host))
    ? 'always'
    : 'perf';
}

/**
 * Reads a viewport through the cache, from the server whenever the cache
 * cannot answer, and records which path answered on the calendar load's trace.
 * On the phone apps every cache request and response crosses the native
 * bridge, whose startup can take minutes: a viewport reads the server at once
 * while the engine has not opened, and a server answer that wins a race ends
 * the cache's fill of the same week.
 */
async function readCachedCalendarOccurrences(
  host: CacheHost,
  range: CalendarOccurrenceQueryRange,
  signal: AbortSignal,
  waitForCache: boolean
): Promise<CalendarViewportRead> {
  const phone = isNativeMobilePlatform();
  return Telemetry.span(
    'calendar.occurrences.read',
    { sampling: calendarOccurrencesReadSampling(host) },
    async (span) => {
      const read = await ResultAsync.fromPromise(
        readCalendarViewport(host, range, {
          direct: fetchCalendarOccurrences,
          span,
          signal,
          sync: calendarSyncSource(host),
          waitForCache,
          ...(phone
            ? {
                skipUnopened: true,
                dropFillOnServerAnswer: true,
                // A reread of a cache change lets a page it waited past its
                // deadline for land and commit: ending it would leave the
                // week uncovered, to be fetched again on the next change.
                ...(waitForCache
                  ? {}
                  : { fetchPage: fetchCalendarOccurrencePageUntilAborted }),
              }
            : {}),
        }),
        (error) => error
      );
      if (read.isErr()) {
        // The caller keeps the error; the span keeps its kind, never its
        // message, which can carry what the server said.
        if (!signal.aborted) {
          const kind = readFailureKind(read.error);
          span.setAttr('error.type', kind);
          span.error(`Calendar viewport read failed: ${kind}`);
        }
        throw read.error;
      }
      if (read.value.source === 'cache') markCalendarCacheServed(host);
      if (read.value.source === 'direct') {
        if (read.value.fallback === 'unsupported')
          markCalendarCacheUnsupported(host);
        // A cancelled read shows nothing the cache would have to catch up to.
        signal.throwIfAborted();
        recordCalendarDirectAnswer();
      }
      return read.value;
    }
  );
}

/** A viewport read: the host it reads on, and the signal that cancels it. */
type HostRead = { host: CacheHost; signal: AbortSignal };

/**
 * Per query client, the latest read of each query (by its hash) until it
 * settles. A query runs one read at a time, but a cancelled one can still be
 * unwinding when the next starts; its aborted signal says it is no longer the
 * query's.
 */
const latestReads = new WeakMap<QueryClient, Map<string, HostRead>>();

/** Per occurrence query, which path answered the week it holds. */
const answerSources = new WeakMap<object, CalendarViewportRead['source']>();

/**
 * Occurrence queries a change in the cache is reading again, until the fetch
 * it starts takes the mark (`rereadFromCache`).
 */
const cacheRereads = new WeakSet<object>();

/**
 * Fetches that read for a change in the cache, by their query function's
 * signal, which every retry of one fetch shares: a retry waits for the cache
 * too, where racing the server would start the next change.
 */
const cacheRereadFetches = new WeakSet<AbortSignal>();

/** Whether this attempt of a fetch reads for a change in the cache. */
function readsForCacheChange(
  client: QueryClient,
  queryKey: QueryKey,
  signal: AbortSignal
): boolean {
  if (cacheRereadFetches.has(signal)) return true;
  const query = client.getQueryCache().find({ queryKey, exact: true });
  if (!query || !cacheRereads.delete(query)) return false;
  cacheRereadFetches.add(signal);
  return true;
}

/** Whether `client`'s read of `queryKey` is running on `host`. */
function readingOn(client: QueryClient, host: CacheHost, queryKey: QueryKey) {
  const read = latestReads.get(client)?.get(hashKey(queryKey));
  return read?.host === host && !read.signal.aborted;
}

/** Reads a viewport on `host`, as `client`'s latest read until it settles. */
async function readOnHost(
  client: QueryClient,
  host: CacheHost,
  queryKey: QueryKey,
  range: CalendarOccurrenceQueryRange,
  signal: AbortSignal
): Promise<CalendarOccurrencesData> {
  const hash = hashKey(queryKey);
  let reads = latestReads.get(client);
  if (!reads) {
    reads = new Map();
    latestReads.set(client, reads);
  }
  const read = { host, signal };
  reads.set(hash, read);
  const waitForCache = readsForCacheChange(client, queryKey, signal);
  try {
    const answer = await readCachedCalendarOccurrences(
      host,
      range,
      signal,
      waitForCache
    );
    const query = client.getQueryCache().find({ queryKey, exact: true });
    if (query && reads.get(hash) === read && !signal.aborted) {
      answerSources.set(query, answer.source);
    }
    return answer.data;
  } finally {
    if (reads.get(hash) === read) reads.delete(hash);
  }
}

/**
 * Whether a change in `host`'s cache can change the week `queryKey` shows.
 * One the server answered shows the server as it was then, which a cache
 * still behind it does not hold: a read now would run a delta first, and its
 * commit would be the next change.
 */
function cacheChangeCanShow(
  client: QueryClient,
  host: CacheHost,
  queryKey: QueryKey
): boolean {
  const query = client.getQueryCache().find({ queryKey, exact: true });
  if (!query || answerSources.get(query) !== 'direct') return true;
  return calendarSyncSource(host).willBeCaughtUp();
}

/**
 * The answer `queryKey` already holds when a read finds the same occurrences.
 * Every cache commit reads each shown week again, and a poll reads it on a
 * timer; solid-query shares no structure between answers, so a new but equal
 * one would map every event, and rebuild every event chip, again.
 */
async function keepUnchangedOccurrences(
  client: QueryClient,
  queryKey: QueryKey,
  read: Promise<CalendarOccurrencesData>
): Promise<CalendarOccurrencesData> {
  const answer = await read;
  const held = client.getQueryData<CalendarOccurrencesData>(queryKey);
  return held !== undefined && deepEqual(held, answer) ? held : answer;
}

// Cached callbacks close over the resolved host, range and flags only.
function calendarOccurrencesQueryOptions(
  host: CacheHost | undefined,
  userId: string | undefined,
  range: CalendarOccurrenceQueryRange | undefined,
  enabled: boolean,
  pollWhileSyncing: boolean,
  refetchOnWindowFocus: boolean
) {
  const keys = calendarKeys.occurrences(userId ?? '', range);
  // Even the otherwise infinitely fresh GraphQL query must run once after
  // being seeded. A successful read restores its normal freshness policy.
  const staleTime = (query: { state: { dataUpdatedAt: number } }) =>
    query.state.dataUpdatedAt === 0 ? 0 : host ? Infinity : CALENDAR_STALE_TIME;

  if (host) {
    return queryOptions<
      CalendarOccurrencesData,
      Error,
      CalendarOccurrencesData,
      CalendarOccurrencesQueryKey
    >({
      queryKey: keys._ctx.graphql.queryKey,
      queryFn: ({
        client,
        signal,
        queryKey,
      }: {
        client: QueryClient;
        signal: AbortSignal;
        queryKey: QueryKey;
      }) => {
        if (!range) {
          throw new Error('Calendar occurrence range is unavailable');
        }
        return keepUnchangedOccurrences(
          client,
          queryKey,
          withHeldPatches(
            () => readOnHost(client, host, queryKey, range, signal),
            () => shownOccurrences(client, queryKey)
          )
        );
      },
      enabled,
      staleTime,
      // Covered viewports never touch the network, so offline reads run.
      networkMode: 'offlineFirst' as const,
      refetchOnWindowFocus: false,
      // Read from the server while the cache was starting: poll like a read
      // without the cache until the provider sync finishes.
      refetchInterval: (query: {
        state: { data: CalendarOccurrencesData | undefined };
      }) =>
        pollWhileSyncing &&
        !calendarCacheAnswered(host) &&
        query.state.data?.syncStatus === CalendarSyncStatus.syncing
          ? CALENDAR_SYNC_POLL_INTERVAL
          : false,
    });
  }

  return queryOptions<
    CalendarOccurrencesData,
    Error,
    CalendarOccurrencesData,
    CalendarOccurrencesQueryKey
  >({
    queryKey: keys.queryKey,
    queryFn: ({ client, signal, queryKey }) => {
      if (!range) {
        throw new Error('Calendar occurrence range is unavailable');
      }

      return keepUnchangedOccurrences(
        client,
        queryKey,
        withHeldPatches(
          () => fetchDirectViewport(range, signal),
          () => shownOccurrences(client, queryKey)
        )
      );
    },
    enabled,
    staleTime,
    refetchOnWindowFocus,
    refetchInterval: (query) =>
      pollWhileSyncing &&
      query.state.data?.syncStatus === CalendarSyncStatus.syncing
        ? CALENDAR_SYNC_POLL_INTERVAL
        : false,
  });
}

/**
 * Cancels the read out for `queryKey` and reads it again. A refetch alone
 * joins a read still out while the query holds no data. A read that started
 * on the replacement while the cancelled one unwound (a refresh) is joined,
 * not cancelled again.
 */
async function readAgain(
  client: QueryClient,
  queryKey: CalendarOccurrencesQueryKey
) {
  await client.cancelQueries({ queryKey, exact: true });
  await client.refetchQueries(
    { queryKey, exact: true },
    { cancelRefetch: false }
  );
}

/**
 * Reads a week again for a change in the cache, from the cache: the read the
 * invalidation starts waits for the cache rather than racing the server
 * (`readCalendarViewport`'s `waitForCache`), and so do its retries. Only
 * a fetch the invalidation starts takes the mark, which is gone once the
 * invalidation settles: a week nothing shows is not read by it, so it is not
 * marked, and the read that shows it later races the server like a first one.
 */
async function rereadFromCache(client: QueryClient, queryKey: QueryKey) {
  const query = client.getQueryCache().find({ queryKey, exact: true });
  const marked = query?.state.fetchStatus === 'idle' && query.isActive();
  if (marked) cacheRereads.add(query);
  try {
    await client.invalidateQueries({ queryKey }, { cancelRefetch: false });
  } finally {
    if (marked) cacheRereads.delete(query);
  }
}

/**
 * Refreshes a viewport the cache told of a change. A read already out may
 * have read the week before the change, so the viewport refreshes once more
 * after it settles (`refreshAgain`), on the same terms as any refresh: once
 * for every change that landed during that read, and only while the tab is
 * visible. A week on screen joins that read; one nothing shows (its viewport
 * disabled) is not read by an invalidation, so the refresh waits for the read
 * to end instead.
 */
async function refreshViewport(
  client: QueryClient,
  host: CacheHost,
  queryKey: QueryKey,
  refreshAgain: () => void
) {
  const query = client.getQueryCache().find({ queryKey, exact: true });
  if (query?.state.fetchStatus === 'fetching') {
    await (query.isActive()
      ? client.invalidateQueries({ queryKey }, { cancelRefetch: false })
      : Promise.allSettled([query.promise]));
    refreshAgain();
    return;
  }
  if (!cacheChangeCanShow(client, host, queryKey)) return;
  await rereadFromCache(client, queryKey);
}

/**
 * Per occurrence query, when the answer it holds was fetched, as a count over
 * every occurrence query's answers. An optimistic patch and a failed write's
 * undo leave it as it was, and a seed takes the copied answer's.
 */
const fetchedAnswerOrder = new WeakMap<object, number>();
const countingClients = new WeakSet<QueryClient>();
let fetchedAnswers = 0;

/** Counts `client`'s fetched occurrence answers, from the first call on. */
function countFetchedAnswers(client: QueryClient) {
  if (countingClients.has(client)) return;
  countingClients.add(client);
  client.getQueryCache().subscribe((event) => {
    if (event.type !== 'updated') return;
    if (event.action.type !== 'success' || event.action.manual) return;
    if (!matchQuery({ queryKey: calendarKeys.occurrences._def }, event.query))
      return;
    fetchedAnswers += 1;
    fetchedAnswerOrder.set(event.query, fetchedAnswers);
  });
}

type OccurrencePatch = (
  items: CalendarOccurrenceItem[],
  /** What the viewport shows as the patch applies. */
  shown: readonly CalendarOccurrenceItem[]
) => CalendarOccurrenceItem[];

/**
 * A write's optimistic patch, held over viewport answers. `releasedAt` is the
 * read tick at which the write settled: a read that began after it reads a
 * cache or server that holds the write.
 */
type HeldPatch = {
  patch: OccurrencePatch;
  /** How many patches were held before it, this one included. */
  order: number;
  /** A write whose answer a sign-in never hears holds nothing past it. */
  session: number;
  releasedAt?: number;
};

const heldPatches = new Set<HeldPatch>();
let heldPatchCount = 0;
/** The read ticks at which the viewport reads still out began. */
const readsOut = new Set<{ startedAt: number }>();
let readTick = 0;

/**
 * Drops released patches no read still out or write still out needs. A write
 * still out may fail and put its occurrences back as it recorded them, from
 * before every later patch, which it then reapplies; those keep their patches
 * until it settles.
 */
function pruneReleasedPatches() {
  let oldestRead = Number.POSITIVE_INFINITY;
  for (const read of readsOut) {
    oldestRead = Math.min(oldestRead, read.startedAt);
  }
  let oldestRecord = Number.POSITIVE_INFINITY;
  for (const undo of undosOut) {
    if (undo.session === queryAccountSession())
      oldestRecord = Math.min(oldestRecord, undo.baseline);
  }
  for (const held of heldPatches) {
    if (
      held.session !== queryAccountSession() ||
      (held.releasedAt !== undefined &&
        held.releasedAt <= oldestRead &&
        held.order < oldestRecord)
    )
      heldPatches.delete(held);
  }
}

/**
 * Keeps a write's optimistic patch on every viewport answer until the write
 * settles, and on answers to reads that were out by then. A write reaches the
 * cache only after its own lookups, which queue behind viewport reads, so a
 * read a cache change starts meanwhile answers without it and would put back
 * what the patch removed. `drop` takes the patch off every later answer, for
 * a write that failed.
 */
export function holdOccurrencePatch(
  patch: OccurrencePatch,
  session = queryAccountSession()
) {
  heldPatchCount += 1;
  const held: HeldPatch = { patch, order: heldPatchCount, session };
  heldPatches.add(held);
  return {
    release: () => {
      if (!heldPatches.has(held) || held.releasedAt !== undefined) return;
      readTick += 1;
      held.releasedAt = readTick;
      pruneReleasedPatches();
    },
    drop: () => {
      heldPatches.delete(held);
    },
  };
}

/**
 * Puts a created event's local occurrence on each viewport whose dates hold
 * it and that doesn't list the event yet, as soon as the queue holds the
 * create: the cache engine's own copy reaches a viewport only through its
 * optimistic write and a reread, both queued behind other cache work.
 * `holdShownEvent` keeps it there. Only the viewports of `account`, captured
 * when the create started, take it, and only while that login is current.
 * Returns how many viewports it went on.
 */
export function showCreatedOccurrence(
  client: QueryClient,
  created: CalendarOccurrenceItem,
  account: QueryAccount | undefined
): number {
  if (!isCurrentQueryAccount(account)) return 0;
  let shown = 0;
  for (const query of client
    .getQueryCache()
    .findAll({ queryKey: calendarKeys.occurrences._def })) {
    // [scope, name, userId, range], from calendarKeys.occurrences.
    const range = query.queryKey[3];
    if (
      query.queryKey[2] !== account.userId ||
      !isCalendarOccurrenceQueryRange(range) ||
      !occursInRange(created.occurrence.time, range)
    )
      continue;
    const data = client.getQueryData<CalendarOccurrencesData>(query.queryKey);
    if (!data || data.items.some((item) => item.event.id === created.event.id))
      continue;
    client.setQueryData(query.queryKey, {
      ...data,
      items: [...data.items, created],
    });
    shown += 1;
  }
  return shown;
}

/** Whether a viewport's dates hold any of `time`; all-day end dates are exclusive. */
function occursInRange(time: EventTime, range: CalendarOccurrenceQueryRange) {
  return match(time)
    .with({ kind: 'timed' }, ({ startsAt, endsAt }) => {
      const start = Date.parse(startsAt);
      const end = Date.parse(endsAt);
      const from = Date.parse(range.start);
      const to = Date.parse(range.end);
      return start < to && (end > from || (end === start && start >= from));
    })
    .with(
      { kind: 'allDay' },
      ({ startDate, endDate }) =>
        startDate < range.endDate && endDate > range.startDate
    )
    .exhaustive(() => false);
}

/** A created event as a viewport can show it while its create is out. */
type ShownCreate = {
  /** Its local id, and the server's once the create lands. */
  ids: () => readonly string[];
  /** Whether the create is still out or has landed; false once it is refused. */
  live: () => boolean;
  /**
   * What the create sent, which the server's copy carries until the create
   * is answered, whatever later writes do to the local copy meanwhile.
   */
  sent: Pick<CalendarOccurrenceItem['event'], 'title' | 'calendarId' | 'time'>;
};

/**
 * Keeps a new event on each viewport that shows it while its create is out.
 * The server has no copy of it until the create commits, and a viewport read
 * can still be answered by the server meanwhile (a cache busy past the read
 * deadline races it), or by one that began before the commit and lands after
 * it. The server's copy can reach a viewport before its id is known, so a
 * copy that arrives where the local one is shown, with the title, calendar
 * and time the create sent, stands for it. `drop`, for a create that failed,
 * also takes the local copy off.
 */
export function holdShownEvent(
  client: QueryClient,
  create: ShownCreate,
  session = queryAccountSession()
) {
  /** Server ids of copies that arrived where a local copy is shown. */
  const arrived = new Set<string>();
  const held = holdOccurrencePatch((items, shown) => {
    if (!create.live()) return items;
    const ids = new Set([...create.ids(), ...arrived]);
    const isCreated = (item: CalendarOccurrenceItem) => ids.has(item.event.id);
    if (items.some(isCreated)) return items;
    const kept = shown.filter(isCreated);
    if (kept.length === 0) return items;
    const before = new Set(shown.map(occurrenceIdentity));
    const serverCopy = items.find(
      (item) =>
        !before.has(occurrenceIdentity(item)) && isSentCopy(create.sent, item)
    );
    if (!serverCopy) return [...items, ...kept];
    arrived.add(serverCopy.event.id);
    return items;
  }, session);
  return {
    release: held.release,
    drop: () => {
      held.drop();
      removeShownEvent(client, create.ids());
    },
  };
}

function isSentCopy(sent: ShownCreate['sent'], item: CalendarOccurrenceItem) {
  return (
    item.event.title === sent.title &&
    (sent.calendarId == null || item.event.calendarId === sent.calendarId) &&
    sameEventTime(sent.time, item.event.time)
  );
}

function sameEventTime(a: EventTime, b: EventTime) {
  return match([a, b])
    .with(
      [{ kind: 'timed' }, { kind: 'timed' }],
      ([x, y]) =>
        Date.parse(x.startsAt) === Date.parse(y.startsAt) &&
        Date.parse(x.endsAt) === Date.parse(y.endsAt)
    )
    .with(
      [{ kind: 'allDay' }, { kind: 'allDay' }],
      ([x, y]) => x.startDate === y.startDate && x.endDate === y.endDate
    )
    .otherwise(() => false);
}

/**
 * Gives a created event's local occurrences the server's id once a create
 * sent over REST lands, on each viewport that shows them, so a write made on
 * one before the viewports are read again addresses, and patches, the event
 * the server's copy will arrive as. A viewport that already lists the
 * server's copy drops the local one.
 */
export function landShownEvent(
  client: QueryClient,
  localId: string,
  serverId: string
) {
  for (const query of client
    .getQueryCache()
    .findAll({ queryKey: calendarKeys.occurrences._def })) {
    const data = client.getQueryData<CalendarOccurrencesData>(query.queryKey);
    if (!data?.items.some((item) => item.event.id === localId)) continue;
    const listed = data.items.some((item) => item.event.id === serverId);
    client.setQueryData(query.queryKey, {
      ...data,
      items: data.items.flatMap((item) => {
        if (item.event.id !== localId) return [item];
        if (listed) return [];
        return [
          {
            event: { ...item.event, id: serverId },
            occurrence: { ...item.occurrence, eventId: serverId },
          },
        ];
      }),
    });
  }
}

function removeShownEvent(client: QueryClient, eventIds: readonly string[]) {
  const isEvent = (item: CalendarOccurrenceItem) =>
    eventIds.includes(item.event.id);
  for (const query of client
    .getQueryCache()
    .findAll({ queryKey: calendarKeys.occurrences._def })) {
    const data = client.getQueryData<CalendarOccurrencesData>(query.queryKey);
    if (!data?.items.some(isEvent)) continue;
    client.setQueryData(query.queryKey, {
      ...data,
      items: data.items.filter((item) => !isEvent(item)),
    });
  }
}

/**
 * What a write's patch changed in one viewport: each occurrence it changed or
 * removed, as it was before, which of them it removed, and the order the
 * viewport listed them in then.
 */
type PatchedViewport = {
  query: Query;
  before: Map<string, CalendarOccurrenceItem>;
  removed: Set<string>;
  keys: string[];
};

/**
 * A write that can still fail and take its patch back off the viewports.
 * `baseline` is the oldest held patch its record of an occurrence can
 * predate: a failed older write hands it its own record of what they share.
 */
type WriteUndo = {
  order: number;
  baseline: number;
  session: number;
  viewports: PatchedViewport[];
};

const undosOut = new Set<WriteUndo>();

/**
 * Patches every cached occurrence viewport with a write's change and holds the
 * change over later answers (`holdOccurrencePatch`). `undo`, for a write that
 * failed, takes only that change back off what each viewport shows by then:
 * the occurrences it changed or removed return as they were, with the changes
 * still held reapplied, and other occurrences stay as they are. One a read
 * moved or brought while the write was out keeps the patch until the write's
 * refresh reads the week again.
 */
export function patchOccurrenceViewports(
  client: QueryClient,
  patch: OccurrencePatch,
  session = queryAccountSession()
) {
  const viewports: PatchedViewport[] = [];
  for (const query of client
    .getQueryCache()
    .findAll({ queryKey: calendarKeys.occurrences._def })) {
    const data = client.getQueryData<CalendarOccurrencesData>(query.queryKey);
    if (!data) continue;
    const items = patch(data.items, data.items);
    if (items === data.items) continue;
    const after = new Map(
      items.map((item) => [occurrenceIdentity(item), item])
    );
    const before = new Map<string, CalendarOccurrenceItem>();
    const removed = new Set<string>();
    for (const item of data.items) {
      const key = occurrenceIdentity(item);
      const patched = after.get(key);
      if (patched === item) continue;
      before.set(key, item);
      if (!patched) removed.add(key);
    }
    viewports.push({
      query,
      before,
      removed,
      keys: data.items.map(occurrenceIdentity),
    });
    client.setQueryData(query.queryKey, { ...data, items });
  }
  const held = holdOccurrencePatch(patch, session);
  const undo: WriteUndo = {
    order: heldPatchCount,
    baseline: heldPatchCount,
    session,
    viewports,
  };
  undosOut.add(undo);
  return {
    release: () => {
      undosOut.delete(undo);
      held.release();
    },
    drop: () => {
      if (undosOut.delete(undo)) handRecordsBack(undo);
      held.drop();
    },
    undo: () => {
      held.drop();
      if (!undosOut.delete(undo)) return;
      handRecordsBack(undo);
      undoPatch(client, undo);
    },
  };
}

/**
 * Later writes recorded occurrences with this failed write's patch on them;
 * they take its record of those occurrences instead.
 */
function handRecordsBack(failed: WriteUndo) {
  for (const later of undosOut) {
    if (later.order < failed.order) continue;
    for (const viewport of later.viewports) {
      const mine = failed.viewports.find((v) => v.query === viewport.query);
      if (!mine) continue;
      for (const key of viewport.before.keys()) {
        const original = mine.before.get(key);
        if (!original) continue;
        viewport.before.set(key, original);
        later.baseline = Math.min(later.baseline, failed.baseline);
      }
    }
  }
}

function undoPatch(client: QueryClient, undo: WriteUndo) {
  const cache = client.getQueryCache();
  for (const { query, before, removed, keys } of undo.viewports) {
    if (cache.find({ queryKey: query.queryKey, exact: true }) !== query)
      continue;
    const data = client.getQueryData<CalendarOccurrencesData>(query.queryKey);
    if (!data) continue;
    const reverted = withOccurrencesBack(data.items, before, removed, keys);
    const held = new Map(
      withEveryHeldPatch(reverted, data.items).map((item) => [
        occurrenceIdentity(item),
        item,
      ])
    );
    const items = reverted.flatMap((item) => {
      const key = occurrenceIdentity(item);
      if (!before.has(key)) return [item];
      const patched = held.get(key);
      return patched ? [patched] : [];
    });
    client.setQueryData(query.queryKey, { ...data, items });
  }
}

/**
 * `items` with each occurrence in `before` as it was, and each one the patch
 * removed back in `keys`' order. One missing for another reason, such as a
 * read that moved it, stays out.
 */
function withOccurrencesBack(
  items: CalendarOccurrenceItem[],
  before: Map<string, CalendarOccurrenceItem>,
  removed: Set<string>,
  keys: string[]
) {
  const present = new Set(items.map(occurrenceIdentity));
  const result = items.map(
    (item) => before.get(occurrenceIdentity(item)) ?? item
  );
  keys.forEach((key, index) => {
    const item = before.get(key);
    if (!item || !removed.has(key) || present.has(key)) return;
    let at = 0;
    for (let previous = index - 1; previous >= 0; previous -= 1) {
      const found = result.findIndex(
        (other) => occurrenceIdentity(other) === keys[previous]
      );
      if (found !== -1) {
        at = found + 1;
        break;
      }
    }
    result.splice(at, 0, item);
    present.add(key);
  });
  return result;
}

function withEveryHeldPatch(
  items: CalendarOccurrenceItem[],
  shown: readonly CalendarOccurrenceItem[]
) {
  let patched = items;
  for (const held of heldPatches) {
    if (held.session === queryAccountSession())
      patched = held.patch(patched, shown);
  }
  return patched;
}

function shownOccurrences(client: QueryClient, queryKey: QueryKey) {
  return client.getQueryData<CalendarOccurrencesData>(queryKey)?.items ?? [];
}

/** A viewport read's answer with the held patches it could not see applied. */
async function withHeldPatches(
  read: () => Promise<CalendarOccurrencesData>,
  shown: () => readonly CalendarOccurrenceItem[]
): Promise<CalendarOccurrencesData> {
  const out = { startedAt: readTick };
  readsOut.add(out);
  try {
    const data = await read();
    let items = data.items;
    for (const held of heldPatches) {
      if (held.session !== queryAccountSession()) continue;
      if (held.releasedAt === undefined || held.releasedAt > out.startedAt)
        items = held.patch(items, shown());
    }
    return items === data.items ? data : { ...data, items };
  } finally {
    readsOut.delete(out);
    pruneReleasedPatches();
  }
}

/**
 * Reads a seeded key a viewport already shows. Its options changed without
 * changing its key, so TanStack starts no read for the copy; the read waits a
 * microtask to start outside the options computation that seeded it, and
 * joins one already out.
 */
async function readSeededViewport(client: QueryClient, queryKey: QueryKey) {
  await Promise.resolve();
  await client.refetchQueries(
    { queryKey, exact: true, type: 'active' },
    { cancelRefetch: false }
  );
}

/**
 * Seeds a viewport's key with what its other transport's key holds when the
 * key holds nothing or an older answer: a host that returns after the
 * viewport read without one, or a viewport that opens again on another
 * transport, would otherwise show older events. Seeding the cache, rather
 * than an observer-only placeholder, lets optimistic edits and rollbacks
 * update the visible events too. The copy reads once and counts as the answer
 * it copies, so switching back copies nothing; a key a viewport already shows
 * reads at once.
 */
function seedFromNewerAnswer(
  client: QueryClient,
  queryKey: QueryKey,
  otherKey: QueryKey
) {
  const cache = client.getQueryCache();
  const other = cache.find<CalendarOccurrencesData>({
    queryKey: otherKey,
    exact: true,
  });
  const answer = other?.state.data;
  if (!other || answer === undefined) return;
  const order = fetchedAnswerOrder.get(other) ?? 0;
  const current = cache.find({ queryKey, exact: true });
  if (
    current?.state.data !== undefined &&
    order <= (fetchedAnswerOrder.get(current) ?? 0)
  )
    return;
  client.setQueryData(queryKey, answer, { updatedAt: 0 });
  const seeded = cache.find({ queryKey, exact: true });
  if (!seeded) return;
  fetchedAnswerOrder.set(seeded, order);
  if (seeded.getObserversCount() > 0)
    fireAndForget(
      readSeededViewport(client, queryKey),
      'calendar.occurrences.seeded_read'
    );
}

/** Reuses only the current user's date range when the transport changes. */
export function useCalendarOccurrencesQuery(
  input: Accessor<CalendarOccurrencesQueryInput>,
  options?: Accessor<CalendarOccurrencesQueryOptions>
) {
  const cacheHost = useGraphqlCalendarHost();
  const activeQueryClient = useQueryClient();

  // Both hosts read the viewport under one key, so a read still out on a
  // host another replaced would answer from the retired one, and the
  // replacement would never read: cancel it and read on the replacement. A
  // retry waiting for the network (offline) waits even though the
  // replacement may answer from what it holds: read there now too. A read
  // already running on the replacement (the input changed with the host)
  // stays.
  createEffect(
    on(cacheHost, (host, previous) => {
      if (!host || !previous || host === previous) return;
      const { userId, range } = untrack(input);
      const queryKey = calendarKeys.occurrences(userId ?? '', range)._ctx
        .graphql.queryKey;
      const status = activeQueryClient.getQueryState(queryKey)?.fetchStatus;
      if (status !== 'paused' && status !== 'fetching') return;
      if (status === 'fetching' && readingOn(activeQueryClient, host, queryKey))
        return;
      fireAndForget(
        readAgain(activeQueryClient, queryKey),
        'calendar.occurrences.host_replaced'
      );
    })
  );

  createEffect(() => {
    const host = cacheHost();
    if (!host) return;
    const { userId, range } = input();
    const queryKey = calendarKeys.occurrences(userId ?? '', range)._ctx.graphql
      .queryKey;
    onCleanup(
      subscribeToVisibleCacheChanges(
        host,
        (refreshAgain) =>
          refreshViewport(activeQueryClient, host, queryKey, refreshAgain),
        CALENDAR_CACHE_CHANGES
      )
    );
  });

  countFetchedAnswers(activeQueryClient);

  return useQuery<
    CalendarOccurrencesData,
    Error,
    CalendarOccurrencesData,
    CalendarOccurrencesQueryKey
  >(() => {
    const { userId, range } = input();
    const opts = options?.();
    const host = cacheHost();
    const keys = calendarKeys.occurrences(userId ?? '', range);
    seedFromNewerAnswer(
      activeQueryClient,
      host ? keys._ctx.graphql.queryKey : keys.queryKey,
      host ? keys.queryKey : keys._ctx.graphql.queryKey
    );

    return calendarOccurrencesQueryOptions(
      host,
      userId,
      range,
      Boolean(userId) && range !== undefined && opts?.enabled !== false,
      opts?.pollWhileSyncing !== false,
      opts?.refetchOnWindowFocus ?? true
    );
  });
}

async function runDeltaForRefresh(
  controller: CalendarSyncController
): Promise<'synced' | 'failed'> {
  const run = await ResultAsync.fromPromise(
    controller.runDelta(),
    (error) => error
  );
  if (run.isOk()) return 'synced';
  console.warn('Calendar delta sync failed', run.error);
  return 'failed';
}

/**
 * Refetches every mounted occurrence viewport. With calendar reads on the
 * cache, the delta runs first so the viewports see the change that prompted
 * the refresh rather than the cache from before it. A cache still starting
 * would hold the delta, so the viewports refetch without it, from the server; the
 * first read the cache answers afterwards runs the delta before it. A delta
 * that fails, or is still running at the read deadline (a cache waiting on
 * another tab), does not hold the refetch: the change is noticed, so reads
 * wait for the delta or read the server instead of answering from the older
 * cache. The refetch is skipped when `stillCurrent` turns false while the
 * delta runs.
 */
export async function invalidateCalendarOccurrences(
  stillCurrent: () => boolean = () => true
) {
  return Telemetry.span('calendar.occurrences_refresh', async (span) => {
    const controller = activeCalendarSyncController();
    span.setAttr('calendar.transport', controller ? 'graphql' : 'direct');
    controller?.noticeChange();
    if (controller?.answering()) {
      span.setAttr(
        'calendar.delta.outcome',
        await withinReadDeadline(runDeltaForRefresh(controller))
      );
    } else if (controller) {
      span.setAttr('calendar.delta.outcome', 'cache_starting');
    }
    if (!stillCurrent()) {
      span.setAttr('calendar.refresh.superseded', true);
      return;
    }
    return queryClient.invalidateQueries({
      queryKey: calendarKeys.occurrences._def,
    });
  });
}

/**
 * Brings the calendar forward for a read that came back without something it
 * expected. Unlike `invalidateCalendarOccurrences`, the delta always runs,
 * waiting for a cache that is still starting: nothing awaits this refresh, and
 * a refetch that skipped the delta could reread a stale covered week.
 */
export async function syncCalendarOccurrences() {
  return Telemetry.span('calendar.occurrences_sync', async (parent) => {
    const controller = activeCalendarSyncController();
    await parent.span('calendar.occurrences_delta_sync', async (span) => {
      span.setAttr('calendar.transport', controller ? 'graphql' : 'direct');
      if (!controller) return;
      try {
        await controller.runDelta();
        span.setAttr('calendar.delta.outcome', 'synced');
      } catch (error) {
        span.setAttr('calendar.delta.outcome', 'failed');
        span.error('Calendar delta sync failed');
        console.warn('Calendar delta sync failed', error);
      }
    });
    return parent.span('calendar.occurrences_refetch', () =>
      queryClient.invalidateQueries({
        queryKey: calendarKeys.occurrences._def,
      })
    );
  });
}

/** Whether a mounted view reads occurrences, so calendar events are on screen. */
export function calendarOccurrencesObserved(): boolean {
  return (
    queryClient
      .getQueryCache()
      .findAll({ queryKey: calendarKeys.occurrences._def, type: 'active' })
      .length > 0
  );
}
