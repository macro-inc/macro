// Fakes for the by-ID read tests: urql clients that answer only what a test
// sends, and a cache host whose answers it shapes. Each test file mocks
// `@service-storage/graphql-soup`, whose client and host getters these set.

import { fireAndForget } from '@core/util/fireAndForget';
import {
  getGraphqlSoupCacheHost,
  getGraphqlSoupClient,
  getGraphqlSoupNetworkClient,
} from '@service-storage/graphql-soup';
import type {
  Client,
  CombinedError,
  GraphQLRequest,
  Operation,
  OperationContext,
  OperationResult,
} from '@urql/core';
import type { DocumentNode } from 'graphql';
import { createRoot, createSignal } from 'solid-js';
import { vi } from 'vitest';
import { makeSubject, onEnd, pipe } from 'wonka';
import type { CacheHost } from '../../../graphql-cache/host/types';
import {
  type EntityFilterCacheArgs,
  parseCacheRevision,
} from '../../../graphql-cache/protocol';
import { CACHE_READ_DEADLINE_MS } from '../../cache-read';
import { createSoupLiveQuery } from './create-soup-live-query';
import type { SoupEntityRef } from './entity-input';
import { recoverActiveGraphqlSoupQueries } from './recover-queries';

export const REVISION_0 = '0';
export const REVISION_1 = '1';

export type FakeExecution = {
  document: DocumentNode;
  context: Partial<OperationContext>;
  variables: Record<string, unknown>;
  /** The observer unsubscribed: the request was dropped or replaced. */
  ended: boolean;
  fail(error: CombinedError): void;
  /** The request ends without a result. */
  complete(): void;
  /**
   * A page from the fetch-only client, which carries no cache metadata.
   * `hasNext` says more of this answer is still coming.
   */
  nextFromNetwork(data: unknown, part?: { hasNext: boolean }): void;
  next(
    data: unknown,
    metadata?: {
      source: 'live-network' | 'normalized-cache-hit' | 'affected-cache-reread';
      revision?: string;
      persistence?: Promise<string | undefined>;
    },
    error?: CombinedError
  ): void;
};

type SoupPageFixture = {
  items: unknown[];
  next_cursor: string | null;
};

export function graphqlSoupPage(page: SoupPageFixture) {
  return {
    user: {
      soup: {
        items: page.items.map((item) => ({
          __typename: 'GraphqlSoupDocument',
          createdAt: '2026-01-01T00:00:00Z',
          updatedAt: '2026-01-01T00:00:00Z',
          ...(item as object),
        })),
        nextCursor: page.next_cursor,
      },
    },
  };
}

export function makeFakeClient(
  onExecute?: (execution: FakeExecution) => void
): {
  client: Client;
  executions: FakeExecution[];
} {
  const executions: FakeExecution[] = [];
  const execute = (
    _request: GraphQLRequest<unknown, Record<string, unknown>>,
    context: Partial<OperationContext>
  ) => {
    const subject =
      makeSubject<OperationResult<unknown, Record<string, unknown>>>();
    const operation = {
      kind: 'query',
      context,
    } as Operation<unknown, Record<string, unknown>>;
    const execution: FakeExecution = {
      document: _request.query,
      context,
      variables: _request.variables,
      ended: false,
      fail: (error) =>
        subject.next({ operation, error, stale: false, hasNext: false }),
      complete: () => subject.complete(),
      nextFromNetwork: (data, part) =>
        subject.next({
          operation,
          data,
          stale: false,
          hasNext: part?.hasNext ?? false,
        } as OperationResult<unknown, Record<string, unknown>>),
      next: (
        data,
        metadata = { source: 'live-network', revision: REVISION_1 },
        error
      ) =>
        subject.next({
          operation,
          data,
          error,
          extensions: { __macroNormalizedCache: metadata },
          stale: false,
          hasNext: false,
        } as OperationResult<unknown, Record<string, unknown>>),
    };
    executions.push(execution);
    onExecute?.(execution);
    return pipe(
      subject.source,
      onEnd(() => {
        execution.ended = true;
      })
    );
  };

  return {
    executions,
    client: {
      executeQuery: execute,
    } as unknown as Client,
  };
}

export function deferred<T>() {
  let resolve!: (value: T) => void;
  let reject!: (error: Error) => void;
  const promise = new Promise<T>((res, rej) => {
    resolve = res;
    reject = rej;
  });
  return { promise, resolve, reject };
}

export const cached = {
  __typename: 'GraphqlSoupChannel',
  id: 'cached',
  channelName: 'old cache',
  createdAt: '2026-01-01T00:00:00Z',
  updatedAt: '2026-01-01T00:00:00Z',
};
export const newer = {
  ...cached,
  channelName: 'server name',
  updatedAt: '2026-01-02T00:00:00Z',
};
export const cacheKey = 'GraphqlSoupChannel:cached';
export const directOnly = { ...newer, id: 'direct-only' };
export function mountById(
  filter: (args: EntityFilterCacheArgs) => Promise<unknown>,
  {
    limit = 2,
    enabled = () => true,
    networkPaused = () => false,
  }: {
    /**
     * The page size, or an accessor for one a test changes: a new scope, or
     * none while it returns undefined.
     */
    limit?: number | (() => number | undefined);
    enabled?: () => boolean;
    networkPaused?: () => boolean;
  } = {}
) {
  const pageSize = typeof limit === 'function' ? limit : () => limit;
  const fakes = installByIdHost(filter);
  const mounted = createRoot((dispose) => ({
    dispose,
    query: createSoupLiveQuery(
      () => {
        const size = pageSize();
        return size === undefined
          ? undefined
          : { sortMethod: 'CREATED_AT', limit: size };
      },
      () => ({
        enabled: enabled(),
        networkPaused: networkPaused(),
        projection: 'channel-list',
        cacheFirstEntities: BY_ID_ENTITIES,
      })
    ),
  }));
  return { ...mounted, ...fakes };
}
/** The channels every by-ID read in these tests looks up. */
export const BY_ID_ENTITIES: readonly SoupEntityRef[] = [
  { entityType: 'CHANNEL', entityId: 'cached' },
  { entityType: 'CHANNEL', entityId: 'direct-only' },
];
/**
 * Fake urql clients and a cache host whose entity-filter answers come from
 * `filter`, for a test that mounts its own reader.
 */
export function installByIdHost(
  filter: (args: EntityFilterCacheArgs) => Promise<unknown>
) {
  const network = makeFakeClient();
  const wrapped = makeFakeClient();
  const generations = new Set<() => void>();
  const revisions = new Set<(revision: string) => void>();
  vi.mocked(getGraphqlSoupNetworkClient).mockReturnValue(network.client);
  vi.mocked(getGraphqlSoupClient).mockReturnValue(wrapped.client);
  const host = {
    liveQueries: true,
    currentRevision: async () => REVISION_0,
    entityFilter: (args: EntityFilterCacheArgs) =>
      args.liveQuery?.release
        ? Promise.resolve({ kind: 'unsupported' })
        : filter(args),
    onCacheChanged: (cb: (rev: string) => void) => {
      revisions.add(cb);
      return () => revisions.delete(cb);
    },
    onCacheGenerationChanged: (cb: () => void) => {
      generations.add(cb);
      return () => generations.delete(cb);
    },
  };
  const [activeHost, setHost] = createSignal<
    Pick<CacheHost, 'liveQueries'> | undefined
  >(host);
  vi.mocked(getGraphqlSoupCacheHost).mockImplementation(
    activeHost as typeof getGraphqlSoupCacheHost
  );
  return {
    network,
    wrapped,
    generations,
    revisions,
    dropHost: () => setHost(undefined),
  };
}
export function liveAnswer(
  args: EntityFilterCacheArgs,
  record = cached,
  revision = REVISION_0
) {
  const baseline = (args.baseline ?? []).map(({ key }: { key: string }) => key);
  return {
    kind: 'live-query',
    revision: parseCacheRevision(revision),
    reset: true,
    keys: [...new Set([cacheKey, ...baseline])],
    upserts: [{ recordKey: cacheKey, record }],
    patches: [],
    removed: [],
    retainedKeys: baseline,
    optimistic: false,
  };
}
export const directKey = 'GraphqlSoupChannel:direct-only';
/** A cache answer holding exactly `keys`; a baseline record it lacks is no match. */
export const holding = (keys: readonly string[], revision = REVISION_0) => ({
  kind: 'live-query',
  revision: parseCacheRevision(revision),
  reset: true,
  keys: [...keys],
  upserts: keys.map((recordKey) => ({
    recordKey,
    record: recordKey === cacheKey ? cached : directOnly,
  })),
  patches: [],
  removed: [],
  retainedKeys: [],
  optimistic: false,
});
/** The cache's contents changed: every live query reads again. */
export async function changeCache(
  read: Pick<ReturnType<typeof installByIdHost>, 'revisions'>
) {
  for (const cb of [...read.revisions]) cb(REVISION_1);
  await vi.advanceTimersByTimeAsync(0);
}
/** The cache owner moved: a new generation. */
export async function changeOwner(
  read: Pick<ReturnType<typeof installByIdHost>, 'generations'>
) {
  for (const changed of [...read.generations])
    if (read.generations.has(changed)) changed();
  await vi.advanceTimersByTimeAsync(0);
}
/**
 * A by-ID read that went direct and landed `[newer, directOnly]`, and then
 * the cache answered holding `held`, which a test can change before its next
 * answer.
 */
export async function landWithCacheHolding(held: {
  keys: readonly string[];
  revision?: string;
}) {
  const first = deferred<void>();
  const read = mountById(async () => {
    await first.promise;
    return holding(held.keys, held.revision);
  });
  await vi.advanceTimersByTimeAsync(CACHE_READ_DEADLINE_MS);
  read.network.executions[0].nextFromNetwork(
    graphqlSoupPage({ items: [newer, directOnly], next_cursor: null })
  );
  first.resolve();
  await vi.advanceTimersByTimeAsync(0);
  return read;
}

/**
 * The strict reread a committed write runs: `recovered` turns true only once
 * every applicable reader's own read has the server's answer, and stays false
 * while one that stopped before it reads again or after the last retry.
 */
export function recoverAfterWrite() {
  const state = { recovered: false };
  const watch = async () => {
    state.recovered = await recoverActiveGraphqlSoupQueries();
  };
  fireAndForget(watch(), 'by-id-read-test');
  return state;
}
