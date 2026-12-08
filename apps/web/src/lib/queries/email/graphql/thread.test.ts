import {
  type NormalizedCacheResultMetadata,
  withResultMetadata,
} from '@graphql-cache/exchange/cache-result-metadata';
import type {
  EmailThreadPageQuery,
  EmailThreadPageQueryVariables,
} from '@service-storage/graphql/generated/graphql';
import {
  CombinedError,
  createClient,
  type Exchange,
  fetchExchange,
  type GraphQLRequest,
  makeOperation,
  type OperationContext,
  type OperationResult,
} from '@urql/core';
import { createRoot, createSignal } from 'solid-js';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { filter, makeSubject, pipe } from 'wonka';

vi.mock('@service-email/client', () => ({ emailClient: {} }));
vi.mock('@service-storage/client', () => ({ storageServiceClient: {} }));

const queryMock = vi.hoisted(() => vi.fn());
const executeQueryMock = vi.hoisted(() => vi.fn());
const hostMock = vi.hoisted(() => vi.fn(() => undefined as unknown));
const cacheEnabledMock = vi.hoisted(() => vi.fn(() => true));
const initializeClientMock = vi.hoisted(() => vi.fn());
const activeClientMock = vi.hoisted(() => vi.fn());

vi.mock('@service-storage/graphql-soup', () => {
  const client = { query: queryMock, executeQuery: executeQueryMock };
  return {
    getGraphqlSoupClient: () => {
      initializeClientMock();
      return activeClientMock() ?? client;
    },
    graphqlCacheEnabled: cacheEnabledMock,
    getGraphqlCacheHost: hostMock,
  };
});

beforeEach(() => activeClientMock.mockReset());

import { networkRevalidationExchange } from '@graphql-cache/exchange/network-revalidation-exchange';
import { EmailThreadPageDocument } from '@service-storage/graphql/generated/graphql';
import { refreshActiveGraphqlSoupQueries } from '../../soup/graphql/active-queries';
import { archiveEmailThread } from '../integration';
import {
  createGraphqlEmailThreadQuery,
  fetchGraphqlEmailThread,
  mapGraphqlThreadError,
} from './thread';

const cachedPage: EmailThreadPageQuery = {
  user: {
    id: 'user-1',
    emailThread: {
      __typename: 'GraphqlSoupEmailThread',
      ownerId: 'user-1',
      entityType: 'EMAIL_THREAD',
      cacheProjection: null,
      displayName: null,
      emailName: null,
      snippet: null,
      senderEmail: null,
      senderName: null,
      senderPhotoUrl: null,
      isDraft: false,
      isSignal: false,
      isImportant: false,
      isFavorited: false,
      viewedAt: null,
      frecencyScore: null,
      mailAllPreview: null,
      mailDraftPreview: null,
      mailSentPreview: null,
      mailDraftState: null,
      participants: [],
      attachments: [],
      properties: [],
      notifications: [],

      id: 'thread-1',
      providerId: 'provider-thread-1',
      linkId: 'link-1',
      inboxVisible: true,
      hasReceivedMail: true,
      isRead: false,
      projectId: null,
      latestInboundMessageTs: '2026-08-06T12:00:00Z',
      latestOutboundMessageTs: null,
      latestNonSpamMessageTs: null,
      reminderReturnedAt: null,
      createdAt: '2026-08-01T00:00:00Z',
      updatedAt: '2026-08-06T12:02:00Z',
      viewerPermission: {
        __typename: 'GraphqlAccessLevelPermission',
        accessLevel: 'OWNER',
      },
      labels: [],
      messages: [],
    },
  },
};

it('uses a returned canonical thread identity without applying stale route responses', async () => {
  cacheEnabledMock.mockReturnValue(false);
  hostMock.mockReturnValue(undefined);
  const reads: Array<{
    requested: string;
    emit(canonical: string): void;
  }> = [];
  executeQueryMock.mockImplementation(
    (
      request: GraphQLRequest<
        EmailThreadPageQuery,
        EmailThreadPageQueryVariables
      >,
      context: Partial<OperationContext>
    ) => {
      const stream = makeSubject<OperationResult<EmailThreadPageQuery>>();
      const operation = makeOperation('query', request, {
        url: '/graphql',
        ...context,
        requestPolicy: context.requestPolicy ?? 'network-only',
      });
      reads.push({
        requested: String(request.variables?.threadId),
        emit: (canonical) =>
          stream.next({
            operation,
            stale: false,
            hasNext: false,
            data: {
              user: {
                ...cachedPage.user,
                emailThread: { ...cachedPage.user.emailThread!, id: canonical },
              },
            },
          }),
      });
      return stream.source;
    }
  );
  const [route, setRoute] = createSignal('retained-source');
  const root = createRoot((dispose) => ({
    dispose,
    ...createGraphqlEmailThreadQuery(route, () => ({ enabled: true })),
  }));
  try {
    await vi.waitFor(() => expect(reads).toHaveLength(1));
    reads[0].emit('canonical-thread');
    expect(root.resolvedThreadId()).toBe('canonical-thread');
    expect(root.query.data?.pages[0].db_id).toBe('canonical-thread');
    // Redirects do not reset pagination or start another query while the old
    // route remains mounted. Actions observe the verified response identity.
    expect(reads).toHaveLength(1);
    setRoute('other-thread');
    await vi.waitFor(() => expect(reads).toHaveLength(2));
    reads[0].emit('late-canonical-thread');
    expect(root.resolvedThreadId()).toBe('other-thread');
    expect(root.query.data).toBeUndefined();
    reads[1].emit('other-thread');
    expect(root.query.data?.pages[0].db_id).toBe('other-thread');
  } finally {
    root.dispose();
  }
});

function threadMessages(offset: number, count: number) {
  return Array.from({ length: count }, (_, i) => ({
    __typename: 'GraphqlSoupEmailMessage' as const,
    draftGeneration: 0,
    operationStatus: null,
    id: `message-${offset + i}`,
    threadId: 'thread-1',
    linkId: 'link-1',
    providerId: null,
    replyingToId: null,
    subject: 'Subject',
    snippet: null,
    internalDateTs: null,
    sentAt: null,
    isRead: true,
    isStarred: false,
    isSent: false,
    isDraft: false,
    hasAttachments: false,
    scheduledSendTime: null,
    scheduledSendStatus: null,
    from: null,
    to: [],
    cc: [],
    bcc: [],
    labels: [],
    bodyText: null,
    bodyHtmlSanitized: null,
    bodyMacro: null,
    calendarInvitations: [],
    bodyReplyless: null,
    attachments: [],
    attachmentsDraft: [],
    attachmentsForwarded: [],
    createdAt: '2026-09-01T00:00:00Z',
    updatedAt: '2026-09-01T00:00:00Z',
  }));
}

describe('open-thread revalidation without normalized caching', () => {
  const cleanup: Array<() => void> = [];
  afterEach(() => {
    for (const dispose of cleanup.splice(0)) dispose();
    vi.restoreAllMocks();
  });

  function setup(
    options: {
      enabled?: () => boolean;
      messageCount?: number;
      cached?: boolean;
      threadId?: string;
      identity?: 'unreadable' | 'local' | 'alias';
      missingHost?: boolean;
    } = {}
  ) {
    initializeClientMock.mockReset();
    cacheEnabledMock.mockReturnValue(options.cached ?? false);
    const readIdentity = vi.fn(async () => {
      if (options.identity === 'unreadable')
        throw new Error('identity unavailable');
      const id =
        options.identity === 'alias'
          ? 'thread-1'
          : (options.threadId ?? 'thread-1');
      return {
        revision: '1',
        records: options.identity
          ? [
              {
                recordKey: `GraphqlSoupEmailThread:${id}`,
                record: {
                  id,
                  cacheProjection:
                    options.identity === 'local' ? null : 'server-capsule',
                },
                identity: { pending: options.identity === 'local' },
              },
            ]
          : [],
      };
    });
    let notifyIdentityChange = () => {};
    hostMock.mockReturnValue(
      options.cached && !options.missingHost
        ? {
            readRecordsByKeys: readIdentity,
            onCacheChanged: (callback: () => void) => {
              notifyIdentityChange = callback;
              return () => {};
            },
          }
        : undefined
    );
    const server = { inboxVisible: false, failThreadRead: false };
    const reads: number[] = [];
    const readIds: string[] = [];
    const fetch = vi.fn(async (_url: unknown, init?: RequestInit) => {
      const body = JSON.parse(String(init?.body)) as {
        operationName: string;
        variables: {
          threadId?: string;
          offset?: number;
          input?: { threadId: string; archived: boolean };
        };
      };
      const respond = (body: unknown) =>
        new Response(JSON.stringify(body), {
          headers: { 'Content-Type': 'application/json' },
        });
      if (body.operationName === 'SetEmailThreadArchived') {
        const { threadId, archived } = body.variables.input!;
        if (threadId === 'thread-1') server.inboxVisible = !archived;
        return respond({
          data: {
            setEmailThreadArchived: {
              __typename: 'GraphqlSoupEmailThread',
              id: threadId,
              inboxVisible: !archived,
            },
          },
        });
      }
      if (body.operationName !== 'EmailThreadPage')
        throw new Error(`Unexpected query ${body.operationName}`);
      const offset = body.variables.offset ?? 0;
      reads.push(offset);
      readIds.push(body.variables.threadId!);
      if (server.failThreadRead)
        return respond({ errors: [{ message: 'thread refresh failed' }] });
      return respond({
        data: {
          user: {
            ...cachedPage.user,
            emailThread: {
              ...cachedPage.user.emailThread!,
              id: body.variables.threadId,
              inboxVisible: server.inboxVisible,
              messages: threadMessages(
                offset,
                Math.min(20, Math.max(0, (options.messageCount ?? 0) - offset))
              ),
            },
          },
        },
      });
    });
    // Model cache-only reads while a cache is active. fetchExchange alone does
    // not enforce this policy, which is why known local drafts must be disabled
    // entirely after the session switches to the fetch-only client.
    const cacheOnlyGuard: Exchange =
      ({ forward }) =>
      (operations) =>
        forward(
          pipe(
            operations,
            filter(
              (operation) =>
                operation.kind !== 'query' ||
                operation.context.requestPolicy !== 'cache-only' ||
                !cacheEnabledMock()
            )
          )
        );
    const client = createClient({
      url: 'http://example.test/graphql',
      preferGetMethod: false,
      // As the app builds it: without a working cache the exchange reads
      // every mounted query again after a committed mutation.
      exchanges: [
        cacheOnlyGuard,
        networkRevalidationExchange(() => !cacheEnabledMock()),
        fetchExchange,
      ],
      fetch,
    });
    activeClientMock.mockReturnValue(client);
    const root = createRoot((dispose) => ({
      dispose,
      ...createGraphqlEmailThreadQuery(
        () => options.threadId ?? 'thread-1',
        () => ({ enabled: options.enabled?.() ?? true })
      ),
    }));
    cleanup.push(root.dispose);
    return {
      ...root,
      server,
      reads,
      readIds,
      readIdentity,
      notifyIdentityChange: () => notifyIdentityChange(),
    };
  }

  it('updates an open thread after a list unarchive without a REST-cache wrapper', async () => {
    const f = setup();
    await vi.waitFor(() =>
      expect(f.query.data?.pages[0].inbox_visible).toBe(false)
    );
    await expect(
      archiveEmailThread({ id: 'thread-1', value: false })
    ).resolves.toBe('committed');
    expect(f.query.data?.pages[0].inbox_visible).toBe(true);
    expect(f.reads).toEqual([0, 0]);
    await archiveEmailThread({ id: 'thread-1', value: true });
    expect(f.query.data?.pages[0].inbox_visible).toBe(false);
  });

  it('refreshes all loaded message pages without resetting pagination', async () => {
    const f = setup({ messageCount: 22 });
    await vi.waitFor(() => expect(f.query.isSuccess).toBe(true));
    await f.query.fetchNextPage();
    expect(f.query.data?.pageParams).toEqual([0, 20]);
    await archiveEmailThread({ id: 'thread-1', value: false });
    expect(f.reads).toEqual([0, 20, 0, 20]);
    expect(f.query.data?.pageParams).toEqual([0, 20]);
    expect(f.query.data?.pages.map((page) => page.inbox_visible)).toEqual([
      true,
      true,
    ]);
  });

  it('does not force network refreshes when the normalized cache owns updates', async () => {
    const f = setup({ cached: true });
    await vi.waitFor(() => expect(f.query.isSuccess).toBe(true));
    await archiveEmailThread({ id: 'thread-1', value: false });
    expect(f.reads).toEqual([0]);
  });

  it('stops refreshing when a mounted reader is disabled', async () => {
    const [enabled, setEnabled] = createSignal(true);
    const f = setup({ enabled });
    await vi.waitFor(() => expect(f.query.isSuccess).toBe(true));
    setEnabled(false);
    await archiveEmailThread({ id: 'thread-1', value: false });
    expect(f.reads).toEqual([0]);
  });

  it('does not activate a disabled GraphQL reader, including the REST facade path', async () => {
    const f = setup({ enabled: () => false });
    await archiveEmailThread({ id: 'thread-1', value: false });
    expect(f.reads).toEqual([]);
  });

  it('unregisters an open-thread reader when it unmounts', async () => {
    const f = setup();
    await vi.waitFor(() => expect(f.query.isSuccess).toBe(true));
    f.dispose();
    await archiveEmailThread({ id: 'thread-1', value: false });
    expect(f.reads).toEqual([0]);
  });

  it('starts participating if the session falls back from normalized caching', async () => {
    const f = setup({ cached: true });
    await vi.waitFor(() => expect(f.query.isSuccess).toBe(true));
    cacheEnabledMock.mockReturnValue(false);
    hostMock.mockReturnValue(undefined);
    await archiveEmailThread({ id: 'thread-1', value: false });
    expect(f.query.data?.pages[0].inbox_visible).toBe(true);
    expect(f.reads).toEqual([0, 0]);
  });

  it('does not roll back a committed archive because the thread refresh fails', async () => {
    const f = setup();
    await vi.waitFor(() => expect(f.query.isSuccess).toBe(true));
    vi.spyOn(console, 'error').mockImplementation(() => {});
    f.server.failThreadRead = true;
    await expect(
      archiveEmailThread({ id: 'thread-1', value: false })
    ).resolves.toBe('committed');
    expect(f.server.inboxVisible).toBe(true);
    expect(f.query.error).toBeDefined();
    f.server.failThreadRead = false;
    await archiveEmailThread({ id: 'thread-1', value: false });
    expect(f.query.data?.pages[0].inbox_visible).toBe(true);
  });

  it('leaves open threads alone during generic Soup list refreshes', async () => {
    const f = setup();
    await vi.waitFor(() => expect(f.query.isSuccess).toBe(true));
    f.server.failThreadRead = true;
    await refreshActiveGraphqlSoupQueries({ throwOnError: true });
    expect(f.reads).toEqual([0]);
    expect(f.query.error).toBeNull();
  });

  it('reads every open thread once after an archive, the changed one included', async () => {
    const f = setup();
    const other = createRoot((dispose) => ({
      dispose,
      ...createGraphqlEmailThreadQuery(
        () => 'other-thread',
        () => ({ enabled: true })
      ),
    }));
    cleanup.push(other.dispose);
    await vi.waitFor(() =>
      expect(f.query.isSuccess && other.query.isSuccess).toBe(true)
    );
    await archiveEmailThread({ id: 'thread-1', value: false });
    expect(f.query.data?.pages[0].inbox_visible).toBe(true);
    expect(f.readIds.filter((id) => id === 'thread-1')).toHaveLength(2);
    expect(f.readIds.filter((id) => id === 'other-thread')).toHaveLength(2);
  });

  it.each([false, true])(
    'recovers uncertain server identity after cache fallback (missing host=%s)',
    async (missingHost) => {
      const [cached, setCached] = createSignal(true);
      const f = setup({ cached: true, identity: 'unreadable', missingHost });
      cacheEnabledMock.mockImplementation(cached);
      if (missingHost) await new Promise((resolve) => setTimeout(resolve, 0));
      else await vi.waitFor(() => expect(f.query.isSuccess).toBe(true));
      // Unknown while the cache is active: read from the server without
      // storing it, once a cache client exists to send through.
      expect(f.reads).toEqual(missingHost ? [] : [0]);
      setCached(false);
      await vi.waitFor(() => expect(f.query.isSuccess).toBe(true));
      await archiveEmailThread({ id: 'thread-1', value: false });
      expect(f.query.data?.pages[0].inbox_visible).toBe(true);
    }
  );

  it('keeps a positively known local draft off the network after a later identity failure', async () => {
    const [cached, setCached] = createSignal(true);
    const f = setup({
      cached: true,
      threadId: 'local-thread',
      identity: 'local',
    });
    cacheEnabledMock.mockImplementation(cached);
    await vi.waitFor(() => expect(f.query.isEnabled).toBe(true));
    expect(f.reads).toEqual([]);
    f.readIdentity.mockImplementationOnce(async () => {
      setCached(false);
      throw new Error('cache retired during identity lookup');
    });
    f.notifyIdentityChange();
    await vi.waitFor(() => expect(f.readIdentity).toHaveBeenCalledTimes(2));
    await archiveEmailThread({ id: 'local-thread', value: false });
    expect(f.reads).toEqual([]);
  });

  it('preserves a resolved server alias when the cache retires during an identity read', async () => {
    const [cached, setCached] = createSignal(true);
    const f = setup({
      cached: true,
      threadId: 'local-alias',
      identity: 'alias',
    });
    cacheEnabledMock.mockImplementation(cached);
    await vi.waitFor(() => expect(f.query.isSuccess).toBe(true));
    expect(f.resolvedThreadId()).toBe('thread-1');
    f.readIdentity.mockImplementationOnce(async () => {
      setCached(false);
      throw new Error('cache retired during identity lookup');
    });
    f.notifyIdentityChange();
    await vi.waitFor(() => expect(f.readIdentity).toHaveBeenCalledTimes(2));
    await archiveEmailThread({ id: 'thread-1', value: false });
    expect(f.resolvedThreadId()).toBe('thread-1');
    expect(f.readIds.every((id) => id === 'thread-1')).toBe(true);
    expect(f.query.data?.pages[0].inbox_visible).toBe(true);
  });
});

function failCacheInitialization(asynchronously: boolean) {
  const retiredClient = { query: vi.fn(), executeQuery: vi.fn() };
  const fallbackClient = { query: queryMock, executeQuery: executeQueryMock };
  const fallback = () => {
    cacheEnabledMock.mockReturnValue(false);
    hostMock.mockReturnValue(undefined);
    activeClientMock.mockReturnValue(fallbackClient);
  };
  cacheEnabledMock.mockReturnValue(true);
  activeClientMock.mockReturnValue(retiredClient);
  initializeClientMock.mockReset();
  initializeClientMock.mockImplementationOnce(() => {
    if (!asynchronously) fallback();
  });
  hostMock.mockReturnValue({
    readRecordsByKeys: vi.fn(async () => {
      fallback();
      throw new Error('cache initialization failed');
    }),
    onCacheChanged: () => () => {},
  });
  return retiredClient;
}

describe('fetchGraphqlEmailThread', () => {
  beforeEach(() => {
    queryMock.mockReset();
    initializeClientMock.mockReset();
    hostMock.mockReturnValue({
      readRecordsByKeys: vi.fn(async () => ({ revision: '1', records: [] })),
    });
    cacheEnabledMock.mockReset();
    cacheEnabledMock.mockReturnValue(true);
  });

  it('does not fetch a positively identified local draft after its cache retires', async () => {
    hostMock.mockReturnValue({
      readRecordsByKeys: vi.fn(async () => {
        cacheEnabledMock.mockReturnValue(false);
        return {
          revision: '1',
          records: [
            {
              recordKey: 'GraphqlSoupEmailThread:local-thread',
              record: { id: 'local-thread', cacheProjection: null },
              identity: { pending: true },
            },
          ],
        };
      }),
    });
    await expect(fetchGraphqlEmailThread('local-thread')).rejects.toThrow(
      'cache is unavailable for this local draft'
    );
    expect(queryMock).not.toHaveBeenCalled();
  });

  it.each([false, true])(
    'loads through the fallback client after cache initialization fails (async=%s)',
    async (asynchronously) => {
      const retiredClient = failCacheInitialization(asynchronously);
      queryMock.mockReturnValue({
        toPromise: async () => ({ data: cachedPage }),
      });

      await expect(fetchGraphqlEmailThread('thread-1')).resolves.toMatchObject({
        db_id: 'thread-1',
      });
      expect(retiredClient.query).not.toHaveBeenCalled();
      expect(queryMock).toHaveBeenCalledExactlyOnceWith(
        EmailThreadPageDocument,
        { threadId: 'thread-1', offset: 0, limit: 20 },
        { requestPolicy: 'cache-and-network' }
      );
    }
  );

  it.each([false, true])(
    'resolves the durable local route before querying (queued=%s)',
    async (pending) => {
      hostMock.mockReturnValue({
        readRecordsByKeys: vi.fn(async () => ({
          revision: '1',
          records: [
            {
              recordKey: 'GraphqlSoupEmailThread:local-thread',
              record: { id: 'thread-1', cacheProjection: 'server-capsule' },
              identity: { pending, mutationUuid: 'draft' },
            },
          ],
        })),
      });
      queryMock.mockReturnValue({
        toPromise: async () => ({ data: cachedPage }),
      });
      await expect(
        fetchGraphqlEmailThread('local-thread')
      ).resolves.toMatchObject({ db_id: 'thread-1' });
      expect(queryMock).toHaveBeenCalledWith(
        EmailThreadPageDocument,
        { threadId: 'thread-1', offset: 0, limit: 20 },
        { requestPolicy: 'cache-and-network' }
      );
      expect(queryMock).toHaveBeenCalledOnce();
    }
  );

  it.each([
    { canonical: 'local-thread', capsule: null, policy: 'cache-only' },
    { canonical: 'thread-1', capsule: null, policy: 'cache-and-network' },
    {
      canonical: 'local-thread',
      capsule: undefined,
      policy: 'cache-and-network',
    },
  ])(
    'uses $policy for pending identity $canonical with capsule $capsule',
    async ({ canonical, capsule, policy }) => {
      hostMock.mockReturnValue({
        readRecordsByKeys: vi.fn(async () => ({
          revision: '1',
          records: [
            {
              recordKey: 'GraphqlSoupEmailThread:local-thread',
              record: { id: canonical, cacheProjection: capsule },
              identity: { pending: true, mutationUuid: 'draft' },
            },
          ],
        })),
      });
      queryMock.mockReturnValue({
        toPromise: async () => ({ data: cachedPage }),
      });
      await fetchGraphqlEmailThread('local-thread');
      expect(queryMock).toHaveBeenCalledWith(
        EmailThreadPageDocument,
        { threadId: canonical, offset: 0, limit: 20 },
        { requestPolicy: policy }
      );
    }
  );

  it('falls back to the persisted operation after a network failure', async () => {
    queryMock
      .mockReturnValueOnce({
        toPromise: async () => ({
          error: new CombinedError({ networkError: new Error('offline') }),
        }),
      })
      .mockReturnValueOnce({
        toPromise: async () => ({ data: cachedPage }),
      });

    await expect(fetchGraphqlEmailThread('thread-1')).resolves.toMatchObject({
      db_id: 'thread-1',
      provider_id: 'provider-thread-1',
      access_level: 'owner',
    });

    expect(queryMock).toHaveBeenNthCalledWith(
      1,
      EmailThreadPageDocument,
      { threadId: 'thread-1', offset: 0, limit: 20 },
      { requestPolicy: 'cache-and-network' }
    );
    expect(queryMock).toHaveBeenNthCalledWith(
      2,
      EmailThreadPageDocument,
      { threadId: 'thread-1', offset: 0, limit: 20 },
      { requestPolicy: 'cache-only' }
    );
  });

  it('skips the persisted fallback while the cache is inactive', async () => {
    cacheEnabledMock.mockReturnValue(false);
    queryMock.mockReturnValueOnce({
      toPromise: async () => ({
        error: new CombinedError({ networkError: new Error('offline') }),
      }),
    });

    await expect(fetchGraphqlEmailThread('thread-1')).rejects.toMatchObject({
      errors: [{ code: 'UNKNOWN', message: 'offline' }],
    });
    expect(queryMock).toHaveBeenCalledOnce();
  });

  it('surfaces a typed error when the thread was not persisted', async () => {
    const networkError = new CombinedError({
      networkError: new Error('offline'),
    });
    queryMock
      .mockReturnValueOnce({
        toPromise: async () => ({ error: networkError }),
      })
      .mockReturnValueOnce({
        toPromise: async () => ({}),
      });

    await expect(fetchGraphqlEmailThread('thread-1')).rejects.toMatchObject({
      errors: [{ code: 'UNKNOWN', message: 'offline' }],
    });

    // The persisted fallback was attempted before giving up.
    expect(queryMock).toHaveBeenCalledTimes(2);
    expect(queryMock).toHaveBeenNthCalledWith(
      2,
      EmailThreadPageDocument,
      { threadId: 'thread-1', offset: 0, limit: 20 },
      { requestPolicy: 'cache-only' }
    );
  });
});

it.each([false, true])(
  'enables live thread queries after cache initialization fails (async=%s)',
  async (asynchronously) => {
    executeQueryMock.mockReset();
    const retiredClient = failCacheInitialization(asynchronously);
    const stream = makeSubject<OperationResult<EmailThreadPageQuery>>();
    executeQueryMock.mockReturnValue(stream.source);
    const root = createRoot((dispose) => ({
      dispose,
      ...createGraphqlEmailThreadQuery(
        () => 'thread-1',
        () => ({ enabled: true })
      ),
    }));
    try {
      await vi.waitFor(() => expect(executeQueryMock).toHaveBeenCalledOnce());
      expect(retiredClient.executeQuery).not.toHaveBeenCalled();
      const [request, context] = executeQueryMock.mock.calls[0];
      expect(request.variables.threadId).toBe('thread-1');
      expect(context.requestPolicy).toBe('cache-and-network');
      stream.next({
        operation: makeOperation('query', request, {
          url: '/graphql',
          ...context,
        }),
        stale: false,
        hasNext: false,
        data: cachedPage,
      });
      expect(root.query.data?.pages[0].db_id).toBe('thread-1');
    } finally {
      root.dispose();
    }
  }
);

it('exposes the resolved identity across queue settlement without confusing a different route', async () => {
  let canonical = 'local-thread';
  let changed = () => {};
  const unsubscribe = vi.fn();
  cacheEnabledMock.mockReturnValue(true);
  hostMock.mockReturnValue(undefined);
  initializeClientMock.mockImplementation(() =>
    hostMock.mockReturnValue({
      readRecordsByKeys: vi.fn(async () => ({
        revision: '1',
        records: [
          {
            recordKey: `GraphqlSoupEmailThread:${canonical}`,
            record: {
              id: canonical,
              cacheProjection:
                canonical === 'local-thread' ? null : 'server-capsule',
            },
            identity: {
              pending: canonical === 'local-thread',
              mutationUuid: 'draft',
            },
          },
        ],
      })),
      onCacheChanged: (callback: () => void) => {
        changed = callback;
        return unsubscribe;
      },
    })
  );
  const executions: Array<{
    id: string;
    policy: string | undefined;
    emit(id: string): void;
  }> = [];
  executeQueryMock.mockImplementation(
    (
      request: GraphQLRequest<
        EmailThreadPageQuery,
        EmailThreadPageQueryVariables
      >,
      context: Partial<OperationContext>
    ) => {
      const stream = makeSubject<OperationResult<EmailThreadPageQuery>>();
      const operation = makeOperation('query', request, {
        url: '/graphql',
        requestPolicy: 'cache-first',
        ...context,
      });
      executions.push({
        id: String(request.variables.threadId),
        policy: context.requestPolicy,
        emit: (id) =>
          stream.next({
            operation,
            stale: false,
            hasNext: false,
            data: {
              user: {
                ...cachedPage.user,
                emailThread: { ...cachedPage.user.emailThread!, id },
              },
            },
          }),
      });
      return stream.source;
    }
  );
  const [route, setRoute] = createSignal('local-thread');
  const root = createRoot((dispose) => ({
    dispose,
    ...createGraphqlEmailThreadQuery(route, () => ({ enabled: true })),
  }));
  try {
    await vi.waitFor(() => expect(executions).toHaveLength(1));
    expect(executions[0].id).toBe('local-thread');
    expect(executions[0].policy).toBe('cache-only');
    executions[0].emit('local-thread');
    expect(root.query.data?.pages[0].db_id).toBe('local-thread');
    canonical = 'server-thread';
    changed();
    await vi.waitFor(() => expect(executions).toHaveLength(2));
    expect(root.resolvedThreadId()).toBe('server-thread');
    expect(executions[1].id).toBe('server-thread');
    expect(executions[1].policy).toBe('cache-and-network');
    executions[1].emit('server-thread');
    expect(root.query.data?.pages[0].db_id).toBe('server-thread');

    canonical = 'other-thread';
    setRoute('other-thread');
    expect(root.resolvedThreadId()).toBe('other-thread');
    await vi.waitFor(() => expect(executions).toHaveLength(3));
    expect(root.query.data).toBeUndefined();
    executions[2].emit('other-thread');
    expect(root.query.data?.pages[0].db_id).toBe('other-thread');
  } finally {
    root.dispose();
  }
  expect(unsubscribe).toHaveBeenCalledOnce();
});

it('reads the server without storing the answer when the identity read fails, and recovers on a cache change', async () => {
  initializeClientMock.mockReset();
  executeQueryMock.mockReset();
  cacheEnabledMock.mockReturnValue(true);
  let changed = () => {};
  const read = vi.fn().mockRejectedValue(new Error('storage unavailable'));
  hostMock.mockReturnValue({
    readRecordsByKeys: read,
    onCacheChanged: (callback: () => void) => {
      changed = callback;
      return () => {};
    },
  });
  executeQueryMock.mockImplementation(() => makeSubject().source);
  const root = createRoot((dispose) => ({
    dispose,
    ...createGraphqlEmailThreadQuery(
      () => 'local-thread',
      () => ({ enabled: true })
    ),
  }));
  try {
    await vi.waitFor(() => expect(executeQueryMock).toHaveBeenCalledOnce());
    expect(executeQueryMock.mock.calls[0][1].requestPolicy).toBe(
      'network-only'
    );
    expect(executeQueryMock.mock.calls[0][1].persistResult).toBe(false);
    read.mockResolvedValue({
      revision: '2',
      records: [
        {
          recordKey: 'GraphqlSoupEmailThread:local-thread',
          record: { id: 'server-thread', cacheProjection: 'server-capsule' },
          identity: { pending: false },
        },
      ],
    });
    changed();
    await vi.waitFor(() =>
      expect(root.resolvedThreadId()).toBe('server-thread')
    );
    expect(executeQueryMock.mock.calls.at(-1)?.[0].variables.threadId).toBe(
      'server-thread'
    );
    expect(executeQueryMock.mock.calls.at(-1)?.[1].requestPolicy).toBe(
      'cache-and-network'
    );
    expect(executeQueryMock.mock.calls.at(-1)?.[1].persistResult).toBe(
      undefined
    );
  } finally {
    root.dispose();
  }
});

it.each(['offline', 'FORBIDDEN', 'NOT_FOUND'] as const)(
  'keeps loaded pages across a late same-thread identity answer without hiding %s',
  async (outcome) => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout'] });
    initializeClientMock.mockReset();
    executeQueryMock.mockReset();
    cacheEnabledMock.mockReturnValue(true);
    let answer = (_result: unknown) => {};
    hostMock.mockReturnValue({
      readRecordsByKeys: () =>
        new Promise((resolve) => {
          answer = resolve;
        }),
      onCacheChanged: () => () => {},
    });
    const executions: Array<{
      emit(data?: EmailThreadPageQuery, error?: CombinedError): void;
    }> = [];
    executeQueryMock.mockImplementation(
      (
        request: GraphQLRequest<
          EmailThreadPageQuery,
          EmailThreadPageQueryVariables
        >,
        context: Partial<OperationContext>
      ) => {
        const stream = makeSubject<OperationResult<EmailThreadPageQuery>>();
        const operation = makeOperation('query', request, {
          url: '/graphql',
          requestPolicy: 'cache-first',
          ...context,
        });
        executions.push({
          emit: (data, error) =>
            stream.next({
              operation,
              stale: false,
              hasNext: false,
              data,
              error,
            }),
        });
        return stream.source;
      }
    );
    const root = createRoot((dispose) => ({
      dispose,
      ...createGraphqlEmailThreadQuery(
        () => 'thread-1',
        () => ({ enabled: true })
      ),
    }));
    try {
      // The cache lookup stays held until two server pages have loaded.
      await vi.advanceTimersByTimeAsync(1000);
      executions[0].emit({
        user: {
          ...cachedPage.user,
          emailThread: {
            ...cachedPage.user.emailThread!,
            messages: threadMessages(0, 20),
          },
        },
      });
      const nextPage = root.query.fetchNextPage();
      executions[1].emit({
        user: {
          ...cachedPage.user,
          emailThread: {
            ...cachedPage.user.emailThread!,
            messages: threadMessages(20, 5),
          },
        },
      });
      await nextPage;
      expect(root.query.data?.pageParams).toEqual([0, 20]);
      const loaded = root.query.data;

      // Going offline does not revoke this thread. A late identity answer
      // only changes how the same ID is read and whether it can be stored.
      answer({ revision: '1', records: [] });
      await vi.advanceTimersByTimeAsync(0);
      expect(executions).toHaveLength(3);
      expect(root.query.data).toBe(loaded);
      if (outcome === 'NOT_FOUND') {
        executions[2].emit({ user: { ...cachedPage.user, emailThread: null } });
      } else {
        executions[2].emit(
          undefined,
          new CombinedError(
            outcome === 'offline'
              ? { networkError: new TypeError('Failed to fetch') }
              : {
                  graphQLErrors: [
                    { message: 'Access denied', extensions: { code: outcome } },
                  ],
                }
          )
        );
      }
      expect(root.query.data).toBe(loaded);
      expect(
        root.query.data?.pages.flatMap((page) => page.messages)
      ).toHaveLength(25);
      expect(root.query.isError).toBe(true);
      expect(mapGraphqlThreadError(root.query.error!).errors[0].code).toBe(
        outcome === 'offline' ? 'UNKNOWN' : outcome
      );
    } finally {
      root.dispose();
      vi.useRealTimers();
    }
  }
);

it("does not retain another thread's pages when returning to an earlier route after an errored response with data", async () => {
  initializeClientMock.mockReset();
  executeQueryMock.mockReset();
  cacheEnabledMock.mockReturnValue(true);
  hostMock.mockReturnValue({
    readRecordsByKeys: vi.fn(async () => ({ revision: '1', records: [] })),
    onCacheChanged: () => () => {},
  });
  const executions: Array<{
    id: string;
    emit(id?: string, error?: CombinedError): void;
  }> = [];
  executeQueryMock.mockImplementation(
    (
      request: GraphQLRequest<
        EmailThreadPageQuery,
        EmailThreadPageQueryVariables
      >,
      context: Partial<OperationContext>
    ) => {
      const stream = makeSubject<OperationResult<EmailThreadPageQuery>>();
      const operation = makeOperation('query', request, {
        url: '/graphql',
        requestPolicy: 'cache-first',
        ...context,
      });
      executions.push({
        id: String(request.variables.threadId),
        emit: (id, error) =>
          stream.next({
            operation,
            stale: false,
            hasNext: false,
            data: id
              ? {
                  user: {
                    ...cachedPage.user,
                    emailThread: { ...cachedPage.user.emailThread!, id },
                  },
                }
              : undefined,
            error,
          }),
      });
      return stream.source;
    }
  );
  const [route, setRoute] = createSignal('thread-a');
  const root = createRoot((dispose) => ({
    dispose,
    ...createGraphqlEmailThreadQuery(route, () => ({ enabled: true })),
  }));
  try {
    await vi.waitFor(() => expect(executions).toHaveLength(1));
    expect(executions[0].id).toBe('thread-a');
    executions[0].emit('thread-a');
    expect(root.query.data?.pages[0].db_id).toBe('thread-a');

    // Navigating to thread B clears A's pages; B then returns mappable data
    // alongside a GraphQL error.
    setRoute('thread-b');
    await vi.waitFor(() => expect(executions).toHaveLength(2));
    expect(executions[1].id).toBe('thread-b');
    expect(root.query.data).toBeUndefined();
    executions[1].emit(
      'thread-b',
      new CombinedError({
        graphQLErrors: [{ message: 'Partial failure' }],
      })
    );
    expect(root.query.data?.pages[0].db_id).toBe('thread-b');
    expect(root.query.isError).toBe(true);

    // Returning to thread A must clear B's pages, even if A fails offline.
    setRoute('thread-a');
    await vi.waitFor(() => expect(executions).toHaveLength(3));
    expect(executions[2].id).toBe('thread-a');
    expect(root.query.data).toBeUndefined();
    executions[2].emit(
      undefined,
      new CombinedError({ networkError: new TypeError('Failed to fetch') })
    );
    expect(root.query.data).toBeUndefined();
    expect(root.query.isError).toBe(true);

    executions[2].emit('thread-a');
    expect(root.query.data?.pages[0].db_id).toBe('thread-a');
  } finally {
    root.dispose();
  }
});

it.each(['initial', 'continuation'] as const)(
  'retires retained pages after a structural access error on the %s page before a late same-thread identity answer',
  async (pageKind) => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout'] });
    initializeClientMock.mockReset();
    executeQueryMock.mockReset();
    cacheEnabledMock.mockReturnValue(true);
    let answer = (_result: unknown) => {};
    let changed = () => {};
    hostMock.mockReturnValue({
      readRecordsByKeys: () =>
        new Promise((resolve) => {
          answer = resolve;
        }),
      onCacheChanged: (listener: () => void) => {
        changed = listener;
        return () => {};
      },
    });
    const executions: Array<{
      offset: number;
      emit(
        data?: EmailThreadPageQuery,
        error?: CombinedError,
        stale?: boolean,
        metadata?: NormalizedCacheResultMetadata
      ): void;
    }> = [];
    executeQueryMock.mockImplementation(
      (
        request: GraphQLRequest<
          EmailThreadPageQuery,
          EmailThreadPageQueryVariables
        >,
        context: Partial<OperationContext>
      ) => {
        const stream = makeSubject<OperationResult<EmailThreadPageQuery>>();
        const operation = makeOperation('query', request, {
          url: '/graphql',
          requestPolicy: 'cache-first',
          ...context,
        });
        executions.push({
          offset: request.variables.offset,
          emit: (data, error, stale = false, metadata) => {
            const base: OperationResult<EmailThreadPageQuery> = {
              operation,
              stale,
              hasNext: false,
              data,
              error,
            };
            stream.next(metadata ? withResultMetadata(base, metadata) : base);
          },
        });
        return stream.source;
      }
    );
    const root = createRoot((dispose) => ({
      dispose,
      ...createGraphqlEmailThreadQuery(
        () => 'thread-1',
        () => ({ enabled: true })
      ),
    }));
    try {
      await vi.advanceTimersByTimeAsync(1000);
      executions[0].emit({
        user: {
          ...cachedPage.user,
          emailThread: {
            ...cachedPage.user.emailThread!,
            messages: threadMessages(0, 20),
          },
        },
      });
      expect(root.query.data?.pages[0].db_id).toBe('thread-1');

      // Revocation before the delayed identity lookup resolves must retire
      // retention so the replacement read never resurrects the revoked thread,
      // even if a queued refresh reads page 0 cleanly before page 1 recovers.
      const forbidden = new CombinedError({
        graphQLErrors: [
          { message: 'Access denied', extensions: { code: 'FORBIDDEN' } },
        ],
      });
      let pendingRefresh: Promise<unknown> | undefined;
      if (pageKind === 'initial') {
        executions[0].emit(undefined, forbidden);
      } else {
        const nextPage = root.query.fetchNextPage();
        pendingRefresh = root.query.refetch();
        executions[1].emit(undefined, forbidden);
        await nextPage;
        await vi.advanceTimersByTimeAsync(0);
        executions[2].emit({
          user: {
            ...cachedPage.user,
            emailThread: {
              ...cachedPage.user.emailThread!,
              messages: threadMessages(0, 20),
            },
          },
        });
        await vi.advanceTimersByTimeAsync(0);
      }
      expect(executions).toHaveLength(pageKind === 'initial' ? 1 : 4);
      expect(root.query.isError).toBe(true);
      expect(mapGraphqlThreadError(root.query.error!).errors[0].code).toBe(
        'FORBIDDEN'
      );

      answer({ revision: '1', records: [] });
      await vi.advanceTimersByTimeAsync(0);
      await pendingRefresh;
      const replacementIndex = pageKind === 'initial' ? 1 : 4;
      expect(executions).toHaveLength(replacementIndex + 1);
      const replacement = executions[replacementIndex];
      expect(replacement.offset).toBe(0);
      // While the same-ID replacement read is pending, keep the structural
      // access error authoritative so the revoked thread never reappears.
      expect(root.query.data).toBeUndefined();
      expect(root.query.isError).toBe(true);
      expect(root.query.isPending).toBe(false);
      expect(mapGraphqlThreadError(root.query.error!).errors[0].code).toBe(
        'FORBIDDEN'
      );

      // Neither a stale cache hit, an offline revalidation failure, a non-stale
      // affected cache reread, nor another same-ID policy change may clear the
      // access error or expose revoked content.
      replacement.emit(
        {
          user: {
            ...cachedPage.user,
            emailThread: {
              ...cachedPage.user.emailThread!,
              messages: threadMessages(0, 5),
            },
          },
        },
        undefined,
        true,
        { source: 'normalized-cache-hit' }
      );
      expect(root.query.data).toBeUndefined();
      expect(root.query.isError).toBe(true);
      expect(mapGraphqlThreadError(root.query.error!).errors[0].code).toBe(
        'FORBIDDEN'
      );

      replacement.emit(
        undefined,
        new CombinedError({ networkError: new TypeError('Failed to fetch') })
      );
      expect(root.query.data).toBeUndefined();
      expect(root.query.isError).toBe(true);
      expect(mapGraphqlThreadError(root.query.error!).errors[0].code).toBe(
        'FORBIDDEN'
      );

      replacement.emit(
        {
          user: {
            ...cachedPage.user,
            emailThread: {
              ...cachedPage.user.emailThread!,
              messages: threadMessages(0, 5),
            },
          },
        },
        undefined,
        false,
        { source: 'affected-cache-reread' }
      );
      expect(root.query.data).toBeUndefined();
      expect(root.query.isError).toBe(true);
      expect(mapGraphqlThreadError(root.query.error!).errors[0].code).toBe(
        'FORBIDDEN'
      );

      // A later same-ID policy switch after a stale/cache hit must still keep
      // previousData disabled and keep FORBIDDEN authoritative on a cache miss.
      changed();
      answer({
        revision: '2',
        records: [
          {
            recordKey: 'GraphqlSoupEmailThread:thread-1',
            record: { id: 'thread-1', cacheProjection: null },
            identity: { pending: true, mutationUuid: 'draft' },
          },
        ],
      });
      await vi.advanceTimersByTimeAsync(0);
      expect(executions).toHaveLength(replacementIndex + 2);
      executions[replacementIndex + 1].emit(undefined, undefined, false, {
        source: 'normalized-cache-hit',
      });
      expect(root.query.data).toBeUndefined();
      expect(root.query.isError).toBe(true);
      expect(mapGraphqlThreadError(root.query.error!).errors[0].code).toBe(
        'FORBIDDEN'
      );

      // A fresh non-stale live-network server answer restores access.
      changed();
      answer({ revision: '3', records: [] });
      await vi.advanceTimersByTimeAsync(0);
      expect(executions).toHaveLength(replacementIndex + 3);
      executions[replacementIndex + 2].emit(
        {
          user: {
            ...cachedPage.user,
            emailThread: {
              ...cachedPage.user.emailThread!,
              messages: threadMessages(0, 5),
            },
          },
        },
        undefined,
        false,
        { source: 'live-network' }
      );
      expect(root.query.isError).toBe(false);
      expect(root.query.isSuccess).toBe(true);
      expect(root.query.error).toBeNull();
      expect(root.query.data?.pages[0].messages).toHaveLength(5);
    } finally {
      root.dispose();
      vi.useRealTimers();
    }
  }
);

it('clears a server NOT_FOUND once a slow-identity unsynced local draft loads from cache-only', async () => {
  vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout'] });
  initializeClientMock.mockReset();
  executeQueryMock.mockReset();
  cacheEnabledMock.mockReturnValue(true);
  let answer = (_result: unknown) => {};
  hostMock.mockReturnValue({
    readRecordsByKeys: () =>
      new Promise((resolve) => {
        answer = resolve;
      }),
    onCacheChanged: () => () => {},
  });
  const executions: Array<{
    policy: OperationContext['requestPolicy'];
    emit(
      data?: EmailThreadPageQuery,
      error?: CombinedError,
      metadata?: NormalizedCacheResultMetadata
    ): void;
  }> = [];
  executeQueryMock.mockImplementation(
    (
      request: GraphQLRequest<
        EmailThreadPageQuery,
        EmailThreadPageQueryVariables
      >,
      context: Partial<OperationContext>
    ) => {
      const stream = makeSubject<OperationResult<EmailThreadPageQuery>>();
      const operation = makeOperation('query', request, {
        url: '/graphql',
        requestPolicy: 'cache-first',
        ...context,
      });
      executions.push({
        policy: operation.context.requestPolicy,
        emit: (data, error, metadata) => {
          const base: OperationResult<EmailThreadPageQuery> = {
            operation,
            stale: false,
            hasNext: false,
            data,
            error,
          };
          stream.next(metadata ? withResultMetadata(base, metadata) : base);
        },
      });
      return stream.source;
    }
  );
  const root = createRoot((dispose) => ({
    dispose,
    ...createGraphqlEmailThreadQuery(
      () => 'local-thread',
      () => ({ enabled: true })
    ),
  }));
  try {
    await vi.advanceTimersByTimeAsync(1000);
    expect(executions).toHaveLength(1);
    expect(executions[0].policy).toBe('network-only');
    executions[0].emit({ user: { ...cachedPage.user, emailThread: null } });
    expect(root.query.isError).toBe(true);
    expect(mapGraphqlThreadError(root.query.error!).errors[0].code).toBe(
      'NOT_FOUND'
    );

    answer({
      revision: '1',
      records: [
        {
          recordKey: 'GraphqlSoupEmailThread:local-thread',
          record: { id: 'local-thread', cacheProjection: null },
          identity: { pending: true, mutationUuid: 'draft' },
        },
      ],
    });
    await vi.advanceTimersByTimeAsync(0);
    expect(executions).toHaveLength(2);
    expect(executions[1].policy).toBe('cache-only');
    executions[1].emit(
      {
        user: {
          ...cachedPage.user,
          emailThread: {
            ...cachedPage.user.emailThread!,
            id: 'local-thread',
            messages: threadMessages(0, 1),
          },
        },
      },
      undefined,
      { source: 'normalized-cache-hit' }
    );
    expect(root.query.isError).toBe(false);
    expect(root.query.isSuccess).toBe(true);
    expect(root.query.error).toBeNull();
    expect(root.query.data?.pages[0].db_id).toBe('local-thread');
  } finally {
    root.dispose();
    vi.useRealTimers();
  }
});

it('does not carry NOT_FOUND when a failed resolver returns emailThread: null with a non-structural error', async () => {
  vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout'] });
  initializeClientMock.mockReset();
  executeQueryMock.mockReset();
  cacheEnabledMock.mockReturnValue(true);
  let answer = (_result: unknown) => {};
  hostMock.mockReturnValue({
    readRecordsByKeys: () =>
      new Promise((resolve) => {
        answer = resolve;
      }),
    onCacheChanged: () => () => {},
  });
  const executions: Array<{
    emit(
      data?: EmailThreadPageQuery,
      error?: CombinedError,
      stale?: boolean,
      metadata?: NormalizedCacheResultMetadata
    ): void;
  }> = [];
  executeQueryMock.mockImplementation(
    (
      request: GraphQLRequest<
        EmailThreadPageQuery,
        EmailThreadPageQueryVariables
      >,
      context: Partial<OperationContext>
    ) => {
      const stream = makeSubject<OperationResult<EmailThreadPageQuery>>();
      const operation = makeOperation('query', request, {
        url: '/graphql',
        requestPolicy: 'cache-first',
        ...context,
      });
      executions.push({
        emit: (data, error, stale = false, metadata) => {
          const base: OperationResult<EmailThreadPageQuery> = {
            operation,
            stale,
            hasNext: false,
            data,
            error,
          };
          stream.next(metadata ? withResultMetadata(base, metadata) : base);
        },
      });
      return stream.source;
    }
  );
  const root = createRoot((dispose) => ({
    dispose,
    ...createGraphqlEmailThreadQuery(
      () => 'thread-1',
      () => ({ enabled: true })
    ),
  }));
  try {
    await vi.advanceTimersByTimeAsync(1000);
    expect(executions).toHaveLength(1);
    executions[0].emit(
      { user: { ...cachedPage.user, emailThread: null } },
      new CombinedError({
        graphQLErrors: [
          { message: 'Lookup failed', extensions: { code: 'INTERNAL' } },
        ],
      })
    );
    expect(root.query.isError).toBe(true);

    answer({ revision: '1', records: [] });
    await vi.advanceTimersByTimeAsync(0);
    expect(executions).toHaveLength(2);
    expect(root.query.isError).toBe(false);
    executions[1].emit(cachedPage, undefined, true, {
      source: 'normalized-cache-hit',
    });
    expect(root.query.isError).toBe(false);
    expect(root.query.isSuccess).toBe(true);
    expect(root.query.data?.pages[0].db_id).toBe('thread-1');
  } finally {
    root.dispose();
    vi.useRealTimers();
  }
});

it('does not retain a mixed page chain across a same-ID policy change when an alias repoints to another canonical thread', async () => {
  vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout'] });
  initializeClientMock.mockReset();
  executeQueryMock.mockReset();
  cacheEnabledMock.mockReturnValue(true);
  let answer = (_result: unknown) => {};
  hostMock.mockReturnValue({
    readRecordsByKeys: () =>
      new Promise((resolve) => {
        answer = resolve;
      }),
    onCacheChanged: () => () => {},
  });
  const executions: Array<{
    offset: number;
    emit(data?: EmailThreadPageQuery, error?: CombinedError): void;
  }> = [];
  executeQueryMock.mockImplementation(
    (
      request: GraphQLRequest<
        EmailThreadPageQuery,
        EmailThreadPageQueryVariables
      >,
      context: Partial<OperationContext>
    ) => {
      const stream = makeSubject<OperationResult<EmailThreadPageQuery>>();
      const operation = makeOperation('query', request, {
        url: '/graphql',
        requestPolicy: 'cache-first',
        ...context,
      });
      executions.push({
        offset: request.variables.offset,
        emit: (data, error) =>
          stream.next({
            operation,
            stale: false,
            hasNext: false,
            data,
            error,
          }),
      });
      return stream.source;
    }
  );
  const pageFor = (id: string, start: number, count: number) => ({
    user: {
      ...cachedPage.user,
      emailThread: {
        ...cachedPage.user.emailThread!,
        id,
        messages: threadMessages(start, count),
      },
    },
  });
  const root = createRoot((dispose) => ({
    dispose,
    ...createGraphqlEmailThreadQuery(
      () => 'alias-a',
      () => ({ enabled: true })
    ),
  }));
  try {
    await vi.advanceTimersByTimeAsync(1000);
    executions[0].emit(pageFor('thread-b', 0, 20));
    const nextPage = root.query.fetchNextPage();
    executions[1].emit(pageFor('thread-b', 20, 5));
    await nextPage;
    expect(root.query.data?.pages.map((page) => page.db_id)).toEqual([
      'thread-b',
      'thread-b',
    ]);

    // Refetch publishes thread-c on page 0 while page 1 still holds thread-b.
    const pendingRefresh = root.query.refetch();
    executions[2].emit(pageFor('thread-c', 0, 20));
    await vi.advanceTimersByTimeAsync(0);
    expect(executions.map((entry) => entry.offset)).toEqual([0, 20, 0, 20]);

    answer({ revision: '1', records: [] });
    await vi.advanceTimersByTimeAsync(0);
    await pendingRefresh;
    expect(executions).toHaveLength(5);
    expect(executions[4].offset).toBe(0);
    expect(root.query.data).toBeUndefined();
    executions[4].emit(
      undefined,
      new CombinedError({ networkError: new TypeError('Failed to fetch') })
    );
    expect(root.query.data).toBeUndefined();
  } finally {
    root.dispose();
    vi.useRealTimers();
  }
});

it.each(['recovered', 'dropped', 'dropped-then-offline'] as const)(
  'restores retention once a failed continuation page is %s',
  async (resolution) => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout'] });
    initializeClientMock.mockReset();
    executeQueryMock.mockReset();
    cacheEnabledMock.mockReturnValue(true);
    let answer = (_result: unknown) => {};
    hostMock.mockReturnValue({
      readRecordsByKeys: () =>
        new Promise((resolve) => {
          answer = resolve;
        }),
      onCacheChanged: () => () => {},
    });
    const executions: Array<{
      offset: number;
      emit(data?: EmailThreadPageQuery, error?: CombinedError): void;
    }> = [];
    executeQueryMock.mockImplementation(
      (
        request: GraphQLRequest<
          EmailThreadPageQuery,
          EmailThreadPageQueryVariables
        >,
        context: Partial<OperationContext>
      ) => {
        const stream = makeSubject<OperationResult<EmailThreadPageQuery>>();
        const operation = makeOperation('query', request, {
          url: '/graphql',
          requestPolicy: 'cache-first',
          ...context,
        });
        executions.push({
          offset: request.variables.offset,
          emit: (data, error) =>
            stream.next({
              operation,
              stale: false,
              hasNext: false,
              data,
              error,
            }),
        });
        return stream.source;
      }
    );
    const root = createRoot((dispose) => ({
      dispose,
      ...createGraphqlEmailThreadQuery(
        () => 'thread-1',
        () => ({ enabled: true })
      ),
    }));
    try {
      await vi.advanceTimersByTimeAsync(1000);
      executions[0].emit({
        user: {
          ...cachedPage.user,
          emailThread: {
            ...cachedPage.user.emailThread!,
            messages: threadMessages(0, 20),
          },
        },
      });
      const failedNext = root.query.fetchNextPage();
      executions[1].emit(
        undefined,
        new CombinedError({
          graphQLErrors: [
            { message: 'Access denied', extensions: { code: 'FORBIDDEN' } },
          ],
        })
      );
      await failedNext;
      expect(root.query.isError).toBe(true);

      if (resolution === 'recovered') {
        const retryNext = root.query.fetchNextPage();
        executions[2].emit({
          user: {
            ...cachedPage.user,
            emailThread: {
              ...cachedPage.user.emailThread!,
              messages: threadMessages(20, 5),
            },
          },
        });
        await retryNext;
      } else {
        const refresh = root.query.refetch();
        executions[2].emit({
          user: {
            ...cachedPage.user,
            emailThread: {
              ...cachedPage.user.emailThread!,
              messages: threadMessages(0, 5),
            },
          },
        });
        await refresh;
      }
      expect(root.query.isError).toBe(false);
      const loaded = root.query.data;

      if (resolution === 'dropped-then-offline') {
        const offlineRefresh = root.query.refetch();
        executions[3].emit(
          undefined,
          new CombinedError({ networkError: new TypeError('Failed to fetch') })
        );
        await offlineRefresh;
      }
      const expectedOffsetsBeforeIdentity =
        resolution === 'recovered'
          ? [0, 20, 20]
          : resolution === 'dropped'
            ? [0, 20, 0]
            : [0, 20, 0, 0];
      expect(executions.map((entry) => entry.offset)).toEqual(
        expectedOffsetsBeforeIdentity
      );

      answer({ revision: '1', records: [] });
      await vi.advanceTimersByTimeAsync(0);
      expect(executions).toHaveLength(expectedOffsetsBeforeIdentity.length + 1);
      const replacement = executions[expectedOffsetsBeforeIdentity.length];
      expect(replacement.offset).toBe(0);
      expect(root.query.data).toBe(loaded);
      replacement.emit(
        undefined,
        new CombinedError({ networkError: new TypeError('Failed to fetch') })
      );
      expect(root.query.data).toBe(loaded);
      expect(root.query.isError).toBe(true);
      expect(mapGraphqlThreadError(root.query.error!).errors[0].code).toBe(
        'UNKNOWN'
      );
    } finally {
      root.dispose();
      vi.useRealTimers();
    }
  }
);

it('reads the thread from the server when the cache does not answer its identity in time', async () => {
  vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout'] });
  initializeClientMock.mockReset();
  executeQueryMock.mockReset();
  cacheEnabledMock.mockReturnValue(true);
  let answer = (_result: unknown) => {};
  hostMock.mockReturnValue({
    readRecordsByKeys: vi.fn(
      () =>
        new Promise((resolve) => {
          answer = resolve;
        })
    ),
    onCacheChanged: () => () => {},
  });
  executeQueryMock.mockImplementation(() => makeSubject().source);
  const root = createRoot((dispose) => ({
    dispose,
    ...createGraphqlEmailThreadQuery(
      () => 'thread-1',
      () => ({ enabled: true })
    ),
  }));
  try {
    expect(root.identityPending()).toBe(true);
    await vi.advanceTimersByTimeAsync(999);
    expect(executeQueryMock).not.toHaveBeenCalled();

    await vi.advanceTimersByTimeAsync(1);
    expect(root.identityPending()).toBe(false);
    expect(executeQueryMock).toHaveBeenCalledOnce();
    expect(executeQueryMock.mock.calls[0][0].variables.threadId).toBe(
      'thread-1'
    );
    expect(executeQueryMock.mock.calls[0][1].requestPolicy).toBe(
      'network-only'
    );
    expect(executeQueryMock.mock.calls[0][1].persistResult).toBe(false);

    // The cache's late answer takes over.
    answer({ revision: '1', records: [] });
    await vi.waitFor(() =>
      expect(executeQueryMock.mock.calls.at(-1)?.[1].requestPolicy).toBe(
        'cache-and-network'
      )
    );
    expect(executeQueryMock.mock.calls.at(-1)?.[1].persistResult).toBe(
      undefined
    );
  } finally {
    root.dispose();
    vi.useRealTimers();
  }
});

it('applies identity answers that later lookups overtook, in order', async () => {
  vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout'] });
  initializeClientMock.mockReset();
  executeQueryMock.mockReset();
  cacheEnabledMock.mockReturnValue(true);
  let changed = () => {};
  const answers: Array<(result: unknown) => void> = [];
  const read = vi.fn(
    () =>
      new Promise((resolve) => {
        answers.push(resolve);
      })
  );
  hostMock.mockReturnValue({
    readRecordsByKeys: read,
    onCacheChanged: (callback: () => void) => {
      changed = callback;
      return () => {};
    },
  });
  executeQueryMock.mockImplementation(() => makeSubject().source);
  const root = createRoot((dispose) => ({
    dispose,
    ...createGraphqlEmailThreadQuery(
      () => 'thread-1',
      () => ({ enabled: true })
    ),
  }));
  try {
    await vi.waitFor(() => expect(read).toHaveBeenCalledOnce());
    // A busy cache reports changes faster than it answers the read.
    for (let i = 0; i < 3; i++) changed();
    expect(read).toHaveBeenCalledTimes(4);

    answers[0]({ revision: '1', records: [] });
    await vi.waitFor(() => expect(executeQueryMock).toHaveBeenCalledOnce());
    expect(executeQueryMock.mock.calls[0][1].requestPolicy).toBe(
      'cache-and-network'
    );

    answers[3]({
      revision: '4',
      records: [
        {
          recordKey: 'GraphqlSoupEmailThread:thread-1',
          record: { id: 'thread-1', cacheProjection: null },
          identity: { pending: true, mutationUuid: 'draft' },
        },
      ],
    });
    await vi.waitFor(() =>
      expect(executeQueryMock.mock.calls.at(-1)?.[1].requestPolicy).toBe(
        'cache-only'
      )
    );
    // An older lookup answering late does not undo a newer answer.
    const calls = executeQueryMock.mock.calls.length;
    answers[2]({ revision: '3', records: [] });
    await vi.advanceTimersByTimeAsync(0);
    expect(executeQueryMock.mock.calls).toHaveLength(calls);
  } finally {
    root.dispose();
    vi.useRealTimers();
  }
});

it('keeps looking up an identity after a lookup the cache never answers', async () => {
  vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout'] });
  initializeClientMock.mockReset();
  executeQueryMock.mockReset();
  cacheEnabledMock.mockReturnValue(true);
  let changed = () => {};
  const read = vi
    .fn()
    .mockReturnValueOnce(new Promise(() => {}))
    .mockResolvedValue({ revision: '2', records: [] });
  hostMock.mockReturnValue({
    readRecordsByKeys: read,
    onCacheChanged: (callback: () => void) => {
      changed = callback;
      return () => {};
    },
  });
  executeQueryMock.mockImplementation(() => makeSubject().source);
  const root = createRoot((dispose) => ({
    dispose,
    ...createGraphqlEmailThreadQuery(
      () => 'thread-1',
      () => ({ enabled: true })
    ),
  }));
  try {
    await vi.advanceTimersByTimeAsync(1000);
    expect(executeQueryMock.mock.calls.at(-1)?.[1].requestPolicy).toBe(
      'network-only'
    );

    // The first read is still pending; the cache answers the next one.
    changed();
    await vi.waitFor(() =>
      expect(executeQueryMock.mock.calls.at(-1)?.[1].requestPolicy).toBe(
        'cache-and-network'
      )
    );
    expect(read).toHaveBeenCalledTimes(2);
  } finally {
    root.dispose();
    vi.useRealTimers();
  }
});

it('does not query a local route when cache initialization fails', async () => {
  initializeClientMock.mockReset();
  executeQueryMock.mockReset();
  queryMock.mockReset();
  cacheEnabledMock.mockReturnValue(true);
  hostMock.mockReturnValue(undefined);
  const root = createRoot((dispose) => ({
    dispose,
    ...createGraphqlEmailThreadQuery(
      () => 'local-thread',
      () => ({ enabled: true })
    ),
  }));
  try {
    await Promise.resolve();
    await Promise.resolve();
    expect(executeQueryMock).not.toHaveBeenCalled();
    await expect(fetchGraphqlEmailThread('local-thread')).rejects.toThrow(
      'identity is unknown'
    );
    expect(queryMock).not.toHaveBeenCalled();
  } finally {
    root.dispose();
  }
});

it('preserves loaded older pages while saving a reply to an existing server thread', async () => {
  initializeClientMock.mockReset();
  executeQueryMock.mockReset();
  cacheEnabledMock.mockReturnValue(true);
  let pending = false;
  let changed = () => {};
  hostMock.mockReturnValue({
    readRecordsByKeys: vi.fn(async () => ({
      revision: '1',
      records: [
        {
          recordKey: 'GraphqlSoupEmailThread:thread-1',
          record: { id: 'thread-1', cacheProjection: 'server-capsule' },
          identity: { pending, mutationUuid: 'draft' },
        },
      ],
    })),
    onCacheChanged: (callback: () => void) => {
      changed = callback;
      return () => {};
    },
  });
  const executions: Array<{
    offset: number;
    policy: string | undefined;
    emit(): void;
  }> = [];
  executeQueryMock.mockImplementation(
    (
      request: GraphQLRequest<
        EmailThreadPageQuery,
        EmailThreadPageQueryVariables
      >,
      context: Partial<OperationContext>
    ) => {
      const stream = makeSubject<OperationResult<EmailThreadPageQuery>>();
      const operation = makeOperation('query', request, {
        url: '/graphql',
        requestPolicy: 'cache-first',
        ...context,
      });
      executions.push({
        offset: request.variables.offset,
        policy: context.requestPolicy,
        emit() {
          stream.next({
            operation,
            stale: false,
            hasNext: false,
            data: {
              user: {
                ...cachedPage.user,
                emailThread: {
                  ...cachedPage.user.emailThread!,
                  messages: threadMessages(request.variables.offset, 20),
                },
              },
            },
          });
        },
      });
      return stream.source;
    }
  );
  const root = createRoot((dispose) => ({
    dispose,
    ...createGraphqlEmailThreadQuery(
      () => 'thread-1',
      () => ({ enabled: true })
    ),
  }));
  try {
    await vi.waitFor(() => expect(executions).toHaveLength(1));
    executions[0].emit();
    const fetchNext = root.query.fetchNextPage();
    await vi.waitFor(() => expect(executions).toHaveLength(2));
    expect(executions[1].offset).toBe(20);
    executions[1].emit();
    await fetchNext;
    expect(root.query.data?.pages).toHaveLength(2);
    pending = true;
    changed();
    await new Promise((resolve) => setTimeout(resolve, 0));
    expect(executions).toHaveLength(2);
    expect(root.query.data?.pages).toHaveLength(2);
    pending = false;
    changed();
    await new Promise((resolve) => setTimeout(resolve, 0));
    expect(executions).toHaveLength(2);
    expect(root.query.data?.pages).toHaveLength(2);
  } finally {
    root.dispose();
  }
});
