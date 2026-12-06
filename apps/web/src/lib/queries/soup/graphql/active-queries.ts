import type { QueryRevalidation } from '@graphql-cache/exchange/optimistic';
import { cacheSessionGeneration } from '@graphql-cache/session-generation';
import type { TraceContext } from '@macro-inc/observability';
import { hashKey } from '@tanstack/solid-query';
import { type Client, createRequest } from '@urql/core';
import type { SoupLiveRecord } from './create-soup-live-query';
import { type FEED_SORT_METHODS, soupInputSortsBy } from './input-readers';
import { forgetSoupNetworkAnswers } from './network-freshness';

/**
 * How a reader's refresh ended. A reader that stopped reading before the
 * server answered it (disabled, paused) has not read again: a caller that
 * must see the server's answer counts it as not refreshed while it reads.
 * A reader that reports nothing answered.
 */
export type GraphqlSoupRefreshOutcome = 'answered' | 'unanswered';

/**
 * Whether a list could show an inserted row: `unanswered` when the cache
 * failed or timed out saying whether it evaluates the list's filters.
 */
export type GraphqlSoupInsertAnswer = boolean | 'unanswered';

export type ActiveGraphqlSoupQuery = {
  isEnabled: () => boolean;
  refresh: (trace?: TraceContext) => Promise<GraphqlSoupRefreshOutcome | void>;
  /** The list's GraphQL input (`{ initial }`, flat or grouped), which scoped
   * refreshes read to pick their lists. */
  input?: () => unknown;
  /** Reads the list's first page again in `trace`, and later pages only where
   * it moved their start; false when it read nothing (a grouped list, a list
   * not fetching). Once `signal` aborts, a read still waiting sends nothing. */
  refreshFirstPage?: (
    trace: TraceContext,
    signal?: AbortSignal
  ) => Promise<boolean>;
  /** The normalized cache keeps this list's rows and membership current. */
  cacheMaintained?: () => boolean;
  /** Whether the list shows the row with this `soupItemKey` key. */
  holds?: (key: string) => boolean;
  /** The record a Mail list renders from the cache for the row with this
   * key; other lists, and a list showing any server-backed row, have none. */
  shownRecord?: (key: string) => SoupLiveRecord | undefined;
  /** The identity this list takes inserted rows under, while it takes them. */
  insertTarget?: () => string | undefined;
  /** Whether the list could show an inserted row with this key. */
  takesInserts?: (key: string) => Promise<GraphqlSoupInsertAnswer>;
};

const activeQueries = new Set<ActiveGraphqlSoupQuery>();
/** How a reader's refresh ended, and the scope it read when the caller tracks scopes. */
type RefreshResult = Promise<{
  outcome: GraphqlSoupRefreshOutcome | void;
  scope: string | undefined;
}>;
type ReaderRefresh = {
  generation: number;
  session: string;
  inFlight: RefreshResult;
  followUp?: RefreshResult;
  followUpTrace?: TraceContext;
};
const readerRefreshes = new Map<ActiveGraphqlSoupQuery, ReaderRefresh>();
let refreshGeneration = 0;

async function runReaderRefresh(
  query: ActiveGraphqlSoupQuery,
  generation: number,
  trackScope: boolean,
  trace?: TraceContext
): RefreshResult {
  try {
    const scope = trackScope ? queryScope(query) : undefined;
    const outcome = await (trace
      ? trace.run(() => query.refresh(trace))
      : query.refresh());
    return { outcome, scope };
  } finally {
    if (readerRefreshes.get(query)?.generation === generation)
      readerRefreshes.delete(query);
  }
}

/** One refresh per reader at a time. A request made while one is in flight
 * shares a single follow-up that starts after it, so each caller still gets a
 * fetch issued after its write instead of a burst of chain refetches. */
async function refreshReader(
  query: ActiveGraphqlSoupQuery,
  trackScope: boolean,
  trace?: TraceContext
): RefreshResult {
  const session = cacheSessionGeneration.capture();
  const current = readerRefreshes.get(query);
  if (current?.session === session) {
    current.followUpTrace ??= trace;
    current.followUp ??= refreshAfter(current, query, session);
    return current.followUp;
  }
  const generation = ++refreshGeneration;
  const inFlight = runReaderRefresh(query, generation, trackScope, trace);
  readerRefreshes.set(query, { generation, session, inFlight });
  return inFlight;
}

async function refreshAfter(
  previous: ReaderRefresh,
  query: ActiveGraphqlSoupQuery,
  session: string
): RefreshResult {
  try {
    await previous.inFlight;
  } catch {
    // The follow-up runs whether or not the refresh it waited on succeeded.
  }
  if (!cacheSessionGeneration.isCurrent(session))
    throw new Error('GraphQL Soup refresh belongs to a retired session');
  // Recovery can join a follow-up queued by a best-effort refresh.
  return refreshReader(query, true, previous.followUpTrace);
}

const queryScope = (query: ActiveGraphqlSoupQuery) =>
  hashKey([query.input?.()]);
const revalidationSources = new Set<{
  queries: () => readonly QueryRevalidation[];
  client?: () => Pick<Client, 'query'>;
  cacheMaintained?: () => boolean;
  filters?: () => unknown;
}>();

/** Each reader supplies its enabled, loaded pages for durable mutation replay. */
export function registerGraphqlSoupRevalidations(
  queries: () => readonly QueryRevalidation[],
  client?: () => Pick<Client, 'query'>,
  /** The normalized cache keeps these pages current (see FE-58). */
  cacheMaintained?: () => boolean,
  filters?: () => unknown
): () => void {
  const source = { queries, client, cacheMaintained, filters };
  revalidationSources.add(source);
  return () => revalidationSources.delete(source);
}

/** Snapshot query descriptors without fetching or waiting on the cache.
 * `unmaintainedOnly` keeps the pages the cache cannot keep current: the only
 * ones a write that updates the cache still has to read again. */
export function getActiveGraphqlSoupRevalidations(
  client?: Pick<Client, 'query'>,
  options: {
    unmaintainedOnly?: boolean | ((query: QueryRevalidation) => boolean);
    where?: (filters: unknown) => boolean;
    /** Leaves out sources whose filters match; one that declares no filters
     * stays, since nothing says what it lists. */
    skipWhere?: (filters: unknown) => boolean;
  } = {}
): QueryRevalidation[] {
  // Asked for by a write: lists that mount after it read the server again.
  forgetSoupNetworkAnswers();
  const queries = new Map<number, QueryRevalidation>();
  for (const source of revalidationSources) {
    if (client && source.client && source.client() !== client) continue;
    const maintained = options.unmaintainedOnly && source.cacheMaintained?.();
    if (maintained && options.unmaintainedOnly === true) continue;
    if (options.where && (!source.filters || !options.where(source.filters())))
      continue;
    if (
      options.skipWhere &&
      source.filters &&
      options.skipWhere(source.filters())
    )
      continue;
    for (const query of source.queries()) {
      if (
        maintained &&
        typeof options.unmaintainedOnly === 'function' &&
        options.unmaintainedOnly(query)
      )
        continue;
      queries.set(createRequest(query.document, query.variables).key, query);
    }
  }
  return [...queries.values()];
}

/** The pages a write that updates the normalized cache still reads again. */
export const getUnmaintainedGraphqlSoupRevalidations = () =>
  getActiveGraphqlSoupRevalidations(undefined, { unmaintainedOnly: true });

/** Check coverage of a pushed row's mounted page without invalidating other reads. */
export function cacheMaintainsGraphqlSoupPage(
  client: Pick<Client, 'query'>,
  query: QueryRevalidation
): boolean {
  const key = createRequest(query.document, query.variables).key;
  let found = false;
  for (const source of revalidationSources) {
    if (source.client && source.client() !== client) continue;
    const ownsPage = source
      .queries()
      .some((page) => createRequest(page.document, page.variables).key === key);
    if (!ownsPage) continue;
    if (!source.cacheMaintained?.()) return false;
    found = true;
  }
  return found;
}

/** Read one list again for a write, logging rather than throwing a failure. */
async function refreshForWrite(query: ActiveGraphqlSoupQuery): Promise<void> {
  forgetSoupNetworkAnswers();
  try {
    await refreshReader(query, false);
  } catch (error) {
    console.error('[graphql-soup] failed to refresh active query', error);
  }
}

/** The mounted lists sorted by a feed that do not show a row. */
export type GraphqlSoupFeedLists = {
  /** Lists that show the row once it is inserted, by insert target, and
   * those the cache could not say about (`unanswered`), which then show it
   * if their live read of the row matches. */
  targets: readonly {
    target: string;
    unanswered: boolean;
    refresh: () => Promise<void>;
  }[];
  /** Lists only their next page can show the row in: grouped lists, lists
   * whose filters exclude its kind or that the cache says it cannot
   * evaluate. */
  others: readonly (() => Promise<void>)[];
};

/**
 * The mounted, enabled lists sorted by `feed` that do not show the row
 * with `key`, split by whether an insert can show it there.
 */
export async function graphqlSoupFeedLists(
  feed: keyof typeof FEED_SORT_METHODS,
  key: string
): Promise<GraphqlSoupFeedLists> {
  const lists = await Promise.all(
    [...activeQueries].map(async (query) => {
      if (!query.isEnabled()) return;
      if (!soupInputSortsBy(query.input?.(), feed)) return;
      if (query.holds?.(key) === true) return;
      const target = query.insertTarget?.();
      const answer =
        target === undefined
          ? false
          : ((await query.takesInserts?.(key)) ?? false);
      return { target: answer === false ? undefined : target, answer, query };
    })
  );
  const targets: {
    target: string;
    unanswered: boolean;
    refresh: () => Promise<void>;
  }[] = [];
  const others: (() => Promise<void>)[] = [];
  for (const list of lists) {
    if (!list) continue;
    const refresh = () => refreshForWrite(list.query);
    if (list.target === undefined) others.push(refresh);
    else
      targets.push({
        target: list.target,
        unanswered: list.answer === 'unanswered',
        refresh,
      });
  }
  return { targets, others };
}

/** How many lists a first-page pass read, and how many of those reads failed. */
export type GraphqlSoupFirstPagesRead = { read: number; failed: number };

/**
 * Reads the first page of each mounted, enabled list whose input matches
 * `where` once more, in `trace`; later pages only where the new first page
 * moved their start. A failed read is logged and counted, never thrown.
 */
export async function refreshActiveGraphqlSoupFirstPages(
  where: (input: unknown) => boolean,
  trace: TraceContext,
  signal?: AbortSignal
): Promise<GraphqlSoupFirstPagesRead> {
  const outcomes = await Promise.all(
    [...activeQueries].map(async (query) => {
      if (!query.isEnabled() || !where(query.input?.())) return 'skipped';
      try {
        return (await query.refreshFirstPage?.(trace, signal))
          ? 'read'
          : 'skipped';
      } catch (error) {
        console.error('[graphql-soup] failed to refresh a first page', error);
        return 'failed';
      }
    })
  );
  const failed = outcomes.filter((outcome) => outcome === 'failed').length;
  const read = outcomes.filter((outcome) => outcome === 'read').length;
  return { read: read + failed, failed };
}

/** The record a mounted, enabled Mail list renders from the cache for the
 * row with `key`. */
export function shownGraphqlSoupRecord(
  key: string
): SoupLiveRecord | undefined {
  for (const query of activeQueries) {
    if (!query.isEnabled()) continue;
    const record = query.shownRecord?.(key);
    if (record) return record;
  }
  return undefined;
}

/** Registers a mounted GraphQL Soup query for mutation-driven revalidation. */
export function registerActiveGraphqlSoupQuery(
  query: ActiveGraphqlSoupQuery
): () => void {
  activeQueries.add(query);
  return () => activeQueries.delete(query);
}

/** Refresh enabled list readers.
 * Strict callers may only release optimistic state after every applicable reader
 * succeeded: a reader that stopped before its answer and reads again has not.
 * Other callers retain the existing best-effort behavior.
 */
export async function refreshActiveGraphqlSoupQueries(
  options: {
    throwOnError?: boolean;
    /** Only refresh list readers whose GraphQL input (`{ initial }`) matches;
     * the reader is passed too, for what it shows. */
    where?: (input: unknown, query: ActiveGraphqlSoupQuery) => boolean;
    /** Skip lists the cache keeps current: the write already updated them. */
    unmaintainedOnly?: boolean;
    /** Successful readers from earlier attempts of the same recovery. */
    refreshed?: WeakMap<ActiveGraphqlSoupQuery, string>;
    /** Parent retained across waits for an earlier reader refresh. */
    trace?: TraceContext;
  } = {}
): Promise<void> {
  forgetSoupNetworkAnswers();
  const applicable = (query: ActiveGraphqlSoupQuery) => {
    if (!query.isEnabled()) return false;
    if (options.unmaintainedOnly && query.cacheMaintained?.()) return false;
    return !options.where || options.where(query.input?.(), query);
  };
  const refreshed =
    options.refreshed ?? new WeakMap<ActiveGraphqlSoupQuery, string>();
  const scopeOf = options.refreshed ? queryScope : () => '';
  await Promise.all(
    [...activeQueries].map(async (query) => {
      if (!applicable(query)) return;
      const scope = scopeOf(query);
      if (refreshed.get(query) === scope) return;
      try {
        const { outcome, scope: dispatchedScope } = await refreshReader(
          query,
          options.refreshed !== undefined,
          options.trace
        );
        if (outcome === 'unanswered') return;
        if (!options.refreshed) refreshed.set(query, '');
        else if (dispatchedScope !== undefined)
          refreshed.set(query, dispatchedScope);
      } catch (error) {
        console.error('[graphql-soup] failed to refresh active query', error);
      }
    })
  );
  // A reader enabled/registered during this pass also needs a fresh result.
  // Conversely, a failed reader that unmounted no longer blocks completion.
  if (
    options.throwOnError &&
    [...activeQueries].some(
      (query) => applicable(query) && refreshed.get(query) !== scopeOf(query)
    )
  ) {
    throw new Error(
      'GraphQL Soup revalidation did not succeed for every active query'
    );
  }
}
