import { fetchToken } from '@core/util/fetchWithToken';
import type { NormalizedCacheExchangeOptions } from '@graphql-cache/exchange/normalized-cache-exchange';
import type { CacheHost } from '@graphql-cache/host/types';
import type { BrowserTursoCacheRolloutDecision } from '@graphql-cache/rollout-policy';
import type { Operation } from '@urql/core';
import { parse } from 'graphql';
import { err, ok } from 'neverthrow';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { make, pipe, toPromise } from 'wonka';
import type { ChannelListNotificationFieldsFragment } from './graphql/generated/graphql';

const mocks = vi.hoisted(() => {
  let enabled = true;
  let tauri = false;
  let signedIn = true;
  let releaseApi: (() => void) | undefined;
  let markApiStarted: (() => void) | undefined;
  const apiStarted = () =>
    new Promise<void>((resolve) => {
      markApiStarted = resolve;
    });
  let queuedMutationCount = 0;
  let initializationErrorHandler: ((error: Error) => void) | undefined;
  let supersededHandler: (() => void) | undefined;
  let unavailableHandler: ((error: Error) => void) | undefined;
  let availableHandler: (() => void) | undefined;
  const cleanupOrder: string[] = [];
  const host = {
    disabled: false,
    currentRevision: vi.fn(async () => '1'),
    onCacheGenerationChanged: vi.fn<CacheHost['onCacheGenerationChanged']>(
      () => () => {}
    ),
    onChannelChanged: vi.fn<CacheHost['onChannelChanged']>(() => () => {}),
    inspectMutations: vi.fn(async () => []),
    dispose: vi.fn(() => cleanupOrder.push('host')),
    enqueueOptimisticMutation: vi.fn(async () => {
      queuedMutationCount += 1;
      return { transactionId: 'tx-1', initialClaim: { kind: 'not-runnable' } };
    }),
    commitOptimisticWrite: vi.fn(async () => {
      queuedMutationCount -= 1;
      return {
        changed: [],
        affectedOps: [],
        reset: false,
        revalidations: [],
      };
    }),
  };
  const apiCall = vi.fn(async () => {
    markApiStarted?.();
    await new Promise<void>((resolve) => {
      releaseApi = resolve;
    });
    return { data: { committed: true } };
  });
  const plainClient = { kind: 'plain' };
  const realtimeClient = { kind: 'realtime' };
  const replaceSubscriptions = vi.fn();
  const subscriptionsConnected = vi.fn();
  const socketConnected = vi.fn();
  const socketClosed = vi.fn();
  const updatesLiveSince = vi.fn((): number | undefined => undefined);
  const soupSubscription = vi.fn((): object | undefined => undefined);
  // The `on` handlers of each graphql-ws client the page created.
  const websocketHandlers: Array<{
    connected?: (socket: unknown) => void;
    closed?: (event: unknown) => void;
  }> = [];
  // The socket identity queries each graphql-ws client was asked to run.
  const websocketQueries: Array<{
    query: string;
    sink: {
      next: (result: { data?: { user: { id: string } | null } }) => void;
      complete: () => void;
    };
  }> = [];
  const websocketTerminations = vi.fn();
  // The URL each graphql-ws client resolves before it opens a socket.
  const websocketUrls: Array<() => Promise<string>> = [];
  const resolveWebSocketUrl = vi.fn(async () => 'ws://dss.test');
  const websocketDisposals = vi.fn(async () => {});
  // The live notification handlers each client's receipt exchange was given.
  const notificationPatchHandlers: Array<
    (patch: unknown, span: { error: () => void; setAttr: () => void }) => void
  > = [];
  const platformFetch = vi.fn();
  const toastFailure = vi.fn();
  return {
    get enabled() {
      return enabled;
    },
    set enabled(value: boolean) {
      enabled = value;
    },
    get tauri() {
      return tauri;
    },
    set tauri(value: boolean) {
      tauri = value;
    },
    get signedIn() {
      return signedIn;
    },
    set signedIn(value: boolean) {
      signedIn = value;
    },
    host,
    apiCall,
    apiStarted,
    releaseApi: () => releaseApi?.(),
    resetQueue: () => {
      websocketHandlers.length = 0;
      websocketUrls.length = 0;
      websocketQueries.length = 0;
      notificationPatchHandlers.length = 0;
      queuedMutationCount = 0;
      cleanupOrder.length = 0;
      initializationErrorHandler = undefined;
      supersededHandler = undefined;
      unavailableHandler = undefined;
      availableHandler = undefined;
    },
    queueDepth: () => queuedMutationCount,
    recordSubscriptionDisposal: () => cleanupOrder.push('subscriptions'),
    recordSubscriptionsOptions: vi.fn((_options: unknown) => ({})),
    cleanupOrder: () => [...cleanupOrder],
    failInitialization: (
      error = new Error('injected initialization failure')
    ) => initializationErrorHandler?.(error),
    supersede: () => supersededHandler?.(),
    unavailable: (error: Error) => unavailableHandler?.(error),
    available: () => availableHandler?.(),
    reloadForSupersededCache: vi.fn(),
    plainClient,
    realtimeClient,
    replaceSubscriptions,
    subscriptionsConnected,
    socketConnected,
    socketClosed,
    updatesLiveSince,
    soupSubscription,
    websocketHandlers,
    websocketQueries,
    websocketTerminations,
    websocketUrls,
    resolveWebSocketUrl,
    websocketDisposals,
    notificationPatchHandlers,
    initializeCrmCacheOwner: vi.fn(async () => {}),
    cachedQuery: vi.fn(),
    platformFetch,
    toastFailure,
    telemetryError: vi.fn(),
    telemetryWarn: vi.fn(),
    // Depth of anonymous spans running now: logs inside get no user id.
    anonymousDepth: 0,
    spans: [] as Array<{
      name: string;
      attrs: Record<string, unknown>;
      end: ReturnType<typeof vi.fn>;
    }>,
    traceparent: '00-0af7651916cd43dd8448eb211c80319c-b7ad6b7169203331-01',
    normalizedCacheExchange: vi.fn(
      (host: unknown, _options?: NormalizedCacheExchangeOptions) => ({
        kind: 'cache',
        host,
      })
    ),
    registerCacheHost: vi.fn(
      (
        _host: CacheHost,
        _recover?: (error: unknown) => CacheHost | undefined,
        _clearTimeoutMs?: number
      ) =>
        () => {}
    ),
    createWorkerCacheHost: vi.fn(
      (options: {
        onInitializationError?: (error: Error) => void;
        onSuperseded?: () => void;
        onUnavailable?: (error: Error) => void;
        onAvailable?: () => void;
      }) => {
        initializationErrorHandler = options.onInitializationError;
        supersededHandler = options.onSuperseded;
        unavailableHandler = options.onUnavailable;
        availableHandler = options.onAvailable;
        return host;
      }
    ),
    createTauriCacheHost: vi.fn(
      (options: { onInitializationError?: (error: Error) => void }) => {
        initializationErrorHandler = options.onInitializationError;
        return host;
      }
    ),
  };
});

vi.mock('@core/component/Toast/Toast', () => ({
  toast: { failure: mocks.toastFailure },
}));
vi.mock('@core/constant/featureFlags', () => ({
  ENABLE_BEARER_TOKEN_AUTH: false,
}));
vi.mock('@core/constant/servers', async (importOriginal) => ({
  ...(await importOriginal<typeof import('@core/constant/servers')>()),
  SERVER_HOSTS: { 'document-storage-service': 'http://dss.test' },
}));
vi.mock('@core/util/cookies', () => ({
  hasLoginCookie: () => mocks.signedIn,
}));
vi.mock('@core/util/fetchWithToken', () => ({ fetchToken: vi.fn() }));
vi.mock('@core/util/reloadForNewerBuild', () => ({
  reloadForSupersededCache: mocks.reloadForSupersededCache,
  holdAutomaticReload: () => () => undefined,
}));
vi.mock('@core/util/platform', async (importOriginal) => ({
  ...(await importOriginal<typeof import('@core/util/platform')>()),
  isPlatform: () => false,
  isTauri: () => mocks.tauri,
}));
// Recovery lifecycle is covered with its real store in local-drafts.test.ts.
vi.mock('@queries/email/local-drafts', () => ({
  localDraftQueueLifecycle: () => ({}),
}));
vi.mock('@core/util/platformFetch', () => ({
  platformFetch: mocks.platformFetch,
}));
vi.mock('./crm-access-cache', () => ({
  installCrmCacheHost: vi.fn(),
  initializeCrmCacheOwner: mocks.initializeCrmCacheOwner,
}));
vi.mock('@graphql-cache/rollout', () => ({
  getBrowserTursoCacheRolloutDecision: (): BrowserTursoCacheRolloutDecision => {
    const enabled = mocks.tauri || mocks.enabled;
    return {
      enabled,
      cohort: mocks.tauri ? 'unknown' : enabled ? 'treatment' : 'control',
      reason: mocks.tauri
        ? 'tauri-native-unchanged'
        : enabled
          ? 'graphql-transport-enabled'
          : 'emergency-disabled',
      nativeCacheUnchanged: mocks.tauri,
    };
  },
}));
vi.mock('@graphql-cache/index', () => ({
  createWorkerCacheHost: mocks.createWorkerCacheHost,
  createTauriCacheHost: mocks.createTauriCacheHost,
  entityFromArgument: () => () => undefined,
}));
vi.mock('@graphql-cache/lifecycle', () => ({
  LOGOUT_CLEAR_TIMEOUT_MS: 10_000,
  registerCacheHost: mocks.registerCacheHost,
}));
vi.mock('@graphql-cache/scope', () => ({
  getOrCreateCacheScope: () => 'anonymous-scope',
}));
vi.mock('@graphql-cache/exchange/normalized-cache-exchange', () => ({
  HYDRATE_ONLY_CONTEXT_KEY: 'normalizedCacheHydrateOnly',
  normalizedCacheExchange: mocks.normalizedCacheExchange,
}));
vi.mock('@macro-inc/observability', async (importOriginal) => {
  const actual =
    await importOriginal<typeof import('@macro-inc/observability')>();
  return {
    ...actual,
    Telemetry: Object.assign(Object.create(actual.Telemetry), {
      error: mocks.telemetryError,
      warn: mocks.telemetryWarn,
      captureContext: () => ({ run: <T>(work: () => T) => work() }),
      anonymousSpan: (name: string) => {
        const attrs: Record<string, unknown> = {};
        const end = vi.fn();
        mocks.spans.push({ name, attrs, end });
        return Object.assign(Object.create(actual.NOOP_SPAN), {
          setAttr: (key: string, value: unknown) => {
            attrs[key] = value;
          },
          end,
          run: <T>(work: () => T): T => {
            mocks.anonymousDepth += 1;
            try {
              return work();
            } finally {
              mocks.anonymousDepth -= 1;
            }
          },
        });
      },
      span: (
        name: string,
        optionsOrWork?: unknown,
        work?: (span: typeof actual.NOOP_SPAN) => Promise<unknown>
      ) => {
        const attrs: Record<string, unknown> = {};
        const end = vi.fn();
        mocks.spans.push({ name, attrs, end });
        const span = Object.assign(Object.create(actual.NOOP_SPAN), {
          setAttr: (key: string, value: unknown) => {
            attrs[key] = value;
          },
          end,
          injectTraceHeaders: (headers: Record<string, string>) => {
            headers.traceparent = mocks.traceparent;
          },
        });
        const operation =
          typeof optionsOrWork === 'function'
            ? (optionsOrWork as typeof work)
            : work;
        return operation ? operation(span) : span;
      },
    }),
  };
});
vi.mock('@service-auth/fetch', () => ({ getMacroApiToken: vi.fn() }));
vi.mock('graphql-ws', () => ({
  createClient: (options: {
    url: () => Promise<string>;
    on?: (typeof mocks.websocketHandlers)[number];
  }) => {
    mocks.websocketHandlers.push(options.on ?? {});
    mocks.websocketUrls.push(options.url);
    return {
      subscribe: vi.fn(
        (
          payload: { query: string },
          sink: (typeof mocks.websocketQueries)[number]['sink']
        ) => {
          mocks.websocketQueries.push({ query: payload.query, sink });
          return () => {};
        }
      ),
      terminate: mocks.websocketTerminations,
      dispose: mocks.websocketDisposals,
    };
  },
}));
vi.mock('../../queries/optimistic-resolvers', () => ({
  soupOptimisticResolvers: [],
}));
vi.mock('./graphql/generated/graphql', async (importOriginal) => ({
  ...(await importOriginal<typeof import('./graphql/generated/graphql')>()),
  GroupSoupDocument: {},
  SoupDocument: {},
}));
vi.mock('./channel-membership', () => ({
  channelMembershipReceiptExchange: () => ({ kind: 'membership-receipt' }),
}));
vi.mock('./graphql-notification-receipt', () => ({
  notificationReceiptExchange: (
    onPatch: (typeof mocks.notificationPatchHandlers)[number]
  ) => {
    mocks.notificationPatchHandlers.push(onPatch);
    return { kind: 'notification-receipt' };
  },
}));
vi.mock('./graphql-soup-websocket', () => ({
  publishNotificationPatch: vi.fn(),
  SOUP_GRAPHQL_WEBSOCKET_RETRY_ATTEMPTS: 0,
  shouldRetryGraphqlSoupWebSocket: () => false,
  waitToRetryGraphqlSoupWebSocket: vi.fn(),
  createGraphqlSoupWebSocketUrlResolver: () => mocks.resolveWebSocketUrl,
  wakeGraphqlSoupWebSocketRetries: vi.fn(),
  createGraphqlSoupWebSocketLiveness: () => ({
    connected: vi.fn(),
    pong: vi.fn(),
    closed: vi.fn(),
  }),
  createGraphqlSoupSubscriptionsLifecycle: (options: unknown) => ({
    ...mocks.recordSubscriptionsOptions(options),
    replace: mocks.replaceSubscriptions,
    connected: mocks.subscriptionsConnected,
    socketConnected: mocks.socketConnected,
    socketClosed: mocks.socketClosed,
    updatesLiveSince: mocks.updatesLiveSince,
    soupSubscription: mocks.soupSubscription,
    dispose: vi.fn(() => mocks.recordSubscriptionDisposal()),
  }),
}));
vi.mock('@urql/core', async (importOriginal) => ({
  ...(await importOriginal<typeof import('@urql/core')>()),
  fetchExchange: { kind: 'fetch' },
  subscriptionExchange: () => ({ kind: 'subscription' }),
  createClient: (options: {
    exchanges: Array<{ kind?: string; host?: typeof mocks.host }>;
  }) => {
    const cacheIndex = options.exchanges.findIndex(
      ({ kind }) => kind === 'cache'
    );
    const subscriptionIndex = options.exchanges.findIndex(
      ({ kind }) => kind === 'subscription'
    );
    if (subscriptionIndex >= 0) {
      const receiptIndex = options.exchanges.findIndex(
        ({ kind }) => kind === 'notification-receipt'
      );
      expect(receiptIndex).toBeGreaterThanOrEqual(0);
      expect(receiptIndex).toBeLessThan(subscriptionIndex);
      if (cacheIndex >= 0) expect(receiptIndex).toBeGreaterThan(cacheIndex);
      const membershipIndex = options.exchanges.findIndex(
        ({ kind }) => kind === 'membership-receipt'
      );
      expect(membershipIndex).toBeGreaterThan(receiptIndex);
      expect(membershipIndex).toBeLessThan(subscriptionIndex);
    }
    const cacheExchange = options.exchanges[cacheIndex];
    if (!cacheExchange?.host) {
      return options.exchanges.some(({ kind }) => kind === 'subscription')
        ? mocks.realtimeClient
        : mocks.plainClient;
    }
    const host = cacheExchange.host;
    return {
      kind: 'cached',
      query: (...args: unknown[]) => mocks.cachedQuery(...args),
      mutation: () => ({
        toPromise: async () => {
          await host.enqueueOptimisticMutation();
          const response = await mocks.apiCall();
          await host.commitOptimisticWrite();
          return response;
        },
      }),
    };
  },
}));

describe('channel list notifications', () => {
  const notification = (
    metadata: ChannelListNotificationFieldsFragment['metadata']
  ): ChannelListNotificationFieldsFragment => ({
    __typename: 'GraphqlNotification',
    id: 'notification',
    eventType: 'channel_message_send',
    entityId: 'channel',
    entityType: 'CHANNEL',
    targetEntityType: 'CHANNEL',
    state: 'UNSEEN',
    sent: true,
    senderId: 'sender',
    createdAt: '2026-01-01T00:00:00Z',
    updatedAt: '2026-01-01T00:00:00Z',
    viewedAt: null,
    metadata,
  });

  it('maps unread sends without inventing missing presentation content', async () => {
    const { mapGraphqlNotification } = await import(
      '@queries/notification/graphql/map-notification'
    );
    const mapped = mapGraphqlNotification(
      notification({
        __typename: 'GraphqlChannelMessageSendMetadata',
        channelMessageSendSender: 'sender',
        channelMessageSendMessageId: 'message',
        channelMessageSendChannelType: 'PRIVATE',
      })
    );
    expect(mapped).toMatchObject({
      id: 'notification',
      entity_id: 'channel',
      entity_type: 'channel',
      state: 'unseen',
      sender_id: 'sender',
      notification_metadata: {
        tag: 'channel_message_send',
        content: {
          messageId: 'message',
          channelType: 'private',
          sender: 'sender',
        },
      },
    });
    expect(mapped.notification_metadata.content).not.toHaveProperty(
      'messageContent',
      ''
    );
    expect(mapped.notification_metadata.content).toHaveProperty(
      'messageContent',
      undefined
    );
    expect(
      mapGraphqlNotification({
        ...notification({
          __typename: 'GraphqlChannelMessageSendMetadata',
          channelMessageSendSender: 'sender',
          channelMessageSendMessageId: 'message',
          channelMessageSendChannelType: 'PRIVATE',
        }),
        state: 'SEEN',
        viewedAt: '2026-01-02T00:00:00Z',
      })
    ).toMatchObject({ state: 'seen', viewed_at: '2026-01-02T00:00:00Z' });
  });

  it('spells a direct message the way notification checks read it', async () => {
    const { mapGraphqlNotification } = await import(
      '@queries/notification/graphql/map-notification'
    );
    const mapped = mapGraphqlNotification(
      notification({
        __typename: 'GraphqlChannelMessageReactionMetadata',
        channelMessageReactionMessageId: 'message',
        channelMessageReactionThreadId: null,
        channelMessageReactionMessageContent: 'Ship it',
        channelMessageReactionEmoji: '❤️',
        channelMessageReactionChannelType: 'DIRECT_MESSAGE',
        channelMessageReactionChannelName: 'Ada',
        channelMessageReactionSenderProfilePictureUrl: null,
      })
    );
    expect(mapped.notification_metadata).toMatchObject({
      tag: 'channel_message_reaction',
      content: { channelType: 'directMessage' },
    });
  });

  it('reads a channel kind it does not know as a named channel', async () => {
    const { mapGraphqlNotification } = await import(
      '@queries/notification/graphql/map-notification'
    );
    const mapped = mapGraphqlNotification(
      notification({
        __typename: 'GraphqlChannelMessageSendMetadata',
        channelMessageSendSender: 'sender',
        channelMessageSendMessageId: 'message',
        channelMessageSendChannelType: 'FUTURE_KIND' as never,
      })
    );
    expect(mapped.notification_metadata).toMatchObject({
      tag: 'channel_message_send',
      content: { channelType: 'public' },
    });
  });

  it('preserves mention and reply thread membership and message targets', async () => {
    const { mapGraphqlNotification } = await import(
      '@queries/notification/graphql/map-notification'
    );
    const { scopeChannelNotificationsForEntity } = await import(
      '../../../features/soup/entity-notifications'
    );
    const mapped = [
      notification({
        __typename: 'GraphqlChannelMessageSendMetadata',
        channelMessageSendSender: 'sender',
        channelMessageSendMessageId: 'top-level',
        channelMessageSendChannelType: 'PRIVATE',
      }),
      {
        ...notification({
          __typename: 'GraphqlChannelMentionMetadata',
          channelMentionMessageId: 'mention',
          channelMentionThreadId: 'thread',
          channelMentionMessageContent: 'Mention',
          channelMentionChannelType: 'PRIVATE',
        }),
        id: 'mention-notification',
        eventType: 'channel_mention',
      },
      {
        ...notification({
          __typename: 'GraphqlChannelReplyMetadata',
          channelReplyMessageId: 'reply',
          channelReplyThreadId: 'thread',
          channelReplyMessageContent: 'Reply',
          channelReplyChannelType: 'PRIVATE',
          channelReplyUserId: 'sender',
          channelReplyThreadParentSenderId: 'parent-sender',
        }),
        id: 'reply-notification',
        eventType: 'channel_message_reply',
      },
    ].map(mapGraphqlNotification);
    expect(
      scopeChannelNotificationsForEntity({ type: 'channel' }, mapped).map(
        (n) => n.id
      )
    ).toEqual(['notification']);
    expect(
      scopeChannelNotificationsForEntity(
        { type: 'channel_thread', messageId: 'thread' },
        mapped
      ).map((n) => n.id)
    ).toEqual(['mention-notification', 'reply-notification']);
    expect(mapped[1].notification_metadata).toMatchObject({
      tag: 'channel_mention',
      content: { messageId: 'mention', threadId: 'thread' },
    });
    expect(mapped[2].notification_metadata).toMatchObject({
      tag: 'channel_message_reply',
      content: { messageId: 'reply', threadId: 'thread' },
    });
  });
});

describe('GraphQL Soup browser cache session gate', () => {
  beforeEach(() => {
    vi.resetModules();
    vi.clearAllMocks();
    mocks.enabled = true;
    mocks.tauri = false;
    mocks.signedIn = true;
    mocks.resetQueue();
    mocks.platformFetch.mockReset();
    mocks.telemetryError.mockReset();
    mocks.telemetryWarn.mockReset();
    mocks.initializeCrmCacheOwner.mockReset().mockResolvedValue(undefined);
  });

  afterEach(async () => {
    const soup = await import('./graphql-soup');
    soup.setGraphqlSoupSessionActive(false);
    vi.unstubAllGlobals();
    vi.useRealTimers();
  });

  it('publishes the client and host before owner initialization can reenter client lookup', async () => {
    const soup = await import('./graphql-soup');
    const { installCrmCacheHost } = await import('./crm-access-cache');
    let reenteredClient: unknown;
    let reenteredHost: unknown;
    vi.mocked(installCrmCacheHost).mockImplementationOnce(() => {
      reenteredClient = soup.getGraphqlSoupClient();
      reenteredHost = soup.getGraphqlSoupCacheHost();
    });

    const client = soup.getGraphqlSoupClient();

    expect(reenteredClient).toBe(client);
    expect(reenteredHost).toBe(soup.getGraphqlSoupCacheHost());
    expect(mocks.createWorkerCacheHost).toHaveBeenCalledOnce();
    expect(mocks.normalizedCacheExchange).toHaveBeenCalledOnce();
  });

  it('starts subscriptions only after the local owner baseline is established', async () => {
    const owner = Promise.withResolvers<void>();
    mocks.initializeCrmCacheOwner.mockReturnValue(owner.promise);
    const soup = await import('./graphql-soup');
    const initialized = soup.initializeGraphqlSoupCache();
    expect(mocks.replaceSubscriptions).not.toHaveBeenCalled();
    expect(mocks.platformFetch).not.toHaveBeenCalled();
    owner.resolve();
    await initialized;
    expect(mocks.replaceSubscriptions).toHaveBeenCalledExactlyOnceWith(
      soup.getGraphqlSoupClient(),
      soup.getGraphqlCacheHost()
    );
    expect(mocks.platformFetch).not.toHaveBeenCalled();
  });

  it('keeps a slow local owner until its own startup deadline', async () => {
    vi.useFakeTimers();
    const owner = Promise.withResolvers<void>();
    mocks.initializeCrmCacheOwner
      .mockReturnValueOnce(owner.promise)
      .mockReturnValueOnce(owner.promise);
    const soup = await import('./graphql-soup');
    const initialized = soup.initializeGraphqlSoupCache();
    const slowHost = soup.getGraphqlCacheHost();
    try {
      // Asset loading and the coordinator's retry backoffs can exceed 1.5s.
      // Root renders independently; this must not retire a healthy late owner.
      await vi.advanceTimersByTimeAsync(2_000);
      expect(soup.getGraphqlCacheHost()).toBe(slowHost);
      expect(slowHost?.disabled).toBe(false);
      expect(mocks.replaceSubscriptions).not.toHaveBeenCalled();
      expect(mocks.platformFetch).not.toHaveBeenCalled();
    } finally {
      owner.resolve();
      await initialized;
    }
    expect(soup.graphqlCacheRecoveryState()).toBe('ready');
    expect(mocks.replaceSubscriptions).toHaveBeenCalledExactlyOnceWith(
      soup.getGraphqlSoupClient(),
      slowHost
    );
  });

  it('retries after a delayed startup failure', async () => {
    vi.useFakeTimers();
    const owner = Promise.withResolvers<void>();
    mocks.initializeCrmCacheOwner
      .mockReturnValueOnce(owner.promise)
      .mockReturnValueOnce(owner.promise);
    const soup = await import('./graphql-soup');
    const { CacheHostFailedError } = await import('@graphql-cache/host/errors');
    const initialized = soup.initializeGraphqlSoupCache();
    await vi.advanceTimersByTimeAsync(2_000);
    owner.reject(
      new CacheHostFailedError(new Error('Engine assets unavailable'))
    );
    await initialized;
    expect(soup.graphqlCacheRecoveryState()).toBe('unavailable');
    expect(soup.graphqlDraftQueueBlocked()).toBe(true);
    expect(soup.getGraphqlSoupClient()).toBe(mocks.realtimeClient);
  });

  it('rebuilds the cache after a coordinator restart cut its startup off', async () => {
    vi.useFakeTimers();
    const owner = Promise.withResolvers<void>();
    mocks.initializeCrmCacheOwner
      .mockReturnValueOnce(owner.promise)
      .mockReturnValueOnce(owner.promise);
    const soup = await import('./graphql-soup');
    const { CoordinatorRestartedError } = await import(
      '@graphql-cache/host/worker-host'
    );
    const initialized = soup.initializeGraphqlSoupCache();
    owner.reject(new CoordinatorRestartedError());
    await initialized;
    expect(soup.graphqlCacheRecoveryState()).toBe('unavailable');
    expect(soup.graphqlDraftQueueBlocked()).toBe(true);
    await vi.advanceTimersByTimeAsync(2_000);
    expect(mocks.createWorkerCacheHost).toHaveBeenCalledTimes(2);
    expect(soup.graphqlCacheRecoveryState()).toBe('ready');
    expect(soup.graphqlDraftQueueBlocked()).toBe(false);
  });

  it('uses the existing fallback when local owner initialization rejects', async () => {
    const owner = Promise.withResolvers<void>();
    mocks.initializeCrmCacheOwner
      .mockReturnValueOnce(owner.promise)
      .mockReturnValueOnce(owner.promise);
    const soup = await import('./graphql-soup');
    const initialized = soup.initializeGraphqlSoupCache();
    owner.reject(new Error('local store unavailable'));
    await initialized;
    expect(soup.getGraphqlSoupClient()).toBe(mocks.realtimeClient);
    expect(soup.graphqlDraftQueueBlocked()).toBe(true);
    expect(mocks.platformFetch).not.toHaveBeenCalled();
  });

  it.each([false, true])(
    'reports nothing when sign-out retires the host its owner read waited on (signed in again=%s)',
    async (signedInAgain) => {
      const owner = Promise.withResolvers<void>();
      mocks.initializeCrmCacheOwner
        .mockReturnValueOnce(owner.promise)
        .mockReturnValue(new Promise(() => {}));
      const soup = await import('./graphql-soup');
      const { CacheHostDisposedError } = await import(
        '@graphql-cache/host/errors'
      );
      soup.getGraphqlSoupClient();
      expect(mocks.initializeCrmCacheOwner).toHaveBeenCalledOnce();

      // A stale login cookie built the cache; the session check then ended it.
      soup.setGraphqlSoupSessionActive(false);
      await vi.waitFor(() => expect(mocks.host.dispose).toHaveBeenCalled());
      if (signedInAgain) {
        soup.setGraphqlSoupSessionActive(true);
        soup.getGraphqlSoupClient();
        expect(mocks.initializeCrmCacheOwner).toHaveBeenCalledTimes(2);
      }
      vi.useFakeTimers();
      try {
        owner.reject(new CacheHostDisposedError());
        // Settles everything the rejected owner read sets off.
        await vi.advanceTimersByTimeAsync(0);
      } finally {
        vi.useRealTimers();
      }

      expect(mocks.telemetryError).not.toHaveBeenCalled();
      expect(mocks.replaceSubscriptions).not.toHaveBeenCalled();
    }
  );

  it('reports a disposed owner read while its host still serves', async () => {
    const owner = Promise.withResolvers<void>();
    mocks.initializeCrmCacheOwner.mockReturnValue(owner.promise);
    const soup = await import('./graphql-soup');
    const { CacheHostDisposedError } = await import(
      '@graphql-cache/host/errors'
    );
    soup.getGraphqlSoupClient();

    const error = new CacheHostDisposedError();
    owner.reject(error);

    await vi.waitFor(() =>
      expect(mocks.telemetryError).toHaveBeenCalledExactlyOnceWith(error, {
        surface: 'graphql-cache-subscriptions',
      })
    );
    expect(mocks.replaceSubscriptions).not.toHaveBeenCalled();
  });

  it.each([false, true])(
    'binds contact cleanup recovery to its original backend and scope (native=%s)',
    async (native) => {
      mocks.tauri = native;
      const soup = await import('./graphql-soup');
      soup.getGraphqlSoupClient();
      const recover = mocks.registerCacheHost.mock.calls[0]?.[1];
      expect(recover).toBeDefined();
      soup.setGraphqlSoupSessionActive(false);
      mocks.tauri = !native;
      expect(recover?.(new Error('unknown storage failure'))).toBeUndefined();
      expect(mocks.createWorkerCacheHost).toHaveBeenCalledTimes(native ? 0 : 1);
      expect(mocks.createTauriCacheHost).toHaveBeenCalledTimes(native ? 1 : 0);
      const ownerLost = Object.assign(new Error('Owner unavailable'), {
        errorCode: 'owner-lock-unavailable',
      });
      const repaired = recover?.(ownerLost);
      expect(repaired).toBeDefined();
      expect(mocks.createWorkerCacheHost).toHaveBeenCalledTimes(native ? 0 : 2);
      expect(mocks.createTauriCacheHost).toHaveBeenCalledTimes(native ? 2 : 0);
      const createHost = native
        ? mocks.createTauriCacheHost
        : mocks.createWorkerCacheHost;
      expect(createHost.mock.calls[1]?.[0]).toMatchObject({
        scope: 'anonymous-scope',
        onInitializationError: undefined,
      });
      expect(mocks.normalizedCacheExchange).toHaveBeenCalledOnce();
      expect(soup.graphqlCacheEnabled()).toBe(false);
      repaired?.dispose();
    }
  );

  it.each([
    [false, 10_000],
    [true, undefined],
  ])(
    'limits how long a logout waits for a browser cache, whose scope can change (native=%s)',
    async (native, limit) => {
      mocks.tauri = native;
      const soup = await import('./graphql-soup');
      soup.getGraphqlSoupClient();
      expect(mocks.registerCacheHost.mock.calls[0]?.[2]).toBe(limit);
    }
  );

  it('builds no host for a logout wipe that only lost its request', async () => {
    const { CacheRequestTimeoutError } = await import(
      '@graphql-cache/host/errors'
    );
    const { CacheNavigationError } = await import(
      '@graphql-cache/host/navigation-error'
    );
    const soup = await import('./graphql-soup');
    soup.getGraphqlSoupClient();
    const recover = mocks.registerCacheHost.mock.calls[0]?.[1];
    expect(recover).toBeDefined();
    for (const error of [
      new CacheRequestTimeoutError('init'),
      new CacheNavigationError(),
      Object.assign(new Error('owner epoch 1 was lost'), {
        errorCode: 'owner-epoch-lost',
      }),
    ])
      expect(recover?.(error)).toBeUndefined();
    expect(mocks.createWorkerCacheHost).toHaveBeenCalledOnce();
  });

  it.each([
    [false, 'Unknown field "setTaskProperty" on type "MutationRoot".', 200],
    [true, 'Cannot query field "setTaskProperty" on type "MutationRoot".', 400],
  ] as const)(
    'replays legacy Status at the shared transport boundary (native=%s)',
    async (native, message, status) => {
      mocks.tauri = native;
      mocks.platformFetch
        .mockResolvedValueOnce(
          Response.json({ errors: [{ message }] }, { status })
        )
        .mockResolvedValueOnce(
          Response.json({
            data: { setEntityProperty: { id: 'status-assignment' } },
          })
        );
      const soup = await import('./graphql-soup');
      const input = {
        entityType: 'DOCUMENT',
        entityId: 'task',
        propertyDefinitionId: '00000001-0000-0000-0000-000000000002',
        value: { selectOption: 'completed' },
      };
      const response = await soup.dssGraphqlFetch('http://dss.test/graphql', {
        method: 'POST',
        body: JSON.stringify({
          operationName: 'SetTaskProperty',
          query:
            'mutation SetTaskProperty($input: SetEntityPropertyInput!) { setTaskProperty(input: $input) { property { id } effectsComplete } }',
          variables: { input },
        }),
      });
      expect(await response.json()).toEqual({
        data: {
          setTaskProperty: {
            property: { id: 'status-assignment' },
            tasks: [],
            effectsComplete: false,
          },
        },
      });
      expect(mocks.platformFetch).toHaveBeenCalledTimes(2);
      const body = mocks.platformFetch.mock.calls[1]?.[1]?.body;
      if (typeof body !== 'string') throw new Error('missing legacy request');
      expect(JSON.parse(body)).toMatchObject({
        operationName: 'SetEntityProperty',
        variables: { input },
      });
    }
  );

  it.each([
    [
      'dependency',
      '00000001-0000-0000-0000-000000000007',
      200,
      { message: 'Unknown field "setTaskProperty" on type "MutationRoot".' },
    ],
    [
      'runtime',
      '00000001-0000-0000-0000-000000000002',
      200,
      {
        message: 'Unknown field "setTaskProperty" on type "MutationRoot".',
        path: ['setTaskProperty'],
      },
    ],
    [
      'policy',
      '00000001-0000-0000-0000-000000000002',
      200,
      { message: 'Task is blocked', extensions: { code: 'TASK_BLOCKED' } },
    ],
    [
      'server',
      '00000001-0000-0000-0000-000000000002',
      500,
      { message: 'Unknown field "setTaskProperty" on type "MutationRoot".' },
    ],
  ] as const)(
    'does not replay a %s failure through legacy Status',
    async (_kind, propertyDefinitionId, status, error) => {
      mocks.platformFetch.mockResolvedValueOnce(
        Response.json({ errors: [error] }, { status })
      );
      const soup = await import('./graphql-soup');
      const response = await soup.dssGraphqlFetch('http://dss.test/graphql', {
        method: 'POST',
        body: JSON.stringify({
          operationName: 'SetTaskProperty',
          query:
            'mutation SetTaskProperty($input: SetEntityPropertyInput!) { setTaskProperty(input: $input) { property { id } } }',
          variables: {
            input: {
              entityType: 'DOCUMENT',
              entityId: 'task',
              propertyDefinitionId,
              value: { selectOption: 'completed' },
            },
          },
        }),
      });
      expect(await response.json()).toEqual({ errors: [error] });
      expect(mocks.platformFetch).toHaveBeenCalledOnce();
    }
  );

  it('passes caller cancellation through auth refresh and retries a live session', async () => {
    const controller = new AbortController();
    mocks.platformFetch
      .mockResolvedValueOnce(new Response('{}', { status: 401 }))
      .mockResolvedValueOnce(new Response('{}', { status: 200 }));
    vi.mocked(fetchToken).mockResolvedValueOnce(ok(undefined));
    const soup = await import('./graphql-soup');

    const response = await soup.dssGraphqlFetch('http://dss.test/graphql', {
      signal: controller.signal,
    });

    expect(response.status).toBe(200);
    expect(fetchToken).toHaveBeenCalledWith(controller.signal);
    expect(mocks.platformFetch).toHaveBeenCalledTimes(2);
  });

  it('preserves the caller cancellation reason while waiting for refresh', async () => {
    const controller = new AbortController();
    const reason = new DOMException('Request aborted', 'AbortError');
    mocks.platformFetch.mockResolvedValueOnce(
      new Response('{}', { status: 401 })
    );
    vi.mocked(fetchToken).mockImplementationOnce(() => {
      controller.abort(reason);
      return Promise.resolve(
        err([
          {
            code: 'NETWORK_ERROR',
            message: 'Authentication refresh cancelled',
          },
        ])
      );
    });
    const soup = await import('./graphql-soup');

    await expect(
      soup.dssGraphqlFetch('http://dss.test/graphql', {
        signal: controller.signal,
      })
    ).rejects.toBe(reason);
    expect(mocks.platformFetch).toHaveBeenCalledOnce();
  });

  it('surfaces a refresh timeout as a retryable transport failure', async () => {
    mocks.platformFetch.mockResolvedValueOnce(
      new Response('{}', { status: 401 })
    );
    vi.mocked(fetchToken).mockResolvedValueOnce(
      err([
        { code: 'NETWORK_ERROR', message: 'Authentication refresh timed out' },
      ])
    );
    const soup = await import('./graphql-soup');

    const request = soup.dssGraphqlFetch('http://dss.test/graphql');
    await expect(request).rejects.toMatchObject({
      errors: [{ code: 'NETWORK_ERROR' }],
    });
    expect(mocks.platformFetch).toHaveBeenCalledOnce();
  });

  it('preserves a definitive session rejection as HTTP 401', async () => {
    mocks.platformFetch.mockResolvedValueOnce(
      new Response('{}', { status: 401 })
    );
    vi.mocked(fetchToken).mockResolvedValueOnce(
      err([{ code: 'UNAUTHORIZED', message: 'Invalid refresh token' }])
    );
    const soup = await import('./graphql-soup');

    expect((await soup.dssGraphqlFetch('http://dss.test/graphql')).status).toBe(
      401
    );
    expect(mocks.platformFetch).toHaveBeenCalledOnce();
  });

  it('keeps an old client compatible with a server that has the additive field', async () => {
    mocks.platformFetch.mockResolvedValueOnce(
      new Response(
        JSON.stringify({ data: { user: { soup: { items: [] } } } }),
        {
          status: 200,
          headers: { 'content-type': 'application/json' },
        }
      )
    );
    const soup = await import('./graphql-soup');
    const transport = await import('./graphql-soup-transport');
    const response = await soup.dssGraphqlFetch('http://dss.test/graphql', {
      method: 'POST',
      body: JSON.stringify({
        query: 'query LegacySoup { user { soup { items { __typename id } } } }',
      }),
    });

    expect(response.status).toBe(200);
    expect(mocks.platformFetch).toHaveBeenCalledOnce();
    expect(transport.graphqlSoupProjectionSupported()).toBe(true);
  });

  it('ends the transport span at the headers once urql has read the body', async () => {
    mocks.platformFetch.mockResolvedValueOnce(
      new Response(JSON.stringify({ data: { user: { id: 'user-1' } } }), {
        status: 200,
        headers: { 'content-type': 'application/json' },
      })
    );
    const soup = await import('./graphql-soup');
    mocks.spans.length = 0;
    const response = await soup.dssGraphqlFetch('http://dss.test/graphql', {
      method: 'POST',
      body: JSON.stringify({ query: 'query User { user { id } }' }),
    });
    const transport = mocks.spans.find(
      (span) => span.name === 'graphql.transport'
    );
    const returnedBy = performance.now();

    expect(transport?.end).not.toHaveBeenCalled();
    expect(transport?.attrs['graphql.body_outcome']).toBeUndefined();
    expect(await response.json()).toEqual({ data: { user: { id: 'user-1' } } });
    expect(transport?.attrs['graphql.body_outcome']).toBe('complete');
    expect(transport?.attrs['graphql.body_ms']).toEqual(expect.any(Number));
    expect(transport?.end).toHaveBeenCalledOnce();
    expect(transport?.end.mock.calls[0]?.[0]).toBeLessThanOrEqual(returnedBy);
  });

  it('times a projection response from the read urql makes after the inspection', async () => {
    mocks.platformFetch.mockResolvedValueOnce(
      new Response(
        JSON.stringify({ data: { user: { soup: { items: [] } } } }),
        {
          status: 200,
          headers: { 'content-type': 'application/json' },
        }
      )
    );
    const soup = await import('./graphql-soup');
    mocks.spans.length = 0;
    const response = await soup.dssGraphqlFetch('http://dss.test/graphql', {
      method: 'POST',
      body: JSON.stringify({
        query: 'query Soup { user { soup { items { cacheProjection } } } }',
      }),
    });
    const transport = mocks.spans.find(
      (span) => span.name === 'graphql.transport'
    );

    expect(transport?.attrs['graphql.legacy_retry']).toBe(false);
    expect(transport?.end).not.toHaveBeenCalled();
    await response.text();
    expect(transport?.attrs['graphql.body_outcome']).toBe('complete');
    expect(transport?.end).toHaveBeenCalledOnce();
  });

  it('ends the transport span as unread when nothing reads the body within a minute', async () => {
    mocks.platformFetch.mockResolvedValueOnce(
      new Response('{}', {
        status: 200,
        headers: { 'content-type': 'application/json' },
      })
    );
    const soup = await import('./graphql-soup');
    mocks.spans.length = 0;
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout'] });
    try {
      await soup.dssGraphqlFetch('http://dss.test/graphql', {
        method: 'POST',
        body: JSON.stringify({ query: 'query User { user { id } }' }),
      });
      const transport = mocks.spans.find(
        (span) => span.name === 'graphql.transport'
      );
      expect(transport?.end).not.toHaveBeenCalled();

      vi.advanceTimersByTime(60_000);
      expect(transport?.attrs['graphql.body_outcome']).toBe('unread');
      expect(transport?.end).toHaveBeenCalledOnce();
    } finally {
      vi.useRealTimers();
    }
  });

  it('never holds the transport span open for a streamed response', async () => {
    mocks.platformFetch.mockResolvedValueOnce(
      new Response('event: next\ndata: {}\n\n', {
        status: 200,
        headers: { 'content-type': 'text/event-stream' },
      })
    );
    const soup = await import('./graphql-soup');
    mocks.spans.length = 0;
    await soup.dssGraphqlFetch('http://dss.test/graphql', {
      method: 'POST',
      body: JSON.stringify({ query: 'query User { user { id } }' }),
    });
    const transport = mocks.spans.find(
      (span) => span.name === 'graphql.transport'
    );

    expect(transport?.attrs['graphql.body_outcome']).toBe('stream');
    expect(transport?.attrs['graphql.body_ms']).toBeUndefined();
    expect(transport?.end).toHaveBeenCalledOnce();
  });

  it('strips client-only directives from GraphQL transport documents', async () => {
    mocks.platformFetch.mockResolvedValueOnce(
      new Response(JSON.stringify({ data: { user: { id: 'user-1' } } }), {
        status: 200,
        headers: { 'content-type': 'application/json' },
      })
    );
    const soup = await import('./graphql-soup');
    const query = `query Soup($includeId: Boolean!) {
      user {
        id @include(if: $includeId)
        soup { items { cacheProjection @cacheOnly } }
      }
    }`;
    await soup.dssGraphqlFetch('http://dss.test/graphql', {
      method: 'POST',
      body: JSON.stringify({ query, variables: { includeId: true } }),
    });

    expect(mocks.platformFetch).toHaveBeenCalledOnce();
    const transport = mocks.platformFetch.mock.calls[0]?.[1] as RequestInit;
    const payload = JSON.parse(transport.body as string) as {
      query: string;
      variables: { includeId: boolean };
    };
    expect(payload.query).not.toContain('@cacheOnly');
    expect(payload.query).toContain('cacheProjection');
    expect(payload.query).toContain('@include');
    expect(payload.variables).toEqual({ includeId: true });
    expect(
      new Headers(transport.headers).get('x-macro-mail-cache-profile')
    ).toBe('soup-mail-v5');
    expect(new Headers(transport.headers).get('traceparent')).toBe(
      mocks.traceparent
    );
  });

  it('reports the queued mutations a sign-out deletes', async () => {
    const now = Date.now();
    mocks.host.inspectMutations.mockResolvedValueOnce([
      {
        operationName: 'SaveEmailDraft',
        variables: { body: 'secret' },
        enqueuedAtMs: now - 5_000,
      },
      { operationName: 'SaveEmailDraft', variables: { body: 'secret' } },
      {
        operationName: 'SetEntityProperty',
        variables: {},
        enqueuedAtMs: now - 90_000,
      },
    ] as never);
    const soup = await import('./graphql-soup');
    soup.getGraphqlSoupClient();

    await soup.recordGraphqlMutationQueueCleared('session-expired');

    expect(mocks.telemetryWarn).toHaveBeenCalledWith(
      'graphql.mutation_queue.cleared',
      {
        'mutation_queue.clear_cause': 'session-expired',
        'mutation_queue.depth': 3,
        'mutation_queue.operation_names': 'SaveEmailDraft,SetEntityProperty',
        'mutation_queue.items': expect.stringMatching(
          /^SetEntityProperty:9\d{4},SaveEmailDraft:\d+,SaveEmailDraft:unknown$/
        ),
        'mutation_queue.oldest_item_age_ms': expect.any(Number),
        'mutation_queue.age_unknown_items': 1,
      }
    );
    const exported = JSON.stringify(mocks.telemetryWarn.mock.calls);
    expect(exported).not.toContain('secret');
  });

  it('never rejects or stalls sign-out when queue inspection fails', async () => {
    const soup = await import('./graphql-soup');
    soup.getGraphqlSoupClient();

    mocks.host.inspectMutations.mockImplementationOnce(() => {
      throw new Error('worker gone');
    });
    await expect(
      soup.recordGraphqlMutationQueueCleared('logout')
    ).resolves.toBeUndefined();

    vi.useFakeTimers();
    try {
      mocks.host.inspectMutations.mockReturnValueOnce(new Promise(() => {}));
      const pending = soup.recordGraphqlMutationQueueCleared('logout');
      await vi.advanceTimersByTimeAsync(1000);
      await expect(pending).resolves.toBeUndefined();
    } finally {
      vi.useRealTimers();
    }
    expect(mocks.telemetryWarn).not.toHaveBeenCalledWith(
      'graphql.mutation_queue.cleared',
      expect.anything()
    );
  });

  it.each([
    'Cannot query field "cacheProjection" on type "GraphqlSoupEntity".',
    'Unknown field "cacheProjection" on type "GraphqlSoupEntity".',
  ])(
    'retries a new client against an old server without projection local authority: %s',
    async (validationMessage) => {
      mocks.platformFetch
        .mockResolvedValueOnce(
          new Response(
            JSON.stringify({ errors: [{ message: validationMessage }] }),
            { status: 200, headers: { 'content-type': 'application/json' } }
          )
        )
        .mockResolvedValueOnce(
          new Response(
            JSON.stringify({ data: { user: { soup: { items: [] } } } }),
            {
              status: 200,
              headers: { 'content-type': 'application/json' },
            }
          )
        );
      const soup = await import('./graphql-soup');
      const transport = await import('./graphql-soup-transport');
      const query = `query Soup {
        user { soup { items { __typename id cacheProjection @cacheOnly } } }
      }`;
      const response = await soup.dssGraphqlFetch('http://dss.test/graphql', {
        method: 'POST',
        body: JSON.stringify({ query }),
      });

      expect(response.status).toBe(200);
      expect(mocks.platformFetch).toHaveBeenCalledTimes(2);
      const retry = mocks.platformFetch.mock.calls[1]?.[1] as RequestInit;
      expect(JSON.parse(retry.body as string).query).not.toContain(
        'cacheProjection'
      );
      expect(transport.graphqlSoupProjectionSupported()).toBe(false);
    }
  );

  it('inspects a successful projection response without parsing it', async () => {
    const body = JSON.stringify({
      data: {
        user: {
          soup: { items: [{ id: 'item-1', cacheProjection: { v: 2 } }] },
        },
      },
    });
    mocks.platformFetch.mockResolvedValueOnce(
      new Response(body, {
        status: 200,
        headers: { 'content-type': 'application/json' },
      })
    );
    const json = vi.spyOn(Response.prototype, 'json');
    const soup = await import('./graphql-soup');
    const transport = await import('./graphql-soup-transport');
    const response = await soup.dssGraphqlFetch('http://dss.test/graphql', {
      method: 'POST',
      body: JSON.stringify({
        query: 'query Soup { user { soup { items { id cacheProjection } } } }',
      }),
    });

    expect(json).not.toHaveBeenCalled();
    expect(mocks.platformFetch).toHaveBeenCalledOnce();
    expect(await response.text()).toBe(body);
    expect(transport.graphqlSoupProjectionSupported()).toBe(true);
    json.mockRestore();
  });

  it('keeps GraphQL notification subscriptions active when the cache is disabled', async () => {
    mocks.enabled = false;
    const soup = await import('./graphql-soup');

    expect(soup.graphqlCacheEnabled()).toBe(false);
    expect(soup.getGraphqlSoupClient()).toBe(mocks.realtimeClient);
    await soup.initializeGraphqlSoupCache();
    expect(mocks.replaceSubscriptions).toHaveBeenCalledWith(
      mocks.realtimeClient
    );
  });

  it.each([true, false])(
    'builds neither the cache nor live updates while signed out (cache rollout: %s)',
    async (cacheEnabled) => {
      mocks.enabled = cacheEnabled;
      mocks.signedIn = false;
      const soup = await import('./graphql-soup');

      expect(soup.getGraphqlSoupClient()).toBe(mocks.plainClient);
      expect(soup.getGraphqlSoupCacheHost()).toBeUndefined();
      expect(soup.graphqlCacheEnabled()).toBe(false);
      expect(mocks.createWorkerCacheHost).not.toHaveBeenCalled();
      expect(mocks.replaceSubscriptions).not.toHaveBeenCalled();

      soup.setGraphqlSoupSessionActive(true);
      expect(soup.getGraphqlSoupClient()).not.toBe(mocks.plainClient);
      await soup.initializeGraphqlSoupCache();
      expect(mocks.replaceSubscriptions).toHaveBeenCalledOnce();
    }
  );

  it('moves readers that sampled the signed-out host onto the cache at sign-in', async () => {
    mocks.signedIn = false;
    const soup = await import('./graphql-soup');
    const { createMemo, createRoot } = await import('solid-js');
    const readers = createRoot((dispose) => ({
      dispose,
      host: createMemo(() => soup.getGraphqlCacheHost()),
      gatedHost: createMemo(() =>
        soup.graphqlCacheEnabled() ? !!soup.getGraphqlCacheHost() : false
      ),
    }));
    expect(readers.host()).toBeUndefined();
    expect(readers.gatedHost()).toBe(false);

    soup.setGraphqlSoupSessionActive(true);

    expect(readers.host()).toBeDefined();
    expect(readers.gatedHost()).toBe(true);
    expect(mocks.createWorkerCacheHost).toHaveBeenCalledOnce();
    readers.dispose();
  });

  it.each([true, false])(
    'tears down the session clients when the session ends (cache rollout: %s)',
    async (cacheEnabled) => {
      mocks.enabled = cacheEnabled;
      const soup = await import('./graphql-soup');
      soup.getGraphqlSoupClient();
      const { createMemo, createRoot } = await import('solid-js');
      const readers = createRoot((dispose) => ({
        dispose,
        enabled: createMemo(() => soup.graphqlCacheEnabled()),
        host: createMemo(() => soup.getGraphqlSoupCacheHost()),
      }));
      expect(readers.enabled()).toBe(cacheEnabled);

      soup.setGraphqlSoupSessionActive(false);

      expect(mocks.cleanupOrder()).toEqual(
        cacheEnabled ? ['subscriptions', 'host'] : ['subscriptions']
      );
      expect(readers.enabled()).toBe(false);
      expect(readers.host()).toBeUndefined();
      expect(soup.getGraphqlSoupClient()).toBe(mocks.plainClient);
      expect(mocks.createWorkerCacheHost).toHaveBeenCalledTimes(
        cacheEnabled ? 1 : 0
      );
      readers.dispose();
    }
  );

  it('leaves a hydration request once its signal aborts', async () => {
    let left = false;
    // Like urql's, the request ends only when its subscriber leaves: urql
    // replaces a fetch signal with its own.
    const held = make<never>(() => () => {
      left = true;
    });
    mocks.cachedQuery.mockReturnValue(
      Object.assign(held, { toPromise: () => pipe(held, toPromise) })
    );
    const { hydrateGraphqlSoup } = await import('./graphql-soup-fetch');
    const controller = new AbortController();

    const hydrated = hydrateGraphqlSoup(
      parse('query Page { user { id } }'),
      {},
      { signal: controller.signal }
    );
    const settled = expect(hydrated).rejects.toThrow('deadline');
    controller.abort(new Error('deadline'));

    await vi.waitFor(() => expect(left).toBe(true));
    await settled;
  });

  it('latches an activated client through a flag change until navigation', async () => {
    const apiStarted = mocks.apiStarted();
    const soup = await import('./graphql-soup');
    const client = soup.getGraphqlSoupClient() as unknown as {
      mutation(): { toPromise(): Promise<unknown> };
    };
    const mutation = client.mutation().toPromise();
    await apiStarted;

    mocks.enabled = false;
    expect(soup.getGraphqlSoupClient()).toBe(client);
    expect(soup.graphqlCacheEnabled()).toBe(true);
    expect(mocks.queueDepth()).toBe(1);
    expect(mocks.host.dispose).not.toHaveBeenCalled();

    mocks.releaseApi();
    await expect(mutation).resolves.toEqual({ data: { committed: true } });
    expect(mocks.apiCall).toHaveBeenCalledOnce();
    expect(mocks.host.enqueueOptimisticMutation).toHaveBeenCalledOnce();
    expect(mocks.host.commitOptimisticWrite).toHaveBeenCalledOnce();
    expect(mocks.queueDepth()).toBe(0);
    expect(mocks.host.dispose).not.toHaveBeenCalled();
  });

  it('keeps activity pushes out of the cache and other subscriptions in it', async () => {
    const soup = await import('./graphql-soup');
    soup.getGraphqlSoupClient();
    const subscription = (text: string): Operation => ({
      kind: 'subscription',
      key: 43,
      query: parse(text),
      variables: {},
      context: { url: 'http://dss.test', requestPolicy: 'cache-first' },
    });
    const uncached =
      mocks.normalizedCacheExchange.mock.calls[0]?.[1]?.isUncachedSubscription;

    expect(
      uncached?.(
        subscription('subscription ActivityUpdates { activityUpdates { id } }')
      )
    ).toBe(true);
    expect(
      uncached?.(
        subscription('subscription SoupUpdates { soupUpdates { __typename } }')
      )
    ).toBe(false);
  });

  it.each(['query', 'mutation', 'subscription'] as const)(
    'reports handled cache-disposed failures for %s without exporting operation payloads',
    async (kind) => {
      const soup = await import('./graphql-soup');
      soup.getGraphqlSoupClient();
      const error = new Error('cache worker host was disposed');
      const operation: Operation = {
        kind,
        key: 42,
        query: parse('query PrivateDocument { user { id } }'),
        variables: { privateValue: 'do-not-export' },
        context: { url: 'http://dss.test', requestPolicy: 'cache-first' },
      };
      const report =
        mocks.normalizedCacheExchange.mock.calls[0]?.[1]?.onCacheError;

      const { CacheNavigationError } = await import(
        '@graphql-cache/host/navigation-error'
      );
      report?.(new CacheNavigationError(), operation);
      report?.(
        Object.assign(new Error('owner lock is held by another context'), {
          errorCode: 'owner-lock-unavailable',
        }),
        operation
      );
      expect(mocks.telemetryError).not.toHaveBeenCalled();
      report?.(error, operation);

      expect(mocks.telemetryError).toHaveBeenCalledExactlyOnceWith(error, {
        'error.source': 'graphql-cache',
        'cache.backend': 'turso-wasm-opfs',
        'cache.phase': 'operation',
        'cache.error_code': 'unknown',
        'cache.operation_kind': kind,
      });
    }
  );

  it.each([
    ['navigation', 'admitted-enqueue-uncertain', false],
    ['transport', 'admitted-enqueue-uncertain', true],
    ['abrupt', 'admitted-enqueue-uncertain', true],
    ['message-only', 'admitted-enqueue-uncertain', true],
    ['missing', 'admitted-enqueue-uncertain', true],
    ['navigation', undefined, true],
  ] as const)(
    'classifies wrapped cache errors by cause %s and code %s (report: %s)',
    async (causeKind, errorCode, shouldReport) => {
      const soup = await import('./graphql-soup');
      soup.getGraphqlSoupClient();
      const { CacheNavigationError } = await import(
        '@graphql-cache/host/navigation-error'
      );
      const navigation = new CacheNavigationError();
      const causes = {
        navigation,
        transport: new Error('coordinator MessagePort messageerror'),
        abrupt: new Error('cache worker host was abruptly disposed'),
        'message-only': new Error(navigation.message),
        missing: undefined,
      };
      const error = Object.assign(
        new Error('admitted optimistic enqueue outcome is uncertain', {
          cause: causes[causeKind],
        }),
        { name: 'CacheResponseError', errorCode }
      );
      const operation: Operation = {
        kind: 'mutation',
        key: 42,
        query: parse('mutation PrivateMutation { update }'),
        variables: { privateValue: 'do-not-export' },
        context: { url: 'http://dss.test', requestPolicy: 'cache-first' },
      };
      const report =
        mocks.normalizedCacheExchange.mock.calls[0]?.[1]?.onCacheError;
      expect(report).toBeDefined();
      report?.(error, operation);

      if (shouldReport) {
        expect(mocks.telemetryError).toHaveBeenCalledExactlyOnceWith(error, {
          'error.source': 'graphql-cache',
          'cache.backend': 'turso-wasm-opfs',
          'cache.phase': 'operation',
          'cache.error_code': errorCode ?? 'unknown',
          'cache.operation_kind': 'mutation',
        });
      } else {
        expect(mocks.telemetryError).not.toHaveBeenCalled();
      }
    }
  );

  it('reports an uncertain enqueue after a plain rejection with the same text', async () => {
    const soup = await import('./graphql-soup');
    soup.getGraphqlSoupClient();
    const report =
      mocks.normalizedCacheExchange.mock.calls[0]?.[1]?.onCacheError;
    const operation: Operation = {
      kind: 'mutation',
      key: 42,
      query: parse('mutation PrivateMutation { update }'),
      variables: {},
      context: { url: 'http://dss.test', requestPolicy: 'cache-first' },
    };
    // One owner loss rejects every in-flight request with one message; only
    // the admitted enqueue carries the uncertain code.
    const rejection = (errorCode: string) =>
      Object.assign(new Error('cache engine owner epoch 7 was lost'), {
        name: 'CacheResponseError',
        errorCode,
      });
    const lost = rejection('owner-epoch-lost');
    const uncertain = rejection('admitted-enqueue-uncertain');

    report?.(lost, operation);
    report?.(uncertain, operation);

    expect(mocks.telemetryError).toHaveBeenCalledTimes(2);
    expect(mocks.telemetryError).toHaveBeenLastCalledWith(uncertain, {
      'error.source': 'graphql-cache',
      'cache.backend': 'turso-wasm-opfs',
      'cache.phase': 'operation',
      'cache.error_code': 'admitted-enqueue-uncertain',
      'cache.operation_kind': 'mutation',
    });
  });

  it.each([
    { native: false, backend: 'turso-wasm-opfs' },
    { native: true, backend: 'native' },
  ])(
    'reports $backend initialization failures once despite in-flight operation errors',
    async ({ native, backend }) => {
      vi.spyOn(console, 'warn').mockImplementation(() => {});
      mocks.tauri = native;
      const soup = await import('./graphql-soup');
      soup.getGraphqlSoupClient();
      const report =
        mocks.normalizedCacheExchange.mock.calls[0]?.[1]?.onCacheError;
      expect(report).toBeDefined();
      const operation: Operation = {
        kind: 'query',
        key: 42,
        query: parse('query { user { id } }'),
        variables: {},
        context: { url: 'http://dss.test', requestPolicy: 'cache-first' },
      };
      const error = new Error('injected initialization failure');

      mocks.failInitialization(error);
      // Rejected in-flight reads reach the exchange after the host reports
      // initialization failure. Cleanup can also reject outstanding work.
      await Promise.resolve();
      report?.(error, operation);
      report?.(new Error('cache worker host was disposed'), operation);

      expect(mocks.telemetryError).toHaveBeenCalledExactlyOnceWith(error, {
        'error.source': 'graphql-cache',
        'cache.backend': backend,
        'cache.phase': 'initialization',
        'cache.error_code': 'initialization',
      });
      expect(soup.getGraphqlSoupClient()).toBe(mocks.realtimeClient);
      expect(soup.getGraphqlCacheHost()).toBeUndefined();
      expect(soup.graphqlCacheEnabled()).toBe(false);
    }
  );

  it('reopens the same scope and keeps draft writes blocked until queue inspection completes', async () => {
    vi.spyOn(console, 'warn').mockImplementation(() => {});
    const soup = await import('./graphql-soup');
    const { CacheHostFailedError } = await import('@graphql-cache/host/errors');
    soup.getGraphqlSoupClient();
    mocks.failInitialization(
      new CacheHostFailedError(new Error('Failed to fetch'))
    );
    expect(soup.graphqlDraftQueueBlocked()).toBe(true);
    const inspection = Promise.withResolvers<never[]>();
    mocks.host.inspectMutations.mockImplementationOnce(
      () => inspection.promise
    );
    const retry = soup.retryGraphqlCacheInitialization();
    // Resuming, but hidden until its queue is readable.
    expect(soup.graphqlDraftQueueBlocked()).toBe(true);
    expect(soup.getGraphqlSoupCacheHost()).toBeUndefined();
    inspection.resolve([]);
    await retry;
    expect(soup.graphqlDraftQueueBlocked()).toBe(false);
    expect(soup.graphqlCacheEnabled()).toBe(true);
    expect(mocks.createWorkerCacheHost).toHaveBeenCalledTimes(2);
    for (const [options] of mocks.createWorkerCacheHost.mock.calls) {
      expect(options).toMatchObject({ scope: 'anonymous-scope' });
    }
  });

  it('stops restarting the cache once a newer build took it over', async () => {
    vi.useFakeTimers();
    vi.spyOn(console, 'info').mockImplementation(() => {});
    try {
      const soup = await import('./graphql-soup');
      soup.getGraphqlSoupClient();
      mocks.failInitialization(
        Object.assign(
          new Error('a newer version of the app took over the local cache'),
          { errorCode: 'cache-superseded' }
        )
      );
      expect(soup.graphqlCacheRecoveryState()).toBe('recovery-required');
      expect(soup.graphqlCacheEnabled()).toBe(false);
      document.dispatchEvent(new Event('visibilitychange'));
      await vi.advanceTimersByTimeAsync(10 * 60_000);
      expect(mocks.createWorkerCacheHost).toHaveBeenCalledOnce();
      expect(mocks.telemetryError).not.toHaveBeenCalled();
    } finally {
      vi.useRealTimers();
    }
  });

  it('records why the cache failed closed when a newer build took it over', async () => {
    vi.spyOn(console, 'info').mockImplementation(() => {});
    mocks.spans.length = 0;
    const soup = await import('./graphql-soup');
    const { CacheUnavailableError } = await import(
      '@graphql-cache/host/worker-host'
    );
    soup.getGraphqlSoupClient();

    mocks.failInitialization(
      new CacheUnavailableError(
        'a newer version of the app took over the local cache',
        true,
        'superseded',
        'operation'
      )
    );

    expect(soup.graphqlCacheRecoveryState()).toBe('recovery-required');
    expect(
      mocks.spans.find(({ name }) => name === 'graphql.cache_recovery_stopped')
        ?.attrs
    ).toMatchObject({
      'cache.error_code': 'superseded',
      'cache.unavailable_reason': 'superseded',
    });
    expect(mocks.telemetryWarn).toHaveBeenCalledExactlyOnceWith(
      'graphql cache failed closed',
      {
        'error.source': 'graphql-cache',
        'cache.backend': 'turso-wasm-opfs',
        'cache.phase': 'operation',
        'cache.error_code': 'cache-superseded',
        'cache.unavailable_reason': 'superseded',
      }
    );
  });

  it('logs once per page and reason why the cache failed closed', async () => {
    vi.useFakeTimers();
    vi.spyOn(console, 'info').mockImplementation(() => {});
    try {
      const soup = await import('./graphql-soup');
      const { CacheUnavailableError } = await import(
        '@graphql-cache/host/worker-host'
      );
      const kept = () =>
        new CacheUnavailableError(
          'cache database owner lock is held by another context, such as another app version',
          false,
          'holder-kept',
          'initialization'
        );
      soup.getGraphqlSoupClient();
      const anonymous: boolean[] = [];
      mocks.telemetryWarn.mockImplementation(() => {
        anonymous.push(mocks.anonymousDepth > 0);
      });

      mocks.unavailable(kept());
      // Like every cache metric, the log carries no user id.
      expect(anonymous).toEqual([true]);
      const failedClosed = mocks.spans.findLast(
        ({ name }) => name === 'graphql.cache_failed_closed'
      );
      expect(failedClosed?.attrs).toMatchObject({
        'cache.unavailable_reason': 'holder-kept',
      });
      expect(failedClosed?.end).toHaveBeenCalledOnce();
      expect(mocks.telemetryWarn).toHaveBeenCalledExactlyOnceWith(
        'graphql cache failed closed',
        {
          'error.source': 'graphql-cache',
          'cache.backend': 'turso-wasm-opfs',
          'cache.phase': 'initialization',
          'cache.error_code': 'owner-lock-unavailable',
          'cache.unavailable_reason': 'holder-kept',
        }
      );
      // It served again, and meets the same holder: no second log.
      mocks.available();
      await vi.advanceTimersByTimeAsync(0);
      mocks.unavailable(kept());
      expect(mocks.telemetryWarn).toHaveBeenCalledOnce();
      // A different reason is news.
      mocks.available();
      await vi.advanceTimersByTimeAsync(0);
      mocks.unavailable(
        new CacheUnavailableError(
          'cache database files are still open in another context, such as a closing tab',
          false,
          'files-busy',
          'initialization'
        )
      );
      expect(mocks.telemetryWarn).toHaveBeenCalledTimes(2);
      expect(mocks.telemetryWarn).toHaveBeenLastCalledWith(
        'graphql cache failed closed',
        expect.objectContaining({ 'cache.unavailable_reason': 'files-busy' })
      );
      expect(mocks.telemetryError).not.toHaveBeenCalled();
    } finally {
      vi.useRealTimers();
    }
  });

  it('keeps retrying while another context holds the owner lock', async () => {
    vi.useFakeTimers();
    vi.spyOn(console, 'info').mockImplementation(() => {});
    try {
      const soup = await import('./graphql-soup');
      soup.getGraphqlSoupClient();
      const lockHeld = Object.assign(
        new Error('owner lock is held by another context'),
        { errorCode: 'owner-lock-unavailable' }
      );
      mocks.host.currentRevision.mockRejectedValue(lockHeld);
      mocks.unavailable(lockHeld);
      await vi.advanceTimersByTimeAsync(10 * 60_000);
      expect(soup.graphqlCacheRecoveryState()).toBe('unavailable');
      // The host is kept, and asked again.
      expect(mocks.createWorkerCacheHost).toHaveBeenCalledOnce();
      expect(mocks.host.dispose).not.toHaveBeenCalled();
      mocks.host.currentRevision.mockResolvedValue('1');
      await vi.advanceTimersByTimeAsync(40_000);
      expect(soup.graphqlCacheRecoveryState()).toBe('ready');
    } finally {
      mocks.host.currentRevision.mockResolvedValue('1');
      vi.useRealTimers();
    }
  });

  it('asks the same host again when a restart only lost its request', async () => {
    vi.useFakeTimers();
    try {
      const { CacheNavigationError } = await import(
        '@graphql-cache/host/navigation-error'
      );
      const { CacheRequestTimeoutError } = await import(
        '@graphql-cache/host/errors'
      );
      const soup = await import('./graphql-soup');
      soup.getGraphqlSoupClient();
      mocks.failInitialization(new CacheRequestTimeoutError('init'));
      expect(soup.graphqlCacheRecoveryState()).toBe('unavailable');
      mocks.host.currentRevision.mockRejectedValueOnce(
        new CacheNavigationError()
      );
      await vi.advanceTimersByTimeAsync(2_000);
      expect(soup.graphqlCacheRecoveryState()).toBe('unavailable');
      expect(soup.graphqlDraftQueueBlocked()).toBe(true);
      await vi.advanceTimersByTimeAsync(5_000);
      expect(soup.graphqlCacheRecoveryState()).toBe('ready');
      expect(soup.graphqlDraftQueueBlocked()).toBe(false);
      expect(mocks.createWorkerCacheHost).toHaveBeenCalledTimes(2);
    } finally {
      vi.useRealTimers();
    }
  });

  it('rejects drafts from both retired and uncached transports after recovery', async () => {
    vi.spyOn(console, 'warn').mockImplementation(() => {});
    const soup = await import('./graphql-soup');
    const { CacheHostFailedError } = await import('@graphql-cache/host/errors');
    soup.getGraphqlSoupClient();
    const old = soup.getGraphqlCacheHost();
    mocks.failInitialization(
      new CacheHostFailedError(new Error('Failed to fetch'))
    );
    await soup.retryGraphqlCacheInitialization();
    const request = {
      method: 'POST',
      body: JSON.stringify({
        query: 'mutation { saveEmailDraft(input: {}) { __typename } }',
      }),
    };
    await expect(
      soup.dssGraphqlFetch('http://dss.test/graphql', request, old)
    ).rejects.toThrow('client was replaced');
    await expect(
      soup.dssGraphqlFetch('http://dss.test/graphql', request)
    ).rejects.toThrow('client was replaced');
    expect(mocks.platformFetch).not.toHaveBeenCalled();
  });

  it('does not enable a replacement that finishes inspection after sign-out', async () => {
    vi.spyOn(console, 'warn').mockImplementation(() => {});
    const soup = await import('./graphql-soup');
    const { CacheHostFailedError } = await import('@graphql-cache/host/errors');
    soup.getGraphqlSoupClient();
    mocks.failInitialization(
      new CacheHostFailedError(new Error('Failed to fetch'))
    );
    const inspected = Promise.withResolvers<void>();
    const inspection = Promise.withResolvers<never[]>();
    mocks.host.inspectMutations.mockImplementationOnce(() => {
      inspected.resolve();
      return inspection.promise;
    });
    const retry = soup.retryGraphqlCacheInitialization();
    await inspected.promise;
    soup.setGraphqlSoupSessionActive(false);
    inspection.resolve([]);
    await retry;
    expect(soup.getGraphqlCacheHost()).toBeUndefined();
    expect(soup.graphqlCacheEnabled()).toBe(false);
    expect(soup.getGraphqlSoupClient()).toBe(mocks.plainClient);
  });

  it('reports synchronous cache construction failures before falling back', async () => {
    vi.spyOn(console, 'warn').mockImplementation(() => {});
    const error = new Error('cache worker construction failed');
    mocks.createWorkerCacheHost.mockImplementationOnce(() => {
      throw error;
    });
    const soup = await import('./graphql-soup');

    expect(soup.getGraphqlSoupClient()).toBe(mocks.realtimeClient);
    expect(mocks.telemetryError).toHaveBeenCalledExactlyOnceWith(error, {
      'error.source': 'graphql-cache',
      'cache.backend': 'turso-wasm-opfs',
      'cache.phase': 'initialization',
      'cache.error_code': 'unknown',
    });
  });

  it('does not let telemetry failures prevent terminal-cache fallback', async () => {
    vi.spyOn(console, 'warn').mockImplementation(() => {});
    mocks.telemetryError.mockImplementationOnce(() => {
      throw new Error('telemetry unavailable');
    });
    const soup = await import('./graphql-soup');
    soup.getGraphqlSoupClient();

    expect(() => mocks.failInitialization()).not.toThrow();
    expect(mocks.telemetryError).toHaveBeenCalledOnce();
    expect(soup.getGraphqlSoupClient()).toBe(mocks.realtimeClient);
    expect(mocks.cleanupOrder()).toEqual(['subscriptions', 'host']);
  });

  it('unsubscribes cache operations before disposing a failed host', async () => {
    const warn = vi.spyOn(console, 'warn').mockImplementation(() => {});
    const soup = await import('./graphql-soup');
    const cachedClient = soup.getGraphqlSoupClient();

    const error = new Error('injected initialization failure');
    mocks.failInitialization(error);

    expect(mocks.telemetryError).toHaveBeenCalledExactlyOnceWith(error, {
      'error.source': 'graphql-cache',
      'cache.backend': 'turso-wasm-opfs',
      'cache.phase': 'initialization',
      'cache.error_code': 'initialization',
    });
    // Late failure notifications from the old host do not emit duplicate logs.
    mocks.failInitialization(error);
    expect(mocks.telemetryError).toHaveBeenCalledOnce();
    expect(cachedClient).not.toBe(mocks.realtimeClient);
    expect(soup.getGraphqlSoupClient()).toBe(mocks.realtimeClient);
    expect(soup.graphqlCacheEnabled()).toBe(false);
    expect(mocks.cleanupOrder()).toEqual(['subscriptions', 'host']);
    expect(mocks.toastFailure).toHaveBeenCalledWith('Local cache unavailable', {
      subtext:
        'Queued changes are preserved. Update or reload Macro to recover local storage.',
    });
    expect(warn).toHaveBeenCalledWith(
      'graphql cache async init failed; using uncached client',
      expect.objectContaining({ message: 'injected initialization failure' })
    );
  });

  it('does not hand out a host that is already unusable', async () => {
    const soup = await import('./graphql-soup');
    mocks.createWorkerCacheHost.mockImplementationOnce(() => ({
      ...mocks.host,
      disabled: true,
    }));
    soup.getGraphqlSoupClient();
    expect(soup.getGraphqlSoupCacheHost()).toBeUndefined();
    expect(soup.getGraphqlCacheHost()).toBeUndefined();
  });

  it('keeps the host whose database is away, until it is gone or the session ends', async () => {
    const soup = await import('./graphql-soup');
    const availability = { disabled: true, paused: true };
    mocks.createWorkerCacheHost.mockImplementationOnce(() =>
      Object.defineProperties(
        { ...mocks.host },
        {
          disabled: { get: () => availability.disabled },
          paused: { get: () => availability.paused },
        }
      )
    );
    expect(soup.getKeptGraphqlCacheHost()).toBeUndefined();
    soup.getGraphqlSoupClient();
    const kept = soup.getKeptGraphqlCacheHost();
    expect(kept).toMatchObject({ disabled: true, paused: true });
    expect(soup.getGraphqlSoupCacheHost()).toBeUndefined();

    Object.assign(availability, { disabled: false, paused: false });
    expect(soup.getKeptGraphqlCacheHost()).toBe(kept);
    expect(soup.getGraphqlSoupCacheHost()).toBe(kept);

    availability.disabled = true;
    expect(soup.getKeptGraphqlCacheHost()).toBeUndefined();
    availability.disabled = false;
    soup.setGraphqlSoupSessionActive(false);
    expect(soup.getKeptGraphqlCacheHost()).toBeUndefined();
  });

  it('hands over what channels kept once a running host is proven readable', async () => {
    const soup = await import('./graphql-soup');
    const { channelSyncRuntime, channelWrites } = await import(
      '@queries/messages/local/channel-sync'
    );
    const { CacheHostFailedError } = await import('@graphql-cache/host/errors');
    vi.spyOn(console, 'warn').mockImplementation(() => {});
    const refused = new CacheHostFailedError(new Error('Failed to fetch'));
    soup.getGraphqlSoupClient();
    mocks.failInitialization(refused);
    mocks.host.inspectMutations.mockRejectedValueOnce(refused);
    await expect(soup.retryGraphqlCacheInitialization()).rejects.toBe(refused);
    // Running, but its queue could not be read: the next try proves it again.
    expect(soup.graphqlCacheEnabled()).toBe(false);
    const host = soup.getKeptGraphqlCacheHost();
    if (!host) throw new Error('no host');
    const runtime = vi.spyOn(channelSyncRuntime(host), 'resumed');
    const writes = vi.spyOn(channelWrites(host), 'resumed');
    const inspection = Promise.withResolvers<never[]>();
    mocks.host.inspectMutations.mockImplementationOnce(
      () => inspection.promise
    );
    const proven = soup.retryGraphqlCacheInitialization();
    expect(soup.getKeptGraphqlCacheHost()).toBe(host);
    expect(writes).not.toHaveBeenCalled();
    inspection.resolve([]);
    await proven;
    expect(runtime).toHaveBeenCalledOnce();
    expect(writes).toHaveBeenCalledOnce();
    expect(soup.getGraphqlSoupCacheHost()).toBe(host);
  });

  it("keeps a paused host the channels' host, and hands over what they kept once it serves again", async () => {
    vi.spyOn(console, 'info').mockImplementation(() => {});
    const soup = await import('./graphql-soup');
    const { channelSyncRuntime, channelWrites } = await import(
      '@queries/messages/local/channel-sync'
    );
    const { sessionChannelHost } = await import(
      '@queries/messages/local/channel-flag'
    );
    const queue = Promise.withResolvers<[]>();
    mocks.host.inspectMutations.mockImplementationOnce(() => queue.promise);
    const serving = mocks.createWorkerCacheHost.getMockImplementation();
    const availability = { disabled: false, paused: false };
    mocks.createWorkerCacheHost.mockImplementationOnce((options) => {
      serving?.(options);
      return Object.defineProperties(
        { ...mocks.host },
        {
          disabled: { get: () => availability.disabled },
          paused: { get: () => availability.paused },
        }
      );
    });
    const client = soup.getGraphqlSoupClient();
    const host = soup.getKeptGraphqlCacheHost();
    if (!host) throw new Error('no host');
    const runtime = vi.spyOn(channelSyncRuntime(host), 'resumed');
    const writes = vi.spyOn(channelWrites(host), 'resumed');
    const retire = vi.spyOn(channelWrites(host), 'retire');

    Object.assign(availability, { disabled: true, paused: true });
    mocks.unavailable(
      Object.assign(new Error('owner lock is held by another context'), {
        errorCode: 'owner-lock-unavailable',
      })
    );
    expect(soup.getGraphqlSoupCacheHost()).toBeUndefined();
    expect(soup.getKeptGraphqlCacheHost()).toBe(host);

    Object.assign(availability, { disabled: false, paused: false });
    mocks.available();
    await vi.waitFor(() =>
      expect(mocks.host.inspectMutations).toHaveBeenCalled()
    );
    // Nothing asked for it while it was away, and its queue is unread yet.
    expect(soup.getGraphqlSoupCacheHost()).toBeUndefined();
    expect(sessionChannelHost()).toBe(host);
    expect(writes).not.toHaveBeenCalled();

    queue.resolve([]);
    await vi.waitFor(() => expect(writes).toHaveBeenCalledOnce());
    expect(runtime).toHaveBeenCalledOnce();
    expect(retire).not.toHaveBeenCalled();
    expect(soup.getGraphqlSoupCacheHost()).toBe(host);
    expect(soup.getGraphqlSoupClient()).toBe(client);
  });

  it('lets go of what channels kept once a running host cannot be proven readable', async () => {
    const soup = await import('./graphql-soup');
    const { channelWrites } = await import(
      '@queries/messages/local/channel-sync'
    );
    const { CacheHostFailedError } = await import('@graphql-cache/host/errors');
    vi.spyOn(console, 'warn').mockImplementation(() => {});
    const refused = new CacheHostFailedError(new Error('Failed to fetch'));
    soup.getGraphqlSoupClient();
    mocks.failInitialization(refused);
    mocks.host.inspectMutations.mockRejectedValueOnce(refused);
    await expect(soup.retryGraphqlCacheInitialization()).rejects.toBe(refused);
    const host = soup.getKeptGraphqlCacheHost();
    if (!host) throw new Error('no host');
    const retire = vi.spyOn(channelWrites(host), 'retire');

    // Nothing proves the queue readable again before a reload.
    const unreadable = new Error('the queue is unreadable');
    mocks.host.inspectMutations.mockRejectedValueOnce(unreadable);
    await expect(soup.retryGraphqlCacheInitialization()).rejects.toBe(
      unreadable
    );
    expect(soup.graphqlCacheRecoveryState()).toBe('recovery-required');
    expect(retire).toHaveBeenCalledOnce();
    expect(soup.getKeptGraphqlCacheHost()).toBeUndefined();
  });

  it('blocks queued writes while its host is out, not while the cache is off', async () => {
    const soup = await import('./graphql-soup');
    // Out through an outage: built, but not serving.
    mocks.createWorkerCacheHost.mockImplementationOnce(() => ({
      ...mocks.host,
      disabled: true,
    }));
    soup.getGraphqlSoupClient();
    expect(soup.getGraphqlSoupCacheHost()).toBeUndefined();
    expect(soup.graphqlDraftQueueBlocked()).toBe(true);

    vi.resetModules();
    mocks.enabled = false;
    const off = await import('./graphql-soup');
    off.getGraphqlSoupClient();
    expect(off.getGraphqlSoupCacheHost()).toBeUndefined();
    expect(off.graphqlDraftQueueBlocked()).toBe(false);
  });

  it('ends the session for its readers once sign-out clears the login cookie', async () => {
    const soup = await import('./graphql-soup');
    const { createMemo, createRoot } = await import('solid-js');
    const reader = createRoot((dispose) => ({
      dispose,
      active: createMemo(() => soup.graphqlSoupSessionActive()),
    }));
    expect(reader.active()).toBe(true);
    // Sign-out clears the cookie before it wipes the cache.
    mocks.signedIn = false;
    expect(soup.graphqlSoupSessionActive()).toBe(false);
    mocks.signedIn = true;
    soup.setGraphqlSoupSessionActive(false);
    expect(reader.active()).toBe(false);
    reader.dispose();
  });

  it('retires a failed host so the replaced client degrades instead of rejecting', async () => {
    vi.spyOn(console, 'warn').mockImplementation(() => {});
    const soup = await import('./graphql-soup');
    soup.getGraphqlSoupClient();
    const exchangeHost = mocks.normalizedCacheExchange.mock.calls[0]?.[0] as
      | CacheHost
      | undefined;
    expect(exchangeHost?.disabled).toBe(false);

    mocks.failInitialization();

    // Operations still running on the old client, and callers that captured
    // the host, now miss to the network rather than "host was disposed".
    expect(mocks.host.dispose).toHaveBeenCalledOnce();
    expect(exchangeHost?.disabled).toBe(true);
    await expect(
      exchangeHost?.readQuery({ query: 'query Q { user { id } }' })
    ).resolves.toEqual({ kind: 'miss' });
    await expect(
      exchangeHost?.search({ profile: 'quick-access-v1', limit: 10 })
    ).resolves.toEqual({ documents: [], nextCursor: null });
  });

  it('moves reactive cache readers off a host abandoned mid-session', async () => {
    vi.spyOn(console, 'warn').mockImplementation(() => {});
    const soup = await import('./graphql-soup');
    soup.getGraphqlSoupClient();
    const { createMemo, createRoot } = await import('solid-js');
    const readers = createRoot((dispose) => ({
      dispose,
      enabled: createMemo(() => soup.graphqlCacheEnabled()),
      host: createMemo(() => soup.getGraphqlSoupCacheHost()),
    }));
    expect(readers.enabled()).toBe(true);
    expect(readers.host()).toBeDefined();

    mocks.failInitialization();

    expect(readers.enabled()).toBe(false);
    expect(readers.host()).toBeUndefined();
    readers.dispose();
  });

  it('requests a native update and uses the existing fallback when draft recovery commands are unavailable', async () => {
    vi.spyOn(console, 'warn').mockImplementation(() => {});
    mocks.tauri = true;
    const soup = await import('./graphql-soup');
    const { NativeCacheUpgradeRequiredError } = await import(
      '@graphql-cache/host/tauri-host'
    );
    const { nativeUpdateRequired, resetNativeUpdateRequiredForTests } =
      await import('@core/mobile/nativeUpdateRequired');
    resetNativeUpdateRequiredForTests();
    const cached = soup.getGraphqlSoupClient();
    mocks.failInitialization(new NativeCacheUpgradeRequiredError());
    expect(nativeUpdateRequired()).toContain('queued drafts are preserved');
    expect(mocks.toastFailure).not.toHaveBeenCalled();
    expect(soup.graphqlCacheEnabled()).toBe(false);
    expect(soup.getGraphqlSoupClient()).not.toBe(cached);
    expect(mocks.host.dispose).toHaveBeenCalledOnce();
    expect(() => soup.assertEmailDraftQueueAvailable()).toThrow(
      'queued changes are preserved'
    );
  });

  it.each([
    ['SaveEmailDraft', 'saveEmailDraft'],
    ['DeleteEmailDraft', 'deleteEmailDraft'],
  ])(
    'prevents %s from overtaking preserved mutations through fallback transport',
    async (name, field) => {
      vi.spyOn(console, 'warn').mockImplementation(() => {});
      const soup = await import('./graphql-soup');
      soup.getGraphqlSoupClient();
      // Initialization may fail after callers have already captured a client.
      mocks.failInitialization();
      await expect(
        soup.dssGraphqlFetch('https://dss.test/graphql', {
          method: 'POST',
          body: JSON.stringify({
            query: `mutation ${name} { ${field}(input: { draftId: "draft" }) { __typename } }`,
          }),
        })
      ).rejects.toThrow('queued changes are preserved');
      expect(mocks.platformFetch).not.toHaveBeenCalled();

      mocks.platformFetch.mockResolvedValueOnce(new Response('{}'));
      await soup.dssGraphqlFetch('https://dss.test/graphql', {
        method: 'POST',
        body: JSON.stringify({ query: 'query Read { user { id } }' }),
      });
      expect(mocks.platformFetch).toHaveBeenCalledOnce();
    }
  );

  it('reports a coordinator that kept restarting without a toast, and retries it', async () => {
    vi.spyOn(console, 'warn').mockImplementation(() => {});
    const soup = await import('./graphql-soup');
    const { CoordinatorRestartedError } = await import(
      '@graphql-cache/host/worker-host'
    );
    soup.getGraphqlSoupClient();
    const restarted = new CoordinatorRestartedError();
    mocks.failInitialization(restarted);
    expect(mocks.telemetryError).toHaveBeenCalledExactlyOnceWith(restarted, {
      'error.source': 'graphql-cache',
      'cache.backend': 'turso-wasm-opfs',
      'cache.phase': 'initialization',
      'cache.error_code': 'owner-epoch-lost',
    });
    expect(mocks.toastFailure).not.toHaveBeenCalled();
    expect(mocks.host.dispose).toHaveBeenCalledOnce();
    expect(soup.graphqlCacheRecoveryState()).toBe('unavailable');
  });

  it('runs on the network, quietly and with the same client, while nothing can open the database', async () => {
    vi.useFakeTimers();
    const info = vi.spyOn(console, 'info').mockImplementation(() => {});
    const soup = await import('./graphql-soup');
    const { createRoot, createMemo } = await import('solid-js');
    const client = soup.getGraphqlSoupClient();
    const host = soup.getGraphqlSoupCacheHost();
    expect(host).toBeDefined();
    const { visible, dispose } = createRoot((dispose) => ({
      visible: createMemo(() => soup.getGraphqlSoupCacheHost()),
      dispose,
    }));
    expect(visible()).toBe(host);
    const pause = (paused: boolean) =>
      Object.assign(mocks.host, { disabled: paused, paused });
    try {
      pause(true);
      mocks.unavailable(
        Object.assign(new Error('owner lock is held by another context'), {
          errorCode: 'owner-lock-unavailable',
        })
      );

      // Expected after a deploy or while a closing tab lets go: no toast and
      // no error report.
      expect(mocks.toastFailure).not.toHaveBeenCalled();
      expect(mocks.telemetryError).not.toHaveBeenCalled();
      expect(info).toHaveBeenCalledExactlyOnceWith(
        '[graphql-cache] owner lock is held by another context; using the network until it can be opened'
      );
      // The host stays, with its queue and its client; readers of it move on.
      expect(mocks.host.dispose).not.toHaveBeenCalled();
      expect(soup.getGraphqlSoupClient()).toBe(client);
      expect(soup.graphqlCacheEnabled()).toBe(false);
      expect(visible()).toBeUndefined();
      expect(soup.graphqlCacheRecoveryState()).toBe('unavailable');
      // A list answered by the network now was never written to the cache.
      const freshness = await import('@queries/soup/graphql/network-freshness');
      freshness.recordSoupNetworkAnswer(client, 'list');
      expect(freshness.soupNetworkAnswerFresh(client, 'list', 60_000)).toBe(
        true
      );

      const order: string[] = [];
      mocks.subscriptionsConnected.mockImplementation(() => {
        order.push('subscribed');
      });
      const refetch = vi.fn(() => {
        order.push('refetched');
      });
      const unbind =
        mocks.normalizedCacheExchange.mock.calls[0]?.[1]?.onUpdatesMissed?.(
          refetch
        );
      const reconnected = vi.fn(() => {
        order.push(`reconnected, cache: ${soup.hasGraphqlCacheHost()}`);
      });
      const throwing = vi.fn(() => {
        throw new Error('a listener failed');
      });
      soup.subscribeGraphqlSoupReconnected(throwing);
      soup.subscribeGraphqlSoupReconnected(reconnected);
      // Gone again before its subscriptions could start: nothing to hear.
      pause(false);
      mocks.available();
      pause(true);
      await vi.advanceTimersByTimeAsync(0);
      expect(reconnected).not.toHaveBeenCalled();
      expect(refetch).not.toHaveBeenCalled();
      expect(mocks.subscriptionsConnected).not.toHaveBeenCalled();

      pause(false);
      mocks.available();
      await vi.advanceTimersByTimeAsync(0);

      // What arrived meanwhile was missed, as while a socket is down.
      expect(mocks.subscriptionsConnected).toHaveBeenCalledOnce();
      expect(throwing).toHaveBeenCalledOnce();
      expect(order).toEqual([
        'subscribed',
        'refetched',
        'reconnected, cache: true',
      ]);
      expect(soup.graphqlCacheRecoveryState()).toBe('ready');
      expect(soup.graphqlCacheEnabled()).toBe(true);
      expect(visible()).toBe(host);
      expect(soup.getGraphqlSoupClient()).toBe(client);
      expect(mocks.createWorkerCacheHost).toHaveBeenCalledOnce();
      // Its cached page may predate the outage: the list reads the network.
      expect(freshness.soupNetworkAnswerFresh(client, 'list', 60_000)).toBe(
        false
      );

      // Offline, what was missed is asked for once there is a network.
      const online = vi.spyOn(navigator, 'onLine', 'get');
      online.mockReturnValue(false);
      pause(true);
      mocks.unavailable(new Error('owner lock is held by another context'));
      pause(false);
      mocks.available();
      await vi.advanceTimersByTimeAsync(0);
      expect(refetch).toHaveBeenCalledOnce();
      online.mockRestore();
      window.dispatchEvent(new Event('online'));
      expect(refetch).toHaveBeenCalledTimes(2);
      window.dispatchEvent(new Event('online'));
      expect(refetch).toHaveBeenCalledTimes(2);

      // A socket break the subscriptions caught up on reads the same way.
      const lifecycleOptions = mocks.recordSubscriptionsOptions.mock.calls.at(
        -1
      )?.[0] as { onUpdatesMissed?: () => void } | undefined;
      lifecycleOptions?.onUpdatesMissed?.();
      expect(refetch).toHaveBeenCalledTimes(3);
      // Offline it reads nothing, then or later: the next reconnect asks.
      const offline = vi.spyOn(navigator, 'onLine', 'get');
      offline.mockReturnValue(false);
      lifecycleOptions?.onUpdatesMissed?.();
      offline.mockRestore();
      window.dispatchEvent(new Event('online'));
      expect(refetch).toHaveBeenCalledTimes(3);
      unbind?.();
    } finally {
      pause(false);
      mocks.subscriptionsConnected.mockReset();
      dispose();
      vi.useRealTimers();
    }
  });

  it.each([
    [{ user: { id: 'macro|new@example.com' } }, true],
    [{ user: { id: 'macro|old@example.com' } }, false],
    // Malformed: read as no viewer, which shows them, instead of throwing
    // inside graphql-ws's message handler.
    [{ user: null }, true],
  ])(
    'holds live notifications until the socket is checked (socket answers %j)',
    async (data, delivered) => {
      vi.useFakeTimers();
      try {
        const soup = await import('./graphql-soup');
        const { publishNotificationPatch } = await import(
          './graphql-soup-websocket'
        );
        soup.setGraphqlSoupSessionAccount('macro|new@example.com');
        soup.getGraphqlSoupClient();
        mocks.websocketHandlers.at(-1)?.connected?.({});
        const check = mocks.websocketQueries.at(-1);
        expect(check?.query).toContain('query SocketViewer');

        const patch = { __typename: 'GraphqlCacheDeletion' };
        const span = { error: vi.fn(), setAttr: vi.fn() };
        mocks.notificationPatchHandlers.at(-1)?.(patch, span);
        expect(span.setAttr).toHaveBeenCalledWith(
          'notification.identity_gate',
          'held'
        );
        expect(publishNotificationPatch).not.toHaveBeenCalled();

        expect(() => check?.sink.next({ data })).not.toThrow();
        check?.sink.complete();
        await vi.advanceTimersByTimeAsync(0);

        const published = vi
          .mocked(publishNotificationPatch)
          .mock.calls.map(([published, release]) => ({ published, release }));
        // Released under the identity check's span: the receive span ended.
        const released = [
          {
            published: patch,
            release: expect.objectContaining({ error: expect.any(Function) }),
          },
        ];
        expect(published).toEqual(delivered ? released : []);
        expect(published.map(({ release }) => release)).not.toContain(span);
        expect(mocks.websocketTerminations).toHaveBeenCalledTimes(
          delivered ? 0 : 1
        );
      } finally {
        mocks.websocketTerminations.mockReset();
        vi.useRealTimers();
      }
    }
  );

  it('drops notifications from a socket that named another account before its check timed out', async () => {
    vi.useFakeTimers();
    try {
      const soup = await import('./graphql-soup');
      const { publishNotificationPatch } = await import(
        './graphql-soup-websocket'
      );
      const { SOCKET_IDENTITY_TIMEOUT_MS } = await import(
        './graphql-soup-socket-identity'
      );
      soup.setGraphqlSoupSessionAccount('macro|new@example.com');
      soup.getGraphqlSoupClient();
      mocks.websocketHandlers.at(-1)?.connected?.({});
      const check = mocks.websocketQueries.at(-1);
      mocks.notificationPatchHandlers.at(-1)?.(
        { __typename: 'GraphqlCacheDeletion' },
        { error: vi.fn(), setAttr: vi.fn() }
      );

      // The result frame arrives; its `complete` does not before the timeout.
      check?.sink.next({ data: { user: { id: 'macro|old@example.com' } } });
      await vi.advanceTimersByTimeAsync(SOCKET_IDENTITY_TIMEOUT_MS + 1);

      expect(publishNotificationPatch).not.toHaveBeenCalled();
      expect(mocks.websocketTerminations).toHaveBeenCalledOnce();
    } finally {
      mocks.websocketTerminations.mockReset();
      vi.useRealTimers();
    }
  });

  it('resolves a websocket URL again across a login as another account, and wakes reconnect waits', async () => {
    const soup = await import('./graphql-soup');
    soup.setGraphqlSoupSessionAccount('macro|a@example.com');
    soup.getGraphqlSoupClient();
    const url = mocks.websocketUrls.at(-1);

    await expect(url?.()).resolves.toBe('ws://dss.test');

    let resolve: (url: string) => void = () => {};
    mocks.resolveWebSocketUrl.mockImplementationOnce(
      () => new Promise((done) => (resolve = done))
    );
    const { wakeGraphqlSoupWebSocketRetries } = await import(
      './graphql-soup-websocket'
    );
    vi.mocked(wakeGraphqlSoupWebSocketRetries).mockClear();
    mocks.resolveWebSocketUrl.mockClear();
    const resolving = url?.();
    soup.setGraphqlSoupSessionAccount('macro|b@example.com');
    expect(wakeGraphqlSoupWebSocketRetries).toHaveBeenCalledOnce();
    resolve('ws://dss.test?token=old');

    // The new account's URL, from a second resolution.
    await expect(resolving).resolves.toBe('ws://dss.test');
    expect(mocks.resolveWebSocketUrl).toHaveBeenCalledTimes(2);
  });

  it.each([
    [
      'a login as another account',
      ['macro|a@example.com', 'macro|b@example.com'],
      1,
    ],
    [
      'a login as another account after a pending login',
      ['macro|a@example.com', undefined, 'macro|b@example.com'],
      1,
    ],
    [
      'the first account read at startup',
      [undefined, 'macro|a@example.com'],
      0,
    ],
    [
      'the same account signing in again',
      ['macro|a@example.com', undefined, 'macro|a@example.com'],
      0,
    ],
  ] as const)('reopens the websocket for %s', async (_, accounts, reopened) => {
    try {
      const soup = await import('./graphql-soup');
      soup.getGraphqlSoupClient();
      mocks.websocketHandlers.at(-1)?.connected?.({});
      for (const account of accounts)
        soup.setGraphqlSoupSessionAccount(account);
      expect(mocks.websocketTerminations).toHaveBeenCalledTimes(reopened);
    } finally {
      mocks.websocketTerminations.mockReset();
    }
  });

  it('closes the websockets for a sign-out and stops checking them', async () => {
    try {
      const soup = await import('./graphql-soup');
      soup.setGraphqlSoupSessionAccount('macro|a@example.com');
      soup.getGraphqlSoupClient();
      soup.closeGraphqlSoupWebSockets();
      expect(mocks.websocketDisposals).toHaveBeenCalledOnce();

      // Closed sockets are no longer told of account changes, and a second
      // close (the sign-out's later teardown) disposes nothing again.
      soup.setGraphqlSoupSessionAccount('macro|b@example.com');
      soup.closeGraphqlSoupWebSockets();
      soup.setGraphqlSoupSessionActive(false);
      expect(mocks.websocketTerminations).not.toHaveBeenCalled();
      expect(mocks.websocketDisposals).toHaveBeenCalledOnce();
    } finally {
      mocks.websocketDisposals.mockClear();
      mocks.websocketTerminations.mockReset();
    }
  });

  it('asks no socket who it is when a signed-out session ends before its account goes', async () => {
    const soup = await import('./graphql-soup');
    soup.setGraphqlSoupSessionAccount('macro|a@example.com');
    soup.getGraphqlSoupClient();
    mocks.websocketHandlers.at(-1)?.connected?.({});
    const check = mocks.websocketQueries.at(-1);
    check?.sink.next({ data: { user: { id: 'macro|a@example.com' } } });
    check?.sink.complete();
    await Promise.resolve();
    const queries = mocks.websocketQueries.length;

    // The order useSyncLoginCookie uses for a 401.
    soup.setGraphqlSoupSessionActive(false);
    soup.setGraphqlSoupSessionAccount(undefined);

    expect(mocks.websocketQueries).toHaveLength(queries);
  });

  it('keeps a check started from an effect waiting for the account when the effect runs again', async () => {
    vi.useFakeTimers();
    const { createEffect, createRoot, createSignal } = await import('solid-js');
    let disposeRoot = () => {};
    try {
      const soup = await import('./graphql-soup');
      const { publishNotificationPatch } = await import(
        './graphql-soup-websocket'
      );
      soup.setGraphqlSoupSessionAccount('macro|old@example.com');
      soup.getGraphqlSoupClient();
      mocks.websocketHandlers.at(-1)?.connected?.({});
      const first = mocks.websocketQueries.at(-1);
      first?.sink.next({ data: { user: { id: 'macro|old@example.com' } } });
      first?.sink.complete();
      await vi.advanceTimersByTimeAsync(0);

      // A login replaces the session, signing the same account in again (a
      // new account would reopen the socket instead); the hook reports from
      // its effect.
      const [account, setAccount] = createSignal<string | undefined>(undefined);
      createRoot((dispose) => {
        disposeRoot = dispose;
        createEffect(() => soup.setGraphqlSoupSessionAccount(account()));
      });
      const patch = { __typename: 'GraphqlCacheDeletion' };
      const span = { error: vi.fn(), setAttr: vi.fn() };
      mocks.notificationPatchHandlers.at(-1)?.(patch, span);
      const check = mocks.websocketQueries.at(-1);
      expect(check).not.toBe(first);
      // By now the socket answers for another account.
      check?.sink.next({ data: { user: { id: 'macro|other@example.com' } } });
      check?.sink.complete();

      setAccount('macro|old@example.com');
      await vi.advanceTimersByTimeAsync(0);

      // Compared with the account, not released as a failed check.
      expect(publishNotificationPatch).not.toHaveBeenCalled();
      expect(mocks.websocketTerminations).toHaveBeenCalledOnce();
    } finally {
      disposeRoot();
      mocks.websocketTerminations.mockReset();
      vi.useRealTimers();
    }
  });

  it('says since when updates reached the cache, as its subscriptions hear the socket', async () => {
    const soup = await import('./graphql-soup');
    expect(soup.graphqlSoupCacheUpdatesLiveSince()).toBeUndefined();
    soup.getGraphqlSoupClient();
    const socket = mocks.websocketHandlers.at(-1);
    socket?.connected?.({});
    expect(mocks.socketConnected).toHaveBeenCalledOnce();
    socket?.closed?.({});
    expect(mocks.socketClosed).toHaveBeenCalledOnce();

    mocks.updatesLiveSince.mockReturnValue(1_000);
    expect(soup.graphqlSoupCacheUpdatesLiveSince()).toBe(1_000);
    mocks.updatesLiveSince.mockReset();
  });

  it('trusts a write to the Soup push only while updates reach the cache throughout', async () => {
    vi.useFakeTimers();
    vi.setSystemTime(10_000);
    mocks.soupSubscription.mockReturnValue({});
    try {
      const soup = await import('./graphql-soup');
      soup.getGraphqlSoupClient();
      mocks.websocketHandlers.at(-1)?.connected?.({});

      // Not live, or the server may not have registered the subscription.
      mocks.updatesLiveSince.mockReturnValue(undefined);
      expect(soup.captureGraphqlSoupUpdateConnection()).toBeUndefined();
      mocks.updatesLiveSince.mockReturnValue(12_000);
      expect(soup.captureGraphqlSoupUpdateConnection()).toBeUndefined();

      mocks.updatesLiveSince.mockReturnValue(9_000);
      const steady = soup.captureGraphqlSoupUpdateConnection();
      expect(steady?.()).toBe(true);

      // The cache failed to take an update during the write.
      const missed = soup.captureGraphqlSoupUpdateConnection();
      mocks.updatesLiveSince.mockReturnValue(15_000);
      expect(missed?.()).toBe(false);
    } finally {
      mocks.soupSubscription.mockReset();
      mocks.updatesLiveSince.mockReset();
      vi.useRealTimers();
    }
  });

  it('records a cache that stays off, once, and goes on trying', async () => {
    vi.useFakeTimers();
    vi.spyOn(console, 'info').mockImplementation(() => {});
    vi.spyOn(console, 'warn').mockImplementation(() => {});
    vi.spyOn(document, 'visibilityState', 'get').mockReturnValue('visible');
    try {
      const soup = await import('./graphql-soup');
      const { CacheHostFailedError } = await import(
        '@graphql-cache/host/errors'
      );
      soup.getGraphqlSoupClient();
      mocks.host.inspectMutations.mockRejectedValue(
        new CacheHostFailedError(new Error('worker script failed'))
      );
      mocks.failInitialization(
        new CacheHostFailedError(new Error('worker script failed'))
      );
      mocks.spans.length = 0;
      const recorded = () =>
        mocks.spans.filter(
          ({ name }) => name === 'graphql.cache_off_past_limit'
        );
      await vi.advanceTimersByTimeAsync(5 * 60_000 - 1);
      expect(recorded()).toEqual([]);
      await vi.advanceTimersByTimeAsync(30 * 60_000);
      expect(recorded()).toHaveLength(1);
      expect(recorded()[0]?.attrs['cache.recovery_attempts']).toBeGreaterThan(
        5
      );
      expect(soup.graphqlCacheRecoveryState()).toBe('unavailable');
      expect(mocks.toastFailure).toHaveBeenCalledOnce();
    } finally {
      mocks.host.inspectMutations.mockResolvedValue([]);
      vi.useRealTimers();
    }
  });

  it('moves the page to a newer build that took the database over', async () => {
    const soup = await import('./graphql-soup');
    soup.getGraphqlSoupClient();
    expect(mocks.reloadForSupersededCache).not.toHaveBeenCalled();

    mocks.supersede();

    expect(mocks.reloadForSupersededCache).toHaveBeenCalledOnce();
    expect(mocks.toastFailure).not.toHaveBeenCalled();
  });

  it('imports and uses the native path without constructing browser workers', async () => {
    const WorkerConstructor = vi.fn(() => {
      throw new Error('browser worker must not be constructed on Tauri');
    });
    vi.stubGlobal('Worker', WorkerConstructor);
    vi.stubGlobal('SharedWorker', WorkerConstructor);
    mocks.tauri = true;
    mocks.enabled = false;

    const soup = await import('./graphql-soup');
    const nativeClient = soup.getGraphqlSoupClient();

    expect(soup.graphqlCacheEnabled()).toBe(true);
    expect(soup.getGraphqlSoupClient()).toBe(nativeClient);
    expect(nativeClient).not.toBe(mocks.plainClient);
    expect(mocks.host.dispose).not.toHaveBeenCalled();
    expect(mocks.createTauriCacheHost).toHaveBeenCalledOnce();
    expect(mocks.createWorkerCacheHost).not.toHaveBeenCalled();
    expect(WorkerConstructor).not.toHaveBeenCalled();
  });
});
