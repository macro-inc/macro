import {
  type ParsedDuration,
  parsedDurationToMilliseconds,
} from '@core/util/dateSearch/dateParser';
import { fireAndForget } from '@core/util/fireAndForget';
import { isAccessRequestError } from '@core/util/request-error';
import {
  hashKey,
  notifyManager,
  onlineManager,
  type Query,
  type QueryClient,
  type QueryKey,
} from '@tanstack/query-core';
import type {
  ClearablePerQueryPersistence,
  PersistedQueryEntry,
} from './persistence/per-query-idb';

export type PersistenceKey = `${string}-persist-v${number}`;

/** Builds a versioned persistence key for IDB database naming. */
export function createPersistenceKey(
  name: string,
  version: number
): PersistenceKey {
  return `${name}-persist-v${version}`;
}

export type PersistScope = Readonly<{
  store: ClearablePerQueryPersistence;
  /** Omit to retain same-buster entries regardless of their age. */
  maxAge?: ParsedDuration;
  buster: string;
  shouldPersist: (queryKey: QueryKey) => boolean;
  shouldRestore?: (queryKey: QueryKey) => boolean;
  /** Reject persisted values before publishing them to query observers. */
  shouldRestoreData?: (data: unknown) => boolean;
  /**
   * For keys that change over time, such as a date range. An entry stays on
   * the device after its query leaves memory, is restored stale so the query
   * reads again, and is swept at setup once `maxAge` or the buster rejects
   * it, because nothing may ever ask for that key again.
   */
  outlivesQuery?: boolean;
}>;

export type ReadAgainCounts = {
  kept: number;
  refused: number;
  retired: number;
};

export type QueryPersistence = {
  /** Restore this query without starting or waiting for its network request. */
  restoreQuery: (queryKey: QueryKey) => Promise<void>;
  /** Clear every durable scope and fence pending hydration on account changes. Resolves to the number of stores cleared. */
  clear: () => Promise<number>;
  /** Retire selected server snapshots from memory and disk, fencing pending restores. */
  retire: (matches: (key: QueryKey) => boolean) => Promise<void>;
  /**
   * For a viewer who may still read: retire the selected snapshots nothing
   * shows, and return the shown ones, which stay on screen until `readAgain`.
   * Their disk entries go now, and they are not written again until then.
   * `shown` is known at once; `pruned` settles when the disk is.
   */
  retireUnshown: (matches: (key: QueryKey) => boolean) => {
    shown: readonly Query[];
    retired: number;
    pruned: Promise<void>;
  };
  /**
   * Read every active query again, `shown` ones in place. Of `shown`, a
   * refused read drops its data but keeps the refusal, so the view says it is
   * unavailable once; a read that does not answer within `timeoutMs`, or
   * offline, is retired.
   */
  readAgain: (
    shown: readonly Query[],
    timeoutMs: number
  ) => Promise<ReadAgainCounts>;
  /**
   * Remove from disk what the permission policy excludes now, leaving memory
   * alone: another window may have written it after this profile was pruned.
   */
  pruneExcluded: () => Promise<void>;
  /** Await pending local writes before restarting the native app. */
  flush: () => Promise<void>;
  dispose: () => void;
};

/**
 * Validates a persisted entry against the current cache-buster and optional
 * max age.
 * Returns 'valid' if the entry can be restored, or a reason string
 * explaining why it should be discarded.
 */
function validatePersistedEntry(
  entry: PersistedQueryEntry,
  buster: string,
  maxAgeMs?: number
): 'valid' | 'buster_mismatch' | 'expired' {
  if (entry.buster !== buster) return 'buster_mismatch';
  if (maxAgeMs !== undefined && Date.now() - entry.dataUpdatedAt > maxAgeMs) {
    return 'expired';
  }
  return 'valid';
}

/**
 * Attempts to restore a query's data from IDB when the query is first added
 * to the cache. Validates the entry and guards against race conditions where
 * a fresh fetch resolves before the IDB read completes.
 */
async function handleRestore(
  queryClient: QueryClient,
  scope: PersistScope,
  query: Query,
  isCurrent: () => boolean
): Promise<void> {
  if (scope.shouldRestore && !scope.shouldRestore(query.queryKey)) return;

  const state = query.state;
  if (state.data !== undefined) return;

  let entry: PersistedQueryEntry | undefined;
  try {
    entry = await scope.store.get(query.queryHash);
  } catch {
    console.error('[query] IDB persistence read failed');
    return;
  }

  // Removal/recreation, disposal, or a fresh update (including logout) fences
  // an older IDB read even when the replacement query is pending or errored.
  if (
    !entry ||
    !isCurrent() ||
    query.state.dataUpdateCount !== state.dataUpdateCount ||
    (scope.shouldRestore && !scope.shouldRestore(query.queryKey))
  )
    return;

  const maxAgeMs = scope.maxAge
    ? parsedDurationToMilliseconds(scope.maxAge)
    : undefined;
  if (
    validatePersistedEntry(entry, scope.buster, maxAgeMs) !== 'valid' ||
    (scope.shouldRestoreData && !scope.shouldRestoreData(entry.data))
  ) {
    scope.store.remove(query.queryHash);
    return;
  }

  queryClient.setQueryData(query.queryKey, entry.data, {
    updatedAt: scope.outlivesQuery ? 0 : entry.dataUpdatedAt,
  });
}

/**
 * Drops account data and rebinds mounted observers to fresh queries. Resetting
 * a query would restore its old initialData; removing it alone would strand
 * observers on the retired query instead of delivering the next account's data.
 */
function clearQueryMemory(
  queryClient: QueryClient,
  matches?: (key: QueryKey) => boolean
): void {
  const queryCache = queryClient.getQueryCache();
  notifyManager.batch(() => {
    for (const query of queryCache.getAll()) {
      if (matches && !matches(query.queryKey)) continue;
      const observers = query.observers.map((observer) => ({
        observer,
        options: {
          ...observer.options,
          initialData: undefined,
          initialDataUpdatedAt: undefined,
          placeholderData: undefined,
        },
      }));
      for (const { observer, options } of observers) {
        observer.setOptions(options);
      }
      // Observers also retain the last query with data for keepPreviousData.
      // Empty that retired object, and fence its in-flight response first.
      fireAndForget(query.cancel({ silent: true }), 'query-persistence');
      query.setState({
        data: undefined,
        dataUpdatedAt: 0,
        error: null,
        errorUpdatedAt: 0,
        status: 'pending',
        fetchStatus: 'idle',
      });
      queryCache.remove(query);

      let rebinding = true;
      for (const { observer, options } of observers) {
        observer.setOptions({
          ...options,
          enabled: (current) =>
            !rebinding &&
            (typeof options.enabled === 'function'
              ? options.enabled(current)
              : options.enabled !== false),
        });
      }
      // Restore the original enabled policy without starting a fetch while
      // auth is being cleared. The prior callback now resolves the same way.
      rebinding = false;
      for (const { observer, options } of observers) {
        observer.setOptions(options);
        observer.onQueryUpdate();
      }
    }
  });
  if (!matches) queryClient.getMutationCache().clear();
}

/**
 * Persists a query's current data to IDB when the query updates successfully.
 */
function handleUpdate(scope: PersistScope, query: Query): void {
  if (query.state.status !== 'success') return;
  // Stamped 0: seeded or restored stale, not read. Writing it back would
  // replace the entry's real age and expire it.
  if (query.state.dataUpdatedAt === 0) return;
  scope.store.set({
    queryHash: query.queryHash,
    queryKey: query.queryKey,
    data: query.state.data,
    dataUpdatedAt: query.state.dataUpdatedAt,
    persistedAt: Date.now(),
    buster: scope.buster,
  });
}

/**
 * Sets up per-query persistence: individual queries are persisted to
 * and restored from IDB independently, rather than serializing the entire
 * query cache as one blob.
 *
 * - On 'added': restores cached data from IDB if the query has no fresh data.
 * - On 'updated': writes the query's successful data to IDB.
 * - On 'removed': deletes the query's entry from IDB.
 *
 * Restoration is shared with explicit callers; it never waits for the network.
 * Dispose stops listening and fences unfinished restores.
 */
export function setupQueryPersistence(
  params: Readonly<{
    queryClient: QueryClient;
    scopes: readonly PersistScope[];
    /** Entries excluded by the current permission policy cannot be restored or written. */
    exclude?: (key: QueryKey) => boolean;
  }>
): QueryPersistence {
  const { queryClient, scopes, exclude } = params;
  let restores = new WeakMap<Query, Promise<void>>();
  let generation = 0;
  let clearing = false;
  let disposed = false;
  // Set by dispose(): its stores are closed, so a later clear has nothing to do.
  let released = false;
  const retiring = new Map<(key: QueryKey) => boolean, object>();
  const holding = new Map<string, QueryKey>();
  let retirement = Promise.resolve();
  const isRetiring = (key: QueryKey) =>
    [...retiring.keys()].some((matches) => matches(key));

  const findScope = (queryKey: QueryKey) =>
    exclude?.(queryKey)
      ? undefined
      : scopes.find((s) => s.shouldPersist(queryKey));

  async function restoreFromStore(query: Query, scope: PersistScope) {
    const capturedGeneration = generation;
    try {
      if (exclude?.(query.queryKey)) return;
      await handleRestore(
        queryClient,
        scope,
        query,
        () =>
          !disposed &&
          !clearing &&
          !isRetiring(query.queryKey) &&
          !holding.has(query.queryHash) &&
          !exclude?.(query.queryKey) &&
          capturedGeneration === generation &&
          queryClient.getQueryCache().get(query.queryHash) === query
      );
    } catch {
      console.error('[query] IDB restore failed');
    }
  }

  const restore = (query: Query, scope: PersistScope): Promise<void> => {
    const existing = restores.get(query);
    if (existing) return existing;
    const pending = restoreFromStore(query, scope);
    restores.set(query, pending);
    return pending;
  };

  const pruneRetired = () => {
    const work = retirement.then(async () => {
      const owed = [...retiring];
      await Promise.all(
        scopes.map(async (scope) => {
          await scope.store.flush({ throwOnError: true });
          if (owed.length)
            await scope.store.prune(
              (entry) => !owed.some(([matches]) => matches(entry.queryKey))
            );
        })
      );
      for (const [matches, attempt] of owed) {
        if (retiring.get(matches) === attempt) retiring.delete(matches);
      }
    });
    retirement = work.catch(() => {});
    return work;
  };

  const onVisibilityChange = () => {
    if (document.visibilityState === 'hidden')
      fireAndForget(pruneRetired(), 'query-persistence');
  };
  document.addEventListener('visibilitychange', onVisibilityChange);

  const cacheUnsubscribe = queryClient.getQueryCache().subscribe((event) => {
    const { type } = event;
    if (type !== 'added' && type !== 'updated' && type !== 'removed') return;

    const { query } = event;
    const scope = findScope(query.queryKey);
    if (!scope) return;

    if (
      disposed ||
      clearing ||
      isRetiring(query.queryKey) ||
      holding.has(query.queryHash)
    )
      return;

    if (type === 'added') {
      fireAndForget(restore(query, scope), 'query-persistence');
    } else if (type === 'updated') {
      handleUpdate(scope, query);
    } else if (!scope.outlivesQuery) {
      scope.store.remove(query.queryHash);
    }
  });

  for (const scope of scopes) {
    if (!scope.outlivesQuery) continue;
    const maxAgeMs = scope.maxAge
      ? parsedDurationToMilliseconds(scope.maxAge)
      : undefined;
    fireAndForget(
      scope.store.prune(
        (entry) =>
          validatePersistedEntry(entry, scope.buster, maxAgeMs) === 'valid'
      ),
      'query-persistence'
    );
  }

  async function retire(matches: (key: QueryKey) => boolean) {
    restores = new WeakMap();
    retiring.set(matches, {});
    for (const [hash, key] of holding) if (matches(key)) holding.delete(hash);
    clearQueryMemory(queryClient, matches);
    // Finish earlier puts before pruning, while matching new writes and restores
    // stay fenced. This also removes entries that were never loaded this session.
    // A failed prune leaves this scope quarantined; a later retirement or
    // flush retries it without blocking fresh in-memory query results.
    await pruneRetired();
  }

  return {
    restoreQuery(queryKey) {
      const scope = findScope(queryKey);
      if (
        disposed ||
        clearing ||
        isRetiring(queryKey) ||
        holding.has(hashKey(queryKey)) ||
        !scope
      )
        return Promise.resolve();
      // Building a missing query emits `added`, starting the same restore that
      // an observer would start, without issuing a request or needing a queryFn.
      const query = queryClient
        .getQueryCache()
        .build(queryClient, { queryKey });
      return restore(query, scope);
    },
    retire,
    retireUnshown(matches) {
      const matched = queryClient
        .getQueryCache()
        .getAll()
        .filter((query) => matches(query.queryKey));
      const shown = matched.filter((query) => query.isActive());
      for (const query of shown) {
        const scope = findScope(query.queryKey);
        if (!scope) continue;
        holding.set(query.queryHash, query.queryKey);
        scope.store.remove(query.queryHash);
      }
      const kept = new Set(shown.map((query) => query.queryHash));
      const pruned = retire((key) => matches(key) && !kept.has(hashKey(key)));
      return { shown, retired: matched.length - shown.length, pruned };
    },
    async readAgain(shown, timeoutMs) {
      const updates = new Map(
        shown.map((query) => [query, query.state.dataUpdateCount])
      );
      if (onlineManager.isOnline()) {
        let timer: ReturnType<typeof setTimeout> | undefined;
        await Promise.race([
          queryClient.refetchQueries({ type: 'active' }),
          new Promise<void>((resolve) => {
            timer = setTimeout(resolve, timeoutMs);
          }),
        ]);
        clearTimeout(timer);
      }
      const counts = { kept: 0, refused: 0, retired: 0 };
      const unanswered = new Set<string>();
      for (const query of shown) {
        const { status, fetchStatus, dataUpdateCount, error } = query.state;
        if (
          status === 'success' &&
          dataUpdateCount > (updates.get(query) ?? dataUpdateCount)
        ) {
          counts.kept += 1;
          if (holding.delete(query.queryHash)) {
            const scope = findScope(query.queryKey);
            if (scope && !isRetiring(query.queryKey))
              handleUpdate(scope, query);
          }
        } else if (
          // Cancelling a read still running would put the old data back.
          fetchStatus === 'idle' &&
          error instanceof Error &&
          isAccessRequestError(error)
        ) {
          counts.refused += 1;
          holding.delete(query.queryHash);
          query.setState({ data: undefined });
          findScope(query.queryKey)?.store.remove(query.queryHash);
        } else unanswered.add(query.queryHash);
      }
      counts.retired = unanswered.size;
      if (unanswered.size > 0) {
        const pruned = retire((key) => unanswered.has(hashKey(key)));
        fireAndForget(
          queryClient.refetchQueries({
            type: 'active',
            predicate: (query) => unanswered.has(query.queryHash),
          }),
          'query-persistence'
        );
        await pruned;
      }
      return counts;
    },
    async pruneExcluded() {
      if (!exclude) return;
      await Promise.all(
        scopes.map((scope) =>
          scope.store.prune((entry) => !exclude(entry.queryKey))
        )
      );
    },
    async clear() {
      if (released) return 0;
      generation += 1;
      clearing = true;
      restores = new WeakMap();
      holding.clear();
      // Clear memory synchronously; removed-query events cannot race the reset.
      clearQueryMemory(queryClient);
      try {
        const results = await Promise.allSettled(
          scopes.map((scope) => scope.store.clear())
        );
        const failed = results.find((result) => result.status === 'rejected');
        if (failed?.status === 'rejected') {
          // Quarantine this session; logout rotates the disk namespace for restart.
          disposed = true;
          throw failed.reason;
        }
        return scopes.length;
      } finally {
        clearing = false;
      }
    },
    flush: pruneRetired,
    dispose() {
      if (released) return;
      released = true;
      disposed = true;
      cacheUnsubscribe();
      document.removeEventListener('visibilitychange', onVisibilityChange);
      // Fence writes already queued; none may reopen a store after this.
      for (const scope of scopes) scope.store.dispose();
    },
  };
}
