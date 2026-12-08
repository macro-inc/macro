import {
  createUrqlInfiniteQuery,
  type UrqlInfiniteQueryResult,
} from '@app/lib/urql-solid';
import { useFlowTrace } from '@app/observability/flow';
import { DEFAULT_THREAD_MESSAGES_LIMIT } from '@core/constant/pagination';
import { fireAndForget } from '@core/util/fireAndForget';
import { ThrownResultError } from '@core/util/result';
import { normalizedCacheResultMetadata } from '@graphql-cache/exchange/cache-result-metadata';
import {
  readRecordsByKeys,
  selectRecords,
} from '@graphql-cache/exchange/record-selection';
import { Telemetry } from '@macro-inc/observability';
import type { ApiThread } from '@service-email/generated/schemas';
import {
  EmailThreadIdentityFieldsFragmentDoc,
  EmailThreadPageDocument,
  type EmailThreadPageQuery,
  type EmailThreadPageQueryVariables,
} from '@service-storage/graphql/generated/graphql';
import {
  getGraphqlCacheHost,
  getGraphqlSoupClient,
  graphqlCacheEnabled,
} from '@service-storage/graphql-soup';
import { CombinedError, type OperationResult } from '@urql/core';
import {
  type Accessor,
  createComputed,
  createEffect,
  createMemo,
  createSignal,
  on,
  onCleanup,
  untrack,
} from 'solid-js';
import { mapGraphqlEmailThreadPage } from './mapper';
import { emailThreadPageVariables } from './thread-page-variables';

/** REST-compatible pages exposed to the email query facade. */
export type GraphqlEmailThreadPages = {
  pages: ApiThread[];
  pageParams: number[];
};

/** Reactive controls accepted by the GraphQL thread query. */
export type GraphqlEmailThreadQueryOptions<TData> = {
  enabled: boolean;
  select?: (data: GraphqlEmailThreadPages) => TData;
};

/** Live paginated GraphQL thread query. */
export type GraphqlEmailThreadQuery<TData = GraphqlEmailThreadPages> =
  UrqlInfiniteQueryResult<
    EmailThreadPageQuery,
    EmailThreadPageQueryVariables,
    number,
    TData
  >;

function threadFromPage(page: EmailThreadPageQuery) {
  const thread = page.user.emailThread;
  if (thread) return thread;

  // Direct lookup currently returns null for both missing and inaccessible
  // threads. Restore distinct states when the API exposes a typed result.
  throw new ThrownResultError([
    { code: 'NOT_FOUND', message: 'Email thread not found' },
  ]);
}

/**
 * Maps a GraphQL transport error onto the typed result codes the email query
 * facade exposes.
 */
export function mapGraphqlThreadError(error: CombinedError): ThrownResultError {
  // Selector failures are normalized into CombinedError.networkError; a
  // ThrownResultError thrown there (e.g. NOT_FOUND from threadFromPage)
  // carries typed codes — surface it rather than flattening to UNKNOWN.
  if (error.networkError instanceof ThrownResultError) {
    return error.networkError;
  }

  const resultErrors = error.graphQLErrors.map((graphqlError) => ({
    ...graphqlError.extensions,
    code:
      typeof graphqlError.extensions?.code === 'string'
        ? graphqlError.extensions.code
        : 'UNKNOWN',
    message: graphqlError.message,
  }));
  return new ThrownResultError(
    resultErrors.length > 0
      ? resultErrors
      : [
          {
            code: 'UNKNOWN',
            message: error.networkError?.message ?? error.message,
          },
        ]
  );
}

type ThreadIdentity = {
  requested: string;
  canonical: string;
  /** A failed or unanswered lookup is not proof of a local draft. Only `local`
   * forbids network reads; an `unknown` thread is read from the server without
   * storing the answer, until the cache answers. */
  kind: 'remote' | 'local' | 'unknown';
};

const STRUCTURAL_THREAD_ERROR_CODES: ReadonlySet<string> = new Set([
  'UNAUTHORIZED',
  'FORBIDDEN',
  'NOT_FOUND',
  'GONE',
]);

/** Whether a mapped thread error revokes access or reports a missing thread. */
export function isStructuralThreadError(error: unknown): boolean {
  return (
    error instanceof ThrownResultError &&
    error.errors.some((entry) => STRUCTURAL_THREAD_ERROR_CODES.has(entry.code))
  );
}

function isCacheSourcedResult(
  result: Pick<OperationResult, 'extensions'>
): boolean {
  const source = normalizedCacheResultMetadata(result)?.source;
  return source !== undefined && source !== 'live-network';
}

function isNotFoundOnlyError(error: CombinedError): boolean {
  const { errors } = mapGraphqlThreadError(error);
  return (
    errors.length > 0 && errors.every((entry) => entry.code === 'NOT_FOUND')
  );
}

function structuralThreadError(
  result: Pick<OperationResult<EmailThreadPageQuery>, 'data' | 'error'>
): CombinedError | undefined {
  if (result.error) {
    return isStructuralThreadError(mapGraphqlThreadError(result.error))
      ? result.error
      : undefined;
  }
  if (result.data?.user.emailThread === null) {
    return new CombinedError({
      networkError: new ThrownResultError([
        { code: 'NOT_FOUND', message: 'Email thread not found' },
      ]),
    });
  }
  return undefined;
}

/**
 * How long an open thread waits for the cache to tell a local draft from a
 * server thread before reading it from the server. The lookup normally answers
 * well within this; a cache that stops answering must not hold the thread.
 */
const IDENTITY_WAIT_MS = 1_000;

function unresolvedInCache(kind: ThreadIdentity['kind'] | undefined) {
  return kind === 'unknown' && graphqlCacheEnabled();
}

function threadRequestPolicy(kind: ThreadIdentity['kind'] | undefined) {
  if (kind === 'local') return 'cache-only';
  if (unresolvedInCache(kind)) return 'network-only';
  return 'cache-and-network';
}

/** Resolve a durable local route before contacting the server with its ID. */
async function cachedThreadIdentity(
  threadId: string,
  previous?: ThreadIdentity
): Promise<ThreadIdentity> {
  const cacheRequired = graphqlCacheEnabled();
  const host = cacheRequired ? getGraphqlCacheHost() : undefined;
  if (cacheRequired && !host) {
    throw new Error('Email cache is unavailable; thread identity is unknown');
  }
  const result = host
    ? await readRecordsByKeys(
        host,
        selectRecords(EmailThreadIdentityFieldsFragmentDoc),
        [`GraphqlSoupEmailThread:${threadId}`]
      ).catch((error) => {
        // Initialization may retire the host while this first read is pending.
        // Only session-wide fallback makes an unresolved route safe to fetch.
        if (graphqlCacheEnabled()) throw error;
        return undefined;
      })
    : undefined;
  // Cache fallback must not discard positive knowledge of an unsynced draft
  // or an already-resolved server alias, even if the latest lookup failed.
  if (
    !result &&
    !graphqlCacheEnabled() &&
    previous?.requested === threadId &&
    previous.kind !== 'unknown'
  ) {
    return previous;
  }
  const selected = result?.records[0];
  return {
    requested: threadId,
    canonical: selected?.record.id ?? threadId,
    // Pending edits do not make an existing server identity local again.
    // Every authoritative Mail thread carries a projection capsule; only a
    // newly created optimistic thread has no server capsule yet.
    kind:
      selected?.identity?.pending === true &&
      selected.record.id === threadId &&
      selected.record.cacheProjection === null
        ? 'local'
        : 'remote',
  };
}

/**
 * Fetches the first page of an email thread through the persistent GraphQL
 * cache. A normal read still waits for the network, but while the persistent
 * cache is active a transport failure falls back to the previously persisted
 * operation so a visited thread can be opened offline. Every failure is
 * thrown as a ThrownResultError with typed result codes.
 */
export async function fetchGraphqlEmailThread(
  threadId: string,
  offset = 0
): Promise<ApiThread> {
  getGraphqlSoupClient();
  const identity = await cachedThreadIdentity(threadId);
  // An asynchronous cache initialization failure can replace the client while
  // resolving identity. Use the session's current transport after that read.
  const client = getGraphqlSoupClient();
  if (identity.kind === 'local' && !graphqlCacheEnabled()) {
    throw new ThrownResultError([
      {
        code: 'UNKNOWN',
        message: 'Email cache is unavailable for this local draft',
      },
    ]);
  }
  const variables = emailThreadPageVariables(identity.canonical, offset);
  const result = await client
    .query<EmailThreadPageQuery, EmailThreadPageQueryVariables>(
      EmailThreadPageDocument,
      variables,
      {
        requestPolicy:
          identity.kind === 'local' ? 'cache-only' : 'cache-and-network',
      }
    )
    .toPromise();

  if (result.error) {
    // Without an active cache exchange a `cache-only` request is never
    // answered, so only fall back when the persistent cache is live.
    if (result.error.networkError && graphqlCacheEnabled()) {
      const cached = await client
        .query<EmailThreadPageQuery, EmailThreadPageQueryVariables>(
          EmailThreadPageDocument,
          variables,
          { requestPolicy: 'cache-only' }
        )
        .toPromise();
      if (cached.data) {
        return mapGraphqlEmailThreadPage(threadFromPage(cached.data));
      }
    }
    throw mapGraphqlThreadError(result.error);
  }

  if (!result.data) {
    throw new ThrownResultError([
      {
        code: 'UNKNOWN',
        message: 'GraphQL email thread query returned no data',
      },
    ]);
  }

  return mapGraphqlEmailThreadPage(threadFromPage(result.data));
}

/** Creates the native urql-solid query for one thread's message pages. */
export function createGraphqlEmailThreadQuery<TData = GraphqlEmailThreadPages>(
  threadId: Accessor<string>,
  options: Accessor<GraphqlEmailThreadQueryOptions<TData>>
): {
  query: GraphqlEmailThreadQuery<TData>;
  resolvedThreadId: Accessor<string>;
  identityPending: Accessor<boolean>;
} {
  // Client construction installs the host. Subscribe before the first read so
  // settlement cannot leave a reopened local thread stuck on cache-only.
  getGraphqlSoupClient();
  const host = getGraphqlCacheHost();
  const [identity, setIdentity] = createSignal<ThreadIdentity>();
  const [returnedIdentity, setReturnedIdentity] = createSignal<{
    generation: number;
    canonical: string;
  }>();
  const [revokedError, setRevokedError] = createSignal<{
    generation: number;
    error: CombinedError;
  }>();
  let request = 0;
  let applied = 0;
  let disposed = false;
  // A fallback recorded while the opening view loads joins its trace.
  const flowTrace = useFlowTrace();
  const isCurrent = (id: string) => !disposed && id === threadId();

  // While the cache cannot say whether the route is a local draft, read the
  // thread from the server.
  const fallBackToServer = (
    id: string,
    reason: 'timeout' | 'error',
    startedAt: number
  ) => {
    if (untrack(identity)?.requested === id) return;
    const recordFallback = () => {
      const span = Telemetry.span('email.thread.identity_fallback');
      span.setAttr('email.thread_id', id);
      span.setAttr('email.thread.identity_fallback_reason', reason);
      span.setAttr(
        'email.thread.identity_wait_ms',
        Math.round(performance.now() - startedAt)
      );
      span.end();
    };
    if (flowTrace) flowTrace.run(recordFallback);
    else recordFallback();
    setIdentity({ requested: id, canonical: id, kind: 'unknown' });
  };

  // Every cache change starts a lookup, and each answer applies unless a
  // later lookup's answer already has. A busy cache reports changes faster
  // than it answers reads, so keeping only the newest lookup's answer would
  // never apply one; waiting on one lookup at a time would stall behind a read
  // the cache never answers.
  const refreshIdentity = async () => {
    const id = threadId();
    const generation = ++request;
    const startedAt = performance.now();
    const deadline = setTimeout(() => {
      if (isCurrent(id)) fallBackToServer(id, 'timeout', startedAt);
    }, IDENTITY_WAIT_MS);
    try {
      const result = await cachedThreadIdentity(id, untrack(identity));
      if (!isCurrent(id) || generation < applied) return;
      applied = generation;
      setIdentity((previous) =>
        previous?.requested === result.requested &&
        previous.canonical === result.canonical &&
        previous.kind === result.kind
          ? previous
          : result
      );
    } catch {
      // An initially unreadable identity may still be a local draft. Preserve
      // any known identity and policy; otherwise read from the server until
      // the cache answers.
      if (isCurrent(id)) fallBackToServer(id, 'error', startedAt);
    } finally {
      clearTimeout(deadline);
    }
  };
  // The memo re-reads identity only when the id value changes, not whenever
  // the accessor's underlying route or props signal does.
  createEffect(
    on(createMemo(threadId), () => {
      fireAndForget(refreshIdentity(), 'email-thread');
    })
  );
  const unsubscribe = host?.onCacheChanged(() => {
    fireAndForget(refreshIdentity(), 'email-thread');
  });
  onCleanup(() => {
    disposed = true;
    unsubscribe?.();
  });
  const queryThreadId = () =>
    identity()?.requested === threadId() ? identity()!.canonical : threadId();
  // Each route or canonical-ID change starts a new generation so returning to
  // an earlier thread after another thread's errored response with data cannot
  // retain the other thread's pages, while a same-ID policy change keeps them.
  const queryTarget = createMemo<{
    generation: number;
    requested: string;
    queried: string;
  }>((previous) => {
    const requested = threadId();
    const queried = queryThreadId();
    if (
      previous &&
      previous.requested === requested &&
      previous.queried === queried
    ) {
      return previous;
    }
    return {
      generation: (previous?.generation ?? 0) + 1,
      requested,
      queried,
    };
  });
  const resolvedThreadId = () => {
    const target = queryTarget();
    const returned = returnedIdentity();
    return returned?.generation === target.generation
      ? returned.canonical
      : target.queried;
  };
  let revokedGeneration = 0;
  let lastObserverKey = '';
  let livePageCount = 0;
  let livePageCanonicalId: string | undefined;
  let livePagesConsistent = false;
  const revokedPages = new Set<number>();
  const authoritativePages = new Set<number>();
  const resetLivePages = () => {
    authoritativePages.clear();
    livePageCount = 0;
    livePageCanonicalId = undefined;
    livePagesConsistent = false;
  };
  const syncRevokedGeneration = (generation: number) => {
    if (revokedGeneration === generation) return;
    revokedPages.clear();
    resetLivePages();
    revokedGeneration = generation;
  };
  let activeQuery: GraphqlEmailThreadQuery<TData> | undefined;
  const retireRevocationIfAuthoritative = (
    isSuccess: boolean,
    stale: boolean
  ) => {
    if (!isSuccess || stale || livePageCount === 0) return;
    for (const index of revokedPages) {
      if (index >= livePageCount) revokedPages.delete(index);
    }
    if (revokedPages.size > 0) return;
    for (let index = 0; index < livePageCount; index += 1) {
      if (!authoritativePages.has(index)) return;
    }
    setRevokedError(undefined);
  };
  const shouldKeepPreviousData = () => {
    const target = queryTarget();
    const kind = identity()?.kind;
    const observerKey = `${target.generation}:${threadRequestPolicy(kind)}:${unresolvedInCache(kind) ? 'no-persist' : 'persist'}`;
    const observerChanged = observerKey !== lastObserverKey;
    lastObserverKey = observerKey;
    syncRevokedGeneration(target.generation);
    const returned = untrack(returnedIdentity);
    if (
      returned?.generation !== target.generation ||
      !livePagesConsistent ||
      livePageCanonicalId !== returned.canonical
    ) {
      if (observerChanged) resetLivePages();
      return false;
    }
    if (
      revokedPages.size > 0 ||
      untrack(revokedError)?.generation === target.generation
    ) {
      if (observerChanged) resetLivePages();
      return false;
    }
    if (observerChanged) authoritativePages.clear();
    return true;
  };
  const query = createUrqlInfiniteQuery<
    EmailThreadPageQuery,
    EmailThreadPageQueryVariables,
    number,
    TData
  >(() => ({
    query: EmailThreadPageDocument,
    client: getGraphqlSoupClient(),
    initialPageParam: 0,
    variables: (offset) => emailThreadPageVariables(queryThreadId(), offset),
    getNextPageParam: (lastPage, _pages, lastPageParam) => {
      const thread = lastPage.user.emailThread;
      if (!thread || thread.messages.length < DEFAULT_THREAD_MESSAGES_LIMIT) {
        return undefined;
      }
      return lastPageParam + thread.messages.length;
    },
    enabled:
      options().enabled &&
      (graphqlCacheEnabled()
        ? !!getGraphqlCacheHost()
        : identity()?.kind !== 'local') &&
      threadId().length > 0 &&
      identity()?.requested === threadId(),
    requestPolicy: threadRequestPolicy(identity()?.kind),
    // A server "not found" for an unresolved local draft must not be stored
    // over the draft's cached thread.
    context: unresolvedInCache(identity()?.kind)
      ? { persistResult: false }
      : undefined,
    // A late identity answer can change the policy without changing the
    // loaded thread. Keep its pages through that read, including offline
    // failures, but never carry them across a route or canonical-ID change or
    // while any page holds an unresolved structural access error.
    // `returnedIdentity` and `revokedError` are read untracked so page results
    // do not re-run the options memo and re-select loaded pages; any query
    // change already re-runs options through `queryTarget()` and `identity()`.
    keepPreviousData: shouldKeepPreviousData(),
    onResult: (result, { pageIndex }) => {
      const canonical = result.data?.user.emailThread?.id;
      const queried = result.operation.variables.threadId;
      const target = untrack(queryTarget);
      if (queried !== target.queried) return;
      syncRevokedGeneration(target.generation);
      const structuralError = structuralThreadError(result);
      if (structuralError) {
        authoritativePages.delete(pageIndex);
        revokedPages.add(pageIndex);
        setRevokedError({
          generation: target.generation,
          error: structuralError,
        });
        return;
      }
      if (result.error || !canonical) return;
      const activeRevoked = untrack(revokedError);
      const localDraftHit =
        !result.stale &&
        result.operation.context.requestPolicy === 'cache-only' &&
        untrack(identity)?.kind === 'local' &&
        (!activeRevoked ||
          activeRevoked.generation !== target.generation ||
          isNotFoundOnlyError(activeRevoked.error));
      // Stale or cache-sourced hits cannot prove restored server access or
      // establish retention while a structural revocation is active, except
      // when a slow-identity unsynced local draft resolves to `cache-only`
      // after a server NOT_FOUND.
      const authoritative =
        localDraftHit || (!result.stale && !isCacheSourcedResult(result));
      if (authoritative) {
        authoritativePages.add(pageIndex);
        revokedPages.delete(pageIndex);
        retireRevocationIfAuthoritative(
          untrack(() => activeQuery?.isSuccess ?? false),
          untrack(() => activeQuery?.stale ?? true)
        );
      } else {
        authoritativePages.delete(pageIndex);
      }
      if (pageIndex !== 0) return;
      if (!authoritative && activeRevoked?.generation === target.generation) {
        return;
      }
      setReturnedIdentity((previous) =>
        previous?.generation === target.generation &&
        previous.canonical === canonical
          ? previous
          : { generation: target.generation, canonical }
      );
    },
    select: ({ pages, pageParams }) => {
      livePageCount = pages.length;
      const firstId = pages[0]?.user.emailThread?.id;
      livePageCanonicalId = firstId;
      livePagesConsistent =
        firstId !== undefined &&
        pages.every((page) => page.user.emailThread?.id === firstId);
      const mapped = {
        pages: pages.map((page) =>
          mapGraphqlEmailThreadPage(threadFromPage(page))
        ),
        pageParams: [...pageParams],
      };
      return options().select?.(mapped) ?? (mapped as TData);
    },
  }));
  activeQuery = query;
  // Retire per-page revocations and carried access errors once the observer's
  // live chain settles cleanly with authoritative pages (for example, after a
  // shorter refetch drops the failed continuation), so a later offline error
  // on page 0 cannot inherit the removed page's revocation.
  createComputed(() => {
    retireRevocationIfAuthoritative(query.isSuccess, query.stale);
  });
  // Keep a structural access/missing error authoritative across a same-ID
  // policy reset (pending replacement, stale or cache-sourced hits, or offline
  // failure) until authoritative server pages settle or the target changes.
  const carriedStructuralError = (): CombinedError | null => {
    const revoked = revokedError();
    if (!revoked || revoked.generation !== queryTarget().generation) {
      return null;
    }
    if (
      query.isError &&
      query.error &&
      isStructuralThreadError(mapGraphqlThreadError(query.error))
    ) {
      return null;
    }
    return revoked.error;
  };
  const exposedQuery = new Proxy(query, {
    get(target, property) {
      switch (property) {
        case 'data':
          return carriedStructuralError()
            ? undefined
            : Reflect.get(target, property);
        case 'error':
          return carriedStructuralError() ?? Reflect.get(target, property);
        case 'status':
          return carriedStructuralError()
            ? 'error'
            : Reflect.get(target, property);
        case 'isError':
          return carriedStructuralError()
            ? true
            : Reflect.get(target, property);
        case 'isSuccess':
        case 'isPending':
        case 'isLoading':
        case 'isInitialLoading':
        case 'hasNextPage':
          return carriedStructuralError()
            ? false
            : Reflect.get(target, property);
        default:
          return Reflect.get(target, property);
      }
    },
  });
  // Cached threads observe the shared email record. Without the cache, the
  // client's revalidation exchange reads this mounted query again after each
  // committed mutation; generic Soup list refreshes never reach it.
  return {
    query: exposedQuery,
    resolvedThreadId,
    identityPending: () => identity()?.requested !== threadId(),
  };
}
