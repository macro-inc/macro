import { untilAborted } from '@core/util/abort-signal';
import {
  type CacheHost,
  type CalendarLinkWatermarkWire,
  type CalendarRangeCacheArgs,
  type CalendarRangeCacheResult,
  type CalendarSpanWire,
  MAX_RECORD_SELECTION_PAGE_SIZE,
  readRecordsByKeys,
  selectRecords,
} from '@graphql-cache/index';
import { type Span, Telemetry } from '@macro-inc/observability';
import { CalendarSyncStatus } from '@service-storage/generated/schemas/calendarSyncStatus';
import {
  CalendarOccurrenceItemFieldsFragmentDoc,
  CalendarOccurrencesDocument,
  type CalendarOccurrencesQuery,
  type CalendarRangeInput,
} from '@service-storage/graphql/generated/graphql';
import { ResultAsync } from 'neverthrow';
import { match } from 'ts-pattern';
import { CACHE_READ_DEADLINE_MS, withinReadDeadline } from '../../cache-read';
import type { CalendarOccurrenceQueryRange } from '../keys';
import type { CalendarOccurrencesData } from '../occurrences';
import { mapCalendarOccurrence, mapCalendarSyncStatus } from './map';
import { fetchCached } from './network';
import {
  cacheHostOpen,
  calendarCacheAnswered,
  markCalendarCacheAnswered,
} from './readiness';
import type {
  CalendarCatchUp,
  CalendarSyncController,
} from './sync-controller';

const MS_PER_DAY = 86_400_000;
const OCCURRENCE_PAGE_SIZE = 2000;

export type CalendarOccurrencePage =
  CalendarOccurrencesQuery['user']['calendarOccurrences'];

/** Fetches one occurrence page and resolves once it is written to the cache. */
export type FetchCalendarOccurrencePage = (
  input: CalendarRangeInput,
  signal?: AbortSignal
) => Promise<CalendarOccurrencePage>;

/** One server fetch and the coverage it proves for both span kinds. */
export interface CalendarFetchWindow {
  input: Pick<CalendarRangeInput, 'start' | 'end' | 'startDate' | 'endDate'>;
  coverage: CalendarSpanWire[];
}

let latestSyncStatus: CalendarSyncStatus = CalendarSyncStatus.ready;
let startedSyncStatusSamples = 0;
let recordedSyncStatusSample = 0;

/** The last ingestion state the server reported; ready until a page says otherwise. */
export function latestCalendarSyncStatus(): CalendarSyncStatus {
  return latestSyncStatus;
}

/**
 * Starts sampling the viewer-wide sync status. Requests can finish out of
 * order, so a status records only if no later-started sample already did.
 */
export function beginCalendarSyncStatusSample(): number {
  startedSyncStatusSamples += 1;
  return startedSyncStatusSamples;
}

/** Records a sampled status; returns false when a newer sample superseded it. */
export function recordCalendarSyncStatus(
  status: CalendarSyncStatus,
  sample: number
): boolean {
  if (sample < recordedSyncStatusSample) return false;
  recordedSyncStatusSample = sample;
  latestSyncStatus = status;
  return true;
}

const pad = (value: number) => String(value).padStart(2, '0');

const formatLocalDate = (date: Date) =>
  `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())}`;

/** Days since 1970-01-01 of a `YYYY-MM-DD` calendar date. */
export function epochDay(date: string): number {
  const [year, month, day] = date.split('-').map(Number);
  return Date.UTC(year ?? 1970, (month ?? 1) - 1, day ?? 1) / MS_PER_DAY;
}

/** The `YYYY-MM-DD` calendar date of an epoch day. */
export function epochDayDate(day: number): string {
  return new Date(day * MS_PER_DAY).toISOString().slice(0, 10);
}

const localMidnight = (day: number): number => {
  const [year, month, date] = epochDayDate(day).split('-').map(Number);
  return new Date(year ?? 1970, (month ?? 1) - 1, date ?? 1).getTime();
};

/** The first local date at or after an instant. */
const localDateCeil = (ms: number): string => {
  const date = new Date(ms);
  const floor = formatLocalDate(date);
  return localMidnight(epochDay(floor)) === ms
    ? floor
    : epochDayDate(epochDay(floor) + 1);
};

export function toCalendarRangeArgs(
  range: CalendarOccurrenceQueryRange,
  eventKey?: string
): CalendarRangeCacheArgs {
  return {
    startMs: Date.parse(range.start),
    endMs: Date.parse(range.end),
    startDay: epochDay(range.startDate),
    endDay: epochDay(range.endDate),
    ...(eventKey ? { eventKey } : {}),
  };
}

/**
 * Turns uncovered spans into server fetches. A timed gap fetches its local
 * dates too; an all-day gap no timed fetch already spans fetches its own
 * local midnights. Each window proves coverage of everything it fetched.
 */
export function calendarGapWindows(
  gaps: readonly CalendarSpanWire[]
): CalendarFetchWindow[] {
  const windows: CalendarFetchWindow[] = [];
  for (const gap of gaps) {
    if (gap.kind !== 'timed') continue;
    const startDate = formatLocalDate(new Date(gap.start));
    const endDate = localDateCeil(gap.end);
    windows.push({
      input: {
        start: new Date(gap.start).toISOString(),
        end: new Date(gap.end).toISOString(),
        startDate,
        endDate,
      },
      coverage: [
        { kind: 'timed', start: gap.start, end: gap.end },
        { kind: 'allDay', start: epochDay(startDate), end: epochDay(endDate) },
      ],
    });
  }
  const fetchedDays = windows.map((window) => window.coverage[1]);
  for (const gap of gaps) {
    if (gap.kind !== 'allDay') continue;
    if (
      fetchedDays.some(
        (days) => days && days.start <= gap.start && days.end >= gap.end
      )
    ) {
      continue;
    }
    const start = localMidnight(gap.start);
    const end = localMidnight(gap.end);
    windows.push({
      input: {
        start: new Date(start).toISOString(),
        end: new Date(end).toISOString(),
        startDate: epochDayDate(gap.start),
        endDate: epochDayDate(gap.end),
      },
      coverage: [
        { kind: 'timed', start, end },
        { kind: 'allDay', start: gap.start, end: gap.end },
      ],
    });
  }
  return windows;
}

/** Per-link minimum: a page can only vouch for changes all of its reads saw. */
export function lowestWatermark(
  pages: ReadonlyArray<readonly CalendarLinkWatermarkWire[]>
): CalendarLinkWatermarkWire[] {
  const lowest = new Map<string, bigint>();
  for (const page of pages) {
    for (const { linkId, seq } of page) {
      const value = BigInt(seq);
      const current = lowest.get(linkId);
      if (current === undefined || value < current) lowest.set(linkId, value);
    }
  }
  return [...lowest].map(([linkId, seq]) => ({ linkId, seq: String(seq) }));
}

/**
 * An occurrence page the server answered that the cache did not take, such as
 * one whose write a newer foreground write superseded in the desktop cache.
 */
export class UncachedCalendarPageError extends Error {
  constructor(readonly page: CalendarOccurrencePage) {
    super('Calendar occurrence page could not be cached');
    this.name = 'UncachedCalendarPageError';
  }
}

const uncachedPage = (data: CalendarOccurrencesQuery) =>
  new UncachedCalendarPageError(data.user.calendarOccurrences);

/** Foreground page fetches written like any query response. */
export const fetchCalendarOccurrencePage: FetchCalendarOccurrencePage = async (
  input,
  signal
) =>
  (
    await fetchCached(
      CalendarOccurrencesDocument,
      { input },
      { signal, uncachedError: uncachedPage }
    )
  ).user.calendarOccurrences;

/**
 * Foreground page fetches whose request ends when their signal aborts, so a
 * week the server already answered writes no more of itself into the cache.
 */
export const fetchCalendarOccurrencePageUntilAborted: FetchCalendarOccurrencePage =
  async (input, signal) =>
    (
      await fetchCached(
        CalendarOccurrencesDocument,
        { input },
        { signal, endOnAbort: true, uncachedError: uncachedPage }
      )
    ).user.calendarOccurrences;

/** Background page fetches that hydrate without re-executing foreground queries. */
export const hydrateCalendarOccurrencePage: FetchCalendarOccurrencePage =
  async (input, signal) =>
    (
      await fetchCached(
        CalendarOccurrencesDocument,
        { input },
        { hydrateOnly: true, signal }
      )
    ).user.calendarOccurrences;

/**
 * The cache changes calendar readers refresh for. Calendar pages hydrated in
 * the background (`fetchCalendarWindow`, the streamed sync's calendar lanes)
 * count once their window commits, which publishes a cache change; a
 * hydration alone, such as one of Soup's backfill pages, shows calendar
 * readers nothing new.
 */
export const CALENDAR_CACHE_CHANGES = { includeHydration: false } as const;

/**
 * Fetches every page of one window and commits its coverage with the lowest
 * watermark any page captured, so later deltas replay what a page predates.
 * Each page request runs in `parent`, whose context an `await` would lose.
 */
export async function fetchCalendarWindow(
  host: Pick<CacheHost, 'calendarCommit'>,
  window: CalendarFetchWindow,
  fetchPage: FetchCalendarOccurrencePage,
  signal?: AbortSignal,
  parent?: Pick<Span, 'run'>
): Promise<void> {
  const generation = cacheSessionGeneration.capture();
  const watermarks: CalendarLinkWatermarkWire[][] = [];
  const sample = beginCalendarSyncStatusSample();
  let syncStatus: CalendarSyncStatus = CalendarSyncStatus.ready;
  let after: string | undefined;
  const seenCursors = new Set<string>();
  for (;;) {
    signal?.throwIfAborted();
    const input = {
      ...window.input,
      first: OCCURRENCE_PAGE_SIZE,
      ...(after ? { after } : {}),
    };
    const request = () => fetchPage(input, signal);
    const page = await (parent ? parent.run(request) : request());
    watermarks.push(page.watermark);
    if (mapCalendarSyncStatus(page.syncStatus) === CalendarSyncStatus.syncing) {
      syncStatus = CalendarSyncStatus.syncing;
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
  recordCalendarSyncStatus(syncStatus, sample);
  await host.calendarCommit(
    {
      coverage: window.coverage,
      watermark: { kind: 'merge', links: lowestWatermark(watermarks) },
    },
    generation
  );
}

const occurrenceSelection = selectRecords(
  CalendarOccurrenceItemFieldsFragmentDoc
);

/**
 * Reads the occurrence records behind range keys, one selection page at a
 * time, since a range can hold more keys than one read accepts. Once `signal`
 * aborts it selects no further page.
 */
export async function readOccurrenceRecords(
  host: Pick<CacheHost, 'readRecordsByKeys'>,
  keys: readonly string[],
  signal?: AbortSignal
) {
  const records = [];
  for (
    let index = 0;
    index < keys.length;
    index += MAX_RECORD_SELECTION_PAGE_SIZE
  ) {
    signal?.throwIfAborted();
    const page = await readRecordsByKeys(
      host,
      occurrenceSelection,
      keys.slice(index, index + MAX_RECORD_SELECTION_PAGE_SIZE)
    );
    records.push(...page.records);
  }
  return records;
}

/**
 * Reads the occurrences behind range keys. A key whose record lacks a field
 * the selection asks for, such as one cached by a build with fewer fields,
 * comes back unreadable rather than as an item.
 */
async function readOccurrenceItems(
  host: Pick<CacheHost, 'readRecordsByKeys'>,
  keys: readonly string[],
  signal?: AbortSignal
) {
  const records = await readOccurrenceRecords(host, keys, signal);
  const read = new Set(records.map(({ recordKey }) => recordKey));
  return {
    items: records.map(({ record }) => mapCalendarOccurrence(record)),
    unreadable: keys.filter((key) => !read.has(key)),
  };
}

// Unreadable keys each host already refetched, so a row the server no longer
// returns costs one request per session rather than one per read.
const refetchedUnreadable = new WeakMap<object, Set<string>>();

function claimUnreadable(host: object, keys: readonly string[]): string[] {
  let claimed = refetchedUnreadable.get(host);
  if (!claimed) {
    claimed = new Set();
    refetchedUnreadable.set(host, claimed);
  }
  const fresh = keys.filter((key) => !claimed.has(key));
  for (const key of fresh) claimed.add(key);
  return fresh;
}

function releaseUnreadable(host: object, keys: readonly string[]): void {
  const claimed = refetchedUnreadable.get(host);
  for (const key of keys) claimed?.delete(key);
}

async function fetchViewport(
  host: Pick<CacheHost, 'calendarCommit'>,
  args: CalendarRangeCacheArgs,
  fetchPage: FetchCalendarOccurrencePage,
  signal?: AbortSignal
): Promise<void> {
  for (const window of calendarGapWindows([
    { kind: 'timed', start: args.startMs, end: args.endMs },
    { kind: 'allDay', start: args.startDay, end: args.endDay },
  ])) {
    await fetchCalendarWindow(host, window, fetchPage, signal);
  }
}

/** Attempts at a viewport refetch whose pages the cache did not take. */
const VIEWPORT_REFETCH_ATTEMPTS = 3;
/**
 * The base wait before another attempt, jittered so viewports that lost to
 * the same write do not retry in step.
 */
const VIEWPORT_REFETCH_DELAY_MS = 150;

type ViewportRefetch =
  | { kind: 'refetched'; attempts: number }
  | {
      kind: 'failed';
      attempts: number;
      reason: 'uncached' | 'error';
      /** The occurrences the last attempt's pages answered. */
      fetched: CalendarOccurrencePage['nodes'];
    };

/**
 * Refetches a viewport, again when the cache did not take a page it fetched:
 * on desktop, a write that begins while a page's write waits supersedes it,
 * as one viewport's coverage commit does another's after an update.
 */
async function refetchViewport(
  host: Pick<CacheHost, 'calendarCommit'>,
  args: CalendarRangeCacheArgs,
  fetchPage: FetchCalendarOccurrencePage,
  signal?: AbortSignal
): Promise<ViewportRefetch> {
  for (let attempt = 1; ; attempt += 1) {
    const pages: CalendarOccurrencePage[] = [];
    const keepPages: FetchCalendarOccurrencePage = async (
      input,
      pageSignal
    ) => {
      try {
        const page = await fetchPage(input, pageSignal);
        pages.push(page);
        return page;
      } catch (error) {
        if (error instanceof UncachedCalendarPageError) pages.push(error.page);
        throw error;
      }
    };
    const fetched = await ResultAsync.fromPromise(
      fetchViewport(host, args, keepPages, signal),
      (error) => error
    );
    if (fetched.isOk()) return { kind: 'refetched', attempts: attempt };
    if (signal?.aborted) throw fetched.error;
    const uncached = fetched.error instanceof UncachedCalendarPageError;
    if (!uncached || attempt >= VIEWPORT_REFETCH_ATTEMPTS) {
      return {
        kind: 'failed',
        attempts: attempt,
        reason: uncached ? 'uncached' : 'error',
        fetched: pages.flatMap((page) => page.nodes),
      };
    }
    const wait = new Promise<void>((resolve) =>
      setTimeout(
        resolve,
        VIEWPORT_REFETCH_DELAY_MS * attempt * (0.5 + Math.random())
      )
    );
    await (signal ? untilAborted(wait, signal) : wait);
  }
}

/**
 * The fetched occurrences a read could not read. What it could read stays as
 * the cache holds it: a response the cache refused may predate a write the
 * cache has since taken.
 */
function fetchedUnreadable(
  fetched: CalendarOccurrencePage['nodes'],
  unreadable: readonly string[]
) {
  const missing = new Set(unreadable);
  return fetched
    .filter((node) => missing.has(`${node.__typename}:${node.id}`))
    .map(mapCalendarOccurrence);
}

/**
 * Reads a covered viewport's occurrences. When the current build cannot read
 * some of them, the viewport is refetched, rewriting them with every field it
 * selects, as any cache miss goes to the network. A failed refetch answers
 * with what was readable and the server's answer for the rest, so a view never
 * leaves out an occurrence it fetched.
 */
async function readViewportItems(
  host: Pick<
    CacheHost,
    'calendarRange' | 'calendarCommit' | 'readRecordsByKeys'
  >,
  args: CalendarRangeCacheArgs,
  occurrenceKeys: readonly string[],
  fetchPage: FetchCalendarOccurrencePage,
  signal?: AbortSignal
): Promise<CalendarOccurrencesData['items'] | 'unsupported'> {
  const read = await readOccurrenceItems(host, occurrenceKeys, signal);
  // A read nothing waits for any more refetches nothing.
  signal?.throwIfAborted();
  const unreadable = claimUnreadable(host, read.unreadable);
  if (unreadable.length === 0) return read.items;
  return Telemetry.span(
    'calendar.refetch_unreadable_occurrences',
    async (span) => {
      span.setAttr('calendar.cache.unreadable_count', unreadable.length);
      const refetch = await ResultAsync.fromPromise(
        refetchViewport(host, args, fetchPage, signal),
        (error) => error
      );
      if (refetch.isErr()) {
        releaseUnreadable(host, unreadable);
        throw refetch.error;
      }
      span.setAttr('calendar.cache.refetch_attempts', refetch.value.attempts);
      if (refetch.value.kind === 'failed') {
        // A later read retries what this one could not refetch.
        releaseUnreadable(host, unreadable);
        span.setAttr('calendar.cache.refetch_outcome', 'failed');
        span.setAttr('calendar.cache.refetch_failure', refetch.value.reason);
        const answered = fetchedUnreadable(
          refetch.value.fetched,
          read.unreadable
        );
        span.setAttr('calendar.cache.fetched_count', answered.length);
        span.error('Refetching unreadable calendar occurrences failed');
        return [...read.items, ...answered];
      }
      // What the refetch read is committed; a read nothing waits for any
      // more reads none of it back.
      signal?.throwIfAborted();
      const result = await host.calendarRange(args);
      if (result.kind === 'unsupported') return 'unsupported';
      const reread = await readOccurrenceItems(
        host,
        result.occurrenceKeys,
        signal
      );
      span.setAttr('calendar.cache.refetch_outcome', 'refetched');
      span.setAttr(
        'calendar.cache.still_unreadable_count',
        reread.unreadable.length
      );
      return reread.items;
    }
  );
}

/**
 * A starting host's first calendar read, shared until it settles: a starting
 * host gets one read, not one per viewport. A first read that fails rejects
 * every viewport waiting on it with its error.
 */
type FirstRead = {
  /** The host's first answer, however late it comes. */
  answer: Promise<CalendarRangeCacheResult>;
  /**
   * That answer within the startup wait, else `not-ready`: once the wait has
   * passed, later viewports read the server at once.
   */
  bounded: Promise<CalendarRangeCacheResult | 'not-ready'>;
};

const firstReads = new WeakMap<object, FirstRead>();

/**
 * A starting host that has not answered within the startup wait. `later`
 * reads the viewport once the host answers, for when the server cannot answer
 * either; nothing reads it otherwise. Once `stop` aborts (the query cancelled,
 * or its wait for the cache ended) it reads nothing more.
 */
interface NotReady<T> {
  kind: 'not-ready';
  later: (stop?: AbortSignal) => Promise<T>;
}

export type CalendarRangeRead =
  | { kind: 'range'; data: CalendarOccurrencesData }
  /**
   * The cache may be older than what the server already showed or than a
   * change it was told of. `older` is what it holds for a covered week, for
   * when the server cannot answer either.
   */
  | { kind: 'behind'; older?: CalendarOccurrencesData }
  | { kind: 'unsupported' }
  | NotReady<CalendarRangeRead>;

type TraceSpan = Pick<Span, 'setAttr'>;

type CalendarRangeAnswer = Extract<CalendarRangeCacheResult, { kind: 'range' }>;

/**
 * A read brought as far forward as the cache can come: the range to answer
 * with, or `behind` with the newest range read, for when the direct read
 * fails too.
 */
type BroughtForward =
  | { kind: 'current'; range: CalendarRangeCacheResult }
  | { kind: 'behind'; older: CalendarRangeAnswer };

type RangeHost = Pick<
  CacheHost,
  | 'calendarRange'
  | 'calendarCommit'
  | 'readRecordsByKeys'
  | 'disabled'
  | 'isReady'
  | 'whenReady'
>;

type RangeReadOptions = {
  fetchPage?: FetchCalendarOccurrencePage;
  signal?: AbortSignal;
  headStartMs?: number;
  sync?: Pick<CalendarSyncController, 'caughtUp' | 'catchUp'>;
  span?: TraceSpan;
  /**
   * A host whose engine has not opened answers `not-ready` at once instead of
   * queueing a read behind its startup (the phone apps, whose cache startup
   * can take minutes).
   */
  skipUnopened?: boolean;
};

/** The host's first answer if it comes within the read deadline. */
async function withinStartup(
  answer: Promise<CalendarRangeCacheResult>,
  ms: number
): Promise<CalendarRangeCacheResult | 'not-ready'> {
  const result = await withinReadDeadline(answer, ms);
  return result === 'deadline' ? 'not-ready' : result;
}

/**
 * Share the unanswered host's startup wait (the read deadline, in visible
 * time) across concurrent viewports. Each caller then reads its own range; an
 * expired startup falls back immediately. A caller cancelled while it waited
 * reads no range. With `skipUnopened`, a host whose engine has not opened
 * answers `not-ready` at once, and reads its range only once it opens, for a
 * viewport the server could not answer either.
 */
async function askCalendarRange(
  host: Pick<CacheHost, 'calendarRange' | 'disabled' | 'isReady' | 'whenReady'>,
  args: CalendarRangeCacheArgs,
  headStartMs: number,
  signal: AbortSignal | undefined,
  skipUnopened: boolean
): Promise<CalendarRangeCacheResult | NotReady<CalendarRangeCacheResult>> {
  if (skipUnopened && !cacheHostOpen(host)) {
    return {
      kind: 'not-ready',
      later: async (stop = signal) => {
        const opened = host.whenReady?.() ?? Promise.resolve();
        await (stop ? untilAborted(opened, stop) : opened);
        if (!cacheHostOpen(host)) throw new Error('Cache host did not open');
        const result = await host.calendarRange(args);
        if (result.kind === 'range') markCalendarCacheAnswered(host);
        return result;
      },
    };
  }
  if (calendarCacheAnswered(host)) return host.calendarRange(args);
  const pending = firstReads.get(host);
  if (pending) {
    const ownRange = async (stop = signal) => {
      const first = await pending.answer;
      // An engine without calendar ranges is one for every viewport.
      if (first.kind === 'unsupported') return first;
      stop?.throwIfAborted();
      return host.calendarRange(args);
    };
    if ((await pending.bounded) === 'not-ready')
      return { kind: 'not-ready', later: ownRange };
    return ownRange();
  }
  const answer = Promise.resolve().then(
    async (): Promise<CalendarRangeCacheResult> => {
      try {
        const result = await host.calendarRange(args);
        if (result.kind === 'range') markCalendarCacheAnswered(host);
        return result;
      } finally {
        // A failed first read leaves the host unanswered: its viewports read
        // the server with its error, and the next read asks again.
        firstReads.delete(host);
      }
    }
  );
  const bounded = withinStartup(answer, headStartMs);
  firstReads.set(host, { answer, bounded });
  const first = await bounded;
  if (first === 'not-ready') return { kind: 'not-ready', later: () => answer };
  return first;
}

/**
 * Brings a cache that was `behind` forward before a read answers, or says to
 * answer as first read (`as-read`). A week a pending write shaped
 * (`pending-write`) starts no delta, which the write is not in yet.
 */
async function catchUpBeforeAnswering(
  result: CalendarRangeAnswer,
  behind: boolean,
  options: {
    sync?: Pick<CalendarSyncController, 'catchUp'>;
    span?: TraceSpan;
  }
): Promise<CalendarCatchUp | 'as-read' | 'pending-write'> {
  if (!behind) return 'as-read';
  if (result.optimistic) {
    options.span?.setAttr('calendar.read.pending_write', true);
    return 'pending-write';
  }
  if (!options.sync) return 'current';
  // Stays on a read whose deadline passes while the delta runs.
  options.span?.setAttr('calendar.read.catch_up', 'waiting');
  const catchUp = await options.sync.catchUp();
  options.span?.setAttr('calendar.read.catch_up', catchUp);
  return catchUp;
}

/**
 * Answers a viewport from the cache, fetching only spans never fetched and,
 * once per key, viewports whose cached occurrences cannot be read. When the
 * cache may be older than a direct answer already on screen or a change it was
 * told of, `sync` brings it forward first; a cache it cannot bring forward
 * answers `behind`. A week a pending write shaped answers from the cache
 * without catching up: the server cannot show the write, and its settle
 * refreshes the week. Read again, a week the write no longer shapes catches up
 * as any other does.
 */
export async function readCalendarRange(
  host: RangeHost,
  range: CalendarOccurrenceQueryRange,
  options: RangeReadOptions = {}
): Promise<CalendarRangeRead> {
  const args = toCalendarRangeArgs(range);
  // Asked before the first read: a delta finishing during that read leaves
  // the read older than the cache it reports as caught up.
  const behind = options.sync ? !options.sync.caughtUp() : false;
  const first = await askCalendarRange(
    host,
    args,
    options.headStartMs ?? CACHE_READ_DEADLINE_MS,
    options.signal,
    options.skipUnopened ?? false
  );
  if (first.kind === 'not-ready') {
    const { later } = first;
    return {
      kind: 'not-ready',
      later: async (stop) => {
        const late = await later(stop);
        // A read nothing waits for any more starts no delta or fetch.
        stop?.throwIfAborted();
        return answerRange(host, args, late, behind, {
          ...options,
          ...(stop ? { signal: stop } : {}),
        });
      },
    };
  }
  return answerRange(host, args, first, behind, options);
}

/**
 * The viewport from the host's first answer to this read, which `behindBefore`
 * says was asked of a cache behind what the server showed.
 */
async function answerRange(
  host: RangeHost,
  args: CalendarRangeCacheArgs,
  first: CalendarRangeCacheResult,
  behindBefore: boolean,
  options: RangeReadOptions
): Promise<CalendarRangeRead> {
  if (first.kind === 'unsupported') return { kind: 'unsupported' };
  // A first answer that comes once nothing waits for it starts no delta.
  options.signal?.throwIfAborted();
  const forward = await bringForward(host, args, first, behindBefore, options);
  // A read nothing waits for any more fetches none of the gaps that shows.
  options.signal?.throwIfAborted();
  if (forward.kind === 'behind') {
    return olderRange(host, forward.older, options.signal);
  }
  let result = forward.range;
  if (result.kind === 'unsupported') return { kind: 'unsupported' };
  const fetchPage = options.fetchPage ?? fetchCalendarOccurrencePage;
  if (result.gaps.length > 0) {
    for (const window of calendarGapWindows(result.gaps)) {
      await fetchCalendarWindow(host, window, fetchPage, options.signal);
    }
    // A page that answered commits its coverage; a read nothing waits for
    // any more reads none of it back.
    options.signal?.throwIfAborted();
    result = await host.calendarRange(args);
    if (result.kind === 'unsupported') return { kind: 'unsupported' };
  }
  const items = await readViewportItems(
    host,
    args,
    result.occurrenceKeys,
    fetchPage,
    options.signal
  );
  if (items === 'unsupported') return { kind: 'unsupported' };
  return { kind: 'range', data: { items, syncStatus: latestSyncStatus } };
}

/**
 * Brings `read` forward when the cache was behind what the server showed,
 * before it (`behindBefore`) or since.
 */
async function bringForward(
  host: RangeHost,
  args: CalendarRangeCacheArgs,
  read: CalendarRangeAnswer,
  behindBefore: boolean,
  options: RangeReadOptions
): Promise<BroughtForward> {
  // Another viewport can show the server while this read waits for its
  // answer, ready host or starting, which the cache may not hold yet.
  const behind =
    behindBefore || (options.sync ? !options.sync.caughtUp() : false);
  const catchUp = await catchUpBeforeAnswering(read, behind, options);
  if (options.signal?.aborted) throw options.signal.reason;
  if (catchUp === 'pending-write') {
    return bringPendingWriteForward(host, args, read, options);
  }
  const range = await match(catchUp)
    .with('as-read', () => read)
    // The cache moved on since the read whenever it was behind then.
    .with('current', 'held', 'retried', () => host.calendarRange(args))
    .with('behind', () => undefined)
    .exhaustive(() => undefined);
  return range ? { kind: 'current', range } : { kind: 'behind', older: read };
}

/**
 * A week a pending write shaped, read again: the cache can move on while the
 * first read is out (a failed write rolled back, another viewport fetched
 * coverage). A second read that fails answers with the first, which shows the
 * write; the server's answer does not. A second read the write no longer
 * shapes (it settled or rolled back) is brought forward like any other.
 */
async function bringPendingWriteForward(
  host: RangeHost,
  args: CalendarRangeCacheArgs,
  first: CalendarRangeAnswer,
  options: RangeReadOptions
): Promise<BroughtForward> {
  // Asked before the second read, as before the first.
  const behind = options.sync ? !options.sync.caughtUp() : false;
  const again = await readPendingWriteAgain(host, args, first, options.span);
  if (again.kind === 'unsupported' || again.optimistic) {
    return { kind: 'current', range: again };
  }
  options.span?.setAttr('calendar.read.pending_write_reread', 'settled');
  options.signal?.throwIfAborted();
  // A read no write shapes never answers `pending-write`, so this ends.
  return bringForward(host, args, again, behind, options);
}

/** The week read again, or the first read when that fails. */
async function readPendingWriteAgain(
  host: RangeHost,
  args: CalendarRangeCacheArgs,
  first: CalendarRangeAnswer,
  span: TraceSpan | undefined
): Promise<CalendarRangeCacheResult> {
  try {
    return await host.calendarRange(args);
  } catch {
    span?.setAttr('calendar.read.pending_write_reread', 'failed');
    return first;
  }
}

/**
 * A read the server answers first, so it fetches nothing: a covered week keeps
 * what the cache holds in case the server read fails, and a week with gaps
 * keeps nothing. Once `signal` aborts it selects no further page of that week.
 */
async function olderRange(
  host: Pick<CacheHost, 'readRecordsByKeys'>,
  range: CalendarRangeAnswer,
  signal: AbortSignal | undefined
): Promise<CalendarRangeRead> {
  if (range.gaps.length > 0) return { kind: 'behind' };
  const { items } = await readOccurrenceItems(
    host,
    range.occurrenceKeys,
    signal
  );
  return { kind: 'behind', older: { items, syncStatus: latestSyncStatus } };
}

import { cacheSessionGeneration } from '@graphql-cache/session-generation';
