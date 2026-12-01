import type { QueryRevalidation } from '@graphql-cache/exchange/optimistic';
import type { TraceContext } from '@macro-inc/observability';
import { type Client, createRequest } from '@urql/core';
import { forgetSoupNetworkAnswers } from './network-freshness';

/** An explicit mutation target; detail readers opt out of generic list refreshes. */
export type GraphqlSoupRefreshTarget = {
  kind: 'email-archive';
  threadId: string;
};

/**
 * Whether a list could show an inserted row: `unanswered` when the cache
 * failed or timed out saying whether it evaluates the list's filters.
 */
export type GraphqlSoupInsertAnswer = boolean | 'unanswered';

type ActiveGraphqlSoupQuery = {
  isEnabled: () => boolean;
  refresh: () => Promise<void>;
  /** Only refresh this reader for its matching mutation, never for broad Soup work. */
  target?: () => GraphqlSoupRefreshTarget;
  /** REST-shaped filters with optional sort/group inputs for scoped list refreshes. */
  body?: () => unknown;
  /** Reads the list's loaded first page again in `trace`; false when it read
   * nothing (a grouped list, a list not fetching). */
  refreshFirstPage?: (trace: TraceContext) => Promise<boolean>;
  /** The normalized cache keeps this list's rows and membership current. */
  cacheMaintained?: () => boolean;
  /** The list never shows, filters or sorts by notification or read state. */
  ignoresNotifications?: () => boolean;
  /** Whether the list shows the row with this `soupItemKey` key. */
  holds?: (key: string) => boolean;
  /** The identity this list takes inserted rows under, while it takes them. */
  insertTarget?: () => string | undefined;
  /** Whether the list could show an inserted row with this key. */
  takesInserts?: (key: string) => Promise<GraphqlSoupInsertAnswer>;
};

/** Whether a registered list body is sorted by `sortMethod`. */
export function soupBodySortsBy(body: unknown, sortMethod: string): boolean {
  if (typeof body !== 'object' || body === null || !('params' in body))
    return false;
  const { params } = body;
  return (
    typeof params === 'object' &&
    params !== null &&
    'sort_method' in params &&
    params.sort_method === sortMethod
  );
}

const activeQueries = new Set<ActiveGraphqlSoupQuery>();
type ReaderRefresh = {
  generation: number;
  inFlight: Promise<void>;
  followUp?: Promise<void>;
};
const readerRefreshes = new Map<ActiveGraphqlSoupQuery, ReaderRefresh>();
let refreshGeneration = 0;

async function runReaderRefresh(
  query: ActiveGraphqlSoupQuery,
  generation: number
): Promise<void> {
  try {
    await query.refresh();
  } finally {
    if (readerRefreshes.get(query)?.generation === generation)
      readerRefreshes.delete(query);
  }
}

/** One refresh per reader at a time. A request made while one is in flight
 * shares a single follow-up that starts after it, so each caller still gets a
 * fetch issued after its write instead of a burst of chain refetches. */
async function refreshReader(query: ActiveGraphqlSoupQuery): Promise<void> {
  const current = readerRefreshes.get(query);
  if (current) {
    current.followUp ??= refreshAfter(current.inFlight, query);
    return current.followUp;
  }
  const generation = ++refreshGeneration;
  const inFlight = runReaderRefresh(query, generation);
  readerRefreshes.set(query, { generation, inFlight });
  return inFlight;
}

async function refreshAfter(
  inFlight: Promise<void>,
  query: ActiveGraphqlSoupQuery
): Promise<void> {
  try {
    await inFlight;
  } catch {
    // The follow-up runs whether or not the refresh it waited on succeeded.
  }
  return refreshReader(query);
}
const revalidationSources = new Set<{
  queries: () => readonly QueryRevalidation[];
  client?: () => Pick<Client, 'query'>;
  cacheMaintained?: () => boolean;
}>();

/** Each reader supplies its enabled, loaded pages for durable mutation replay. */
export function registerGraphqlSoupRevalidations(
  queries: () => readonly QueryRevalidation[],
  client?: () => Pick<Client, 'query'>,
  /** The normalized cache keeps these pages current (see FE-58). */
  cacheMaintained?: () => boolean
): () => void {
  const source = { queries, client, cacheMaintained };
  revalidationSources.add(source);
  return () => revalidationSources.delete(source);
}

/** Snapshot query descriptors without fetching or waiting on the cache.
 * `unmaintainedOnly` keeps the pages the cache cannot keep current: the only
 * ones a write that updates the cache still has to read again. */
export function getActiveGraphqlSoupRevalidations(
  client?: Pick<Client, 'query'>,
  options: { unmaintainedOnly?: boolean } = {}
): QueryRevalidation[] {
  // Asked for by a write: lists that mount after it read the server again.
  forgetSoupNetworkAnswers();
  const queries = new Map<number, QueryRevalidation>();
  for (const source of revalidationSources) {
    if (client && source.client && source.client() !== client) continue;
    if (options.unmaintainedOnly && source.cacheMaintained?.()) continue;
    for (const query of source.queries()) {
      queries.set(createRequest(query.document, query.variables).key, query);
    }
  }
  return [...queries.values()];
}

/** The pages a write that updates the normalized cache still reads again. */
export const getUnmaintainedGraphqlSoupRevalidations = () =>
  getActiveGraphqlSoupRevalidations(undefined, { unmaintainedOnly: true });

/** Read one list again for a write, logging rather than throwing a failure. */
async function refreshForWrite(query: ActiveGraphqlSoupQuery): Promise<void> {
  forgetSoupNetworkAnswers();
  try {
    await refreshReader(query);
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
 * The mounted, enabled lists sorted by `sortMethod` that do not show the row
 * with `key`, split by whether an insert can show it there.
 */
export async function graphqlSoupFeedLists(
  sortMethod: string,
  key: string
): Promise<GraphqlSoupFeedLists> {
  const lists = await Promise.all(
    [...activeQueries].map(async (query) => {
      if (!query.isEnabled() || query.target) return;
      if (!soupBodySortsBy(query.body?.(), sortMethod)) return;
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
 * Reads the loaded first page of each mounted, enabled list whose filters
 * match `where` once more, in `trace`, leaving their later pages as they are.
 * Detail readers are left alone. A failed read is logged and counted, never
 * thrown.
 */
export async function refreshActiveGraphqlSoupFirstPages(
  where: (body: unknown) => boolean,
  trace: TraceContext
): Promise<GraphqlSoupFirstPagesRead> {
  const outcomes = await Promise.all(
    [...activeQueries].map(async (query) => {
      if (!query.isEnabled() || query.target || !where(query.body?.()))
        return 'skipped';
      try {
        return (await query.refreshFirstPage?.(trace)) ? 'read' : 'skipped';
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

/** Registers a mounted GraphQL Soup query for mutation-driven revalidation. */
export function registerActiveGraphqlSoupQuery(
  query: ActiveGraphqlSoupQuery
): () => void {
  activeQueries.add(query);
  return () => activeQueries.delete(query);
}

/** Refresh enabled list readers and any explicitly targeted detail readers.
 * Strict callers may only release optimistic state after every applicable reader
 * succeeded. Other callers retain the existing best-effort behavior.
 */
export async function refreshActiveGraphqlSoupQueries(
  options: {
    throwOnError?: boolean;
    target?: GraphqlSoupRefreshTarget;
    /** Only refresh list readers whose filters or sort/group inputs match. */
    where?: (body: unknown) => boolean;
    /** Skip lists the cache keeps current: the write already updated them. */
    unmaintainedOnly?: boolean;
    /** The write changed only notification or read state. */
    notificationsOnly?: boolean;
  } = {}
): Promise<void> {
  forgetSoupNetworkAnswers();
  const applicable = (query: ActiveGraphqlSoupQuery) => {
    if (!query.isEnabled()) return false;
    if (options.unmaintainedOnly && query.cacheMaintained?.()) return false;
    if (options.notificationsOnly && query.ignoresNotifications?.())
      return false;
    if (options.where && !options.where(query.body?.())) return false;
    if (!query.target) return true;
    const target = query.target();
    return (
      target.kind === options.target?.kind &&
      target.threadId === options.target.threadId
    );
  };
  const refreshed = new Set<ActiveGraphqlSoupQuery>();
  await Promise.all(
    [...activeQueries].map(async (query) => {
      if (!applicable(query)) return;
      try {
        await refreshReader(query);
        refreshed.add(query);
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
      (query) => applicable(query) && !refreshed.has(query)
    )
  ) {
    throw new Error(
      'GraphQL Soup revalidation did not succeed for every active query'
    );
  }
}
