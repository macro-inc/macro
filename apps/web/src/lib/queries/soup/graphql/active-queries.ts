import type { QueryRevalidation } from '@graphql-cache/exchange/optimistic';
import { cacheSessionGeneration } from '@graphql-cache/session-generation';
import type { TraceContext } from '@macro-inc/observability';
import { hashKey } from '@tanstack/solid-query';
import { type Client, createRequest } from '@urql/core';
import { forgetSoupNetworkAnswers } from './network-freshness';

/**
 * How a reader's refresh ended. A reader that stopped reading before the
 * server answered it (disabled, paused) has not read again: a caller that
 * must see the server's answer counts it as not refreshed while it reads.
 * A reader that reports nothing answered.
 */
export type GraphqlSoupRefreshOutcome = 'answered' | 'unanswered';

export type ActiveGraphqlSoupQuery = {
  isEnabled: () => boolean;
  refresh: (trace?: TraceContext) => Promise<GraphqlSoupRefreshOutcome | void>;
  /** REST-shaped filters with optional sort/group inputs for scoped list refreshes. */
  body?: () => unknown;
  /** The normalized cache keeps this list's rows and membership current. */
  cacheMaintained?: () => boolean;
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

const queryScope = (query: ActiveGraphqlSoupQuery) => hashKey([query.body?.()]);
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
    unmaintainedOnly?: boolean;
    where?: (filters: unknown) => boolean;
  } = {}
): QueryRevalidation[] {
  // Asked for by a write: lists that mount after it read the server again.
  forgetSoupNetworkAnswers();
  const queries = new Map<number, QueryRevalidation>();
  for (const source of revalidationSources) {
    if (client && source.client && source.client() !== client) continue;
    if (options.unmaintainedOnly && source.cacheMaintained?.()) continue;
    if (options.where && (!source.filters || !options.where(source.filters())))
      continue;
    for (const query of source.queries()) {
      queries.set(createRequest(query.document, query.variables).key, query);
    }
  }
  return [...queries.values()];
}

/** The pages a write that updates the normalized cache still reads again. */
export const getUnmaintainedGraphqlSoupRevalidations = () =>
  getActiveGraphqlSoupRevalidations(undefined, { unmaintainedOnly: true });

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
    /** Only refresh list readers whose filters or sort/group inputs match. */
    where?: (body: unknown) => boolean;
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
    return !options.where || options.where(query.body?.());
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
