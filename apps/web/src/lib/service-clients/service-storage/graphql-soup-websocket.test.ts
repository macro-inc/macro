import { err, ok } from 'neverthrow';
import { afterEach, describe, expect, it, onTestFinished, vi } from 'vitest';
import {
  filter,
  make,
  makeSubject,
  map,
  merge,
  mergeMap,
  pipe,
  type Source,
  share,
  subscribe,
} from 'wonka';

const telemetryError = vi.hoisted(() => vi.fn());
/** Each span the code under test ran, by name, with the attributes it set. */
const spans = vi.hoisted(
  () => [] as { name: string; attrs: Map<string, unknown> }[]
);
vi.mock('@macro-inc/observability', () => ({
  NOOP_SPAN: {},
  Telemetry: {
    error: telemetryError,
    span: (name: string, operation: (span: unknown) => Promise<unknown>) => {
      const attrs = new Map<string, unknown>();
      spans.push({ name, attrs });
      return operation({
        setAttr: (key: string, value: unknown) => attrs.set(key, value),
        error: vi.fn(),
        run: (work: () => unknown) => work(),
      });
    },
  },
}));

const nativeStatus = vi.hoisted(() => ({
  listeners: new Set<(status: string) => void>(),
  unsubscribes: 0,
}));
vi.mock('@core/mobile/native-network-status', () => ({
  subscribeNativeNetworkStatus: (listener: (status: string) => void) => {
    nativeStatus.listeners.add(listener);
    listener('online');
    return () => {
      nativeStatus.unsubscribes += 1;
      nativeStatus.listeners.delete(listener);
    };
  },
}));

function setNativeStatus(status: string) {
  for (const listener of [...nativeStatus.listeners]) listener(status);
}

function setVisibility(state: DocumentVisibilityState) {
  Object.defineProperty(document, 'visibilityState', {
    configurable: true,
    get: () => state,
  });
  document.dispatchEvent(new Event('visibilitychange'));
}

/** A subscription's results, as urql's client hands them out (a source with
 * a `subscribe` method): `start` gets each subscriber's callbacks and says
 * how to stop. */
function resultSource<T>(
  start: (
    next: (result: T) => void,
    end: () => void
  ) => { unsubscribe: () => void }
) {
  const source: Source<T> = make(
    (observer) => start(observer.next, observer.complete).unsubscribe
  );
  return Object.assign(source, {
    subscribe: (next: (result: T) => void) => subscribe(next)(source),
  });
}

afterEach(() => {
  vi.useRealTimers();
  setVisibility('visible');
  queryClient.removeQueries({ queryKey: soupKeys.search._def });
});

import type { UnifiedSearchResponseItem } from '@service-search/generated/models';
import {
  type InfiniteData,
  InfiniteQueryObserver,
} from '@tanstack/solid-query';
import { createClient, type Exchange, makeResult } from '@urql/core';
import { registerActivityRevalidator } from '../../queries/activity/push-registry';
import { channelNotificationRefresh } from '../../queries/channel/notification-refresh';
import { queryClient } from '../../queries/client';
import {
  emailFolderWrite,
  holdEmailRestore,
} from '../../queries/email/trash-visibility';
import { registerActiveGraphqlSoupQuery } from '../../queries/soup/graphql/active-queries';
import { soupKeys } from '../../queries/soup/keys';
import { createEmailRestoreDeletionExchange } from './email-restore-deletions';
import {
  ActivityUpdatesDocument,
  AiUsageUpdatesDocument,
  NotificationUpdatesDocument,
  SoupUpdatesDocument,
} from './graphql/generated/graphql';
import {
  buildGraphqlSoupWebSocketUrl,
  createGraphqlSoupSubscriptionsLifecycle,
  createGraphqlSoupWebSocketUrlResolver,
  GraphqlSoupWebSocketAuthUnavailableError,
  MAIL_CATCH_UP_DEADLINE_MS,
  MAIL_CATCH_UP_RETRY_MS,
  MAIL_CATCH_UP_SPREAD_MS,
  MISSED_UPDATES_SPREAD_MS,
  publishNotificationPatch,
  SOUP_GRAPHQL_WEBSOCKET_RETRY_ATTEMPTS,
  SUBSCRIBE_REGISTRATION_MS,
  shouldRetryGraphqlSoupWebSocket,
  subscribeToGraphqlNotificationPatches,
  waitToRetryGraphqlSoupWebSocket,
  wakeGraphqlSoupWebSocketRetries,
} from './graphql-soup-websocket';

type SearchPage = { results: UnifiedSearchResponseItem[] };
type SearchCache = InfiniteData<SearchPage, unknown>;

describe('GraphQL Soup websocket auth', () => {
  it('maps HTTP protocols and appends encoded bearer auth', () => {
    expect(
      buildGraphqlSoupWebSocketUrl('https://gateway.macro.com/dss', 'token+/=')
    ).toBe(
      'wss://gateway.macro.com/dss/items/soup/graphql/ws?macro-api-token=token%2B%2F%3D'
    );
    expect(buildGraphqlSoupWebSocketUrl('http://localhost:8086')).toBe(
      'ws://localhost:8086/items/soup/graphql/ws'
    );
  });

  it('refreshes cookie auth before resolving each connection URL', async () => {
    const refreshCookieAuth = vi.fn().mockResolvedValue(ok(undefined));
    const getApiToken = vi.fn();
    const resolveUrl = createGraphqlSoupWebSocketUrlResolver({
      dssHost: 'https://gateway.macro.com/dss',
      bearerTokenAuth: false,
      getApiToken,
      refreshCookieAuth,
    });

    await expect(resolveUrl()).resolves.toBe(
      'wss://gateway.macro.com/dss/items/soup/graphql/ws'
    );
    expect(refreshCookieAuth).toHaveBeenCalledOnce();
    expect(getApiToken).not.toHaveBeenCalled();
  });

  it('refreshes bearer auth in the URL on every connection attempt', async () => {
    const getApiToken = vi
      .fn()
      .mockResolvedValueOnce('first')
      .mockResolvedValueOnce('second');
    const refreshCookieAuth = vi.fn();
    const resolveUrl = createGraphqlSoupWebSocketUrlResolver({
      dssHost: 'https://gateway.macro.com/dss',
      bearerTokenAuth: true,
      getApiToken,
      refreshCookieAuth,
    });

    await expect(resolveUrl()).resolves.toContain('macro-api-token=first');
    await expect(resolveUrl()).resolves.toContain('macro-api-token=second');
    expect(refreshCookieAuth).not.toHaveBeenCalled();
  });

  it('retries a cookie refresh lost to an outage but not a rejected session', async () => {
    const resolverFor = (code: string) =>
      createGraphqlSoupWebSocketUrlResolver({
        dssHost: 'https://gateway.macro.com/dss',
        bearerTokenAuth: false,
        getApiToken: vi.fn(),
        refreshCookieAuth: vi.fn().mockResolvedValue(err([{ code }])),
      });

    for (const code of ['NETWORK_ERROR', 'UNKNOWN_ERROR', 'HTTP_ERROR']) {
      const error = await resolverFor(code)().catch((e: unknown) => e);
      expect(error).toBeInstanceOf(GraphqlSoupWebSocketAuthUnavailableError);
      expect(shouldRetryGraphqlSoupWebSocket(error)).toBe(true);
    }

    const rejected = await resolverFor('UNAUTHORIZED')().catch(
      (e: unknown) => e
    );
    expect(rejected).toBeInstanceOf(Error);
    expect(shouldRetryGraphqlSoupWebSocket(rejected)).toBe(false);
  });
});

describe('GraphQL Soup websocket retry policy', () => {
  it('keeps retrying transient failures but not auth or protocol failures', () => {
    expect(SOUP_GRAPHQL_WEBSOCKET_RETRY_ATTEMPTS).toBe(
      Number.POSITIVE_INFINITY
    );
    expect(shouldRetryGraphqlSoupWebSocket({ code: 1006 })).toBe(true);
    expect(shouldRetryGraphqlSoupWebSocket({ code: 1013 })).toBe(true);
    expect(shouldRetryGraphqlSoupWebSocket(new Event('error'))).toBe(true);
    expect(shouldRetryGraphqlSoupWebSocket({ code: 4401 })).toBe(false);
    expect(shouldRetryGraphqlSoupWebSocket({ code: 4403 })).toBe(false);
    expect(shouldRetryGraphqlSoupWebSocket({ code: 4406 })).toBe(false);
    expect(shouldRetryGraphqlSoupWebSocket(new Error('auth failed'))).toBe(
      false
    );
  });

  it('caps the wait between attempts', async () => {
    vi.useFakeTimers();
    vi.spyOn(Math, 'random').mockReturnValue(1);
    const resolved = vi.fn();
    const waiting = waitToRetryGraphqlSoupWebSocket(30).then(resolved);

    await vi.advanceTimersByTimeAsync(62_999);
    expect(resolved).not.toHaveBeenCalled();
    await vi.advanceTimersByTimeAsync(1);
    expect(resolved).toHaveBeenCalledOnce();
    await waiting;
    vi.mocked(Math.random).mockRestore();
  });

  it.each([
    ['the app returns to the foreground', () => setVisibility('visible')],
    ['the browser comes online', () => dispatchEvent(new Event('online'))],
    ['the native network path returns', () => setNativeStatus('online')],
  ])('stops waiting when %s', async (_name, opportunity) => {
    vi.useFakeTimers();
    setVisibility('hidden');
    setNativeStatus('offline');
    const resolved = vi.fn();
    const waiting = waitToRetryGraphqlSoupWebSocket(10).then(resolved);
    await vi.advanceTimersByTimeAsync(1_000);
    expect(resolved).not.toHaveBeenCalled();

    opportunity();
    await vi.advanceTimersByTimeAsync(0);
    expect(resolved).toHaveBeenCalledOnce();
    await waiting;
    expect(nativeStatus.listeners.size).toBe(0);
  });

  it('stops waiting when a login as another account wakes the waits', async () => {
    vi.useFakeTimers();
    setVisibility('hidden');
    setNativeStatus('offline');
    const resolved = vi.fn();
    const waiting = (async () => {
      await waitToRetryGraphqlSoupWebSocket(10);
      resolved();
    })();
    await vi.advanceTimersByTimeAsync(1_000);
    expect(resolved).not.toHaveBeenCalled();

    const unsubscribes = nativeStatus.unsubscribes;
    wakeGraphqlSoupWebSocketRetries();
    await waiting;
    expect(resolved).toHaveBeenCalledOnce();
    expect(nativeStatus.listeners.size).toBe(0);
    expect(nativeStatus.unsubscribes).toBe(unsubscribes + 1);
    // A finished wait is not woken again: it would stop listening twice.
    wakeGraphqlSoupWebSocketRetries();
    expect(nativeStatus.unsubscribes).toBe(unsubscribes + 1);
  });

  it('does not treat the current native status as a reconnect opportunity', async () => {
    vi.useFakeTimers();
    const resolved = vi.fn();
    const waiting = waitToRetryGraphqlSoupWebSocket(10).then(resolved);
    await vi.advanceTimersByTimeAsync(0);
    expect(resolved).not.toHaveBeenCalled();

    dispatchEvent(new Event('online'));
    await waiting;
  });
});

describe('GraphQL Soup subscription lifecycle', () => {
  it('marks listener failures on the receipt span and continues delivery', () => {
    const failure = new Error('notification listener failed');
    const stopFailed = subscribeToGraphqlNotificationPatches(() => {
      throw failure;
    });
    const received = vi.fn();
    const stopReceived = subscribeToGraphqlNotificationPatches(received);
    const span = { error: vi.fn() };
    const patch = {
      __typename: 'GraphqlCacheDeletion' as const,
      graphqlTypeName: 'GraphqlNotification',
      entityId: 'synthetic-notification',
    };
    try {
      publishNotificationPatch(patch, span);
      expect(span.error).toHaveBeenCalledExactlyOnceWith(failure);
      expect(telemetryError).toHaveBeenCalledWith(failure, {
        surface: 'graphql-notifications',
      });
      expect(received).toHaveBeenCalledExactlyOnceWith(patch);
    } finally {
      stopFailed();
      stopReceived();
    }
  });

  it('keeps notification and activity updates active with or without a cache host', () => {
    const unsubscribes: Array<ReturnType<typeof vi.fn>> = [];
    type SubscriptionResult = { data?: unknown; hasNext?: boolean };
    const receive = new Map<unknown, (result: SubscriptionResult) => void>();
    const client = {
      query: vi.fn(),
      subscription: vi.fn((document) =>
        resultSource((next: (result: SubscriptionResult) => void) => {
          receive.set(document, next);
          const unsubscribe = vi.fn();
          unsubscribes.push(unsubscribe);
          return { unsubscribe };
        })
      ),
    };
    const lifecycle = createGraphqlSoupSubscriptionsLifecycle();
    const listener = vi.fn();
    const unregister = subscribeToGraphqlNotificationPatches(listener);
    for (const host of [
      { disabled: false, onCacheGenerationChanged: () => () => {} },
      { disabled: true },
      undefined,
    ]) {
      client.subscription.mockClear();
      lifecycle.replace(client as never, host as never);
      const documents = client.subscription.mock.calls.map(
        ([document]) => document
      );
      expect(documents).toContain(NotificationUpdatesDocument);
      expect(documents).toContain(ActivityUpdatesDocument);
      expect(documents).toContain(AiUsageUpdatesDocument);
      expect(documents.includes(SoupUpdatesDocument)).toBe(
        host?.disabled === false
      );
      expect(lifecycle.receivesSoupUpdates()).toBe(host?.disabled === false);
      expect(Boolean(lifecycle.soupSubscription())).toBe(
        host?.disabled === false
      );
      if (host?.disabled === false) {
        receive.get(SoupUpdatesDocument)?.({ hasNext: false });
        expect(lifecycle.soupSubscription()).toBeUndefined();
      }
      const patch = {
        __typename: 'GraphqlNewNotification',
        notification: { id: 'one' },
      };
      receive.get(NotificationUpdatesDocument)?.({
        data: { notificationUpdates: patch },
      });
      // Network receipt owns alerts; cache catch-up must never replay them.
      expect(listener).not.toHaveBeenCalled();
    }
    lifecycle.dispose();
    unregister();
    for (const unsubscribe of unsubscribes)
      expect(unsubscribe).toHaveBeenCalledOnce();
  });

  it('catches up after a lagged Soup stream ends and reattaches', () => {
    const receive = new Map<unknown, (result: { hasNext: boolean }) => void>();
    const client = {
      query: vi.fn(),
      subscription: vi.fn((document) =>
        resultSource((next: (result: { hasNext: boolean }) => void) => {
          receive.set(document, next);
          return { unsubscribe: vi.fn() };
        })
      ),
    };
    const lifecycle = createGraphqlSoupSubscriptionsLifecycle();
    lifecycle.replace(
      client as never,
      { disabled: false, onCacheGenerationChanged: () => () => {} } as never
    );
    expect(lifecycle.receivesSoupUpdates()).toBe(true);
    const reconnect = vi.spyOn(
      channelNotificationRefresh(client as never),
      'reconnect'
    );

    receive.get(SoupUpdatesDocument)?.({ hasNext: false });
    expect(lifecycle.receivesSoupUpdates()).toBe(false);
    expect(reconnect).toHaveBeenCalledTimes(1);
    setVisibility('visible');
    expect(lifecycle.receivesSoupUpdates()).toBe(true);
    expect(reconnect).toHaveBeenCalledTimes(2);
    lifecycle.dispose();
    expect(lifecycle.receivesSoupUpdates()).toBe(false);
  });
  it('refetches mounted call lists when a Soup update carries a call', async () => {
    const receive = new Map<unknown, (result: { data?: unknown }) => void>();
    const client = {
      query: vi.fn(),
      subscription: vi.fn((document) =>
        resultSource((next: (result: { data?: unknown }) => void) => {
          receive.set(document, next);
          return { unsubscribe: vi.fn() };
        })
      ),
    };
    const refresh = vi.fn(async () => {});
    const unregister = registerActiveGraphqlSoupQuery({
      isEnabled: () => true,
      refresh,
      input: () => ({ initial: { filters: {} } }),
    });
    const lifecycle = createGraphqlSoupSubscriptionsLifecycle();
    lifecycle.replace(
      client as never,
      { disabled: false, onCacheGenerationChanged: () => () => {} } as never
    );

    receive.get(SoupUpdatesDocument)?.({
      data: {
        soupUpdates: [
          {
            __typename: 'SoupUpdated',
            item: { __typename: 'GraphqlSoupCall', id: 'imported-call' },
          },
        ],
      },
    });
    await vi.waitFor(() => expect(refresh).toHaveBeenCalledOnce());

    lifecycle.dispose();
    unregister();
  });

  it('drops an item deleted elsewhere from cached search results, matched by type', () => {
    const receive = new Map<unknown, (result: { data?: unknown }) => void>();
    const client = {
      query: vi.fn(),
      subscription: vi.fn((document) =>
        resultSource((next: (result: { data?: unknown }) => void) => {
          receive.set(document, next);
          return { unsubscribe: vi.fn() };
        })
      ),
    };
    const searchKey = soupKeys.search({
      params: { page_size: 20 },
      body: { query: 'work left', match_type: 'partial' },
    }).queryKey;
    queryClient.setQueryData<SearchCache>(searchKey, {
      pages: [
        {
          results: [
            {
              type: 'document',
              document_id: 'trashed',
            } as UnifiedSearchResponseItem,
            {
              type: 'document',
              document_id: 'replacement',
            } as UnifiedSearchResponseItem,
            { type: 'chat', chat_id: 'trashed' } as UnifiedSearchResponseItem,
          ],
        },
      ],
      pageParams: [null],
    });
    const lifecycle = createGraphqlSoupSubscriptionsLifecycle();
    lifecycle.replace(
      client as never,
      { disabled: false, onCacheGenerationChanged: () => () => {} } as never
    );

    receive.get(SoupUpdatesDocument)?.({
      data: {
        soupUpdates: [
          {
            __typename: 'GraphqlCacheDeletion',
            graphqlTypeName: 'GraphqlSoupDocument',
            entityId: 'trashed',
          },
        ],
      },
    });

    expect(
      queryClient
        .getQueryData<SearchCache>(searchKey)
        ?.pages.flatMap((page) => page.results)
    ).toEqual([
      {
        type: 'document',
        document_id: 'replacement',
      } as UnifiedSearchResponseItem,
      { type: 'chat', chat_id: 'trashed' } as UnifiedSearchResponseItem,
    ]);

    lifecycle.dispose();
  });

  describe('a thread a restore brings back to Mail', () => {
    const threadDeletion = (threadId: string) => ({
      __typename: 'GraphqlCacheDeletion',
      graphqlTypeName: 'GraphqlSoupEmailThread',
      entityId: threadId,
    });
    const searchKey = soupKeys.search({
      params: { page_size: 20 },
      body: { query: 'invoice', match_type: 'partial' },
    }).queryKey;
    const searchedThreads = () =>
      queryClient
        .getQueryData<SearchCache>(searchKey)
        ?.pages.flatMap((page) =>
          page.results.flatMap((result) =>
            result.type === 'email' ? [result.thread_id] : []
          )
        );
    /** Mail's search lists 'one' and 'two'; Undo restores 'one'. */
    function searchWithRestore() {
      queryClient.setQueryData<SearchCache>(searchKey, {
        pages: [
          {
            results: ['one', 'two'].map(
              (id) =>
                ({
                  type: 'email',
                  id,
                  thread_id: id,
                }) as UnifiedSearchResponseItem
            ),
          },
        ],
        pageParams: [null],
      });
      const restore = holdEmailRestore(emailFolderWrite(), ['one']);
      onTestFinished(restore.release);
      return restore;
    }
    function connect(soupUpdates: Source<unknown>) {
      const client = {
        query: vi.fn(),
        subscription: vi.fn((document) =>
          document === SoupUpdatesDocument
            ? soupUpdates
            : resultSource(() => ({ unsubscribe: vi.fn() }))
        ),
      };
      const lifecycle = createGraphqlSoupSubscriptionsLifecycle();
      lifecycle.replace(
        client as never,
        { disabled: false, onCacheGenerationChanged: () => () => {} } as never
      );
      onTestFinished(lifecycle.dispose);
    }

    // A slow cache hands on the Trash's deletion, which reached the socket
    // before the Undo, after the Undo put the thread back in the searches.
    it("keeps it in cached search results when its Trash's deletion lands after the restore began", () => {
      const restore = searchWithRestore();
      const frames = makeSubject<unknown>();
      connect(frames.source);

      frames.next({
        data: { soupUpdates: [threadDeletion('one'), threadDeletion('two')] },
      });
      expect(searchedThreads()).toEqual(['one']);

      restore.release();
      frames.next({ data: { soupUpdates: [threadDeletion('one')] } });
      expect(searchedThreads()).toEqual([]);
    });

    /** What the restore deletion exchange passes on for a deletion of 'one'
     * that arrives during `restore`, once the restore is answered and the
     * primary no longer has the thread: held back, as a slow cache holds it. */
    async function confirmedDeletion(
      restore: ReturnType<typeof holdEmailRestore>
    ) {
      const frames = makeSubject<{ data: { soupUpdates: unknown[] } }>();
      const transport: Exchange = () => (operations$) => {
        const operations = pipe(operations$, share);
        return merge([
          pipe(
            operations,
            filter((operation) => operation.kind === 'query'),
            map((operation) =>
              makeResult(operation, {
                data: { user: { id: 'user', soupEntity: null } },
              })
            )
          ),
          pipe(
            operations,
            filter((operation) => operation.kind === 'subscription'),
            mergeMap((operation) =>
              pipe(
                frames.source,
                map((payload) => makeResult(operation, payload))
              )
            )
          ),
        ]);
      };
      const restoreExchangeClient = createClient({
        url: 'http://localhost/graphql',
        exchanges: [createEmailRestoreDeletionExchange(), transport],
      });
      const passedOn: unknown[] = [];
      const { unsubscribe } = pipe(
        restoreExchangeClient.subscription(SoupUpdatesDocument, {}),
        subscribe((result) => passedOn.push(result))
      );
      onTestFinished(unsubscribe);
      frames.next({ data: { soupUpdates: [threadDeletion('one')] } });
      restore.settle(['one']);
      await vi.waitFor(() => expect(passedOn).toHaveLength(2));
      return passedOn[1];
    }

    it('drops it when its deletion arrives during the restore and the primary no longer has it', async () => {
      const restore = searchWithRestore();
      const socket = makeSubject<unknown>();
      connect(socket.source);
      const deletion = await confirmedDeletion(restore);

      socket.next(deletion);
      expect(searchedThreads()).toEqual(['two']);
    });

    it('keeps it when a later Undo brought it back before that deletion reached the searches', async () => {
      const restore = searchWithRestore();
      const socket = makeSubject<unknown>();
      connect(socket.source);
      const deletion = await confirmedDeletion(restore);
      // Trashed again, then brought back again.
      restore.release();
      const later = holdEmailRestore(emailFolderWrite(), ['one']);
      onTestFinished(later.release);

      socket.next(deletion);
      expect(searchedThreads()).toEqual(['one', 'two']);
    });
  });

  it('leaves a search with nothing to remove untouched, invalidation included', () => {
    const receive = new Map<unknown, (result: { data?: unknown }) => void>();
    const client = {
      query: vi.fn(),
      subscription: vi.fn((document) =>
        resultSource((next: (result: { data?: unknown }) => void) => {
          receive.set(document, next);
          return { unsubscribe: vi.fn() };
        })
      ),
    };
    const searchKey = soupKeys.search({
      params: { page_size: 20 },
      body: { query: 'budget', match_type: 'partial' },
    }).queryKey;
    queryClient.setQueryData<SearchCache>(searchKey, {
      pages: [
        {
          results: [
            {
              type: 'document',
              document_id: 'budget',
            } as UnifiedSearchResponseItem,
          ],
        },
      ],
      pageParams: [null],
    });
    queryClient.invalidateQueries({ queryKey: searchKey, refetchType: 'none' });
    const lifecycle = createGraphqlSoupSubscriptionsLifecycle();
    lifecycle.replace(
      client as never,
      { disabled: false, onCacheGenerationChanged: () => () => {} } as never
    );

    receive.get(SoupUpdatesDocument)?.({
      data: {
        soupUpdates: [
          {
            __typename: 'GraphqlCacheDeletion',
            graphqlTypeName: 'GraphqlSoupDocument',
            entityId: 'trashed',
          },
        ],
      },
    });

    expect(queryClient.getQueryState(searchKey)).toMatchObject({
      isInvalidated: true,
      dataUpdateCount: 1,
    });

    lifecycle.dispose();
  });

  it('keeps a search in flight running and drops the item from its answer', async () => {
    const receive = new Map<unknown, (result: { data?: unknown }) => void>();
    const client = {
      query: vi.fn(),
      subscription: vi.fn((document) =>
        resultSource((next: (result: { data?: unknown }) => void) => {
          receive.set(document, next);
          return { unsubscribe: vi.fn() };
        })
      ),
    };
    const searchKey = soupKeys.search({
      params: { page_size: 20 },
      body: { query: 'draft plan', match_type: 'partial' },
    }).queryKey;
    let answer: (page: SearchPage) => void = () => {};
    const searching = queryClient.fetchInfiniteQuery({
      queryKey: searchKey,
      queryFn: () =>
        new Promise<SearchPage>((resolve) => {
          answer = resolve;
        }),
      initialPageParam: null,
    });
    const lifecycle = createGraphqlSoupSubscriptionsLifecycle();
    lifecycle.replace(
      client as never,
      { disabled: false, onCacheGenerationChanged: () => () => {} } as never
    );

    receive.get(SoupUpdatesDocument)?.({
      data: {
        soupUpdates: [
          {
            __typename: 'GraphqlCacheDeletion',
            graphqlTypeName: 'GraphqlSoupDocument',
            entityId: 'trashed',
          },
        ],
      },
    });
    // The answer was read before the deletion reached the index.
    answer({
      results: [
        {
          type: 'document',
          document_id: 'trashed',
        } as UnifiedSearchResponseItem,
        { type: 'document', document_id: 'live' } as UnifiedSearchResponseItem,
      ],
    });
    await searching;

    expect(
      queryClient
        .getQueryData<SearchCache>(searchKey)
        ?.pages.flatMap((page) => page.results)
    ).toEqual([
      { type: 'document', document_id: 'live' } as UnifiedSearchResponseItem,
    ]);

    lifecycle.dispose();
  });

  it('keeps an item deleted elsewhere out of a search whose next page was loading', async () => {
    const receive = new Map<unknown, (result: { data?: unknown }) => void>();
    const client = {
      query: vi.fn(),
      subscription: vi.fn((document) =>
        resultSource((next: (result: { data?: unknown }) => void) => {
          receive.set(document, next);
          return { unsubscribe: vi.fn() };
        })
      ),
    };
    const searchKey = soupKeys.search({
      params: { page_size: 20 },
      body: { query: 'quarterly', match_type: 'partial' },
    }).queryKey;
    let answerNextPage: (page: SearchPage) => void = () => {};
    const observer = new InfiniteQueryObserver(queryClient, {
      queryKey: searchKey,
      queryFn: ({ pageParam }: { pageParam: string | null }) =>
        pageParam === null
          ? Promise.resolve<SearchPage>({
              results: [
                {
                  type: 'document',
                  document_id: 'trashed',
                } as UnifiedSearchResponseItem,
                {
                  type: 'document',
                  document_id: 'kept',
                } as UnifiedSearchResponseItem,
              ],
            })
          : new Promise<SearchPage>((resolve) => {
              answerNextPage = resolve;
            }),
      initialPageParam: null as string | null,
      getNextPageParam: (_lastPage: SearchPage, pages: SearchPage[]) =>
        pages.length === 1 ? 'page-2' : undefined,
    });
    const stopObserving = observer.subscribe(() => {});
    await vi.waitFor(() =>
      expect(observer.getCurrentResult().isSuccess).toBe(true)
    );
    const loadingMore = observer.fetchNextPage();
    const lifecycle = createGraphqlSoupSubscriptionsLifecycle();
    lifecycle.replace(
      client as never,
      { disabled: false, onCacheGenerationChanged: () => () => {} } as never
    );

    receive.get(SoupUpdatesDocument)?.({
      data: {
        soupUpdates: [
          {
            __typename: 'GraphqlCacheDeletion',
            graphqlTypeName: 'GraphqlSoupDocument',
            entityId: 'trashed',
          },
        ],
      },
    });
    answerNextPage({
      results: [
        {
          type: 'document',
          document_id: 'page-two',
        } as UnifiedSearchResponseItem,
      ],
    });
    await loadingMore;

    expect(
      queryClient
        .getQueryData<SearchCache>(searchKey)
        ?.pages.flatMap((page) => page.results)
    ).toEqual([
      { type: 'document', document_id: 'kept' } as UnifiedSearchResponseItem,
      {
        type: 'document',
        document_id: 'page-two',
      } as UnifiedSearchResponseItem,
    ]);

    stopObserving();
    lifecycle.dispose();
  });

  /** Where in its spread the catch-up starts: 0 is the earliest moment. */
  function spreadAt(fraction: number) {
    const random = vi.spyOn(Math, 'random').mockReturnValue(fraction);
    onTestFinished(() => random.mockRestore());
  }

  /** A mounted list: what it filters on, and spies on the reads it can do. */
  function mountList(initial: unknown) {
    const list = {
      refresh: vi.fn(async () => {}),
      refreshFirstPage: vi.fn(async () => true),
    };
    onTestFinished(
      registerActiveGraphqlSoupQuery({
        isEnabled: () => true,
        // The cache keeps the list current while updates reach it.
        cacheMaintained: () => true,
        input: () => ({ initial }),
        ...list,
      })
    );
    return list;
  }

  const MAIL_HOST = {
    disabled: false,
    onCacheGenerationChanged: () => () => {},
  } as never;

  /** A client whose subscriptions hand their result callbacks to `receive`. */
  function subscriptionClient() {
    const receive: Array<
      (result: { data?: unknown; error?: unknown; hasNext?: boolean }) => void
    > = [];
    const client = {
      query: vi.fn(),
      subscription: vi.fn(() =>
        resultSource(
          vi.fn((next) => {
            receive.push(next);
            return { unsubscribe: vi.fn() };
          })
        )
      ),
    };
    return { client: client as never, receive };
  }

  /** The socket drops and comes back: the end of a break in updates. */
  function reconnect(lifecycle: {
    socketClosed(): void;
    socketConnected(): void;
  }) {
    lifecycle.socketClosed();
    lifecycle.socketConnected();
  }

  it('rereads mounted queries on reconnect and catches up session lists after Soup registers', async () => {
    vi.useFakeTimers();
    spreadAt(0);
    const { client, receive } = subscriptionClient();
    const sessions = mountList({
      filters: { agentSessionFilter: { literal: { include: true } } },
    });
    const unrelated = mountList({
      filters: { documentFilter: { literal: { subType: 'TASK' } } },
    });
    const onUpdatesMissed = vi.fn();
    const lifecycle = createGraphqlSoupSubscriptionsLifecycle({
      onUpdatesMissed,
    });
    lifecycle.replace(client, MAIL_HOST);
    lifecycle.socketConnected();
    const ready = { data: { soupUpdates: [] }, hasNext: true };
    receive[1](ready);
    await vi.advanceTimersByTimeAsync(SUBSCRIBE_REGISTRATION_MS);
    expect(onUpdatesMissed).not.toHaveBeenCalled();
    expect(sessions.refresh).not.toHaveBeenCalled();

    reconnect(lifecycle);
    await vi.advanceTimersByTimeAsync(SUBSCRIBE_REGISTRATION_MS);
    expect(onUpdatesMissed).toHaveBeenCalledOnce();
    expect(sessions.refresh).not.toHaveBeenCalled();
    sessions.refresh.mockRejectedValueOnce(new Error('temporary outage'));
    receive[1](ready);
    await vi.advanceTimersByTimeAsync(0);
    expect(sessions.refresh).toHaveBeenCalledTimes(2);
    expect(unrelated.refresh).not.toHaveBeenCalled();
    receive[1](ready);
    await vi.advanceTimersByTimeAsync(0);
    expect(sessions.refresh).toHaveBeenCalledTimes(2);
    expect(onUpdatesMissed).toHaveBeenCalledOnce();
    lifecycle.dispose();
  });

  it('reads the first page of each mounted mail list once the server listens after a reconnect', async () => {
    vi.useFakeTimers();
    spreadAt(0);
    spans.length = 0;
    const { client } = subscriptionClient();
    const inbox = mountList({
      filters: { emailFilter: { tree: { literal: { importance: true } } } },
      emailView: 'INBOX',
    });
    const pdfs = mountList({
      filters: { emailFilter: { tree: { literal: { attachment: 'pdf' } } } },
      emailView: 'ALL',
    });
    const tasks = mountList({
      filters: { documentFilter: { literal: { subType: 'TASK' } } },
    });
    const lifecycle = createGraphqlSoupSubscriptionsLifecycle();
    lifecycle.replace(client, MAIL_HOST);

    // The first connection and a cache resume (which reads every query
    // itself) miss nothing a catch-up would find.
    lifecycle.socketConnected();
    lifecycle.connected();
    await vi.advanceTimersByTimeAsync(SUBSCRIBE_REGISTRATION_MS);
    expect(inbox.refreshFirstPage).not.toHaveBeenCalled();

    reconnect(lifecycle);
    await vi.advanceTimersByTimeAsync(SUBSCRIBE_REGISTRATION_MS - 1);
    expect(inbox.refreshFirstPage).not.toHaveBeenCalled();
    await vi.advanceTimersByTimeAsync(1);

    expect(inbox.refreshFirstPage).toHaveBeenCalledOnce();
    expect(pdfs.refreshFirstPage).toHaveBeenCalledOnce();
    for (const list of [inbox, pdfs])
      expect(list.refresh).not.toHaveBeenCalled();
    expect(tasks.refreshFirstPage).not.toHaveBeenCalled();
    expect(spans).toHaveLength(1);
    expect(spans[0]?.name).toBe('email.lists.catch_up');
    expect(spans[0]?.attrs.get('email.catch_up.reason')).toBe('reconnect');
    expect(spans[0]?.attrs.get('email.catch_up.lists')).toBe(2);
    lifecycle.dispose();
  });

  it('catches mail up once, after the last of several breaks that end close together', async () => {
    vi.useFakeTimers();
    spreadAt(0);
    spans.length = 0;
    const { client } = subscriptionClient();
    const inbox = mountList({ emailView: 'INBOX' });
    const lifecycle = createGraphqlSoupSubscriptionsLifecycle();
    lifecycle.replace(client, MAIL_HOST);
    lifecycle.socketConnected();

    for (let flap = 0; flap < 3; flap += 1) {
      reconnect(lifecycle);
      await vi.advanceTimersByTimeAsync(SUBSCRIBE_REGISTRATION_MS / 2);
    }
    expect(inbox.refreshFirstPage).not.toHaveBeenCalled();
    await vi.advanceTimersByTimeAsync(SUBSCRIBE_REGISTRATION_MS / 2 - 1);
    expect(inbox.refreshFirstPage).not.toHaveBeenCalled();
    await vi.advanceTimersByTimeAsync(1);
    expect(inbox.refreshFirstPage).toHaveBeenCalledOnce();
    await vi.advanceTimersByTimeAsync(SUBSCRIBE_REGISTRATION_MS);
    expect(inbox.refreshFirstPage).toHaveBeenCalledOnce();
    expect(spans).toHaveLength(1);
    lifecycle.dispose();
  });

  it('catches mail up once more after a pass that breaks end during', async () => {
    vi.useFakeTimers();
    spreadAt(0);
    spans.length = 0;
    const { client } = subscriptionClient();
    let release = () => {};
    const inbox = mountList({ emailView: 'INBOX' });
    inbox.refreshFirstPage.mockImplementationOnce(
      () => new Promise<boolean>((resolve) => (release = () => resolve(true)))
    );
    const lifecycle = createGraphqlSoupSubscriptionsLifecycle();
    lifecycle.replace(client, MAIL_HOST);
    lifecycle.socketConnected();
    reconnect(lifecycle);
    await vi.advanceTimersByTimeAsync(SUBSCRIBE_REGISTRATION_MS);
    expect(inbox.refreshFirstPage).toHaveBeenCalledOnce();

    // Two more breaks end while that pass reads: one pass follows it.
    for (let late = 0; late < 2; late += 1) {
      reconnect(lifecycle);
      await vi.advanceTimersByTimeAsync(SUBSCRIBE_REGISTRATION_MS);
    }
    expect(inbox.refreshFirstPage).toHaveBeenCalledOnce();

    release();
    await vi.advanceTimersByTimeAsync(0);
    expect(inbox.refreshFirstPage).toHaveBeenCalledTimes(2);
    expect(spans).toHaveLength(2);
    lifecycle.dispose();
  });

  it('waits for a hidden tab to show before catching mail up', async () => {
    vi.useFakeTimers();
    spreadAt(0);
    const { client } = subscriptionClient();
    const inbox = mountList({ emailView: 'INBOX' });
    const lifecycle = createGraphqlSoupSubscriptionsLifecycle();
    lifecycle.replace(client, MAIL_HOST);
    lifecycle.socketConnected();

    setVisibility('hidden');
    reconnect(lifecycle);
    await vi.advanceTimersByTimeAsync(SUBSCRIBE_REGISTRATION_MS);
    expect(inbox.refreshFirstPage).not.toHaveBeenCalled();

    setVisibility('visible');
    await vi.advanceTimersByTimeAsync(0);
    expect(inbox.refreshFirstPage).toHaveBeenCalledOnce();
    lifecycle.dispose();
  });

  it('reads every mounted query again once the server listens after a reconnect, never on the first connection', async () => {
    vi.useFakeTimers();
    spreadAt(0);
    const { client } = subscriptionClient();
    const onUpdatesMissed = vi.fn();
    const lifecycle = createGraphqlSoupSubscriptionsLifecycle({
      onUpdatesMissed,
    });
    lifecycle.replace(client, MAIL_HOST);
    lifecycle.socketConnected();
    lifecycle.connected();
    await vi.advanceTimersByTimeAsync(
      SUBSCRIBE_REGISTRATION_MS + MISSED_UPDATES_SPREAD_MS
    );
    expect(onUpdatesMissed).not.toHaveBeenCalled();

    reconnect(lifecycle);
    await vi.advanceTimersByTimeAsync(SUBSCRIBE_REGISTRATION_MS - 1);
    expect(onUpdatesMissed).not.toHaveBeenCalled();
    await vi.advanceTimersByTimeAsync(1);
    expect(onUpdatesMissed).toHaveBeenCalledOnce();

    // Updates flowing again read nothing more.
    await vi.advanceTimersByTimeAsync(60_000);
    expect(onUpdatesMissed).toHaveBeenCalledOnce();
    lifecycle.dispose();
  });

  it('waits for a subscription set reattached during the wait before reading', async () => {
    vi.useFakeTimers();
    spreadAt(0);
    const { client, receive } = subscriptionClient();
    const onUpdatesMissed = vi.fn();
    const lifecycle = createGraphqlSoupSubscriptionsLifecycle({
      onUpdatesMissed,
    });
    lifecycle.replace(client, MAIL_HOST);
    lifecycle.socketConnected();
    reconnect(lifecycle);
    await vi.advanceTimersByTimeAsync(SUBSCRIBE_REGISTRATION_MS / 2);

    // A subscription ends on the open socket and the set reattaches.
    receive[1]?.({ hasNext: false });
    setVisibility('visible');
    await vi.advanceTimersByTimeAsync(SUBSCRIBE_REGISTRATION_MS - 1);
    expect(onUpdatesMissed).not.toHaveBeenCalled();
    await vi.advanceTimersByTimeAsync(1);
    expect(onUpdatesMissed).toHaveBeenCalledOnce();
    lifecycle.dispose();
  });

  it('reads after a set reattached while a read waited for a hidden tab, and after any reattach', async () => {
    vi.useFakeTimers();
    spreadAt(0);
    const { client, receive } = subscriptionClient();
    const onUpdatesMissed = vi.fn();
    const lifecycle = createGraphqlSoupSubscriptionsLifecycle({
      onUpdatesMissed,
    });
    lifecycle.replace(client, MAIL_HOST);
    lifecycle.socketConnected();
    setVisibility('hidden');
    reconnect(lifecycle);
    await vi.advanceTimersByTimeAsync(SUBSCRIBE_REGISTRATION_MS);
    expect(onUpdatesMissed).not.toHaveBeenCalled();

    // Still hidden, a subscription ends and coming online reattaches it.
    receive[1]?.({ hasNext: false });
    dispatchEvent(new Event('online'));
    setVisibility('visible');
    await vi.advanceTimersByTimeAsync(SUBSCRIBE_REGISTRATION_MS - 1);
    expect(onUpdatesMissed).not.toHaveBeenCalled();
    await vi.advanceTimersByTimeAsync(1);
    expect(onUpdatesMissed).toHaveBeenCalledOnce();

    // A reattach with no break before it reads what the ended set missed.
    receive.at(-1)?.({ hasNext: false });
    dispatchEvent(new Event('online'));
    await vi.advanceTimersByTimeAsync(SUBSCRIBE_REGISTRATION_MS);
    expect(onUpdatesMissed).toHaveBeenCalledTimes(2);
    lifecycle.dispose();
  });

  it('reads after the set that showing the tab reattaches, not before it', async () => {
    vi.useFakeTimers();
    spreadAt(0);
    const { client, receive } = subscriptionClient();
    const onUpdatesMissed = vi.fn();
    const lifecycle = createGraphqlSoupSubscriptionsLifecycle({
      onUpdatesMissed,
    });
    lifecycle.replace(client, MAIL_HOST);
    lifecycle.socketConnected();
    setVisibility('hidden');
    reconnect(lifecycle);
    await vi.advanceTimersByTimeAsync(SUBSCRIBE_REGISTRATION_MS);
    receive[1]?.({ hasNext: false });

    // Showing the tab both releases the held read and reattaches the set.
    setVisibility('visible');
    await vi.advanceTimersByTimeAsync(0);
    expect(onUpdatesMissed).not.toHaveBeenCalled();
    await vi.advanceTimersByTimeAsync(SUBSCRIBE_REGISTRATION_MS);
    expect(onUpdatesMissed).toHaveBeenCalledOnce();
    lifecycle.dispose();
  });

  it('spreads the read over the window after the server listens', async () => {
    vi.useFakeTimers();
    spreadAt(0.5);
    const { client } = subscriptionClient();
    const onUpdatesMissed = vi.fn();
    const lifecycle = createGraphqlSoupSubscriptionsLifecycle({
      onUpdatesMissed,
    });
    lifecycle.replace(client, MAIL_HOST);
    lifecycle.socketConnected();
    reconnect(lifecycle);
    await vi.advanceTimersByTimeAsync(
      SUBSCRIBE_REGISTRATION_MS + MISSED_UPDATES_SPREAD_MS / 2 - 1
    );
    expect(onUpdatesMissed).not.toHaveBeenCalled();
    await vi.advanceTimersByTimeAsync(1);
    expect(onUpdatesMissed).toHaveBeenCalledOnce();
    lifecycle.dispose();
  });

  it('reads once after the last of several breaks that end close together', async () => {
    vi.useFakeTimers();
    spreadAt(0);
    const { client } = subscriptionClient();
    const onUpdatesMissed = vi.fn();
    const lifecycle = createGraphqlSoupSubscriptionsLifecycle({
      onUpdatesMissed,
    });
    lifecycle.replace(client, MAIL_HOST);
    lifecycle.socketConnected();
    for (let flap = 0; flap < 3; flap += 1) {
      reconnect(lifecycle);
      await vi.advanceTimersByTimeAsync(SUBSCRIBE_REGISTRATION_MS / 2);
    }
    expect(onUpdatesMissed).not.toHaveBeenCalled();
    await vi.advanceTimersByTimeAsync(SUBSCRIBE_REGISTRATION_MS / 2);
    expect(onUpdatesMissed).toHaveBeenCalledOnce();
    lifecycle.dispose();
  });

  it('reads nothing for a break the socket closes again during, or after disposal', async () => {
    vi.useFakeTimers();
    spreadAt(0);
    const { client } = subscriptionClient();
    const onUpdatesMissed = vi.fn();
    const lifecycle = createGraphqlSoupSubscriptionsLifecycle({
      onUpdatesMissed,
    });
    lifecycle.replace(client, MAIL_HOST);
    lifecycle.socketConnected();
    reconnect(lifecycle);
    // Down again before the server listened: its own reconnect reads.
    lifecycle.socketClosed();
    await vi.advanceTimersByTimeAsync(SUBSCRIBE_REGISTRATION_MS * 3);
    expect(onUpdatesMissed).not.toHaveBeenCalled();

    lifecycle.socketConnected();
    lifecycle.dispose();
    await vi.advanceTimersByTimeAsync(SUBSCRIBE_REGISTRATION_MS * 3);
    expect(onUpdatesMissed).not.toHaveBeenCalled();
  });

  it('waits for a hidden tab to show before reading what it missed', async () => {
    vi.useFakeTimers();
    spreadAt(0);
    const { client } = subscriptionClient();
    const onUpdatesMissed = vi.fn();
    const lifecycle = createGraphqlSoupSubscriptionsLifecycle({
      onUpdatesMissed,
    });
    lifecycle.replace(client, MAIL_HOST);
    lifecycle.socketConnected();

    setVisibility('hidden');
    reconnect(lifecycle);
    await vi.advanceTimersByTimeAsync(SUBSCRIBE_REGISTRATION_MS);
    expect(onUpdatesMissed).not.toHaveBeenCalled();

    setVisibility('visible');
    await vi.advanceTimersByTimeAsync(0);
    expect(onUpdatesMissed).toHaveBeenCalledOnce();
    lifecycle.dispose();
  });

  it('catches mail up when an ended subscription set reattaches on a socket that stayed open', async () => {
    vi.useFakeTimers();
    spreadAt(0);
    spans.length = 0;
    const { client, receive } = subscriptionClient();
    const inbox = mountList({ emailView: 'INBOX' });
    const lifecycle = createGraphqlSoupSubscriptionsLifecycle();
    lifecycle.replace(client, MAIL_HOST);
    lifecycle.socketConnected();

    // Returning to the app while updates kept arriving reads nothing.
    setVisibility('visible');
    dispatchEvent(new Event('online'));
    await vi.advanceTimersByTimeAsync(SUBSCRIBE_REGISTRATION_MS);
    expect(inbox.refreshFirstPage).not.toHaveBeenCalled();

    receive[1]?.({ hasNext: false });
    setVisibility('visible');
    await vi.advanceTimersByTimeAsync(SUBSCRIBE_REGISTRATION_MS);
    expect(inbox.refreshFirstPage).toHaveBeenCalledOnce();
    expect(spans[0]?.attrs.get('email.catch_up.reason')).toBe('reattach');
    expect(spans[0]?.attrs.get('email.catch_up.lists')).toBe(1);

    // With the socket down, its reconnect is what catches mail up.
    lifecycle.socketClosed();
    receive[4]?.({ hasNext: false });
    setVisibility('visible');
    await vi.advanceTimersByTimeAsync(SUBSCRIBE_REGISTRATION_MS);
    expect(inbox.refreshFirstPage).toHaveBeenCalledOnce();
    lifecycle.socketConnected();
    await vi.advanceTimersByTimeAsync(SUBSCRIBE_REGISTRATION_MS);
    expect(inbox.refreshFirstPage).toHaveBeenCalledTimes(2);
    expect(spans[1]?.attrs.get('email.catch_up.reason')).toBe('reconnect');
    lifecycle.dispose();
  });

  it('lets the next break catch mail up when a pass never answers', async () => {
    vi.useFakeTimers();
    spreadAt(0);
    spans.length = 0;
    const { client } = subscriptionClient();
    const inbox = mountList({ emailView: 'INBOX' });
    inbox.refreshFirstPage.mockImplementationOnce(
      () => new Promise<boolean>(() => {})
    );
    const lifecycle = createGraphqlSoupSubscriptionsLifecycle();
    lifecycle.replace(client, MAIL_HOST);
    lifecycle.socketConnected();

    reconnect(lifecycle);
    await vi.advanceTimersByTimeAsync(SUBSCRIBE_REGISTRATION_MS);
    reconnect(lifecycle);
    await vi.advanceTimersByTimeAsync(SUBSCRIBE_REGISTRATION_MS);
    expect(inbox.refreshFirstPage).toHaveBeenCalledOnce();

    await vi.advanceTimersByTimeAsync(MAIL_CATCH_UP_DEADLINE_MS);
    expect(spans[0]?.attrs.get('email.catch_up.timed_out')).toBe(true);
    expect(inbox.refreshFirstPage).toHaveBeenCalledTimes(2);
    lifecycle.dispose();
  });

  it('spreads the catch-up over the few seconds after the server listens', async () => {
    vi.useFakeTimers();
    spreadAt(0.5);
    const { client } = subscriptionClient();
    const inbox = mountList({ emailView: 'INBOX' });
    const lifecycle = createGraphqlSoupSubscriptionsLifecycle();
    lifecycle.replace(client, MAIL_HOST);
    lifecycle.socketConnected();

    reconnect(lifecycle);
    const at = SUBSCRIBE_REGISTRATION_MS + MAIL_CATCH_UP_SPREAD_MS / 2;
    await vi.advanceTimersByTimeAsync(at - 1);
    expect(inbox.refreshFirstPage).not.toHaveBeenCalled();
    await vi.advanceTimersByTimeAsync(1);
    expect(inbox.refreshFirstPage).toHaveBeenCalledOnce();
    lifecycle.dispose();
  });

  it('tries a pass whose read failed once more for that break', async () => {
    vi.useFakeTimers();
    spreadAt(0);
    spans.length = 0;
    const { client } = subscriptionClient();
    const inbox = mountList({ emailView: 'INBOX' });
    inbox.refreshFirstPage.mockRejectedValue(new Error('offline'));
    const consoleError = vi
      .spyOn(console, 'error')
      .mockImplementation(() => {});
    onTestFinished(() => consoleError.mockRestore());
    const lifecycle = createGraphqlSoupSubscriptionsLifecycle();
    lifecycle.replace(client, MAIL_HOST);
    lifecycle.socketConnected();

    reconnect(lifecycle);
    await vi.advanceTimersByTimeAsync(SUBSCRIBE_REGISTRATION_MS);
    expect(inbox.refreshFirstPage).toHaveBeenCalledOnce();
    expect(spans[0]?.attrs.get('email.catch_up.failed')).toBe(1);

    await vi.advanceTimersByTimeAsync(MAIL_CATCH_UP_RETRY_MS);
    expect(inbox.refreshFirstPage).toHaveBeenCalledTimes(2);
    expect(spans[1]?.attrs.get('email.catch_up.reason')).toBe('retry');

    // One retry per break: the next comes with the next break.
    await vi.advanceTimersByTimeAsync(MAIL_CATCH_UP_RETRY_MS * 2);
    expect(inbox.refreshFirstPage).toHaveBeenCalledTimes(2);
    lifecycle.dispose();
  });

  it('keeps the pass of a later break when an earlier pass times out', async () => {
    vi.useFakeTimers();
    spreadAt(0);
    spans.length = 0;
    const { client } = subscriptionClient();
    const inbox = mountList({ emailView: 'INBOX' });
    inbox.refreshFirstPage.mockImplementationOnce(
      () => new Promise<boolean>(() => {})
    );
    const lifecycle = createGraphqlSoupSubscriptionsLifecycle();
    lifecycle.replace(client, MAIL_HOST);
    lifecycle.socketConnected();

    reconnect(lifecycle);
    await vi.advanceTimersByTimeAsync(SUBSCRIBE_REGISTRATION_MS);
    expect(inbox.refreshFirstPage).toHaveBeenCalledOnce();
    // The next break ends a second before the first pass gives up.
    await vi.advanceTimersByTimeAsync(MAIL_CATCH_UP_DEADLINE_MS - 1_000);
    reconnect(lifecycle);
    await vi.advanceTimersByTimeAsync(SUBSCRIBE_REGISTRATION_MS);

    expect(inbox.refreshFirstPage).toHaveBeenCalledTimes(2);
    expect(spans[1]?.attrs.get('email.catch_up.reason')).toBe('reconnect');
    lifecycle.dispose();
  });

  it('leaves a later break the pass a hidden tab holds when an earlier pass times out', async () => {
    vi.useFakeTimers();
    spreadAt(0);
    spans.length = 0;
    const { client } = subscriptionClient();
    const inbox = mountList({ emailView: 'INBOX' });
    inbox.refreshFirstPage.mockImplementationOnce(
      () => new Promise<boolean>(() => {})
    );
    const lifecycle = createGraphqlSoupSubscriptionsLifecycle();
    lifecycle.replace(client, MAIL_HOST);
    lifecycle.socketConnected();

    reconnect(lifecycle);
    await vi.advanceTimersByTimeAsync(SUBSCRIBE_REGISTRATION_MS);
    expect(inbox.refreshFirstPage).toHaveBeenCalledOnce();
    setVisibility('hidden');
    reconnect(lifecycle);
    await vi.advanceTimersByTimeAsync(MAIL_CATCH_UP_DEADLINE_MS);
    setVisibility('visible');
    await vi.advanceTimersByTimeAsync(0);

    expect(inbox.refreshFirstPage).toHaveBeenCalledTimes(2);
    expect(
      spans.map((span) => span.attrs.get('email.catch_up.reason'))
    ).toEqual(['reconnect', 'reconnect']);
    await vi.advanceTimersByTimeAsync(MAIL_CATCH_UP_RETRY_MS);
    expect(inbox.refreshFirstPage).toHaveBeenCalledTimes(2);
    lifecycle.dispose();
  });

  it('runs a pass a hidden tab held for an earlier break only once the next break is ready', async () => {
    vi.useFakeTimers();
    spreadAt(0);
    const { client } = subscriptionClient();
    const inbox = mountList({ emailView: 'INBOX' });
    const lifecycle = createGraphqlSoupSubscriptionsLifecycle();
    lifecycle.replace(client, MAIL_HOST);
    lifecycle.socketConnected();

    setVisibility('hidden');
    reconnect(lifecycle);
    await vi.advanceTimersByTimeAsync(SUBSCRIBE_REGISTRATION_MS);
    lifecycle.socketClosed();
    lifecycle.socketConnected();
    setVisibility('visible');
    await vi.advanceTimersByTimeAsync(0);
    expect(inbox.refreshFirstPage).not.toHaveBeenCalled();

    await vi.advanceTimersByTimeAsync(SUBSCRIBE_REGISTRATION_MS);
    expect(inbox.refreshFirstPage).toHaveBeenCalledOnce();
    lifecycle.dispose();
  });

  it('starts a pass that waited behind another only once the latest break is ready', async () => {
    vi.useFakeTimers();
    spreadAt(0);
    const { client, receive } = subscriptionClient();
    const inbox = mountList({ emailView: 'INBOX' });
    let finish!: (read: boolean) => void;
    inbox.refreshFirstPage.mockImplementationOnce(
      () => new Promise<boolean>((resolve) => (finish = resolve))
    );
    const lifecycle = createGraphqlSoupSubscriptionsLifecycle();
    lifecycle.replace(client, MAIL_HOST);
    lifecycle.socketConnected();

    reconnect(lifecycle);
    await vi.advanceTimersByTimeAsync(SUBSCRIBE_REGISTRATION_MS);
    expect(inbox.refreshFirstPage).toHaveBeenCalledOnce();
    // One break ends and waits behind the pass; then the subscriptions
    // reattach on the open socket, and the server listens again later.
    reconnect(lifecycle);
    await vi.advanceTimersByTimeAsync(SUBSCRIBE_REGISTRATION_MS);
    receive[1]?.({ hasNext: false });
    setVisibility('visible');
    finish(true);
    await vi.advanceTimersByTimeAsync(0);
    expect(inbox.refreshFirstPage).toHaveBeenCalledOnce();

    await vi.advanceTimersByTimeAsync(SUBSCRIBE_REGISTRATION_MS);
    expect(inbox.refreshFirstPage).toHaveBeenCalledTimes(2);
    lifecycle.dispose();
  });

  it('holds a pass that waited behind another while the tab is hidden', async () => {
    vi.useFakeTimers();
    spreadAt(0);
    const { client } = subscriptionClient();
    const inbox = mountList({ emailView: 'INBOX' });
    let finish!: (read: boolean) => void;
    inbox.refreshFirstPage.mockImplementationOnce(
      () => new Promise<boolean>((resolve) => (finish = resolve))
    );
    const lifecycle = createGraphqlSoupSubscriptionsLifecycle();
    lifecycle.replace(client, MAIL_HOST);
    lifecycle.socketConnected();

    reconnect(lifecycle);
    await vi.advanceTimersByTimeAsync(SUBSCRIBE_REGISTRATION_MS);
    reconnect(lifecycle);
    await vi.advanceTimersByTimeAsync(SUBSCRIBE_REGISTRATION_MS);
    setVisibility('hidden');
    finish(true);
    await vi.advanceTimersByTimeAsync(0);
    expect(inbox.refreshFirstPage).toHaveBeenCalledOnce();

    setVisibility('visible');
    await vi.advanceTimersByTimeAsync(0);
    expect(inbox.refreshFirstPage).toHaveBeenCalledTimes(2);
    lifecycle.dispose();
  });

  it('drops a pass a hidden tab held once the socket closes', async () => {
    vi.useFakeTimers();
    spreadAt(0);
    const { client } = subscriptionClient();
    const inbox = mountList({ emailView: 'INBOX' });
    const lifecycle = createGraphqlSoupSubscriptionsLifecycle();
    lifecycle.replace(client, MAIL_HOST);
    lifecycle.socketConnected();

    setVisibility('hidden');
    reconnect(lifecycle);
    await vi.advanceTimersByTimeAsync(SUBSCRIBE_REGISTRATION_MS);
    lifecycle.socketClosed();
    setVisibility('visible');
    await vi.advanceTimersByTimeAsync(0);
    expect(inbox.refreshFirstPage).not.toHaveBeenCalled();

    lifecycle.socketConnected();
    await vi.advanceTimersByTimeAsync(SUBSCRIBE_REGISTRATION_MS);
    expect(inbox.refreshFirstPage).toHaveBeenCalledOnce();
    lifecycle.dispose();
  });

  it('drops a pending catch-up when the socket closes again or the lifecycle ends', async () => {
    vi.useFakeTimers();
    spreadAt(0);
    const { client } = subscriptionClient();
    const inbox = mountList({ emailView: 'INBOX' });
    const lifecycle = createGraphqlSoupSubscriptionsLifecycle();
    lifecycle.replace(client, MAIL_HOST);
    lifecycle.socketConnected();

    reconnect(lifecycle);
    lifecycle.socketClosed();
    await vi.advanceTimersByTimeAsync(SUBSCRIBE_REGISTRATION_MS);
    expect(inbox.refreshFirstPage).not.toHaveBeenCalled();

    lifecycle.socketConnected();
    lifecycle.dispose();
    await vi.advanceTimersByTimeAsync(SUBSCRIBE_REGISTRATION_MS);
    expect(inbox.refreshFirstPage).not.toHaveBeenCalled();
  });

  it('pauses subscriptions for navigation and reconnects in place exactly once per restore', () => {
    const unsubscribes: Array<ReturnType<typeof vi.fn>> = [];
    const client = {
      query: vi.fn(),
      subscription: vi.fn(() =>
        resultSource(
          vi.fn(() => {
            const unsubscribe = vi.fn();
            unsubscribes.push(unsubscribe);
            return { unsubscribe };
          })
        )
      ),
    };
    const lifecycle = createGraphqlSoupSubscriptionsLifecycle({
      suspendOnPagehide: true,
    });
    lifecycle.replace(
      client as never,
      {
        disabled: false,
        onCacheGenerationChanged: () => () => {},
      } as never
    );
    expect(client.subscription).toHaveBeenCalledTimes(4);
    for (let cycle = 0; cycle < 2; cycle += 1) {
      dispatchEvent(new PageTransitionEvent('pagehide', { persisted: true }));
      for (const unsubscribe of unsubscribes)
        expect(unsubscribe).toHaveBeenCalledOnce();
      dispatchEvent(new PageTransitionEvent('pageshow', { persisted: false }));
      expect(client.subscription).toHaveBeenCalledTimes((cycle + 1) * 4);
      dispatchEvent(new PageTransitionEvent('pageshow', { persisted: true }));
      dispatchEvent(new PageTransitionEvent('pageshow', { persisted: true }));
      expect(client.subscription).toHaveBeenCalledTimes((cycle + 2) * 4);
    }
    dispatchEvent(new PageTransitionEvent('pagehide', { persisted: true }));
    lifecycle.dispose();
    dispatchEvent(new PageTransitionEvent('pageshow', { persisted: true }));
    expect(client.subscription).toHaveBeenCalledTimes(12);
    for (const unsubscribe of unsubscribes)
      expect(unsubscribe).toHaveBeenCalledOnce();
  });

  it('does not attach browser lifecycle behavior to the native client', () => {
    const unsubscribe = vi.fn();
    const client = {
      subscription: vi.fn(() => resultSource(() => ({ unsubscribe }))),
    };
    const lifecycle = createGraphqlSoupSubscriptionsLifecycle({
      suspendOnPagehide: false,
    });
    lifecycle.replace(client as never);
    dispatchEvent(new PageTransitionEvent('pagehide', { persisted: true }));
    dispatchEvent(new PageTransitionEvent('pageshow', { persisted: true }));
    expect(client.subscription).toHaveBeenCalledTimes(3);
    expect(unsubscribe).not.toHaveBeenCalled();
    lifecycle.dispose();
  });

  it('signals a terminal subscription failure once across both subscriptions', () => {
    telemetryError.mockClear();
    const receive: Array<(result: { error?: unknown }) => void> = [];
    const client = {
      subscription: vi.fn(() =>
        resultSource(
          vi.fn((next) => {
            receive.push(next);
            return { unsubscribe: vi.fn() };
          })
        )
      ),
    };
    const lifecycle = createGraphqlSoupSubscriptionsLifecycle();
    lifecycle.replace(
      client as never,
      {
        disabled: false,
        onCacheGenerationChanged: () => () => {},
      } as never
    );

    const firstError = new Error('retry budget exhausted');
    receive[0]?.({ error: firstError });
    receive[1]?.({ error: new Error('duplicate terminal result') });

    expect(telemetryError).toHaveBeenCalledOnce();
    expect(telemetryError).toHaveBeenCalledWith(firstError, {
      'error.source': 'graphql-soup-websocket',
    });
    lifecycle.dispose();
  });

  it('reattaches an ended subscription set on the next foreground or online signal', () => {
    telemetryError.mockClear();
    const receive: Array<
      (result: { error?: unknown; hasNext?: boolean }) => void
    > = [];
    const unsubscribes: Array<ReturnType<typeof vi.fn>> = [];
    const client = {
      subscription: vi.fn(() =>
        resultSource(
          vi.fn((next) => {
            receive.push(next);
            const unsubscribe = vi.fn();
            unsubscribes.push(unsubscribe);
            return { unsubscribe };
          })
        )
      ),
    };
    const lifecycle = createGraphqlSoupSubscriptionsLifecycle();
    lifecycle.replace(client as never);
    expect(client.subscription).toHaveBeenCalledTimes(3);

    // Results that keep the stream open never reattach it.
    receive[0]?.({ hasNext: true });
    setVisibility('visible');
    expect(client.subscription).toHaveBeenCalledTimes(3);

    // A terminal result waits for an opportunity rather than a timer.
    const failed = receive[0];
    failed?.({ error: new Error('session rejected'), hasNext: false });
    receive[1]?.({ error: new Error('session rejected'), hasNext: false });
    expect(client.subscription).toHaveBeenCalledTimes(3);

    setVisibility('visible');
    expect(client.subscription).toHaveBeenCalledTimes(6);
    for (const unsubscribe of unsubscribes.slice(0, 3))
      expect(unsubscribe).toHaveBeenCalledOnce();

    // Late results from the replaced set and repeated signals do not
    // duplicate the healthy replacement.
    failed?.({ error: new Error('stale'), hasNext: false });
    setVisibility('visible');
    dispatchEvent(new Event('online'));
    expect(client.subscription).toHaveBeenCalledTimes(6);
    expect(telemetryError).toHaveBeenCalledOnce();

    receive[3]?.({ error: new Error('again'), hasNext: false });
    lifecycle.dispose();
    dispatchEvent(new Event('online'));
    expect(client.subscription).toHaveBeenCalledTimes(6);
  });

  it('says since when updates reached the cache host without a break', () => {
    vi.useFakeTimers();
    const receive: Array<
      (result: { error?: unknown; hasNext?: boolean }) => void
    > = [];
    const client = {
      query: vi.fn(),
      subscription: vi.fn(() =>
        resultSource(
          vi.fn((next) => {
            receive.push(next);
            return { unsubscribe: vi.fn() };
          })
        )
      ),
    };
    const host = {
      disabled: false,
      onCacheGenerationChanged: () => () => {},
    };
    const lifecycle = createGraphqlSoupSubscriptionsLifecycle({
      suspendOnPagehide: true,
    });
    try {
      vi.setSystemTime(1_000);
      lifecycle.replace(client as never, host as never);
      // Subscribed, but nothing reaches the server before the socket opens.
      expect(lifecycle.updatesLiveSince()).toBeUndefined();
      vi.setSystemTime(2_000);
      lifecycle.socketConnected();
      expect(lifecycle.updatesLiveSince()).toBe(
        2_000 + SUBSCRIBE_REGISTRATION_MS
      );

      vi.setSystemTime(3_000);
      lifecycle.socketClosed();
      expect(lifecycle.updatesLiveSince()).toBeUndefined();
      // A refresh after the socket closed does not make it live again.
      lifecycle.connected();
      expect(lifecycle.updatesLiveSince()).toBeUndefined();
      vi.setSystemTime(4_000);
      lifecycle.socketConnected();
      expect(lifecycle.updatesLiveSince()).toBe(
        4_000 + SUBSCRIBE_REGISTRATION_MS
      );

      // A subscription that ended or failed misses what follows.
      receive.at(-1)?.({ hasNext: true });
      expect(lifecycle.updatesLiveSince()).toBe(
        4_000 + SUBSCRIBE_REGISTRATION_MS
      );
      receive.at(-1)?.({ error: new Error('lagging'), hasNext: false });
      expect(lifecycle.updatesLiveSince()).toBeUndefined();
      // Attached again on the open socket.
      vi.setSystemTime(5_000);
      lifecycle.replace(client as never, host as never);
      expect(lifecycle.updatesLiveSince()).toBe(
        5_000 + SUBSCRIBE_REGISTRATION_MS
      );

      // Paused for navigation.
      dispatchEvent(new PageTransitionEvent('pagehide', { persisted: true }));
      expect(lifecycle.updatesLiveSince()).toBeUndefined();
      vi.setSystemTime(6_000);
      dispatchEvent(new PageTransitionEvent('pageshow', { persisted: true }));
      expect(lifecycle.updatesLiveSince()).toBe(
        6_000 + SUBSCRIBE_REGISTRATION_MS
      );

      // A cache that takes no updates.
      host.disabled = true;
      expect(lifecycle.updatesLiveSince()).toBeUndefined();
      host.disabled = false;
      expect(lifecycle.updatesLiveSince()).toBe(
        6_000 + SUBSCRIBE_REGISTRATION_MS
      );
      // Subscriptions without the cache host write no cache.
      lifecycle.replace(client as never);
      lifecycle.connected();
      expect(lifecycle.updatesLiveSince()).toBeUndefined();

      lifecycle.replace(client as never, host as never);
      expect(lifecycle.updatesLiveSince()).toBe(
        6_000 + SUBSCRIBE_REGISTRATION_MS
      );
      lifecycle.dispose();
      expect(lifecycle.updatesLiveSince()).toBeUndefined();
    } finally {
      lifecycle.dispose();
      vi.useRealTimers();
    }
  });

  it('stops saying updates reach the cache once a subscription ends without a result, until it is attached again', () => {
    const ends: Array<() => void> = [];
    const client = {
      query: vi.fn(),
      subscription: vi.fn(() =>
        resultSource((_next, end) => {
          ends.push(end);
          return { unsubscribe: vi.fn() };
        })
      ),
    };
    const lifecycle = createGraphqlSoupSubscriptionsLifecycle();
    try {
      lifecycle.replace(
        client as never,
        {
          disabled: false,
          onCacheGenerationChanged: () => () => {},
        } as never
      );
      lifecycle.socketConnected();
      expect(lifecycle.updatesLiveSince()).toBeDefined();

      // The server dropped a subscriber that fell behind, before it ever
      // sent it a result.
      ends.at(-1)?.();
      expect(lifecycle.updatesLiveSince()).toBeUndefined();
      // The socket reconnecting does not attach the ended set again.
      lifecycle.socketClosed();
      lifecycle.socketConnected();
      expect(lifecycle.updatesLiveSince()).toBeUndefined();

      // The next foreground signal attaches a new set.
      setVisibility('visible');
      expect(client.subscription).toHaveBeenCalledTimes(8);
      expect(lifecycle.updatesLiveSince()).toBeDefined();
    } finally {
      lifecycle.dispose();
    }
  });

  it('stops saying updates reach the cache after a failed result, even while the socket reconnects', () => {
    vi.useFakeTimers();
    const receive: Array<(result: { error?: unknown }) => void> = [];
    const client = {
      query: vi.fn(),
      subscription: vi.fn(() =>
        resultSource((next: (result: { error?: unknown }) => void) => {
          receive.push(next);
          return { unsubscribe: vi.fn() };
        })
      ),
    };
    const lifecycle = createGraphqlSoupSubscriptionsLifecycle();
    try {
      lifecycle.replace(
        client as never,
        {
          disabled: false,
          onCacheGenerationChanged: () => () => {},
        } as never
      );
      lifecycle.socketConnected();
      expect(lifecycle.updatesLiveSince()).toBeDefined();

      // urql gives no end after GraphQL errors: the subscription may be
      // gone, and what the failed result carried never reached the cache.
      receive.at(-1)?.({ error: new Error('subscription failed') });
      expect(lifecycle.updatesLiveSince()).toBeUndefined();
      lifecycle.connected();
      lifecycle.socketClosed();
      lifecycle.socketConnected();
      expect(lifecycle.updatesLiveSince()).toBeUndefined();

      // The next foreground signal attaches a new set.
      vi.setSystemTime(10_000);
      setVisibility('visible');
      expect(client.subscription).toHaveBeenCalledTimes(8);
      expect(lifecycle.updatesLiveSince()).toBe(
        10_000 + SUBSCRIBE_REGISTRATION_MS
      );

      // An update the cache failed to take is missed: updates reach it
      // again only from then, without a new set.
      vi.setSystemTime(20_000);
      receive.at(-1)?.({
        extensions: {
          __macroNormalizedCache: {
            source: 'live-network',
            cacheEffectsApplied: false,
          },
        },
      } as { error?: unknown });
      expect(lifecycle.updatesLiveSince()).toBe(
        20_000 + SUBSCRIBE_REGISTRATION_MS
      );
      setVisibility('visible');
      expect(client.subscription).toHaveBeenCalledTimes(8);
    } finally {
      lifecycle.dispose();
    }
  });

  it('says nothing reaches the cache from a set attached without the cache host, once the host is enabled', () => {
    const client = {
      query: vi.fn(),
      subscription: vi.fn(() => resultSource(() => ({ unsubscribe: vi.fn() }))),
    };
    const host = { disabled: true, onCacheGenerationChanged: () => () => {} };
    const lifecycle = createGraphqlSoupSubscriptionsLifecycle();
    try {
      lifecycle.replace(client as never, host as never);
      lifecycle.socketConnected();
      // The set holds no SoupUpdates subscription.
      host.disabled = false;
      lifecycle.socketClosed();
      lifecycle.socketConnected();
      expect(lifecycle.updatesLiveSince()).toBeUndefined();
    } finally {
      lifecycle.dispose();
    }
  });

  it('refreshes activity when it subscribes the same client again', async () => {
    vi.useFakeTimers();
    const client = {
      subscription: vi.fn(() =>
        resultSource(vi.fn(() => ({ unsubscribe: vi.fn() })))
      ),
    };
    const refresh = vi.fn();
    const unregister = registerActivityRevalidator({
      client: () => client as never,
      refresh,
    });
    const lifecycle = createGraphqlSoupSubscriptionsLifecycle();
    lifecycle.replace(client as never);
    await vi.advanceTimersByTimeAsync(1_001);
    expect(refresh).not.toHaveBeenCalled();

    // A push between the two sets, or one whose refresh was not due yet.
    lifecycle.replace(client as never, { disabled: true } as never);
    await vi.advanceTimersByTimeAsync(1_001);
    expect(refresh).toHaveBeenCalledExactlyOnceWith(null);
    lifecycle.dispose();
    unregister();
  });

  it('signals a new outage after a successful reconnection', () => {
    telemetryError.mockClear();
    const receive: Array<(result: { error?: unknown }) => void> = [];
    const client = {
      subscription: vi.fn(() =>
        resultSource(
          vi.fn((next) => {
            receive.push(next);
            return { unsubscribe: vi.fn() };
          })
        )
      ),
    };
    const lifecycle = createGraphqlSoupSubscriptionsLifecycle();
    lifecycle.replace(client as never);

    receive[0]?.({ error: new Error('first outage') });
    lifecycle.connected();
    receive[0]?.({ error: new Error('second outage') });

    expect(telemetryError).toHaveBeenCalledTimes(2);
    lifecycle.dispose();
  });
});

describe('AI usage over the Soup websocket', () => {
  it('hands pushed usage to the summary and reads it again after a break', async () => {
    const pushes: Array<(result: unknown) => void> = [];
    const client = {
      query: vi.fn(),
      subscription: vi.fn((document: unknown) =>
        resultSource((next: (result: unknown) => void) => {
          if (document === AiUsageUpdatesDocument) pushes.push(next);
          return { unsubscribe: vi.fn() };
        })
      ),
    };
    const applied = Promise.withResolvers<number>();
    let resyncs = 0;
    const lifecycle = createGraphqlSoupSubscriptionsLifecycle({
      aiUsage: {
        apply: async (snapshot) => applied.resolve(snapshot.used_cents),
        resync: async () => {
          resyncs += 1;
        },
      },
    });
    try {
      lifecycle.replace(client as never);
      expect(pushes).toHaveLength(1);
      pushes[0]?.({
        data: {
          aiUsageUpdates: {
            snapshot: {
              tier: 'premium',
              unlimited: false,
              payer: 'macro|owner@example.com',
              period_start: '2026-12-01T00:00:00Z',
              period_end: '2027-01-01T00:00:00Z',
              included_cents: 2_000,
              used_cents: 1_250,
              remaining_cents: 750,
            },
            traceparent: null,
          },
        },
      });
      expect(await applied.promise).toBe(1_250);

      // A reconnect means pushes were missed: one read of the summary.
      lifecycle.socketClosed();
      lifecycle.socketConnected();
      expect(resyncs).toBe(1);
    } finally {
      lifecycle.dispose();
    }
  });
});
