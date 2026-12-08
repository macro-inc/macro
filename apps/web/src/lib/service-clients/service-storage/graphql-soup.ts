import {
  captureTraceParentExchange,
  traceParentExchange,
} from '@app/lib/urql-solid/trace-parent-exchange';
import { toast } from '@core/component/Toast/Toast';
import { ENABLE_BEARER_TOKEN_AUTH } from '@core/constant/featureFlags';
import { SERVER_HOSTS } from '@core/constant/servers';
import { requireNativeUpdate } from '@core/mobile/nativeUpdateRequired';
import { hasLoginCookie } from '@core/util/cookies';
import { fetchToken } from '@core/util/fetchWithToken';
import { fireAndForget } from '@core/util/fireAndForget';
import { contentHash } from '@core/util/hash';
import { isTauri } from '@core/util/platform';
import { reloadForSupersededCache } from '@core/util/reloadForNewerBuild';
import { timeResponseBody } from '@core/util/responseBodyTiming';
import {
  createMutationQueueTelemetry,
  type MutationQueueClearCause,
  type MutationQueueEnvironment,
  reportMutationQueueCleared,
} from '@graphql-cache/exchange/mutation-queue-telemetry';
import { networkRevalidationExchange } from '@graphql-cache/exchange/network-revalidation-exchange';
import { normalizedCacheExchange } from '@graphql-cache/exchange/normalized-cache-exchange';
import { optimisticResolversExchange } from '@graphql-cache/exchange/optimistic-resolvers';
import {
  cacheSessionExchange,
  createCacheSessionExchange,
  sessionSubscriptionExchange,
} from '@graphql-cache/exchange/session-exchange';
import { CacheHostDisposedError } from '@graphql-cache/host/errors';
import { isCacheNavigationCancellation } from '@graphql-cache/host/navigation-error';
import { createRetirableCacheHost } from '@graphql-cache/host/retirable-host';
import { NativeCacheUpgradeRequiredError } from '@graphql-cache/host/tauri-host';
import type { CacheHost } from '@graphql-cache/host/types';
import {
  CacheUnavailableError,
  CoordinatorRestartedError,
} from '@graphql-cache/host/worker-host';
import {
  createTauriCacheHost,
  createWorkerCacheHost,
  entityFromArgument,
} from '@graphql-cache/index';
import {
  LOGOUT_CLEAR_TIMEOUT_MS,
  registerCacheHost,
} from '@graphql-cache/lifecycle';
import {
  isCacheOutageError,
  isCacheSupersededError,
  isOwnerLockUnavailableError,
} from '@graphql-cache/protocol';
import { getBrowserTursoCacheRolloutDecision } from '@graphql-cache/rollout';
import { getOrCreateCacheScope } from '@graphql-cache/scope';
import { classifyCacheError } from '@graphql-cache/telemetry';
import { TauriWebSocketWrapper } from '@macro-inc/collaboration/websocket/platform/tauri-websocket';
import { type Span, Telemetry } from '@macro-inc/observability';
import { localDraftQueueLifecycle } from '@queries/email/local-drafts';
import { getMacroApiToken } from '@service-auth/fetch';
import { raceTimeout } from '@solid-primitives/promise';
import {
  type Client,
  createClient,
  fetchExchange,
  type Operation,
} from '@urql/core';
import { getOperationAST, parse, print } from 'graphql';
import {
  createClient as createGraphqlWsClient,
  type Client as GraphqlWsClient,
} from 'graphql-ws';
import { batch, createSignal, untrack } from 'solid-js';
import { delegateChannelNotificationRefresh } from '../../queries/channel/notification-refresh';
import { markChannelCachePaused } from '../../queries/messages/local/channel-flag';
import {
  existingChannelSyncRuntime,
  existingChannelWrites,
} from '../../queries/messages/local/channel-sync';
import { soupOptimisticResolvers } from '../../queries/optimistic-resolvers';
import { resolveSoupExternalWriteTypes } from '../../queries/soup/graphql/external-write-scope';
import { forgetSoupNetworkAnswers } from '../../queries/soup/graphql/network-freshness';
import {
  cacheResponseErrorCode,
  createCacheErrorThrottle,
} from './cache-error-throttle';
import {
  CacheNotRestartedError,
  type CacheRecoveryStopReason,
  CacheRecoverySupersededError,
  canReopenCache,
  createCacheRecovery,
} from './cache-recovery';
import { channelListWitnessExchange } from './channel-list-witnesses';
import { channelMembershipReceiptExchange } from './channel-membership';
import {
  initializeCrmCacheOwner,
  installCrmCacheHost,
} from './crm-access-cache';
import { driveFoldersNetworkExchange } from './drive-folders-network';
import { emailCacheDeletionKeys } from './email-cache-deletions';
import {
  createEmailMailboxEffectsExchange,
  emailMailboxEffectsExchange,
} from './email-mailbox-effects-exchange';
import {
  createEmailRestoreDeletionExchange,
  emailTrashRereadLeftToRestore,
} from './email-restore-deletions';
import type {
  ChannelListItemFieldsFragment,
  GroupSoupQuery,
  MailFolderSoupQuery,
  SoupInitialInput,
  SoupInput,
  SoupItemPreviewFieldsFragment,
  SoupQuery,
} from './graphql/generated/graphql';
import {
  SocketViewerDocument,
  type SocketViewerQuery,
} from './graphql/generated/graphql';
import { isActivityUpdatesSubscription } from './graphql-activity-updates';
import { isAiUsageUpdatesSubscription } from './graphql-ai-usage-updates';
import { shouldRetryGraphqlMutation } from './graphql-mutation-retry';
import { notificationReceiptExchange } from './graphql-notification-receipt';
import {
  createGraphqlSoupSocketIdentityGate,
  type SocketIdentityGate,
} from './graphql-soup-socket-identity';
import {
  type GraphqlTransportResponse,
  sendGraphqlTransportRequest,
  stripGraphqlSoupClientDirectives,
} from './graphql-soup-transport';
import {
  createGraphqlSoupSubscriptionsLifecycle,
  createGraphqlSoupWebSocketLiveness,
  createGraphqlSoupWebSocketUrlResolver,
  type GraphqlNotificationPatch,
  publishNotificationPatch,
  SOUP_GRAPHQL_WEBSOCKET_RETRY_ATTEMPTS,
  shouldRetryGraphqlSoupWebSocket,
  waitToRetryGraphqlSoupWebSocket,
  wakeGraphqlSoupWebSocketRetries,
} from './graphql-soup-websocket';
import { mailCacheProfile } from './mail-cache-profile';
import { createPresenceRequestCoalescer } from './presence-request-coalescer';

const dssHost = SERVER_HOSTS['document-storage-service'];
const QUEUE_CLEAR_INSPECTION_TIMEOUT_MS = 1000;

const presenceRequests = createPresenceRequestCoalescer();

/** Drops coalesced presence requests that belong to the previous session. */
export const resetGraphqlPresenceRequests = presenceRequests.reset;

export function dssGraphqlFetch(
  input: RequestInfo | URL,
  init?: RequestInit,
  queueOwner?: CacheHost
): Promise<Response> {
  return presenceRequests.coalesce(init, (coalescedInit) =>
    sendDssGraphqlRequest(input, coalescedInit, queueOwner)
  );
}

async function sendDssGraphqlRequest(
  input: RequestInfo | URL,
  init?: RequestInit,
  queueOwner?: CacheHost
): Promise<Response> {
  const retiredQueue =
    (queueOwner !== undefined && isCacheHostGone(queueOwner)) ||
    (cachedCacheHost !== undefined && cachedCacheHost !== queueOwner);
  // Even an in-flight cached client can fall back after queue initialization
  // fails. Check at transport time so it cannot overtake preserved mutations.
  if (
    (retiredQueue || graphqlDraftQueueBlocked()) &&
    typeof init?.body === 'string'
  ) {
    const payload = JSON.parse(init.body) as {
      query?: string;
      operationName?: string;
    };
    if (typeof payload.query === 'string') {
      const operation = getOperationAST(
        parse(payload.query),
        payload.operationName
      );
      if (
        operation?.operation === 'mutation' &&
        operation.selectionSet.selections.some(
          (selection) =>
            selection.kind === 'Field' &&
            ['saveEmailDraft', 'deleteEmailDraft'].includes(
              selection.name.value
            )
        )
      ) {
        if (retiredQueue)
          throw new Error(
            'Draft sync client was replaced. Retry using the recovered queue.'
          );
        assertEmailDraftQueueAvailable();
      }
    }
  }
  const span = Telemetry.span('graphql.transport');
  return span.run(async () => {
    let sent: GraphqlTransportResponse;
    try {
      sent = await sendGraphqlTransportRequest(span, input, init);
    } catch (error) {
      span.end();
      throw error;
    }

    // The span keeps ending where it always has, at the returned response's
    // headers or after the projection check; it is exported once urql has
    // read the body, with `graphql.body_ms`. The end stays a
    // `performance.now()` value so the SDK maps it onto the span's start clock.
    const endedAt = performance.now();
    timeResponseBody(sent.response, span, {
      prefix: 'graphql',
      headersAt: sent.headersAt,
      signal: init?.signal,
      onSettled: () => span.end(endedAt),
    });
    return sent.response;
  });
}

const graphqlSoupClient = createClient({
  url: `${dssHost}/items/soup/graphql`,
  exchanges: [
    cacheSessionExchange,
    captureTraceParentExchange,
    networkRevalidationExchange(),
    emailMailboxEffectsExchange,
    traceParentExchange,
    driveFoldersNetworkExchange,
    fetchExchange,
  ],
  fetch: dssGraphqlFetch,
  // urql's default ("within-url-limit") sends small documents as GET, but
  // GET on the DSS GraphQL path serves the GraphiQL IDE — only POST
  // executes. Every pre-activity document was too large to trigger this.
  preferGetMethod: false,
});

/** Fetch-only transport for callers that must validate scope/cancellation before
 * explicitly admitting a response to the normalized cache. */
export function getGraphqlSoupNetworkClient(): Client {
  return graphqlSoupClient;
}

// The subscriptions of the cached client: the only ones that write the cache.
const [cacheUpdates, setCacheUpdates] = createSignal<
  ReturnType<typeof createGraphqlSoupSubscriptionsLifecycle> | undefined
>();

/**
 * Since when, in epoch milliseconds, Soup updates have reached this page's
 * cache without a break: its websocket stayed open and the subscriptions
 * that write the cache stayed attached. Undefined while they do not (no
 * cache, a socket not yet connected or closed, a subscription that ended,
 * a cache that takes no updates). A record the cache read before then may
 * miss a removal published meanwhile.
 */
export function graphqlSoupCacheUpdatesLiveSince(): number | undefined {
  return cacheUpdates()?.updatesLiveSince();
}

const reconnectListeners = new Set<() => void>();
type SoupUpdateConnection = () => boolean;
let captureCachedSoupConnection:
  | (() => SoupUpdateConnection | undefined)
  | undefined;

/** Test whether the same cache-backed Soup subscription stayed connected through a write. */
export function captureGraphqlSoupUpdateConnection():
  | SoupUpdateConnection
  | undefined {
  return captureCachedSoupConnection?.();
}

/**
 * Hear every reconnect of the Soup GraphQL websocket after its first
 * connection. A subscription survives a reconnect, but nothing published
 * while the socket was down reaches it: a listener that follows a stream
 * refetches what it may have missed.
 */
export function subscribeGraphqlSoupReconnected(
  listener: () => void
): () => void {
  reconnectListeners.add(listener);
  return () => {
    reconnectListeners.delete(listener);
  };
}

function notifyReconnected(): void {
  for (const listener of reconnectListeners) {
    try {
      listener();
    } catch (error) {
      Telemetry.error(error, { 'error.source': 'graphql-soup-reconnect' });
    }
  }
}

const SOCKET_VIEWER_QUERY = print(SocketViewerDocument);

/** The account `client`'s socket is authenticated as, read over that socket. */
function querySocketViewer(
  client: GraphqlWsClient,
  signal: AbortSignal
): Promise<string | undefined> {
  if (signal.aborted) return Promise.reject(signal.reason);
  return new Promise((resolve, reject) => {
    const unsubscribe = client.subscribe<SocketViewerQuery>(
      { query: SOCKET_VIEWER_QUERY },
      {
        // Answered from the result frame, not the `complete` after it: the
        // check's timeout could otherwise land between the two and release
        // notifications from a socket that had just named another account.
        // `user` is non-null in the schema, but a throw here reaches
        // graphql-ws's message handler, which closes the socket for good
        // (4400). An unexpected shape reads as no viewer instead.
        next: (result) => resolve(result.data?.user?.id),
        error: reject,
        complete: () => resolve(undefined),
      }
    );
    signal.addEventListener(
      'abort',
      () => {
        unsubscribe();
        reject(signal.reason);
      },
      { once: true }
    );
  });
}

/** Hands live notifications to their listeners once the gate lets them through. */
function gatedNotificationPatches(
  gate: SocketIdentityGate
): (
  patch: GraphqlNotificationPatch,
  span: Pick<Span, 'error' | 'setAttr'>
) => void {
  return (patch, span) => {
    span.setAttr(
      'notification.identity_gate',
      gate.deliver((release) =>
        publishNotificationPatch(patch, release ?? span)
      )
    );
  };
}

type GraphqlSoupWebSocket = {
  client: GraphqlWsClient;
  /** Holds live notifications until the socket's account is checked. */
  notificationGate: SocketIdentityGate;
};

function createGraphqlSoupWebSocketClient(
  subscriptions: Pick<
    ReturnType<typeof createGraphqlSoupSubscriptionsLifecycle>,
    'socketConnected' | 'socketClosed'
  >,
  onState: (state: MutationQueueEnvironment['websocket']) => void = () =>
    undefined
): GraphqlSoupWebSocket {
  let connections = 0;
  const resolveWebSocketUrl = createGraphqlSoupWebSocketUrlResolver({
    dssHost,
    bearerTokenAuth: ENABLE_BEARER_TOKEN_AUTH,
    getApiToken: getMacroApiToken,
    refreshCookieAuth: fetchToken,
  });
  const liveness = createGraphqlSoupWebSocketLiveness(() => client.terminate());
  const notificationGate = createGraphqlSoupSocketIdentityGate({
    signedInUserId: sessionAccountId,
    queryViewer: (signal) => querySocketViewer(client, signal),
    terminate: () => client.terminate(),
    reportedAccount: sessionAccount,
    replacing: sessionAccountReplacing,
    hashAccount: (account) => contentHash(new TextEncoder().encode(account)),
  });
  const client = createGraphqlWsClient({
    url: async () => {
      // terminate() cannot stop an attempt still resolving its URL, and one
      // resolved across a login as another account would authenticate as the
      // previous one: resolve again with the new account's credentials. Not
      // by failing the attempt, which would add to graphql-ws's backoff.
      for (;;) {
        const switches = sessionAccountSwitches;
        const url = await resolveWebSocketUrl();
        if (switches === sessionAccountSwitches) return url;
      }
    },
    connectionParams: () =>
      Telemetry.span('graphql.websocket.connection_params', async (span) => {
        const mail = await mailCacheProfile();
        span.setAttr('mail.cache_profile', mail.profile);
        span.setAttr('mail.cache_profile_outcome', mail.outcome);
        return { mailCacheProfile: mail.profile };
      }),
    // Session cookies live in the native HTTP client's jar, which the WebView's
    // own WebSocket cannot send; the native socket forwards them.
    webSocketImpl:
      isTauri() && !ENABLE_BEARER_TOKEN_AUTH
        ? TauriWebSocketWrapper
        : undefined,
    retryAttempts: SOUP_GRAPHQL_WEBSOCKET_RETRY_ATTEMPTS,
    retryWait: waitToRetryGraphqlSoupWebSocket,
    on: {
      connecting: () => onState('connecting'),
      closed: () => {
        liveness.closed();
        notificationGate.closed();
        onState('disconnected');
        subscriptions.socketClosed();
      },
      pong: liveness.pong,
      connected: (socket) => {
        liveness.connected(socket);
        notificationGate.connected();
        onState('connected');
        subscriptions.socketConnected();
        connections += 1;
        if (connections === 1) return;
        notifyReconnected();
      },
    },
    shouldRetry: shouldRetryGraphqlSoupWebSocket,
  });
  const websocket = { client, notificationGate };
  liveWebsockets.add(websocket);
  return websocket;
}

function disposeGraphqlSoupWebSocket(websocket: GraphqlSoupWebSocket): void {
  if (!liveWebsockets.delete(websocket)) return;
  websocket.notificationGate.dispose();
  fireAndForget(websocket.client.dispose(), 'graphql-soup-client');
}

/**
 * Closes this tab's Soup websockets and stops them reconnecting, leaving the
 * clients and their cache in place. Signing out calls it before telling the
 * server: a reconnect refreshes the session's cookies, and one landing after
 * the sign-out would write the signed-out account's back.
 */
export function closeGraphqlSoupWebSockets(): void {
  for (const websocket of [...liveWebsockets])
    disposeGraphqlSoupWebSocket(websocket);
}

let uncachedRealtimeClient: Client | undefined;
let uncachedRealtimeCleanup: (() => void) | undefined;

function disposeUncachedRealtimeClient(): void {
  uncachedRealtimeCleanup?.();
  uncachedRealtimeCleanup = undefined;
  uncachedRealtimeClient = undefined;
}

function getUncachedRealtimeClient(): Client {
  if (uncachedRealtimeClient) return uncachedRealtimeClient;
  const lifetime = new AbortController();

  const subscriptionsLifecycle = createGraphqlSoupSubscriptionsLifecycle({
    suspendOnPagehide: !isTauri(),
  });
  const websocket = createGraphqlSoupWebSocketClient(subscriptionsLifecycle);
  const client = createClient({
    url: `${dssHost}/items/soup/graphql`,
    preferGetMethod: false,
    exchanges: [
      createCacheSessionExchange(lifetime.signal),
      captureTraceParentExchange,
      networkRevalidationExchange(),
      notificationReceiptExchange(
        gatedNotificationPatches(websocket.notificationGate)
      ),
      channelMembershipReceiptExchange(),
      sessionSubscriptionExchange(
        websocket.client,
        stripGraphqlSoupClientDirectives
      ),
      emailMailboxEffectsExchange,
      traceParentExchange,
      driveFoldersNetworkExchange,
      fetchExchange,
    ],
    fetch: dssGraphqlFetch,
  });
  uncachedRealtimeClient = client;
  fireAndForget(
    initializeCrmCacheOwner().then(() => {
      if (uncachedRealtimeClient === client)
        subscriptionsLifecycle.replace(client);
    }),
    'graphql-cache-subscriptions'
  );
  uncachedRealtimeCleanup = () => {
    subscriptionsLifecycle.dispose();
    lifetime.abort();
    disposeGraphqlSoupWebSocket(websocket);
  };
  return client;
}

let cacheInitializationFailed = false;
const cacheRecovery = createCacheRecovery(
  () =>
    Telemetry.span('graphql.cache_recovery', async (span) => {
      span.setAttr('cache.recovery_attempt', cacheRecovery.attempts());
      try {
        await restartCache(span);
      } catch (error) {
        // Telemetry.span only ends the span; without this a failed restart
        // reads as a successful one. The error's message stays local: engine
        // and storage failures can carry text that must not be exported.
        const code = recoveryErrorCode(error);
        span.setAttr('cache.error_code', code);
        setUnavailableReason(span, error);
        span.error(new Error(`cache recovery failed: ${code}`));
        throw error;
      }
    }),
  {
    onRelapse: recordCacheRecoveryRelapse,
    onStopped: (reason, relapses, error) => {
      recordCacheRecoveryStopped(reason, relapses, error);
      // A host kept through an outage has no restart left that would hand its
      // channel writes to the queue.
      if (cachedCacheHost) existingChannelWrites(cachedCacheHost)?.retire();
    },
    onOffPastLimit: recordCacheOffPastLimit,
  }
);

/** Records why the cache failed closed, when that is what stopped it. */
function setUnavailableReason(span: Span, error: unknown): void {
  const reason = unavailableReasonOf(error);
  if (reason !== undefined) span.setAttr('cache.unavailable_reason', reason);
}

/** Classifies a recovery failure for telemetry, naming a superseded build. */
function recoveryErrorCode(error: unknown): string {
  return isCacheSupersededError(error)
    ? 'superseded'
    : classifyCacheError(error);
}

/** Records a restarted cache failing again before it stayed up: the restart
 * looked successful, but the host it opened did not last. */
function recordCacheRecoveryRelapse(relapses: number, error: unknown): void {
  const span = Telemetry.span('graphql.cache_recovery_relapse');
  span.setAttr('cache.recovery_relapses', relapses);
  span.setAttr('cache.error_code', recoveryErrorCode(error));
  setUnavailableReason(span, error);
  span.end();
}

/** Records that this page stopped restarting its cache until reload. */
function recordCacheRecoveryStopped(
  reason: CacheRecoveryStopReason,
  relapses: number,
  error: unknown
): void {
  const span = Telemetry.span('graphql.cache_recovery_stopped');
  span.setAttr('cache.recovery_stop_reason', reason);
  span.setAttr('cache.recovery_relapses', relapses);
  span.setAttr('cache.error_code', recoveryErrorCode(error));
  setUnavailableReason(span, error);
  span.end();
}

/** Records that this page has run without its cache for a long time. */
function recordCacheOffPastLimit(attempts: number, error: unknown): void {
  const span = Telemetry.span('graphql.cache_off_past_limit');
  span.setAttr('cache.recovery_attempts', attempts);
  span.setAttr('cache.error_code', recoveryErrorCode(error));
  setUnavailableReason(span, error);
  span.end();
}

/** Disabled for good: retired, or without storage. */
const isCacheHostGone = (host: CacheHost): boolean =>
  host.disabled === true && !host.paused;

/** Reopens the cache and proves its queue readable; throws when it cannot. */
async function restartCache(span: Span): Promise<void> {
  const session = cacheSessionGeneration;
  // A host whose read was refused mid-handoff is still running; prove it
  // readable now instead of stacking another registration on it.
  if (!cachedCacheHost || isCacheHostGone(cachedCacheHost)) {
    cachedClient = undefined;
    getGraphqlSoupClient();
  }
  const host = cachedCacheHost;
  if (!host || isCacheHostGone(host)) throw new CacheNotRestartedError();
  await host.currentRevision();
  span.event('engine_ready');
  // Opening the engine is insufficient: inspect the preserved queue before
  // making draft writes available again.
  await host.inspectMutations?.();
  span.event('queue_readable');
  if (
    session !== cacheSessionGeneration ||
    host !== cachedCacheHost ||
    host.disabled
  )
    throw new CacheRecoverySupersededError();
  cacheInitializationFailed = false;
  setCacheAvailability((version) => version + 1);
  // A host kept through an outage: its channels catch up, and the writes made
  // meanwhile go to its queue.
  existingChannelSyncRuntime(host)?.resumed();
  existingChannelWrites(host)?.resumed();
}
let cacheSessionGeneration = 0;

export const graphqlCacheRecoveryState = cacheRecovery.state;
export const retryGraphqlCacheInitialization = cacheRecovery.retry;
// Changes when the session abandons its cache so reactive readers of the
// availability getters below (query options, effects) move to network paths.
const [cacheAvailability, setCacheAvailability] = createSignal(0);
// Signed-out pages (auth routes, shared links, an expired session) can neither
// authenticate the live-updates websocket nor own a draft queue, so they only
// get the plain network client.
const [sessionActive, setSessionActive] = createSignal(hasLoginCookie());

/**
 * Whether this tab's signed-in session still runs. A sign-out clears the
 * login cookie before it wipes the cache and ends the session, so this turns
 * false before either; it is reactive on the session ending.
 */
export function graphqlSoupSessionActive(): boolean {
  return sessionActive() && hasLoginCookie();
}

// The signed-in account, which the websocket's identity check compares with
// the account the socket is authenticated as. A plain value, not a signal: the
// checks that wait for it can start inside an effect, and a reactive wait
// would be disposed when that effect runs again.
let sessionAccount: string | undefined;
// Identity checks waiting for the app to read who signed in.
const sessionAccountWaiters = new Set<(accountId: string) => void>();
// A login is replacing the session: the account was taken away, not unread.
let sessionAccountReplacing = false;
// The last account the session reported, kept through a login's pending
// window, so a login as another account is told apart from a cold start.
let lastSessionAccount: string | undefined;
// Counts logins as another account. A websocket URL resolved across one may
// carry the previous account's token.
let sessionAccountSwitches = 0;
// This tab's live websockets, whose identity gates hear account changes.
const liveWebsockets = new Set<GraphqlSoupWebSocket>();

/**
 * Records the signed-in account's Macro user id, once the app has read it.
 * The websockets are keyed on it, like the connection gateway's: a login as
 * another account, which can replace a session without a sign-out, closes
 * them so they reopen with the new account's cookies. A new account under an
 * open websocket also has that socket checked again, as does a socket
 * checked before the account was known.
 */
export function setGraphqlSoupSessionAccount(
  accountId: string | undefined
): void {
  // Set first: a check started here reads the new account at once.
  if (accountId === undefined && sessionAccount !== undefined)
    sessionAccountReplacing = true;
  if (accountId !== undefined) sessionAccountReplacing = false;
  sessionAccount = accountId;
  if (accountId) {
    for (const wake of [...sessionAccountWaiters]) wake(accountId);
  }
  const switched =
    accountId !== undefined &&
    lastSessionAccount !== undefined &&
    accountId !== lastSessionAccount;
  if (accountId !== undefined) lastSessionAccount = accountId;
  if (switched) {
    sessionAccountSwitches += 1;
    wakeGraphqlSoupWebSocketRetries();
  }
  for (const websocket of liveWebsockets) {
    // Before the gate hears of it, so it checks the reopened socket rather
    // than the one being closed.
    if (switched) websocket.client.terminate();
    websocket.notificationGate.accountChanged(accountId);
  }
}

/** The signed-in account, waiting for the app to read it if it hasn't yet. */
function sessionAccountId(signal: AbortSignal): Promise<string> {
  if (signal.aborted) return Promise.reject(signal.reason);
  if (sessionAccount) return Promise.resolve(sessionAccount);
  return new Promise((resolve, reject) => {
    const stop = () => {
      sessionAccountWaiters.delete(wake);
      reject(signal.reason);
    };
    const wake = (accountId: string) => {
      sessionAccountWaiters.delete(wake);
      signal.removeEventListener('abort', stop);
      resolve(accountId);
    };
    sessionAccountWaiters.add(wake);
    signal.addEventListener('abort', stop, { once: true });
  });
}

/**
 * Records whether this tab has a signed-in session. Ending one disposes the
 * cached and realtime clients, so their websocket and queue runner stop.
 */
export function setGraphqlSoupSessionActive(active: boolean): void {
  if (untrack(sessionActive) === active) return;
  if (!active) {
    // Flip first, or a reactive reader woken by the teardown rebuilds the client.
    setSessionActive(false);
    sessionAccount = undefined;
    lastSessionAccount = undefined;
    sessionAccountReplacing = false;
    disposeSessionClients();
    return;
  }
  // Build before readers wake: getGraphqlCacheHost() only reports an existing
  // host, so a reader that ran while signed out would otherwise stay uncached.
  batch(() => {
    setSessionActive(true);
    untrack(getGraphqlSoupClient);
    setCacheAvailability((version) => version + 1);
  });
}

function disposeSessionClients(): void {
  cacheSessionGeneration += 1;
  presenceRequests.reset();
  cacheRecovery.reset();
  cacheInitializationFailed = false;
  const cleanup = cachedCacheCleanup;
  cachedCacheCleanup = undefined;
  cachedCacheHost = undefined;
  installCrmCacheHost(undefined);
  cachedClient = undefined;
  browserCacheClientActivated = false;
  disposeUncachedRealtimeClient();
  try {
    cleanup?.();
  } catch {
    // Teardown failures cannot keep a signed-out tab on the cached client.
  }
  setCacheAvailability((version) => version + 1);
}

/**
 * Whether the normalized cache is active for soup GraphQL queries.
 * Browser: wasm engine in a worker. Tauri: native engine in the host
 * process (graphql_cache_plugin).
 */
export function graphqlCacheEnabled(): boolean {
  cacheAvailability();
  if (!sessionActive()) return false;
  if (cacheInitializationFailed) return false;
  if (!isTauri() && browserCacheClientActivated) return true;
  return getBrowserTursoCacheRolloutDecision().enabled;
}

let cachedClient: Client | undefined;
const channelPushReceivers = new WeakMap<Client, () => boolean>();
let cachedCacheHost: CacheHost | undefined;
let cachedCacheCleanup: (() => void) | undefined;
let browserCacheClientActivated = false;
let externalMutationVersion = 0;

/** Fence stale GraphQL responses after a confirmed write through another transport. */
export function acknowledgeGraphqlRestWrite(host: object): void {
  if (host === cachedCacheHost && !isCacheHostGone(cachedCacheHost))
    externalMutationVersion += 1;
}

/** An unavailable queue may still hold older writes; never bypass its ordering. */
export function graphqlDraftQueueBlocked(): boolean {
  cacheAvailability();
  return (
    cacheInitializationFailed ||
    !!(cachedCacheHost && (cachedCacheHost.disabled || !graphqlCacheEnabled()))
  );
}

export function assertEmailDraftQueueAvailable(): void {
  if (graphqlDraftQueueBlocked()) {
    throw new Error(
      'Draft sync is unavailable while queued changes are preserved. Retry draft synchronization to resume the queue. If recovery requires an update, update Macro before saving or discarding.'
    );
  }
}

/** Fail-closed reasons this page already logged. */
const loggedUnavailableReasons = new Set<string>();

/** Why the cache failed closed, from the coordinator, or `unknown`. */
const unavailableReasonOf = (error: unknown): string | undefined =>
  error instanceof CacheUnavailableError
    ? (error.unavailableReason ?? 'unknown')
    : undefined;

/**
 * Logs once per page and reason that the cache failed closed. The page then
 * runs on the network, which is quiet by design, so without this a tab that
 * stays uncached leaves no trace of why. Only the reason's fixed code leaves,
 * and, as for every cache metric, no user id: the log is written inside an
 * anonymous span.
 */
function logCacheUnavailable(error: Error, backend: string): void {
  const reason = unavailableReasonOf(error) ?? 'unknown';
  if (loggedUnavailableReasons.has(reason)) return;
  loggedUnavailableReasons.add(reason);
  try {
    const attributes = {
      'error.source': 'graphql-cache',
      'cache.backend': backend,
      'cache.phase':
        error instanceof CacheUnavailableError ? error.phase : 'initialization',
      'cache.error_code':
        cacheResponseErrorCode(error) ?? classifyCacheError(error),
      'cache.unavailable_reason': reason,
    };
    const span = Telemetry.anonymousSpan('graphql.cache_failed_closed');
    try {
      for (const [key, value] of Object.entries(attributes))
        span.setAttr(key, value);
      span.run(() => Telemetry.warn('graphql cache failed closed', attributes));
    } finally {
      span.end();
    }
  } catch {
    // Observability must not prevent the network fallback.
  }
}

function fallbackAfterInitializationFailure(error: unknown): void {
  const cleanup = cachedCacheCleanup;
  cachedCacheCleanup = undefined;
  cachedCacheHost = undefined;
  installCrmCacheHost(undefined);
  cacheInitializationFailed = true;
  cachedClient = getUncachedRealtimeClient();
  browserCacheClientActivated = false;
  try {
    cleanup?.();
  } catch {
    // Initialization-failure cleanup cannot alter GraphQL transport fallback.
  }
  cacheRecovery.failed(error);
  setCacheAvailability((version) => version + 1);
}

/**
 * Reports the queued mutations a local sign-out deletes. Start it before the
 * cache wipe; it never delays or fails the wipe.
 */
export async function recordGraphqlMutationQueueCleared(
  cause: MutationQueueClearCause
): Promise<void> {
  const host = cachedCacheHost;
  if (!host?.inspectMutations || host.disabled) return;
  try {
    const queue = await raceTimeout(
      host.inspectMutations(),
      QUEUE_CLEAR_INSPECTION_TIMEOUT_MS
    );
    if (queue) reportMutationQueueCleared(queue, cause);
  } catch {
    // A rejected entry makes sign-out rotate the cache scope.
  }
}

/** Returns the persistent normalized-cache host after client initialization. */
export function getGraphqlCacheHost(): CacheHost | undefined {
  cacheAvailability();
  return cachedCacheHost?.disabled ? undefined : cachedCacheHost;
}

/**
 * The session's cache host, also while its database is away (`paused`) or is
 * being proven readable again; undefined once the host is gone or the page
 * stopped trying to prove it.
 */
export function getKeptGraphqlCacheHost(): CacheHost | undefined {
  cacheAvailability();
  if (!sessionActive()) return undefined;
  if (!cachedCacheHost) return undefined;
  if (isCacheHostGone(cachedCacheHost)) return undefined;
  if (cacheRecovery.state() === 'recovery-required') return undefined;
  return cachedCacheHost;
}

/** Establish the local response generation without gating app startup. */
export async function initializeGraphqlSoupCache(): Promise<void> {
  await Telemetry.span('graphql.cache_startup', async (span) => {
    getGraphqlSoupClient();
    const host = cachedCacheHost;
    // Root never awaits this local handshake. Keep the host's phase deadlines:
    // an outer timer could interrupt valid asset retries or lose its proof that
    // storage stayed untouched, permanently blocking the preserved draft queue.
    const result = await initializeCrmCacheOwner().then(
      () => ({ ready: true as const }),
      (error: unknown) => ({ ready: false as const, error })
    );
    if (result.ready) return;
    const error = result.error;
    span.setAttr('cache.fallback', true);
    span.error(error);
    // A paused host stays, and is initialized when it serves again.
    if (host && cachedCacheHost === host && !isCacheOutageError(error)) {
      fallbackAfterInitializationFailure(error);
    }
    // Fallback detaches the failed owner; memory initialization cannot do I/O.
    await initializeCrmCacheOwner();
  });
}

/** Cache writes reach readers of the normalized cache only while it runs. */
export const hasGraphqlCacheHost = (): boolean =>
  graphqlCacheEnabled() && getGraphqlCacheHost() !== undefined;

/** Whether this client's channel list can consume changes through the browser cache. */
export function channelListPushesAvailable(client: Client): boolean {
  return channelPushReceivers.get(client)?.() ?? false;
}

/**
 * Resolves the urql client, lazily assembling the cached client on first
 * use. The cache scope is an anonymous client uuid — no identity lookup is
 * needed (or wanted) here: user↔cache consistency is enforced inside the
 * engine by the identity witness on `QueryRoot.user.id` (a response for a
 * different user wipes and rebinds the cache). See @graphql-cache/scope.
 * Failures fall back to uncached reads. Draft mutations remain blocked until
 * recovery has reopened and inspected the preserved queue.
 */
export function getGraphqlSoupClient(): Client {
  if (!sessionActive()) return graphqlSoupClient;
  const native = isTauri();
  // Only the browser Turso client is session-latched, so a later emergency
  // kill applies on the next navigation rather than mid-page. A browser with
  // no stored PostHog flags (first visit, cleared site data) decides before
  // `/flags` answers, so it sees the kill switch only from its next load.
  if (!native && browserCacheClientActivated && cachedClient)
    return cachedClient;
  const rollout = getBrowserTursoCacheRolloutDecision();
  if (!rollout.enabled) return getUncachedRealtimeClient();
  if (cachedClient) return cachedClient;
  disposeUncachedRealtimeClient();
  cachedClient = (() => {
    const cacheErrorThrottle = createCacheErrorThrottle();
    const reportCacheError = (
      error: unknown,
      phase: 'initialization' | 'operation',
      operationKind?: Operation['kind']
    ) => {
      try {
        // Navigation cancels outstanding work. Only that expected
        // cancellation is quiet; uncertain transport failures and unexpected
        // disposal must still report.
        if (
          isCacheNavigationCancellation(error) ||
          isOwnerLockUnavailableError(error)
        )
          return;
        // One owner loss rejects every queued operation at once.
        const throttled =
          phase === 'operation'
            ? cacheErrorThrottle.admit(error, operationKind)
            : { report: true, suppressed: 0 };
        if (!throttled.report) return;
        // Caught cache failures never reach window.unhandledrejection. Report
        // them through the Datadog-bound exporter without query/variable data.
        Telemetry.error(error, {
          'error.source': 'graphql-cache',
          'cache.backend': native ? 'native' : 'turso-wasm-opfs',
          'cache.phase': phase,
          // The response code, when the cache gave one, tells an uncertain
          // admitted enqueue from a plain rejection with the same message.
          'cache.error_code':
            cacheResponseErrorCode(error) ?? classifyCacheError(error),
          ...(operationKind ? { 'cache.operation_kind': operationKind } : {}),
          ...(throttled.suppressed > 0
            ? { 'cache.suppressed_count': throttled.suppressed }
            : {}),
        });
      } catch {
        // Observability must not prevent network fallback or cache cleanup.
      }
    };
    let host: CacheHost | undefined;
    let websocket: GraphqlSoupWebSocket | undefined;
    let unregisterHost: () => void = () => undefined;
    const subscriptionsLifecycle = createGraphqlSoupSubscriptionsLifecycle({
      suspendOnPagehide: !native,
      // Called from a timer, once `refetchQueries` below is bound. Offline,
      // the socket drops and its next reconnect asks again, under the
      // lifecycle's close and visibility guards.
      onUpdatesMissed: () => {
        if (navigator.onLine !== false) refetchQueries();
      },
    });
    setCacheUpdates(subscriptionsLifecycle);
    const lifetime = new AbortController();
    /** Whether the host still served this page's client once they could start. */
    const startSubscriptions = async (target: CacheHost): Promise<boolean> => {
      const retired = () =>
        !cachedClient || cachedCacheHost !== target || isCacheHostGone(target);
      try {
        await initializeCrmCacheOwner();
      } catch (error) {
        // Signing out, or a page leaving, retires the host while its owner
        // read is pending, and that read rejects: nothing is left to start.
        // The same rejection from a host that still serves is a failure.
        if (
          retired() &&
          (error instanceof CacheHostDisposedError ||
            isCacheNavigationCancellation(error))
        )
          return false;
        throw error;
      }
      if (retired()) return false;
      subscriptionsLifecycle.replace(cachedClient, target);
      return !target.disabled;
    };
    let refetchQueries = () => {};
    /** Offline, they are fetched once there is a network to ask. */
    const refetchMissed = () => {
      if (navigator.onLine === false)
        addEventListener('online', refetchMissed, {
          once: true,
          signal: lifetime.signal,
        });
      else refetchQueries();
    };
    const resume = async (target: CacheHost): Promise<void> => {
      if (!(await startSubscriptions(target))) return;
      // Soup updates were off meanwhile, as while a socket is down, and a
      // query mounted before that shows, and holds cached, what came before.
      subscriptionsLifecycle.connected();
      refetchMissed();
      try {
        await cacheRecovery.available();
      } finally {
        // A listener may ask whether the cache is there: tell it afterwards.
        if (cachedCacheHost === target && !target.disabled) notifyReconnected();
      }
    };
    const cleanup = () => {
      unregisterHost();
      // Unsubscribing emits urql teardown operations; keep the cache host
      // available until those best-effort registration removals are issued.
      subscriptionsLifecycle.dispose();
      if (host) {
        existingChannelSyncRuntime(host)?.dispose();
        existingChannelWrites(host)?.retire();
      }
      if (untrack(cacheUpdates) === subscriptionsLifecycle)
        setCacheUpdates(undefined);
      lifetime.abort();
      // Retires the host: operations still running on this client, and any
      // caller that captured the host, fall back to the network from here.
      host?.dispose();
      if (websocket) disposeGraphqlSoupWebSocket(websocket);
    };
    /** The client, its socket and its queue stay: the host serves again. */
    const onUnavailable = (error: Error) => {
      if (!host || cachedCacheHost !== host) return;
      markChannelCachePaused(host);
      installCrmCacheHost(host);
      cacheInitializationFailed = true;
      cacheRecovery.failed(error);
      logCacheUnavailable(error, 'turso-wasm-opfs');
      console.info(
        `[graphql-cache] ${error.message}; using the network until it can be opened`
      );
      if (cachedClient) subscriptionsLifecycle.replace(cachedClient, host);
      setCacheAvailability((version) => version + 1);
    };
    const onAvailable = () => {
      const target = host;
      if (!target || cachedCacheHost !== target) return;
      installCrmCacheHost(target);
      // Lists the network answered meanwhile were not written to the cache,
      // and what changed was not heard: none may take its cached page.
      forgetSoupNetworkAnswers();
      fireAndForget(resume(target), 'graphql-cache-recovery');
    };
    const onInitializationError = (error: Error) => {
      if (!host || cachedCacheHost !== host) return;
      if (isCacheSupersededError(error)) {
        fallbackAfterInitializationFailure(error);
        logCacheUnavailable(error, native ? 'native' : 'turso-wasm-opfs');
        console.info(
          `[graphql-cache] ${error.message}; using the network until reload`
        );
        return;
      }
      const wasReady = cacheRecovery.state() === 'ready';
      reportCacheError(error, 'initialization');
      fallbackAfterInitializationFailure(error);
      if (error instanceof NativeCacheUpgradeRequiredError) {
        requireNativeUpdate(error.message);
      } else if (wasReady && !(error instanceof CoordinatorRestartedError)) {
        // A failed cache retries by itself: a toast per attempt would ask for
        // nothing, and a restarting coordinator mostly comes back at once.
        toast.failure('Local cache unavailable', {
          subtext:
            cacheRecovery.state() === 'unavailable'
              ? 'Drafts remain on this device. Reconnect or retry draft synchronization.'
              : 'Queued changes are preserved. Update or reload Macro to recover local storage.',
        });
      }
      console.warn(
        'graphql cache async init failed; using uncached client',
        error
      );
    };
    try {
      const scope = getOrCreateCacheScope();
      // Cleanup recovery is bound to this exact backend/scope, independent of
      // user-info boot. It never creates a client or starts its mutation queue.
      const createHost = (reportInitialization: boolean) =>
        createRetirableCacheHost(
          native
            ? createTauriCacheHost({
                scope,
                onInitializationError: reportInitialization
                  ? onInitializationError
                  : undefined,
              })
            : createWorkerCacheHost({
                scope,
                onInitializationError: reportInitialization
                  ? onInitializationError
                  : undefined,
                rolloutCohort: rollout.cohort,
                // A newer deploy took the local cache over: move to it.
                onSuperseded: reportInitialization
                  ? () => reloadForSupersededCache()
                  : undefined,
                onUnavailable: reportInitialization ? onUnavailable : undefined,
                onAvailable: reportInitialization ? onAvailable : undefined,
              })
        );
      host = createHost(true);
      let websocketState: MutationQueueEnvironment['websocket'] = 'none';
      let socketConnection: object | undefined;
      const cachedWebsocket = createGraphqlSoupWebSocketClient(
        subscriptionsLifecycle,
        (state) => {
          websocketState = state;
          socketConnection = state === 'connected' ? {} : undefined;
        }
      );
      // Assigned at once so cleanup reaches its gate whatever throws below.
      websocket = cachedWebsocket;
      captureCachedSoupConnection = () => {
        const connection = socketConnection;
        const subscription = subscriptionsLifecycle.soupSubscription();
        // Updates must already reach the cache when the write starts and
        // keep reaching it: a subscription the server may not have
        // registered yet, or one whose update the cache failed to take,
        // can miss the write's push.
        const liveSince = subscriptionsLifecycle.updatesLiveSince();
        if (
          !connection ||
          !subscription ||
          liveSince === undefined ||
          liveSince > Date.now() ||
          lifetime.signal.aborted
        )
          return undefined;
        return () =>
          !lifetime.signal.aborted &&
          socketConnection === connection &&
          subscriptionsLifecycle.soupSubscription() === subscription &&
          subscriptionsLifecycle.updatesLiveSince() === liveSince;
      };
      const mutationQueueTelemetry = createMutationQueueTelemetry({
        environment: () => ({
          authenticated: untrack(sessionActive),
          online: navigator.onLine,
          websocket: websocketState,
        }),
      });
      const client = createClient({
        url: `${dssHost}/items/soup/graphql`,
        // See graphqlSoupClient: GET serves GraphiQL on this path.
        preferGetMethod: false,
        exchanges: [
          createCacheSessionExchange(lifetime.signal),
          captureTraceParentExchange,
          optimisticResolversExchange(soupOptimisticResolvers),
          networkRevalidationExchange(() => host?.disabled === true),
          normalizedCacheExchange(host, {
            signal: lifetime.signal,
            ...localDraftQueueLifecycle(host, async (draft) => {
              // Loaded on use: the draft queue sends through this module.
              const { finishInterruptedDraftDiscard } = await import(
                '@queries/email/draft-queue'
              );
              await finishInterruptedDraftDiscard(draft);
            }),
            externalMutationVersion: () => externalMutationVersion,
            deletedRecordKeys: emailCacheDeletionKeys,
            onCacheError: (error, operation) => {
              // Initialization failure already reports before retiring the host;
              // rejected in-flight operations must not report it again.
              if (!host || cachedCacheHost !== host) return;
              reportCacheError(error, 'operation', operation.kind);
            },
            entityResolvers: {
              GraphqlUser: {
                emailThread: entityFromArgument('GraphqlSoupEmailThread', [
                  'input',
                  'threadId',
                ]),
                visibleInitiative: entityFromArgument('GraphqlSoupInitiative', [
                  'initiativeId',
                ]),
              },
            },
            // Session identity witness: the viewer id present on every soup
            // response. A response for a different user silently wipes and
            // rebinds the cache (see @graphql-cache/scope).
            extractIdentity: (data) =>
              (data as Partial<SoupQuery | GroupSoupQuery> | undefined)?.user
                ?.id,
            // Preserve optimistic intent only while transport failures retry.
            shouldRetryMutation: shouldRetryGraphqlMutation,
            mutationQueueTelemetry,
            // Undefined where the browser has no Web Locks.
            mutationQueueLocks: navigator.locks,
            delegateRevalidation: (client, query, trace, mutation) =>
              emailTrashRereadLeftToRestore(mutation) ||
              delegateChannelNotificationRefresh(client, query, trace),
            externalWriteTypes: resolveSoupExternalWriteTypes,
            // Signals and AI usage write no cache record: their readers are
            // refetches and the usage summary's own query.
            isUncachedSubscription: (operation) =>
              isActivityUpdatesSubscription(operation) ||
              isAiUsageUpdatesSubscription(operation),
            onUpdatesMissed: (refetch) => {
              refetchQueries = refetch;
              return () => {
                refetchQueries = () => {};
              };
            },
          }),
          createEmailRestoreDeletionExchange(),
          ...(native ? [] : [channelListWitnessExchange]),
          notificationReceiptExchange(
            gatedNotificationPatches(cachedWebsocket.notificationGate)
          ),
          channelMembershipReceiptExchange(),
          sessionSubscriptionExchange(
            cachedWebsocket.client,
            stripGraphqlSoupClientDirectives
          ),
          createEmailMailboxEffectsExchange(host, refetchMissed),
          traceParentExchange,
          driveFoldersNetworkExchange,
          fetchExchange,
        ],
        fetch: (input, init) => dssGraphqlFetch(input, init, host),
      });
      // Publish both resources before observing the owner's baseline.
      if (!native)
        channelPushReceivers.set(
          client,
          () =>
            websocketState === 'connected' &&
            subscriptionsLifecycle.receivesSoupUpdates()
        );
      cachedClient = client;
      cachedCacheHost = host;
      // A replacement stays blocked until its persisted queue is readable.
      if (cacheRecovery.state() !== 'recovering')
        cacheInitializationFailed = false;
      unregisterHost = registerCacheHost(
        host,
        (error) => (canReopenCache(error) ? createHost(false) : undefined),
        native ? undefined : LOGOUT_CLEAR_TIMEOUT_MS
      );
      cachedCacheCleanup = cleanup;
      browserCacheClientActivated = !native;
      installCrmCacheHost(host);
      fireAndForget(startSubscriptions(host), 'graphql-cache-subscriptions');
      return client;
    } catch (error) {
      reportCacheError(error, 'initialization');
      cleanup();
      cachedCacheHost = undefined;
      installCrmCacheHost(undefined);
      cachedCacheCleanup = undefined;
      cacheInitializationFailed = true;
      cacheRecovery.failed(error);
      setCacheAvailability((version) => version + 1);
      console.warn('graphql cache init failed; using uncached client', error);
      return getUncachedRealtimeClient();
    }
  })();
  return cachedClient;
}

/** Returns the cache host backing the GraphQL Soup client, or
 * undefined while that host is retired or unusable. */
export function getGraphqlSoupCacheHost(): CacheHost | undefined {
  if (!graphqlCacheEnabled()) return undefined;
  getGraphqlSoupClient();
  return getGraphqlCacheHost();
}

/** Shared entity GraphQL client used by both Soup queries and mutations. */
export const getEntityGraphqlClient = getGraphqlSoupClient;

// Existing task query callers still import this shared property projection here.
export { mapGraphqlProperties } from '@queries/soup/graphql/record-fields';

export type GraphqlSoupInput = SoupInput;
export type GraphqlSoupInitialInput = SoupInitialInput;

export type GraphqlSoupItem =
  | SoupQuery['user']['soup']['items'][number]
  | (MailFolderSoupQuery['user']['soup']['items'][number] & {
      notifications?: never;
    })
  | (ChannelListItemFieldsFragment & { notifications?: never })
  | (SoupItemPreviewFieldsFragment & { notifications?: never });
