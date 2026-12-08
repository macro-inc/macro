import { TRACE_PARENT_CONTEXT_KEY } from '@app/lib/urql-solid/trace-parent-exchange';
import { fireAndForget } from '@core/util/fireAndForget';
import type { NetworkRevalidation } from '@graphql-cache/exchange/network-revalidation-exchange';
import { Telemetry } from '@macro-inc/observability';
import type { CodeReviewStack } from '@service-storage/generated/schemas';
import type { SoupInitialInput } from '@service-storage/graphql/generated/graphql';
import type {
  Client,
  GraphQLRequest,
  Operation,
  OperationContext,
  OperationResult,
} from '@urql/core';
import { CombinedError } from '@urql/core';
import { type DocumentNode, print } from 'graphql';
import { createComputed, createRoot, createSignal, onCleanup } from 'solid-js';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { makeSubject } from 'wonka';
import {
  type LiveQueryUpdate,
  parseCacheRevision,
} from '../../../graphql-cache/protocol';

const getGraphqlSoupClientMock = vi.hoisted(() => vi.fn());
const getGraphqlSoupNetworkClientMock = vi.hoisted(() => vi.fn());
const getGraphqlSoupCacheHostMock = vi.hoisted(() => vi.fn());
const getGraphqlCacheHostMock = vi.hoisted(() => vi.fn());
const entityFilterMock = vi.hoisted(() => vi.fn());
const readRecordsByKeysMock = vi.hoisted(() => vi.fn());
const REVISION_0 = '0';
const REVISION_1 = '1';
const REVISION_2 = '2';
const graphqlSoupEntityMock = vi.hoisted(() => vi.fn((record) => record));
const graphqlSoupRecordListedMock = vi.hoisted(() =>
  vi.fn(
    (_record: unknown, _options?: { showSupportedForeignEntities?: boolean }) =>
      true
  )
);
const listInputMock = vi.hoisted(() => vi.fn());
const usePendingMock = vi.hoisted(() => vi.fn());

// Outside a flow `usePending` records nothing; the spy shows which phases a
// list would hold.
vi.mock('@app/observability/flow', async (importOriginal) => ({
  ...(await importOriginal<object>()),
  usePending: usePendingMock,
}));

const networkRevalidationOwners = vi.hoisted(() => [] as NetworkRevalidation[]);

vi.mock(
  '@graphql-cache/exchange/network-revalidation-exchange',
  async (importOriginal) => {
    const original =
      await importOriginal<
        typeof import('@graphql-cache/exchange/network-revalidation-exchange')
      >();
    return {
      ...original,
      registerNetworkRevalidation: (
        ...args: Parameters<typeof original.registerNetworkRevalidation>
      ) => {
        networkRevalidationOwners.push(args[1]);
        return original.registerNetworkRevalidation(...args);
      },
    };
  }
);

vi.mock('../../../graphql-cache/exchange/record-selection', () => ({
  selectRecords: vi.fn((document) => ({ document })),
  readRecordsByKeys: readRecordsByKeysMock,
}));

vi.mock('../../../graphql-cache/exchange/normalized-cache-exchange', () => ({
  normalizedCacheResultMetadata: (result: OperationResult) =>
    result.extensions?.__macroNormalizedCache,
}));

vi.mock('@service-storage/graphql-soup', () => ({
  getGraphqlSoupClient: getGraphqlSoupClientMock,
  getGraphqlSoupNetworkClient: getGraphqlSoupNetworkClientMock,
  getGraphqlSoupCacheHost: getGraphqlSoupCacheHostMock,
  getGraphqlCacheHost: getGraphqlCacheHostMock,
  hasGraphqlCacheHost: () => getGraphqlSoupCacheHostMock() !== undefined,
}));
vi.mock('@service-storage/email-thread-sort', () => ({
  emailThreadSortTs: (record: {
    latestInboundMessageTs?: string;
    updatedAt: string;
  }) => record.latestInboundMessageTs ?? record.updatedAt,
}));
vi.mock('@service-storage/graphql-soup-transport', () => ({
  graphqlSoupProjectionSupported: () => true,
}));

vi.mock('./soup-entity', () => ({
  graphqlSoupEntity: graphqlSoupEntityMock,
  graphqlSoupRecordDisplayable: () => true,
  graphqlSoupRecordListed: graphqlSoupRecordListedMock,
}));

vi.mock('@queries/client', async () => {
  const { QueryClient } = await import('@tanstack/solid-query');
  return { queryClient: new QueryClient() };
});

import { queryClient } from '@queries/client';
import type {
  CacheRevision,
  MutationSettlement,
} from '../../../graphql-cache/protocol';
import { publishEmailTrashAcknowledgement } from '../../../service-clients/service-storage/email-mailbox-effects-exchange';
import { authKeys } from '../../auth/keys';
import {
  delegateChannelNotificationRefresh,
  disposeChannelNotificationRefresh,
} from '../../channel/notification-refresh';
import { registerChannelNotificationRefresh } from '../../channel/register-notification-refresh';
import {
  EMAIL_TRASH_HOLD_MS,
  emailFolderWrite,
  emailTrashHoldsOf,
  holdEmailRestore,
  holdEmailTrash,
  pendingEmailTrashKeys,
} from '../../email/trash-visibility';
import {
  getActiveGraphqlSoupRevalidations,
  getUnmaintainedGraphqlSoupRevalidations,
  refreshActiveGraphqlSoupQueries,
  registerActiveGraphqlSoupQuery,
} from './active-queries';
import { soupCacheTelemetry } from './cache-activity-telemetry';
import { createSoupLiveQuery } from './create-soup-live-query';
import {
  FEED_INSERT_GRACE_MS,
  FEED_INSERT_RETAIN_MS,
  insertIntoMissingSoupFeeds,
  resetSoupFeedInserts,
} from './feed-inserts';
import { createGraphqlSoupItemsQuery } from './items';
import {
  createGraphqlSoupDeletion,
  GRAPHQL_SOUP_DELETE_MUTATION_KEY,
} from './optimistic-deletions';
import { hideGraphqlSoupEntitiesAsDone } from './optimistic-done';

/**
 * Each test names its list by a descriptor; `listInputMock` gives the
 * first-page input the list reads for it, sorted as the descriptor names.
 */
function createListQuery(
  list: () => unknown,
  options: Parameters<typeof createGraphqlSoupItemsQuery>[1]
) {
  return createGraphqlSoupItemsQuery(() => {
    const descriptor = list();
    const initial = (
      listInputMock(descriptor) as { initial?: SoupInitialInput } | undefined
    )?.initial;
    const sort = (descriptor as { sort?: FeedSort | 'name' } | undefined)?.sort;
    return initial && sort
      ? { ...initial, sortMethod: sortMethodOf(sort) }
      : initial;
  }, options);
}

function sortMethodOf(sort: FeedSort | 'name'): SoupInitialInput['sortMethod'] {
  return sort.toUpperCase() as SoupInitialInput['sortMethod'];
}

type FakeExecution = {
  document: DocumentNode;
  context: Partial<OperationContext>;
  variables: Record<string, unknown>;
  fail(error: CombinedError): void;
  next(
    data: unknown,
    metadata?: {
      source: 'live-network' | 'normalized-cache-hit' | 'affected-cache-reread';
      revision?: string;
      persistence?: Promise<string | undefined>;
      requestedAt?: number;
    },
    error?: CombinedError
  ): void;
};

type SoupPageFixture = {
  items: unknown[];
  next_cursor: string | null;
  stamps?: unknown[];
};

/** A record in the fake device cache of the feed insert tests. */
type CachedDocument = {
  __typename:
    | 'GraphqlSoupDocument'
    | 'GraphqlSoupChannel'
    | 'GraphqlSoupCalendarEvent'
    | 'GraphqlSoupEmailThread';
  // What the entity mapper gives the row, which the overlays key by.
  type: 'document' | 'channel' | 'calendarEvent' | 'emailThread';
  id: string;
  name?: string;
  facet?: string;
  /** The state of the viewer's notification about it, none if deleted. */
  notificationState?: 'UNSEEN' | 'SEEN' | 'DONE';
  createdAt: string;
  updatedAt: string;
};

type FeedSort = 'notified_at' | 'touched_by_me' | 'updated_at';

function graphqlSoupPage(page: SoupPageFixture) {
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
        ...(page.stamps ? { stamps: page.stamps } : {}),
      },
    },
  };
}

function makeFakeClient(onExecute?: (execution: FakeExecution) => void): {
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
      fail: (error) =>
        subject.next({ operation, error, stale: false, hasNext: false }),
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
    return subject.source;
  };

  return {
    executions,
    client: {
      executeQuery: execute,
    } as unknown as Client,
  };
}

function deferred<T>() {
  let resolve!: (value: T) => void;
  let reject!: (error: Error) => void;
  const promise = new Promise<T>((res, rej) => {
    resolve = res;
    reject = rej;
  });
  return { promise, resolve, reject };
}

const cacheActivity = vi.spyOn(soupCacheTelemetry, 'record');

/**
 * Waits until a local evaluation that read the cache at `revision` has
 * published its rows. Evaluations run one at a time and record
 * `authority-local` when they publish, so a publication after that read is
 * the evaluation that made it, or a later one.
 */
async function localRowsPublishedAt(revision: string) {
  await vi.waitFor(() => {
    const published = cacheActivity.mock.calls.flatMap(([activity], index) =>
      activity === 'authority-local'
        ? [cacheActivity.mock.invocationCallOrder[index]]
        : []
    );
    const read = entityFilterMock.mock.settledResults.some(
      (result, index) =>
        result.type === 'fulfilled' &&
        (result.value as { revision?: string } | undefined)?.revision ===
          revision &&
        published.some(
          (order) => order > entityFilterMock.mock.invocationCallOrder[index]
        )
    );
    expect(read).toBe(true);
  });
}

/** Cached Mail thread records for `readRecordsByKeys`, named by their keys. */
function mailThreadRecords(requested: string[]) {
  return requested.map((key) => ({
    recordKey: key,
    record: {
      __typename: 'GraphqlSoupEmailThread',
      id: key.split(':')[1],
      name: key,
      mailAllPreview: {
        id: `${key}-preview`,
        subject: key,
        snippet: 'canonical',
        isDraft: false,
        senderEmail: null,
        senderName: null,
        senderPhotoUrl: null,
      },
      mailDraftPreview: null,
      mailSentPreview: null,
    },
  }));
}

describe('createGraphqlSoupItemsQuery', () => {
  beforeEach(() => {
    queryClient.clear();
    vi.clearAllMocks();
    graphqlSoupEntityMock.mockImplementation((record) => record);
    graphqlSoupRecordListedMock.mockImplementation(() => true);
    getGraphqlSoupCacheHostMock.mockReturnValue(undefined);
    listInputMock.mockReturnValue({
      initial: { limit: 50, sortMethod: 'UPDATED_AT' },
    });
  });

  it.each([true, false])(
    'distinguishes a partial channel cache from a resolved page (online: %s)',
    async (online) => {
      const connection = vi
        .spyOn(navigator, 'onLine', 'get')
        .mockReturnValue(online);
      const fake = makeFakeClient();
      getGraphqlSoupClientMock.mockReturnValue(fake.client);
      entityFilterMock.mockResolvedValue({
        kind: 'live-query',
        revision: parseCacheRevision(REVISION_0),
        reset: true,
        keys: [],
        upserts: [],
        patches: [],
        removed: [],
        retainedKeys: [],
        optimistic: false,
      });
      getGraphqlSoupCacheHostMock.mockReturnValue({
        liveQueries: true,
        currentRevision: async () => REVISION_0,
        entityFilter: entityFilterMock,
        onCacheChanged: () => () => {},
        onCacheGenerationChanged: () => () => {},
      });
      const ready = deferred<void>();
      const { source, dispose } = createRoot((dispose) => {
        const source = createSoupLiveQuery(
          () => ({ sortMethod: 'UPDATED_AT', limit: 100 }),
          () => ({ projection: 'channel-list' })
        );
        createComputed(() => {
          if (source.cacheStatus() === 'ready') ready.resolve();
        });
        return { source, dispose };
      });
      try {
        await ready.promise;
        expect(source.data()).toEqual([]);
        expect(source.hasPageData()).toBe(false);
        expect(source.isLoading()).toBe(online);
        fake.executions[0].next(
          graphqlSoupPage({ items: [], next_cursor: null })
        );
        expect(source.isLoading()).toBe(false);
        expect(source.hasPageData()).toBe(true);
        expect(source.data()).toEqual([]);
      } finally {
        dispose();
        connection.mockRestore();
      }
    }
  );

  it('does not use a previous-input placeholder as evidence of a current page', () => {
    const fake = makeFakeClient();
    getGraphqlSoupClientMock.mockReturnValue(fake.client);
    const { source, dispose, setLimit } = createRoot((dispose) => {
      const [limit, setLimit] = createSignal(1);
      return {
        source: createSoupLiveQuery(
          () => ({ sortMethod: 'UPDATED_AT', limit: limit() }),
          () => ({ keepPreviousData: true })
        ),
        dispose,
        setLimit,
      };
    });
    try {
      fake.executions[0].next(
        graphqlSoupPage({ items: [{ id: 'one' }], next_cursor: null })
      );
      expect(source.hasPageData()).toBe(true);
      setLimit(2);
      expect(source.data()?.map(({ id }) => id)).toEqual(['one']);
      expect(source.hasPageData()).toBe(false);
      fake.executions[1].next(
        graphqlSoupPage({ items: [], next_cursor: null })
      );
      expect(source.hasPageData()).toBe(true);
      expect(source.data()).toEqual([]);
    } finally {
      dispose();
    }
  });

  it('retains CRM and PR dependencies on opaque continuation pages', async () => {
    const fake = makeFakeClient();
    getGraphqlSoupClientMock.mockReturnValue(fake.client);
    const { query, dispose } = createRoot((dispose) => ({
      query: createSoupLiveQuery(() => ({
        sortMethod: 'UPDATED_AT',
        filters: {
          crmCompanyFilter: {
            literal: { id: '00000000-0000-0000-0000-000000000000' },
          },
          crmContactFilter: { literal: { hidden: false } },
        },
      })),
      dispose,
    }));
    try {
      await vi.waitFor(() => expect(fake.executions).toHaveLength(1));
      expect(fake.executions[0].context.externalCacheWriteTypes).toEqual([
        'GraphqlSoupCrmContact',
        'GraphqlSoupForeignEntity',
      ]);
      fake.executions[0].next(
        graphqlSoupPage({ items: [], next_cursor: 'page-2' })
      );
      const more = query.fetchNextPage();
      await vi.waitFor(() => expect(fake.executions).toHaveLength(2));
      expect(fake.executions[1].variables).toMatchObject({
        input: { continuation: { cursor: 'page-2' } },
      });
      expect(fake.executions[1].context.externalCacheWriteTypes).toEqual([
        'GraphqlSoupCrmContact',
        'GraphqlSoupForeignEntity',
      ]);
      fake.executions[1].next(
        graphqlSoupPage({ items: [], next_cursor: null })
      );
      await more;
    } finally {
      dispose();
    }
  });

  it.each([
    { entityType: 'CHANNEL', typename: 'GraphqlSoupChannel' },
    { entityType: 'DOCUMENT', typename: 'GraphqlSoupDocument' },
    { entityType: 'FOREIGN_ENTITY', typename: 'GraphqlSoupForeignEntity' },
  ] as const)(
    'resolves an all-cached $entityType lookup without a network request',
    async ({ entityType, typename }) => {
      const fake = makeFakeClient();
      getGraphqlSoupClientMock.mockReturnValue(fake.client);
      const key = `${typename}:cached`;
      const changes = new Set<(revision: string) => void>();
      const evaluation = deferred<LiveQueryUpdate>();
      entityFilterMock.mockImplementation((args) =>
        args.liveQuery?.release
          ? Promise.resolve({ kind: 'unsupported' })
          : evaluation.promise
      );
      getGraphqlSoupCacheHostMock.mockReturnValue({
        liveQueries: true,
        currentRevision: async () => REVISION_0,
        entityFilter: entityFilterMock,
        onCacheChanged: (callback: (revision: string) => void) => {
          changes.add(callback);
          return () => changes.delete(callback);
        },
        onCacheGenerationChanged: () => () => {},
      });
      const ready = deferred<void>();
      const { query, dispose } = createRoot((dispose) => {
        const query = createListQuery(
          () => ({ params: {}, body: {} }),
          () => ({
            enabled: true,
            ...(entityType === 'CHANNEL'
              ? { projection: 'channel-list' as const }
              : {}),
            cacheFirstEntities: [{ entityType, entityId: 'cached' }],
          })
        );
        createComputed(() => {
          if (query.cacheStatus?.() === 'ready') ready.resolve();
        });
        return { query, dispose };
      });
      try {
        expect(query.cacheStatus?.()).toBe('loading');
        expect(entityFilterMock).toHaveBeenCalledWith(
          expect.objectContaining({
            baseline: [],
            liveQuery: expect.any(Object),
          })
        );
        expect(fake.executions).toHaveLength(0);
        evaluation.resolve({
          kind: 'live-query',
          revision: parseCacheRevision(REVISION_0),
          reset: true,
          keys: [key],
          upserts: [
            {
              recordKey: key,
              record: {
                __typename: typename,
                id: 'cached',
                createdAt: '2026-01-01T00:00:00Z',
                updatedAt: '2026-01-01T00:00:00Z',
              },
            },
          ],
          patches: [],
          removed: [],
          retainedKeys: [],
          optimistic: false,
        });
        await ready.promise;
        expect(query.data()?.entities.map(({ id }) => id)).toEqual(['cached']);
        expect(query.cacheStatus?.()).toBe('ready');
        expect(query.isFetching()).toBe(false);
        expect(query.isEnabled()).toBe(true);
        expect(fake.executions).toHaveLength(0);
        expect(getActiveGraphqlSoupRevalidations(fake.client)).toHaveLength(1);
        const entered = vi.fn();
        const trace = {
          run<T>(work: () => T): T {
            entered();
            return work();
          },
        };
        const refresh = query.refresh(trace);
        await vi.waitFor(() => expect(fake.executions).toHaveLength(1));
        const parent = fake.executions[0].context[TRACE_PARENT_CONTEXT_KEY];
        expect(parent).toBeDefined();
        parent?.run(() => {});
        expect(entered).toHaveBeenCalledOnce();
        fake.executions[0].next(
          graphqlSoupPage({
            items: [{ __typename: typename, id: 'cached' }],
            next_cursor: null,
          })
        );
        await refresh;
        expect(fake.executions).toHaveLength(1);
        entityFilterMock.mockResolvedValue({
          kind: 'live-query',
          revision: parseCacheRevision(REVISION_2),
          reset: true,
          keys: [],
          upserts: [],
          patches: [],
          removed: [],
          retainedKeys: [],
          optimistic: false,
        });
        for (const changed of changes) changed(REVISION_2);
        await vi.waitFor(() => expect(query.data()?.entities).toEqual([]));
      } finally {
        dispose();
      }
    }
  );

  it.each([100, 200])(
    'shares PR records between a list and detail at %s cached records',
    async (size) => {
      const fake = makeFakeClient();
      getGraphqlSoupClientMock.mockReturnValue(fake.client);
      const callbacks = new Set<(revision: string) => void>();
      let revision = REVISION_0;
      const stack: CodeReviewStack = {
        id: 'stack-1',
        source: 'provider_native',
        position: 1,
        items: [
          {
            providerId: 'provider-1',
            macroPrId: 'pr-0',
            number: 1,
            title: 'First change',
            status: 'open',
            url: 'https://github.com/owner/repo/pull/1',
          },
          {
            providerId: 'provider-2',
            number: 2,
            title: 'Second change',
            status: 'draft',
            url: 'https://github.com/owner/repo/pull/2',
          },
        ],
      };
      const records = new Map(
        Array.from({ length: size }, (_, index) => [
          `pr-${index}`,
          {
            __typename: 'GraphqlSoupForeignEntity' as const,
            id: `pr-${index}`,
            createdAt: '2026-01-01T00:00:00Z',
            updatedAt: '2026-01-01T00:00:00Z',
            sourceMetadata: {
              status: 'open',
              stack: index === 0 ? stack : null,
            },
          },
        ])
      );
      const requested: string[][] = [];
      entityFilterMock.mockImplementation(async (args) => {
        if (args.liveQuery?.release) return { kind: 'unsupported' };
        const id = args.filters.foreignEntityFilter?.literal?.id;
        const ids = id ? [id] : ['pr-0', 'pr-1'];
        requested.push(ids);
        const selected = ids.flatMap((key) => {
          const record = records.get(key);
          return record
            ? [{ recordKey: `GraphqlSoupForeignEntity:${key}`, record }]
            : [];
        });
        return {
          kind: 'live-query',
          revision: parseCacheRevision(revision),
          reset: true,
          keys: selected.map(({ recordKey }) => recordKey),
          upserts: selected,
          patches: [],
          removed: [],
          retainedKeys: [],
          optimistic: false,
        };
      });
      getGraphqlSoupCacheHostMock.mockReturnValue({
        liveQueries: true,
        currentRevision: async () => revision,
        entityFilter: entityFilterMock,
        onCacheChanged: (callback: (value: string) => void) => {
          callbacks.add(callback);
          return () => callbacks.delete(callback);
        },
        onCacheGenerationChanged: () => () => {},
      });
      const { list, detail, dispose } = createRoot((dispose) => ({
        list: createSoupLiveQuery(
          () => ({ sortMethod: 'UPDATED_AT', limit: 2 }),
          () => ({
            cacheFirstEntities: [
              { entityType: 'FOREIGN_ENTITY', entityId: 'pr-0' },
              { entityType: 'FOREIGN_ENTITY', entityId: 'pr-1' },
            ],
            showSupportedForeignEntities: true,
          })
        ),
        detail: createSoupLiveQuery(
          () => ({
            sortMethod: 'UPDATED_AT',
            limit: 1,
            filters: { foreignEntityFilter: { literal: { id: 'pr-0' } } },
          }),
          () => ({
            cacheFirstEntities: [
              { entityType: 'FOREIGN_ENTITY', entityId: 'pr-0' },
            ],
            showSupportedForeignEntities: true,
          })
        ),
        dispose,
      }));
      try {
        await vi.waitFor(() => expect(detail.data()).toHaveLength(1));
        await vi.waitFor(() => expect(list.data()).toHaveLength(2));
        expect(fake.executions).toHaveLength(0);
        expect(detail.data()?.[0]).toMatchObject({ sourceMetadata: { stack } });
        const updatedStack: CodeReviewStack = {
          ...stack,
          items: stack.items.map((item, index) =>
            index === 0
              ? { ...item, status: 'merged', title: 'Merged change' }
              : item
          ),
        };
        const unrelated = list.data()?.[1];
        records.set('pr-0', {
          ...records.get('pr-0')!,
          sourceMetadata: { status: 'closed', stack: updatedStack },
        });
        revision = REVISION_1;
        for (const callback of callbacks) callback(revision);
        await vi.waitFor(() =>
          expect(detail.data()?.[0]).toMatchObject({
            sourceMetadata: { status: 'closed', stack: updatedStack },
          })
        );
        await vi.waitFor(() =>
          expect(list.data()?.[0]).toMatchObject({
            sourceMetadata: { status: 'closed', stack: updatedStack },
          })
        );
        expect(list.data()?.[1]).toEqual(unrelated);
        expect(fake.executions).toHaveLength(0);
        expect(Math.max(...requested.map((ids) => ids.length))).toBe(2);
        expect(requested.flat()).not.toContain(`pr-${size - 1}`);
        records.set('pr-0', {
          ...records.get('pr-0')!,
          sourceMetadata: { status: 'closed', stack: null },
        });
        revision = REVISION_2;
        for (const callback of callbacks) callback(revision);
        await vi.waitFor(() =>
          expect(detail.data()?.[0]).toMatchObject({
            sourceMetadata: { stack: null },
          })
        );
        await vi.waitFor(() =>
          expect(list.data()?.[0]).toMatchObject({
            sourceMetadata: { stack: null },
          })
        );
        expect(list.data()?.[1]).toEqual(unrelated);
        expect(fake.executions).toHaveLength(0);
      } finally {
        dispose();
      }
    }
  );

  it('keeps cached entities and a stable missing-ID request through pagination and retry', async () => {
    const fake = makeFakeClient();
    getGraphqlSoupClientMock.mockReturnValue(fake.client);
    const cached = {
      __typename: 'GraphqlSoupChannel' as const,
      id: 'cached',
      createdAt: '2026-01-01T00:00:00Z',
      updatedAt: '2026-01-01T00:00:00Z',
    };
    const callbacks = new Set<(revision: string) => void>();
    getGraphqlSoupCacheHostMock.mockReturnValue({
      liveQueries: true,
      currentRevision: async () => REVISION_0,
      entityFilter: entityFilterMock,
      onCacheChanged: (callback: (revision: string) => void) => {
        callbacks.add(callback);
        return () => callbacks.delete(callback);
      },
      onCacheGenerationChanged: () => () => {},
    });
    entityFilterMock.mockImplementation(async (args) => ({
      kind: 'live-query',
      revision: parseCacheRevision(REVISION_1),
      reset: true,
      keys: [
        'GraphqlSoupChannel:cached',
        ...args.baseline.map(({ key }: { key: string }) => key),
      ],
      upserts: [{ recordKey: 'GraphqlSoupChannel:cached', record: cached }],
      patches: [],
      removed: [],
      retainedKeys: args.baseline.map(({ key }: { key: string }) => key),
      optimistic: false,
    }));
    const { query, dispose } = createRoot((dispose) => ({
      query: createSoupLiveQuery(
        () => ({ sortMethod: 'CREATED_AT', limit: 4 }),
        () => ({
          cacheFirstEntities: [
            { entityType: 'CHANNEL', entityId: 'cached' },
            { entityType: 'DOCUMENT', entityId: 'cached' },
            { entityType: 'CHANNEL', entityId: 'first' },
            { entityType: 'CHANNEL', entityId: 'second' },
          ],
        })
      ),
      dispose,
    }));
    try {
      await vi.waitFor(() => expect(fake.executions).toHaveLength(1));
      const request = fake.executions[0].variables;
      expect(JSON.stringify(request)).not.toContain('"channelId":"cached"');
      expect(JSON.stringify(request)).toContain('"channelId":"first"');
      expect(JSON.stringify(request)).toContain('"channelId":"second"');
      expect(JSON.stringify(request)).toContain('"id":"cached"');
      const persistence = deferred<string | undefined>();
      fake.executions[0].next(
        graphqlSoupPage({
          items: [{ ...cached, id: 'first' }],
          next_cursor: 'page-2',
        }),
        { source: 'live-network', persistence: persistence.promise }
      );
      expect(query.data()?.map((row) => row.id)).toEqual(['cached', 'first']);
      const more = query.fetchNextPage();
      await vi.waitFor(() => expect(fake.executions).toHaveLength(2));
      for (const callback of callbacks) callback(REVISION_1);
      await vi.waitFor(() => expect(query.cacheStatus()).toBe('ready'));
      expect(fake.executions).toHaveLength(2);
      fake.executions[1].fail(
        new CombinedError({ networkError: new Error('page unavailable') })
      );
      await more;
      expect(query.data()?.map((row) => row.id)).toEqual(['cached', 'first']);
      expect(query.fetchError()).toBeDefined();

      const retry = query.refresh();
      await vi.waitFor(() => expect(fake.executions).toHaveLength(3));
      expect(fake.executions[2].variables).toEqual(request);
      fake.executions[2].next(
        graphqlSoupPage({
          items: [{ ...cached, id: 'first' }],
          next_cursor: 'page-2',
        })
      );
      await vi.waitFor(() => expect(fake.executions).toHaveLength(4));
      fake.executions[3].next(
        graphqlSoupPage({
          items: [
            { ...cached, id: 'second' },
            { ...cached, __typename: 'GraphqlSoupDocument', id: 'cached' },
          ],
          next_cursor: null,
        })
      );
      await retry;
      persistence.resolve(undefined);
      expect(
        query
          .data()
          ?.map((row) => `${row.__typename}:${row.id}`)
          .sort()
      ).toEqual([
        'GraphqlSoupChannel:cached',
        'GraphqlSoupChannel:first',
        'GraphqlSoupChannel:second',
        'GraphqlSoupDocument:cached',
      ]);
      expect(query.hasNextPage()).toBe(false);
      expect(fake.executions).toHaveLength(4);
      const deletion = createGraphqlSoupDeletion([
        'GraphqlSoupDocument:cached',
      ]);
      const pending = deferred<void>();
      const mutation = queryClient.getMutationCache().build(queryClient, {
        mutationKey: GRAPHQL_SOUP_DELETE_MUTATION_KEY,
        onMutate: () => ({ graphqlDeletion: deletion }),
        mutationFn: () => pending.promise,
        onSettled: () => deletion.release(),
      });
      const completion = mutation.execute(undefined);
      try {
        await vi.waitFor(() =>
          expect(
            query
              .data()
              ?.map((row) => `${row.__typename}:${row.id}`)
              .sort()
          ).toEqual([
            'GraphqlSoupChannel:cached',
            'GraphqlSoupChannel:first',
            'GraphqlSoupChannel:second',
          ])
        );
      } finally {
        pending.resolve();
        await completion;
      }
      expect(query.data()).toHaveLength(4);
    } finally {
      dispose();
    }
  });

  it('keeps missing-record hydration stable when its predicate fails after a page', async () => {
    const fake = makeFakeClient();
    getGraphqlSoupClientMock.mockReturnValue(fake.client);
    const changes = new Set<(revision: string) => void>();
    const cached = { __typename: 'GraphqlSoupChannel' as const, id: 'cached' };
    entityFilterMock.mockResolvedValue({
      kind: 'live-query',
      revision: parseCacheRevision(REVISION_1),
      reset: true,
      keys: ['GraphqlSoupChannel:cached'],
      upserts: [{ recordKey: 'GraphqlSoupChannel:cached', record: cached }],
      patches: [],
      removed: [],
      retainedKeys: [],
      optimistic: false,
    });
    getGraphqlSoupCacheHostMock.mockReturnValue({
      liveQueries: true,
      currentRevision: async () => REVISION_1,
      entityFilter: entityFilterMock,
      onCacheChanged: (callback: (revision: string) => void) => {
        changes.add(callback);
        return () => changes.delete(callback);
      },
      onCacheGenerationChanged: () => () => {},
    });
    const { query, dispose } = createRoot((dispose) => ({
      query: createSoupLiveQuery(
        () => ({ sortMethod: 'CREATED_AT', limit: 2 }),
        () => ({
          cacheFirstEntities: [
            { entityType: 'CHANNEL', entityId: 'cached' },
            { entityType: 'CHANNEL', entityId: 'missing' },
          ],
        })
      ),
      dispose,
    }));
    try {
      await vi.waitFor(() => expect(fake.executions).toHaveLength(1));
      expect(JSON.stringify(fake.executions[0].variables)).not.toContain(
        '"channelId":"cached"'
      );
      entityFilterMock.mockRejectedValue(new Error('predicate unavailable'));
      for (const changed of changes) changed(REVISION_1);
      await vi.waitFor(() => expect(query.cacheStatus()).toBe('error'));
      fake.executions[0].next(
        graphqlSoupPage({
          items: [{ ...cached, id: 'missing' }],
          next_cursor: null,
        })
      );
      await vi.waitFor(() => expect(query.isFetching()).toBe(false));
      expect(query.data()?.map((row) => row.id)).toEqual(['cached', 'missing']);
      expect(fake.executions).toHaveLength(1);
    } finally {
      dispose();
    }
  });

  it.each(['channel-list', undefined] as const)(
    'falls back to missing-record hydration when cache revisions trail writes (projection: %s)',
    async (projection) => {
      const fake = makeFakeClient();
      getGraphqlSoupClientMock.mockReturnValue(fake.client);
      const changes = new Set<(revision: string) => void>();
      const reads: ReturnType<typeof deferred<LiveQueryUpdate>>[] = [];
      const stale: LiveQueryUpdate = {
        kind: 'live-query',
        revision: parseCacheRevision(REVISION_1),
        reset: true,
        keys: [],
        upserts: [],
        patches: [],
        removed: [],
        retainedKeys: [],
        optimistic: false,
      };
      entityFilterMock.mockImplementation((args) => {
        if (!args.liveQuery || args.liveQuery.release)
          return Promise.resolve({ kind: 'unsupported' });
        const read = deferred<LiveQueryUpdate>();
        reads.push(read);
        return read.promise;
      });
      getGraphqlSoupCacheHostMock.mockReturnValue({
        liveQueries: true,
        currentRevision: async () => REVISION_1,
        entityFilter: entityFilterMock,
        onCacheChanged: (callback: (revision: string) => void) => {
          changes.add(callback);
          return () => changes.delete(callback);
        },
        onCacheGenerationChanged: () => () => {},
      });
      const { query, dispose } = createRoot((dispose) => ({
        query: createSoupLiveQuery(
          () => ({ sortMethod: 'CREATED_AT', limit: 1 }),
          () => ({
            projection,
            cacheFirstEntities: [
              { entityType: 'CHANNEL', entityId: 'missing' },
            ],
          })
        ),
        dispose,
      }));
      try {
        expect(reads).toHaveLength(1);
        for (const changed of changes) changed(REVISION_2);
        for (let index = 0; index < 3; index++) {
          reads[index].resolve(stale);
          await Promise.resolve();
        }
        await vi.waitFor(() => expect(fake.executions).toHaveLength(1));
        expect(query.cacheStatus()).toBe('error');
        fake.executions[0].next(
          graphqlSoupPage({
            items: [{ __typename: 'GraphqlSoupChannel', id: 'missing' }],
            next_cursor: null,
          })
        );
        expect(query.data()?.map((row) => row.id)).toEqual(['missing']);
        expect(query.isFetching()).toBe(false);
      } finally {
        dispose();
        for (const read of reads) read.resolve(stale);
      }
    }
  );

  it.each([
    { entityType: 'DOCUMENT', typename: 'GraphqlSoupDocument' },
    { entityType: 'PROJECT', typename: 'GraphqlSoupProject' },
  ] as const)(
    'does not refetch 100 warm $entityType favorites after a predicate failure',
    async ({ entityType, typename }) => {
      const fake = makeFakeClient();
      getGraphqlSoupClientMock.mockReturnValue(fake.client);
      const changes = new Set<(revision: string) => void>();
      let fails = false;
      entityFilterMock.mockImplementation((args) => {
        if (args.liveQuery?.release)
          return Promise.resolve({ kind: 'unsupported' });
        if (fails) return Promise.reject(new Error('predicate unavailable'));
        const id =
          args.filters.documentFilter?.literal?.id ??
          args.filters.projectFilter?.literal?.projectIdSelf;
        const record = { __typename: typename, id };
        return Promise.resolve({
          kind: 'live-query',
          revision: parseCacheRevision(REVISION_1),
          reset: true,
          keys: [`${typename}:${id}`],
          upserts: [{ recordKey: `${typename}:${id}`, record }],
          patches: [],
          removed: [],
          retainedKeys: [],
          optimistic: false,
        });
      });
      getGraphqlSoupCacheHostMock.mockReturnValue({
        liveQueries: true,
        currentRevision: async () => REVISION_1,
        entityFilter: entityFilterMock,
        onCacheChanged: (callback: (revision: string) => void) => {
          changes.add(callback);
          return () => changes.delete(callback);
        },
        onCacheGenerationChanged: () => () => {},
      });
      const { queries, dispose } = createRoot((dispose) => ({
        queries: Array.from({ length: 100 }, (_, index) => {
          const id = `favorite-${index}`;
          return createSoupLiveQuery(
            () => ({
              sortMethod: 'UPDATED_AT',
              limit: 1,
              filters:
                entityType === 'DOCUMENT'
                  ? { documentFilter: { literal: { id } } }
                  : { projectFilter: { literal: { projectIdSelf: id } } },
            }),
            () => ({ cacheFirstEntities: [{ entityType, entityId: id }] })
          );
        }),
        dispose,
      }));
      try {
        await vi.waitFor(() =>
          expect(
            queries.every((query) => query.cacheStatus() === 'ready')
          ).toBe(true)
        );
        expect(fake.executions).toHaveLength(0);
        fails = true;
        for (const changed of changes) changed(REVISION_2);
        await vi.waitFor(() =>
          expect(
            queries.every((query) => query.cacheStatus() === 'error')
          ).toBe(true)
        );
        expect(fake.executions).toHaveLength(0);
        for (const [index, query] of queries.entries()) {
          expect(query.data()?.map((record) => record.id)).toEqual([
            `favorite-${index}`,
          ]);
        }
      } finally {
        dispose();
      }
    }
  );

  it.each([
    {
      entityType: 'CHANNEL',
      typename: 'GraphqlSoupChannel',
      projection: 'channel-list',
    },
    {
      entityType: 'DOCUMENT',
      typename: 'GraphqlSoupDocument',
      projection: undefined,
    },
  ] as const)(
    'retains warm $entityType rows on predicate failure and accepts recovered membership',
    async ({ entityType, typename, projection }) => {
      const fake = makeFakeClient();
      getGraphqlSoupClientMock.mockReturnValue(fake.client);
      const changes = new Set<(revision: string) => void>();
      let fails = false;
      let removed = false;
      entityFilterMock.mockImplementation((args) => {
        if (args.liveQuery?.release)
          return Promise.resolve({ kind: 'unsupported' });
        if (fails) return Promise.reject(new Error('predicate unavailable'));
        return Promise.resolve({
          kind: 'live-query',
          revision: parseCacheRevision(removed ? REVISION_2 : REVISION_1),
          reset: true,
          keys: removed ? [] : [`${typename}:cached`],
          upserts: removed
            ? []
            : [
                {
                  recordKey: `${typename}:cached`,
                  record: { __typename: typename, id: 'cached' },
                },
              ],
          patches: [],
          removed: [],
          retainedKeys: [],
          optimistic: false,
        });
      });
      getGraphqlSoupCacheHostMock.mockReturnValue({
        liveQueries: true,
        currentRevision: async () => REVISION_1,
        entityFilter: entityFilterMock,
        onCacheChanged: (callback: (revision: string) => void) => {
          changes.add(callback);
          return () => changes.delete(callback);
        },
        onCacheGenerationChanged: () => () => {},
      });
      const { query, dispose } = createRoot((dispose) => ({
        query: createSoupLiveQuery(
          () => ({ sortMethod: 'CREATED_AT', limit: 1 }),
          () => ({
            projection,
            cacheFirstEntities: [{ entityType, entityId: 'cached' }],
          })
        ),
        dispose,
      }));
      try {
        await vi.waitFor(() => expect(query.cacheStatus()).toBe('ready'));
        expect(query.data()?.map((row) => row.id)).toEqual(['cached']);
        expect(fake.executions).toHaveLength(0);

        fails = true;
        for (const changed of changes) changed(REVISION_2);
        await vi.waitFor(() => expect(query.cacheStatus()).toBe('error'));
        expect(query.data()?.map((row) => row.id)).toEqual(['cached']);
        expect(query.isFetching()).toBe(false);
        expect(fake.executions).toHaveLength(0);

        fails = false;
        removed = true;
        for (const changed of changes) changed(REVISION_2);
        await vi.waitFor(() => expect(query.cacheStatus()).toBe('ready'));
        expect(query.data()).toEqual([]);
        // The now-missing identity uses the ordinary one-time hydration path.
        expect(fake.executions).toHaveLength(1);
        fake.executions[0].next(
          graphqlSoupPage({ items: [], next_cursor: null }),
          { source: 'live-network', revision: REVISION_2 }
        );
        await vi.waitFor(() => expect(query.isFetching()).toBe(false));
        expect(query.data()).toEqual([]);
        for (const changed of changes) changed(REVISION_2);
        await vi.waitFor(() => expect(query.cacheStatus()).toBe('ready'));
        expect(fake.executions).toHaveLength(1);
      } finally {
        dispose();
      }
    }
  );

  it('restarts missing-ID hydration after a cache generation changes', async () => {
    const fake = makeFakeClient();
    getGraphqlSoupClientMock.mockReturnValue(fake.client);
    const cached = {
      __typename: 'GraphqlSoupChannel' as const,
      id: 'cached',
      createdAt: '2026-01-01T00:00:00Z',
      updatedAt: '2026-01-01T00:00:00Z',
    };
    let hasCachedRow = true;
    const generations = new Set<() => void>();
    entityFilterMock.mockImplementation(async () => ({
      kind: 'live-query',
      revision: parseCacheRevision(REVISION_0),
      reset: true,
      keys: hasCachedRow ? ['GraphqlSoupChannel:cached'] : [],
      upserts: hasCachedRow
        ? [{ recordKey: 'GraphqlSoupChannel:cached', record: cached }]
        : [],
      patches: [],
      removed: [],
      retainedKeys: [],
      optimistic: false,
    }));
    getGraphqlSoupCacheHostMock.mockReturnValue({
      liveQueries: true,
      currentRevision: async () => REVISION_0,
      entityFilter: entityFilterMock,
      onCacheChanged: () => () => {},
      onCacheGenerationChanged: (callback: () => void) => {
        generations.add(callback);
        return () => generations.delete(callback);
      },
    });
    const { query, dispose } = createRoot((dispose) => ({
      query: createSoupLiveQuery(
        () => ({ sortMethod: 'CREATED_AT', limit: 2 }),
        () => ({
          projection: 'channel-list',
          cacheFirstEntities: [
            { entityType: 'CHANNEL', entityId: 'cached' },
            { entityType: 'CHANNEL', entityId: 'missing' },
          ],
        })
      ),
      dispose,
    }));
    try {
      await vi.waitFor(() => expect(fake.executions).toHaveLength(1));
      hasCachedRow = false;
      for (const changed of generations) changed();
      await vi.waitFor(() => expect(query.cacheStatus()).toBe('ready'));
      await vi.waitFor(() => expect(fake.executions).toHaveLength(2));
      expect(JSON.stringify(fake.executions[1].variables)).toContain(
        '"channelId":"cached"'
      );
      fake.executions[0].next(
        graphqlSoupPage({
          items: [{ ...cached, id: 'stale' }],
          next_cursor: null,
        })
      );
      expect(query.data()?.some((row) => row.id === 'stale')).not.toBe(true);
      fake.executions[1].next(
        graphqlSoupPage({
          items: [cached, { ...cached, id: 'missing' }],
          next_cursor: null,
        })
      );
      expect(query.data()?.map((row) => row.id)).toEqual(['cached', 'missing']);
    } finally {
      dispose();
    }
  });

  it('fetches uncached channels without repeating a successful omission', async () => {
    const fake = makeFakeClient();
    getGraphqlSoupClientMock.mockReturnValue(fake.client);
    const { query, dispose } = createRoot((dispose) => ({
      query: createSoupLiveQuery(
        () => ({ sortMethod: 'CREATED_AT', limit: 1 }),
        () => ({
          projection: 'channel-list',
          cacheFirstEntities: [{ entityType: 'CHANNEL', entityId: 'missing' }],
        })
      ),
      dispose,
    }));
    try {
      await vi.waitFor(() => expect(fake.executions).toHaveLength(1));
      fake.executions[0].next(
        graphqlSoupPage({ items: [], next_cursor: null })
      );
      expect(query.data()).toEqual([]);
      expect(query.isFetching()).toBe(false);
      expect(fake.executions).toHaveLength(1);
    } finally {
      dispose();
    }
  });

  it.each([
    { name: 'current host', supported: true, includesInvite: true },
    { name: 'older host omits row', supported: false, includesInvite: false },
    {
      name: 'older host omits preview',
      supported: false,
      includesInvite: true,
    },
  ])(
    'keeps server mail during incomplete cache refreshes ($name)',
    async ({ supported, includesInvite }) => {
      const fake = makeFakeClient();
      getGraphqlSoupClientMock.mockReturnValue(fake.client);
      listInputMock.mockReturnValue({
        initial: { emailView: 'INBOX', sortMethod: 'UPDATED_AT', limit: 20 },
      });
      let revision = REVISION_1;
      let archived = false;
      let hydrated = false;
      let changed: (revision: string) => void = () => {};
      getGraphqlSoupCacheHostMock.mockReturnValue({
        currentRevision: async () => revision,
        entityFilter: entityFilterMock,
        onCacheChanged: (callback: typeof changed) => {
          changed = callback;
          return () => {};
        },
        onCacheGenerationChanged: () => () => {},
      });
      const normalKey = 'GraphqlSoupEmailThread:normal';
      const inviteKey = 'GraphqlSoupEmailThread:invite';
      entityFilterMock.mockImplementation(async () => ({
        kind: 'mail-page',
        revision,
        keys:
          includesInvite && !archived ? [inviteKey, normalKey] : [normalKey],
        ...(supported ? { retainedKeys: archived ? [] : [inviteKey] } : {}),
        sortTimestamps: ['2026-01-02T00:00:00Z', '2026-01-01T00:00:00Z'],
        nextCursor: null,
        optimistic: false,
      }));
      readRecordsByKeysMock.mockImplementation(async () => ({
        revision,
        records: mailThreadRecords([normalKey, inviteKey]).map((row) => ({
          ...row,
          record: {
            ...row.record,
            emailName: 'Preview from another tab',
            ...(!hydrated && row.recordKey === inviteKey
              ? { mailAllPreview: null }
              : {}),
          },
        })),
      }));
      const { query, dispose } = createRoot((dispose) => ({
        dispose,
        query: createListQuery(
          () => ({ params: {}, body: {} }),
          () => ({ enabled: true })
        ),
      }));
      try {
        fake.executions[0].next(
          graphqlSoupPage({
            items: ['invite', 'normal'].map((id) => ({
              __typename: 'GraphqlSoupEmailThread',
              id,
              emailName:
                id === 'invite' ? 'Calendar invitation' : 'Ordinary email',
              latestInboundMessageTs: '2026-01-02T00:00:00Z',
            })),
            next_cursor: null,
          })
        );
        await vi.waitFor(() => expect(query.data()?.entities).toHaveLength(2));
        revision = REVISION_2;
        changed(revision);
        await vi.waitFor(() =>
          expect(entityFilterMock).toHaveBeenCalledWith(
            expect.objectContaining({
              baseline: expect.arrayContaining([
                { key: inviteKey, sortTimestamp: '2026-01-02T00:00:00Z' },
              ]),
            })
          )
        );
        if (includesInvite)
          await vi.waitFor(() => expect(query.data()?.cachedMail).toBe(true));
        else
          await vi.waitFor(() =>
            expect(query.cacheMaintained?.()).not.toBe(true)
          );
        expect(query.data()?.entities.map((row) => row.id)).toEqual([
          'invite',
          'normal',
        ]);
        expect(query.data()?.entities[0]).toMatchObject({
          emailName: 'Calendar invitation',
        });
        expect(query.cacheMaintained?.()).toBe(false);
        expect(
          getActiveGraphqlSoupRevalidations(undefined, {
            unmaintainedOnly: true,
          })
        ).not.toHaveLength(0);
        if (supported) {
          archived = true;
          revision = '3';
          changed(revision);
          await vi.waitFor(() =>
            expect(query.data()?.entities.map((row) => row.id)).toEqual([
              'normal',
            ])
          );
        } else if (includesInvite) {
          hydrated = true;
          revision = '3';
          changed(revision);
          await vi.waitFor(() =>
            expect(query.data()?.entities[0]).toMatchObject({
              emailName: inviteKey,
            })
          );
        }
        if (!supported) {
          expect(query.cacheMaintained?.()).toBe(false);
          archived = true;
          revision = '4';
          changed(revision);
          const refresh = query.refresh();
          fake.executions.at(-1)!.next(
            graphqlSoupPage({
              items: [{ __typename: 'GraphqlSoupEmailThread', id: 'normal' }],
              next_cursor: null,
            }),
            { source: 'live-network', revision }
          );
          await refresh;
          expect(query.data()?.entities.map((row) => row.id)).toEqual([
            'normal',
          ]);
        }
      } finally {
        dispose();
      }
    }
  );

  it('keeps retained previews while read state changes before and after settlement', async () => {
    const fake = makeFakeClient();
    getGraphqlSoupClientMock.mockReturnValue(fake.client);
    let revision = '1';
    let changed: (revision: string) => void = () => {};
    let isRead = false;
    getGraphqlSoupCacheHostMock.mockReturnValue({
      currentRevision: async () => revision,
      entityFilter: entityFilterMock,
      onCacheChanged: (callback: typeof changed) => {
        changed = callback;
        return () => {};
      },
      onCacheGenerationChanged: () => () => {},
    });
    const key = 'GraphqlSoupEmailThread:invite';
    entityFilterMock.mockImplementation(async () => ({
      kind: 'mail-page',
      revision,
      keys: [key],
      retainedKeys: [key],
      sortTimestamps: ['2026-01-01T00:00:00Z'],
      nextCursor: null,
      optimistic: revision === '2',
    }));
    readRecordsByKeysMock.mockImplementation(async () => ({
      revision,
      records: [
        {
          recordKey: key,
          record: {
            __typename: 'GraphqlSoupEmailThread',
            id: 'invite',
            isRead,
            inboxVisible: true,
            isSignal: false,
            emailName: 'Another view',
            mailAllPreview: null,
          },
        },
      ],
    }));
    const { source, dispose } = createRoot((dispose) => ({
      dispose,
      source: createSoupLiveQuery(() => ({
        emailView: 'INBOX',
        sortMethod: 'UPDATED_AT',
        limit: 20,
      })),
    }));
    try {
      fake.executions[0].next(
        graphqlSoupPage({
          items: [
            {
              __typename: 'GraphqlSoupEmailThread',
              id: 'invite',
              isRead: false,
              inboxVisible: true,
              emailName: 'Invitation',
            },
          ],
          next_cursor: null,
        })
      );
      revision = '2';
      isRead = true;
      changed(revision);
      await vi.waitFor(() =>
        expect(source.data()?.[0]).toMatchObject({
          isRead: true,
          emailName: 'Invitation',
        })
      );
      expect(source.cacheMaintained()).toBe(false);
      revision = '3';
      changed(revision);
      await localRowsPublishedAt('3');
      expect(source.data()?.[0]).toMatchObject({
        isRead: true,
        emailName: 'Invitation',
      });
      isRead = false;
      revision = '4';
      changed(revision);
      await vi.waitFor(() =>
        expect(source.data()?.[0]).toMatchObject({
          isRead: false,
          emailName: 'Invitation',
        })
      );
    } finally {
      dispose();
    }
  });

  it('merges retained rows across a Mail cursor before publishing the next page', async () => {
    const fake = makeFakeClient();
    getGraphqlSoupClientMock.mockReturnValue(fake.client);
    let revision = '1';
    let changed: (revision: string) => void = () => {};
    getGraphqlSoupCacheHostMock.mockReturnValue({
      currentRevision: async () => revision,
      entityFilter: entityFilterMock,
      onCacheChanged: (callback: typeof changed) => {
        changed = callback;
        return () => {};
      },
      onCacheGenerationChanged: () => () => {},
    });
    const key = (id: string) => `GraphqlSoupEmailThread:${id}`;
    entityFilterMock.mockImplementation(async ({ mail }) => ({
      kind: 'mail-page',
      revision,
      keys: (mail.through === 'end'
        ? ['first', 'second', 'retained']
        : mail.cursor
          ? ['second']
          : ['first', 'retained']
      ).map(key),
      retainedKeys: mail.cursor ? [] : [key('retained')],
      sortTimestamps:
        mail.through === 'end'
          ? [
              '2026-01-03T00:00:00Z',
              '2026-01-02T00:00:00Z',
              '2026-01-01T00:00:00Z',
            ]
          : mail.cursor
            ? ['2026-01-02T00:00:00Z']
            : ['2026-01-03T00:00:00Z', '2026-01-01T00:00:00Z'],
      endCursor: mail.cursor || mail.through === 'end' ? 'end' : 'first',
      nextCursor: mail.cursor || mail.through === 'end' ? null : 'next',
      optimistic: false,
    }));
    readRecordsByKeysMock.mockImplementation(
      async (_host, _selection, keys) => ({
        revision,
        records: mailThreadRecords(keys),
      })
    );
    const { source, dispose } = createRoot((dispose) => ({
      dispose,
      source: createSoupLiveQuery(() => ({
        emailView: 'INBOX',
        sortMethod: 'UPDATED_AT',
        limit: 1,
      })),
    }));
    try {
      fake.executions[0].next(
        graphqlSoupPage({
          items: [
            {
              __typename: 'GraphqlSoupEmailThread',
              id: 'retained',
              emailName: 'Invitation',
            },
          ],
          next_cursor: null,
        })
      );
      revision = '2';
      changed(revision);
      await vi.waitFor(() => expect(source.cachedMail()).toBe(true));
      expect(source.data()?.map((row) => row.id)).toEqual([
        'first',
        'retained',
      ]);
      await source.fetchNextPage();
      expect(source.data()?.map((row) => row.id)).toEqual([
        'first',
        'second',
        'retained',
      ]);
    } finally {
      dispose();
    }
  });

  it('discards a local Mail projection when the server baseline exceeds its bound', async () => {
    const fake = makeFakeClient();
    getGraphqlSoupClientMock.mockReturnValue(fake.client);
    let revision = '1';
    let changed: (revision: string) => void = () => {};
    getGraphqlSoupCacheHostMock.mockReturnValue({
      currentRevision: async () => revision,
      entityFilter: entityFilterMock,
      onCacheChanged: (callback: typeof changed) => {
        changed = callback;
        return () => {};
      },
      onCacheGenerationChanged: () => () => {},
    });
    const key = 'GraphqlSoupEmailThread:one';
    entityFilterMock.mockImplementation(async () => ({
      kind: 'mail-page',
      revision,
      keys: [key],
      retainedKeys: [],
      sortTimestamps: ['2026-01-01T00:00:00Z'],
      nextCursor: null,
      endCursor: 'previous-depth',
      optimistic: false,
    }));
    readRecordsByKeysMock.mockImplementation(async () => ({
      revision,
      records: mailThreadRecords([key]),
    }));
    const { source, dispose } = createRoot((dispose) => ({
      dispose,
      source: createSoupLiveQuery(() => ({
        emailView: 'INBOX',
        sortMethod: 'UPDATED_AT',
        limit: 20,
      })),
    }));
    try {
      fake.executions[0].next(
        graphqlSoupPage({
          items: [{ __typename: 'GraphqlSoupEmailThread', id: 'one' }],
          next_cursor: null,
        })
      );
      revision = '2';
      changed(revision);
      await vi.waitFor(() => expect(source.cachedMail()).toBe(true));
      const refresh = source.refresh();
      const items = Array.from({ length: 5001 }, (_, i) => ({
        __typename: 'GraphqlSoupEmailThread',
        id: i === 0 ? 'one' : String(i),
        emailName: 'Fresh server row',
      }));
      fake.executions
        .at(-1)!
        .next(graphqlSoupPage({ items, next_cursor: null }), {
          source: 'live-network',
          revision: '3',
        });
      await refresh;
      revision = '4';
      changed(revision);
      await vi.waitFor(() => expect(source.cachedMail()).toBe(false));
      expect(source.cacheMaintained()).toBe(false);
      expect(source.data()?.[0]).toMatchObject({
        emailName: 'Fresh server row',
      });
      entityFilterMock.mockClear();
      source.resetToInitialPage();
      fake.executions.at(-1)!.next(
        graphqlSoupPage({
          items: [{ __typename: 'GraphqlSoupEmailThread', id: 'one' }],
          next_cursor: null,
        }),
        { source: 'normalized-cache-hit', revision }
      );
      await vi.waitFor(() => expect(entityFilterMock).toHaveBeenCalled());
      expect(entityFilterMock.mock.calls[0][0].mail.through).toBeUndefined();
    } finally {
      dispose();
    }
  });

  it('reconciles late server rows even when the local list is already longer', async () => {
    const fake = makeFakeClient();
    getGraphqlSoupClientMock.mockReturnValue(fake.client);
    let revision = '1';
    let changed: (revision: string) => void = () => {};
    getGraphqlSoupCacheHostMock.mockReturnValue({
      currentRevision: async () => revision,
      entityFilter: entityFilterMock,
      onCacheChanged: (callback: typeof changed) => {
        changed = callback;
        return () => {};
      },
      onCacheGenerationChanged: () => () => {},
    });
    const key = (id: string) => `GraphqlSoupEmailThread:${id}`;
    entityFilterMock.mockImplementation(async ({ baseline }) => {
      const ids = baseline?.some(
        (entry: { key: string }) => entry.key === key('late')
      )
        ? ['late', 'one', 'two']
        : ['one', 'two'];
      return {
        kind: 'mail-page',
        revision,
        keys: ids.map(key),
        retainedKeys: [],
        sortTimestamps: ids.map(() => '2026-01-01T00:00:00Z'),
        nextCursor: null,
        optimistic: false,
      };
    });
    readRecordsByKeysMock.mockImplementation(
      async (_host, _selection, keys) => ({
        revision,
        records: mailThreadRecords(keys),
      })
    );
    const { source, dispose } = createRoot((dispose) => ({
      dispose,
      source: createSoupLiveQuery(() => ({
        emailView: 'INBOX',
        sortMethod: 'UPDATED_AT',
        limit: 20,
      })),
    }));
    try {
      fake.executions[0].next(
        graphqlSoupPage({
          items: [{ __typename: 'GraphqlSoupEmailThread', id: 'one' }],
          next_cursor: null,
        })
      );
      revision = '2';
      changed(revision);
      await vi.waitFor(() => expect(source.cachedMail()).toBe(true));
      fake.executions[0].next(
        graphqlSoupPage({
          items: [{ __typename: 'GraphqlSoupEmailThread', id: 'late' }],
          next_cursor: null,
        }),
        { source: 'normalized-cache-hit', revision }
      );
      await vi.waitFor(() =>
        expect(source.data()?.map((row) => row.id)).toEqual([
          'late',
          'one',
          'two',
        ])
      );
      fake.executions[0].next(
        graphqlSoupPage({ items: [], next_cursor: null }),
        { source: 'normalized-cache-hit', revision }
      );
      await vi.waitFor(() =>
        expect(source.data()?.map((row) => row.id)).toEqual(['one', 'two'])
      );
      expect(source.cacheMaintained()).toBe(true);
    } finally {
      dispose();
    }
  });

  it('keeps recovery refreshes enabled when server evidence arrives during pagination', async () => {
    const fake = makeFakeClient();
    getGraphqlSoupClientMock.mockReturnValue(fake.client);
    let revision = '1';
    let changed: (revision: string) => void = () => {};
    getGraphqlSoupCacheHostMock.mockReturnValue({
      currentRevision: async () => revision,
      entityFilter: entityFilterMock,
      onCacheChanged: (callback: typeof changed) => {
        changed = callback;
        return () => {};
      },
      onCacheGenerationChanged: () => () => {},
    });
    const key = (id: string) => `GraphqlSoupEmailThread:${id}`;
    const merged = {
      kind: 'mail-page' as const,
      revision: '2',
      keys: ['first', 'second', 'retained'].map(key),
      retainedKeys: [key('retained')],
      sortTimestamps: [
        '2026-01-03T00:00:00Z',
        '2026-01-02T00:00:00Z',
        '2026-01-01T00:00:00Z',
      ],
      nextCursor: null,
      endCursor: 'end',
      optimistic: false,
    };
    const evaluation = deferred<typeof merged>();
    let paging = false;
    entityFilterMock.mockImplementation(async ({ mail, baseline }) => {
      if (mail.cursor) {
        paging = true;
        fake.executions[0].next(
          graphqlSoupPage({
            items: ['first', 'retained'].map((id) => ({
              __typename: 'GraphqlSoupEmailThread',
              id,
            })),
            next_cursor: null,
          }),
          { source: 'normalized-cache-hit', revision }
        );
        return {
          ...merged,
          keys: [key('second')],
          retainedKeys: [],
          sortTimestamps: [merged.sortTimestamps[1]],
        };
      }
      if (mail.through === 'end') return merged;
      if (
        paging &&
        baseline.some((entry: { key: string }) => entry.key === key('retained'))
      ) {
        return evaluation.promise;
      }
      return {
        ...merged,
        revision,
        keys: [key('first')],
        retainedKeys: [],
        sortTimestamps: [merged.sortTimestamps[0]],
        endCursor: 'first',
        nextCursor: 'next',
      };
    });
    readRecordsByKeysMock.mockImplementation(
      async (_host, _selection, keys: string[]) => ({
        revision,
        records: mailThreadRecords(
          keys.filter((key) => !key.endsWith(':retained'))
        ),
      })
    );
    const { source, dispose } = createRoot((dispose) => ({
      dispose,
      source: createSoupLiveQuery(() => ({
        emailView: 'INBOX',
        sortMethod: 'UPDATED_AT',
        limit: 1,
      })),
    }));
    try {
      fake.executions[0].next(
        graphqlSoupPage({
          items: [{ __typename: 'GraphqlSoupEmailThread', id: 'first' }],
          next_cursor: null,
        })
      );
      revision = '2';
      changed(revision);
      await vi.waitFor(() => expect(source.cacheMaintained()).toBe(true));
      await source.fetchNextPage();
      expect(source.data()?.map((row) => row.id)).toEqual([
        'first',
        'second',
        'retained',
      ]);
      expect(source.cacheMaintained()).toBe(false);
      expect(
        getActiveGraphqlSoupRevalidations(undefined, { unmaintainedOnly: true })
      ).not.toHaveLength(0);
    } finally {
      evaluation.resolve(merged);
      dispose();
    }
  });

  it("hands the query's email view to the item mapper", async () => {
    const fake = makeFakeClient();
    getGraphqlSoupClientMock.mockReturnValue(fake.client);
    listInputMock.mockReturnValue({
      initial: { limit: 50, sortMethod: 'UPDATED_AT', emailView: 'INBOX' },
    });
    const { query, dispose } = createRoot((dispose) => ({
      dispose,
      query: createListQuery(
        () => ({ params: {}, body: {} }) as never,
        () => ({ enabled: true })
      ),
    }));
    try {
      fake.executions[0].next(
        graphqlSoupPage({
          items: [{ __typename: 'GraphqlSoupEmailThread', id: 'invite' }],
          next_cursor: null,
        })
      );
      expect(query.data()?.entities.map((entity) => entity.id)).toEqual([
        'invite',
      ]);
      expect(graphqlSoupEntityMock).toHaveBeenCalledWith(
        expect.objectContaining({ id: 'invite' }),
        { emailView: 'INBOX', includeHidden: true }
      );
    } finally {
      dispose();
    }
  });

  it.each([
    [undefined, true],
    ['SPAM', false],
    ['TRASH', false],
  ] as const)(
    'lists %s mail from server pages, evaluating locally: %s',
    async (emailView, evaluatesLocally) => {
      const fake = makeFakeClient();
      getGraphqlSoupClientMock.mockReturnValue(fake.client);
      listInputMock.mockReturnValue({
        initial: { limit: 50, sortMethod: 'UPDATED_AT', emailView },
      });
      getGraphqlSoupCacheHostMock.mockReturnValue({
        liveQueries: true,
        currentRevision: async () => REVISION_1,
        entityFilter: entityFilterMock,
        onCacheChanged: () => () => {},
        onCacheGenerationChanged: () => () => {},
      });
      entityFilterMock.mockResolvedValue({
        kind: 'live-query',
        revision: parseCacheRevision(REVISION_1),
        reset: true,
        keys: [],
        upserts: [],
        patches: [],
        removed: [],
        retainedKeys: [],
        optimistic: false,
      });
      const { query, dispose } = createRoot((dispose) => ({
        dispose,
        query: createListQuery(
          () => ({ params: {}, body: {} }) as never,
          () => ({ enabled: true })
        ),
      }));
      try {
        fake.executions[0].next(
          graphqlSoupPage({
            items: [{ __typename: 'GraphqlSoupEmailThread', id: 'folder' }],
            next_cursor: null,
          }),
          { source: 'live-network', revision: REVISION_1 }
        );
        await vi.waitFor(() =>
          expect(query.data()?.entities.map((entity) => entity.id)).toEqual([
            'folder',
          ])
        );
        if (evaluatesLocally) {
          await vi.waitFor(() => expect(entityFilterMock).toHaveBeenCalled());
        } else {
          await Promise.resolve();
          await Promise.resolve();
          expect(entityFilterMock).not.toHaveBeenCalled();
        }
        expect(graphqlSoupEntityMock).toHaveBeenCalledWith(
          expect.objectContaining({ id: 'folder' }),
          { emailView, includeHidden: true }
        );
      } finally {
        dispose();
      }
    }
  );

  it('reports a first-page read a pagination reset stopped before it was sent', async () => {
    const fake = makeFakeClient();
    getGraphqlSoupClientMock.mockReturnValue(fake.client);
    const { query, dispose } = createRoot((dispose) => ({
      dispose,
      query: createSoupLiveQuery(() => ({
        sortMethod: 'UPDATED_AT',
        sortDirection: 'DESC',
        emailView: 'ALL',
        limit: 2,
      })),
    }));
    try {
      fake.executions[0].next(
        graphqlSoupPage({ items: [{ id: 'one' }], next_cursor: null })
      );
      // A read the first-page read waits behind; the reset stops both.
      fireAndForget(query.refresh(), 'items-test');
      await vi.waitFor(() => expect(fake.executions).toHaveLength(2));
      const trace = { run: <T>(operation: () => T): T => operation() };
      const firstPage = query.refreshFirstPage(trace);
      const outcome = expect(firstPage).rejects.toThrow(
        'first page read stopped before it was sent'
      );

      query.resetToInitialPage();
      await outcome;
      expect(fake.executions).toHaveLength(2);
    } finally {
      dispose();
    }
  });

  it('reports a stopped first-page read though an earlier refresh read a later page meanwhile', async () => {
    const fake = makeFakeClient();
    getGraphqlSoupClientMock.mockReturnValue(fake.client);
    const { query, dispose } = createRoot((dispose) => ({
      dispose,
      query: createSoupLiveQuery(() => ({
        sortMethod: 'UPDATED_AT',
        sortDirection: 'DESC',
        emailView: 'ALL',
        limit: 2,
      })),
    }));
    try {
      fake.executions[0].next(
        graphqlSoupPage({ items: [{ id: 'one' }], next_cursor: 'next' })
      );
      const more = query.fetchNextPage();
      fake.executions[1].next(
        graphqlSoupPage({ items: [{ id: 'two' }], next_cursor: null })
      );
      await more;
      fireAndForget(query.refresh(), 'items-test');
      await vi.waitFor(() => expect(fake.executions).toHaveLength(3));
      const trace = { run: <T>(operation: () => T): T => operation() };
      const firstPage = query.refreshFirstPage(trace);
      const outcome = expect(firstPage).rejects.toThrow(
        'first page read stopped before it was sent'
      );

      // The refresh's first page still ends where it did, so it reads the
      // second page again before the reset stops the read waiting on it.
      fake.executions[2].next(
        graphqlSoupPage({ items: [{ id: 'one' }], next_cursor: 'next' })
      );
      await vi.waitFor(() => expect(fake.executions).toHaveLength(4));
      query.resetToInitialPage();
      await outcome;
    } finally {
      dispose();
    }
  });

  it('owns fetching, continuation arguments, refresh and reset from a Soup declaration', async () => {
    const fake = makeFakeClient();
    getGraphqlSoupClientMock.mockReturnValue(fake.client);
    const filters = {
      projectFilter: { literal: { projectIdSelf: 'project' } },
    };
    const { query, dispose } = createRoot((dispose) => ({
      dispose,
      query: createSoupLiveQuery(() => ({
        filters,
        sortMethod: 'UPDATED_AT',
        sortDirection: 'ASC',
        emailView: 'ALL',
        limit: 2,
      })),
    }));
    try {
      expect(fake.executions[0].variables).toEqual({
        input: {
          initial: {
            filters,
            sortMethod: 'UPDATED_AT',
            sortDirection: 'ASC',
            emailView: 'ALL',
            limit: 2,
            expand: true,
          },
        },
      });
      fake.executions[0].next(
        graphqlSoupPage({ items: [{ id: 'one' }], next_cursor: 'next' })
      );
      expect(query.data()?.map((row) => row.id)).toEqual(['one']);
      const more = query.fetchNextPage();
      expect(fake.executions[1].variables).toEqual({
        input: {
          continuation: {
            cursor: 'next',
            sortDirection: 'ASC',
            emailView: 'ALL',
            expand: true,
          },
        },
      });
      fake.executions[1].next(
        graphqlSoupPage({ items: [{ id: 'two' }], next_cursor: null })
      );
      await more;
      expect(query.data()?.map((row) => row.id)).toEqual(['one', 'two']);
      query.resetToInitialPage();
      expect(query.data()?.map((row) => row.id)).toEqual(['one']);
      const refresh = query.refresh();
      await vi.waitFor(() => expect(fake.executions).toHaveLength(3));
      fake.executions[2].next(
        graphqlSoupPage({ items: [{ id: 'fresh' }], next_cursor: null })
      );
      await refresh;
      expect(query.data()?.map((row) => row.id)).toEqual(['fresh']);
      expect(graphqlSoupEntityMock).not.toHaveBeenCalled();
    } finally {
      dispose();
    }
  });

  it.each(['write', 'hydration'])(
    'constructs a live baseline from fetched pages and applies %s deltas through the public source',
    async (kind) => {
      const fake = makeFakeClient();
      getGraphqlSoupClientMock.mockReturnValue(fake.client);
      let revision = REVISION_1;
      const listeners = new Map<(value: string) => void, boolean>();
      const record = {
        __typename: 'GraphqlSoupDocument',
        id: 'one',
        documentName: 'Before',
        createdAt: '2026-01-01T00:00:00Z',
        updatedAt: '2026-01-01T00:00:00Z',
      };
      const key = 'GraphqlSoupDocument:one';
      getGraphqlSoupCacheHostMock.mockReturnValue({
        liveQueries: true,
        currentRevision: async () => revision,
        entityFilter: entityFilterMock,
        onCacheChanged: (
          callback: (value: string) => void,
          options?: { includeHydration?: boolean }
        ) => {
          listeners.set(callback, options?.includeHydration === true);
          return () => listeners.delete(callback);
        },
        onCacheGenerationChanged: () => () => {},
      });
      entityFilterMock.mockImplementation(async (args) =>
        args.liveQuery?.release
          ? { kind: 'unsupported' }
          : {
              kind: 'live-query',
              revision,
              reset: !args.liveQuery.since,
              ...(!args.liveQuery.since ? { keys: [key] } : {}),
              upserts: !args.liveQuery.since
                ? [{ recordKey: key, record }]
                : [],
              patches: args.liveQuery.since
                ? [
                    {
                      recordKey: key,
                      fields: [{ path: ['documentName'], value: 'After' }],
                      identity: { mutationUuid: null, pending: false },
                    },
                  ]
                : [],
              removed: [],
              retainedKeys: [],
              optimistic: false,
            }
      );
      const { query, dispose } = createRoot((dispose) => ({
        dispose,
        query: createSoupLiveQuery(() => ({
          filters: {},
          sortMethod: 'UPDATED_AT',
          limit: 50,
        })),
      }));
      try {
        fake.executions[0].next(
          graphqlSoupPage({ items: [record], next_cursor: null }),
          { source: 'live-network', revision }
        );
        await vi.waitFor(() =>
          expect(query.data()?.[0]).toMatchObject({ documentName: 'Before' })
        );
        await vi.waitFor(() =>
          expect(entityFilterMock).toHaveBeenCalledWith(
            expect.objectContaining({
              baseline: [{ key, sortTimestamp: record.updatedAt }],
              liveQuery: expect.anything(),
            })
          )
        );
        const row = query.data()?.[0];
        const rows = query.data();
        revision = REVISION_2;
        listeners.forEach((includeHydration, callback) => {
          if (kind === 'write' || includeHydration) callback(revision);
        });
        await vi.waitFor(() =>
          expect(query.data()?.[0]).toMatchObject({ documentName: 'After' })
        );
        // The changed row is a new object; the one it replaced is unchanged.
        expect(query.data()?.[0]).not.toBe(row);
        expect(row).toMatchObject({ documentName: 'Before' });
        expect(query.data()).not.toBe(rows);
        expect(readRecordsByKeysMock).not.toHaveBeenCalled();
        expect(fake.executions).toHaveLength(1);
      } finally {
        dispose();
      }
    }
  );

  it.each([
    { localReconciliation: undefined, maintained: true },
    { localReconciliation: 'without-email' as const, maintained: false },
  ])(
    'reports a live list cache-maintained only once its query is ready ($localReconciliation)',
    async ({ localReconciliation, maintained }) => {
      const fake = makeFakeClient();
      getGraphqlSoupClientMock.mockReturnValue(fake.client);
      const record = {
        __typename: 'GraphqlSoupDocument',
        id: 'one',
        documentName: 'Doc',
        createdAt: '2026-01-01T00:00:00Z',
        updatedAt: '2026-01-01T00:00:00Z',
      };
      const key = 'GraphqlSoupDocument:one';
      getGraphqlSoupCacheHostMock.mockReturnValue({
        liveQueries: true,
        currentRevision: async () => REVISION_1,
        entityFilter: entityFilterMock,
        onCacheChanged: () => () => {},
        onCacheGenerationChanged: () => () => {},
      });
      const firstEvaluation = deferred<unknown>();
      entityFilterMock.mockImplementation(async (args) =>
        args.liveQuery?.release
          ? { kind: 'unsupported' }
          : firstEvaluation.promise
      );
      const { query, dispose } = createRoot((dispose) => ({
        dispose,
        query: createSoupLiveQuery(
          () => ({ filters: {}, sortMethod: 'UPDATED_AT', limit: 50 }),
          () => ({ localReconciliation })
        ),
      }));
      try {
        fake.executions[0].next(
          graphqlSoupPage({ items: [record], next_cursor: null }),
          { source: 'live-network', revision: REVISION_1 }
        );
        await vi.waitFor(() =>
          expect(entityFilterMock).toHaveBeenCalledWith(
            expect.objectContaining({ liveQuery: expect.anything() })
          )
        );
        // Still loading, the list shows the server page: writes read it again.
        expect(query.cacheMaintained?.()).toBe(false);
        firstEvaluation.resolve({
          kind: 'live-query',
          revision: REVISION_1,
          reset: true,
          keys: [key],
          upserts: [{ recordKey: key, record }],
          patches: [],
          removed: [],
          retainedKeys: [],
          optimistic: false,
        });
        // A folder list keeps its email rows from the server.
        await vi.waitFor(() =>
          expect(query.cacheMaintained?.()).toBe(maintained)
        );
      } finally {
        dispose();
      }
    }
  );

  it('keeps fetched timestamp coverage when a live version of the same row has a different timestamp', async () => {
    const fake = makeFakeClient();
    getGraphqlSoupClientMock.mockReturnValue(fake.client);
    let revision = REVISION_1;
    let notify = (_revision: string) => {};
    getGraphqlSoupCacheHostMock.mockReturnValue({
      currentRevision: async () => revision,
      entityFilter: entityFilterMock,
      onCacheChanged: (callback: typeof notify) => {
        notify = callback;
        return () => {};
      },
      onCacheGenerationChanged: () => () => {},
    });
    entityFilterMock.mockImplementation(async () => ({
      kind: 'reconciled',
      revision,
      keys: ['GraphqlSoupDocument:one'],
      retainedKeys: [],
      optimistic: false,
    }));
    readRecordsByKeysMock.mockImplementation(async () => ({
      revision,
      records: [
        {
          recordKey: 'GraphqlSoupDocument:one',
          record: {
            __typename: 'GraphqlSoupDocument',
            id: 'one',
            name: 'Live version',
            updatedAt: '2026-09-10T00:00:00Z',
          },
        },
      ],
    }));
    const { query, dispose } = createRoot((dispose) => ({
      dispose,
      query: createListQuery(
        () => ({ sort: 'updated_at' }),
        () => ({ enabled: true })
      ),
    }));
    try {
      fake.executions[0].next(
        graphqlSoupPage({
          items: [
            { id: 'one', name: 'Fetched', updatedAt: '2026-09-01T00:00:00Z' },
          ],
          next_cursor: 'next',
        })
      );
      revision = REVISION_2;
      notify(revision);
      await vi.waitFor(() =>
        expect(query.data()?.entities[0]?.name).toBe('Live version')
      );
      expect(query.data()?.oldestFetchedTimestamp).toBe(
        Date.parse('2026-09-01T00:00:00Z')
      );
      expect(query.hasNextPage()).toBe(true);
    } finally {
      dispose();
    }
  });

  it('uses maintained record deltas without rereading the list or its fragments', async () => {
    const fake = makeFakeClient();
    getGraphqlSoupClientMock.mockReturnValue(fake.client);
    let revision = REVISION_1;
    const listeners = new Set<(revision: string) => void>();
    const record = {
      __typename: 'GraphqlSoupDocument',
      id: 'task',
      type: 'document',
      name: 'Before',
      createdAt: '2026-01-01T00:00:00Z',
      updatedAt: '2026-01-01T00:00:00Z',
    };
    const key = 'GraphqlSoupDocument:task';
    getGraphqlSoupCacheHostMock.mockReturnValue({
      liveQueries: true,
      currentRevision: async () => revision,
      entityFilter: entityFilterMock,
      onCacheChanged: (callback: (revision: string) => void) => {
        listeners.add(callback);
        return () => listeners.delete(callback);
      },
      onCacheGenerationChanged: () => () => {},
    });
    entityFilterMock.mockImplementation(async (args) =>
      args.liveQuery?.release
        ? { kind: 'unsupported' }
        : {
            kind: 'live-query',
            revision,
            reset: !args.liveQuery?.since,
            ...(!args.liveQuery?.since ? { keys: [key] } : {}),
            upserts: !args.liveQuery?.since ? [{ recordKey: key, record }] : [],
            patches: args.liveQuery?.since
              ? [
                  {
                    recordKey: key,
                    fields: [{ path: ['name'], value: 'After' }],
                    identity: { mutationUuid: null, pending: false },
                  },
                ]
              : [],
            removed: [],
            retainedKeys: [],
            optimistic: false,
          }
    );
    const state = createRoot((dispose) => ({
      dispose,
      query: createListQuery(
        () => ({ params: {}, body: {} }) as never,
        () => ({ enabled: true })
      ),
    }));
    try {
      fake.executions[0].next(
        graphqlSoupPage({
          items: [{ ...record, name: 'Server' }],
          next_cursor: null,
        }),
        { source: 'normalized-cache-hit', revision: REVISION_1 }
      );
      await vi.waitFor(() =>
        expect(state.query.data()?.entities[0]?.name).toBe('Before')
      );
      await vi.waitFor(() =>
        expect(
          entityFilterMock.mock.calls.some(([args]) => args.liveQuery)
        ).toBe(true)
      );
      const entity = state.query.data()?.entities[0];
      revision = REVISION_2;
      listeners.forEach((listener) => listener(revision));
      await vi.waitFor(() =>
        expect(state.query.data()?.entities[0]?.name).toBe('After')
      );
      expect(state.query.data()?.entities[0]).toBe(entity);
      expect(readRecordsByKeysMock).not.toHaveBeenCalled();
      expect(fake.executions).toHaveLength(1);
    } finally {
      state.dispose();
    }
  });

  it.each([
    [20, 'next', true],
    [3, 'next', false],
    [3, null, true],
    [2, 'next', true],
  ])(
    'with a limit of %i and next cursor %s, a contact window that dropped a same-email contact is maintained: %s',
    async (limit, nextCursor, maintained) => {
      const fake = makeFakeClient();
      getGraphqlSoupClientMock.mockReturnValue(fake.client);
      const contact = (id: string, contactEmail: string) => ({
        __typename: 'GraphqlSoupCrmContact',
        id,
        contactEmail,
        createdAt: '2026-01-01T00:00:00Z',
        updatedAt: '2026-01-01T00:00:00Z',
        firstInteraction: '2026-01-01T00:00:00Z',
        lastInteraction: '2026-01-01T00:00:00Z',
        hidden: false,
      });
      const records = [
        contact('kept', 'same@example.com'),
        contact('hidden', 'Same@Example.com'),
        contact('other', 'other@example.com'),
      ];
      const keys = records.map(
        (record) => `GraphqlSoupCrmContact:${record.id}`
      );
      getGraphqlSoupCacheHostMock.mockReturnValue({
        liveQueries: true,
        currentRevision: async () => REVISION_1,
        entityFilter: entityFilterMock,
        onCacheChanged: () => () => {},
        onCacheGenerationChanged: () => () => {},
      });
      entityFilterMock.mockImplementation(async (args) =>
        args.liveQuery?.release
          ? { kind: 'unsupported' }
          : {
              kind: 'live-query',
              revision: REVISION_1,
              reset: !args.liveQuery?.since,
              ...(!args.liveQuery?.since ? { keys } : {}),
              upserts: args.liveQuery?.since
                ? []
                : records.map((record, index) => ({
                    recordKey: keys[index],
                    record,
                  })),
              patches: [],
              removed: [],
              retainedKeys: [],
              optimistic: false,
            }
      );
      const { source, dispose } = createRoot((dispose) => ({
        dispose,
        source: createSoupLiveQuery(() => ({
          sortMethod: 'UPDATED_AT',
          limit,
        })),
      }));
      try {
        fake.executions[0].next(
          graphqlSoupPage({
            items: [records[0]],
            next_cursor: nextCursor,
          }),
          { source: 'normalized-cache-hit', revision: REVISION_1 }
        );
        await vi.waitFor(() =>
          expect(source.data()?.map((row) => row.id)).toEqual(['kept', 'other'])
        );
        // The live window, not the server page, lists `other`.
        await vi.waitFor(() =>
          expect(source.cacheMaintained()).toBe(maintained)
        );
      } finally {
        dispose();
      }
    }
  );

  describe('cached response errors before local reconciliation', () => {
    function fixture() {
      const fake = makeFakeClient();
      getGraphqlSoupClientMock.mockReturnValue(fake.client);
      const local = deferred<unknown>();
      let resetGeneration = () => {};
      getGraphqlSoupCacheHostMock.mockReturnValue({
        currentRevision: async () => REVISION_0,
        entityFilter: entityFilterMock,
        onCacheChanged: () => () => {},
        onCacheGenerationChanged: (callback: () => void) => {
          resetGeneration = callback;
          return () => {};
        },
      });
      entityFilterMock.mockReturnValue(local.promise);
      const [limit, setLimit] = createSignal(50);
      listInputMock.mockImplementation(({ cursor }) =>
        cursor ? { continuation: { cursor } } : { initial: { limit: limit() } }
      );
      const root = createRoot((dispose) => ({
        dispose,
        query: createListQuery(
          () => ({ params: {}, body: {} }),
          () => ({
            enabled: true,
            projection: 'channel-list',
            keepPreviousData: true,
          })
        ),
      }));
      const error = new CombinedError({
        networkError: new TypeError('Failed to fetch'),
      });
      return {
        ...root,
        fake,
        error,
        setLimit,
        resetGeneration: () => resetGeneration(),
        cached(empty = false, failure?: CombinedError) {
          fake.executions.at(-1)!.next(
            graphqlSoupPage({
              items: empty ? [] : [{ id: 'cached-channel' }],
              next_cursor: 'next',
            }),
            { source: 'normalized-cache-hit', revision: REVISION_0 },
            failure
          );
        },
        dispose() {
          root.dispose();
          local.resolve({ kind: 'unsupported' });
        },
      };
    }

    it.each([false, true])(
      'keeps cached results quiet while reconciliation is pending (empty=%s)',
      (empty) => {
        const f = fixture();
        try {
          f.cached(empty);
          f.fake.executions[0].fail(f.error);
          expect(f.query.data()?.entities).toHaveLength(empty ? 0 : 1);
          expect(f.query.error()).toBeUndefined();
          expect(f.query.fetchError?.()).toBe(f.error);
        } finally {
          f.dispose();
        }
      }
    );

    it('clears an early failure when a delayed cache hit carries the same error', () => {
      const f = fixture();
      try {
        f.fake.executions[0].fail(f.error);
        expect(f.query.error()).toBe(f.error);
        expect(f.query.data()).toBeUndefined();
        f.cached(false, f.error);
        expect(f.query.data()?.entities).toHaveLength(1);
        expect(f.query.error()).toBeUndefined();
      } finally {
        f.dispose();
      }
    });

    it('does not use retained data from other filters or a reset cache generation', () => {
      const f = fixture();
      try {
        f.cached();
        f.setLimit(20);
        f.fake.executions.at(-1)!.fail(f.error);
        expect(f.query.error()).toBe(f.error);
        f.cached(false, f.error);
        expect(f.query.error()).toBeUndefined();
        f.resetGeneration();
        expect(f.query.error()).toBe(f.error);
      } finally {
        f.dispose();
      }
    });

    it('keeps a failed load-more request visible despite cached earlier pages', async () => {
      const f = fixture();
      try {
        f.cached();
        const more = f.query.fetchNextPage();
        f.fake.executions.at(-1)!.fail(f.error);
        await more;
        expect(f.query.data()?.entities).toHaveLength(1);
        expect(f.query.error()).toBe(f.error);
      } finally {
        f.dispose();
      }
    });

    it.each([
      new CombinedError({ graphQLErrors: ['Forbidden'] }),
      new CombinedError({
        networkError: new TypeError('Failed to fetch'),
        graphQLErrors: ['Resolver failed'],
      }),
      ...[401, 403, 503].map(
        (status) =>
          new CombinedError({
            networkError: new Error('HTTP failure'),
            response: { status },
          })
      ),
    ])('does not suppress server errors with cached data: %s', (error) => {
      const f = fixture();
      try {
        f.cached(false, error);
        expect(f.query.error()).toBe(error);
      } finally {
        f.dispose();
      }
    });
  });

  describe('mixed folder contents', () => {
    const excludedId = '00000000-0000-0000-0000-000000000000';
    const item = (id: string, __typename = 'GraphqlSoupDocument') => ({
      id,
      __typename,
      projectId: 'folder-a',
      createdAt: '2026-01-01T00:00:00Z',
      updatedAt: '2026-01-02T00:00:00Z',
    });

    function fixture(localItems = [item('cached-document')]) {
      const fake = makeFakeClient();
      getGraphqlSoupClientMock.mockReturnValue(fake.client);
      let revision = REVISION_0;
      let notify: (revision: string) => void = () => {};
      const [folder, setFolder] = createSignal('folder-a');
      const filters = () => ({
        documentFilter: { literal: { projectId: folder() } },
        chatFilter: { literal: { projectId: folder() } },
        projectFilter: { literal: { projectId: folder() } },
        emailFilter: { tree: { literal: { projectId: folder() } } },
      });
      listInputMock.mockImplementation(({ cursor }) =>
        cursor
          ? { continuation: { cursor } }
          : {
              initial: {
                filters: filters(),
                emailView: 'ALL',
                sortMethod: 'UPDATED_AT',
                limit: 100,
              },
            }
      );
      getGraphqlSoupCacheHostMock.mockReturnValue({
        currentRevision: async () => revision,
        entityFilter: entityFilterMock,
        onCacheChanged: (callback: typeof notify) => {
          notify = callback;
          return () => {};
        },
        onCacheGenerationChanged: () => () => {},
      });
      entityFilterMock.mockImplementation(async () => ({
        kind: 'reconciled',
        revision,
        keys: localItems.map((record) => `${record.__typename}:${record.id}`),
        retainedKeys: [],
        optimistic: false,
      }));
      readRecordsByKeysMock.mockImplementation(async () => ({
        revision,
        records: localItems.map((record) => ({
          recordKey: `${record.__typename}:${record.id}`,
          record,
        })),
      }));
      const { query, dispose } = createRoot((dispose) => ({
        dispose,
        query: createListQuery(
          () => ({ params: {}, body: {} }),
          () => ({ enabled: true, localReconciliation: 'without-email' })
        ),
      }));
      return {
        fake,
        query,
        dispose,
        filters,
        setFolder,
        ids: () => query.data()?.entities.map((entity) => entity.id),
        push: () => {
          revision = String(Number(revision) + 1);
          notify(revision);
        },
      };
    }

    it('hydrates a never-visited folder without waiting for its mixed GraphQL response', async () => {
      const f = fixture([
        item('document'),
        item('chat', 'GraphqlSoupChat'),
        item('subfolder', 'GraphqlSoupProject'),
      ]);
      try {
        await vi.waitFor(() =>
          expect(f.ids()).toEqual(['document', 'chat', 'subfolder'])
        );
        expect(f.query.isLoading()).toBe(false);
        expect(f.query.isFetching()).toBe(true);
        expect(f.query.hasNextPage()).toBe(false);
        expect(f.fake.executions).toHaveLength(1);
        expect(f.fake.executions[0].variables).toMatchObject({
          input: { initial: { filters: f.filters(), emailView: 'ALL' } },
        });
        expect(entityFilterMock).toHaveBeenCalledWith({
          filters: {
            ...f.filters(),
            emailFilter: { tree: { literal: { threadId: excludedId } } },
          },
          sortMethod: 'UPDATED_AT',
          sortDirection: 'DESC',
          limit: 100,
          baseline: [],
        });
      } finally {
        f.dispose();
      }
    });

    it('retains server email and cursors across local reconciliation and later pages', async () => {
      const f = fixture();
      const email = item('email', 'GraphqlSoupEmailThread');
      const olderEmail = item('older-email', 'GraphqlSoupEmailThread');
      try {
        await vi.waitFor(() => expect(f.ids()).toEqual(['cached-document']));
        f.fake.executions[0].next(
          graphqlSoupPage({
            items: [item('server-document'), email],
            next_cursor: 'page-2',
          }),
          { source: 'normalized-cache-hit' }
        );
        f.push();
        await vi.waitFor(() =>
          expect(f.ids()).toEqual(['cached-document', 'email'])
        );
        expect(entityFilterMock.mock.lastCall?.[0].baseline).toEqual([
          {
            key: 'GraphqlSoupDocument:server-document',
            sortTimestamp: '2026-01-02T00:00:00Z',
          },
        ]);
        expect(f.query.hasNextPage()).toBe(true);
        const next = f.query.fetchNextPage();
        expect(f.fake.executions[1].variables).toEqual({
          input: {
            continuation: { cursor: 'page-2', emailView: 'ALL', expand: true },
          },
        });
        f.fake.executions[1].next(
          graphqlSoupPage({ items: [olderEmail], next_cursor: null }),
          { source: 'normalized-cache-hit' }
        );
        await next;
        await vi.waitFor(() =>
          expect(f.ids()).toEqual(['cached-document', 'email', 'older-email'])
        );
        expect(f.query.hasNextPage()).toBe(false);
        const refresh = f.query.refresh();
        f.fake.executions[2].next(
          graphqlSoupPage({ items: [email], next_cursor: null })
        );
        await refresh;
        expect(f.ids()).toEqual(['email']);
      } finally {
        f.dispose();
      }
    });

    it.each(['email-only', 'network-error'] as const)(
      'does not mistake an empty partial projection for an empty folder: %s',
      async (outcome) => {
        const f = fixture([]);
        try {
          await vi.waitFor(() =>
            expect(readRecordsByKeysMock).toHaveBeenCalled()
          );
          expect(f.query.data()).toBeUndefined();
          expect(f.query.isLoading()).toBe(true);
          if (outcome === 'network-error') {
            const error = new CombinedError({
              networkError: new Error('offline'),
            });
            f.fake.executions[0].fail(error);
            expect(f.query.error()).toBe(error);
            expect(f.query.data()).toBeUndefined();
          } else {
            f.fake.executions[0].next(
              graphqlSoupPage({
                items: [item('email', 'GraphqlSoupEmailThread')],
                next_cursor: null,
              })
            );
            expect(f.ids()).toEqual(['email']);
          }
        } finally {
          f.dispose();
        }
      }
    );

    it.each([false, true])(
      'requires visible local rows before suppressing loading/errors unless server data exists: %s',
      async (hasServerData) => {
        const f = fixture();
        const deletion = createGraphqlSoupDeletion([
          'GraphqlSoupDocument:cached-document',
        ]);
        const pending = deferred<void>();
        const mutation = queryClient.getMutationCache().build(queryClient, {
          mutationKey: GRAPHQL_SOUP_DELETE_MUTATION_KEY,
          onMutate: () => ({ graphqlDeletion: deletion }),
          mutationFn: () => pending.promise,
          onSettled: () => deletion.release(),
        });
        let completion: Promise<void> | undefined;
        try {
          await vi.waitFor(() => expect(f.ids()).toEqual(['cached-document']));
          if (hasServerData) {
            f.fake.executions[0].next(
              graphqlSoupPage({
                items: [item('cached-document')],
                next_cursor: null,
              }),
              { source: 'normalized-cache-hit' }
            );
          }
          completion = mutation.execute(undefined);
          await vi.waitFor(() =>
            expect(mutation.state.context?.graphqlDeletion).toBe(deletion)
          );
          await vi.waitFor(() =>
            expect(f.ids()).toEqual(hasServerData ? [] : undefined)
          );
          expect(f.query.isLoading()).toBe(!hasServerData);

          const error = new CombinedError({
            networkError: new Error('offline'),
          });
          f.fake.executions[0].fail(error);
          expect(f.query.error()).toBe(hasServerData ? undefined : error);
          expect(f.ids()).toEqual(hasServerData ? [] : undefined);

          // Releasing the deletion makes the cached projection usable again.
          deletion.release();
          await vi.waitFor(() => expect(f.ids()).toEqual(['cached-document']));
          expect(f.query.error()).toBeUndefined();
          expect(f.query.isLoading()).toBe(false);
        } finally {
          pending.resolve();
          await completion;
          deletion.release();
          f.dispose();
        }
      }
    );

    it('keeps a partial projection usable when only some cached rows are pending deletion', async () => {
      const f = fixture([item('deleted'), item('visible')]);
      const deletion = createGraphqlSoupDeletion([
        'GraphqlSoupDocument:deleted',
      ]);
      const pending = deferred<void>();
      const mutation = queryClient.getMutationCache().build(queryClient, {
        mutationKey: GRAPHQL_SOUP_DELETE_MUTATION_KEY,
        onMutate: () => ({ graphqlDeletion: deletion }),
        mutationFn: () => pending.promise,
        onSettled: () => deletion.release(),
      });
      let completion: Promise<void> | undefined;
      try {
        await vi.waitFor(() => expect(f.ids()).toEqual(['deleted', 'visible']));
        completion = mutation.execute(undefined);
        await vi.waitFor(() => expect(f.ids()).toEqual(['visible']));
        expect(f.query.isLoading()).toBe(false);
        f.fake.executions[0].fail(
          new CombinedError({ networkError: new Error('offline') })
        );
        expect(f.query.error()).toBeUndefined();
        expect(f.ids()).toEqual(['visible']);
      } finally {
        pending.resolve();
        await completion;
        deletion.release();
        f.dispose();
      }
    });

    it('does not leak local members across folders while a new projection is pending', async () => {
      const f = fixture();
      const pending = deferred<unknown>();
      try {
        await vi.waitFor(() => expect(f.ids()).toEqual(['cached-document']));
        entityFilterMock.mockImplementation(() => pending.promise);
        f.setFolder('folder-b');
        expect(f.query.data()).toBeUndefined();
        expect(f.query.isLoading()).toBe(true);
        await vi.waitFor(() =>
          expect(entityFilterMock.mock.lastCall?.[0].filters).toMatchObject({
            documentFilter: { literal: { projectId: 'folder-b' } },
          })
        );
        f.fake.executions[0].next(
          graphqlSoupPage({ items: [item('late-folder-a')], next_cursor: null })
        );
        expect(f.query.data()).toBeUndefined();
      } finally {
        f.dispose();
        pending.resolve({ kind: 'unsupported' });
      }
    });
  });

  it('uses the channel list projection for initial pages, pagination, refresh and reconciliation', async () => {
    const fake = makeFakeClient();
    getGraphqlSoupClientMock.mockReturnValue(fake.client);
    listInputMock.mockImplementation(({ cursor }) =>
      cursor
        ? { continuation: { cursor } }
        : { initial: { limit: 50, sortMethod: 'UPDATED_AT' } }
    );
    getGraphqlSoupCacheHostMock.mockReturnValue({
      currentRevision: async () => REVISION_0,
      entityFilter: entityFilterMock,
      onCacheChanged: () => () => {},
      onCacheGenerationChanged: () => () => {},
    });
    entityFilterMock.mockResolvedValue({
      kind: 'reconciled',
      revision: REVISION_0,
      keys: [],
      retainedKeys: [],
      optimistic: false,
    });
    readRecordsByKeysMock.mockResolvedValue({
      revision: REVISION_0,
      records: [],
    });
    const { query, dispose } = createRoot((dispose) => ({
      dispose,
      query: createListQuery(
        () => ({ params: {}, body: {} }),
        () => ({ enabled: true, projection: 'channel-list' })
      ),
    }));
    try {
      expect(print(fake.executions[0].document)).toContain(
        'query ChannelListSoup'
      );
      fake.executions[0].next(
        graphqlSoupPage({ items: [], next_cursor: 'next' }),
        {
          source: 'normalized-cache-hit',
          revision: REVISION_0,
        }
      );
      await vi.waitFor(() => expect(readRecordsByKeysMock).toHaveBeenCalled());
      const selection = readRecordsByKeysMock.mock.calls[0][1];
      expect(print(selection.document)).toContain(
        'fragment ChannelListItemFields'
      );
      expect(print(selection.document)).not.toContain(
        'channelMessageSendMessageContent'
      );
      const more = query.fetchNextPage();
      fake.executions[1].next(
        graphqlSoupPage({ items: [], next_cursor: null })
      );
      await more;
      expect(fake.executions[1].variables).toEqual({
        input: { continuation: { cursor: 'next', expand: true } },
      });
      for (const entry of getActiveGraphqlSoupRevalidations()) {
        expect(print(entry.document)).toContain('query ChannelListSoup');
      }
      const refresh = query.refresh();
      fake.executions[2].next(
        graphqlSoupPage({ items: [], next_cursor: null })
      );
      await refresh;
      for (const execution of fake.executions) {
        expect(print(execution.document)).toContain('query ChannelListSoup');
        expect(print(execution.document)).not.toContain(
          'channelMessageSendMessageContent'
        );
      }
    } finally {
      dispose();
    }
  });

  it('reads preview lists without notifications on every page and refresh', async () => {
    const fake = makeFakeClient();
    getGraphqlSoupClientMock.mockReturnValue(fake.client);
    listInputMock.mockImplementation(({ cursor }) =>
      cursor
        ? { continuation: { cursor } }
        : { initial: { limit: 500, sortMethod: 'UPDATED_AT' } }
    );
    const { query, dispose } = createRoot((dispose) => ({
      dispose,
      query: createListQuery(
        () => ({ params: {}, body: {} }),
        () => ({ enabled: true, projection: 'preview' })
      ),
    }));
    try {
      fake.executions[0].next(
        graphqlSoupPage({ items: [], next_cursor: 'next' })
      );
      const more = query.fetchNextPage();
      fake.executions[1].next(
        graphqlSoupPage({ items: [], next_cursor: null })
      );
      await more;
      for (const entry of getActiveGraphqlSoupRevalidations()) {
        expect(print(entry.document)).toContain('query SoupPreviewPage');
      }
      const refresh = query.refresh();
      fake.executions[2].next(
        graphqlSoupPage({ items: [], next_cursor: null })
      );
      await refresh;
      for (const execution of fake.executions) {
        expect(print(execution.document)).toContain('query SoupPreviewPage');
        expect(print(execution.document)).not.toContain('notifications');
      }
    } finally {
      dispose();
    }
  });

  it('reads Spam and Trash pages with their folder row on every page', async () => {
    const fake = makeFakeClient();
    getGraphqlSoupClientMock.mockReturnValue(fake.client);
    listInputMock.mockImplementation(({ cursor }) =>
      cursor
        ? { continuation: { cursor, emailView: 'SPAM' } }
        : {
            initial: { limit: 50, sortMethod: 'UPDATED_AT', emailView: 'SPAM' },
          }
    );
    const { query, dispose } = createRoot((dispose) => ({
      dispose,
      query: createListQuery(
        () => ({ params: {}, body: {} }),
        () => ({ enabled: true, projection: 'mail-folder' })
      ),
    }));
    try {
      fake.executions[0].next(
        graphqlSoupPage({ items: [], next_cursor: 'next' })
      );
      const more = query.fetchNextPage();
      fake.executions[1].next(
        graphqlSoupPage({ items: [], next_cursor: null })
      );
      await more;
      // The folder row is keyed by the page's list, apart from shared fields,
      // and a continuation page shares its first page's key.
      const pageKeys = new Set<unknown>();
      for (const entry of getActiveGraphqlSoupRevalidations()) {
        expect(print(entry.document)).toContain('query MailFolderSoup');
        pageKeys.add(entry.variables?.page);
      }
      for (const execution of fake.executions) {
        expect(print(execution.document)).toContain('query MailFolderSoup');
        expect(print(execution.document)).toContain('pagePreview(page: $page)');
        pageKeys.add(execution.variables.page);
      }
      expect([...pageKeys]).toEqual([expect.stringMatching(/^SPAM:/)]);
    } finally {
      dispose();
    }
  });

  it('keys a filtered Trash folder row apart from the whole Trash', async () => {
    const fake = makeFakeClient();
    getGraphqlSoupClientMock.mockReturnValue(fake.client);
    const pageKey = (filters: object | undefined) => {
      listInputMock.mockImplementation(() => ({
        initial: {
          limit: 50,
          sortMethod: 'UPDATED_AT',
          emailView: 'TRASH',
          filters,
        },
      }));
      const dispose = createRoot((dispose) => {
        createListQuery(
          () => ({ params: {}, body: {} }),
          () => ({ enabled: true, projection: 'mail-folder' })
        );
        return dispose;
      });
      const key = fake.executions.at(-1)?.variables.page;
      dispose();
      return key;
    };
    const whole = pageKey(undefined);
    const alias = pageKey({
      emailFilter: { tree: { literal: { recipient: 'alias@example.com' } } },
    });
    expect(whole).toMatch(/^TRASH:/);
    expect(alias).toMatch(/^TRASH:/);
    expect(alias).not.toBe(whole);
  });

  it('reads a list the network answered within its staleTime from the cache', async () => {
    vi.useFakeTimers({ toFake: ['Date'] });
    vi.setSystemTime(new Date('2026-11-24T12:00:00Z'));
    const fake = makeFakeClient();
    getGraphqlSoupClientMock.mockReturnValue(fake.client);
    listInputMock.mockReturnValue({
      initial: { limit: 50, sortMethod: 'UPDATED_AT' },
    });
    const mount = (staleTime?: number) =>
      createRoot((dispose) => {
        createListQuery(
          () => ({ params: {}, body: {} }),
          () => ({ enabled: true, staleTime })
        );
        return dispose;
      });
    const policies = () =>
      fake.executions.map((execution) => execution.context.requestPolicy);
    try {
      // Nothing answered yet: fetch.
      mount(60_000)();
      expect(policies()).toEqual(['cache-and-network']);
      const first = mount(60_000);
      fake.executions[1].next(
        graphqlSoupPage({ items: [], next_cursor: null })
      );
      first();
      // Answered a moment ago: the cached page, no fetch.
      mount(60_000)();
      // A reader without a staleTime still fetches.
      mount()();
      vi.setSystemTime(new Date('2026-11-24T12:01:01Z'));
      // Older than its staleTime: fetch again.
      mount(60_000)();
      expect(policies()).toEqual([
        'cache-and-network',
        'cache-and-network',
        'cache-first',
        'cache-and-network',
        'cache-and-network',
      ]);
    } finally {
      vi.useRealTimers();
    }
  });

  it.each([
    ['a refresh after a write', () => refreshActiveGraphqlSoupQueries()],
    [
      'a write revalidating the unmaintained lists',
      () => getUnmaintainedGraphqlSoupRevalidations(),
    ],
  ])(
    'reads a list from the network again after %s, within its staleTime',
    async (_write, write) => {
      vi.useFakeTimers({ toFake: ['Date'] });
      vi.setSystemTime(new Date('2026-11-24T12:00:00Z'));
      const fake = makeFakeClient();
      getGraphqlSoupClientMock.mockReturnValue(fake.client);
      listInputMock.mockReturnValue({
        initial: { limit: 50, sortMethod: 'UPDATED_AT' },
      });
      const mount = () =>
        createRoot((dispose) => {
          createListQuery(
            () => ({ params: {}, body: {} }),
            () => ({ enabled: true, staleTime: 60_000 })
          );
          return dispose;
        });
      const policies = () =>
        fake.executions.map((execution) => execution.context.requestPolicy);
      try {
        const first = mount();
        fake.executions[0].next(
          graphqlSoupPage({ items: [], next_cursor: null })
        );
        first();
        // Unmounted, so the write reaches no reader of this list.
        await write();
        mount()();
        expect(policies()).toEqual(['cache-and-network', 'cache-and-network']);
      } finally {
        vi.useRealTimers();
      }
    }
  );

  it('reads a list again after a write even while an earlier read of it is in flight', async () => {
    const fake = makeFakeClient();
    getGraphqlSoupClientMock.mockReturnValue(fake.client);
    listInputMock.mockReturnValue({
      initial: { limit: 50, sortMethod: 'UPDATED_AT' },
    });
    networkRevalidationOwners.length = 0;
    const dispose = createRoot((dispose) => {
      const query = createListQuery(
        () => ({ params: {}, body: {} }),
        () => ({ enabled: true })
      );
      onCleanup(
        registerActiveGraphqlSoupQuery({
          isEnabled: query.isEnabled,
          refresh: query.refresh,
        })
      );
      return dispose;
    });
    const policies = () =>
      fake.executions.map((execution) => execution.context.requestPolicy);
    try {
      fake.executions[0].next(
        graphqlSoupPage({ items: [], next_cursor: null })
      );
      // The exchange's read for an earlier write, still running after the
      // exchange gave up on it.
      const owner = networkRevalidationOwners.at(-1);
      if (!owner) throw new Error('the list registered no network owner');
      const earlier = owner.revalidate({ run: (work) => work() });
      await vi.waitFor(() => expect(fake.executions).toHaveLength(2));
      const refresh = refreshActiveGraphqlSoupQueries();
      fake.executions[1].next(
        graphqlSoupPage({ items: [], next_cursor: null })
      );
      await earlier;
      // It may have read before the write: the refresh reads again.
      await vi.waitFor(() => expect(fake.executions).toHaveLength(3));
      fake.executions[2].next(
        graphqlSoupPage({ items: [], next_cursor: null })
      );
      await refresh;
      expect(policies()).toEqual([
        'cache-and-network',
        'network-only',
        'network-only',
      ]);
    } finally {
      dispose();
    }
  });

  it('decides whether its answer is fresh when a disabled list is enabled', async () => {
    vi.useFakeTimers({ toFake: ['Date'] });
    vi.setSystemTime(new Date('2026-11-24T12:00:00Z'));
    const fake = makeFakeClient();
    getGraphqlSoupClientMock.mockReturnValue(fake.client);
    listInputMock.mockReturnValue({
      initial: { limit: 50, sortMethod: 'UPDATED_AT' },
    });
    const policies = () =>
      fake.executions.map((execution) => execution.context.requestPolicy);
    try {
      const first = createRoot((dispose) => {
        createListQuery(
          () => ({ params: {}, body: {} }),
          () => ({ enabled: true, staleTime: 60_000 })
        );
        return dispose;
      });
      fake.executions[0].next(
        graphqlSoupPage({ items: [], next_cursor: null })
      );
      first();
      // Mounted while the answer is fresh, but not reading yet.
      const [enabled, setEnabled] = createSignal(false);
      const dispose = createRoot((dispose) => {
        createListQuery(
          () => ({ params: {}, body: {} }),
          () => ({ enabled: enabled(), staleTime: 60_000 })
        );
        return dispose;
      });
      // A write while it waits: the cached page may be older than the server.
      await refreshActiveGraphqlSoupQueries();
      setEnabled(true);
      expect(policies()).toEqual(['cache-and-network', 'cache-and-network']);
      // Its own answer is fresh now, but a list that reads the network keeps
      // that policy, and so the pages it loaded.
      fake.executions[1].next(
        graphqlSoupPage({ items: [], next_cursor: null })
      );
      setEnabled(false);
      setEnabled(true);
      expect(policies()).not.toContain('cache-first');
      dispose();
      // A list that took its cached page keeps that policy too, through a
      // write while disabled: changing it would drop the pages it loaded.
      const [reading, setReading] = createSignal(true);
      const cached = createRoot((dispose) => {
        createListQuery(
          () => ({ params: {}, body: {} }),
          () => ({ enabled: reading(), staleTime: 60_000 })
        );
        return dispose;
      });
      const before = policies().length;
      setReading(false);
      await refreshActiveGraphqlSoupQueries();
      setReading(true);
      expect(new Set(policies().slice(before))).toEqual(
        new Set(['cache-first'])
      );
      cached();
    } finally {
      vi.useRealTimers();
    }
  });

  it('keeps loaded channel pages registered for retry after a transient refresh failure', async () => {
    vi.useFakeTimers();
    const visibility = vi
      .spyOn(document, 'hidden', 'get')
      .mockReturnValue(false);
    const fake = makeFakeClient();
    getGraphqlSoupClientMock.mockReturnValue(fake.client);
    listInputMock.mockImplementation(({ cursor }) =>
      cursor ? { continuation: { cursor } } : { initial: { limit: 50 } }
    );
    const { query, dispose } = createRoot((dispose) => {
      const query = createListQuery(
        () => ({ params: {}, body: {} }),
        () => ({ enabled: true, projection: 'channel-list' })
      );
      registerChannelNotificationRefresh(() => ({
        client: fake.client,
        queries: query.revalidationQueries?.() ?? [],
        reader: {
          enabled: query.isEnabled(),
          fetching: query.isFetching(),
          filtered: true,
          notificationIds: [],
        },
      }));
      return { query, dispose };
    });
    const error = new CombinedError({ networkError: new Error('offline') });
    const warn = vi.spyOn(console, 'warn').mockImplementation(() => {});
    const pageData = graphqlSoupPage({ items: [], next_cursor: null });
    const refresh = vi
      .fn()
      .mockReturnValueOnce({
        toPromise: async () => {
          fake.executions[1].fail(error);
          return { error };
        },
      })
      .mockReturnValue({
        toPromise: async () => {
          fake.executions[1].next(pageData);
          return { data: pageData };
        },
      });
    fake.client.query = refresh as unknown as Client['query'];
    try {
      fake.executions[0].next(
        graphqlSoupPage({ items: [], next_cursor: 'next' })
      );
      const more = query.fetchNextPage();
      fake.executions[1].next(pageData);
      await more;
      const page = getActiveGraphqlSoupRevalidations().find(
        (entry) => entry.variables?.input?.continuation?.cursor === 'next'
      )!;
      expect(delegateChannelNotificationRefresh(fake.client, page)).toBe(true);
      await vi.advanceTimersByTimeAsync(100);
      expect(refresh).toHaveBeenCalledOnce();
      // The refresh still retries, but its failure does not warn over a cached page.
      expect(query.error()).toBeUndefined();
      await vi.advanceTimersByTimeAsync(1000);
      expect(refresh).toHaveBeenCalledTimes(2);
      expect(refresh).toHaveBeenLastCalledWith(page.document, page.variables, {
        requestPolicy: 'network-only',
      });
      expect(query.error()).toBeUndefined();
      query.resetToInitialPage();
      expect(delegateChannelNotificationRefresh(fake.client, page)).toBe(false);
    } finally {
      dispose();
      disposeChannelNotificationRefresh(fake.client);
      warn.mockRestore();
      visibility.mockRestore();
      vi.useRealTimers();
    }
  });

  it('registers enabled flat pages for durable replay and drops reset or unmounted pages', async () => {
    const fake = makeFakeClient();
    getGraphqlSoupClientMock.mockReturnValue(fake.client);
    listInputMock.mockImplementation(({ cursor }) =>
      cursor ? { continuation: { cursor } } : { initial: { limit: 50 } }
    );
    const [enabled, setEnabled] = createSignal(true);
    let query!: ReturnType<typeof createGraphqlSoupItemsQuery>;
    const dispose = createRoot((dispose) => {
      query = createListQuery(
        () => ({ params: {}, body: {} }),
        () => ({ enabled: enabled() })
      );
      return dispose;
    });
    try {
      expect(
        getActiveGraphqlSoupRevalidations().map((query) => query.variables)
      ).toEqual([fake.executions[0].variables]);
      fake.executions[0].next(
        graphqlSoupPage({ items: [], next_cursor: 'next' })
      );
      const next = query.fetchNextPage();
      fake.executions[1].next(
        graphqlSoupPage({ items: [], next_cursor: null })
      );
      await next;
      expect(
        getActiveGraphqlSoupRevalidations().map((query) => query.variables)
      ).toEqual(fake.executions.map((execution) => execution.variables));
      query.resetToInitialPage();
      expect(getActiveGraphqlSoupRevalidations()).toHaveLength(1);
      setEnabled(false);
      expect(getActiveGraphqlSoupRevalidations()).toEqual([]);
    } finally {
      dispose();
    }
    expect(getActiveGraphqlSoupRevalidations()).toEqual([]);
  });

  describe('feed inserts', () => {
    const NIL_ID = '00000000-0000-0000-0000-000000000000';
    const ACTIVE = {
      or: {
        left: { literal: { notificationState: 'UNSEEN' } },
        right: { literal: { notificationState: 'SEEN' } },
      },
    };
    const ACTIVE_DOCUMENTS = { documentFilter: ACTIVE };
    // Home's Signal tab: a Mail view whose filters name kinds the cache
    // cannot evaluate beside the ones it can.
    const HOME_FILTERS = {
      calendarEventFilter: ACTIVE,
      documentFilter: ACTIVE,
      initiativeFilter: ACTIVE,
      emailFilter: { tree: { literal: { inboxVisible: true } } },
      channelFilter: ACTIVE,
      callFilter: { literal: { callId: NIL_ID } },
    };
    const row = (
      id: string,
      fields: Partial<CachedDocument> = {}
    ): CachedDocument => ({
      __typename: 'GraphqlSoupDocument',
      type: 'document',
      id,
      createdAt: '2026-01-01T00:00:00Z',
      updatedAt: '2026-01-01T00:00:00Z',
      ...fields,
    });
    const keyOf = (id: string) => `GraphqlSoupDocument:${id}`;
    const settle = async () => {
      for (let turn = 0; turn < 5; turn += 1)
        await new Promise((resolve) => setTimeout(resolve, 0));
    };

    // The device cache. Like the engine, it evaluates no initiative filter,
    // and a calendar event or email filter only where it excludes them (the
    // engine evaluates neither kind; the real rules are pinned in
    // `soup_filter_cache_adapter`). A record matches a list when its kind's
    // filter is not the excluding one, it has the facet the list's filters
    // name, and its notification is in a state they name, when they name any.
    function deviceCache() {
      const records = new Map<string, CachedDocument>();
      const listeners = new Set<(revision: CacheRevision) => void>();
      let revision = 0;
      let readsHeld: Promise<void> | undefined;
      const generationListeners = new Set<() => void>();
      let filtersHeld: Promise<void> | undefined;
      let filtersFail = false;
      const current = () => parseCacheRevision(String(revision));
      const excludes = (expr: unknown) =>
        JSON.stringify(expr ?? null).includes(NIL_ID);
      const supported = (filters: Record<string, unknown>) =>
        filters.initiativeFilter === undefined &&
        (filters.calendarEventFilter === undefined ||
          excludes(filters.calendarEventFilter)) &&
        (filters.emailFilter === undefined || excludes(filters.emailFilter));
      const PARTITIONS = {
        GraphqlSoupDocument: 'documentFilter',
        GraphqlSoupChannel: 'channelFilter',
        GraphqlSoupCalendarEvent: 'calendarEventFilter',
        GraphqlSoupEmailThread: 'emailFilter',
      } as const;
      const matches = (
        filters: Record<string, unknown>,
        record: CachedDocument
      ) => {
        const partition = filters[PARTITIONS[record.__typename]];
        if (excludes(partition)) return false;
        const states = [
          ...JSON.stringify(partition ?? null).matchAll(
            /"notificationState":"(\w+)"/g
          ),
        ].map(([, state]) => state);
        if (
          states.length > 0 &&
          !states.includes(record.notificationState ?? 'NONE')
        )
          return false;
        if (record.__typename !== 'GraphqlSoupDocument') return true;
        const literal = (
          filters as {
            documentFilter?: { literal?: { facet?: string } };
          }
        ).documentFilter?.literal;
        return literal?.facet === undefined || literal.facet === record.facet;
      };
      entityFilterMock.mockImplementation(
        async (args: {
          filters: Record<string, unknown>;
          baseline?: { key: string }[];
        }) => {
          await filtersHeld;
          if (filtersFail) throw new Error('cache read failed');
          if (!supported(args.filters)) return { kind: 'unsupported' };
          if (!args.baseline)
            return {
              kind: 'complete',
              revision: current(),
              keys: [],
              optimistic: false,
            };
          const keys = args.baseline.flatMap(({ key }) => {
            const record = records.get(key);
            return record && matches(args.filters, record) ? [key] : [];
          });
          return {
            kind: 'live-query',
            revision: current(),
            reset: true,
            keys,
            upserts: keys.map((key) => ({
              recordKey: key,
              record: { ...records.get(key) },
            })),
            patches: [],
            removed: [],
            retainedKeys: [],
            optimistic: false,
          };
        }
      );
      readRecordsByKeysMock.mockImplementation(
        async (_host: unknown, _selection: unknown, keys: string[]) => {
          await readsHeld;
          return {
            revision: current(),
            records: keys.flatMap((key) => {
              const record = records.get(key);
              return record ? [{ recordKey: key, record }] : [];
            }),
          };
        }
      );
      getGraphqlSoupCacheHostMock.mockReturnValue({
        liveQueries: true,
        currentRevision: async () => current(),
        entityFilter: entityFilterMock,
        onCacheChanged: (listener: (revision: CacheRevision) => void) => {
          listeners.add(listener);
          return () => listeners.delete(listener);
        },
        onCacheGenerationChanged: (listener: () => void) => {
          generationListeners.add(listener);
          return () => generationListeners.delete(listener);
        },
      });
      const changed = () => {
        revision += 1;
        for (const listener of [...listeners]) listener(current());
      };
      return {
        put: (record: CachedDocument) => {
          records.set(`${record.__typename}:${record.id}`, record);
          changed();
        },
        remove: (id: string) => {
          records.delete(keyOf(id));
          changed();
        },
        holdReads: () => {
          const held = deferred<void>();
          readsHeld = held.promise;
          return () => {
            readsHeld = undefined;
            held.resolve();
          };
        },
        // A new cache generation, whose reads wait until released.
        newGeneration: () => {
          const held = deferred<void>();
          filtersHeld = held.promise;
          for (const listener of [...generationListeners]) listener();
          return () => {
            filtersHeld = undefined;
            held.resolve();
          };
        },
        // Later filter reads fail, as a refresh can.
        failFilters: () => {
          filtersFail = true;
          changed();
        },
      };
    }

    function mountFeed(
      sort: FeedSort | 'name',
      options: {
        filters?: unknown;
        /** Filters read reactively, for a list whose input changes. */
        filtersOf?: () => unknown;
        /** Show the previous input's rows while a new input loads. */
        keepPreviousData?: boolean;
        emailView?: string;
        insertFilter?: (item: unknown) => boolean;
      } = {}
    ) {
      // A server-sorted input keeps the list's own rows off the local
      // predicate, so only its inserted rows read the device cache.
      listInputMock.mockImplementation(() => ({
        initial: {
          limit: 50,
          sortMethod: 'NOTIFIED_AT',
          filters: options.filtersOf ? options.filtersOf() : options.filters,
          emailView: options.emailView,
        },
      }));
      const fake = makeFakeClient();
      getGraphqlSoupClientMock.mockReturnValue(fake.client);
      const { query, dispose } = createRoot((dispose) => {
        const query = createListQuery(
          () => ({ sort: sort }),
          () => ({
            enabled: true,
            insertFilter: options.insertFilter,
            keepPreviousData: options.keepPreviousData,
          })
        );
        // Registered as `useSoupItemsQuery` registers a flat list.
        onCleanup(
          registerActiveGraphqlSoupQuery({
            isEnabled: () => true,
            refresh: query.refresh,
            input: () => ({
              initial: {
                sortMethod: sortMethodOf(sort),
              },
            }),
            holds: query.holds,
            insertTarget: query.insertTarget,
            takesInserts: query.takesInserts,
          })
        );
        return { query, dispose };
      });
      return {
        query,
        dispose,
        fake,
        ids: () => query.data()?.entities.map((entity) => entity.id),
        names: () =>
          query
            .data()
            ?.entities.map((entity) => (entity as { name?: string }).name),
        firstPage: (items: unknown[]) =>
          fake.executions[0].next(
            graphqlSoupPage({ items, next_cursor: null })
          ),
      };
    }

    afterEach(() => {
      resetSoupFeedInserts();
      vi.useRealTimers();
      // `clearAllMocks` keeps implementations; later tests set their own.
      entityFilterMock.mockReset();
      readRecordsByKeysMock.mockReset();
    });

    it.each(['notified_at', 'touched_by_me'] as const)(
      'shows a row inserted into the %s feed after mount on top until a page lists it',
      async (sort) => {
        const cache = deviceCache();
        cache.put(row('inserted'));
        cache.put(row('refused'));
        const feed = mountFeed(sort, {
          insertFilter: (item) => (item as { id?: string }).id !== 'refused',
        });
        try {
          feed.firstPage([{ id: 'listed' }]);
          expect(feed.ids()).toEqual(['listed']);

          await insertIntoMissingSoupFeeds('document', 'inserted', sort);
          await insertIntoMissingSoupFeeds('document', 'refused', sort);
          await vi.waitFor(() =>
            expect(feed.ids()).toEqual(['inserted', 'listed'])
          );
          expect(feed.query.holds?.(keyOf('inserted'))).toBe(true);
          expect(feed.query.holds?.(keyOf('refused'))).toBe(false);
          expect(feed.fake.executions).toHaveLength(1);

          const refresh = feed.query.refresh();
          await vi.waitFor(() => expect(feed.fake.executions).toHaveLength(2));
          feed.fake.executions[1].next(
            graphqlSoupPage({
              items: [{ id: 'listed' }, { id: 'inserted' }],
              next_cursor: null,
            })
          );
          await refresh;
          expect(feed.ids()).toEqual(['listed', 'inserted']);
        } finally {
          feed.dispose();
        }
      }
    );

    it('takes no inserted rows on lists with other sorts', async () => {
      const cache = deviceCache();
      cache.put(row('inserted'));
      const notified = mountFeed('notified_at');
      // A server-sorted list outside the feed; a locally sorted one reads the cache.
      const recent = mountFeed('name');
      try {
        notified.firstPage([]);
        recent.firstPage([{ id: 'listed' }]);
        await insertIntoMissingSoupFeeds('document', 'inserted', 'notified_at');
        await vi.waitFor(() => expect(notified.ids()).toEqual(['inserted']));
        expect(recent.ids()).toEqual(['listed']);
      } finally {
        notified.dispose();
        recent.dispose();
      }
    });

    it('shows the documents and channels notified into a Home list, reading nothing for kinds it cannot show', async () => {
      const cache = deviceCache();
      // Each is notified, so Home's notification-state filters keep it.
      const unseen = { notificationState: 'UNSEEN' } as const;
      cache.put(row('doc', unseen));
      cache.put(
        row('chan', {
          __typename: 'GraphqlSoupChannel',
          type: 'channel',
          ...unseen,
        })
      );
      cache.put(
        row('event', {
          __typename: 'GraphqlSoupCalendarEvent',
          type: 'calendarEvent',
        })
      );
      cache.put(
        row('thread', {
          __typename: 'GraphqlSoupEmailThread',
          type: 'emailThread',
        })
      );
      const feed = mountFeed('notified_at', {
        filters: HOME_FILTERS,
        emailView: 'INBOX',
      });
      try {
        feed.firstPage([{ id: 'listed' }]);
        await insertIntoMissingSoupFeeds('document', 'doc', 'notified_at');
        await insertIntoMissingSoupFeeds('channel', 'chan', 'notified_at');
        await vi.waitFor(() =>
          expect(feed.ids()).toEqual(['chan', 'doc', 'listed'])
        );

        // The cache cannot evaluate this list's calendar events, and Mail's
        // own window decides its threads: no list could show them.
        readRecordsByKeysMock.mockClear();
        await insertIntoMissingSoupFeeds(
          'calendarEvent',
          'event',
          'notified_at'
        );
        await insertIntoMissingSoupFeeds(
          'emailThread',
          'thread',
          'notified_at'
        );
        await settle();
        expect(readRecordsByKeysMock).not.toHaveBeenCalled();
        expect(feed.ids()).toEqual(['chan', 'doc', 'listed']);
        expect(feed.fake.executions).toHaveLength(1);
      } finally {
        feed.dispose();
      }
    });

    it('takes no insert of a kind the list excludes', async () => {
      const cache = deviceCache();
      cache.put(row('doc'));
      const feed = mountFeed('notified_at', {
        filters: { documentFilter: { literal: { id: NIL_ID } } },
      });
      try {
        feed.firstPage([{ id: 'listed' }]);
        await insertIntoMissingSoupFeeds('document', 'doc', 'notified_at');
        await settle();
        expect(readRecordsByKeysMock).not.toHaveBeenCalled();
        expect(feed.ids()).toEqual(['listed']);
      } finally {
        feed.dispose();
      }
    });

    it('reads inserted rows in no loading phase, and none for a list without a feed', async () => {
      const cache = deviceCache();
      cache.put(row('doc', { notificationState: 'UNSEEN' }));
      usePendingMock.mockClear();
      const plain = mountFeed('updated_at');
      const feed = mountFeed('notified_at', { filters: ACTIVE_DOCUMENTS });
      const cachePhases = () =>
        usePendingMock.mock.calls.filter(([name]) => name === 'soup.cache');
      try {
        // Each list times its own cached rows, and nothing else.
        expect(cachePhases()).toHaveLength(2);
        feed.firstPage([{ id: 'listed' }]);
        const before = usePendingMock.mock.calls.length;
        await insertIntoMissingSoupFeeds('document', 'doc', 'notified_at');
        await vi.waitFor(() => expect(feed.ids()).toEqual(['doc', 'listed']));
        // An inserted row is no part of how its list loads.
        expect(usePendingMock.mock.calls.slice(before)).toEqual([]);
      } finally {
        plain.dispose();
        feed.dispose();
      }
    });

    it('shows a rename made after the insert', async () => {
      const cache = deviceCache();
      cache.put(row('inserted', { name: 'Draft' }));
      const feed = mountFeed('notified_at');
      try {
        feed.firstPage([]);
        await insertIntoMissingSoupFeeds('document', 'inserted', 'notified_at');
        await vi.waitFor(() => expect(feed.names()).toEqual(['Draft']));

        cache.put(row('inserted', { name: 'Final' }));
        await vi.waitFor(() => expect(feed.names()).toEqual(['Final']));
      } finally {
        feed.dispose();
      }
    });

    it('shows no inserted row from the cache generation before a new one answers', async () => {
      const cache = deviceCache();
      cache.put(row('inserted'));
      const feed = mountFeed('notified_at');
      try {
        feed.firstPage([{ id: 'listed' }]);
        await insertIntoMissingSoupFeeds('document', 'inserted', 'notified_at');
        await vi.waitFor(() =>
          expect(feed.ids()).toEqual(['inserted', 'listed'])
        );

        const release = cache.newGeneration();
        await vi.waitFor(() => expect(feed.ids()).toEqual(['listed']));
        release();
        await vi.waitFor(() =>
          expect(feed.ids()).toEqual(['inserted', 'listed'])
        );
      } finally {
        feed.dispose();
      }
    });

    it('keeps an inserted row on screen when a cache refresh fails', async () => {
      const cache = deviceCache();
      cache.put(row('inserted'));
      const feed = mountFeed('notified_at');
      try {
        feed.firstPage([{ id: 'listed' }]);
        await insertIntoMissingSoupFeeds('document', 'inserted', 'notified_at');
        await vi.waitFor(() =>
          expect(feed.ids()).toEqual(['inserted', 'listed'])
        );
        const reads = entityFilterMock.mock.calls.length;

        cache.failFilters();
        await vi.waitFor(() =>
          expect(entityFilterMock.mock.calls.length).toBeGreaterThan(reads)
        );
        await entityFilterMock.mock.results.at(-1)?.value.catch(() => {});
        await settle();
        expect(feed.ids()).toEqual(['inserted', 'listed']);
      } finally {
        feed.dispose();
      }
    });

    /** Hold the device cache's live reads until the returned release. */
    function holdLiveReads(): () => void {
      const gate = deferred<void>();
      const base = entityFilterMock.getMockImplementation();
      entityFilterMock.mockImplementation(async (args: never) => {
        await gate.promise;
        return base?.(args);
      });
      return () => gate.resolve();
    }

    it('keeps a shown inserted row while a second insert of its kind loads', async () => {
      const cache = deviceCache();
      cache.put(row('first'));
      cache.put(row('second'));
      const feed = mountFeed('notified_at');
      try {
        feed.firstPage([{ id: 'listed' }]);
        await insertIntoMissingSoupFeeds('document', 'first', 'notified_at');
        await vi.waitFor(() => expect(feed.ids()).toEqual(['first', 'listed']));
        await settle();

        const release = holdLiveReads();
        const reads = entityFilterMock.mock.calls.length;
        await insertIntoMissingSoupFeeds('document', 'second', 'notified_at');
        await vi.waitFor(() =>
          expect(entityFilterMock.mock.calls.length).toBeGreaterThan(reads)
        );
        await settle();
        expect(feed.ids()).toEqual(['first', 'listed']);
        release();
        await vi.waitFor(() =>
          expect(feed.ids()).toEqual(['second', 'first', 'listed'])
        );
      } finally {
        feed.dispose();
      }
    });

    it('hides earlier-generation rows when a new generation lands while new keys load', async () => {
      const cache = deviceCache();
      cache.put(row('first'));
      cache.put(row('second'));
      const feed = mountFeed('notified_at');
      try {
        feed.firstPage([{ id: 'listed' }]);
        await insertIntoMissingSoupFeeds('document', 'first', 'notified_at');
        await vi.waitFor(() => expect(feed.ids()).toEqual(['first', 'listed']));
        await settle();

        const releaseReads = holdLiveReads();
        const reads = entityFilterMock.mock.calls.length;
        await insertIntoMissingSoupFeeds('document', 'second', 'notified_at');
        await vi.waitFor(() =>
          expect(entityFilterMock.mock.calls.length).toBeGreaterThan(reads)
        );
        await settle();
        const releaseGeneration = cache.newGeneration();
        await settle();
        expect(feed.ids()).toEqual(['listed']);
        releaseGeneration();
        releaseReads();
      } finally {
        feed.dispose();
      }
    });

    it('keeps a shown inserted row when the first read of a new key set fails', async () => {
      const cache = deviceCache();
      cache.put(row('first'));
      cache.put(row('second'));
      const feed = mountFeed('notified_at');
      try {
        feed.firstPage([{ id: 'listed' }]);
        await insertIntoMissingSoupFeeds('document', 'first', 'notified_at');
        await vi.waitFor(() => expect(feed.ids()).toEqual(['first', 'listed']));
        await settle();
        const base = entityFilterMock.getMockImplementation();
        let failNext = true;
        entityFilterMock.mockImplementation(async (args: never) => {
          if (failNext) {
            failNext = false;
            throw new Error('cache read failed');
          }
          return base?.(args);
        });
        const reads = entityFilterMock.mock.calls.length;

        await insertIntoMissingSoupFeeds('document', 'second', 'notified_at');
        await vi.waitFor(() =>
          expect(entityFilterMock.mock.calls.length).toBeGreaterThan(reads)
        );
        await entityFilterMock.mock.results.at(-1)?.value.catch(() => {});
        await settle();
        expect(feed.ids()).toEqual(['first', 'listed']);

        // The next cache change reads the new key set again.
        cache.put(row('unrelated'));
        await vi.waitFor(() =>
          expect(feed.ids()).toEqual(['second', 'first', 'listed'])
        );
      } finally {
        feed.dispose();
      }
    });

    it('reads nothing for a repeat of a row the list shows only as an insert before its page', async () => {
      const cache = deviceCache();
      cache.put(row('inserted', { notifications: [{ id: 'n-1' }] } as never));
      const [tab, setTab] = createSignal<'all' | 'open'>('all');
      const feed = mountFeed('notified_at', {
        filtersOf: () =>
          tab() === 'open'
            ? { documentFilter: { literal: { comp: false } } }
            : { documentFilter: { literal: {} } },
      });
      try {
        feed.firstPage([{ id: 'listed' }]);
        // The new input's first page has not arrived.
        setTab('open');
        await vi.waitFor(() => expect(feed.fake.executions).toHaveLength(2));
        await insertIntoMissingSoupFeeds(
          'document',
          'inserted',
          'notified_at',
          {
            notificationId: 'n-1',
          }
        );
        await settle();
        // The list holds its own insert while the page it waits for loads.
        expect(feed.query.holds?.(keyOf('inserted'))).toBe(true);
        const reads = readRecordsByKeysMock.mock.calls.length;

        await insertIntoMissingSoupFeeds(
          'document',
          'inserted',
          'notified_at',
          {
            notificationId: 'n-2',
          }
        );
        await settle();
        expect(readRecordsByKeysMock.mock.calls.length).toBe(reads);
      } finally {
        feed.dispose();
      }
    });

    it('keeps a row deleted after the insert gone once its deletion settles', async () => {
      const cache = deviceCache();
      cache.put(row('inserted'));
      const feed = mountFeed('notified_at');
      const deletion = createGraphqlSoupDeletion([keyOf('inserted')]);
      const pending = deferred<void>();
      const mutation = queryClient.getMutationCache().build(queryClient, {
        mutationKey: GRAPHQL_SOUP_DELETE_MUTATION_KEY,
        onMutate: () => ({ graphqlDeletion: deletion }),
        mutationFn: () => pending.promise,
        onSettled: () => deletion.release(),
      });
      let completion: Promise<void> | undefined;
      try {
        feed.firstPage([{ id: 'listed' }]);
        await insertIntoMissingSoupFeeds('document', 'inserted', 'notified_at');
        await vi.waitFor(() =>
          expect(feed.ids()).toEqual(['inserted', 'listed'])
        );

        completion = mutation.execute(undefined);
        await vi.waitFor(() => expect(feed.ids()).toEqual(['listed']));
        cache.remove('inserted');
        await settle();
        pending.resolve();
        await completion;
        await settle();
        expect(feed.ids()).toEqual(['listed']);
      } finally {
        pending.resolve();
        await completion;
        deletion.release();
        feed.dispose();
      }
    });

    it('keeps a row marked done after the insert gone once Done settles', async () => {
      queryClient.setQueryData(authKeys.userInfo.queryKey, {
        userId: 'viewer',
        authenticated: true,
      });
      const cache = deviceCache();
      // A list of active items: Done drops a row from it.
      cache.put(row('inserted', { notificationState: 'UNSEEN' }));
      const feed = mountFeed('notified_at', {
        filters: { documentFilter: ACTIVE },
      });
      try {
        feed.firstPage([{ id: 'listed' }]);
        await insertIntoMissingSoupFeeds('document', 'inserted', 'notified_at');
        await vi.waitFor(() =>
          expect(feed.ids()).toEqual(['inserted', 'listed'])
        );

        const overlay = hideGraphqlSoupEntitiesAsDone({
          entityIds: ['inserted'],
          notificationIds: [],
        });
        await vi.waitFor(() => expect(feed.ids()).toEqual(['listed']));
        cache.put(row('inserted', { notificationState: 'DONE' }));
        await settle();
        overlay.release();
        await settle();
        expect(feed.ids()).toEqual(['listed']);
      } finally {
        feed.dispose();
      }
    });

    // The server's notified sort lists an entity while the viewer holds a
    // notification about it that is not deleted, in any state. The cache
    // evaluates a list's notification-state filter but not the sort, so a
    // notification marked done elsewhere drops the row only from a list
    // whose filters name the states, and a deleted one (a
    // `GraphqlCacheDeletion` of the notification, the entity's record
    // staying) leaves the row, like the rows the list's pages listed, until
    // the list's next page.
    it.each([
      {
        list: 'names no notification state',
        filters: undefined,
        afterDone: ['inserted', 'listed'],
        afterDelete: ['inserted', 'listed'],
      },
      {
        list: 'shows active notifications',
        filters: { documentFilter: ACTIVE },
        afterDone: ['listed'],
        afterDelete: ['listed'],
      },
    ])(
      'follows its notification as the server does, in a notified list that $list',
      async ({ filters, afterDone, afterDelete }) => {
        const cache = deviceCache();
        cache.put(row('inserted', { notificationState: 'UNSEEN' }));
        const feed = mountFeed('notified_at', { filters });
        try {
          feed.firstPage([{ id: 'listed' }]);
          await insertIntoMissingSoupFeeds(
            'document',
            'inserted',
            'notified_at'
          );
          await vi.waitFor(() =>
            expect(feed.ids()).toEqual(['inserted', 'listed'])
          );

          cache.put(row('inserted', { notificationState: 'SEEN' }));
          await settle();
          expect(feed.ids()).toEqual(['inserted', 'listed']);

          cache.put(row('inserted', { notificationState: 'DONE' }));
          await settle();
          expect(feed.ids()).toEqual(afterDone);

          cache.put(row('inserted'));
          await settle();
          expect(feed.ids()).toEqual(afterDelete);
          expect(feed.fake.executions).toHaveLength(1);
        } finally {
          feed.dispose();
        }
      }
    );

    it('shows no inserted row outside the list facet', async () => {
      const cache = deviceCache();
      cache.put(row('inside', { facet: 'work' }));
      cache.put(row('outside', { facet: 'personal' }));
      const feed = mountFeed('notified_at', {
        filters: { documentFilter: { literal: { facet: 'work' } } },
      });
      try {
        feed.firstPage([]);
        await insertIntoMissingSoupFeeds('document', 'inside', 'notified_at');
        await insertIntoMissingSoupFeeds('document', 'outside', 'notified_at');
        await vi.waitFor(() => expect(feed.ids()).toEqual(['inside']));
        await settle();
        expect(feed.ids()).toEqual(['inside']);
      } finally {
        feed.dispose();
      }
    });

    it('shows an insert only in the lists mounted when it arrived', async () => {
      const cache = deviceCache();
      cache.put(row('inserted'));
      const early = mountFeed('notified_at');
      let late: ReturnType<typeof mountFeed> | undefined;
      try {
        early.firstPage([]);
        await insertIntoMissingSoupFeeds('document', 'inserted', 'notified_at');
        await vi.waitFor(() => expect(early.ids()).toEqual(['inserted']));

        late = mountFeed('notified_at');
        late.firstPage([{ id: 'listed' }]);
        await settle();
        expect(late.ids()).toEqual(['listed']);
      } finally {
        early.dispose();
        late?.dispose();
      }
    });

    // The list's next first page from the server, requested at `requestedAt`.
    const nextPage = async (
      feed: ReturnType<typeof mountFeed>,
      requestedAt: number,
      items: unknown[] = []
    ) => {
      const index = feed.fake.executions.length;
      const refresh = feed.query.refresh();
      await vi.waitFor(() =>
        expect(feed.fake.executions).toHaveLength(index + 1)
      );
      feed.fake.executions[index].next(
        graphqlSoupPage({ items, next_cursor: null }),
        { source: 'live-network', revision: REVISION_1, requestedAt }
      );
      await refresh;
    };

    /** Point spans of feed inserts, by name. */
    function recordPointSpans() {
      const spans: { name: string; attrs: Record<string, unknown> }[] = [];
      const span = vi.spyOn(Telemetry, 'span').mockImplementation(((
        name: string,
        ...rest: unknown[]
      ) => {
        const attrs: Record<string, unknown> = {};
        const recorded = {
          setAttr: (key: string, value: unknown) => {
            attrs[key] = value;
          },
          error: () => {},
          end: () => {},
        };
        const operation = rest.find((arg) => typeof arg === 'function') as
          | ((span: unknown) => unknown)
          | undefined;
        if (operation) return Promise.resolve(operation(recorded));
        if (name.startsWith('soup.feed_insert')) spans.push({ name, attrs });
        return recorded;
      }) as never);
      return { spans, restore: () => span.mockRestore() };
    }

    it('keeps an inserted row through pages that could predate it, then follows a later page', async () => {
      vi.useFakeTimers({
        shouldAdvanceTime: true,
        toFake: ['setTimeout', 'clearTimeout', 'Date'],
      });
      const telemetry = recordPointSpans();
      const cache = deviceCache();
      cache.put(row('inserted'));
      // Longer than a list waits for its next page.
      const pageWaitMs = 10 * 60 * 1000;
      const early = mountFeed('notified_at');
      let late: ReturnType<typeof mountFeed> | undefined;
      try {
        early.firstPage([]);
        const beforeInsert = Date.now();
        vi.advanceTimersByTime(1);
        await insertIntoMissingSoupFeeds('document', 'inserted', 'notified_at');
        await vi.waitFor(() => expect(early.ids()).toEqual(['inserted']));
        const insertedAt = Date.now();

        // A page requested before the insert (a list's load-time read) says
        // nothing of the row, nor does one requested soon after it, which a
        // replica can answer before it has the notification (a revalidation
        // as the page loads).
        await nextPage(early, beforeInsert);
        await nextPage(early, insertedAt + 1);
        await nextPage(early, insertedAt + FEED_INSERT_GRACE_MS - 1_000);
        // Nor does time alone.
        vi.advanceTimersByTime(pageWaitMs);
        await Promise.resolve();
        expect(early.ids()).toEqual(['inserted']);
        expect(telemetry.spans).toEqual([]);

        // A repeat notification reaches a list mounted since.
        late = mountFeed('notified_at');
        late.firstPage([]);
        const beforeRepeat = Date.now();
        await insertIntoMissingSoupFeeds('document', 'inserted', 'notified_at');
        await vi.waitFor(() => expect(late?.ids()).toEqual(['inserted']));

        // A page requested once the grace has passed that lacks the row
        // takes it out of that list alone, and says so.
        await nextPage(early, Date.now());
        await vi.waitFor(() => expect(early.ids()).toEqual([]));
        expect(late.ids()).toEqual(['inserted']);
        expect(telemetry.spans).toEqual([
          {
            name: 'soup.feed_insert.unlisted',
            attrs: expect.objectContaining({
              'soup.feed': 'notified_at',
              'soup.entity_key': expect.stringContaining('inserted'),
            }),
          },
        ]);

        // A page the late list requested before the repeat reached it, though
        // past the grace of the first insert, predates the row for it.
        await nextPage(late, beforeRepeat - 1);
        expect(late.ids()).toEqual(['inserted']);

        // The repeat kept the first time, so the safety bound still ends it.
        vi.advanceTimersByTime(FEED_INSERT_RETAIN_MS - pageWaitMs);
        await vi.waitFor(() => expect(late?.ids()).toEqual([]));
      } finally {
        telemetry.restore();
        early.dispose();
        late?.dispose();
      }
    });

    it('ends an insert at once for a list whose page lists the row', async () => {
      const telemetry = recordPointSpans();
      const cache = deviceCache();
      cache.put(row('inserted'));
      const feed = mountFeed('notified_at');
      try {
        feed.firstPage([]);
        const beforeInsert = Date.now() - 1;
        await insertIntoMissingSoupFeeds('document', 'inserted', 'notified_at');
        await vi.waitFor(() => expect(feed.ids()).toEqual(['inserted']));

        // Even a page requested before the insert lists the row from then.
        await nextPage(feed, beforeInsert, [
          { id: 'listed' },
          { id: 'inserted' },
        ]);
        expect(feed.ids()).toEqual(['listed', 'inserted']);
        // The page decides from then on: one that no longer lists the row
        // shows it nowhere, inside the grace or not.
        await nextPage(feed, beforeInsert, [{ id: 'listed' }]);
        await settle();
        expect(feed.ids()).toEqual(['listed']);
        expect(telemetry.spans).toEqual([]);
      } finally {
        telemetry.restore();
        feed.dispose();
      }
    });

    it('shows a notified row when the cache fails its first answer about the list', async () => {
      // A cache busy as the page loads (a fresh profile's backfill) can time
      // out the first question about a list's filters for a kind.
      const cache = deviceCache();
      cache.put(row('inserted'));
      entityFilterMock.mockImplementationOnce(async () => {
        throw new Error('cache request timed out');
      });
      const feed = mountFeed('notified_at');
      try {
        feed.firstPage([{ id: 'listed' }]);
        await insertIntoMissingSoupFeeds('document', 'inserted', 'notified_at');

        await vi.waitFor(() =>
          expect(feed.ids()).toEqual(['inserted', 'listed'])
        );
      } finally {
        feed.dispose();
      }
    });

    it('moves a repeat notification row to the top of the rows inserted before it, reading nothing', async () => {
      const cache = deviceCache();
      cache.put(row('first'));
      cache.put(row('second'));
      const feed = mountFeed('notified_at');
      const readsOfFirst = () =>
        readRecordsByKeysMock.mock.calls.filter(
          ([, , keys]) =>
            keys.length === 1 && keys[0] === 'GraphqlSoupDocument:first'
        ).length;
      try {
        feed.firstPage([{ id: 'listed' }]);
        await insertIntoMissingSoupFeeds('document', 'first', 'notified_at');
        await insertIntoMissingSoupFeeds('document', 'second', 'notified_at');
        await vi.waitFor(() =>
          expect(feed.ids()).toEqual(['second', 'first', 'listed'])
        );
        expect(readsOfFirst()).toBe(1);

        // Every list already shows the row, as an insert.
        await insertIntoMissingSoupFeeds('document', 'first', 'notified_at');
        await vi.waitFor(() =>
          expect(feed.ids()).toEqual(['first', 'second', 'listed'])
        );
        expect(readsOfFirst()).toBe(1);
      } finally {
        feed.dispose();
      }
    });

    it('holds no row of the previous input while the new one loads', async () => {
      deviceCache();
      const [tab, setTab] = createSignal<'all' | 'open'>('all');
      const feed = mountFeed('notified_at', {
        keepPreviousData: true,
        filtersOf: () =>
          tab() === 'open'
            ? { documentFilter: { literal: { comp: false } } }
            : { documentFilter: { literal: {} } },
      });
      try {
        feed.firstPage([{ id: 'listed' }]);
        await vi.waitFor(() => expect(feed.ids()).toEqual(['listed']));
        expect(feed.query.holds?.(keyOf('listed'))).toBe(true);

        // A notification for the row now must reach the new input.
        setTab('open');
        await vi.waitFor(() => expect(feed.fake.executions).toHaveLength(2));
        expect(feed.ids()).toEqual(['listed']);
        expect(feed.query.holds?.(keyOf('listed'))).toBe(false);
      } finally {
        feed.dispose();
      }
    });

    it('keeps an insert to the list input it reached, as a tab or location switches', async () => {
      const cache = deviceCache();
      cache.put(row('first'));
      cache.put(row('second'));
      // Two inputs whose filters both show the rows, as two Home tabs can.
      const [tab, setTab] = createSignal<'all' | 'open'>('all');
      const feed = mountFeed('notified_at', {
        filtersOf: () =>
          tab() === 'open'
            ? { documentFilter: { literal: { comp: false } } }
            : { documentFilter: { literal: {} } },
      });
      // The page each input fetches next, in order.
      let answered = 0;
      const answer = async (requestedAt: number) => {
        await vi.waitFor(() =>
          expect(feed.fake.executions.length).toBeGreaterThan(answered)
        );
        feed.fake.executions[answered].next(
          graphqlSoupPage({ items: [], next_cursor: null }),
          { source: 'live-network', revision: REVISION_1, requestedAt }
        );
        answered += 1;
      };
      try {
        await answer(Date.now());
        await insertIntoMissingSoupFeeds('document', 'first', 'notified_at');
        await vi.waitFor(() => expect(feed.ids()).toEqual(['first']));
        const insertedAt = Date.now();

        // The other tab never had the row inserted, and its page, however
        // late, ends nothing for the first.
        setTab('open');
        await answer(insertedAt + FEED_INSERT_GRACE_MS);
        await settle();
        expect(feed.ids()).toEqual([]);
        await insertIntoMissingSoupFeeds('document', 'second', 'notified_at');
        await vi.waitFor(() => expect(feed.ids()).toEqual(['second']));

        // Back on the first tab, its insert shows until a page of its own
        // decides, and the other tab's does not.
        setTab('all');
        await answer(insertedAt + 1);
        await vi.waitFor(() => expect(feed.ids()).toEqual(['first']));
        await settle();
        expect(feed.ids()).toEqual(['first']);
      } finally {
        feed.dispose();
      }
    });

    it('adds nothing for a read that a session reset overtook', async () => {
      const cache = deviceCache();
      cache.put(row('inserted'));
      const feed = mountFeed('notified_at');
      try {
        feed.firstPage([{ id: 'listed' }]);
        const release = cache.holdReads();
        const reads = readRecordsByKeysMock.mock.calls.length;
        const insert = insertIntoMissingSoupFeeds(
          'document',
          'inserted',
          'notified_at'
        );
        // The reset lands while the row read is running.
        await vi.waitFor(() =>
          expect(readRecordsByKeysMock.mock.calls.length).toBeGreaterThan(reads)
        );
        resetSoupFeedInserts();
        release();
        await insert;
        await settle();
        expect(feed.ids()).toEqual(['listed']);
      } finally {
        feed.dispose();
      }
    });
  });

  it('maps each record with its own page stamp', async () => {
    const fake = makeFakeClient();
    getGraphqlSoupClientMock.mockReturnValue(fake.client);
    const { query, dispose } = createRoot((dispose) => ({
      dispose,
      query: createListQuery(
        () => ({ sort: 'notified_at' }),
        () => ({ enabled: true })
      ),
    }));
    try {
      fake.executions[0].next(
        graphqlSoupPage({
          items: [{ id: 'stamped' }, { id: 'unstamped' }],
          stamps: [
            {
              entityTypename: 'GraphqlSoupDocument',
              entityId: 'stamped',
              touchedAt: null,
              notifiedAt: '2026-09-10T00:00:00Z',
            },
            // Same id, another type: a different item, never this one.
            {
              entityTypename: 'GraphqlSoupChat',
              entityId: 'unstamped',
              touchedAt: '2026-09-09T00:00:00Z',
              notifiedAt: '2026-09-09T00:00:00Z',
            },
          ],
          next_cursor: null,
        })
      );
      expect(query.data()?.entities.map((entity) => entity.id)).toEqual([
        'stamped',
        'unstamped',
      ]);
      expect(graphqlSoupEntityMock).toHaveBeenCalledWith(
        expect.objectContaining({ id: 'stamped' }),
        expect.objectContaining({
          stamps: expect.objectContaining({
            touchedAt: null,
            notifiedAt: '2026-09-10T00:00:00Z',
          }),
        })
      );
      expect(graphqlSoupEntityMock).toHaveBeenCalledWith(
        expect.objectContaining({ id: 'unstamped' }),
        expect.not.objectContaining({ stamps: expect.anything() })
      );
    } finally {
      dispose();
    }
  });

  it.each([
    { sort: 'touched_by_me', field: 'touchedAt' },
    { sort: 'notified_at', field: 'notifiedAt' },
    { sort: 'updated_at', field: 'updatedAt' },
  ] as const)(
    'preserves fetched coverage through display filtering ($sort)',
    async ({ sort, field }) => {
      const fake = makeFakeClient();
      getGraphqlSoupClientMock.mockReturnValue(fake.client);
      graphqlSoupRecordListedMock.mockImplementation(
        (record) => (record as { id: string }).id === 'visible'
      );
      const { query, dispose } = createRoot((dispose) => ({
        dispose,
        query: createListQuery(
          () => ({ sort: sort }),
          () => ({ enabled: true })
        ),
      }));
      try {
        fake.executions[0].next(
          graphqlSoupPage({
            items: [
              { id: 'visible', [field]: '2026-09-10T00:00:00Z' },
              { id: 'hidden', [field]: '2026-09-08T00:00:00Z' },
            ],
            next_cursor: 'next-page',
          })
        );
        expect(query.data()?.entities.map((entity) => entity.id)).toEqual([
          'visible',
        ]);
        expect(query.data()?.oldestFetchedTimestamp).toBe(
          Date.parse('2026-09-08T00:00:00Z')
        );

        const nextPage = query.fetchNextPage();
        await vi.waitFor(() => expect(fake.executions).toHaveLength(2));
        fake.executions[1].next(
          graphqlSoupPage({
            items: [{ id: 'older-hidden', [field]: '2026-09-01T00:00:00Z' }],
            next_cursor: null,
          })
        );
        await nextPage;
        expect(query.data()?.entities.map((entity) => entity.id)).toEqual([
          'visible',
        ]);
        expect(query.data()?.oldestFetchedTimestamp).toBe(
          Date.parse('2026-09-01T00:00:00Z')
        );
      } finally {
        dispose();
      }
    }
  );

  it('hides pending deletes across loaded pages and restores fresh data on failure', async () => {
    const fake = makeFakeClient();
    getGraphqlSoupClientMock.mockReturnValue(fake.client);
    const { query, dispose } = createRoot((dispose) => ({
      dispose,
      query: createListQuery(
        () => ({ sort: 'updated_at' }),
        () => ({ enabled: true })
      ),
    }));
    try {
      fake.executions[0].next(
        graphqlSoupPage({ items: [{ id: 'a' }], next_cursor: 'next' })
      );
      const next = query.fetchNextPage();
      await vi.waitFor(() => expect(fake.executions).toHaveLength(2));
      fake.executions[1].next(
        graphqlSoupPage({
          items: [{ id: 'b' }, { id: 'keep' }],
          next_cursor: null,
        })
      );
      await next;
      let reject!: (error: Error) => void;
      const mutation = queryClient.getMutationCache().build(queryClient, {
        mutationKey: GRAPHQL_SOUP_DELETE_MUTATION_KEY,
        onMutate: () => ({
          graphqlDeletion: createGraphqlSoupDeletion([
            'GraphqlSoupDocument:a',
            'GraphqlSoupDocument:b',
          ]),
        }),
        onSettled: (_data, _error, _vars, context) =>
          context?.graphqlDeletion.release(),
        mutationFn: () =>
          new Promise<void>((_resolve, fail) => {
            reject = fail;
          }),
      });
      const failed = expect(mutation.execute(undefined)).rejects.toThrow(
        'rejected'
      );
      const ids = () => query.data()?.entities.map((entity) => entity.id);
      await vi.waitFor(() => expect(ids()).toEqual(['keep']));
      // A late query response must neither resurrect pending deletes nor be
      // overwritten by a whole-page snapshot rollback.
      fake.executions[1].next(
        graphqlSoupPage({
          items: [{ id: 'b', name: 'updated' }, { id: 'new' }],
          next_cursor: null,
        })
      );
      expect(ids()).toEqual(['new']);
      reject(new Error('rejected'));
      await failed;
      await vi.waitFor(() => expect(ids()).toEqual(['a', 'b', 'new']));
    } finally {
      dispose();
    }
  });

  it('keeps other pages when one page result omits its soup payload', async () => {
    const fake = makeFakeClient();
    getGraphqlSoupClientMock.mockReturnValue(fake.client);
    const { query, dispose } = createRoot((dispose) => ({
      dispose,
      query: createListQuery(
        () => ({ sort: 'updated_at' }),
        () => ({ enabled: true })
      ),
    }));
    try {
      fake.executions[0].next(
        graphqlSoupPage({ items: [{ id: 'a' }], next_cursor: 'next' })
      );
      const next = query.fetchNextPage();
      await vi.waitFor(() => expect(fake.executions).toHaveLength(2));
      fake.executions[1].next(
        graphqlSoupPage({ items: [{ id: 'b' }], next_cursor: 'more' })
      );
      await next;
      const ids = () => query.data()?.entities.map((entity) => entity.id);
      expect(ids()).toEqual(['a', 'b']);

      fake.executions[0].next({ user: { id: 'viewer' } });
      expect(query.error()).toBeUndefined();
      expect(ids()).toEqual(['b']);
      expect(query.hasNextPage()).toBe(true);

      fake.executions[1].next({ user: { id: 'viewer' } });
      expect(query.error()).toBeUndefined();
      expect(ids()).toEqual([]);
      expect(query.hasNextPage()).toBe(false);

      fake.executions[0].next(
        graphqlSoupPage({ items: [{ id: 'a' }], next_cursor: 'next' })
      );
      fake.executions[1].next(
        graphqlSoupPage({ items: [{ id: 'b' }], next_cursor: 'more' })
      );
      expect(query.error()).toBeUndefined();
      expect(ids()).toEqual(['a', 'b']);
      expect(query.hasNextPage()).toBe(true);
    } finally {
      dispose();
    }
  });

  it('retains the page projection when only query activity changes', () => {
    const fake = makeFakeClient();
    getGraphqlSoupClientMock.mockReturnValue(fake.client);
    const [enabled, setEnabled] = createSignal(true);
    const { query, dispose } = createRoot((dispose) => ({
      dispose,
      query: createListQuery(
        () => ({ sort: 'updated_at' }),
        () => ({ enabled: enabled() })
      ),
    }));
    try {
      fake.executions[0].next(
        graphqlSoupPage({ items: [{ id: 'retained' }], next_cursor: null })
      );
      expect(graphqlSoupEntityMock).toHaveBeenCalledTimes(1);
      const entities = query.data()?.entities;

      setEnabled(false);
      expect(query.isEnabled()).toBe(false);
      setEnabled(true);
      expect(query.isEnabled()).toBe(true);
      query.resetToInitialPage();

      expect(query.data()?.entities).toBe(entities);
      expect(graphqlSoupEntityMock).toHaveBeenCalledTimes(1);
      expect(graphqlSoupRecordListedMock).toHaveBeenCalledTimes(1);
    } finally {
      dispose();
    }
  });

  it('keeps raw wire payloads outside deep store reconciliation', () => {
    graphqlSoupEntityMock.mockImplementation((record: { id: string }) => ({
      id: record.id,
    }));
    const fake = makeFakeClient();
    getGraphqlSoupClientMock.mockReturnValue(fake.client);
    const { query, dispose } = createRoot((dispose) => ({
      dispose,
      query: createListQuery(
        () => ({ sort: 'updated_at' }),
        () => ({ enabled: true })
      ),
    }));
    const metadata = { content: { message: 'large immutable payload' } };
    const descriptors = vi.spyOn(Object, 'getOwnPropertyDescriptors');
    try {
      fake.executions[0].next(
        graphqlSoupPage({
          items: [{ id: 'document', metadata }],
          next_cursor: null,
        })
      );

      expect(query.data()?.entities[0]?.id).toBe('document');
      expect(descriptors).not.toHaveBeenCalledWith(metadata);
      expect(descriptors).not.toHaveBeenCalledWith(metadata.content);
    } finally {
      descriptors.mockRestore();
      dispose();
    }
  });

  it('updates mapped entities reactively without mutating raw wire records', () => {
    graphqlSoupEntityMock.mockImplementation((record: object) => ({
      ...record,
    }));
    const fake = makeFakeClient();
    getGraphqlSoupClientMock.mockReturnValue(fake.client);
    const names: Array<string | undefined> = [];
    const { query, dispose } = createRoot((dispose) => {
      const query = createListQuery(
        () => ({ sort: 'updated_at' }),
        () => ({ enabled: true })
      );
      createComputed(() => names.push(query.data()?.entities[0]?.name));
      return { query, dispose };
    });
    try {
      const firstPage = graphqlSoupPage({
        items: [{ id: 'document', name: 'before' }],
        next_cursor: null,
      });
      fake.executions[0].next(firstPage);
      const previousEntity = query.data()?.entities[0];
      fake.executions[0].next(
        graphqlSoupPage({
          items: [{ id: 'document', name: 'after' }],
          next_cursor: null,
        })
      );

      expect(query.data()?.entities[0]?.name).toBe('after');
      expect(names).toContain('before');
      expect(names.at(-1)).toBe('after');
      expect(query.data()?.entities[0]).toBe(previousEntity);
      expect(firstPage.user.soup.items[0]).toMatchObject({ name: 'before' });
      expect(fake.executions).toHaveLength(1);
    } finally {
      dispose();
    }
  });

  it('reprojects retained pages when display options change', () => {
    const fake = makeFakeClient();
    getGraphqlSoupClientMock.mockReturnValue(fake.client);
    const [showForeign, setShowForeign] = createSignal(false);
    const { query, dispose } = createRoot((dispose) => ({
      dispose,
      query: createListQuery(
        () => ({ sort: 'notified_at' }),
        () => ({ enabled: true, showSupportedForeignEntities: showForeign() })
      ),
    }));
    try {
      fake.executions[0].next(
        graphqlSoupPage({
          items: [{ id: 'retained', notifiedAt: '2025-01-01T00:00:00Z' }],
          next_cursor: null,
        })
      );
      expect(query.data()?.oldestFetchedTimestamp).toBe(
        Date.parse('2025-01-01T00:00:00Z')
      );
      expect(graphqlSoupEntityMock).toHaveBeenCalledTimes(1);

      setShowForeign(true);
      expect(graphqlSoupEntityMock).toHaveBeenCalledTimes(2);
      expect(fake.executions).toHaveLength(1);
      expect(graphqlSoupRecordListedMock).toHaveBeenLastCalledWith(
        expect.anything(),
        expect.objectContaining({ showSupportedForeignEntities: true })
      );
    } finally {
      dispose();
    }
  });

  it.each([
    ['invalid', undefined],
    [undefined, Date.parse('2026-09-08T00:00:00Z')],
  ])(
    'preserves timestamp coverage with a %s timestamp',
    (notifiedAt, expected) => {
      const fake = makeFakeClient();
      getGraphqlSoupClientMock.mockReturnValue(fake.client);
      createRoot((dispose) => {
        const query = createListQuery(
          () => ({ sort: 'notified_at' }),
          () => ({ enabled: true })
        );
        fake.executions[0].next(
          graphqlSoupPage({
            items: [
              { id: 'known', notifiedAt: '2026-09-08T00:00:00Z' },
              { id: 'unknown', notifiedAt },
            ],
            next_cursor: 'next-page',
          })
        );
        expect(query.data()?.oldestFetchedTimestamp).toBe(expected);
        dispose();
      });
    }
  );

  it('retains fetched coverage when display filtering hides every row', () => {
    const fake = makeFakeClient();
    getGraphqlSoupClientMock.mockReturnValue(fake.client);
    graphqlSoupRecordListedMock.mockReturnValue(false);
    const { query, dispose } = createRoot((dispose) => ({
      dispose,
      query: createListQuery(
        () => ({ sort: 'notified_at' }),
        () => ({ enabled: true })
      ),
    }));
    try {
      fake.executions[0].next(
        graphqlSoupPage({
          items: [{ id: 'hidden', notifiedAt: '2026-09-08T00:00:00Z' }],
          next_cursor: 'next-page',
        })
      );
      expect(query.data()?.entities).toEqual([]);
      expect(query.data()?.oldestFetchedTimestamp).toBe(
        Date.parse('2026-09-08T00:00:00Z')
      );
      expect(query.hasNextPage()).toBe(true);
    } finally {
      dispose();
    }
  });

  it('keeps fetched timestamp coverage separate from older local cache candidates', async () => {
    const fake = makeFakeClient();
    getGraphqlSoupClientMock.mockReturnValue(fake.client);
    getGraphqlSoupCacheHostMock.mockReturnValue({
      currentRevision: async () => REVISION_0,
      entityFilter: entityFilterMock,
      onCacheChanged: () => () => {},
      onCacheGenerationChanged: () => () => {},
    });
    entityFilterMock.mockResolvedValue({
      kind: 'reconciled',
      revision: REVISION_0,
      keys: ['GraphqlSoupDocument:cached'],
      retainedKeys: [],
      optimistic: false,
    });
    readRecordsByKeysMock.mockResolvedValue({
      revision: REVISION_0,
      records: [
        {
          recordKey: 'GraphqlSoupDocument:cached',
          record: {
            __typename: 'GraphqlSoupDocument',
            id: 'cached',
            type: 'document',
            name: 'Cached',
            updatedAt: '2025-01-01T00:00:00Z',
          },
        },
      ],
    });
    const { query, dispose } = createRoot((dispose) => ({
      dispose,
      query: createListQuery(
        () => ({ sort: 'updated_at' }),
        () => ({ enabled: true })
      ),
    }));
    try {
      await vi.waitFor(() =>
        expect(query.data()?.entities[0]?.id).toBe('cached')
      );
      expect(query.data()?.oldestFetchedTimestamp).toBeUndefined();
      fake.executions[0].next(
        graphqlSoupPage({
          items: [
            {
              id: 'fetched',
              type: 'document',
              name: 'Fetched',
              updatedAt: '2026-09-08T00:00:00Z',
            },
          ],
          next_cursor: 'next-page',
        }),
        { source: 'normalized-cache-hit', revision: REVISION_0 }
      );
      await vi.waitFor(() => {
        expect(
          query.data()?.entities.some((entity) => entity.id === 'cached')
        ).toBe(true);
        expect(query.data()?.oldestFetchedTimestamp).toBe(
          Date.parse('2026-09-08T00:00:00Z')
        );
      });
    } finally {
      dispose();
    }
  });

  it('accepts a coherent Mail page at a newer revision without repeating the filter scan', async () => {
    const fake = makeFakeClient();
    getGraphqlSoupClientMock.mockReturnValue(fake.client);
    getGraphqlSoupCacheHostMock.mockReturnValue({
      // Background hydration can advance the engine without a foreground push.
      currentRevision: vi
        .fn()
        .mockResolvedValueOnce(REVISION_0)
        .mockResolvedValue(REVISION_2),
      entityFilter: entityFilterMock,
      onCacheChanged: () => () => {},
      onCacheGenerationChanged: () => () => {},
    });
    listInputMock.mockReturnValue({
      initial: { emailView: 'ALL', sortMethod: 'UPDATED_AT', limit: 20 },
    });
    entityFilterMock.mockResolvedValue({
      kind: 'mail-page',
      retainedKeys: [],
      revision: REVISION_2,
      keys: [],
      sortTimestamps: [],
      nextCursor: null,
      optimistic: false,
    });
    readRecordsByKeysMock.mockResolvedValue({
      revision: REVISION_2,
      records: [],
    });
    const { query, dispose } = createRoot((dispose) => ({
      dispose,
      query: createListQuery(
        () => ({ params: {}, body: {} }),
        () => ({ enabled: true })
      ),
    }));
    try {
      await vi.waitFor(() => expect(query.data()?.cachedMail).toBe(true));
      expect(entityFilterMock).toHaveBeenCalledTimes(1);
      expect(readRecordsByKeysMock).toHaveBeenCalledTimes(1);
    } finally {
      dispose();
    }
  });

  it('keeps a newer non-Mail reconciliation authoritative after reconnect', async () => {
    const online = vi.spyOn(navigator, 'onLine', 'get').mockReturnValue(true);
    const fake = makeFakeClient();
    getGraphqlSoupClientMock.mockReturnValue(fake.client);
    let revision = REVISION_1;
    getGraphqlSoupCacheHostMock.mockReturnValue({
      currentRevision: async () => revision,
      entityFilter: entityFilterMock,
      onCacheChanged: () => () => {},
      onCacheGenerationChanged: () => () => {},
    });
    entityFilterMock.mockImplementation(async () => ({
      kind: 'reconciled',
      revision,
      keys: ['GraphqlSoupDocument:item-0'],
      retainedKeys: [],
      optimistic: false,
    }));
    readRecordsByKeysMock.mockImplementation(async () => ({
      revision,
      records: [
        {
          recordKey: 'GraphqlSoupDocument:item-0',
          record: {
            id: 'item-0',
            type: 'document',
            name: 'Hydrated local item',
          },
        },
      ],
    }));
    const { query, dispose } = createRoot((dispose) => ({
      dispose,
      query: createListQuery(
        () => ({ params: {}, body: {} }),
        () => ({ enabled: true })
      ),
    }));
    const names = () => query.data()?.entities.map((item) => item.name);
    const page = (name: string) =>
      graphqlSoupPage({
        items: [{ id: 'item-0', type: 'document', name }],
        next_cursor: null,
      });
    try {
      fake.executions[0].next(page('Old network item'), {
        source: 'live-network',
        revision: REVISION_1,
      });
      await vi.waitFor(() => expect(names()).toEqual(['Old network item']));

      // Hydration advances storage without notifying foreground readers.
      revision = REVISION_2;
      online.mockReturnValue(false);
      window.dispatchEvent(new Event('offline'));
      await vi.waitFor(() => expect(names()).toEqual(['Hydrated local item']));
      expect(entityFilterMock.mock.calls.at(-1)?.[0]).toHaveProperty(
        'baseline'
      );
      expect(entityFilterMock.mock.calls.at(-1)?.[0]).not.toHaveProperty(
        'mail'
      );

      online.mockReturnValue(true);
      window.dispatchEvent(new Event('online'));
      // Neither the synchronous publication nor a completed follow-up may
      // restore revision 1 merely because connectivity returned.
      expect(names()).toEqual(['Hydrated local item']);
      await vi.waitFor(() => expect(names()).toEqual(['Hydrated local item']));
      expect(fake.executions).toHaveLength(1);

      // A genuinely newer network snapshot must still take authority.
      revision = '3';
      fake.executions[0].next(page('Fresh network item'), {
        source: 'live-network',
        revision,
      });
      await vi.waitFor(() => expect(names()).toEqual(['Fresh network item']));
    } finally {
      dispose();
      online.mockRestore();
    }
  });

  it('paginates never-visited Mail filters offline without a server cursor or stale preview timestamps', async () => {
    const online = vi.spyOn(navigator, 'onLine', 'get').mockReturnValue(false);
    const fake = makeFakeClient();
    getGraphqlSoupClientMock.mockReturnValue(fake.client);
    getGraphqlSoupCacheHostMock.mockReturnValue({
      currentRevision: async () => REVISION_0,
      entityFilter: entityFilterMock,
      onCacheChanged: () => () => {},
      onCacheGenerationChanged: () => () => {},
    });
    const keys = [
      'GraphqlSoupEmailThread:one',
      'GraphqlSoupEmailThread:two',
      'GraphqlSoupEmailThread:three',
    ];
    const ts = '2025-01-01T00:00:00.000001Z';
    entityFilterMock.mockImplementation(async (args) => {
      const index = args.filters.emailFilter ? 2 : args.mail.cursor ? 1 : 0;
      return {
        kind: 'mail-page',
        retainedKeys: [],
        revision: REVISION_0,
        keys: [keys[index]],
        sortTimestamps: [ts],
        nextCursor: index === 0 ? 'local-next' : null,
        optimistic: false,
      };
    });
    readRecordsByKeysMock.mockImplementation(
      async (_host, _selection, requested) => ({
        revision: REVISION_0,
        records: requested.map((key: string) => ({
          recordKey: key,
          record: {
            __typename: 'GraphqlSoupEmailThread',
            id: key.split(':')[1],
            name: key,
            mailAllPreview: {
              id: `${key}-preview`,
              subject: key,
              snippet: 'canonical',
              isDraft: false,
              senderEmail: null,
              senderName: null,
              senderPhotoUrl: null,
            },
            mailDraftPreview: null,
            mailSentPreview: null,
          },
        })),
      })
    );
    let dispose!: () => void;
    let query!: ReturnType<typeof createGraphqlSoupItemsQuery>;
    let change!: () => void;
    createRoot((d) => {
      dispose = d;
      const [input, setInput] = createSignal({
        initial: {
          emailView: 'ALL',
          sortMethod: 'UPDATED_AT',
          limit: 1,
          filters: {},
        },
      });
      change = () =>
        setInput({
          initial: {
            emailView: 'INBOX',
            sortMethod: 'UPDATED_AT',
            limit: 1,
            filters: { emailFilter: { tree: { literal: { read: true } } } },
          },
        });
      listInputMock.mockImplementation(() => input());
      query = createListQuery(
        () => ({ params: {}, body: {} }) as never,
        () => ({ enabled: true })
      );
    });
    try {
      await vi.waitFor(() => expect(query.data()?.entities).toHaveLength(1));
      expect(query.data()?.cachedMail).toBe(true);
      expect(query.isLoading()).toBe(false);
      expect(query.hasNextPage()).toBe(true);
      await query.fetchNextPage();
      expect(entityFilterMock.mock.calls.at(-1)?.[0].mail).toEqual({
        view: 'ALL',
        cursor: 'local-next',
      });
      expect(query.data()?.entities.map((entity) => entity.id)).toEqual([
        'one',
        'two',
      ]);
      expect(query.hasNextPage()).toBe(false);
      expect(fake.executions).toHaveLength(1);
      fake.executions[0].next(
        graphqlSoupPage({ items: [], next_cursor: 'server-cursor' }),
        { source: 'normalized-cache-hit', revision: REVISION_0 }
      );
      expect(query.data()?.entities).toHaveLength(2);
      change();
      await vi.waitFor(() =>
        expect(query.data()?.entities[0]?.id).toBe('three')
      );
      expect(query.data()?.entities).toHaveLength(1);
      expect(entityFilterMock.mock.calls.at(-1)?.[0].mail).toEqual({
        view: 'INBOX',
      });
    } finally {
      dispose();
      online.mockRestore();
    }
  });

  it.each([
    { mixed: false, optimistic: true, through: false },
    { mixed: true, optimistic: true, through: false },
    { mixed: true, optimistic: false, through: false },
    { mixed: true, optimistic: false, through: true },
  ])(
    'keeps background Mail pagination non-blocking with mixed=$mixed and optimistic=$optimistic and through=$through',
    async ({ mixed, optimistic, through }) => {
      const online = vi.spyOn(navigator, 'onLine', 'get').mockReturnValue(true);
      const fake = makeFakeClient();
      getGraphqlSoupClientMock.mockReturnValue(fake.client);
      getGraphqlSoupCacheHostMock.mockReturnValue({
        currentRevision: async () => REVISION_0,
        entityFilter: entityFilterMock,
        onCacheChanged: () => () => {},
        onCacheGenerationChanged: () => () => {},
      });
      entityFilterMock.mockImplementation(async (args) => ({
        kind: 'mail-page',
        retainedKeys: [],
        revision: REVISION_0,
        keys: (args.mail.through
          ? ['one', 'two']
          : [args.mail.cursor ? 'two' : 'one']
        ).map((id) => `GraphqlSoupEmailThread:${id}`),
        endCursor:
          through && (args.mail.cursor || args.mail.through)
            ? 'end'
            : undefined,
        sortTimestamps: (args.mail.through ? ['one', 'two'] : ['one']).map(
          () => '2025-01-01T00:00:00.000001Z'
        ),
        nextCursor: args.mail.cursor ? null : 'local-next',
        // Only the first page shows a pending write.
        optimistic: optimistic && !args.mail.cursor,
      }));
      readRecordsByKeysMock.mockImplementation(
        async (_host, _selection, requested) => ({
          revision: REVISION_0,
          records: requested.map((key: string) => ({
            recordKey: key,
            record: {
              __typename: 'GraphqlSoupEmailThread',
              id: key.split(':')[1],
              name: key,
              mailAllPreview: {
                id: `${key}-preview`,
                subject: key,
                snippet: 'canonical',
                isDraft: false,
                senderEmail: null,
                senderName: null,
                senderPhotoUrl: null,
              },
              mailDraftPreview: null,
              mailSentPreview: null,
            },
          })),
        })
      );
      const failureClassified = deferred<void>();
      let dispose!: () => void;
      let query!: ReturnType<typeof createGraphqlSoupItemsQuery>;
      createRoot((d) => {
        dispose = d;
        listInputMock.mockReturnValue({
          initial: {
            emailView: 'ALL',
            sortMethod: 'UPDATED_AT',
            limit: through ? 2 : 1,
          },
        });
        query = createListQuery(
          () => ({ params: {}, body: {} }) as never,
          () => ({ enabled: true })
        );
        createComputed(() => {
          if (query.isFetchNextPageError()) failureClassified.resolve();
        });
      });
      const evaluation = deferred<void>();
      const write = emailFolderWrite();
      write.enqueued('mixed-restore');
      const restore = holdEmailRestore(write, mixed ? ['three'] : []);
      try {
        if (through)
          fake.executions[0].next(
            graphqlSoupPage({
              items: [{ __typename: 'GraphqlSoupEmailThread', id: 'one' }],
              next_cursor: 'server-cursor',
            }),
            { source: 'normalized-cache-hit', revision: REVISION_0 }
          );
        await vi.waitFor(() => expect(query.data()?.cachedMail).toBe(true));
        const evaluate = entityFilterMock.getMockImplementation()!;
        if (mixed) {
          entityFilterMock.mockImplementation(async (args) => {
            if (!args.mail.cursor && !args.mail.through)
              await evaluation.promise;
            return evaluate(args);
          });
        }
        fake.executions[0].next(
          graphqlSoupPage({
            items: mixed
              ? (through ? ['one', 'three'] : ['three']).map((id) => ({
                  __typename: 'GraphqlSoupEmailThread',
                  id,
                }))
              : [],
            next_cursor: 'server-cursor',
          }),
          optimistic
            ? { source: 'normalized-cache-hit', revision: REVISION_0 }
            : {
                source: 'live-network',
                persistence: deferred<string | undefined>().promise,
              }
        );
        await query.fetchNextPage();
        expect(query.data()?.entities.map((entity) => entity.id)).toEqual(
          mixed ? ['one', 'two', 'three'] : ['one', 'two']
        );
        // The server page behind the list is requested but not waited on.
        expect(fake.executions).toHaveLength(2);
        expect(query.isFetchingNextPage()).toBe(false);
        fake.executions[1].fail(
          new CombinedError({ networkError: new Error('offline') })
        );
        await failureClassified.promise;
        expect(query.isFetchNextPageError()).toBe(true);
        expect(query.error()).toBeUndefined();
        expect(query.data()?.entities).toHaveLength(mixed ? 3 : 2);
        // The write still pending on the first page keeps the local list up.
        expect(query.data()?.cachedMail).toBe(!mixed);
      } finally {
        evaluation.resolve();
        restore.release();
        dispose();
        online.mockRestore();
      }
    }
  );

  it.each([false, true])(
    'keeps fetching actual server rows behind local Mail with carried restore=%s',
    async (carried) => {
      const online = vi.spyOn(navigator, 'onLine', 'get').mockReturnValue(true);
      const fake = makeFakeClient();
      getGraphqlSoupClientMock.mockReturnValue(fake.client);
      getGraphqlSoupCacheHostMock.mockReturnValue({
        currentRevision: async () => REVISION_0,
        entityFilter: entityFilterMock,
        onCacheChanged: () => () => {},
        onCacheGenerationChanged: () => () => {},
      });
      const all = ['one', 'two', 'three', 'four'].map(
        (id) => `GraphqlSoupEmailThread:${id}`
      );
      entityFilterMock.mockImplementation(
        async (args: {
          limit: number;
          mail: { cursor?: string; through?: string };
        }) => {
          const start = args.mail.cursor
            ? all.indexOf(args.mail.cursor) + 1
            : 0;
          const end = args.mail.through
            ? Math.max(all.indexOf(args.mail.through) + 1, args.limit)
            : start + args.limit;
          const keys = all.slice(start, end);
          return {
            kind: 'mail-page',
            retainedKeys: [],
            revision: REVISION_0,
            keys,
            sortTimestamps: keys.map(() => '2025-01-01T00:00:00.000001Z'),
            nextCursor: start + keys.length < all.length ? keys.at(-1) : null,
            endCursor: keys.at(-1) ?? null,
            optimistic: false,
          };
        }
      );
      readRecordsByKeysMock.mockImplementation(
        async (_host, _selection, requested: string[]) => ({
          revision: REVISION_0,
          records: mailThreadRecords(requested),
        })
      );
      let dispose!: () => void;
      let query!: ReturnType<typeof createSoupLiveQuery>;
      let catchUpSettled = deferred<void>();
      createRoot((d) => {
        dispose = d;
        query = createSoupLiveQuery(
          () => ({ emailView: 'ALL', sortMethod: 'UPDATED_AT', limit: 1 }),
          () => ({ enabled: true }),
          {
            onServerPageCatchUpSettled: () => {
              catchUpSettled.resolve();
              catchUpSettled = deferred<void>();
            },
          }
        );
      });
      const serverPage = (id: string, next: string | null) =>
        graphqlSoupPage({
          items: [{ __typename: 'GraphqlSoupEmailThread', id }],
          next_cursor: next,
        });
      const ids = () => query.data()?.map((entity) => entity.id);
      const evaluation = deferred<void>();
      const write = emailFolderWrite();
      write.enqueued('carried-restore');
      const restore = holdEmailRestore(write, carried ? ['restored'] : []);
      try {
        await vi.waitFor(() => expect(query.cachedMail()).toBe(true));
        if (carried) {
          const evaluate = entityFilterMock.getMockImplementation()!;
          entityFilterMock.mockImplementation(async (args) => {
            if (!args.mail.cursor) await evaluation.promise;
            return evaluate(args);
          });
          fake.executions[0].next(serverPage('restored', 's0'), {
            source: 'normalized-cache-hit',
            revision: REVISION_0,
          });
        }
        fake.executions[0].next(serverPage('one', 's1'), {
          source: 'normalized-cache-hit',
          revision: REVISION_0,
        });
        if (carried) {
          const next = query.fetchNextPage();
          await vi.waitFor(() => expect(fake.executions).toHaveLength(2));
          expect(fake.executions[1].variables).toMatchObject({
            input: { continuation: { cursor: 's1' } },
          });
          evaluation.resolve();
          await next;
          return;
        }
        // Two local pages while the first server page behind them is in flight.
        await query.fetchNextPage();
        await query.fetchNextPage();
        expect(ids()).toEqual(
          carried
            ? ['one', 'two', 'three', 'restored']
            : ['one', 'two', 'three']
        );
        expect(fake.executions).toHaveLength(2);
        fake.executions[1].next(serverPage('two', 's2'), {
          source: 'normalized-cache-hit',
          revision: REVISION_0,
        });
        // The server pages catch up with the third local row, then stop.
        await vi.waitFor(() => expect(fake.executions).toHaveLength(3));
        expect(fake.executions[2].variables).toMatchObject({
          input: { continuation: { cursor: 's2' } },
        });
        const initialCatchUp = catchUpSettled.promise;
        fake.executions[2].next(serverPage('three', 's3'), {
          source: 'normalized-cache-hit',
          revision: REVISION_0,
        });
        await initialCatchUp;
        expect(fake.executions).toHaveLength(3);

        // A reset while a server page is in flight ends the catch-up: nothing
        // fetches the pages it dropped again.
        await query.fetchNextPage();
        expect(fake.executions).toHaveLength(4);
        const resetCatchUp = catchUpSettled.promise;
        query.resetToInitialPage();
        await vi.waitFor(() => expect(ids()).toEqual(['one']));
        fake.executions[3].next(serverPage('four', null), {
          source: 'normalized-cache-hit',
          revision: REVISION_0,
        });
        await resetCatchUp;
        expect(fake.executions).toHaveLength(4);
        expect(ids()).toEqual(['one']);
      } finally {
        evaluation.resolve();
        restore.release();
        dispose();
        online.mockRestore();
      }
    }
  );

  it('stays cache-maintained across a stale retry and stops on an engine handoff', async () => {
    const online = vi.spyOn(navigator, 'onLine', 'get').mockReturnValue(false);
    const fake = makeFakeClient();
    getGraphqlSoupClientMock.mockReturnValue(fake.client);
    let revision = REVISION_0;
    let notifyGeneration: () => void = () => undefined;
    getGraphqlSoupCacheHostMock.mockReturnValue({
      currentRevision: async () => revision,
      entityFilter: entityFilterMock,
      onCacheChanged: () => () => undefined,
      onCacheGenerationChanged: (callback: () => void) => {
        notifyGeneration = callback;
        return () => undefined;
      },
    });
    entityFilterMock.mockImplementation(async () => ({
      kind: 'mail-page',
      retainedKeys: [],
      revision,
      keys: ['GraphqlSoupEmailThread:a'],
      sortTimestamps: ['2025-01-01T00:00:00.000001Z'],
      nextCursor: null,
      optimistic: false,
    }));
    // The first read races a write: its records come from a newer revision.
    let reads = 0;
    readRecordsByKeysMock.mockImplementation(
      async (_host, _selection, requested: string[]) => {
        reads += 1;
        if (reads === 1) revision = REVISION_1;
        return {
          revision,
          records: requested.map((key) => ({
            recordKey: key,
            record: {
              __typename: 'GraphqlSoupEmailThread',
              id: key.split(':')[1],
              name: key,
              mailAllPreview: {
                id: `${key}-preview`,
                subject: key,
                snippet: 'canonical',
                isDraft: false,
                senderEmail: null,
                senderName: null,
                senderPhotoUrl: null,
              },
              mailDraftPreview: null,
              mailSentPreview: null,
            },
          })),
        };
      }
    );
    let dispose!: () => void;
    let query!: ReturnType<typeof createGraphqlSoupItemsQuery>;
    createRoot((d) => {
      dispose = d;
      listInputMock.mockReturnValue({
        initial: { emailView: 'INBOX', sortMethod: 'UPDATED_AT', limit: 2 },
      });
      query = createListQuery(
        () => ({ params: {}, body: {} }) as never,
        () => ({ enabled: true })
      );
    });
    try {
      await vi.waitFor(() =>
        expect(query.data()?.entities.map(({ id }) => id)).toEqual(['a'])
      );
      expect(reads).toBeGreaterThan(1);
      // The retry succeeded, so cache writes keep this page current.
      expect(query.cacheMaintained?.()).toBe(true);

      // A new engine generation has not evaluated the page yet.
      entityFilterMock.mockImplementation(() => new Promise(() => {}));
      notifyGeneration();
      expect(query.cacheMaintained?.()).toBe(false);
    } finally {
      dispose();
      online.mockRestore();
    }
  });

  it('keeps a paged Mail list ending at the same row when mail arrives above it', async () => {
    const online = vi.spyOn(navigator, 'onLine', 'get').mockReturnValue(false);
    const fake = makeFakeClient();
    getGraphqlSoupClientMock.mockReturnValue(fake.client);
    let revision = REVISION_0;
    let notifyCacheChanged: (revision: string) => void = () => undefined;
    getGraphqlSoupCacheHostMock.mockReturnValue({
      currentRevision: async () => revision,
      entityFilter: entityFilterMock,
      onCacheChanged: (callback: (revision: string) => void) => {
        notifyCacheChanged = callback;
        return () => undefined;
      },
      onCacheGenerationChanged: () => () => {},
    });
    const key = (id: string) => `GraphqlSoupEmailThread:${id}`;
    let all = ['a', 'b', 'c', 'd', 'e', 'f', 'g', 'h'].map(key);
    let generation = 'first';
    // Like the engine's, a position names a row of one engine generation and
    // outlives writes.
    const row = (position: string) => {
      const [positionGeneration, rowKey] = position.split('|');
      return positionGeneration === generation ? rowKey : undefined;
    };
    entityFilterMock.mockImplementation(
      async (args: {
        limit: number;
        mail: { cursor?: string; through?: string };
      }) => {
        const position = args.mail.cursor ?? args.mail.through;
        const rowKey = position === undefined ? undefined : row(position);
        if (position !== undefined && rowKey === undefined)
          return { kind: 'stale-cursor', revision };
        const index = rowKey === undefined ? -1 : all.indexOf(rowKey);
        const start = args.mail.cursor ? index + 1 : 0;
        const end = args.mail.through
          ? Math.max(index + 1, args.limit)
          : start + args.limit;
        const keys = all.slice(start, end);
        const last = keys.length ? `${generation}|${keys.at(-1)}` : null;
        return {
          kind: 'mail-page',
          retainedKeys: [],
          revision,
          keys,
          sortTimestamps: keys.map(() => '2025-01-01T00:00:00.000001Z'),
          nextCursor: start + keys.length < all.length ? last : null,
          endCursor: last,
          optimistic: false,
        };
      }
    );
    readRecordsByKeysMock.mockImplementation(
      async (_host, _selection, requested: string[]) => ({
        revision,
        records: mailThreadRecords(requested),
      })
    );
    let dispose!: () => void;
    let query!: ReturnType<typeof createGraphqlSoupItemsQuery>;
    createRoot((d) => {
      dispose = d;
      listInputMock.mockReturnValue({
        initial: {
          emailView: 'INBOX',
          sortMethod: 'UPDATED_AT',
          limit: 2,
          filters: {},
        },
      });
      query = createListQuery(
        () => ({ params: {}, body: {} }) as never,
        () => ({ enabled: true })
      );
    });
    const ids = () => query.data()?.entities.map((entity) => entity.id);
    try {
      await vi.waitFor(() => expect(ids()).toEqual(['a', 'b']));
      // The first evaluation's edge does not keep it from counting as current.
      expect(query.cacheMaintained?.()).toBe(true);
      await query.fetchNextPage();
      expect(ids()).toEqual(['a', 'b', 'c', 'd']);

      // New mail lands above the list: it re-reads through its last row,
      // which a row count would have pushed off the bottom.
      all = [key('z'), ...all];
      revision = REVISION_1;
      notifyCacheChanged(REVISION_1);
      await vi.waitFor(() => expect(ids()).toEqual(['z', 'a', 'b', 'c', 'd']));
      expect(entityFilterMock.mock.calls.at(-1)?.[0]).toMatchObject({
        limit: 2,
        mail: { view: 'INBOX', through: `first|${key('d')}` },
      });

      // The next page continues after the same row, with no re-read.
      const requestsBeforePage = entityFilterMock.mock.calls.length;
      await query.fetchNextPage();
      expect(ids()).toEqual(['z', 'a', 'b', 'c', 'd', 'e', 'f']);
      expect(entityFilterMock.mock.calls.length - requestsBeforePage).toBe(1);

      // A write racing the next page: the list is read again through the
      // page's last row at the new revision.
      revision = REVISION_2;
      await query.fetchNextPage();
      await vi.waitFor(() =>
        expect(ids()).toEqual(['z', 'a', 'b', 'c', 'd', 'e', 'f', 'g', 'h'])
      );
      expect(entityFilterMock.mock.calls.at(-1)?.[0]).toMatchObject({
        mail: { through: `first|${key('h')}` },
      });

      // Resetting to the first page forgets the edge.
      query.resetToInitialPage();
      await vi.waitFor(() => expect(ids()).toEqual(['z', 'a']));
      expect(entityFilterMock.mock.calls.at(-1)?.[0].mail).toEqual({
        view: 'INBOX',
      });

      // A Load More still reading its records when the list resets does not
      // bring the old depth back.
      const pageRecords = deferred<{
        revision: string;
        records: ReturnType<typeof mailThreadRecords>;
      }>();
      let pageKeys: string[] = [];
      readRecordsByKeysMock.mockImplementationOnce(
        (_host, _selection, requested: string[]) => {
          pageKeys = requested;
          return pageRecords.promise;
        }
      );
      const loading = query.fetchNextPage();
      await vi.waitFor(() => expect(pageKeys).not.toHaveLength(0));
      query.resetToInitialPage();
      await vi.waitFor(() => expect(ids()).toEqual(['z', 'a']));
      pageRecords.resolve({ revision, records: mailThreadRecords(pageKeys) });
      await loading;
      await new Promise((resolve) => setTimeout(resolve, 0));
      expect(ids()).toEqual(['z', 'a']);
      expect(entityFilterMock.mock.calls.at(-1)?.[0].mail).toEqual({
        view: 'INBOX',
      });

      // A replaced engine no longer knows the position: read from the top.
      generation = 'second';
      revision = '3';
      const requestsBeforeReplacement = entityFilterMock.mock.calls.length;
      notifyCacheChanged('3');
      await vi.waitFor(() =>
        expect(
          entityFilterMock.mock.calls
            .slice(requestsBeforeReplacement)
            .map(([args]) => [args.limit, args.mail])
        ).toEqual([
          [2, { view: 'INBOX', through: `first|${key('a')}` }],
          [2, { view: 'INBOX' }],
        ])
      );
      await localRowsPublishedAt('3');
      expect(ids()).toEqual(['z', 'a']);

      // Load More from a replaced engine restarts at the first page.
      generation = 'third';
      const requestsBeforeRestart = entityFilterMock.mock.calls.length;
      await query.fetchNextPage();
      await vi.waitFor(() => expect(ids()).toEqual(['z', 'a']));
      expect(
        entityFilterMock.mock.calls
          .slice(requestsBeforeRestart)
          .map(([args]) => args.mail)
      ).toEqual([
        { view: 'INBOX', cursor: `second|${key('a')}` },
        { view: 'INBOX', through: `second|${key('a')}` },
        { view: 'INBOX' },
      ]);
    } finally {
      dispose();
      online.mockRestore();
    }
  });

  it.each([
    { mail: true, kind: 'mail-page' },
    { mail: true, kind: 'incomplete' },
    { mail: true, kind: 'unsupported' },
    { mail: false, kind: 'reconciled' },
    { mail: false, kind: 'incomplete' },
    { mail: false, kind: 'unsupported' },
  ] as const)(
    'handles a failed network refresh with $kind local proof (mail=$mail)',
    async ({ mail, kind }) => {
      const fake = makeFakeClient();
      getGraphqlSoupClientMock.mockReturnValue(fake.client);
      getGraphqlSoupCacheHostMock.mockReturnValue({
        currentRevision: async () => REVISION_0,
        entityFilter: entityFilterMock,
        onCacheChanged: () => () => {},
        onCacheGenerationChanged: () => () => {},
      });
      listInputMock.mockReturnValue({
        initial: {
          ...(mail ? { emailView: 'ALL' } : {}),
          sortMethod: 'UPDATED_AT',
          limit: 10,
        },
      });
      entityFilterMock.mockResolvedValue({
        kind,
        retainedKeys: [],
        revision: REVISION_0,
        keys: [],
        sortTimestamps: [],
        nextCursor: null,
        optimistic: false,
      });
      readRecordsByKeysMock.mockResolvedValue({
        revision: REVISION_0,
        records: [],
      });
      let dispose!: () => void;
      let query!: ReturnType<typeof createGraphqlSoupItemsQuery>;
      createRoot((stop) => {
        dispose = stop;
        query = createListQuery(
          () => ({ params: {}, body: {} }),
          () => ({ enabled: true })
        );
      });
      try {
        await vi.waitFor(() => expect(entityFilterMock).toHaveBeenCalled());
        const offlineError = new CombinedError({
          networkError: new Error('API disconnected'),
        });
        fake.executions[0].fail(offlineError);
        if (kind === 'mail-page' || kind === 'reconciled') {
          await vi.waitFor(() => expect(query.data()?.entities).toEqual([]));
          expect(query.data()?.cachedMail).toBe(mail);
          // A local Mail page that evaluates keeps itself current: writes
          // that update the cache need not read it again.
          if (mail) expect(query.cacheMaintained?.()).toBe(true);
          if (!mail)
            expect(entityFilterMock.mock.calls.at(-1)?.[0].baseline).toEqual(
              []
            );
          expect(query.error()).toBeUndefined();
          // Server-reported errors are not hidden just because local data exists.
          const serverError = new CombinedError({
            graphQLErrors: ['Forbidden'],
          });
          fake.executions[0].fail(serverError);
          expect(query.error()).toBe(serverError);
          const unauthorized = new CombinedError({
            networkError: new Error('HTTP 403'),
            response: { status: 403 },
          });
          fake.executions[0].fail(unauthorized);
          expect(query.error()).toBe(unauthorized);
          const unavailable = new CombinedError({
            networkError: new Error('HTTP 503'),
            response: { status: 503 },
          });
          fake.executions[0].fail(unavailable);
          expect(query.error()).toBe(unavailable);
        } else {
          expect(query.data()?.cachedMail).not.toBe(true);
          expect(query.error()).toBe(offlineError);
          // An incomplete or unsupported page still needs the server.
          if (mail) expect(query.cacheMaintained?.()).toBe(false);
        }
      } finally {
        dispose();
      }
    }
  );

  it.each([
    { localNext: null, networkNext: 'server-next' },
    { localNext: 'local-next', networkNext: null },
  ])(
    'uses network pagination after reconnect ($localNext / $networkNext)',
    async ({ localNext, networkNext }) => {
      const online = vi.spyOn(navigator, 'onLine', 'get').mockReturnValue(true);
      const fake = makeFakeClient();
      getGraphqlSoupClientMock.mockReturnValue(fake.client);
      getGraphqlSoupCacheHostMock.mockReturnValue({
        currentRevision: async () => REVISION_0,
        entityFilter: entityFilterMock,
        onCacheChanged: () => () => {},
        onCacheGenerationChanged: () => () => {},
      });
      listInputMock.mockImplementation(({ cursor }) =>
        cursor
          ? { continuation: { cursor } }
          : {
              initial: { emailView: 'ALL', sortMethod: 'UPDATED_AT', limit: 1 },
            }
      );
      entityFilterMock.mockResolvedValue({
        kind: 'mail-page',
        retainedKeys: [],
        revision: REVISION_0,
        keys: [],
        sortTimestamps: [],
        nextCursor: localNext,
        optimistic: false,
      });
      readRecordsByKeysMock.mockResolvedValue({
        revision: REVISION_0,
        records: [],
      });
      let dispose!: () => void;
      let query!: ReturnType<typeof createGraphqlSoupItemsQuery>;
      createRoot((stop) => {
        dispose = stop;
        query = createListQuery(
          () => ({ params: {}, body: {} }),
          () => ({ enabled: true })
        );
      });
      try {
        fake.executions[0].next(
          graphqlSoupPage({ items: [], next_cursor: networkNext }),
          { source: 'live-network', revision: REVISION_0 }
        );
        await vi.waitFor(() => expect(query.data()).toBeDefined());
        expect(query.data()?.cachedMail).not.toBe(true);
        online.mockReturnValue(false);
        window.dispatchEvent(new Event('offline'));
        await vi.waitFor(() => expect(query.data()?.cachedMail).toBe(true));
        expect(query.hasNextPage()).toBe(localNext !== null);
        // Reconnect at the same revision without a fresh network response. The
        // existing server baseline becomes authoritative again.
        online.mockReturnValue(true);
        window.dispatchEvent(new Event('online'));
        await vi.waitFor(() => expect(query.data()?.cachedMail).not.toBe(true));
        expect(query.hasNextPage()).toBe(networkNext !== null);
        if (networkNext) {
          const pending = query.fetchNextPage();
          await vi.waitFor(() => expect(fake.executions).toHaveLength(2));
          expect(fake.executions[1].variables).toEqual({
            input: {
              continuation: {
                cursor: networkNext,
                emailView: 'ALL',
                expand: true,
              },
            },
          });
          fake.executions[1].next(
            graphqlSoupPage({ items: [], next_cursor: null }),
            { source: 'live-network', revision: REVISION_0 }
          );
          await pending;
          expect(query.hasNextPage()).toBe(false);
        }
      } finally {
        dispose();
        online.mockRestore();
      }
    }
  );

  it.each([
    { emailView: 'INBOX', networkFirst: false, delayed: true },
    { emailView: 'DRAFTS', networkFirst: false, delayed: true },
    { emailView: 'INBOX', networkFirst: false },
    { emailView: 'DRAFTS', networkFirst: false },
    { emailView: 'INBOX', networkFirst: true },
    { emailView: 'DRAFTS', networkFirst: true },
  ])(
    'keeps a restored queued draft visible in $emailView (network first: $networkFirst, delayed: $delayed)',
    async ({ emailView, networkFirst, delayed }) => {
      vi.spyOn(navigator, 'onLine', 'get').mockReturnValue(true);
      const fake = makeFakeClient();
      getGraphqlSoupClientMock.mockReturnValue(fake.client);
      let revision = REVISION_0;
      let changed: (revision: string) => void = () => {};
      getGraphqlSoupCacheHostMock.mockReturnValue({
        currentRevision: async () => revision,
        entityFilter: entityFilterMock,
        onCacheChanged: (callback: typeof changed) => {
          changed = callback;
          return () => {};
        },
        onCacheGenerationChanged: () => () => {},
      });
      listInputMock.mockReturnValue({
        initial: { emailView, sortMethod: 'UPDATED_AT', limit: 20 },
      });
      const preview = {
        id: 'draft-message',
        subject: 'Offline draft',
        snippet: 'Keep me',
        isDraft: true,
        senderEmail: null,
        senderName: null,
        senderPhotoUrl: null,
      };
      entityFilterMock.mockImplementation(async () => ({
        kind: 'mail-page',
        retainedKeys: [],
        revision,
        keys: ['GraphqlSoupEmailThread:local-draft'],
        sortTimestamps: ['2026-09-28T12:00:00Z'],
        nextCursor: null,
        optimistic: revision !== REVISION_2,
      }));
      readRecordsByKeysMock.mockImplementation(async () => ({
        revision,
        records: [
          {
            recordKey: 'GraphqlSoupEmailThread:local-draft',
            record: {
              __typename: 'GraphqlSoupEmailThread',
              id: 'local-draft',
              mailAllPreview: preview,
              mailDraftPreview: preview,
              mailSentPreview: null,
            },
          },
        ],
      }));
      let dispose!: () => void;
      let query!: ReturnType<typeof createGraphqlSoupItemsQuery>;
      createRoot((stop) => {
        dispose = stop;
        query = createListQuery(
          () => ({ params: {}, body: {} }),
          () => ({ enabled: true })
        );
      });
      try {
        if (networkFirst) {
          fake.executions[0].next(
            graphqlSoupPage({ items: [], next_cursor: null }),
            { source: 'live-network', revision }
          );
        }
        await vi.waitFor(() =>
          expect(query.data()?.entities.map((entity) => entity.id)).toEqual([
            'local-draft',
          ])
        );
        const write = deferred<string | undefined>();
        revision = REVISION_1;
        fake.executions[0].next(
          graphqlSoupPage({ items: [], next_cursor: null }),
          delayed
            ? { source: 'live-network', persistence: write.promise }
            : { source: 'live-network', revision }
        );
        // Keep the pending draft even before evaluation of the new revision.
        expect(query.data()?.entities.map((entity) => entity.id)).toEqual([
          'local-draft',
        ]);
        write.resolve(revision);
        await localRowsPublishedAt(revision);
        await vi.waitFor(() =>
          expect(query.data()?.entities.map((entity) => entity.id)).toEqual([
            'local-draft',
          ])
        );
        expect(query.data()?.cachedMail).toBe(true);

        entityFilterMock.mockRejectedValueOnce(
          new Error('temporary cache read failure')
        );
        revision = REVISION_2;
        changed(revision);
        await vi.waitFor(() => expect(query.cacheMaintained?.()).toBe(false));
        expect(query.data()?.entities.map((row) => row.id)).toEqual([
          'local-draft',
        ]);

        // Once the write settles, the fresh server page takes over even if
        // an old local row remains. Pending preservation must not retain ghosts.
        revision = REVISION_2;
        fake.executions[0].next(
          graphqlSoupPage({
            items: [{ id: 'server-draft' }],
            next_cursor: null,
          }),
          { source: 'live-network', revision }
        );
        await vi.waitFor(() =>
          expect(query.data()?.entities.map((entity) => entity.id)).toEqual([
            'server-draft',
          ])
        );
        expect(query.data()?.cachedMail).not.toBe(true);
      } finally {
        dispose();
      }
    }
  );

  it('does not run the local filter for the implicit VIEWED_AT sort', () => {
    const fake = makeFakeClient();
    getGraphqlSoupClientMock.mockReturnValue(fake.client);
    getGraphqlSoupCacheHostMock.mockReturnValue({
      currentRevision: async () => REVISION_0,
      entityFilter: entityFilterMock,
      onCacheChanged: () => () => undefined,
      onCacheGenerationChanged: () => () => undefined,
    });
    listInputMock.mockReturnValue({ initial: { limit: 50 } });

    createRoot((dispose) => {
      createListQuery(
        () => ({ params: {}, body: {} }) as never,
        () => ({ enabled: true })
      );

      expect(fake.executions).toHaveLength(1);
      expect(entityFilterMock).not.toHaveBeenCalled();
      dispose();
    });
  });

  it.each([
    { result: 'emails', optimistic: false },
    { result: 'empty', optimistic: false },
    { result: 'network error', optimistic: false },
    { result: 'emails', optimistic: true },
  ] as const)(
    'keeps a cold empty Mail result loading until $result (optimistic: $optimistic)',
    async ({ result, optimistic }) => {
      const online = vi.spyOn(navigator, 'onLine', 'get').mockReturnValue(true);
      const fake = makeFakeClient();
      let revision = REVISION_0;
      let keys: string[] = [];
      getGraphqlSoupClientMock.mockReturnValue(fake.client);
      getGraphqlSoupCacheHostMock.mockReturnValue({
        currentRevision: async () => revision,
        entityFilter: entityFilterMock,
        onCacheChanged: () => () => {},
        onCacheGenerationChanged: () => () => {},
      });
      entityFilterMock.mockImplementation(async () => ({
        kind: 'mail-page',
        revision,
        keys,
        retainedKeys: [],
        sortTimestamps: keys.map(() => '2026-01-01T00:00:00Z'),
        nextCursor: null,
        endCursor: null,
        optimistic,
      }));
      readRecordsByKeysMock.mockImplementation(async () => ({
        revision,
        records: mailThreadRecords(keys),
      }));
      const { source, dispose } = createRoot((dispose) => ({
        dispose,
        source: createSoupLiveQuery(() => ({
          emailView: 'INBOX',
          sortMethod: 'UPDATED_AT',
          filters: {
            emailFilter: { tree: { literal: { importance: false } } },
          },
          limit: 20,
        })),
      }));
      try {
        await vi.waitFor(() => expect(source.cachedMail()).toBe(true));
        expect(source.data()).toEqual([]);
        expect(source.isFetching()).toBe(true);
        expect(source.isLoading()).toBe(true);
        if (result === 'network error') {
          fake.executions[0].fail(
            new CombinedError({ networkError: new Error('API disconnected') })
          );
          expect(source.isLoading()).toBe(false);
          expect(source.data()).toEqual([]);
          expect(source.error()).toBeUndefined();
          return;
        }
        revision = REVISION_1;
        keys = result === 'emails' ? ['GraphqlSoupEmailThread:noise'] : [];
        fake.executions[0].next(
          graphqlSoupPage({
            items:
              result === 'emails'
                ? [{ __typename: 'GraphqlSoupEmailThread', id: 'noise' }]
                : [],
            next_cursor: null,
          })
        );
        expect(source.isLoading()).toBe(false);
        await vi.waitFor(() =>
          expect(source.data()?.map((record) => record.id)).toEqual(
            result === 'emails' ? ['noise'] : []
          )
        );
        if (result === 'empty') {
          const refresh = source.refresh();
          expect(source.isFetching()).toBe(true);
          expect(source.isLoading()).toBe(false);
          fake.executions
            .at(-1)!
            .next(graphqlSoupPage({ items: [], next_cursor: null }));
          await refresh;
          expect(source.isLoading()).toBe(false);
        }
      } finally {
        dispose();
        online.mockRestore();
      }
    }
  );

  it.each(['offline', 'cache-only'] as const)(
    'does not wait for HTTP when an empty Mail result is %s',
    async (mode) => {
      const online = vi
        .spyOn(navigator, 'onLine', 'get')
        .mockReturnValue(mode !== 'offline');
      const fake = makeFakeClient();
      getGraphqlSoupClientMock.mockReturnValue(fake.client);
      getGraphqlSoupCacheHostMock.mockReturnValue({
        currentRevision: async () => REVISION_0,
        entityFilter: entityFilterMock,
        onCacheChanged: () => () => {},
        onCacheGenerationChanged: () => () => {},
      });
      entityFilterMock.mockResolvedValue({
        kind: 'mail-page',
        revision: REVISION_0,
        keys: [],
        retainedKeys: [],
        sortTimestamps: [],
        nextCursor: null,
        endCursor: null,
        optimistic: false,
      });
      readRecordsByKeysMock.mockResolvedValue({
        revision: REVISION_0,
        records: [],
      });
      const { source, dispose } = createRoot((dispose) => ({
        dispose,
        source: createSoupLiveQuery(
          () => ({ emailView: 'INBOX', sortMethod: 'UPDATED_AT', limit: 20 }),
          () => ({
            networkPaused: mode === 'cache-only',
          })
        ),
      }));
      try {
        await vi.waitFor(() => expect(source.cachedMail()).toBe(true));
        expect(source.data()).toEqual([]);
        expect(source.isLoading()).toBe(false);
      } finally {
        dispose();
        online.mockRestore();
      }
    }
  );

  it('shows current-query local data without a tab placeholder while the network continues', async () => {
    const fake = makeFakeClient();
    getGraphqlSoupClientMock.mockReturnValue(fake.client);
    getGraphqlSoupCacheHostMock.mockReturnValue({
      currentRevision: async () => REVISION_0,
      entityFilter: entityFilterMock,
      onCacheChanged: () => () => undefined,
      onCacheGenerationChanged: () => () => undefined,
    });
    entityFilterMock.mockResolvedValue({
      kind: 'reconciled',
      retainedKeys: [],
      revision: REVISION_0,
      keys: ['GraphqlSoupDocument:task-1'],
      optimistic: false,
    });
    readRecordsByKeysMock.mockResolvedValue({
      revision: REVISION_0,
      records: [
        {
          recordKey: 'GraphqlSoupDocument:task-1',
          record: { id: 'task-1', type: 'document', name: 'Local task' },
        },
      ],
    });

    await new Promise<void>((resolve, reject) => {
      createRoot((dispose) => {
        const query = createListQuery(
          () => ({ params: {}, body: {} }) as never,
          () => ({ enabled: true })
        );

        expect(fake.executions).toHaveLength(1);
        vi.waitFor(() => {
          expect(query.isPlaceholderData()).toBe(false);
          expect(query.isLoading()).toBe(false);
          expect(query.data()?.entities[0]?.name).toBe('Local task');
        })
          .then(() => {
            fake.executions[0]?.next(
              graphqlSoupPage({
                items: [
                  { id: 'task-1', type: 'document', name: 'Network task' },
                ],
                next_cursor: null,
              })
            );
            expect(query.isPlaceholderData()).toBe(false);
            expect(query.data()?.entities[0]?.name).toBe('Network task');
            dispose();
            resolve();
          })
          .catch(reject);
      });
    });
    expect(entityFilterMock).toHaveBeenCalled();
  });

  it('reevaluates exact local membership after optimistic settlement', async () => {
    const fake = makeFakeClient();
    getGraphqlSoupClientMock.mockReturnValue(fake.client);
    let currentRevision = REVISION_0;
    let notifyCacheChanged: (revision: string) => void = () => undefined;
    getGraphqlSoupCacheHostMock.mockReturnValue({
      currentRevision: async () => currentRevision,
      entityFilter: entityFilterMock,
      onCacheChanged: (callback: (revision: string) => void) => {
        notifyCacheChanged = callback;
        return () => undefined;
      },
      onCacheGenerationChanged: () => () => undefined,
    });
    entityFilterMock
      .mockResolvedValueOnce({
        kind: 'reconciled',
        retainedKeys: [],
        revision: REVISION_0,
        keys: ['GraphqlSoupDocument:task-1'],
        optimistic: true,
      })
      .mockResolvedValueOnce({
        kind: 'reconciled',
        retainedKeys: [],
        revision: REVISION_2,
        keys: ['GraphqlSoupDocument:task-1'],
        optimistic: false,
      });
    readRecordsByKeysMock
      .mockResolvedValueOnce({
        revision: REVISION_0,
        records: [
          {
            recordKey: 'GraphqlSoupDocument:task-1',
            record: { id: 'task-1', type: 'document', name: 'Optimistic task' },
          },
        ],
      })
      .mockResolvedValueOnce({
        revision: REVISION_2,
        records: [
          {
            recordKey: 'GraphqlSoupDocument:task-1',
            record: { id: 'task-1', type: 'document', name: 'Network task' },
          },
        ],
      });

    await new Promise<void>((resolve, reject) => {
      createRoot((dispose) => {
        const query = createListQuery(
          () => ({ params: {}, body: {} }) as never,
          () => ({ enabled: true })
        );

        vi.waitFor(() => {
          expect(query.data()?.entities[0]?.name).toBe('Optimistic task');
          expect(query.isPlaceholderData()).toBe(false);
        })
          .then(async () => {
            fake.executions[0]?.next(
              graphqlSoupPage({
                items: [
                  { id: 'task-1', type: 'document', name: 'Network task' },
                ],
                next_cursor: null,
              })
            );
            expect(query.data()?.entities[0]?.name).toBe('Network task');

            currentRevision = REVISION_2;
            notifyCacheChanged(REVISION_2);
            await vi.waitFor(() => {
              expect(entityFilterMock).toHaveBeenCalledTimes(2);
              expect(query.data()?.entities[0]?.name).toBe('Network task');
              expect(query.isPlaceholderData()).toBe(false);
            });
            dispose();
            resolve();
          })
          .catch(reject);
      });
    });
  });

  describe('network publication before persistence', () => {
    function fixture() {
      const fake = makeFakeClient();
      getGraphqlSoupClientMock.mockReturnValue(fake.client);
      let revision = REVISION_0;
      let notify: (revision: string) => void = () => {};
      let notifyGeneration: () => void = () => {};
      getGraphqlSoupCacheHostMock.mockReturnValue({
        currentRevision: async () => revision,
        entityFilter: entityFilterMock,
        onCacheChanged: (callback: typeof notify) => {
          notify = callback;
          return () => {};
        },
        onCacheGenerationChanged: (callback: typeof notifyGeneration) => {
          notifyGeneration = callback;
          return () => {};
        },
      });
      entityFilterMock.mockImplementation(async () => ({
        kind: 'reconciled',
        revision,
        keys: ['GraphqlSoupDocument:item-0'],
        retainedKeys: [],
        optimistic: true,
      }));
      readRecordsByKeysMock.mockImplementation(async () => ({
        revision,
        records: [
          {
            recordKey: 'GraphqlSoupDocument:item-0',
            record: {
              id: 'item-0',
              type: 'document',
              name: `Local ${revision}`,
            },
          },
        ],
      }));
      listInputMock.mockImplementation(({ params, cursor }) =>
        cursor
          ? { continuation: { cursor } }
          : {
              initial: {
                limit: 50,
                sortMethod: 'UPDATED_AT',
                sortDirection: params.sort_direction === 'asc' ? 'ASC' : 'DESC',
              },
            }
      );
      const root = createRoot((dispose) => {
        const [sort, setSort] = createSignal<'asc' | 'desc'>('desc');
        const query = createListQuery(
          () => ({ params: { sort_direction: sort() }, body: {} }),
          () => ({ enabled: true })
        );
        return { dispose, query, setSort };
      });
      return {
        ...root,
        fake,
        names: () => root.query.data()?.entities.map((entity) => entity.name),
        push: (next: string) => {
          revision = next;
          notify(next);
        },
        replace: () => {
          revision = REVISION_0;
          notifyGeneration();
        },
        page: (
          name: string,
          next_cursor: string | null = null,
          id = 'item-0'
        ) =>
          graphqlSoupPage({
            items: [{ id, type: 'document', name }],
            next_cursor,
          }),
      };
    }

    it('shows network rows immediately and resumes local reconciliation after acknowledgement', async () => {
      const f = fixture();
      const write = deferred<string | undefined>();
      try {
        f.fake.executions[0].next(f.page('Network'), {
          source: 'live-network',
          persistence: write.promise,
        });
        expect(f.names()).toEqual(['Network']);
        expect(f.query.isLoading()).toBe(false);
        await Promise.resolve();
        expect(entityFilterMock).not.toHaveBeenCalled();
        write.resolve(REVISION_1);
        await Promise.resolve();
        expect(f.names()).toEqual(['Network']);
        expect(entityFilterMock).not.toHaveBeenCalled();
        f.push(REVISION_2);
        await vi.waitFor(() => expect(f.names()).toEqual(['Local 2']));
      } finally {
        f.dispose();
      }
    });

    it('does not rewind an optimistic revision that arrives before acknowledgement', async () => {
      const f = fixture();
      const write = deferred<string | undefined>();
      try {
        f.fake.executions[0].next(f.page('Network'), {
          source: 'live-network',
          persistence: write.promise,
        });
        f.push(REVISION_2);
        expect(f.names()).toEqual(['Network']);
        write.resolve(REVISION_1);
        await vi.waitFor(() => expect(f.names()).toEqual(['Local 2']));
      } finally {
        f.dispose();
      }
    });

    it('does not reassert network authority over a newer affected cache result', async () => {
      const f = fixture();
      const write = deferred<string | undefined>();
      try {
        f.fake.executions[0].next(f.page('Network'), {
          source: 'live-network',
          persistence: write.promise,
        });
        f.push(REVISION_2);
        f.fake.executions[0].next(f.page('Optimistic'), {
          source: 'affected-cache-reread',
        });
        await vi.waitFor(() => expect(f.names()).toEqual(['Local 2']));
        write.resolve(REVISION_1);
        await Promise.resolve();
        expect(f.names()).toEqual(['Local 2']);
        f.push('3');
        await vi.waitFor(() => expect(f.names()).toEqual(['Local 3']));
      } finally {
        f.dispose();
      }
    });

    it.each(['failed', 'rejected'] as const)(
      'keeps successful network rows when persistence is %s',
      async (outcome) => {
        const f = fixture();
        const write = deferred<string | undefined>();
        try {
          f.fake.executions[0].next(f.page('Network'), {
            source: 'live-network',
            persistence: write.promise,
          });
          if (outcome === 'failed') write.resolve(undefined);
          else write.reject(new Error('cache unavailable'));
          await Promise.resolve();
          f.push(REVISION_1);
          await Promise.resolve();
          expect(f.names()).toEqual(['Network']);
          expect(f.query.isLoading()).toBe(false);
          expect(entityFilterMock).not.toHaveBeenCalled();
          f.fake.executions[0].next(f.page('Recovered cache'), {
            source: 'normalized-cache-hit',
          });
          await vi.waitFor(() => expect(f.names()).toEqual(['Local 1']));
        } finally {
          f.dispose();
        }
      }
    );

    it('ignores an older acknowledgement while a newer network page is pending', async () => {
      const f = fixture();
      const first = deferred<string | undefined>();
      const second = deferred<string | undefined>();
      try {
        f.fake.executions[0].next(f.page('First'), {
          source: 'live-network',
          persistence: first.promise,
        });
        f.fake.executions[0].next(f.page('Second'), {
          source: 'live-network',
          persistence: second.promise,
        });
        first.resolve(REVISION_1);
        f.push(REVISION_1);
        await Promise.resolve();
        expect(f.names()).toEqual(['Second']);
        expect(entityFilterMock).not.toHaveBeenCalled();
        second.resolve(REVISION_2);
        f.push(REVISION_2);
        await Promise.resolve();
        expect(f.names()).toEqual(['Second']);
      } finally {
        f.dispose();
      }
    });

    it('tracks continuation-page persistence independently of the first page', async () => {
      const f = fixture();
      const first = deferred<string | undefined>();
      const second = deferred<string | undefined>();
      try {
        f.fake.executions[0].next(f.page('First', 'next'), {
          source: 'live-network',
          persistence: first.promise,
        });
        const next = f.query.fetchNextPage();
        await vi.waitFor(() => expect(f.fake.executions).toHaveLength(2));
        f.fake.executions[1].next(f.page('Second', null, 'item-1'), {
          source: 'live-network',
          persistence: second.promise,
        });
        await next;
        expect(f.names()).toEqual(['First', 'Second']);
        first.resolve(REVISION_1);
        f.push(REVISION_1);
        await Promise.resolve();
        expect(entityFilterMock).not.toHaveBeenCalled();
        expect(f.names()).toEqual(['First', 'Second']);
        second.resolve(REVISION_2);
        f.push(REVISION_2);
        await Promise.resolve();
        expect(f.names()).toEqual(['First', 'Second']);
        expect(entityFilterMock).not.toHaveBeenCalled();
      } finally {
        f.dispose();
      }
    });

    it.each(['input', 'generation', 'dispose'] as const)(
      'fences acknowledgements after a change of %s',
      async (change) => {
        const f = fixture();
        const write = deferred<string | undefined>();
        try {
          f.fake.executions[0].next(f.page('Old input'), {
            source: 'live-network',
            persistence: write.promise,
          });
          if (change === 'dispose') f.dispose();
          else {
            if (change === 'input') f.setSort('asc');
            else f.replace();
            f.fake.executions.at(-1)!.next(f.page('Current cache'), {
              source: 'normalized-cache-hit',
            });
            await vi.waitFor(() => expect(f.names()).toEqual(['Local 0']));
          }
          const calls = entityFilterMock.mock.calls.length;
          write.resolve(REVISION_1);
          await Promise.resolve();
          await Promise.resolve();
          expect(entityFilterMock).toHaveBeenCalledTimes(calls);
          if (change !== 'dispose') expect(f.names()).toEqual(['Local 0']);
        } finally {
          f.dispose();
        }
      }
    );
  });

  it('promotes realtime local revisions without a network rerun and fences stale generations', async () => {
    const fake = makeFakeClient();
    getGraphqlSoupClientMock.mockReturnValue(fake.client);
    let currentRevision = REVISION_1;
    let notifyCacheChanged: (revision: string) => void = () => undefined;
    let notifyGenerationChanged: () => void = () => undefined;
    let resolveRevision4!: (value: unknown) => void;
    let revision4Started = false;
    const revision4Filter = new Promise((resolve) => {
      resolveRevision4 = resolve;
    });
    getGraphqlSoupCacheHostMock.mockReturnValue({
      currentRevision: async () => currentRevision,
      onCacheChanged: (callback: (revision: string) => void) => {
        notifyCacheChanged = callback;
        return () => undefined;
      },
      onCacheGenerationChanged: (callback: () => void) => {
        notifyGenerationChanged = callback;
        return () => undefined;
      },
      entityFilter: entityFilterMock,
    });
    entityFilterMock.mockImplementation(async () => {
      if (currentRevision === '4') {
        revision4Started = true;
        return await revision4Filter;
      }
      const names =
        currentRevision === REVISION_2
          ? ['Network item', 'Realtime item']
          : currentRevision === '6'
            ? ['Latest local item']
            : ['Replacement durable item'];
      return {
        kind: 'reconciled',
        retainedKeys: [],
        revision: currentRevision,
        keys: names.map((_, index) => `GraphqlSoupDocument:item-${index}`),
        optimistic: false,
      };
    });
    readRecordsByKeysMock.mockImplementation(
      async (_host, _selection, keys: string[]) => {
        const names =
          currentRevision === REVISION_2
            ? ['Network item', 'Realtime item']
            : currentRevision === '6'
              ? ['Latest local item']
              : ['Replacement durable item'];
        return {
          revision: currentRevision,
          records: keys.map((recordKey, index) => ({
            recordKey,
            record: {
              id: `item-${index}`,
              type: 'document',
              name: names[index],
            },
          })),
        };
      }
    );

    let dispose!: () => void;
    let query!: ReturnType<typeof createGraphqlSoupItemsQuery>;
    createRoot((rootDispose) => {
      dispose = rootDispose;
      query = createListQuery(
        () => ({ params: {}, body: {} }) as never,
        () => ({ enabled: true })
      );
    });

    fake.executions[0]?.next(
      graphqlSoupPage({
        items: [{ id: 'item-0', type: 'document', name: 'Network item' }],
        next_cursor: null,
      }),
      { source: 'live-network', revision: REVISION_1 }
    );
    expect(query.data()?.entities.map((item) => item.name)).toEqual([
      'Network item',
    ]);

    currentRevision = REVISION_2;
    notifyCacheChanged(REVISION_2);
    await vi.waitFor(() => {
      expect(query.data()?.entities.map((item) => item.name)).toEqual([
        'Network item',
        'Realtime item',
      ]);
    });
    expect(fake.executions).toHaveLength(1);

    fake.executions[0]?.next(
      graphqlSoupPage({
        items: [{ id: 'item-0', type: 'document', name: 'New network item' }],
        next_cursor: null,
      }),
      { source: 'live-network', revision: '3' }
    );
    expect(query.data()?.entities.map((item) => item.name)).toEqual([
      'New network item',
    ]);

    currentRevision = '4';
    notifyCacheChanged('4');
    await vi.waitFor(() => expect(revision4Started).toBe(true));
    const callsBeforePendingChanges = entityFilterMock.mock.calls.length;
    currentRevision = '5';
    notifyCacheChanged('5');
    currentRevision = '6';
    notifyCacheChanged('6');
    await Promise.resolve();
    expect(entityFilterMock).toHaveBeenCalledTimes(callsBeforePendingChanges);
    expect(query.data()?.entities.map((item) => item.name)).toEqual([
      'New network item',
    ]);
    resolveRevision4({
      kind: 'reconciled',
      retainedKeys: [],
      revision: '4',
      keys: ['GraphqlSoupDocument:stale'],
      optimistic: false,
    });
    await vi.waitFor(() => {
      expect(entityFilterMock).toHaveBeenCalledTimes(
        callsBeforePendingChanges + 1
      );
      expect(query.data()?.entities.map((item) => item.name)).toEqual([
        'Latest local item',
      ]);
    });

    currentRevision = REVISION_0;
    notifyGenerationChanged();
    await vi.waitFor(() => {
      expect(query.data()?.entities.map((item) => item.name)).toEqual([
        'Replacement durable item',
      ]);
    });
    expect(fake.executions).toHaveLength(1);
    dispose();
  });

  it('skips local evaluation on cache changes while hidden and catches up once', async () => {
    const fake = makeFakeClient();
    getGraphqlSoupClientMock.mockReturnValue(fake.client);
    let currentRevision = REVISION_1;
    let notifyCacheChanged!: (revision: string) => void;
    let notifyGenerationChanged!: () => void;
    getGraphqlSoupCacheHostMock.mockReturnValue({
      currentRevision: async () => currentRevision,
      onCacheChanged: (callback: (revision: string) => void) => {
        notifyCacheChanged = callback;
        return () => undefined;
      },
      onCacheGenerationChanged: (callback: () => void) => {
        notifyGenerationChanged = callback;
        return () => undefined;
      },
      entityFilter: entityFilterMock,
    });
    entityFilterMock.mockImplementation(async () => ({
      kind: 'reconciled',
      retainedKeys: [],
      revision: currentRevision,
      keys: [],
      optimistic: false,
    }));
    readRecordsByKeysMock.mockImplementation(async () => ({
      revision: currentRevision,
      records: [],
    }));
    const visibility = vi.spyOn(document, 'visibilityState', 'get');
    let dispose!: () => void;
    createRoot((rootDispose) => {
      dispose = rootDispose;
      createListQuery(
        () => ({ params: {}, body: {} }) as never,
        () => ({ enabled: true })
      );
    });
    try {
      fake.executions[0]?.next(
        graphqlSoupPage({
          items: [{ id: 'item-0', type: 'document', name: 'Network item' }],
          next_cursor: null,
        }),
        { source: 'live-network', revision: REVISION_1 }
      );
      await Promise.resolve();
      entityFilterMock.mockClear();

      visibility.mockReturnValue('hidden');
      currentRevision = REVISION_2;
      notifyCacheChanged(REVISION_2);
      currentRevision = '3';
      notifyCacheChanged('3');
      notifyGenerationChanged();
      currentRevision = '4';
      notifyCacheChanged('4');
      await Promise.resolve();
      await Promise.resolve();
      expect(entityFilterMock).not.toHaveBeenCalled();

      visibility.mockReturnValue('visible');
      document.dispatchEvent(new Event('visibilitychange'));
      await vi.waitFor(() => expect(entityFilterMock).toHaveBeenCalledTimes(1));
    } finally {
      dispose();
      visibility.mockRestore();
    }
  });

  it('merges baseline survivors with candidates without resetting server pagination', async () => {
    const fake = makeFakeClient();
    getGraphqlSoupClientMock.mockReturnValue(fake.client);
    let revision = REVISION_1;
    let notify: (revision: string) => void = () => {};
    getGraphqlSoupCacheHostMock.mockReturnValue({
      currentRevision: async () => revision,
      entityFilter: entityFilterMock,
      onCacheChanged: (callback: typeof notify) => {
        notify = callback;
        return () => {};
      },
      onCacheGenerationChanged: () => () => {},
    });
    listInputMock.mockImplementation(({ cursor }) =>
      cursor
        ? { continuation: { cursor } }
        : { initial: { sortMethod: 'UPDATED_AT', limit: 2 } }
    );
    entityFilterMock.mockImplementation(async ({ baseline }) => ({
      kind: 'reconciled',
      revision,
      optimistic: false,
      // 'removed' is a confirmed non-match, 'kept' is unknown. The latter
      // need not materialize from current normalized storage to survive.
      keys: [
        'GraphqlSoupDocument:new',
        ...baseline
          .filter((entry: { key: string }) => !entry.key.endsWith(':removed'))
          .map((entry: { key: string }) => entry.key),
      ],
      retainedKeys: ['GraphqlSoupDocument:kept'],
    }));
    readRecordsByKeysMock.mockImplementation(async () => ({
      revision,
      records: [
        {
          recordKey: 'GraphqlSoupDocument:new',
          record: { id: 'new', name: 'New candidate' },
        },
      ],
    }));
    let dispose!: () => void;
    let query!: ReturnType<typeof createGraphqlSoupItemsQuery>;
    createRoot((stop) => {
      dispose = stop;
      query = createListQuery(
        () => ({ params: {}, body: {} }),
        () => ({ enabled: true })
      );
    });
    try {
      fake.executions[0].next(
        graphqlSoupPage({
          items: [
            { id: 'kept', name: 'Baseline survivor' },
            { id: 'removed', name: 'No longer matches' },
          ],
          next_cursor: 'server-cursor-2',
        })
      );
      revision = REVISION_2;
      notify(revision);
      await vi.waitFor(() =>
        expect(query.data()?.entities.map((item) => item.name)).toEqual([
          'New candidate',
          'Baseline survivor',
        ])
      );
      expect(fake.executions).toHaveLength(1);
      expect(query.hasNextPage()).toBe(true);
      const nextPage = query.fetchNextPage();
      await vi.waitFor(() => expect(fake.executions).toHaveLength(2));
      expect(fake.executions[1].variables).toEqual({
        input: { continuation: { cursor: 'server-cursor-2', expand: true } },
      });
      revision = '3';
      notify(revision);
      fake.executions[1].next(
        graphqlSoupPage({
          items: [{ id: 'page-2', name: 'Second page' }],
          next_cursor: null,
        }),
        { source: 'live-network', revision }
      );
      await nextPage;
      await vi.waitFor(() =>
        expect(query.data()?.entities.map((item) => item.name)).toEqual([
          'New candidate',
          'Baseline survivor',
          'Second page',
        ])
      );
      expect(query.hasNextPage()).toBe(false);
      expect(fake.executions).toHaveLength(2);
      // Once a projection covers page two, resetting the chain must not keep
      // those unloaded rows alive through that projection if reevaluation fails.
      entityFilterMock.mockRejectedValue(new Error('reconciliation failed'));
      const callsBeforeReset = entityFilterMock.mock.calls.length;
      query.resetToInitialPage();
      expect(
        query.data()?.entities.some((item) => item.name === 'Second page')
      ).toBe(false);
      await vi.waitFor(() =>
        expect(entityFilterMock.mock.calls.length).toBeGreaterThan(
          callsBeforeReset
        )
      );
      expect(
        query.data()?.entities.some((item) => item.name === 'Second page')
      ).toBe(false);
      expect(query.hasNextPage()).toBe(true);
    } finally {
      dispose();
    }
  });

  it.each(['error', 'unsupported', 'incomplete'] as const)(
    'shows later server pages while reconciliation is pending and after %s',
    async (outcome) => {
      const fake = makeFakeClient();
      getGraphqlSoupClientMock.mockReturnValue(fake.client);
      let revision = REVISION_1;
      let notify: (revision: string) => void = () => {};
      let release!: () => void;
      const pending = new Promise<void>((resolve) => {
        release = resolve;
      });
      let retries = 0;
      getGraphqlSoupCacheHostMock.mockReturnValue({
        currentRevision: async () => revision,
        entityFilter: entityFilterMock,
        onCacheChanged: (callback: typeof notify) => {
          notify = callback;
          return () => {};
        },
        onCacheGenerationChanged: () => () => {},
      });
      listInputMock.mockImplementation(({ cursor }) =>
        cursor
          ? { continuation: { cursor } }
          : { initial: { sortMethod: 'UPDATED_AT', limit: 2 } }
      );
      entityFilterMock.mockImplementation(async () => {
        if (revision !== REVISION_2) {
          retries += 1;
          await pending;
          if (outcome === 'error') throw new Error('reconciliation failed');
          return { kind: outcome, revision };
        }
        return {
          kind: 'reconciled',
          revision,
          keys: ['GraphqlSoupDocument:new', 'GraphqlSoupDocument:kept'],
          retainedKeys: [],
          optimistic: false,
        };
      });
      readRecordsByKeysMock.mockImplementation(async () => ({
        revision,
        records: [
          {
            recordKey: 'GraphqlSoupDocument:new',
            record: {
              __typename: 'GraphqlSoupDocument',
              id: 'new',
              name: 'New candidate',
            },
          },
        ],
      }));
      let dispose!: () => void;
      let query!: ReturnType<typeof createGraphqlSoupItemsQuery>;
      createRoot((stop) => {
        dispose = stop;
        query = createListQuery(
          () => ({ params: {}, body: {} }),
          () => ({ enabled: true })
        );
      });
      const names = () => query.data()?.entities.map((item) => item.name);
      try {
        fake.executions[0].next(
          graphqlSoupPage({
            items: [
              { id: 'kept', name: 'Baseline survivor' },
              { id: 'removed', name: 'Confirmed non-match' },
            ],
            next_cursor: 'server-cursor-2',
          })
        );
        revision = REVISION_2;
        notify(revision);
        await vi.waitFor(() =>
          expect(names()).toEqual(['New candidate', 'Baseline survivor'])
        );
        const secondPage = query.fetchNextPage();
        await vi.waitFor(() => expect(fake.executions).toHaveLength(2));
        revision = '3';
        notify(revision);
        fake.executions[1].next(
          graphqlSoupPage({
            // The candidate is also returned by pagination: render it only once.
            items: [
              { id: 'new', name: 'New candidate' },
              { id: 'second', name: 'Second page' },
            ],
            next_cursor: 'server-cursor-3',
          }),
          { source: 'live-network', revision }
        );
        await secondPage;
        await vi.waitFor(() => expect(retries).toBeGreaterThan(0));
        expect(names()).toEqual([
          'New candidate',
          'Baseline survivor',
          'Second page',
        ]);
        expect(query.isLoading()).toBe(false);
        expect(query.isPlaceholderData()).toBe(false);
        release();
        await vi.waitFor(() =>
          expect(entityFilterMock).toHaveBeenLastCalledWith(
            expect.objectContaining({
              baseline: expect.arrayContaining([
                expect.objectContaining({ key: 'GraphqlSoupDocument:second' }),
              ]),
            })
          )
        );
        expect(names()).toEqual([
          'New candidate',
          'Baseline survivor',
          'Second page',
        ]);
        // A second load-more must not rely on local evaluation recovering.
        const thirdPage = query.fetchNextPage();
        await vi.waitFor(() => expect(fake.executions).toHaveLength(3));
        expect(fake.executions[2].variables).toEqual({
          input: { continuation: { cursor: 'server-cursor-3', expand: true } },
        });
        revision = '4';
        notify(revision);
        fake.executions[2].next(
          graphqlSoupPage({
            items: [{ id: 'third', name: 'Third page' }],
            next_cursor: null,
          }),
          { source: 'live-network', revision }
        );
        await thirdPage;
        expect(names()).toEqual([
          'New candidate',
          'Baseline survivor',
          'Second page',
          'Third page',
        ]);
        expect(query.hasNextPage()).toBe(false);
      } finally {
        release();
        dispose();
      }
    }
  );

  it('never supplies another filter or cache generation as baseline evidence', async () => {
    const fake = makeFakeClient();
    getGraphqlSoupClientMock.mockReturnValue(fake.client);
    let revision = REVISION_1;
    let notifyGeneration: () => void = () => {};
    getGraphqlSoupCacheHostMock.mockReturnValue({
      currentRevision: async () => revision,
      entityFilter: entityFilterMock,
      onCacheChanged: () => () => {},
      onCacheGenerationChanged: (callback: () => void) => {
        notifyGeneration = callback;
        return () => {};
      },
    });
    const [scope, setScope] = createSignal('one');
    listInputMock.mockImplementation(({ body }) => ({
      initial: { sortMethod: 'UPDATED_AT', filters: body, limit: 100 },
    }));
    entityFilterMock.mockImplementation(async () => ({
      kind: 'reconciled',
      revision,
      keys: [],
      retainedKeys: [],
      optimistic: false,
    }));
    readRecordsByKeysMock.mockImplementation(async () => ({
      revision,
      records: [],
    }));
    let dispose!: () => void;
    let query!: ReturnType<typeof createGraphqlSoupItemsQuery>;
    createRoot((stop) => {
      dispose = stop;
      query = createListQuery(
        () => ({ params: {}, body: { scope: scope() } }) as never,
        () => ({ enabled: true })
      );
    });
    try {
      fake.executions[0].next(
        graphqlSoupPage({
          items: [{ id: 'old', name: 'Old filter' }],
          next_cursor: null,
        })
      );
      setScope('two');
      await vi.waitFor(() => expect(fake.executions).toHaveLength(2));
      await vi.waitFor(() =>
        expect(entityFilterMock).toHaveBeenCalledWith(
          expect.objectContaining({ filters: { scope: 'two' }, baseline: [] })
        )
      );
      expect(query.data()?.entities.some((item) => item.id === 'old')).not.toBe(
        true
      );
      fake.executions[1].next(
        graphqlSoupPage({
          items: [{ id: 'new', name: 'New filter' }],
          next_cursor: null,
        })
      );
      revision = REVISION_0;
      notifyGeneration();
      await vi.waitFor(() =>
        expect(entityFilterMock).toHaveBeenLastCalledWith(
          expect.objectContaining({ baseline: [] })
        )
      );
      await vi.waitFor(() => expect(query.data()?.entities).toEqual([]));
    } finally {
      dispose();
    }
  });

  it.each(['unsupported', 'incomplete'])(
    'retains the network baseline when reconciliation is %s',
    async (kind) => {
      const fake = makeFakeClient();
      getGraphqlSoupClientMock.mockReturnValue(fake.client);
      let revision = REVISION_1;
      let notify: (revision: string) => void = () => {};
      getGraphqlSoupCacheHostMock.mockReturnValue({
        currentRevision: async () => revision,
        entityFilter: entityFilterMock,
        onCacheChanged: (callback: typeof notify) => {
          notify = callback;
          return () => {};
        },
        onCacheGenerationChanged: () => () => {},
      });
      entityFilterMock.mockImplementation(async () => ({ kind, revision }));
      let dispose!: () => void;
      let query!: ReturnType<typeof createGraphqlSoupItemsQuery>;
      createRoot((stop) => {
        dispose = stop;
        query = createListQuery(
          () => ({ params: {}, body: {} }),
          () => ({ enabled: true })
        );
      });
      try {
        fake.executions[0].next(
          graphqlSoupPage({
            items: [{ id: 'server', name: 'Server row' }],
            next_cursor: null,
          })
        );
        revision = REVISION_2;
        notify(revision);
        await vi.waitFor(() => expect(entityFilterMock).toHaveBeenCalled());
        expect(query.data()?.entities.map((item) => item.name)).toEqual([
          'Server row',
        ]);
      } finally {
        dispose();
      }
    }
  );

  it('batches large overlays and rejects mixed-revision materialization', async () => {
    const fake = makeFakeClient();
    getGraphqlSoupClientMock.mockReturnValue(fake.client);
    getGraphqlSoupCacheHostMock.mockReturnValue({
      currentRevision: async () => REVISION_2,
      entityFilter: entityFilterMock,
      onCacheChanged: () => () => {},
      onCacheGenerationChanged: () => () => {},
    });
    const keys = Array.from(
      { length: 501 },
      (_, i) => `GraphqlSoupDocument:${i}`
    );
    entityFilterMock.mockResolvedValue({
      kind: 'reconciled',
      revision: REVISION_2,
      keys,
      retainedKeys: [],
      optimistic: false,
    });
    let reads = 0;
    readRecordsByKeysMock.mockImplementation(
      async (_host, _selection, chunk: string[]) => ({
        revision: reads++ === 0 ? REVISION_1 : REVISION_2,
        records: chunk.map((recordKey) => ({
          recordKey,
          record: { id: recordKey, name: recordKey },
        })),
      })
    );
    let dispose!: () => void;
    let query!: ReturnType<typeof createGraphqlSoupItemsQuery>;
    createRoot((stop) => {
      dispose = stop;
      query = createListQuery(
        () => ({ params: {}, body: {} }),
        () => ({ enabled: true })
      );
    });
    try {
      await vi.waitFor(() => expect(query.data()?.entities).toHaveLength(501));
      expect(entityFilterMock).toHaveBeenCalledTimes(2);
      expect(
        readRecordsByKeysMock.mock.calls.map((call) => call[2].length)
      ).toEqual([500, 1, 500, 1]);
    } finally {
      dispose();
    }
  });

  it.each(['pending', 'empty', 'older rows'] as const)(
    'keeps the last local display while recomputing against a %s server page',
    async (serverPage) => {
      const fake = makeFakeClient();
      getGraphqlSoupClientMock.mockReturnValue(fake.client);
      let revision = REVISION_1;
      let notify: (revision: string) => void = () => {};
      let release!: (result: unknown) => void;
      const pending = new Promise((resolve) => {
        release = resolve;
      });
      let recomputing = false;
      getGraphqlSoupCacheHostMock.mockReturnValue({
        currentRevision: async () => revision,
        entityFilter: entityFilterMock,
        onCacheChanged: (callback: typeof notify) => {
          notify = callback;
          return () => {};
        },
        onCacheGenerationChanged: () => () => {},
      });
      const result = () => ({
        kind: 'reconciled',
        revision,
        keys: ['GraphqlSoupDocument:local'],
        retainedKeys: [],
        optimistic: false,
      });
      entityFilterMock.mockImplementation(async () => {
        if (revision === '3') {
          recomputing = true;
          return pending;
        }
        return result();
      });
      readRecordsByKeysMock.mockImplementation(async () => ({
        revision,
        records: [
          {
            recordKey: 'GraphqlSoupDocument:local',
            record: {
              id: 'local',
              name: revision === '3' ? 'Updated local row' : 'Local row',
            },
          },
        ],
      }));
      let dispose!: () => void;
      let query!: ReturnType<typeof createGraphqlSoupItemsQuery>;
      const displays: Array<{
        names: string[] | undefined;
        loading: boolean;
        placeholder: boolean;
      }> = [];
      createRoot((stop) => {
        dispose = stop;
        query = createListQuery(
          () => ({ params: {}, body: {} }),
          () => ({ enabled: true })
        );
        createComputed(() =>
          displays.push({
            names: query.data()?.entities.map((item) => item.name),
            loading: query.isLoading(),
            placeholder: query.isPlaceholderData(),
          })
        );
      });
      try {
        if (serverPage !== 'pending') {
          fake.executions[0].next(
            graphqlSoupPage({
              items:
                serverPage === 'empty'
                  ? []
                  : [{ id: 'server', name: 'Old server row' }],
              next_cursor: null,
            })
          );
        }
        revision = REVISION_2;
        notify(revision);
        await vi.waitFor(() =>
          expect(query.data()?.entities[0]?.name).toBe('Local row')
        );
        const previousDisplay = query.data();
        displays.length = 0;
        revision = '3';
        notify(revision);
        await vi.waitFor(() => expect(recomputing).toBe(true));
        expect(query.data()).toBe(previousDisplay);
        expect(query.isLoading()).toBe(false);
        expect(query.isPlaceholderData()).toBe(false);
        // The outstanding initial network request still has normal fetching
        // semantics; recomputation does not turn retained rows into loading.
        expect(query.isFetching()).toBe(serverPage === 'pending');
        release(result());
        await vi.waitFor(() =>
          expect(query.data()?.entities[0]?.name).toBe('Updated local row')
        );
        expect(
          displays.every(
            (display) =>
              !display.loading &&
              !display.placeholder &&
              (display.names?.[0] === 'Local row' ||
                display.names?.[0] === 'Updated local row')
          )
        ).toBe(true);
        // A failed local retry also keeps the display, not an older baseline.
        entityFilterMock.mockRejectedValue(
          new Error('temporary cache failure')
        );
        const calls = entityFilterMock.mock.calls.length;
        revision = '4';
        notify(revision);
        await vi.waitFor(() =>
          expect(entityFilterMock.mock.calls.length).toBeGreaterThan(calls)
        );
        expect(query.data()?.entities[0]?.name).toBe('Updated local row');
        expect(query.isLoading()).toBe(false);
        fake.executions[0].next(
          graphqlSoupPage({
            items: [{ id: 'fresh', name: 'Fresh server row' }],
            next_cursor: null,
          }),
          { source: 'live-network', revision: '4' }
        );
        expect(query.data()?.entities[0]?.name).toBe('Fresh server row');
      } finally {
        dispose();
      }
    }
  );

  it.each(['query', 'generation'] as const)(
    'never retains the local display across a %s change',
    async (change) => {
      const fake = makeFakeClient();
      getGraphqlSoupClientMock.mockReturnValue(fake.client);
      let revision = REVISION_1;
      let notifyGeneration: () => void = () => {};
      getGraphqlSoupCacheHostMock.mockReturnValue({
        currentRevision: async () => revision,
        entityFilter: entityFilterMock,
        onCacheChanged: () => () => {},
        onCacheGenerationChanged: (callback: () => void) => {
          notifyGeneration = callback;
          return () => {};
        },
      });
      const [scope, setScope] = createSignal('one');
      listInputMock.mockImplementation(({ body }) => ({
        initial: { sortMethod: 'UPDATED_AT', filters: body, limit: 100 },
      }));
      entityFilterMock.mockResolvedValue({
        kind: 'reconciled',
        revision,
        keys: ['GraphqlSoupDocument:old'],
        retainedKeys: [],
        optimistic: false,
      });
      readRecordsByKeysMock.mockResolvedValue({
        revision,
        records: [
          {
            recordKey: 'GraphqlSoupDocument:old',
            record: { id: 'old', name: 'Previous local result' },
          },
        ],
      });
      let dispose!: () => void;
      let query!: ReturnType<typeof createGraphqlSoupItemsQuery>;
      createRoot((stop) => {
        dispose = stop;
        query = createListQuery(
          () => ({ params: {}, body: { scope: scope() } }) as never,
          () => ({ enabled: true })
        );
      });
      try {
        await vi.waitFor(() =>
          expect(query.data()?.entities[0]?.name).toBe('Previous local result')
        );
        entityFilterMock.mockImplementation(() => new Promise(() => {}));
        if (change === 'query') setScope('two');
        else {
          revision = REVISION_0;
          notifyGeneration();
        }
        expect(
          query.data()?.entities.some((item) => item.id === 'old')
        ).not.toBe(true);
        expect(query.isLoading()).toBe(true);
        expect(query.isPlaceholderData()).toBe(false);
      } finally {
        dispose();
      }
    }
  );

  it('retains identical page projections across cache re-executions', () => {
    const firstPage = {
      items: [{ id: 'task-1', type: 'document', name: 'Task' }],
      next_cursor: null,
    };
    const fake = makeFakeClient();
    getGraphqlSoupClientMock.mockReturnValue(fake.client);

    createRoot((dispose) => {
      const query = createListQuery(
        () => ({ params: {}, body: {} }) as never,
        () => ({ enabled: true })
      );

      expect(fake.executions).toHaveLength(1);
      fake.executions[0]?.next(graphqlSoupPage(firstPage));
      expect(graphqlSoupEntityMock).toHaveBeenCalledTimes(1);

      const initial = query.data();
      const initialEntity = initial?.entities[0];
      expect(initialEntity).toMatchObject(firstPage.items[0]);

      fake.executions[0]?.next(graphqlSoupPage(structuredClone(firstPage)));
      expect(query.data()).toBe(initial);
      expect(query.data()?.entities[0]).toBe(initialEntity);

      fake.executions[0]?.next(
        graphqlSoupPage({
          ...firstPage,
          items: [{ ...firstPage.items[0], name: 'Updated task' }],
        })
      );
      expect(query.data()?.entities[0]).toBe(initialEntity);
      expect(query.data()?.entities[0]?.name).toBe('Updated task');

      dispose();
    });
  });

  it.each([
    { host: 'without row shapes', shaped: false },
    { host: 'that shapes rows', shaped: true },
  ])(
    'projects channel-list rows from a host $host without Solid store nodes and updates on patches',
    async ({ shaped }) => {
      const fake = makeFakeClient();
      getGraphqlSoupClientMock.mockReturnValue(fake.client);
      const changes = new Set<(revision: string) => void>();
      const rawParticipants = Array.from({ length: 10 }, (_, index) => ({
        userId: `user-${index}`,
        role: 'MEMBER',
      }));
      // The selected record, or the row a shaping host sends for it.
      const rawRecord = shaped
        ? {
            __typename: 'GraphqlSoupChannel' as const,
            id: 'chan-1',
            name: 'Before',
            channelType: 'public',
            ownerId: 'user-0',
            createdAt: '2026-01-01T00:00:00Z',
            updatedAt: '2026-01-01T00:00:00Z',
            participantIds: rawParticipants.map((p) => p.userId),
            isParticipant: true,
            frecencyScore: 0,
          }
        : {
            __typename: 'GraphqlSoupChannel' as const,
            id: 'chan-1',
            channelName: 'Before',
            channelType: 'PUBLIC',
            ownerId: 'user-0',
            createdAt: '2026-01-01T00:00:00Z',
            updatedAt: '2026-01-01T00:00:00Z',
            participants: rawParticipants,
          };
      const requests: unknown[] = [];
      let callCount = 0;
      entityFilterMock.mockImplementation(async (args) => {
        if (args.liveQuery?.release) return { kind: 'unsupported' };
        callCount += 1;
        requests.push(args.liveQuery?.row);
        if (callCount === 1) {
          return {
            kind: 'live-query',
            revision: parseCacheRevision(REVISION_1),
            reset: true,
            keys: ['GraphqlSoupChannel:chan-1'],
            upserts: [
              { recordKey: 'GraphqlSoupChannel:chan-1', record: rawRecord },
            ],
            patches: [],
            removed: [],
            retainedKeys: [],
            optimistic: false,
            ...(args.liveQuery?.row ? { row: args.liveQuery.row } : {}),
          };
        }
        return {
          kind: 'live-query',
          revision: parseCacheRevision(REVISION_2),
          reset: false,
          upserts: [],
          patches: [
            {
              recordKey: 'GraphqlSoupChannel:chan-1',
              fields: [
                { path: [shaped ? 'name' : 'channelName'], value: 'After' },
              ],
              identity: { mutationUuid: null, pending: false },
            },
          ],
          removed: [],
          retainedKeys: [],
          optimistic: false,
          ...(args.liveQuery?.row ? { row: args.liveQuery.row } : {}),
        };
      });
      getGraphqlSoupCacheHostMock.mockReturnValue({
        liveQueries: true,
        ...(shaped ? { liveQueryRows: true } : {}),
        currentRevision: async () => REVISION_1,
        entityFilter: entityFilterMock,
        onCacheChanged: (callback: (revision: string) => void) => {
          changes.add(callback);
          return () => changes.delete(callback);
        },
        onCacheGenerationChanged: () => () => {},
      });
      const ready = deferred<void>();
      const patched = deferred<void>();
      const { query, dispose } = createRoot((dispose) => {
        const query = createListQuery(
          () => ({ sort: 'updated_at' }) as never,
          () => ({
            enabled: true,
            projection: 'channel-list',
            cacheFirstEntities: [{ entityType: 'CHANNEL', entityId: 'chan-1' }],
          })
        );
        createComputed(() => {
          if (query.cacheStatus?.() === 'ready') ready.resolve();
          if (query.data()?.entities[0]?.name === 'After') patched.resolve();
        });
        return { query, dispose };
      });
      try {
        await ready.promise;
        expect(query.data()?.entities[0]?.name).toBe('Before');
        expect(query.data()?.entitiesById).toBeUndefined();
        // Walking `participants` during projection must not allocate Solid store
        // proxy/signal symbols on nested array elements.
        expect(Object.getOwnPropertySymbols(rawParticipants[0])).toEqual([]);

        for (const changed of changes) changed(REVISION_2);
        await patched.promise;
        expect(query.data()?.entities[0]?.name).toBe('After');
        expect(Object.getOwnPropertySymbols(rawParticipants[0])).toEqual([]);
        expect(query.data()?.entities[0]).toMatchObject({
          type: 'channel',
          id: 'chan-1',
          participantIds: rawParticipants.map((p) => p.userId),
        });
        // Only a host that shapes rows is asked for them.
        expect(requests).toEqual(
          shaped ? ['channel-list', 'channel-list'] : [undefined, undefined]
        );
        // The row is never a Solid store proxy, so readers compare it by identity.
        expect(Object.getOwnPropertySymbols(query.data()!.entities[0])).toEqual(
          []
        );
      } finally {
        dispose();
      }
    }
  );

  it('fences a same-host cache generation reset while disabled and resyncs revision on re-enable', async () => {
    const fake = makeFakeClient();
    getGraphqlSoupClientMock.mockReturnValue(fake.client);
    let currentRev = '5';
    let onGeneration: (() => void) | undefined;
    let currentRevCalls = 0;
    const revSynced = deferred<void>();
    getGraphqlSoupCacheHostMock.mockReturnValue({
      liveQueries: false,
      currentRevision: async () => {
        currentRevCalls += 1;
        if (currentRevCalls >= 2) revSynced.resolve();
        return currentRev;
      },
      entityFilter: vi.fn(async () => ({
        kind: 'reconciled',
        revision: parseCacheRevision(currentRev),
        keys: [],
        retainedKeys: [],
        optimistic: false,
      })),
      onCacheChanged: () => () => {},
      onCacheGenerationChanged: (cb: () => void) => {
        onGeneration = cb;
        return () => {
          onGeneration = undefined;
        };
      },
    });
    const [enabled, setEnabled] = createSignal(true);
    const { source, dispose } = createRoot((dispose) => ({
      dispose,
      source: createSoupLiveQuery(
        () => ({ sortMethod: 'UPDATED_AT', limit: 20 }),
        () => ({ enabled: enabled() })
      ),
    }));
    try {
      fake.executions[0].next(
        graphqlSoupPage({ items: [{ id: 'before-reset' }], next_cursor: null }),
        { source: 'live-network', revision: '5' }
      );
      expect(source.hasPageData()).toBe(true);
      const scopeBefore = source.queryScope();

      setEnabled(false);
      // A same-host generation reset arrives while disabled.
      currentRev = '0';
      onGeneration?.();
      expect(source.hasPageData()).toBe(false);
      expect(source.queryScope()).not.toBe(scopeBefore);

      setEnabled(true);
      await revSynced.promise;
      expect(currentRevCalls).toBe(2);
    } finally {
      dispose();
    }
  });

  it('ignores out-of-order currentRevision reads after disable and re-enable', async () => {
    const fake = makeFakeClient();
    getGraphqlSoupClientMock.mockReturnValue(fake.client);
    const staleRead = deferred<string>();
    const freshRead = deferred<string>();
    const entityFilter = vi.fn(async () => ({
      kind: 'reconciled' as const,
      revision: parseCacheRevision('5'),
      keys: [],
      retainedKeys: [],
      optimistic: false,
    }));
    const currentRevision = vi
      .fn<() => Promise<string>>()
      .mockImplementationOnce(() => staleRead.promise)
      .mockImplementationOnce(() => freshRead.promise);
    getGraphqlSoupCacheHostMock.mockReturnValue({
      liveQueries: false,
      currentRevision,
      entityFilter,
      onCacheChanged: () => () => {},
      onCacheGenerationChanged: () => () => {},
    });
    const [enabled, setEnabled] = createSignal(true);
    const { dispose } = createRoot((dispose) => ({
      dispose,
      source: createSoupLiveQuery(
        () => ({ sortMethod: 'UPDATED_AT', limit: 20 }),
        () => ({ enabled: enabled() })
      ),
    }));
    try {
      expect(currentRevision).toHaveBeenCalledTimes(1);
      // Disable and re-enable before the initial currentRevision read settles.
      setEnabled(false);
      setEnabled(true);
      expect(currentRevision).toHaveBeenCalledTimes(2);

      // Network page arrives at revision 5 and the newer read resolves first.
      fake.executions[1].next(
        graphqlSoupPage({ items: [{ id: 'fresh' }], next_cursor: null }),
        { source: 'live-network', revision: '5' }
      );
      freshRead.resolve('5');
      await Promise.resolve();
      await Promise.resolve();
      expect(entityFilter).not.toHaveBeenCalled();

      // The earlier slow read settles with revision 1 and must not rewind the
      // current revision behind the authoritative network revision.
      staleRead.resolve('1');
      await Promise.resolve();
      await Promise.resolve();
      expect(entityFilter).not.toHaveBeenCalled();
    } finally {
      dispose();
    }
  });
});

describe('email trash holds', () => {
  const THREAD_ONE = 'GraphqlSoupEmailThread:one';
  function fixture() {
    queryClient.clear();
    vi.clearAllMocks();
    graphqlSoupEntityMock.mockImplementation((record) => record);
    graphqlSoupRecordListedMock.mockImplementation(() => true);
    getGraphqlSoupCacheHostMock.mockReturnValue(undefined);
    const fake = makeFakeClient();
    getGraphqlSoupClientMock.mockReturnValue(fake.client);
    let settle: (settlement: MutationSettlement) => void = () => {};
    getGraphqlCacheHostMock.mockReturnValue({
      onMutationSettled: (callback: typeof settle) => {
        settle = callback;
        return () => {};
      },
      onCacheGenerationChanged: () => () => {},
    });
    const root = createRoot((dispose) => ({
      dispose,
      source: createSoupLiveQuery(() => ({
        emailView: 'INBOX',
        sortMethod: 'UPDATED_AT',
        limit: 20,
      })),
    }));
    const page = (...ids: string[]) =>
      graphqlSoupPage({
        items: ids.map((id) => ({ __typename: 'GraphqlSoupEmailThread', id })),
        next_cursor: null,
      });
    return {
      ...root,
      ids: () => root.source.data()?.map((record) => record.id),
      /** Start an inbox read now; it lands with these rows when answered. */
      startRead: () => {
        const refresh = root.source.refresh();
        const execution = fake.executions.at(-1)!;
        return async (...ids: string[]) => {
          execution.next(page(...ids), { source: 'live-network' });
          await refresh;
        };
      },
      first: (...ids: string[]) =>
        fake.executions[0].next(page(...ids), { source: 'live-network' }),
      committed: (uuid: string) =>
        settle({
          mutationUuid: uuid,
          transactionId: uuid,
          status: 'committed',
        }),
      failed: (uuid: string) =>
        settle({
          mutationUuid: uuid,
          transactionId: uuid,
          status: 'permanently-failed',
          error: 'refused',
        }),
    };
  }

  /** A Trash the queue took, as transaction `uuid`. */
  const queuedWrite = (uuid: string) => {
    const write = emailFolderWrite(uuid);
    write.enqueued(uuid);
    return write;
  };

  afterEach(() => {
    vi.useRealTimers();
  });

  it('keeps trashed threads hidden from inbox reads that land after the Trash commits', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout'] });
    const f = fixture();
    try {
      f.first('one', 'two');
      await vi.waitFor(() => expect(f.ids()).toEqual(['one', 'two']));
      holdEmailTrash(queuedWrite('bulk-trash'), ['one']);
      expect(f.ids()).toEqual(['two']);

      // A revalidation issued before the write committed answers after it.
      const beforeCommit = f.startRead();
      f.committed('bulk-trash');
      await beforeCommit('one', 'two');
      expect(f.ids()).toEqual(['two']);
      // So does a read a replica behind the write answers.
      await f.startRead()('one', 'two');
      expect(f.ids()).toEqual(['two']);
      expect(pendingEmailTrashKeys().has(THREAD_ONE)).toBe(true);

      await f.startRead()('two');
      vi.advanceTimersByTime(EMAIL_TRASH_HOLD_MS);
      expect(pendingEmailTrashKeys().size).toBe(0);
      expect(f.ids()).toEqual(['two']);
    } finally {
      f.dispose();
    }
  });

  it('shows a thread again at once when the Trash fails, is refused or is undone', async () => {
    const f = fixture();
    try {
      f.first('one', 'two');
      await vi.waitFor(() => expect(f.ids()).toEqual(['one', 'two']));
      holdEmailTrash(queuedWrite('failed'), ['one']);
      expect(f.ids()).toEqual(['two']);
      f.failed('failed');
      expect(f.ids()).toEqual(['one', 'two']);

      // The host settles the whole batch; the answer refuses one thread.
      const hold = holdEmailTrash(queuedWrite('partial'), ['one', 'two']);
      expect(f.ids()).toEqual([]);
      f.committed('partial');
      hold.settle(['one']);
      expect(f.ids()).toEqual(['two']);

      emailTrashHoldsOf(['one'])(['one']);
      expect(f.ids()).toEqual(['one', 'two']);
      expect(pendingEmailTrashKeys().size).toBe(0);
    } finally {
      f.dispose();
    }
  });

  it('shows a thread the server refused in a replayed Trash as soon as the answer arrives', async () => {
    const f = fixture();
    try {
      f.first('one', 'two');
      await vi.waitFor(() => expect(f.ids()).toEqual(['one', 'two']));
      holdEmailTrash(queuedWrite('queued'), ['one', 'two']);
      // A replay settles the whole write, then its answer accepts one thread.
      f.committed('queued');
      expect(f.ids()).toEqual([]);
      publishEmailTrashAcknowledgement({
        mutationUuid: 'queued',
        threadIds: ['one'],
      });
      expect(f.ids()).toEqual(['two']);
      expect(pendingEmailTrashKeys()).toEqual(new Set([THREAD_ONE]));
    } finally {
      emailTrashHoldsOf(['one'])(['one']);
      f.dispose();
    }
  });
});

describe('email restore holds', () => {
  type Hold = 'none' | 'other thread' | 'restored thread';
  const threadKey = (id: string) => `GraphqlSoupEmailThread:${id}`;

  function fixture(
    onExecute?: (execution: FakeExecution) => void,
    hooks?: Parameters<typeof createSoupLiveQuery>[2]
  ) {
    queryClient.clear();
    vi.clearAllMocks();
    graphqlSoupEntityMock.mockImplementation((record) => record);
    graphqlSoupRecordListedMock.mockImplementation(() => true);
    const fake = makeFakeClient(onExecute);
    getGraphqlSoupClientMock.mockReturnValue(fake.client);
    getGraphqlCacheHostMock.mockReturnValue({
      onMutationSettled: () => () => {},
      onCacheGenerationChanged: () => () => {},
    });
    let revision = REVISION_0;
    let cached: string[] = [];
    let notify: (revision: string) => void = () => {};
    getGraphqlSoupCacheHostMock.mockReturnValue({
      currentRevision: async () => revision,
      entityFilter: entityFilterMock,
      onCacheChanged: (callback: typeof notify) => {
        notify = callback;
        return () => {};
      },
      onCacheGenerationChanged: () => () => {},
    });
    entityFilterMock.mockImplementation(async () => ({
      kind: 'mail-page',
      revision,
      keys: cached.map(threadKey),
      retainedKeys: [],
      sortTimestamps: cached.map(() => '2026-01-01T00:00:00Z'),
      nextCursor: null,
      optimistic: false,
    }));
    readRecordsByKeysMock.mockImplementation(
      async (_host, _selection, keys: string[]) => ({
        revision,
        records: keys.map((recordKey) => ({
          recordKey,
          record: {
            __typename: 'GraphqlSoupEmailThread',
            id: recordKey.split(':')[1],
            inboxVisible: true,
            isSignal: false,
            mailAllPreview: {
              id: `${recordKey}-preview`,
              subject: recordKey,
              snippet: 'canonical',
              isDraft: false,
              senderEmail: null,
              senderName: null,
              senderPhotoUrl: null,
            },
            mailDraftPreview: null,
            mailSentPreview: null,
          },
        })),
      })
    );
    const root = createRoot((dispose) => ({
      dispose,
      source: createSoupLiveQuery(
        () => ({
          emailView: 'INBOX',
          sortMethod: 'UPDATED_AT',
          limit: 20,
        }),
        undefined,
        hooks
      ),
    }));
    let execution = fake.executions[0];
    return {
      ...root,
      ids: () => root.source.data()?.map((record) => record.id),
      /** Move the cache while its next evaluation is deliberately blocked. */
      push: (next: string, ...ids: string[]) => {
        cached = ids;
        revision = next;
        notify(next);
      },
      /** The cache moves to `next`; its evaluation of the inbox lists `ids`. */
      cache: async (next: string, ...ids: string[]) => {
        cached = ids;
        revision = next;
        notify(next);
        await localRowsPublishedAt(next);
      },
      /** Start an inbox read now. */
      read: () => {
        fireAndForget(root.source.refresh(), 'test');
        execution = fake.executions.at(-1)!;
      },
      /** The read lands listing `ids`; its cache write ends with `write`. */
      serve: (
        ids: string[],
        write?: Promise<string | undefined>,
        nextCursor: string | null = null
      ) =>
        execution.next(
          graphqlSoupPage({
            items: ids.map((id) => ({
              __typename: 'GraphqlSoupEmailThread',
              id,
              inboxVisible: true,
            })),
            next_cursor: nextCursor,
          }),
          write
            ? { source: 'live-network', persistence: write }
            : { source: 'live-network', revision }
        ),
    };
  }

  it('can mount before the Mail request is available', () => {
    queryClient.clear();
    vi.clearAllMocks();
    const fake = makeFakeClient();
    getGraphqlSoupClientMock.mockReturnValue(fake.client);
    getGraphqlSoupCacheHostMock.mockReturnValue(undefined);
    const root = createRoot((dispose) => {
      const [enabled, setEnabled] = createSignal(false);
      const source = createSoupLiveQuery(() =>
        enabled() ? { emailView: 'INBOX', sortMethod: 'UPDATED_AT' } : undefined
      );
      return { dispose, source, setEnabled };
    });
    try {
      expect(root.source.data()).toBeUndefined();
      expect(fake.executions).toHaveLength(0);
      root.setEnabled(true);
      fake.executions[0].next(
        graphqlSoupPage({
          items: [{ __typename: 'GraphqlSoupEmailThread', id: 'one' }],
          next_cursor: null,
        })
      );
      expect(root.source.data()?.map((record) => record.id)).toEqual(['one']);
    } finally {
      root.dispose();
    }
  });

  /** A restore the cache queued, or with `unqueued` one an Undo started
   * before it could queue it. */
  function hold(kind: Hold, { unqueued = false } = {}) {
    if (kind === 'none') return { release: () => {} };
    const write = emailFolderWrite();
    if (!unqueued) write.enqueued('restore');
    return holdEmailRestore(write, [
      kind === 'restored thread' ? 'one' : 'three',
    ]);
  }

  /** Undo brought 'one' back; a server page read between the Trash and the
   * restore leaves it out. What the list shows while that page's cache write
   * is pending, after it, and after the next evaluation of the inbox. */
  async function staleServerPage(kind: Hold) {
    const f = fixture();
    const restore = hold(kind);
    try {
      f.serve(['one', 'two']);
      await f.cache('2', 'one', 'two');
      expect(f.ids()).toEqual(['one', 'two']);
      const write = deferred<string | undefined>();
      f.read();
      f.serve(['two'], write.promise);
      const pending = f.ids();
      write.resolve('3');
      await Promise.resolve();
      const written = f.ids();
      await f.cache('4', 'one', 'two');
      return [pending, written, f.ids()];
    } finally {
      restore.release();
      f.dispose();
    }
  }

  /** A server page lists the restored 'one' before the cache's evaluation
   * does; the cache then answers an evaluation made before the restore
   * committed. What the list shows from that page, after the old evaluation,
   * and after the next one. */
  async function staleEvaluation(kind: Hold) {
    const f = fixture();
    const restore = hold(kind);
    try {
      f.serve(['two']);
      await f.cache('2', 'two');
      expect(f.ids()).toEqual(['two']);
      const write = deferred<string | undefined>();
      f.read();
      f.serve(['one', 'two'], write.promise);
      const page = f.ids();
      write.resolve('3');
      await f.cache('4', 'two');
      const old = f.ids();
      await f.cache('5', 'one', 'two');
      return [page, old, f.ids()];
    } finally {
      restore.release();
      f.dispose();
    }
  }

  it('leaves a list with no restored thread in it as it was', async () => {
    const lost = [['two'], ['two'], ['one', 'two']];
    expect(await staleServerPage('none')).toEqual(lost);
    expect(await staleServerPage('other thread')).toEqual(lost);
    const late = [['one', 'two'], ['two'], ['one', 'two']];
    expect(await staleEvaluation('none')).toEqual(late);
    expect(await staleEvaluation('other thread')).toEqual(late);
  });

  it('does not claim cache maintenance while the displayed server page is unpersisted', async () => {
    const f = fixture();
    const write = deferred<string | undefined>();
    try {
      f.serve(['one', 'two']);
      await f.cache('2', 'one', 'two');
      expect(f.source.cacheMaintained()).toBe(true);
      f.read();
      f.serve(['one', 'two'], write.promise);
      expect(f.source.cacheMaintained()).toBe(false);
      write.resolve('3');
      await f.cache('4', 'one', 'two');
      expect(f.source.cacheMaintained()).toBe(true);
    } finally {
      write.resolve('3');
      f.dispose();
    }
  });

  it.each(['filter', 'records'] as const)(
    'keeps restore provenance when the hold releases during the %s read',
    async (stage) => {
      const f = fixture();
      f.serve(['one', 'two']);
      await f.cache('2', 'two');
      const restore = hold('restored thread');
      const read = deferred<void>();
      const started = deferred<void>();
      const nextEvaluation = deferred<void>();
      const evaluate = entityFilterMock.getMockImplementation()!;
      const select = readRecordsByKeysMock.getMockImplementation()!;
      entityFilterMock.mockImplementation(async (...args) => {
        if (stage === 'filter') {
          started.resolve();
          await read.promise;
        }
        return evaluate(...args);
      });
      readRecordsByKeysMock.mockImplementation(async (...args) => {
        if (stage === 'records') {
          started.resolve();
          await read.promise;
        }
        return select(...args);
      });
      try {
        f.push('3', 'one', 'two');
        await started.promise;
        restore.release();
        read.resolve();
        await localRowsPublishedAt('3');
        expect(f.ids()).toEqual(['one', 'two']);
        entityFilterMock.mockImplementation(async (...args) => {
          await nextEvaluation.promise;
          return evaluate(...args);
        });
        const write = deferred<string | undefined>();
        f.read();
        f.serve(['two'], write.promise);
        expect(f.ids()).toEqual(['one', 'two']);
        f.push('4', 'two');
        write.resolve('3');
        nextEvaluation.resolve();
        await localRowsPublishedAt('4');
        expect(f.ids()).toEqual(['two']);
      } finally {
        read.resolve();
        nextEvaluation.resolve();
        restore.release();
        f.dispose();
      }
    }
  );

  it.each([false, true])(
    'keeps local and carried restores on a legacy host without retained keys (returned=%s)',
    async (returned) => {
      const f = fixture();
      const first = hold('restored thread');
      const second = hold('other thread');
      const evaluation = deferred<void>();
      const started = deferred<void>();
      try {
        f.serve(['two']);
        await f.cache('2', 'one', 'two');
        const evaluate = entityFilterMock.getMockImplementation()!;
        entityFilterMock.mockImplementation(async () => {
          started.resolve();
          await evaluation.promise;
          const { retainedKeys: _retained, ...result } = await evaluate();
          return result;
        });
        const write = deferred<string | undefined>();
        f.read();
        f.serve(['three', 'two'], write.promise);
        f.push('3', 'one', 'two');
        write.resolve('3');
        await started.promise;
        f.read();
        f.serve(['two']);
        f.push('4', ...(returned ? ['one', 'three', 'two'] : ['one', 'two']));
        evaluation.resolve();
        await localRowsPublishedAt('4');
        expect(f.ids()).toEqual(['one', 'three', 'two']);
        expect(f.source.cacheMaintained()).toBe(false);
        second.release();
        expect(f.ids()).toEqual(
          returned ? ['one', 'three', 'two'] : ['one', 'two']
        );
      } finally {
        evaluation.resolve();
        first.release();
        second.release();
        f.dispose();
      }
    }
  );

  it.each([false, true])(
    'expires an incomplete restore first evaluated while the server still listed it (continuation=%s)',
    async (continuation) => {
      const f = fixture();
      const first = hold('restored thread');
      const second = hold('other thread');
      const evaluation = deferred<void>();
      try {
        const evaluate = entityFilterMock.getMockImplementation()!;
        let continued = false;
        entityFilterMock.mockImplementation(async (args) => {
          if (args.mail.cursor) continued = true;
          return {
            ...(await evaluate()),
            retainedKeys: !continuation || continued ? [threadKey('one')] : [],
            nextCursor: continuation && !continued ? 'next' : null,
            endCursor: 'end',
          };
        });
        f.serve(['one', 'two']);
        await f.cache('2', 'one', 'three', 'two');
        if (continuation) await f.source.fetchNextPage();
        expect(f.ids()).toEqual(['one', 'three', 'two']);
        entityFilterMock.mockImplementation(async () => {
          await evaluation.promise;
          return evaluate();
        });
        f.read();
        f.serve(['two']);
        expect(f.ids()).toEqual(['one', 'three', 'two']);
        first.release();
        expect(f.ids()).toEqual(['three', 'two']);
        expect(f.source.cacheMaintained()).toBe(false);
      } finally {
        evaluation.resolve();
        first.release();
        second.release();
        f.dispose();
      }
    }
  );

  it.each(['filter', 'records'] as const)(
    'publishes a pending Mail page after an unrelated hold releases during %s',
    async (stage) => {
      const f = fixture();
      const first = hold('restored thread');
      const second = hold('other thread');
      const pendingWrite = deferred<string | undefined>();
      const started = deferred<void>();
      const release = deferred<void>();
      const evaluate = entityFilterMock.getMockImplementation()!;
      const select = readRecordsByKeysMock.getMockImplementation()!;
      entityFilterMock.mockImplementation(async (args) => {
        const result = await evaluate();
        if (args.mail.cursor) {
          if (stage === 'filter') {
            started.resolve();
            await release.promise;
          }
          return {
            ...result,
            keys: [threadKey('four')],
            retainedKeys: [],
            sortTimestamps: ['2026-01-01T00:00:00Z'],
          };
        }
        return {
          ...result,
          retainedKeys: [threadKey('one')],
          nextCursor: 'next',
        };
      });
      readRecordsByKeysMock.mockImplementation(async (...args) => {
        if (stage === 'records' && args[2].includes(threadKey('four'))) {
          started.resolve();
          await release.promise;
        }
        return select(...args);
      });
      try {
        f.serve(['one', 'two']);
        await f.cache('2', 'one', 'three', 'two');
        f.read();
        f.serve(['two'], pendingWrite.promise);
        first.release();
        expect(f.ids()).toEqual(['three', 'two']);
        const next = f.source.fetchNextPage();
        await started.promise;
        second.release();
        expect(f.ids()).toEqual(['three', 'two']);
        release.resolve();
        await next;
        expect(f.ids()).toEqual(['three', 'two', 'four']);
        expect(f.source.hasNextPage()).toBe(false);
      } finally {
        release.resolve();
        first.release();
        second.release();
        f.dispose();
        pendingWrite.resolve('2');
      }
    }
  );

  it('loads a server continuation behind a restore overlay after the local cursor ends', async () => {
    const continuation = deferred<FakeExecution>();
    const f = fixture((execution) => {
      if ('continuation' in (execution.variables.input as object))
        continuation.resolve(execution);
    });
    const restore = hold('restored thread');
    const firstWrite = deferred<string | undefined>();
    const nextWrite = deferred<string | undefined>();
    try {
      f.serve(['excluded', 'two'], undefined, 'server-next');
      await f.cache('2', 'two');
      f.read();
      f.serve(['one', 'excluded', 'two'], firstWrite.promise, 'server-next');
      expect(f.ids()).toEqual(['one', 'two']);
      expect(f.source.hasNextPage()).toBe(true);
      const next = f.source.fetchNextPage();
      const execution = await continuation.promise;
      expect(f.source.isFetchingNextPage()).toBe(true);
      expect(execution.variables).toMatchObject({
        input: { continuation: { cursor: 'server-next' } },
      });
      execution.next(
        graphqlSoupPage({
          items: ['four', 'excluded'].map((id) => ({
            __typename: 'GraphqlSoupEmailThread',
            id,
            inboxVisible: true,
          })),
          next_cursor: null,
        }),
        { source: 'live-network', persistence: nextWrite.promise }
      );
      await next;
      // Server pagination cannot bypass the evaluated exclusion or the restore overlay.
      expect(f.ids()).toEqual(['one', 'two']);
      expect(f.source.isFetchingNextPage()).toBe(false);
      expect(f.source.hasNextPage()).toBe(false);
      // A newer cache write preserves the local exclusion after page persistence.
      f.push('4', 'one', 'two', 'four');
      firstWrite.resolve('3');
      nextWrite.resolve('3');
      await localRowsPublishedAt('4');
      expect(f.ids()).toEqual(['one', 'two', 'four']);
      expect(f.source.cacheMaintained()).toBe(true);
    } finally {
      restore.release();
      f.dispose();
      firstWrite.resolve('3');
      nextWrite.resolve('3');
    }
  });

  it('surfaces a failed explicit server continuation behind a restore overlay after the local cursor ends', async () => {
    const continuations: FakeExecution[] = [];
    let waiting = deferred<FakeExecution>();
    const f = fixture((execution) => {
      if ('continuation' in (execution.variables.input as object)) {
        continuations.push(execution);
        waiting.resolve(execution);
      }
    });
    const restore = hold('restored thread');
    const firstWrite = deferred<string | undefined>();
    const nextWrite = deferred<string | undefined>();
    try {
      f.serve(['excluded', 'two'], undefined, 'server-next');
      await f.cache('2', 'two');
      f.read();
      f.serve(['one', 'excluded', 'two'], firstWrite.promise, 'server-next');
      expect(f.ids()).toEqual(['one', 'two']);
      expect(f.source.hasNextPage()).toBe(true);

      const failure = new CombinedError({ networkError: new Error('offline') });
      const failedNext = f.source.fetchNextPage();
      const firstContinuation = await waiting.promise;
      expect(f.source.isFetchingNextPage()).toBe(true);
      firstContinuation.fail(failure);
      await failedNext;

      expect(f.source.isFetchingNextPage()).toBe(false);
      expect(f.source.isFetchNextPageError()).toBe(true);
      expect(f.source.error()).toBe(failure);
      expect(f.ids()).toEqual(['one', 'two']);

      waiting = deferred<FakeExecution>();
      const retry = f.source.fetchNextPage();
      const secondContinuation = await waiting.promise;
      expect(continuations).toHaveLength(2);
      secondContinuation.next(
        graphqlSoupPage({
          items: ['four', 'excluded'].map((id) => ({
            __typename: 'GraphqlSoupEmailThread',
            id,
            inboxVisible: true,
          })),
          next_cursor: null,
        }),
        { source: 'live-network', persistence: nextWrite.promise }
      );
      await retry;

      expect(f.source.error()).toBeUndefined();
      expect(f.source.isFetchNextPageError()).toBe(false);
      expect(f.source.hasNextPage()).toBe(false);
    } finally {
      restore.release();
      f.dispose();
      firstWrite.resolve('3');
      nextWrite.resolve('3');
    }
  });

  it('keeps a failed background catch-up hidden after the local cursor ends and surfaces a subsequent explicit failure', async () => {
    const online = vi.spyOn(navigator, 'onLine', 'get').mockReturnValue(true);
    const continuations: FakeExecution[] = [];
    let waiting = deferred<FakeExecution>();
    let catchUpSettled = deferred<void>();
    const f = fixture(
      (execution) => {
        if ('continuation' in (execution.variables.input as object)) {
          continuations.push(execution);
          waiting.resolve(execution);
        }
      },
      {
        onServerPageCatchUpSettled: () => {
          catchUpSettled.resolve();
          catchUpSettled = deferred<void>();
        },
      }
    );
    const observedErrors: (CombinedError | undefined)[] = [];
    const failureClassified = deferred<void>();
    const observeDispose = createRoot((dispose) => {
      createComputed(() => {
        observedErrors.push(f.source.error());
        if (f.source.isFetchNextPageError()) failureClassified.resolve();
      });
      return dispose;
    });
    const restore = hold('restored thread');
    const firstWrite = deferred<string | undefined>();
    const evaluate = entityFilterMock.getMockImplementation()!;
    entityFilterMock.mockImplementation(async (args) => {
      const result = await evaluate();
      if (args.mail.cursor) {
        return {
          ...result,
          keys: [threadKey('three')],
          retainedKeys: [],
          sortTimestamps: ['2026-01-01T00:00:00Z'],
          nextCursor: null,
        };
      }
      return {
        ...result,
        nextCursor: 'local-next',
      };
    });
    try {
      f.serve(['excluded', 'two'], undefined, 'server-next');
      await f.cache('2', 'two');
      f.read();
      f.serve(['one', 'excluded', 'two'], firstWrite.promise, 'server-next');
      expect(f.ids()).toEqual(['one', 'two']);

      // Paging the local cache exhausts the local cursor while starting background server catch-up.
      await f.source.fetchNextPage();
      expect(f.ids()).toEqual(['one', 'two', 'three']);
      expect(f.source.hasNextPage()).toBe(true);
      const backgroundContinuation = await waiting.promise;
      expect(f.source.isFetchingNextPage()).toBe(false);

      const backgroundFailure = new CombinedError({
        graphQLErrors: [new Error('background graphql failure')],
      });
      const settled = catchUpSettled.promise;
      backgroundContinuation.fail(backgroundFailure);
      await failureClassified.promise;
      await settled;
      expect(f.source.isFetchNextPageError()).toBe(true);
      expect(f.source.error()).toBeUndefined();
      expect(observedErrors).not.toContain(backgroundFailure);

      // A post-settlement live re-execution of the failed background page stays hidden.
      const reexecutedFailure = new CombinedError({
        graphQLErrors: [new Error('reexecuted background failure')],
      });
      backgroundContinuation.fail(reexecutedFailure);
      expect(f.source.isFetchNextPageError()).toBe(true);
      expect(f.source.error()).toBeUndefined();
      expect(observedErrors).not.toContain(reexecutedFailure);

      waiting = deferred<FakeExecution>();
      const explicitFailure = new CombinedError({
        networkError: new Error('explicit offline'),
      });
      const explicitNext = f.source.fetchNextPage();
      const retryContinuation = await waiting.promise;
      expect(continuations).toHaveLength(2);
      expect(f.source.isFetchingNextPage()).toBe(true);
      expect(observedErrors).not.toContain(backgroundFailure);
      expect(observedErrors).not.toContain(reexecutedFailure);
      retryContinuation.fail(explicitFailure);
      await explicitNext;

      expect(f.source.isFetchingNextPage()).toBe(false);
      expect(f.source.isFetchNextPageError()).toBe(true);
      expect(f.source.error()).toBe(explicitFailure);
      expect(observedErrors).not.toContain(backgroundFailure);
      expect(observedErrors).not.toContain(reexecutedFailure);
    } finally {
      observeDispose();
      restore.release();
      f.dispose();
      firstWrite.resolve('3');
      online.mockRestore();
    }
  });

  it('surfaces a failure when explicit Load More joins an in-flight background catch-up after the local cursor ends', async () => {
    const online = vi.spyOn(navigator, 'onLine', 'get').mockReturnValue(true);
    const continuations: FakeExecution[] = [];
    const waiting = deferred<FakeExecution>();
    const f = fixture((execution) => {
      if ('continuation' in (execution.variables.input as object)) {
        continuations.push(execution);
        waiting.resolve(execution);
      }
    });
    const restore = hold('restored thread');
    const firstWrite = deferred<string | undefined>();
    const evaluate = entityFilterMock.getMockImplementation()!;
    entityFilterMock.mockImplementation(async (args) => {
      const result = await evaluate();
      if (args.mail.cursor) {
        return {
          ...result,
          keys: [threadKey('three')],
          retainedKeys: [],
          sortTimestamps: ['2026-01-01T00:00:00Z'],
          nextCursor: null,
        };
      }
      return {
        ...result,
        nextCursor: 'local-next',
      };
    });
    try {
      f.serve(['excluded', 'two'], undefined, 'server-next');
      await f.cache('2', 'two');
      f.read();
      f.serve(['one', 'excluded', 'two'], firstWrite.promise, 'server-next');
      expect(f.ids()).toEqual(['one', 'two']);

      await f.source.fetchNextPage();
      expect(f.ids()).toEqual(['one', 'two', 'three']);
      expect(f.source.hasNextPage()).toBe(true);
      const backgroundContinuation = await waiting.promise;
      expect(f.source.isFetchingNextPage()).toBe(false);

      const explicitFailure = new CombinedError({
        networkError: new Error('joined explicit offline'),
      });
      const explicitNext = f.source.fetchNextPage();
      expect(continuations).toHaveLength(1);
      expect(f.source.isFetchingNextPage()).toBe(true);
      backgroundContinuation.fail(explicitFailure);
      await explicitNext;

      expect(f.source.isFetchingNextPage()).toBe(false);
      expect(f.source.isFetchNextPageError()).toBe(true);
      expect(f.source.error()).toBe(explicitFailure);
    } finally {
      restore.release();
      f.dispose();
      firstWrite.resolve('3');
      online.mockRestore();
    }
  });

  it('keeps a first-page GraphQL refresh error visible while background catch-up runs and fails', async () => {
    const online = vi.spyOn(navigator, 'onLine', 'get').mockReturnValue(true);
    const initials: FakeExecution[] = [];
    const continuation = deferred<FakeExecution>();
    let catchUpSettled = deferred<void>();
    const f = fixture(
      (execution) => {
        if ('continuation' in (execution.variables.input as object)) {
          continuation.resolve(execution);
        } else {
          initials.push(execution);
        }
      },
      {
        onServerPageCatchUpSettled: () => {
          catchUpSettled.resolve();
          catchUpSettled = deferred<void>();
        },
      }
    );
    const observedAfterFirstPageFailure: (CombinedError | undefined)[] = [];
    let recordObserved = false;
    const observeDispose = createRoot((dispose) => {
      createComputed(() => {
        const current = f.source.error();
        if (recordObserved) observedAfterFirstPageFailure.push(current);
      });
      return dispose;
    });
    const evaluate = entityFilterMock.getMockImplementation()!;
    entityFilterMock.mockImplementation(async (args) => {
      const result = await evaluate();
      if (args.mail.cursor) {
        return {
          ...result,
          keys: [threadKey('three')],
          retainedKeys: [],
          sortTimestamps: ['2026-01-01T00:00:00Z'],
          nextCursor: null,
        };
      }
      return {
        ...result,
        nextCursor: 'local-next',
      };
    });
    try {
      f.serve(['one', 'two'], undefined, 'server-next');
      await f.cache('2', 'one', 'two');

      // Start a first-page refresh, then queue background catch-up behind it.
      f.read();
      const refreshExecution = initials.at(-1)!;
      await f.source.fetchNextPage();
      expect(f.ids()).toEqual(['one', 'two', 'three']);

      const firstPageFailure = new CombinedError({
        graphQLErrors: [new Error('first page forbidden')],
      });
      recordObserved = true;
      refreshExecution.fail(firstPageFailure);
      expect(f.source.error()).toBe(firstPageFailure);

      const bgContinuation = await continuation.promise;
      expect(f.source.error()).toBe(firstPageFailure);
      expect(observedAfterFirstPageFailure).not.toContain(undefined);

      const settled = catchUpSettled.promise;
      bgContinuation.fail(
        new CombinedError({ networkError: new Error('background offline') })
      );
      await settled;
      expect(f.source.isFetchNextPageError()).toBe(true);
      expect(f.source.error()).toBe(firstPageFailure);
      expect(observedAfterFirstPageFailure).not.toContain(undefined);

      // A newer first-page GraphQL failure transitions without dipping to undefined.
      const secondFirstPageFailure = new CombinedError({
        graphQLErrors: [new Error('first page forbidden again')],
      });
      refreshExecution.fail(secondFirstPageFailure);
      expect(f.source.error()).toBe(secondFirstPageFailure);
      expect(observedAfterFirstPageFailure).not.toContain(undefined);

      // Once the first page recovers, the background continuation error stays hidden.
      recordObserved = false;
      refreshExecution.next(
        graphqlSoupPage({
          items: ['one', 'two'].map((id) => ({
            __typename: 'GraphqlSoupEmailThread',
            id,
            inboxVisible: true,
          })),
          next_cursor: 'server-next',
        }),
        { source: 'live-network', revision: '2' }
      );
      expect(f.source.error()).toBeUndefined();
    } finally {
      observeDispose();
      f.dispose();
      online.mockRestore();
    }
  });

  it('exposes an explicit continuation failure when the first page retains an error and clears it on retry', async () => {
    const initials: FakeExecution[] = [];
    let waitingContinuation = deferred<FakeExecution>();
    const f = fixture((execution) => {
      if ('continuation' in (execution.variables.input as object)) {
        waitingContinuation.resolve(execution);
      } else {
        initials.push(execution);
      }
    });
    const restore = hold('restored thread');
    const firstWrite = deferred<string | undefined>();
    const nextWrite = deferred<string | undefined>();
    try {
      f.serve(['excluded', 'two'], undefined, 'server-next');
      await f.cache('2', 'two');
      f.read();
      f.serve(['one', 'excluded', 'two'], firstWrite.promise, 'server-next');
      expect(f.ids()).toEqual(['one', 'two']);

      // Retain a GraphQL error on page 0 while keeping page 0's cursor.
      const firstPageError = new CombinedError({
        graphQLErrors: [new Error('first page error A')],
      });
      initials.at(-1)!.fail(firstPageError);
      expect(f.source.error()).toBe(firstPageError);

      const continuationError = new CombinedError({
        networkError: new Error('explicit continuation error B'),
      });
      const failedNext = f.source.fetchNextPage();
      const firstContinuation = await waitingContinuation.promise;
      firstContinuation.fail(continuationError);
      await failedNext;

      expect(f.source.isFetchNextPageError()).toBe(true);
      expect(f.source.error()).toBe(continuationError);

      waitingContinuation = deferred<FakeExecution>();
      const retry = f.source.fetchNextPage();
      const retryContinuation = await waitingContinuation.promise;
      retryContinuation.next(
        graphqlSoupPage({
          items: ['four'].map((id) => ({
            __typename: 'GraphqlSoupEmailThread',
            id,
            inboxVisible: true,
          })),
          next_cursor: null,
        }),
        { source: 'live-network', persistence: nextWrite.promise }
      );
      await retry;

      expect(f.source.isFetchNextPageError()).toBe(false);
      expect(f.source.error()).toBe(firstPageError);
    } finally {
      restore.release();
      f.dispose();
      firstWrite.resolve('3');
      nextWrite.resolve('3');
    }
  });

  it('exposes an explicit continuation failure when joining background catch-up with a retained offline first-page error', async () => {
    const online = vi.spyOn(navigator, 'onLine', 'get').mockReturnValue(true);
    const initials: FakeExecution[] = [];
    let waitingContinuation = deferred<FakeExecution>();
    const f = fixture((execution) => {
      if ('continuation' in (execution.variables.input as object)) {
        waitingContinuation.resolve(execution);
      } else {
        initials.push(execution);
      }
    });
    const restore = hold('restored thread');
    const firstWrite = deferred<string | undefined>();
    const nextWrite = deferred<string | undefined>();
    const evaluate = entityFilterMock.getMockImplementation()!;
    entityFilterMock.mockImplementation(async (args) => {
      const result = await evaluate();
      if (args.mail.cursor) {
        return {
          ...result,
          keys: [threadKey('three')],
          retainedKeys: [],
          sortTimestamps: ['2026-01-01T00:00:00Z'],
          nextCursor: null,
        };
      }
      return {
        ...result,
        nextCursor: 'local-next',
      };
    });
    try {
      f.serve(['excluded', 'two'], undefined, 'server-next');
      await f.cache('2', 'two');
      f.read();
      f.serve(['one', 'excluded', 'two'], firstWrite.promise, 'server-next');

      await f.source.fetchNextPage();
      const bgContinuation = await waitingContinuation.promise;

      // Retain a suppressed offline error on page 0 while background catch-up is in flight.
      initials
        .at(-1)!
        .fail(
          new CombinedError({ networkError: new Error('first page offline A') })
        );
      expect(f.source.error()).toBeUndefined();

      const explicitError = new CombinedError({
        networkError: new Error('joined explicit continuation B'),
      });
      const explicitNext = f.source.fetchNextPage();
      expect(f.source.isFetchingNextPage()).toBe(true);
      bgContinuation.fail(explicitError);
      await explicitNext;

      expect(f.source.isFetchNextPageError()).toBe(true);
      expect(f.source.error()).toBe(explicitError);

      waitingContinuation = deferred<FakeExecution>();
      const retry = f.source.fetchNextPage();
      const retryContinuation = await waitingContinuation.promise;
      retryContinuation.next(
        graphqlSoupPage({
          items: ['four'].map((id) => ({
            __typename: 'GraphqlSoupEmailThread',
            id,
            inboxVisible: true,
          })),
          next_cursor: null,
        }),
        { source: 'live-network', persistence: nextWrite.promise }
      );
      await retry;

      expect(f.source.isFetchNextPageError()).toBe(false);
      expect(f.source.error()).toBeUndefined();
    } finally {
      restore.release();
      f.dispose();
      firstWrite.resolve('3');
      nextWrite.resolve('3');
      online.mockRestore();
    }
  });

  it('keeps a stale background GraphQL failure hidden during an in-flight explicit retry when page 0 recovers mid-retry', async () => {
    const online = vi.spyOn(navigator, 'onLine', 'get').mockReturnValue(true);
    const initials: FakeExecution[] = [];
    let waitingContinuation = deferred<FakeExecution>();
    let catchUpSettled = deferred<void>();
    const f = fixture(
      (execution) => {
        if ('continuation' in (execution.variables.input as object)) {
          waitingContinuation.resolve(execution);
        } else {
          initials.push(execution);
        }
      },
      {
        onServerPageCatchUpSettled: () => {
          catchUpSettled.resolve();
          catchUpSettled = deferred<void>();
        },
      }
    );
    const observedDuringRetry: (CombinedError | undefined)[] = [];
    let recordObserved = false;
    const observeDispose = createRoot((dispose) => {
      createComputed(() => {
        const current = f.source.error();
        if (recordObserved) observedDuringRetry.push(current);
      });
      return dispose;
    });
    const restore = hold('restored thread');
    const firstWrite = deferred<string | undefined>();
    const nextWrite = deferred<string | undefined>();
    const evaluate = entityFilterMock.getMockImplementation()!;
    entityFilterMock.mockImplementation(async (args) => {
      const result = await evaluate();
      if (args.mail.cursor) {
        return {
          ...result,
          keys: [threadKey('three')],
          retainedKeys: [],
          sortTimestamps: ['2026-01-01T00:00:00Z'],
          nextCursor: null,
        };
      }
      return {
        ...result,
        nextCursor: 'local-next',
      };
    });
    try {
      f.serve(['excluded', 'two'], undefined, 'server-next');
      await f.cache('2', 'two');
      f.read();
      f.serve(['one', 'excluded', 'two'], firstWrite.promise, 'server-next');

      await f.source.fetchNextPage();
      const bgContinuation = await waitingContinuation.promise;

      // Retain a suppressed offline error on page 0 and fail background catch-up with GraphQL error G1.
      const page0Execution = initials.at(-1)!;
      page0Execution.fail(
        new CombinedError({ networkError: new Error('first page offline E0') })
      );
      const staleBgError = new CombinedError({
        graphQLErrors: [new Error('stale background error G1')],
      });
      const settled = catchUpSettled.promise;
      bgContinuation.fail(staleBgError);
      await settled;
      expect(f.source.isFetchNextPageError()).toBe(true);
      expect(f.source.error()).toBeUndefined();

      // Start an explicit retry, then recover page 0 before the retry answers.
      waitingContinuation = deferred<FakeExecution>();
      recordObserved = true;
      const retry = f.source.fetchNextPage();
      const retryContinuation = await waitingContinuation.promise;
      page0Execution.next(
        graphqlSoupPage({
          items: ['one', 'excluded', 'two'].map((id) => ({
            __typename: 'GraphqlSoupEmailThread',
            id,
            inboxVisible: true,
          })),
          next_cursor: 'server-next',
        }),
        { source: 'live-network', persistence: firstWrite.promise }
      );
      expect(f.source.error()).toBeUndefined();
      expect(observedDuringRetry).not.toContain(staleBgError);

      retryContinuation.next(
        graphqlSoupPage({
          items: ['four'].map((id) => ({
            __typename: 'GraphqlSoupEmailThread',
            id,
            inboxVisible: true,
          })),
          next_cursor: null,
        }),
        { source: 'live-network', persistence: nextWrite.promise }
      );
      await retry;
      expect(f.source.error()).toBeUndefined();
      expect(observedDuringRetry).not.toContain(staleBgError);
    } finally {
      observeDispose();
      restore.release();
      f.dispose();
      firstWrite.resolve('3');
      nextWrite.resolve('3');
      online.mockRestore();
    }
  });

  it('does not misattribute an earlier page live failure while fetching a later continuation page', async () => {
    const initials: FakeExecution[] = [];
    const continuations: FakeExecution[] = [];
    let waitingContinuation = deferred<FakeExecution>();
    const f = fixture((execution) => {
      if ('continuation' in (execution.variables.input as object)) {
        continuations.push(execution);
        waitingContinuation.resolve(execution);
      } else {
        initials.push(execution);
      }
    });
    const restore = hold('restored thread');
    const firstWrite = deferred<string | undefined>();
    const page1Write = deferred<string | undefined>();
    const page2Write = deferred<string | undefined>();
    try {
      f.serve(['excluded', 'two'], undefined, 'server-next-1');
      await f.cache('2', 'two');
      f.read();
      f.serve(['one', 'excluded', 'two'], firstWrite.promise, 'server-next-1');

      const loadPage1 = f.source.fetchNextPage();
      const page1Exec = await waitingContinuation.promise;
      page1Exec.next(
        graphqlSoupPage({
          items: ['three'].map((id) => ({
            __typename: 'GraphqlSoupEmailThread',
            id,
            inboxVisible: true,
          })),
          next_cursor: 'server-next-2',
        }),
        { source: 'live-network', persistence: page1Write.promise }
      );
      await loadPage1;

      const page0Error = new CombinedError({
        graphQLErrors: [new Error('page 0 error')],
      });
      initials.at(-1)!.fail(page0Error);
      expect(f.source.error()).toBe(page0Error);

      // Fetch page 2 while page 1 receives an unrelated live failure.
      waitingContinuation = deferred<FakeExecution>();
      const loadPage2 = f.source.fetchNextPage();
      const page2Exec = await waitingContinuation.promise;
      const page1LiveError = new CombinedError({
        graphQLErrors: [new Error('page 1 live error')],
      });
      page1Exec.fail(page1LiveError);
      // Page 1's live failure must not be misattributed as page 2's explicit error.
      expect(f.source.error()).toBe(page0Error);
      page2Exec.next(
        graphqlSoupPage({
          items: ['four'].map((id) => ({
            __typename: 'GraphqlSoupEmailThread',
            id,
            inboxVisible: true,
          })),
          next_cursor: null,
        }),
        { source: 'live-network', persistence: page2Write.promise }
      );
      await loadPage2;

      expect(f.source.isFetchNextPageError()).toBe(false);
      // Recover page 1 and page 0; no stale explicit continuation failure should remain.
      page1Exec.next(
        graphqlSoupPage({
          items: ['three'].map((id) => ({
            __typename: 'GraphqlSoupEmailThread',
            id,
            inboxVisible: true,
          })),
          next_cursor: 'server-next-2',
        }),
        { source: 'live-network', persistence: page1Write.promise }
      );
      expect(f.source.error()).toBe(page0Error);
      initials.at(-1)!.next(
        graphqlSoupPage({
          items: ['one', 'excluded', 'two'].map((id) => ({
            __typename: 'GraphqlSoupEmailThread',
            id,
            inboxVisible: true,
          })),
          next_cursor: 'server-next-1',
        }),
        { source: 'live-network', persistence: firstWrite.promise }
      );
      expect(f.source.error()).toBeUndefined();
      expect(continuations).toHaveLength(2);
    } finally {
      restore.release();
      f.dispose();
      firstWrite.resolve('3');
      page1Write.resolve('3');
      page2Write.resolve('3');
    }
  });

  it('surfaces an explicit continuation failure appended past an orphaned failed page after page 0 cursor shifts', async () => {
    const online = vi.spyOn(navigator, 'onLine', 'get').mockReturnValue(true);
    const initials: FakeExecution[] = [];
    let waitingContinuation = deferred<FakeExecution>();
    let catchUpSettled = deferred<void>();
    const f = fixture(
      (execution) => {
        if ('continuation' in (execution.variables.input as object)) {
          waitingContinuation.resolve(execution);
        } else {
          initials.push(execution);
        }
      },
      {
        onServerPageCatchUpSettled: () => {
          catchUpSettled.resolve();
          catchUpSettled = deferred<void>();
        },
      }
    );
    const restore = hold('restored thread');
    const firstWrite = deferred<string | undefined>();
    const nextWrite = deferred<string | undefined>();
    const evaluate = entityFilterMock.getMockImplementation()!;
    entityFilterMock.mockImplementation(async (args) => {
      const result = await evaluate();
      if (args.mail.cursor) {
        return {
          ...result,
          keys: [threadKey('three')],
          retainedKeys: [],
          sortTimestamps: ['2026-01-01T00:00:00Z'],
          nextCursor: null,
        };
      }
      return {
        ...result,
        nextCursor: 'local-next',
      };
    });
    try {
      f.serve(['excluded', 'two'], undefined, 'server-next-1');
      await f.cache('2', 'two');
      f.read();
      f.serve(['one', 'excluded', 'two'], firstWrite.promise, 'server-next-1');

      await f.source.fetchNextPage();
      const bgContinuation = await waitingContinuation.promise;
      const settled = catchUpSettled.promise;
      bgContinuation.fail(
        new CombinedError({ networkError: new Error('orphaned page 1 B1') })
      );
      await settled;
      expect(f.source.error()).toBeUndefined();

      // Page 0 updates with a shifted cursor while failed page 1 stays in this.pages.
      initials.at(-1)!.next(
        graphqlSoupPage({
          items: ['one', 'excluded', 'two'].map((id) => ({
            __typename: 'GraphqlSoupEmailThread',
            id,
            inboxVisible: true,
          })),
          next_cursor: 'server-next-2',
        }),
        { source: 'live-network', persistence: firstWrite.promise }
      );

      // Explicit Load More appends page 2 (index 2 > successful count 1) and fails with E2.
      waitingContinuation = deferred<FakeExecution>();
      const explicitError = new CombinedError({
        networkError: new Error('shifted continuation E2'),
      });
      const failedNext = f.source.fetchNextPage();
      const shiftedContinuation = await waitingContinuation.promise;
      shiftedContinuation.fail(explicitError);
      await failedNext;

      expect(f.source.isFetchNextPageError()).toBe(true);
      expect(f.source.error()).toBe(explicitError);

      waitingContinuation = deferred<FakeExecution>();
      const retry = f.source.fetchNextPage();
      const retryContinuation = await waitingContinuation.promise;
      retryContinuation.next(
        graphqlSoupPage({
          items: ['four'].map((id) => ({
            __typename: 'GraphqlSoupEmailThread',
            id,
            inboxVisible: true,
          })),
          next_cursor: null,
        }),
        { source: 'live-network', persistence: nextWrite.promise }
      );
      await retry;

      expect(f.source.isFetchNextPageError()).toBe(false);
      expect(f.source.error()).toBeUndefined();
    } finally {
      restore.release();
      f.dispose();
      firstWrite.resolve('3');
      nextWrite.resolve('3');
      online.mockRestore();
    }
  });

  it('ignores a live error from an orphaned failed page while a shifted-cursor explicit continuation is pending', async () => {
    const online = vi.spyOn(navigator, 'onLine', 'get').mockReturnValue(true);
    const initials: FakeExecution[] = [];
    let waitingContinuation = deferred<FakeExecution>();
    let catchUpSettled = deferred<void>();
    const f = fixture(
      (execution) => {
        if ('continuation' in (execution.variables.input as object)) {
          waitingContinuation.resolve(execution);
        } else {
          initials.push(execution);
        }
      },
      {
        onServerPageCatchUpSettled: () => {
          catchUpSettled.resolve();
          catchUpSettled = deferred<void>();
        },
      }
    );
    const restore = hold('restored thread');
    const firstWrite = deferred<string | undefined>();
    const evaluate = entityFilterMock.getMockImplementation()!;
    entityFilterMock.mockImplementation(async (args) => {
      const result = await evaluate();
      if (args.mail.cursor) {
        return {
          ...result,
          keys: [threadKey('three')],
          retainedKeys: [],
          sortTimestamps: ['2026-01-01T00:00:00Z'],
          nextCursor: null,
        };
      }
      return {
        ...result,
        nextCursor: 'local-next',
      };
    });
    try {
      f.serve(['excluded', 'two'], undefined, 'server-next-1');
      await f.cache('2', 'two');
      f.read();
      f.serve(['one', 'excluded', 'two'], firstWrite.promise, 'server-next-1');

      await f.source.fetchNextPage();
      const bgContinuation = await waitingContinuation.promise;
      const settled = catchUpSettled.promise;
      bgContinuation.fail(
        new CombinedError({
          graphQLErrors: [new Error('orphaned page 1 background')],
        })
      );
      await settled;
      expect(f.source.error()).toBeUndefined();

      // Page 0 shifts cursor while page 1 stays subscribed without data.
      initials.at(-1)!.next(
        graphqlSoupPage({
          items: ['one', 'excluded', 'two'].map((id) => ({
            __typename: 'GraphqlSoupEmailThread',
            id,
            inboxVisible: true,
          })),
          next_cursor: 'server-next-2',
        }),
        { source: 'live-network', persistence: firstWrite.promise }
      );

      // Start explicit Load More for page 2, then deliver a live error on orphaned page 1.
      waitingContinuation = deferred<FakeExecution>();
      const failedNext = f.source.fetchNextPage();
      const page2Exec = await waitingContinuation.promise;
      bgContinuation.fail(
        new CombinedError({
          graphQLErrors: [new Error('orphaned page 1 live error')],
        })
      );
      expect(f.source.error()).toBeUndefined();

      const explicitError = new CombinedError({
        networkError: new Error('explicit page 2 error'),
      });
      page2Exec.fail(explicitError);
      await failedNext;
      expect(f.source.error()).toBe(explicitError);
    } finally {
      restore.release();
      f.dispose();
      firstWrite.resolve('3');
      online.mockRestore();
    }
  });

  it('keeps an orphaned background GraphQL error hidden after a shifted-cursor explicit retry succeeds', async () => {
    const online = vi.spyOn(navigator, 'onLine', 'get').mockReturnValue(true);
    const initials: FakeExecution[] = [];
    let waitingContinuation = deferred<FakeExecution>();
    let catchUpSettled = deferred<void>();
    const f = fixture(
      (execution) => {
        if ('continuation' in (execution.variables.input as object)) {
          waitingContinuation.resolve(execution);
        } else {
          initials.push(execution);
        }
      },
      {
        onServerPageCatchUpSettled: () => {
          catchUpSettled.resolve();
          catchUpSettled = deferred<void>();
        },
      }
    );
    const restore = hold('restored thread');
    const firstWrite = deferred<string | undefined>();
    const nextWrite = deferred<string | undefined>();
    const evaluate = entityFilterMock.getMockImplementation()!;
    entityFilterMock.mockImplementation(async (args) => {
      const result = await evaluate();
      if (args.mail.cursor) {
        return {
          ...result,
          keys: [threadKey('three')],
          retainedKeys: [],
          sortTimestamps: ['2026-01-01T00:00:00Z'],
          nextCursor: null,
        };
      }
      return {
        ...result,
        nextCursor: 'local-next',
      };
    });
    try {
      f.serve(['excluded', 'two'], undefined, 'server-next-1');
      await f.cache('2', 'two');
      f.read();
      f.serve(['one', 'excluded', 'two'], firstWrite.promise, 'server-next-1');

      await f.source.fetchNextPage();
      const bgContinuation = await waitingContinuation.promise;
      const settled = catchUpSettled.promise;
      bgContinuation.fail(
        new CombinedError({
          graphQLErrors: [new Error('orphaned page 1 GraphQL error')],
        })
      );
      await settled;
      expect(f.source.error()).toBeUndefined();

      initials.at(-1)!.next(
        graphqlSoupPage({
          items: ['one', 'excluded', 'two'].map((id) => ({
            __typename: 'GraphqlSoupEmailThread',
            id,
            inboxVisible: true,
          })),
          next_cursor: 'server-next-2',
        }),
        { source: 'live-network', persistence: firstWrite.promise }
      );

      // Explicit Load More fails on page 2, then succeeds on retry with another cursor.
      waitingContinuation = deferred<FakeExecution>();
      const explicitError = new CombinedError({
        networkError: new Error('explicit page 2 error'),
      });
      const failedNext = f.source.fetchNextPage();
      const page2Exec = await waitingContinuation.promise;
      page2Exec.fail(explicitError);
      await failedNext;
      expect(f.source.error()).toBe(explicitError);

      waitingContinuation = deferred<FakeExecution>();
      const retry = f.source.fetchNextPage();
      const retryExec = await waitingContinuation.promise;
      retryExec.next(
        graphqlSoupPage({
          items: ['four'].map((id) => ({
            __typename: 'GraphqlSoupEmailThread',
            id,
            inboxVisible: true,
          })),
          next_cursor: 'server-next-3',
        }),
        { source: 'live-network', persistence: nextWrite.promise }
      );
      await retry;

      expect(f.source.isFetchNextPageError()).toBe(false);
      expect(f.source.hasNextPage()).toBe(true);
      expect(f.source.error()).toBeUndefined();
    } finally {
      restore.release();
      f.dispose();
      firstWrite.resolve('3');
      nextWrite.resolve('3');
      online.mockRestore();
    }
  });

  it('clears an orphaned explicit continuation error when a shifted-cursor retry succeeds', async () => {
    const initials: FakeExecution[] = [];
    let waitingContinuation = deferred<FakeExecution>();
    const f = fixture((execution) => {
      if ('continuation' in (execution.variables.input as object)) {
        waitingContinuation.resolve(execution);
      } else {
        initials.push(execution);
      }
    });
    const restore = hold('restored thread');
    const firstWrite = deferred<string | undefined>();
    const nextWrite = deferred<string | undefined>();
    try {
      f.serve(['excluded', 'two'], undefined, 'server-next-1');
      await f.cache('2', 'two');
      f.read();
      f.serve(['one', 'excluded', 'two'], firstWrite.promise, 'server-next-1');

      const explicitError = new CombinedError({
        networkError: new Error('explicit cursor-1 error'),
      });
      const failedNext = f.source.fetchNextPage();
      const firstContinuation = await waitingContinuation.promise;
      firstContinuation.fail(explicitError);
      await failedNext;
      expect(f.source.isFetchNextPageError()).toBe(true);
      expect(f.source.error()).toBe(explicitError);

      // Page 0 shifts cursor; explicit Load More succeeds on the new cursor.
      initials.at(-1)!.next(
        graphqlSoupPage({
          items: ['one', 'excluded', 'two'].map((id) => ({
            __typename: 'GraphqlSoupEmailThread',
            id,
            inboxVisible: true,
          })),
          next_cursor: 'server-next-2',
        }),
        { source: 'live-network', persistence: firstWrite.promise }
      );

      waitingContinuation = deferred<FakeExecution>();
      const shiftedRetry = f.source.fetchNextPage();
      const shiftedContinuation = await waitingContinuation.promise;
      shiftedContinuation.next(
        graphqlSoupPage({
          items: ['four'].map((id) => ({
            __typename: 'GraphqlSoupEmailThread',
            id,
            inboxVisible: true,
          })),
          next_cursor: 'server-next-3',
        }),
        { source: 'live-network', persistence: nextWrite.promise }
      );
      await shiftedRetry;

      expect(f.source.isFetchNextPageError()).toBe(false);
      expect(f.source.hasNextPage()).toBe(true);
      expect(f.source.error()).toBeUndefined();
    } finally {
      restore.release();
      f.dispose();
      firstWrite.resolve('3');
      nextWrite.resolve('3');
    }
  });

  it('surfaces a live first-page GraphQL error on the first notification after background catch-up starts', async () => {
    const online = vi.spyOn(navigator, 'onLine', 'get').mockReturnValue(true);
    const initials: FakeExecution[] = [];
    const continuation = deferred<FakeExecution>();
    let catchUpSettled = deferred<void>();
    const f = fixture(
      (execution) => {
        if ('continuation' in (execution.variables.input as object)) {
          continuation.resolve(execution);
        } else {
          initials.push(execution);
        }
      },
      {
        onServerPageCatchUpSettled: () => {
          catchUpSettled.resolve();
          catchUpSettled = deferred<void>();
        },
      }
    );
    const observedAfterLiveFail: (CombinedError | undefined)[] = [];
    let recordObserved = false;
    const observeDispose = createRoot((dispose) => {
      createComputed(() => {
        const current = f.source.error();
        if (recordObserved) observedAfterLiveFail.push(current);
      });
      return dispose;
    });
    const evaluate = entityFilterMock.getMockImplementation()!;
    entityFilterMock.mockImplementation(async (args) => {
      const result = await evaluate();
      if (args.mail.cursor) {
        return {
          ...result,
          keys: [threadKey('three')],
          retainedKeys: [],
          sortTimestamps: ['2026-01-01T00:00:00Z'],
          nextCursor: null,
        };
      }
      return {
        ...result,
        nextCursor: 'local-next',
      };
    });
    try {
      f.serve(['one', 'two'], undefined, 'server-next');
      await f.cache('2', 'one', 'two');

      // Start background catch-up first (no page-0 error yet).
      await f.source.fetchNextPage();
      const bgContinuation = await continuation.promise;
      expect(f.source.error()).toBeUndefined();

      // Now deliver a live page-0 GraphQL error while background catch-up is running.
      const livePage0Error = new CombinedError({
        graphQLErrors: [new Error('live page 0 forbidden')],
      });
      recordObserved = true;
      initials.at(-1)!.fail(livePage0Error);
      expect(f.source.error()).toBe(livePage0Error);
      expect(observedAfterLiveFail).toEqual([livePage0Error]);

      // Background catch-up failing leaves page 0's error visible and stays hidden after recovery.
      const settled = catchUpSettled.promise;
      bgContinuation.fail(
        new CombinedError({
          graphQLErrors: [new Error('background catch-up error')],
        })
      );
      await settled;
      expect(f.source.error()).toBe(livePage0Error);

      recordObserved = false;
      initials.at(-1)!.next(
        graphqlSoupPage({
          items: ['one', 'two'].map((id) => ({
            __typename: 'GraphqlSoupEmailThread',
            id,
            inboxVisible: true,
          })),
          next_cursor: 'server-next',
        }),
        { source: 'live-network', revision: '2' }
      );
      expect(f.source.error()).toBeUndefined();
    } finally {
      observeDispose();
      f.dispose();
      online.mockRestore();
    }
  });

  it('does not promote a settled background failure when an explicit retry starts right after catch-up settles', async () => {
    const online = vi.spyOn(navigator, 'onLine', 'get').mockReturnValue(true);
    let waitingContinuation = deferred<FakeExecution>();
    let catchUpSettled = deferred<void>();
    const f = fixture(
      (execution) => {
        if ('continuation' in (execution.variables.input as object)) {
          waitingContinuation.resolve(execution);
        }
      },
      {
        onServerPageCatchUpSettled: () => {
          catchUpSettled.resolve();
          catchUpSettled = deferred<void>();
        },
      }
    );
    const restore = hold('restored thread');
    const firstWrite = deferred<string | undefined>();
    const nextWrite = deferred<string | undefined>();
    const evaluate = entityFilterMock.getMockImplementation()!;
    entityFilterMock.mockImplementation(async (args) => {
      const result = await evaluate();
      if (args.mail.cursor) {
        return {
          ...result,
          keys: [threadKey('three')],
          retainedKeys: [],
          sortTimestamps: ['2026-01-01T00:00:00Z'],
          nextCursor: null,
        };
      }
      return {
        ...result,
        nextCursor: 'local-next',
      };
    });
    let queuedRetry: Promise<void> | undefined;
    let triggered = false;
    const triggerDispose = createRoot((dispose) => {
      createComputed(() => {
        if (
          !triggered &&
          f.source.isFetchNextPageError() &&
          !f.source.isFetchingNextPage()
        ) {
          triggered = true;
          // Trigger synchronously as soon as background catch-up settles.
          queuedRetry = f.source.fetchNextPage();
        }
      });
      return dispose;
    });
    try {
      f.serve(['excluded', 'two'], undefined, 'server-next');
      await f.cache('2', 'two');
      f.read();
      f.serve(['one', 'excluded', 'two'], firstWrite.promise, 'server-next');
      await vi.waitFor(() => expect(f.source.isFetching()).toBe(false));

      await f.source.fetchNextPage();
      const bgContinuation = await waitingContinuation.promise;

      waitingContinuation = deferred<FakeExecution>();
      const settled = catchUpSettled.promise;
      bgContinuation.fail(
        new CombinedError({
          graphQLErrors: [new Error('settled background error')],
        })
      );
      const retryContinuation = await waitingContinuation.promise;
      await settled;
      // The fresh explicit retry must not expose the previous background error while in flight.
      expect(f.source.isFetchingNextPage()).toBe(true);
      expect(f.source.error()).toBeUndefined();

      retryContinuation.next(
        graphqlSoupPage({
          items: ['four'].map((id) => ({
            __typename: 'GraphqlSoupEmailThread',
            id,
            inboxVisible: true,
          })),
          next_cursor: null,
        }),
        { source: 'live-network', persistence: nextWrite.promise }
      );
      await queuedRetry;
      expect(f.source.isFetchNextPageError()).toBe(false);
      expect(f.source.error()).toBeUndefined();
    } finally {
      triggerDispose();
      restore.release();
      f.dispose();
      firstWrite.resolve('3');
      nextWrite.resolve('3');
      online.mockRestore();
    }
  });

  it('keeps a positively decided restore after its hold ends during a pending evaluation', async () => {
    const f = fixture();
    const restore = hold('restored thread');
    const evaluation = deferred<void>();
    try {
      f.serve(['one', 'two']);
      await f.cache('2', 'one', 'two');
      const evaluate = entityFilterMock.getMockImplementation()!;
      entityFilterMock.mockImplementation(async () => {
        await evaluation.promise;
        return evaluate();
      });
      const write = deferred<string | undefined>();
      f.read();
      f.serve(['two'], write.promise);
      expect(f.ids()).toEqual(['one', 'two']);
      restore.release();
      expect(f.ids()).toEqual(['one', 'two']);
      f.push('4', 'two');
      write.resolve('3');
      evaluation.resolve();
      await localRowsPublishedAt('4');
      expect(f.ids()).toEqual(['two']);
    } finally {
      evaluation.resolve();
      restore.release();
      f.dispose();
    }
  });

  it('keeps a restored thread when a server page read before the restore lands', async () => {
    expect(await staleServerPage('restored thread')).toEqual([
      ['one', 'two'],
      ['one', 'two'],
      ['one', 'two'],
    ]);
  });

  it('keeps a newly returned email while the old local baseline is being replaced', async () => {
    const f = fixture();
    const restore = hold('restored thread');
    const evaluation = deferred<void>();
    const started = deferred<void>();
    try {
      f.serve(['two']);
      await f.cache('2', 'two');
      const evaluate = entityFilterMock.getMockImplementation()!;
      entityFilterMock.mockImplementation(async () => {
        started.resolve();
        await evaluation.promise;
        return evaluate();
      });
      const write = deferred<string | undefined>();
      f.read();
      f.serve(['one', 'two'], write.promise);
      expect(f.ids()).toEqual(['one', 'two']);
      f.push('4', 'one', 'two');
      write.resolve('3');
      await started.promise;
      expect(f.ids()).toEqual(['one', 'two']);
      evaluation.resolve();
      await localRowsPublishedAt('4');
      expect(f.ids()).toEqual(['one', 'two']);
      // A later coherent evaluation can still report a genuine removal.
      await f.cache('5', 'two');
      expect(f.ids()).toEqual(['two']);
    } finally {
      evaluation.resolve();
      restore.release();
      f.dispose();
    }
  });

  it('keeps a restored email across a stale server page before the first local evaluation', async () => {
    const f = fixture();
    const restore = hold('restored thread');
    const evaluation = deferred<void>();
    const evaluate = entityFilterMock.getMockImplementation()!;
    entityFilterMock.mockImplementation(async () => {
      await evaluation.promise;
      return evaluate();
    });
    try {
      f.serve(['one', 'unrelated', 'two']);
      expect(f.ids()).toEqual(['one', 'unrelated', 'two']);
      const write = deferred<string | undefined>();
      f.read();
      f.serve(['new', 'two'], write.promise);
      expect(f.ids()).toEqual(['new', 'one', 'two']);
      f.push('4', 'new', 'one', 'two');
      write.resolve('3');
      evaluation.resolve();
      await localRowsPublishedAt('4');
      expect(f.ids()).toEqual(['new', 'one', 'two']);
      await f.cache('5', 'two');
      expect(f.ids()).toEqual(['two']);
    } finally {
      evaluation.resolve();
      restore.release();
      f.dispose();
    }
  });

  it.each(['included', 'excluded', 'incomplete'] as const)(
    'keeps a server restore across a second replacement until the cache reports it %s',
    async (membership) => {
      const f = fixture();
      const restore = hold('restored thread');
      const evaluation = deferred<void>();
      const started = deferred<void>();
      try {
        f.serve(['two']);
        await f.cache('2', 'two');
        const evaluate = entityFilterMock.getMockImplementation()!;
        const select = readRecordsByKeysMock.getMockImplementation()!;
        entityFilterMock.mockImplementation(async (args) => {
          started.resolve();
          await evaluation.promise;
          const result = await evaluate();
          if (membership !== 'incomplete') return result;
          const retained = args.baseline?.some(
            ({ key }: { key: string }) => key === threadKey('one')
          );
          const ids = retained ? ['one', 'two'] : ['two'];
          return {
            ...result,
            keys: ids.map(threadKey),
            retainedKeys: retained ? [threadKey('one')] : [],
            sortTimestamps: ids.map(() => '2026-01-01T00:00:00Z'),
          };
        });
        if (membership === 'incomplete') {
          readRecordsByKeysMock.mockImplementation(async (...args) => {
            const result = await select(...args);
            return {
              ...result,
              records: result.records.filter(
                ({ recordKey }: { recordKey: string }) =>
                  recordKey !== threadKey('one')
              ),
            };
          });
        }
        const firstWrite = deferred<string | undefined>();
        f.read();
        f.serve(['one', 'two'], firstWrite.promise);
        expect(f.ids()).toEqual(['one', 'two']);
        firstWrite.resolve('3');
        f.push('4', 'two');
        await started.promise;

        const secondWrite = deferred<string | undefined>();
        f.read();
        f.serve(['two'], secondWrite.promise);
        expect(f.ids()).toEqual(['one', 'two']);
        expect(f.source.cachedMail()).toBe(false);
        secondWrite.resolve('4');
        const finalIds = membership === 'included' ? ['one', 'two'] : ['two'];
        f.push('5', ...finalIds);
        evaluation.resolve();
        await localRowsPublishedAt('5');
        expect(f.ids()).toEqual(
          membership === 'incomplete' ? ['one', 'two'] : finalIds
        );
        expect(f.source.cacheMaintained()).toBe(membership !== 'incomplete');

        restore.release();
        expect(f.ids()).toEqual(finalIds);
        await f.cache('6', ...finalIds);
        expect(f.ids()).toEqual(finalIds);
      } finally {
        evaluation.resolve();
        restore.release();
        f.dispose();
      }
    }
  );

  it.each([
    { newerComplete: false, replaced: true },
    { newerComplete: true, replaced: true },
    { newerComplete: false, replaced: false },
    { newerComplete: true, replaced: false },
  ])(
    'keeps retained rows out of snapshots with complete=$newerComplete and replaced=$replaced',
    async ({ newerComplete, replaced }) => {
      const f = fixture();
      const first = hold('restored thread');
      const second = hold('other thread', { unqueued: true });
      const evaluation = deferred<void>();
      const started = deferred<void>();
      let complete = false;
      try {
        f.serve(['two']);
        await f.cache('2', 'two');
        const evaluate = entityFilterMock.getMockImplementation()!;
        const select = readRecordsByKeysMock.getMockImplementation()!;
        entityFilterMock.mockImplementation(async () => {
          started.resolve();
          await evaluation.promise;
          const result = await evaluate();
          return {
            ...result,
            retainedKeys: complete ? [] : [threadKey('one')],
          };
        });
        readRecordsByKeysMock.mockImplementation(async (...args) => {
          const result = await select(...args);
          return {
            ...result,
            records: result.records.filter(
              ({ recordKey }: { recordKey: string }) =>
                recordKey !== threadKey('one')
            ),
          };
        });
        const write = deferred<string | undefined>();
        f.read();
        f.serve(['one', 'two'], write.promise);
        write.resolve('3');
        f.push('4', 'one', 'three', 'two');
        await started.promise;
        if (replaced) {
          const replacement = deferred<string | undefined>();
          f.read();
          f.serve(['two'], replacement.promise);
          replacement.resolve('4');
        }
        f.push('5', 'one', 'three', 'two');
        evaluation.resolve();
        await localRowsPublishedAt('5');
        expect(f.ids()).toEqual(['one', 'three', 'two']);
        expect(f.source.cacheMaintained()).toBe(false);

        // The second restore has not queued, so its earlier positive projection
        // stays visible over this newer evaluation that omits it.
        complete = newerComplete;
        await f.cache('6', ...(complete ? ['two'] : ['one', 'two']));
        expect(f.ids()).toEqual(['one', 'three', 'two']);
        expect(f.source.cacheMaintained()).toBe(false);
        expect(f.source.cachedMail()).toBe(!replaced);
        first.release();
        expect(f.ids()).toEqual(
          replaced ? ['three', 'two'] : ['one', 'three', 'two']
        );
        second.release();
        expect(f.ids()).toEqual(
          !replaced && !newerComplete ? ['one', 'two'] : ['two']
        );
      } finally {
        evaluation.resolve();
        first.release();
        second.release();
        f.dispose();
      }
    }
  );

  it('preserves local restores and exclusions while a second restore returns from the server', async () => {
    const f = fixture();
    const first = hold('restored thread');
    const second = hold('other thread');
    const evaluation = deferred<void>();
    const started = deferred<void>();
    try {
      f.serve(['excluded', 'two']);
      await f.cache('2', 'one', 'two');
      expect(f.ids()).toEqual(['one', 'two']);
      const evaluate = entityFilterMock.getMockImplementation()!;
      entityFilterMock.mockImplementation(async () => {
        started.resolve();
        await evaluation.promise;
        return evaluate();
      });
      const write = deferred<string | undefined>();
      f.read();
      f.serve(['three', 'excluded', 'two'], write.promise);
      expect(f.ids()).toEqual(['one', 'three', 'two']);
      expect(f.source.cachedMail()).toBe(false);
      expect(f.source.cacheMaintained()).toBe(false);
      f.push('4', 'one', 'three', 'two');
      write.resolve('3');
      await started.promise;
      expect(f.ids()).toEqual(['one', 'three', 'two']);
      evaluation.resolve();
      await localRowsPublishedAt('4');
      expect(f.ids()).toEqual(['one', 'three', 'two']);
      expect(f.source.cachedMail()).toBe(true);
      await f.cache('5', 'two');
      expect(f.ids()).toEqual(['two']);
    } finally {
      evaluation.resolve();
      first.release();
      second.release();
      f.dispose();
    }
  });

  it.each([100, 200])(
    'bounds Mail restore reads to the visible window at %s cached records',
    async (size) => {
      const f = fixture();
      const first = hold('restored thread');
      const second = hold('other thread');
      const account = new Map(
        Array.from({ length: size }, (_, index) => {
          const id = ['one', 'three', 'excluded'][index] ?? `thread-${index}`;
          return [
            id,
            {
              inbox: index === 0 || (index >= 3 && index < 22),
              snippet: 'before',
            },
          ];
        })
      );
      const visible = [
        'one',
        ...Array.from({ length: 19 }, (_, index) => `thread-${index + 3}`),
      ];
      const server = ['excluded', ...visible.slice(1)];
      const evaluate = entityFilterMock.getMockImplementation()!;
      const select = readRecordsByKeysMock.getMockImplementation()!;
      const evaluation = deferred<void>();
      const started = deferred<void>();
      let blocked = false;
      let returned = 0;
      entityFilterMock.mockImplementation(async (args) => {
        if (blocked) {
          started.resolve();
          await evaluation.promise;
        }
        const result = await evaluate();
        const ids = [...account]
          .filter(([, record]) => record.inbox)
          .slice(0, args.limit)
          .map(([id]) => id);
        returned += ids.length;
        return {
          ...result,
          keys: ids.map(threadKey),
          sortTimestamps: ids.map(() => '2026-01-01T00:00:00Z'),
        };
      });
      readRecordsByKeysMock.mockImplementation(async (...args) => {
        const result = await select(...args);
        return {
          ...result,
          records: result.records.map(
            (row: {
              recordKey: string;
              record: { id: string; mailAllPreview: object };
            }) => ({
              ...row,
              record: {
                ...row.record,
                mailAllPreview: {
                  ...row.record.mailAllPreview,
                  snippet: account.get(row.record.id)?.snippet,
                },
              },
            })
          ),
        };
      });
      try {
        f.serve(server);
        await f.cache('2');
        expect(f.ids()).toEqual(visible);
        entityFilterMock.mockClear();
        readRecordsByKeysMock.mockClear();
        returned = 0;

        account.set(`thread-${size - 1}`, {
          inbox: false,
          snippet: 'unrelated update',
        });
        await f.cache('3');
        expect(f.ids()).toEqual(visible);
        const unrelated = {
          filters: entityFilterMock.mock.calls.length,
          reads: readRecordsByKeysMock.mock.calls.length,
          ids: readRecordsByKeysMock.mock.calls.flatMap((args) => args[2])
            .length,
          returned,
          displayed: f.ids()?.length,
        };
        entityFilterMock.mockClear();
        readRecordsByKeysMock.mockClear();
        returned = 0;

        account.set('thread-3', { inbox: true, snippet: 'visible update' });
        await f.cache('4');
        expect(
          f.source.data()?.find((row) => row.id === 'thread-3')
        ).toMatchObject({ snippet: 'visible update' });
        const updated = {
          filters: entityFilterMock.mock.calls.length,
          reads: readRecordsByKeysMock.mock.calls.length,
          ids: readRecordsByKeysMock.mock.calls.flatMap((args) => args[2])
            .length,
          returned,
          displayed: f.ids()?.length,
        };
        entityFilterMock.mockClear();
        readRecordsByKeysMock.mockClear();
        returned = 0;

        blocked = true;
        const write = deferred<string | undefined>();
        f.read();
        f.serve(['three', ...server.slice(0, 19)], write.promise);
        account.set('three', { inbox: true, snippet: 'restored' });
        f.push('6');
        write.resolve('5');
        await started.promise;
        expect(f.ids()).toEqual(['one', 'three', ...visible.slice(1)]);
        expect(f.source.cachedMail()).toBe(false);
        expect(f.source.cacheMaintained()).toBe(false);
        const pending = {
          filters: entityFilterMock.mock.calls.length,
          reads: readRecordsByKeysMock.mock.calls.length,
          returned,
          displayed: f.ids()?.length,
        };
        const replacement = deferred<string | undefined>();
        f.read();
        f.serve(server.slice(0, 19), replacement.promise);
        expect(f.ids()).toEqual(['one', 'three', ...visible.slice(1)]);
        replacement.resolve('6');
        f.push('7');
        evaluation.resolve();
        await localRowsPublishedAt('7');
        expect(f.ids()).toEqual(['one', 'three', ...visible.slice(1, 19)]);
        expect(f.source.cachedMail()).toBe(true);
        const completed = {
          filters: entityFilterMock.mock.calls.length,
          reads: readRecordsByKeysMock.mock.calls.length,
          ids: readRecordsByKeysMock.mock.calls.flatMap((args) => args[2])
            .length,
          returned,
          displayed: f.ids()?.length,
        };
        expect(unrelated).toEqual({
          filters: 1,
          reads: 1,
          ids: 20,
          returned: 20,
          displayed: 20,
        });
        expect(updated).toEqual(unrelated);
        expect(pending).toEqual({
          filters: 1,
          reads: 0,
          returned: 0,
          displayed: 21,
        });
        expect(completed).toEqual({ ...unrelated, filters: 2, returned: 40 });
        expect(
          entityFilterMock.mock.calls.every(
            ([args]) => args.limit === 20 && args.baseline?.length === 20
          )
        ).toBe(true);
      } finally {
        evaluation.resolve();
        first.release();
        second.release();
        f.dispose();
      }
    }
  );

  it('keeps a restored thread when a server page read before the restore also leaves out another thread', async () => {
    const f = fixture();
    const restore = hold('restored thread');
    try {
      f.serve(['one', 'two', 'three']);
      await f.cache('2', 'one', 'two', 'three');
      expect(f.ids()).toEqual(['one', 'two', 'three']);
      // 'three' left the inbox elsewhere; the page was read before the
      // restore of 'one' was sent.
      const write = deferred<string | undefined>();
      f.read();
      f.serve(['two'], write.promise);
      const pending = f.ids();
      write.resolve('3');
      await Promise.resolve();
      const written = f.ids();
      await f.cache('4', 'one', 'two');
      expect([pending, written, f.ids()]).toEqual([
        ['one', 'two', 'three'],
        ['one', 'two', 'three'],
        ['one', 'two'],
      ]);
    } finally {
      restore.release();
      f.dispose();
    }
  });

  it("keeps the cache's evaluation when an older server page still lists a restored thread", async () => {
    const f = fixture();
    try {
      f.serve(['archived', 'one', 'two']);
      await f.cache('2', 'two');
      const before = f.ids();
      const restore = hold('restored thread');
      const held = f.ids();
      restore.release();
      expect({ before, held }).toEqual({ before: ['two'], held: ['two'] });
    } finally {
      f.dispose();
    }
  });

  it('opens a list while a restore still holds a thread', async () => {
    const restore = hold('restored thread');
    try {
      const f = fixture();
      try {
        f.serve(['one', 'two']);
        await f.cache('2', 'one', 'two');
        expect(f.ids()).toEqual(['one', 'two']);
      } finally {
        f.dispose();
      }
    } finally {
      restore.release();
    }
  });

  it("keeps showing a thread an Undo restores while the cache's lists leave it out before its restore is queued", async () => {
    const f = fixture();
    const undo = hold('restored thread', { unqueued: true });
    try {
      f.serve(['one', 'two']);
      await f.cache('2', 'one', 'two');
      // The Trash's prediction lands in the cache before the restore's.
      await f.cache('3', 'two');
      const trashed = f.ids();
      await f.cache('4', 'one', 'two');
      expect([trashed, f.ids()]).toEqual([
        ['one', 'two'],
        ['one', 'two'],
      ]);
    } finally {
      undo.release();
      f.dispose();
    }
  });

  it("lets a thread an Undo restores go once its hold ends without the restore in the cache's lists", async () => {
    const f = fixture();
    const undo = hold('restored thread', { unqueued: true });
    try {
      f.serve(['one', 'two']);
      await f.cache('2', 'one', 'two');
      await f.cache('3', 'two');
      expect(f.ids()).toEqual(['one', 'two']);
      undo.release();
      expect(f.ids()).toEqual(['two']);
    } finally {
      f.dispose();
    }
  });

  it('lets a restored thread go when neither the server nor the cache lists it', async () => {
    const f = fixture();
    const restore = hold('restored thread');
    try {
      f.serve(['one', 'two']);
      await f.cache('2', 'one', 'two');
      f.read();
      f.serve(['two']);
      await f.cache('3', 'two');
      expect(f.ids()).toEqual(['two']);
    } finally {
      restore.release();
      f.dispose();
    }
  });
});

describe('the record a list renders for a row', () => {
  const threadKey = (id: string) => `GraphqlSoupEmailThread:${id}`;
  const thread = (id: string) => ({
    __typename: 'GraphqlSoupEmailThread',
    id,
    name: id,
    inboxVisible: true,
    mailAllPreview: {
      id: `${id}-preview`,
      subject: id,
      snippet: 'canonical',
      isDraft: false,
      senderEmail: null,
      senderName: null,
      senderPhotoUrl: null,
    },
    mailDraftPreview: null,
    mailSentPreview: null,
  });

  function setUp() {
    queryClient.clear();
    vi.clearAllMocks();
    queryClient.setQueryData(authKeys.userInfo.queryKey, {
      userId: 'viewer',
      authenticated: true,
    });
    graphqlSoupEntityMock.mockImplementation((record) => ({
      ...record,
      type: 'email',
    }));
    graphqlSoupRecordListedMock.mockImplementation(
      (record) => (record as { id: string }).id !== 'unlisted'
    );
    const fake = makeFakeClient();
    getGraphqlSoupClientMock.mockReturnValue(fake.client);
    getGraphqlCacheHostMock.mockReturnValue(undefined);
    return fake;
  }

  function mount(emailView: SoupInitialInput['emailView']) {
    return createRoot((dispose) => ({
      dispose,
      query: createGraphqlSoupItemsQuery(
        () => ({ emailView, sortMethod: 'UPDATED_AT', limit: 20 }),
        () => ({ enabled: true })
      ),
    }));
  }

  /** A list the cache evaluates: its rows are the cache's records, and
   * `retainedKeys` the rows it keeps on a server page's evidence alone. */
  async function cachedList(
    emailView: SoupInitialInput['emailView'],
    retainedKeys: string[] = []
  ) {
    setUp();
    getGraphqlSoupCacheHostMock.mockReturnValue({
      currentRevision: async () => REVISION_0,
      entityFilter: entityFilterMock,
      onCacheChanged: () => () => {},
      onCacheGenerationChanged: () => () => {},
    });
    entityFilterMock.mockResolvedValue({
      kind: 'mail-page',
      retainedKeys: retainedKeys.map(threadKey),
      revision: REVISION_0,
      keys: ['one', 'unlisted'].map(threadKey),
      sortTimestamps: ['2025-01-02T00:00:00Z', '2025-01-01T00:00:00Z'],
      nextCursor: null,
      optimistic: false,
    });
    readRecordsByKeysMock.mockImplementation(
      async (_host, _selection, requested: string[]) => ({
        revision: REVISION_0,
        records: requested.map((key) => ({
          recordKey: key,
          record: thread(key.split(':')[1]),
        })),
      })
    );
    const root = mount(emailView);
    await vi.waitFor(() =>
      expect(root.query.data()?.entities.map((entity) => entity.id)).toEqual([
        'one',
      ])
    );
    expect(root.query.data()?.cachedMail).toBe(true);
    return root;
  }

  /** A list only a server page lists: the cache has not evaluated it. */
  async function serverList(emailView: SoupInitialInput['emailView']) {
    const fake = setUp();
    getGraphqlSoupCacheHostMock.mockReturnValue(undefined);
    const root = mount(emailView);
    fake.executions[0].next(
      graphqlSoupPage({
        items: ['one', 'unlisted'].map(thread),
        next_cursor: null,
      }),
      { source: 'live-network', revision: REVISION_0 }
    );
    await vi.waitFor(() =>
      expect(root.query.holds?.(threadKey('one'))).toBe(true)
    );
    return root;
  }

  it('is the row a Mail list renders from the cache, and nothing for a row it leaves out', async () => {
    const { query, dispose } = await cachedList('INBOX');
    try {
      expect(query.shownRecord?.(threadKey('one'))).toMatchObject({
        __typename: 'GraphqlSoupEmailThread',
        id: 'one',
        inboxVisible: true,
      });
      expect(query.shownRecord?.(threadKey('unlisted'))).toBeUndefined();
      expect(query.shownRecord?.(threadKey('missing'))).toBeUndefined();
    } finally {
      dispose();
    }
  });

  // A restore predicted from a row the cache may not hold does not keep the
  // thread in the cache's lists once the Trash's answer is written.
  it('is nothing for a row only a server page lists', async () => {
    const { query, dispose } = await serverList('INBOX');
    try {
      expect(query.data()?.cachedMail).not.toBe(true);
      expect(query.data()?.entities.map((entity) => entity.id)).toContain(
        'one'
      );
      expect(query.shownRecord?.(threadKey('one'))).toBeUndefined();
    } finally {
      dispose();
    }
  });

  // A row the cache keeps on a server page's evidence alone may be a thread
  // it does not hold yet.
  it('is nothing while the cache keeps a row on server evidence alone', async () => {
    const { query, dispose } = await cachedList('INBOX', ['one']);
    try {
      expect(query.cacheMaintained?.()).toBe(false);
      expect(query.shownRecord?.(threadKey('one'))).toBeUndefined();
    } finally {
      dispose();
    }
  });

  it('is nothing for a row a pending Done hides', async () => {
    const { query, dispose } = await cachedList('INBOX');
    const done = hideGraphqlSoupEntitiesAsDone({
      entityIds: ['one'],
      notificationIds: [],
    });
    try {
      await vi.waitFor(() => expect(query.data()?.entities).toEqual([]));
      expect(query.shownRecord?.(threadKey('one'))).toBeUndefined();
    } finally {
      done.release();
      dispose();
    }
  });

  it('is nothing for a list outside Mail', async () => {
    const { query, dispose } = await serverList(undefined);
    try {
      expect(query.shownRecord?.(threadKey('one'))).toBeUndefined();
    } finally {
      dispose();
    }
  });
});
