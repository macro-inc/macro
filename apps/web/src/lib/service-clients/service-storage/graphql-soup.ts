import { readEntityAppearance } from '@app/features/entity-appearance/core/appearance';
import {
  captureTraceParentExchange,
  traceParentExchange,
} from '@app/lib/urql-solid/trace-parent-exchange';
import { toast } from '@core/component/Toast/Toast';
import { ENABLE_BEARER_TOKEN_AUTH } from '@core/constant/featureFlags';
import { SERVER_HOSTS } from '@core/constant/servers';
import { requireNativeUpdate } from '@core/mobile/nativeUpdateRequired';
import { firstOrAborted } from '@core/util/abort-signal';
import { hasLoginCookie } from '@core/util/cookies';
import { fetchToken } from '@core/util/fetchWithToken';
import { fireAndForget } from '@core/util/fireAndForget';
import { isTauri } from '@core/util/platform';
import { platformFetch } from '@core/util/platformFetch';
import { reloadForSupersededCache } from '@core/util/reloadForNewerBuild';
import { timeResponseBody } from '@core/util/responseBodyTiming';
import { ThrownResultError } from '@core/util/result';
import {
  createMutationQueueTelemetry,
  type MutationQueueClearCause,
  type MutationQueueEnvironment,
  reportMutationQueueCleared,
} from '@graphql-cache/exchange/mutation-queue-telemetry';
import { networkRevalidationExchange } from '@graphql-cache/exchange/network-revalidation-exchange';
import {
  HYDRATE_ONLY_CONTEXT_KEY,
  normalizedCacheExchange,
} from '@graphql-cache/exchange/normalized-cache-exchange';
import { optimisticResolversExchange } from '@graphql-cache/exchange/optimistic-resolvers';
import {
  cacheSessionExchange,
  createCacheSessionExchange,
  sessionSubscriptionExchange,
} from '@graphql-cache/exchange/session-exchange';
import { CacheNavigationError } from '@graphql-cache/host/navigation-error';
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
  isAdmittedEnqueueUncertainError,
  isCacheOutageError,
  isCacheSupersededError,
  isOwnerLockUnavailableError,
} from '@graphql-cache/protocol';
import { getBrowserTursoCacheRolloutDecision } from '@graphql-cache/rollout';
import { getOrCreateCacheScope } from '@graphql-cache/scope';
import { classifyCacheError } from '@graphql-cache/telemetry';
import { TauriWebSocketWrapper } from '@macro-inc/collaboration/websocket/platform/tauri-websocket';
import { type Span, Telemetry } from '@macro-inc/observability';
import { notificationStateFromGraphql } from '@notifications/notification-state';
import { localDraftQueueLifecycle } from '@queries/email/local-drafts';
import { getMacroApiToken } from '@service-auth/fetch';
import type { ApiUserNotification } from '@service-notification/generated/schemas/apiUserNotification';
import type { ChannelType } from '@service-notification/generated/schemas/channelType';
import type { ExternalChatProvider } from '@service-notification/generated/schemas/externalChatProvider';
import type { GithubPrCheckRunState } from '@service-notification/generated/schemas/githubPrCheckRunState';
import type { GithubPrCommentKind } from '@service-notification/generated/schemas/githubPrCommentKind';
import type { GithubPrEventAction } from '@service-notification/generated/schemas/githubPrEventAction';
import type { GithubPrEventStatus } from '@service-notification/generated/schemas/githubPrEventStatus';
import type { GithubPrMentionLocation } from '@service-notification/generated/schemas/githubPrMentionLocation';
import type { GithubPrReviewState } from '@service-notification/generated/schemas/githubPrReviewState';
import type { NotifEvent } from '@service-notification/generated/schemas/notifEvent';
import type { NotificationDocumentSubType } from '@service-notification/generated/schemas/notificationDocumentSubType';
import { raceTimeout } from '@solid-primitives/promise';
import {
  type AnyVariables,
  type Client,
  createClient,
  type DocumentInput,
  fetchExchange,
  type Operation,
  type RequestPolicy,
} from '@urql/core';
import {
  type DocumentNode,
  getOperationAST,
  parse,
  print,
  visit,
} from 'graphql';
import {
  createClient as createGraphqlWsClient,
  type Client as GraphqlWsClient,
} from 'graphql-ws';
import { batch, createSignal, untrack } from 'solid-js';
import { match } from 'ts-pattern';
import { filter, pipe } from 'wonka';
import { delegateChannelNotificationRefresh } from '../../queries/channel/notification-refresh';
import { soupOptimisticResolvers } from '../../queries/optimistic-resolvers';
import { resolveCrmExternalWriteTypes } from '../../queries/soup/graphql/external-write-scope';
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
import { emailThreadSortTs } from './email-thread-sort';
import type { SoupApiItem } from './generated/schemas/soupApiItem';
import type { SoupCalendarEventSoupPropertiesField } from './generated/schemas/soupCalendarEventSoupPropertiesField';
import type { SoupCalendarEventTime } from './generated/schemas/soupCalendarEventTime';
import type { SoupPage } from './generated/schemas/soupPage';
import type { SoupProperty } from './generated/schemas/soupProperty';
import {
  type ChannelListItemFieldsFragment,
  type ChannelListNotificationFieldsFragment,
  type GraphqlEmailView,
  type GraphqlNotificationChannelType,
  type GroupedSoupInput,
  type GroupSoupQuery,
  GroupSoupDocument as GroupSoupQueryDocument,
  type GroupSoupQueryVariables,
  type MailFolderSoupQuery,
  type SoupAgentSessionFieldsFragment,
  type SoupBackfillResult,
  type SoupInitialInput,
  type SoupInput,
  type SoupItemPreviewFieldsFragment,
  type SoupNotificationFieldsFragment,
  type SoupNotificationNavigationMetadataFieldsFragment,
  type SoupPropertyFieldsFragment,
  type SoupQuery,
} from './graphql/generated/graphql';
import { isActivityUpdatesSubscription } from './graphql-activity-updates';
import { shouldRetryGraphqlMutation } from './graphql-mutation-retry';
import { notificationReceiptExchange } from './graphql-notification-receipt';
import {
  createGraphqlSoupSubscriptionsLifecycle,
  createGraphqlSoupWebSocketLiveness,
  createGraphqlSoupWebSocketUrlResolver,
  publishNotificationPatch,
  SOUP_GRAPHQL_WEBSOCKET_RETRY_ATTEMPTS,
  shouldRetryGraphqlSoupWebSocket,
  waitToRetryGraphqlSoupWebSocket,
} from './graphql-soup-websocket';
import { mailCacheProfile } from './mail-cache-profile';
import { createPresenceRequestCoalescer } from './presence-request-coalescer';

export { emailThreadSortTs } from './email-thread-sort';

const dssHost = SERVER_HOSTS['document-storage-service'];
const QUEUE_CLEAR_INSPECTION_TIMEOUT_MS = 1000;

function mergeHeaders(...headers: Array<HeadersInit | undefined>): Headers {
  const result = new Headers();
  for (const source of headers) {
    if (!source) continue;
    new Headers(source).forEach((value, key) => result.set(key, value));
  }
  return result;
}

async function authorizedDssGraphqlFetch(
  input: RequestInfo | URL,
  init?: RequestInit
): Promise<Response> {
  const parent = Telemetry.captureContext();
  if (ENABLE_BEARER_TOKEN_AUTH) {
    const apiToken = await getMacroApiToken();
    return await platformFetch(input, {
      ...init,
      headers: mergeHeaders(init?.headers, {
        Authorization: `Bearer ${apiToken}`,
      }),
    });
  }

  const fetchWithCredentials = () =>
    platformFetch(input, { ...init, credentials: 'include' });

  let response = await fetchWithCredentials();
  if (response.status !== 401) return response;

  const tokenResult = await parent.run(() => fetchToken(init?.signal));
  if (tokenResult.isErr()) {
    if (init?.signal?.aborted)
      throw (
        init.signal.reason ?? new DOMException('Request aborted', 'AbortError')
      );
    if (tokenResult.error.some((error) => error.code === 'UNAUTHORIZED'))
      return response;
    // A stalled refresh is a retryable transport failure, not proof that the
    // session expired. Do not turn it back into the original HTTP 401.
    throw new ThrownResultError(tokenResult.error);
  }

  response = await fetchWithCredentials();
  return response;
}

let soupProjectionServerSupported = true;

/** Whether this session has confirmed that the server accepts projection fields. */
export function graphqlSoupProjectionSupported(): boolean {
  return soupProjectionServerSupported;
}

function stripGraphqlSoupClientDirectives(
  document: DocumentNode
): DocumentNode {
  return visit(document, {
    Directive(node) {
      return node.name.value === 'cacheOnly' ? null : undefined;
    },
  });
}

/** Removes client-only directives from a document before network transport. */
export function graphqlSoupTransportDocument(query: string): string {
  return print(stripGraphqlSoupClientDirectives(parse(query)));
}

function graphqlSoupTransportRequest(
  init: RequestInit | undefined
): RequestInit | undefined {
  if (typeof init?.body !== 'string') return init;
  try {
    const payload: unknown = JSON.parse(init.body);
    if (
      payload === null ||
      typeof payload !== 'object' ||
      !('query' in payload) ||
      typeof payload.query !== 'string' ||
      !payload.query.includes('@cacheOnly')
    ) {
      return init;
    }
    return {
      ...init,
      body: JSON.stringify({
        ...payload,
        query: graphqlSoupTransportDocument(payload.query),
      }),
    };
  } catch {
    return init;
  }
}

/** Removes only the additive cache metadata field for a legacy-server retry. */
export function legacySoupProjectionDocument(query: string): string {
  return print(
    visit(parse(query), {
      Field(node) {
        return node.name.value === 'cacheProjection' ? null : undefined;
      },
    })
  );
}

function legacyProjectionRequest(
  init: RequestInit | undefined
): RequestInit | undefined {
  if (typeof init?.body !== 'string') return;
  try {
    const payload: unknown = JSON.parse(init.body);
    if (
      payload === null ||
      typeof payload !== 'object' ||
      !('query' in payload) ||
      typeof payload.query !== 'string' ||
      !payload.query.includes('cacheProjection')
    ) {
      return;
    }
    return {
      ...init,
      body: JSON.stringify({
        ...payload,
        query: legacySoupProjectionDocument(payload.query),
      }),
    };
  } catch {
    return;
  }
}

// Matches the JSON-encoded body, where the field's quotes are escaped.
const LEGACY_PROJECTION_ERROR_TEXT =
  /(?:Cannot query|Unknown) field \\?["']cacheProjection/;

async function isLegacyProjectionValidationError(
  response: Response
): Promise<boolean> {
  try {
    // Every projection response passes through here and urql parses the body
    // again, so only parse one whose text names the rejected field.
    const text = await response.clone().text();
    if (!LEGACY_PROJECTION_ERROR_TEXT.test(text)) return false;
    const payload: unknown = JSON.parse(text);
    if (
      payload === null ||
      typeof payload !== 'object' ||
      !('errors' in payload)
    ) {
      return false;
    }
    const errors = payload.errors;
    return (
      Array.isArray(errors) &&
      errors.some(
        (error) =>
          error !== null &&
          typeof error === 'object' &&
          'message' in error &&
          typeof error.message === 'string' &&
          /(?:Cannot query|Unknown) field ["']cacheProjection["']/.test(
            error.message
          )
      )
    );
  } catch {
    return false;
  }
}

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

type GraphqlTransportResponse = {
  response: Response;
  /** `performance.now()` when the returned response's headers arrived. */
  headersAt: number;
};

async function sendGraphqlTransportRequest(
  span: Span,
  input: RequestInfo | URL,
  init: RequestInit | undefined
): Promise<GraphqlTransportResponse> {
  const started = performance.now();
  try {
    const traceHeaders: Record<string, string> = {};
    span.injectTraceHeaders(traceHeaders);
    const requestInit = graphqlSoupTransportRequest(init);
    const mail = await mailCacheProfile();
    span.setAttr('mail.cache_profile', mail.profile);
    span.setAttr('mail.cache_profile_outcome', mail.outcome);
    // Links this request, and a queued mutation attempt above it, to the
    // server's request and `graphql.execute` spans.
    const transportInit: RequestInit = {
      ...requestInit,
      headers: mergeHeaders(requestInit?.headers, traceHeaders, {
        'x-macro-mail-cache-profile': mail.profile,
      }),
    };
    span.event('request_dispatch');
    const response = await span.run(() =>
      authorizedDssGraphqlFetch(input, transportInit)
    );
    const headersAt = performance.now();
    span.setAttr('graphql.response_headers_ms', headersAt - started);
    span.setAttr('http.response.status_code', response.status);
    span.event('response_headers');
    if (
      typeof transportInit?.body !== 'string' ||
      !transportInit.body.includes('cacheProjection')
    ) {
      return { response, headersAt };
    }

    // This includes body delivery and the text scan, not just validation CPU.
    const inspectStarted = performance.now();
    const legacy = await isLegacyProjectionValidationError(response);
    span.setAttr(
      'graphql.response_inspection_ms',
      performance.now() - inspectStarted
    );
    span.event('response_inspected');
    const legacyInit = legacy
      ? legacyProjectionRequest(transportInit)
      : undefined;
    span.setAttr('graphql.legacy_retry', legacyInit !== undefined);
    if (legacyInit === undefined) return { response, headersAt };

    // A mixed deployment remains network-correct: retry without the additive
    // metadata field and suppress v2 local authority for this session. Backfill
    // still refuses to checkpoint missing required Document supplements.
    soupProjectionServerSupported = false;
    const retried = await span.run(() =>
      authorizedDssGraphqlFetch(input, legacyInit)
    );
    return { response: retried, headersAt: performance.now() };
  } catch (error) {
    // Transport errors may contain query URLs; record a category only.
    span.setAttr('graphql.transport_failed', true);
    throw error;
  }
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

function createGraphqlSoupWebSocketClient(
  subscriptions: Pick<
    ReturnType<typeof createGraphqlSoupSubscriptionsLifecycle>,
    'socketConnected' | 'socketClosed'
  >,
  onState: (state: MutationQueueEnvironment['websocket']) => void = () =>
    undefined
): GraphqlWsClient {
  let connections = 0;
  const resolveWebSocketUrl = createGraphqlSoupWebSocketUrlResolver({
    dssHost,
    bearerTokenAuth: ENABLE_BEARER_TOKEN_AUTH,
    getApiToken: getMacroApiToken,
    refreshCookieAuth: fetchToken,
  });
  const liveness = createGraphqlSoupWebSocketLiveness(() => client.terminate());
  const client = createGraphqlWsClient({
    url: resolveWebSocketUrl,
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
        onState('disconnected');
        subscriptions.socketClosed();
      },
      pong: liveness.pong,
      connected: (socket) => {
        liveness.connected(socket);
        onState('connected');
        subscriptions.socketConnected();
        connections += 1;
        if (connections === 1) return;
        notifyReconnected();
      },
    },
    shouldRetry: shouldRetryGraphqlSoupWebSocket,
  });
  return client;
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
  const websocketClient = createGraphqlSoupWebSocketClient(
    subscriptionsLifecycle
  );
  const client = createClient({
    url: `${dssHost}/items/soup/graphql`,
    preferGetMethod: false,
    exchanges: [
      createCacheSessionExchange(lifetime.signal),
      captureTraceParentExchange,
      networkRevalidationExchange(),
      notificationReceiptExchange(publishNotificationPatch),
      channelMembershipReceiptExchange(),
      sessionSubscriptionExchange(
        websocketClient,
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
    fireAndForget(websocketClient.dispose(), 'graphql-soup-client');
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
    onStopped: recordCacheRecoveryStopped,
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

/**
 * Records whether this tab has a signed-in session. Ending one disposes the
 * cached and realtime clients, so their websocket and queue runner stop.
 */
export function setGraphqlSoupSessionActive(active: boolean): void {
  if (untrack(sessionActive) === active) return;
  if (!active) {
    // Flip first, or a reactive reader woken by the teardown rebuilds the client.
    setSessionActive(false);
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
        // Navigation cancels outstanding work. Admitted enqueues retain their
        // uncertainty code to prevent unsafe retries, but preserve navigation
        // as their cause. Only that expected cancellation is quiet; uncertain
        // transport failures and unexpected disposal must still report.
        if (
          error instanceof CacheNavigationError ||
          (isAdmittedEnqueueUncertainError(error) &&
            error.cause instanceof CacheNavigationError) ||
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
    let websocketClient: GraphqlWsClient | undefined;
    let unregisterHost: () => void = () => undefined;
    const subscriptionsLifecycle = createGraphqlSoupSubscriptionsLifecycle({
      suspendOnPagehide: !native,
    });
    setCacheUpdates(subscriptionsLifecycle);
    const lifetime = new AbortController();
    /** Whether the host still served this page's client once they could start. */
    const startSubscriptions = async (target: CacheHost): Promise<boolean> => {
      await initializeCrmCacheOwner();
      if (
        !cachedClient ||
        cachedCacheHost !== target ||
        isCacheHostGone(target)
      )
        return false;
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
      if (untrack(cacheUpdates) === subscriptionsLifecycle)
        setCacheUpdates(undefined);
      lifetime.abort();
      // Retires the host: operations still running on this client, and any
      // caller that captured the host, fall back to the network from here.
      host?.dispose();
      if (websocketClient)
        fireAndForget(websocketClient.dispose(), 'graphql-soup-client');
    };
    /** The client, its socket and its queue stay: the host serves again. */
    const onUnavailable = (error: Error) => {
      if (!host || cachedCacheHost !== host) return;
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
      const graphqlWsClient = createGraphqlSoupWebSocketClient(
        subscriptionsLifecycle,
        (state) => {
          websocketState = state;
          socketConnection = state === 'connected' ? {} : undefined;
        }
      );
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
      websocketClient = graphqlWsClient;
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
            ...localDraftQueueLifecycle(host),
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
            delegateRevalidation: delegateChannelNotificationRefresh,
            externalWriteTypes: resolveCrmExternalWriteTypes,
            isUncachedSubscription: isActivityUpdatesSubscription,
            onUpdatesMissed: (refetch) => {
              refetchQueries = refetch;
              return () => {
                refetchQueries = () => {};
              };
            },
          }),
          ...(native ? [] : [channelListWitnessExchange]),
          notificationReceiptExchange(publishNotificationPatch),
          channelMembershipReceiptExchange(),
          sessionSubscriptionExchange(
            graphqlWsClient,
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

export type GraphqlSoupInput = SoupInput;
export type GraphqlSoupInitialInput = SoupInitialInput;
export type GraphqlGroupedSoupInput = GroupedSoupInput;

export type GraphqlGroupedSoupPage = {
  items: Record<string, SoupApiItem>;
  groups: Array<{
    key: string;
    totalCount: number;
    nextCursor: string | null;
    itemIds: string[];
  }>;
};

export type GraphqlSoupItem =
  | SoupQuery['user']['soup']['items'][number]
  | (MailFolderSoupQuery['user']['soup']['items'][number] & {
      notifications?: never;
    })
  | (ChannelListItemFieldsFragment & { notifications?: never })
  | (SoupItemPreviewFieldsFragment & { notifications?: never });
type GraphqlSoupEntity = GraphqlSoupItem;
type GraphqlProperty = Extract<
  GraphqlSoupEntity,
  { __typename: 'GraphqlSoupDocument' }
>['properties'][number];
type GraphqlPropertyValue = NonNullable<GraphqlProperty['value']>;
type GraphqlSoupDocument = Extract<
  GraphqlSoupEntity,
  { __typename: 'GraphqlSoupDocument' }
>;
type GraphqlSoupChannelMessage = NonNullable<
  Extract<
    GraphqlSoupEntity,
    { __typename: 'GraphqlSoupChannel' }
  >['latestMessage']
>;

function mapGraphqlPropertyValue(
  value: GraphqlPropertyValue | null | undefined
) {
  if (!value) return value;

  return match(value)
    .with({ __typename: 'GraphqlBooleanPropertyValue' }, ({ boolValue }) => ({
      type: 'Boolean' as const,
      value: boolValue,
    }))
    .with({ __typename: 'GraphqlNumberPropertyValue' }, ({ numberValue }) => ({
      type: 'Number' as const,
      value: numberValue,
    }))
    .with({ __typename: 'GraphqlStringPropertyValue' }, ({ stringValue }) => ({
      type: 'String' as const,
      value: stringValue,
    }))
    .with(
      { __typename: 'GraphqlDatePropertyValue' },
      ({ dateValue, dateHasTime }) => ({
        type: 'Date' as const,
        value: dateValue,
        ...(dateHasTime ? { has_time: true } : {}),
      })
    )
    .with(
      { __typename: 'GraphqlDateRangePropertyValue' },
      ({ rangeStart, rangeEnd }) => ({
        type: 'DateRange' as const,
        value: { start: rangeStart, end: rangeEnd },
      })
    )
    .with(
      { __typename: 'GraphqlSelectOptionPropertyValue' },
      ({ optionIds }) => ({
        type: 'SelectOption' as const,
        value: optionIds,
      })
    )
    .with(
      { __typename: 'GraphqlEntityReferencePropertyValue' },
      ({ references }) => ({
        type: 'EntityReference' as const,
        value: references.map((reference) => ({
          entity_id: reference.entityId,
          entity_type: reference.entityType,
          specific_message_id: reference.specificMessageId ?? undefined,
        })),
      })
    )
    .with({ __typename: 'GraphqlLinkPropertyValue' }, ({ urls }) => ({
      type: 'Link' as const,
      value: urls,
    }))
    .exhaustive(() => null);
}

/** Maps GraphQL property fragments to the shared Soup property shape. */
export function mapGraphqlProperties(
  properties: SoupPropertyFieldsFragment[]
): SoupProperty[] {
  return properties.map((property) => ({
    id: property.id,
    definition: {
      id: property.propertyDefinitionId,
      display_name: property.displayName,
      data_type: property.dataType,
      is_multi_select: property.isMultiSelect,
      specific_entity_type: property.specificEntityType ?? null,
      is_system: property.isSystem,
      is_metadata: property.isMetadata,
      owner: { scope: 'system' as const },
      created_at: '',
      updated_at: '',
    },
    value: mapGraphqlPropertyValue(property.value),
  }));
}

function mapDocumentSubType(subType: GraphqlSoupDocument['subType']) {
  if (!subType) return undefined;
  return match(subType)
    .with({ __typename: 'GraphqlTaskSubType' }, ({ isCompleted }) => ({
      type: 'task' as const,
      is_completed: isCompleted,
    }))
    .with({ __typename: 'GraphqlSnippetSubType' }, () => ({
      type: 'snippet' as const,
    }))
    .with({ __typename: 'GraphqlSkillSubType' }, () => ({
      type: 'skill' as const,
    }))
    .with({ __typename: 'GraphqlInitiativeDescriptionSubType' }, () => ({
      type: 'initiative_description' as const,
    }))
    .exhaustive(() => undefined);
}

function mapChannelMessage(
  message: GraphqlSoupChannelMessage | null | undefined
) {
  if (!message) return message;
  return {
    message_id: message.messageId,
    thread_id: message.threadId ?? undefined,
    sender_id: message.senderId,
    content: message.content,
    created_at: message.createdAt,
    updated_at: message.updatedAt,
    deleted_at: message.deletedAt ?? undefined,
    mentions: message.mentions ?? [],
  };
}

function normalizeChannelType(channelType: string) {
  return channelType.toLowerCase();
}

/**
 * A notification's channel type as the notification service spells it.
 * Lowercasing `DIRECT_MESSAGE` gives `direct_message`, which no notification
 * check recognizes, so a direct message read as a named channel.
 */
function notificationChannelType(
  channelType: GraphqlNotificationChannelType
): ChannelType {
  return (
    match(channelType)
      .with('PUBLIC', () => 'public' as const)
      .with('PRIVATE', () => 'private' as const)
      .with('DIRECT_MESSAGE', () => 'directMessage' as const)
      .with('TEAM', () => 'team' as const)
      // A kind this client doesn't know reads as a named channel, as pushes
      // name every channel but a direct message: never as a group chat, which
      // would take a channel message's sender away from its row.
      .exhaustive(() => 'public' as const)
  );
}

function toNotificationDocumentSubType(
  subType: string | null
): NotificationDocumentSubType | null {
  return subType
    ? ({ type: subType.toLowerCase() } as NotificationDocumentSubType)
    : null;
}

/** The flattened session block every agent-session kind carries. */
function agentSessionContent(session: {
  sessionId: string;
  sessionName: string;
  botId: string;
  botName: string;
  channelId?: string | null;
  threadId?: string | null;
  announcementMessageId?: string | null;
}) {
  return {
    sessionId: session.sessionId,
    sessionName: session.sessionName,
    botId: session.botId,
    botName: session.botName,
    channelId: session.channelId ?? undefined,
    threadId: session.threadId ?? undefined,
    announcementMessageId: session.announcementMessageId ?? undefined,
  };
}

type NotifEventMember<Tag extends NotifEvent['tag']> = Extract<
  NotifEvent,
  { tag: Tag }
> & {
  content: { hasAttachments?: boolean };
};

// Accept legacy notification projections that omitted optional presentation
// fields alongside full notification reads. Keep required event data typed.
type GraphqlNotificationMetadata = {
  [Name in SoupNotificationNavigationMetadataFieldsFragment['__typename']]: Extract<
    SoupNotificationNavigationMetadataFieldsFragment,
    { __typename: Name }
  > &
    Partial<
      Extract<SoupNotificationFieldsFragment['metadata'], { __typename: Name }>
    >;
}[SoupNotificationNavigationMetadataFieldsFragment['__typename']];

type GraphqlNotification =
  | SoupNotificationFieldsFragment
  | ChannelListNotificationFieldsFragment;

// Convert the GraphQL union and aliased fields into the shared tag/content
// payload used to render, stack, and navigate REST, realtime, and GraphQL notifications.
function mapGraphqlNotificationMetadata(
  metadata: GraphqlNotificationMetadata
): NotifEvent {
  return match(metadata)
    .with(
      { __typename: 'GraphqlExternalChatMessageMetadata' },
      (metadata) =>
        ({
          tag: 'external_chat_message',
          content: {
            // GraphQL types the provider as a string; DSS only writes known ones.
            provider: metadata.externalChatProvider as ExternalChatProvider,
            chatName: metadata.externalChatName,
            messageId: metadata.externalChatMessageId,
          },
        }) satisfies NotifEventMember<'external_chat_message'>
    )
    .with(
      { __typename: 'GraphqlChannelMentionMetadata' },
      (metadata) =>
        ({
          tag: 'channel_mention',
          content: {
            messageId: metadata.channelMentionMessageId,
            messageContent: metadata.channelMentionMessageContent,
            hasAttachments: metadata.channelMentionHasAttachments,
            threadId: metadata.channelMentionThreadId,
            senderDisplayName: metadata.channelMentionSenderDisplayName,
            channelType: notificationChannelType(
              metadata.channelMentionChannelType
            ),
            channelName: metadata.channelMentionChannelName,
            senderProfilePictureUrl:
              metadata.channelMentionSenderProfilePictureUrl,
          },
        }) satisfies NotifEventMember<'channel_mention'>
    )
    .with(
      { __typename: 'GraphqlDocumentMentionMetadata' },
      (metadata) =>
        ({
          tag: 'document_mention',
          content: {
            documentName: metadata.documentMentionDocumentName,
            owner: metadata.documentMentionOwner,
            fileType: metadata.documentMentionFileType,
            subType: toNotificationDocumentSubType(
              metadata.documentMentionSubType
            ),
            messageId: metadata.documentMentionMessageId,
            messageContent: metadata.documentMentionMessageContent,
            hasAttachments: metadata.documentMentionHasAttachments,
            threadId: metadata.documentMentionThreadId,
            senderDisplayName: metadata.documentMentionSenderDisplayName,
            channelType: notificationChannelType(
              metadata.documentMentionChannelType
            ),
            channelName: metadata.documentMentionChannelName,
            senderProfilePictureUrl:
              metadata.documentMentionSenderProfilePictureUrl,
          },
        }) satisfies NotifEventMember<'document_mention'>
    )
    .with(
      { __typename: 'GraphqlMentionedInDocumentCommentMetadata' },
      (metadata) =>
        ({
          tag: 'mentioned_in_document_comment',
          content: {
            documentName: metadata.mentionedInDocumentCommentDocumentName,
            owner: metadata.mentionedInDocumentCommentOwner,
            fileType: metadata.mentionedInDocumentCommentFileType,
            subType: toNotificationDocumentSubType(
              metadata.mentionedInDocumentCommentSubType
            ),
            mentionId: metadata.mentionedInDocumentCommentMentionId,
            commentId: metadata.mentionedInDocumentCommentCommentId,
            threadId: metadata.mentionedInDocumentCommentThreadId,
            text: metadata.mentionedInDocumentCommentText,
            senderProfilePictureUrl:
              metadata.mentionedInDocumentCommentSenderProfilePictureUrl,
            senderDisplayName:
              metadata.mentionedInDocumentCommentSenderDisplayName,
          },
        }) satisfies NotifEventMember<'mentioned_in_document_comment'>
    )
    .with(
      { __typename: 'GraphqlRepliedToDocumentCommentThreadMetadata' },
      (metadata) =>
        ({
          tag: 'replied_to_document_comment_thread',
          content: {
            documentName: metadata.repliedToDocumentCommentThreadDocumentName,
            owner: metadata.repliedToDocumentCommentThreadOwner,
            fileType: metadata.repliedToDocumentCommentThreadFileType,
            subType: toNotificationDocumentSubType(
              metadata.repliedToDocumentCommentThreadSubType
            ),
            commentId: metadata.repliedToDocumentCommentThreadCommentId,
            threadId: metadata.repliedToDocumentCommentThreadThreadId,
            text: metadata.repliedToDocumentCommentThreadText,
            senderProfilePictureUrl:
              metadata.repliedToDocumentCommentThreadSenderProfilePictureUrl,
            senderDisplayName:
              metadata.repliedToDocumentCommentThreadSenderDisplayName,
          },
        }) satisfies NotifEventMember<'replied_to_document_comment_thread'>
    )
    .with(
      { __typename: 'GraphqlEntityAccessRequestedMetadata' },
      (metadata) =>
        ({
          tag: 'entity_access_requested',
          content: {
            requestId: metadata.entityAccessRequestedRequestId,
            revision: metadata.entityAccessRequestedRevision,
            entityName: metadata.entityAccessRequestedEntityName,
            fileType: metadata.entityAccessRequestedFileType,
            accessLevel: match(metadata.entityAccessRequestedAccessLevel)
              .with('view', 'comment', 'edit', (level) => level)
              .otherwise(() => 'comment' as const),
          },
        }) satisfies NotifEventMember<'entity_access_requested'>
    )
    .with(
      { __typename: 'GraphqlEntityAccessGrantedMetadata' },
      (metadata) =>
        ({
          tag: 'entity_access_granted',
          content: {
            requestId: metadata.entityAccessGrantedRequestId,
            revision: metadata.entityAccessGrantedRevision,
            entityName: metadata.entityAccessGrantedEntityName,
            fileType: metadata.entityAccessGrantedFileType,
            accessLevel: match(metadata.entityAccessGrantedAccessLevel)
              .with('view', 'comment', 'edit', (level) => level)
              .otherwise(() => 'comment' as const),
          },
        }) satisfies NotifEventMember<'entity_access_granted'>
    )
    .with(
      { __typename: 'GraphqlRuntimeAccessRemovedMetadata' },
      (metadata) =>
        ({
          tag: 'runtime_access_removed',
          content: {
            runtimeName: metadata.runtimeAccessRemovedRuntimeName,
            agents: metadata.runtimeAccessRemovedAgents.map((agent) => ({
              botId: agent.botId,
              name: agent.name,
            })),
          },
        }) satisfies NotifEventMember<'runtime_access_removed'>
    )
    .with(
      { __typename: 'GraphqlCommentedOnDocumentMetadata' },
      (metadata) =>
        ({
          tag: 'commented_on_document',
          content: {
            documentName: metadata.commentedOnDocumentDocumentName,
            owner: metadata.commentedOnDocumentOwner,
            fileType: metadata.commentedOnDocumentFileType,
            subType: toNotificationDocumentSubType(
              metadata.commentedOnDocumentSubType
            ),
            commentId: metadata.commentedOnDocumentCommentId,
            threadId: metadata.commentedOnDocumentThreadId,
            text: metadata.commentedOnDocumentText,
            senderProfilePictureUrl:
              metadata.commentedOnDocumentSenderProfilePictureUrl,
            senderDisplayName: metadata.commentedOnDocumentSenderDisplayName,
          },
        }) satisfies NotifEventMember<'commented_on_document'>
    )
    .with(
      { __typename: 'GraphqlInitiativeDiscussionMetadata' },
      (metadata) =>
        ({
          tag: 'initiative_discussion',
          content: {
            projectName: metadata.initiativeDiscussionProjectName,
            owner: metadata.initiativeDiscussionOwner,
            reason: match(metadata.initiativeDiscussionReason)
              .with('MENTION', () => 'mention' as const)
              .with('REPLY', () => 'reply' as const)
              .with('ASSIGNEE', () => 'assignee' as const)
              .with('OWNER', () => 'owner' as const)
              .exhaustive(() => 'mention' as const),
            messageId: metadata.initiativeDiscussionMessageId,
            threadId: metadata.initiativeDiscussionThreadId,
            text: metadata.initiativeDiscussionText,
            senderDisplayName: metadata.initiativeDiscussionSenderDisplayName,
            senderProfilePictureUrl:
              metadata.initiativeDiscussionSenderProfilePictureUrl,
          },
        }) satisfies NotifEventMember<'initiative_discussion'>
    )
    .with(
      { __typename: 'GraphqlCrmDiscussionMetadata' },
      (metadata) =>
        ({
          tag: 'crm_discussion',
          content: {
            recordName: metadata.crmDiscussionRecordName,
            reason: match(metadata.crmDiscussionReason)
              .with('MENTION', () => 'mention' as const)
              .with('REPLY', () => 'reply' as const)
              .with('OWNER', () => 'owner' as const)
              .exhaustive(() => 'mention' as const),
            messageId: metadata.crmDiscussionMessageId,
            threadId: metadata.crmDiscussionThreadId,
            text: metadata.crmDiscussionText,
            senderDisplayName: metadata.crmDiscussionSenderDisplayName,
            senderProfilePictureUrl:
              metadata.crmDiscussionSenderProfilePictureUrl,
          },
        }) satisfies NotifEventMember<'crm_discussion'>
    )
    .with(
      { __typename: 'GraphqlChannelInviteMetadata' },
      (metadata) =>
        ({
          tag: 'channel_invite',
          content: {
            invitedBy: metadata.channelInviteInvitedBy,
            channelName: metadata.channelInviteChannelName,
            messageContent: metadata.channelInviteMessageContent,
            senderProfilePictureUrl:
              metadata.channelInviteSenderProfilePictureUrl,
          },
        }) satisfies NotifEventMember<'channel_invite'>
    )
    .with(
      { __typename: 'GraphqlChannelMessageSendMetadata' },
      (metadata) =>
        ({
          tag: 'channel_message_send',
          content: {
            sender: metadata.channelMessageSendSender,
            senderDisplayName: metadata.channelMessageSendSenderDisplayName,
            messageContent: metadata.channelMessageSendMessageContent,
            messageId: metadata.channelMessageSendMessageId,
            hasAttachments: metadata.channelMessageSendHasAttachments,
            channelType: notificationChannelType(
              metadata.channelMessageSendChannelType
            ),
            channelName: metadata.channelMessageSendChannelName,
            senderProfilePictureUrl:
              metadata.channelMessageSendSenderProfilePictureUrl,
          },
        }) satisfies NotifEventMember<'channel_message_send'>
    )
    .with(
      { __typename: 'GraphqlChannelMessageReactionMetadata' },
      (metadata) =>
        ({
          tag: 'channel_message_reaction',
          content: {
            messageId: metadata.channelMessageReactionMessageId,
            threadId: metadata.channelMessageReactionThreadId,
            messageContent: metadata.channelMessageReactionMessageContent,
            emoji: metadata.channelMessageReactionEmoji,
            channelType: notificationChannelType(
              metadata.channelMessageReactionChannelType
            ),
            channelName: metadata.channelMessageReactionChannelName,
            senderProfilePictureUrl:
              metadata.channelMessageReactionSenderProfilePictureUrl,
          },
        }) satisfies NotifEventMember<'channel_message_reaction'>
    )
    .with(
      { __typename: 'GraphqlChannelAccessRequestedMetadata' },
      (metadata) =>
        ({
          tag: 'channel_access_requested',
          content: {
            requestId: metadata.channelAccessRequestedRequestId,
            channelType: notificationChannelType(
              metadata.channelAccessRequestedChannelType
            ),
            channelName: metadata.channelAccessRequestedChannelName,
            senderProfilePictureUrl:
              metadata.channelAccessRequestedSenderProfilePictureUrl,
          },
        }) satisfies NotifEventMember<'channel_access_requested'>
    )
    .with(
      { __typename: 'GraphqlChannelReplyMetadata' },
      (metadata) =>
        ({
          tag: 'channel_message_reply',
          content: {
            threadId: metadata.channelReplyThreadId,
            messageId: metadata.channelReplyMessageId,
            userId: metadata.channelReplyUserId,
            senderDisplayName: metadata.channelReplySenderDisplayName,
            messageContent: metadata.channelReplyMessageContent,
            hasAttachments: metadata.channelReplyHasAttachments,
            threadParentSenderId: metadata.channelReplyThreadParentSenderId,
            channelType: notificationChannelType(
              metadata.channelReplyChannelType
            ),
            channelName: metadata.channelReplyChannelName,
            senderProfilePictureUrl:
              metadata.channelReplySenderProfilePictureUrl,
          },
        }) satisfies NotifEventMember<'channel_message_reply'>
    )
    .with(
      { __typename: 'GraphqlCallStartedMetadata' },
      (metadata) =>
        ({
          tag: 'call_started',
          content: {
            channel_name: metadata.callStartedChannelName,
            sender_profile_picture_url:
              metadata.callStartedSenderProfilePictureUrl,
          },
        }) satisfies NotifEventMember<'call_started'>
    )
    .with(
      { __typename: 'GraphqlNewEmailMetadata' },
      (metadata) =>
        ({
          tag: 'new_email',
          content: {
            sender: metadata.newEmailSender,
            toEmail: metadata.newEmailToEmail,
            threadId: metadata.newEmailThreadId,
            subject: metadata.newEmailSubject,
            snippet: metadata.newEmailSnippet,
          },
        }) satisfies NotifEventMember<'new_email'>
    )
    .with(
      { __typename: 'GraphqlInboxReauthRequiredMetadata' },
      (metadata) =>
        ({
          tag: 'inbox_reauth_required',
          content: {
            emailAddress: metadata.inboxReauthRequiredEmailAddress,
          },
        }) satisfies NotifEventMember<'inbox_reauth_required'>
    )
    .with(
      { __typename: 'GraphqlCrmEmailSharingChangedMetadata' },
      (metadata) =>
        ({
          tag: 'crm_email_sharing_changed',
          content: {
            teamId: metadata.crmEmailSharingChangedTeamId,
            // A reason this build doesn't know still reads as a sharing change.
            reason: match(metadata.crmEmailSharingChangedReason)
              .with('COMPANIES_MERGED', () => 'companies_merged' as const)
              .with('CONTACTS_MERGED', () => 'contacts_merged' as const)
              .exhaustive(() => 'companies_merged' as const),
          },
        }) satisfies NotifEventMember<'crm_email_sharing_changed'>
    )
    .with(
      { __typename: 'GraphqlRoutineRunFinishedMetadata' },
      (metadata) =>
        ({
          tag: 'routine_run_finished',
          content: {
            routineId: metadata.routineRunFinishedRoutineId,
            routineName: metadata.routineRunFinishedRoutineName,
            outcome: metadata.routineRunFinishedSucceeded
              ? 'succeeded'
              : 'failed',
          },
        }) satisfies NotifEventMember<'routine_run_finished'>
    )
    .with(
      { __typename: 'GraphqlAgentSignInExpiryMetadata' },
      (metadata) =>
        ({
          tag: 'agent_sign_in_expiry',
          content: {
            agent: match(metadata.agentSignInExpiryAgent)
              .with('CLAUDE', () => 'claude' as const)
              // Claude is the only agent this build signs in.
              .exhaustive(() => 'claude' as const),
            harnessId: metadata.agentSignInExpiryHarnessId,
            computerName: metadata.agentSignInExpiryComputerName,
            stage: match(metadata.agentSignInExpiryStage)
              .with('EXPIRES_SOON', () => 'expires_soon' as const)
              .with('EXPIRES_TODAY', () => 'expires_today' as const)
              .with('EXPIRED', () => 'expired' as const)
              // A stage this build doesn't know still asks for a new sign-in.
              .exhaustive(() => 'expires_soon' as const),
            expiresAt: metadata.agentSignInExpiryExpiresAt,
          },
        }) satisfies NotifEventMember<'agent_sign_in_expiry'>
    )
    .with(
      { __typename: 'GraphqlComputerSetupMetadata' },
      (metadata) =>
        ({
          tag: 'computer_setup',
          content: {
            computerId: metadata.computerSetupComputerId,
            harnessId: metadata.computerSetupHarnessId ?? null,
            computerName: metadata.computerSetupComputerName,
            agent:
              metadata.computerSetupAgentUserId &&
              metadata.computerSetupAgentName
                ? {
                    userId: metadata.computerSetupAgentUserId,
                    name: metadata.computerSetupAgentName,
                  }
                : null,
            outcome: match(metadata.computerSetupOutcome)
              .with('READY', () => ({ kind: 'ready' as const }))
              .with('FAILED', () => ({
                kind: 'failed' as const,
                failureReason: metadata.computerSetupFailureReason ?? '',
              }))
              // An outcome this build doesn't know reads as finished setup.
              .exhaustive(() => ({ kind: 'ready' as const })),
          },
        }) satisfies NotifEventMember<'computer_setup'>
    )
    .with(
      { __typename: 'GraphqlTeammateRuntimeUpdateFailedMetadata' },
      (metadata) =>
        ({
          tag: 'teammate_runtime_update_failed',
          content: {
            computerId: metadata.teammateRuntimeUpdateFailedComputerId,
            agent: {
              userId: metadata.teammateRuntimeUpdateFailedAgentUserId,
              name: metadata.teammateRuntimeUpdateFailedAgentName,
            },
            version: metadata.teammateRuntimeUpdateFailedVersion,
            outcome: match(metadata.teammateRuntimeUpdateFailedOutcome)
              .with('ROLLED_BACK', () => 'rolled_back' as const)
              .with('ROLLBACK_FAILED', () => 'rollback_failed' as const)
              .with('HELD', () => 'held' as const)
              // An outcome this build doesn't know needs attention.
              .exhaustive(() => 'held' as const),
          },
        }) satisfies NotifEventMember<'teammate_runtime_update_failed'>
    )
    .with(
      { __typename: 'GraphqlPingMetadata' },
      (metadata) =>
        ({
          tag: 'ping',
          content: {
            body: metadata.pingBody,
            entityName: metadata.pingEntityName,
            agent: metadata.pingAgentId
              ? {
                  id: metadata.pingAgentId,
                  name: metadata.pingAgentName ?? '',
                  avatarUrl: metadata.pingAgentAvatarUrl,
                }
              : undefined,
            message: metadata.pingMessageId
              ? {
                  messageId: metadata.pingMessageId,
                  threadId: metadata.pingThreadId,
                }
              : undefined,
          },
        }) satisfies NotifEventMember<'ping'>
    )
    .with(
      { __typename: 'GraphqlInviteToTeamMetadata' },
      (metadata) =>
        ({
          tag: 'invite_to_team',
          content: {
            teamName: metadata.inviteToTeamTeamName,
            teamId: metadata.inviteToTeamTeamId,
            teamInviteId: metadata.inviteToTeamTeamInviteId,
            invitedBy: metadata.inviteToTeamInvitedBy,
            role: metadata.inviteToTeamRole,
            senderProfilePictureUrl:
              metadata.inviteToTeamSenderProfilePictureUrl,
          },
        }) satisfies NotifEventMember<'invite_to_team'>
    )
    .with(
      { __typename: 'GraphqlTaskAssignedMetadata' },
      (metadata) =>
        ({
          tag: 'task_assigned',
          content: {
            taskId: metadata.taskAssignedTaskId,
            taskName: metadata.taskAssignedTaskName,
            subType: toNotificationDocumentSubType(
              metadata.taskAssignedSubType
            ),
            assignedBy: metadata.taskAssignedAssignedBy,
            senderProfilePictureUrl:
              metadata.taskAssignedSenderProfilePictureUrl,
          },
        }) satisfies NotifEventMember<'task_assigned'>
    )
    .with(
      { __typename: 'GraphqlReminderMetadata' },
      (metadata) =>
        ({
          tag: 'reminder',
          content: {
            reminderId: metadata.reminderReminderId,
            description: metadata.reminderDescription,
            scheduledFor: metadata.reminderScheduledFor,
          },
        }) satisfies NotifEventMember<'reminder'>
    )
    .with(
      { __typename: 'GraphqlCalendarEventReminderMetadata' },
      (metadata) =>
        ({
          tag: 'calendar_event_reminder',
          content: {
            eventId: metadata.calendarEventReminderEventId,
            occurrenceKey: metadata.calendarEventReminderOccurrenceKey,
            title: metadata.calendarEventReminderTitle,
            startsAt: metadata.calendarEventReminderStartsAt,
            endsAt: metadata.calendarEventReminderEndsAt,
            startDate: metadata.calendarEventReminderStartDate,
            timeZone: metadata.calendarEventReminderTimeZone,
            minutesBefore: metadata.calendarEventReminderMinutesBefore,
          },
        }) satisfies NotifEventMember<'calendar_event_reminder'>
    )
    .with(
      { __typename: 'GraphqlCalendarEventJoinRequestMetadata' },
      (metadata) =>
        ({
          tag: 'calendar_event_join_request',
          content: {
            requestId: metadata.calendarEventJoinRequestRequestId,
            eventId: metadata.calendarEventJoinRequestEventId,
            title: metadata.calendarEventJoinRequestTitle,
          },
        }) satisfies NotifEventMember<'calendar_event_join_request'>
    )
    .with(
      { __typename: 'GraphqlPasswordAccessRequestedMetadata' },
      (metadata) =>
        ({
          tag: 'password_access_requested',
          content: {
            requestId: metadata.passwordAccessRequestedRequestId,
            teamId: metadata.passwordAccessRequestedTeamId,
            itemId: metadata.passwordAccessRequestedItemId,
            itemName: metadata.passwordAccessRequestedItemName,
          },
        }) satisfies NotifEventMember<'password_access_requested'>
    )
    .with(
      { __typename: 'GraphqlAiResponseMetadata' },
      (metadata) =>
        ({
          tag: 'ai_response',
          content: {
            summary: metadata.aiResponseSummary,
            messageId: metadata.aiResponseMessageId,
          },
        }) satisfies NotifEventMember<'ai_response'>
    )
    .with(
      { __typename: 'GraphqlGithubPrStatusChangedMetadata' },
      (metadata) =>
        ({
          tag: 'github_pr_status_changed',
          content: {
            foreignEntityId: metadata.githubPrStatusChangedForeignEntityId,
            githubKey: metadata.githubPrStatusChangedGithubKey,
            owner: metadata.githubPrStatusChangedOwner,
            repo: metadata.githubPrStatusChangedRepo,
            number: Number(metadata.githubPrStatusChangedNumber),
            url: metadata.githubPrStatusChangedUrl,
            displayName: metadata.githubPrStatusChangedDisplayName,
            title: metadata.githubPrStatusChangedTitle,
            senderGithubLogin: metadata.githubPrStatusChangedSenderGithubLogin,
            senderGithubUserId:
              metadata.githubPrStatusChangedSenderGithubUserId,
            senderGithubAvatarUrl:
              metadata.githubPrStatusChangedSenderGithubAvatarUrl,
            status:
              metadata.githubPrStatusChangedStatus.toLowerCase() as GithubPrEventStatus,
            action:
              metadata.githubPrStatusChangedAction.toLowerCase() as GithubPrEventAction,
            previousStatus:
              metadata.githubPrStatusChangedPreviousStatus?.toLowerCase() as
                | GithubPrEventStatus
                | undefined,
            headBranch: metadata.githubPrStatusChangedHeadBranch,
            baseBranch: metadata.githubPrStatusChangedBaseBranch,
            mergedAt: metadata.githubPrStatusChangedMergedAt,
          },
        }) satisfies NotifEventMember<'github_pr_status_changed'>
    )
    .with(
      { __typename: 'GraphqlGithubPrCheckRunMetadata' },
      (metadata) =>
        ({
          tag: 'github_pr_check_run',
          content: {
            foreignEntityId: metadata.githubPrCheckRunForeignEntityId,
            githubKey: metadata.githubPrCheckRunGithubKey,
            owner: metadata.githubPrCheckRunOwner,
            repo: metadata.githubPrCheckRunRepo,
            number: Number(metadata.githubPrCheckRunNumber),
            url: metadata.githubPrCheckRunUrl,
            displayName: metadata.githubPrCheckRunDisplayName,
            title: metadata.githubPrCheckRunTitle,
            senderGithubLogin: metadata.githubPrCheckRunSenderGithubLogin,
            senderGithubUserId: metadata.githubPrCheckRunSenderGithubUserId,
            senderGithubAvatarUrl:
              metadata.githubPrCheckRunSenderGithubAvatarUrl,
            checkRunGithubId: Number(metadata.githubPrCheckRunCheckRunGithubId),
            checkName: metadata.githubPrCheckRunCheckName,
            checkStatus: metadata.githubPrCheckRunCheckStatus,
            conclusion: metadata.githubPrCheckRunConclusion,
            state:
              metadata.githubPrCheckRunState.toLowerCase() as GithubPrCheckRunState,
            checkUrl: metadata.githubPrCheckRunCheckUrl,
            completedAt: metadata.githubPrCheckRunCompletedAt,
          },
        }) satisfies NotifEventMember<'github_pr_check_run'>
    )
    .with(
      { __typename: 'GraphqlGithubReviewRequestedMetadata' },
      (metadata) =>
        ({
          tag: 'github_review_requested',
          content: {
            foreignEntityId: metadata.githubReviewRequestedForeignEntityId,
            githubKey: metadata.githubReviewRequestedGithubKey,
            owner: metadata.githubReviewRequestedOwner,
            repo: metadata.githubReviewRequestedRepo,
            number: Number(metadata.githubReviewRequestedNumber),
            url: metadata.githubReviewRequestedUrl,
            displayName: metadata.githubReviewRequestedDisplayName,
            title: metadata.githubReviewRequestedTitle,
            senderGithubLogin: metadata.githubReviewRequestedSenderGithubLogin,
            senderGithubUserId:
              metadata.githubReviewRequestedSenderGithubUserId,
            senderGithubAvatarUrl:
              metadata.githubReviewRequestedSenderGithubAvatarUrl,
            requestedReviewerGithubLogin:
              metadata.githubReviewRequestedRequestedReviewerGithubLogin,
            requestedReviewerGithubUserId:
              metadata.githubReviewRequestedRequestedReviewerGithubUserId,
          },
        }) satisfies NotifEventMember<'github_review_requested'>
    )
    .with(
      { __typename: 'GraphqlGithubPrCommentMetadata' },
      (metadata) =>
        ({
          tag: 'github_pr_comment',
          content: {
            foreignEntityId: metadata.githubPrCommentForeignEntityId,
            githubKey: metadata.githubPrCommentGithubKey,
            owner: metadata.githubPrCommentOwner,
            repo: metadata.githubPrCommentRepo,
            number: Number(metadata.githubPrCommentNumber),
            url: metadata.githubPrCommentUrl,
            displayName: metadata.githubPrCommentDisplayName,
            title: metadata.githubPrCommentTitle,
            senderGithubLogin: metadata.githubPrCommentSenderGithubLogin,
            senderGithubUserId: metadata.githubPrCommentSenderGithubUserId,
            senderGithubAvatarUrl:
              metadata.githubPrCommentSenderGithubAvatarUrl,
            commentKind:
              metadata.githubPrCommentCommentKind.toLowerCase() as GithubPrCommentKind,
            commentGithubId:
              metadata.githubPrCommentCommentGithubId == null
                ? null
                : Number(metadata.githubPrCommentCommentGithubId),
            commentUrl: metadata.githubPrCommentCommentUrl,
            commentSnippet: metadata.githubPrCommentCommentSnippet,
          },
        }) satisfies NotifEventMember<'github_pr_comment'>
    )
    .with(
      { __typename: 'GraphqlGithubPrMentionMetadata' },
      (metadata) =>
        ({
          tag: 'github_pr_mention',
          content: {
            foreignEntityId: metadata.githubPrMentionForeignEntityId,
            githubKey: metadata.githubPrMentionGithubKey,
            owner: metadata.githubPrMentionOwner,
            repo: metadata.githubPrMentionRepo,
            number: Number(metadata.githubPrMentionNumber),
            url: metadata.githubPrMentionUrl,
            displayName: metadata.githubPrMentionDisplayName,
            title: metadata.githubPrMentionTitle,
            senderGithubLogin: metadata.githubPrMentionSenderGithubLogin,
            senderGithubUserId: metadata.githubPrMentionSenderGithubUserId,
            senderGithubAvatarUrl:
              metadata.githubPrMentionSenderGithubAvatarUrl,
            location:
              metadata.githubPrMentionLocation.toLowerCase() as GithubPrMentionLocation,
            commentGithubId:
              metadata.githubPrMentionCommentGithubId == null
                ? null
                : Number(metadata.githubPrMentionCommentGithubId),
            commentUrl: metadata.githubPrMentionCommentUrl,
            textSnippet: metadata.githubPrMentionTextSnippet,
          },
        }) satisfies NotifEventMember<'github_pr_mention'>
    )
    .with(
      { __typename: 'GraphqlGithubPrReviewMetadata' },
      (metadata) =>
        ({
          tag: 'github_pr_review',
          content: {
            foreignEntityId: metadata.githubPrReviewForeignEntityId,
            githubKey: metadata.githubPrReviewGithubKey,
            owner: metadata.githubPrReviewOwner,
            repo: metadata.githubPrReviewRepo,
            number: Number(metadata.githubPrReviewNumber),
            url: metadata.githubPrReviewUrl,
            displayName: metadata.githubPrReviewDisplayName,
            title: metadata.githubPrReviewTitle,
            senderGithubLogin: metadata.githubPrReviewSenderGithubLogin,
            senderGithubUserId: metadata.githubPrReviewSenderGithubUserId,
            senderGithubAvatarUrl: metadata.githubPrReviewSenderGithubAvatarUrl,
            reviewGithubId:
              metadata.githubPrReviewReviewGithubId == null
                ? null
                : Number(metadata.githubPrReviewReviewGithubId),
            reviewUrl: metadata.githubPrReviewReviewUrl,
            state:
              metadata.githubPrReviewState.toLowerCase() as GithubPrReviewState,
            reviewSnippet: metadata.githubPrReviewReviewSnippet,
          },
        }) satisfies NotifEventMember<'github_pr_review'>
    )
    .with(
      { __typename: 'GraphqlAgentSessionSettledMetadata' },
      (metadata) =>
        ({
          tag: 'agent_session_settled',
          content: {
            ...agentSessionContent(metadata.agentSessionSettledSession),
            turn: metadata.agentSessionSettledTurn,
            actor: metadata.agentSessionSettledActor ?? undefined,
            stopReason: metadata.agentSessionSettledStopReason,
            excerpt: metadata.agentSessionSettledExcerpt ?? undefined,
          },
        }) satisfies NotifEventMember<'agent_session_settled'>
    )
    .with(
      { __typename: 'GraphqlAgentSessionWaitingForInputMetadata' },
      (metadata) =>
        ({
          tag: 'agent_session_waiting_for_input',
          content: {
            ...agentSessionContent(metadata.agentSessionWaitingForInputSession),
            turn: metadata.agentSessionWaitingForInputTurn,
            question: metadata.agentSessionWaitingForInputQuestion,
          },
        }) satisfies NotifEventMember<'agent_session_waiting_for_input'>
    )
    .with(
      { __typename: 'GraphqlAgentSessionMentionedMetadata' },
      (metadata) =>
        ({
          tag: 'agent_session_mentioned',
          content: {
            ...agentSessionContent(metadata.agentSessionMentionedSession),
            mentionedBy: metadata.agentSessionMentionedMentionedBy ?? undefined,
            actionId: metadata.agentSessionMentionedActionId,
          },
        }) satisfies NotifEventMember<'agent_session_mentioned'>
    )
    .with(
      { __typename: 'GraphqlWhatsappGroupMessageMetadata' },
      unexpectedNotificationMetadata
    )
    .exhaustive(unexpectedNotificationMetadata);
}

/** Placeholder for metadata the server never returns: unknown members and the
 * schema-only `GraphqlWhatsappGroupMessageMetadata` stub kept for released
 * clients (remove that case with the stub after 2026-11-30). */
function unexpectedNotificationMetadata(): NotifEventMember<'reminder'> {
  return {
    tag: 'reminder',
    content: { description: '', reminderId: '' },
  };
}

/**
 * Rebuilds the REST notification shape from the flat GraphQL fields. The
 * server stores the event tag apart from the metadata and only REST re-joins
 * them (`UserNotificationRow::into_tagged`); GraphQL exposes a typed union, so
 * its variants are mapped to the REST adjacently-tagged metadata union here.
 * Consumers pattern-match on `notification_metadata.tag`; every GraphQL
 * notification must go through this mapper.
 */
export function mapGraphqlNotification(
  record: GraphqlNotification
): Omit<ApiUserNotification, 'owner_id'> {
  return {
    id: record.id,
    notification_event_type: record.eventType,
    notification_metadata: mapGraphqlNotificationMetadata(record.metadata),
    entity_id: record.entityId,
    entity_type:
      record.targetEntityType.toLowerCase() as ApiUserNotification['entity_type'],
    sent: record.sent,
    state: notificationStateFromGraphql(record.state),
    created_at: record.createdAt,
    viewed_at: record.viewedAt ?? undefined,
    updated_at: record.updatedAt,
    sender_id: record.senderId ?? undefined,
  };
}

function mapGraphqlNotifications(
  notifications: GraphqlNotification[] | undefined
) {
  return notifications?.map(mapGraphqlNotification);
}

/** An agent session's own row fields in the REST shape, without the
 * notifications a list selects alongside them. */
export function mapGraphqlAgentSessionRow(
  entity: SoupAgentSessionFieldsFragment & { id: string }
) {
  return {
    id: entity.id,
    name: entity.sessionName,
    archivedBy: match(entity.archivedBy)
      .with('USER', () => 'user' as const)
      .with('PULL_REQUEST_MERGED', () => 'pull_request_merged' as const)
      .with('RUNTIME_CLOSED', () => 'runtime_closed' as const)
      .with(null, () => null)
      // A cause this build does not know still archived the session.
      .exhaustive(() => 'user' as const),
    archivedAt: entity.archivedAt,
    ownerId: entity.ownerId,
    botId: entity.botId,
    harness: entity.harness,
    repoUrl: entity.repoUrl,
    repoBranch: entity.repoBranch,
    pullRequestUrl: entity.pullRequestUrl,
    workingBranch: entity.workingBranch,
    pullRequestState: match(entity.pullRequestState)
      .with('OPEN', () => 'open' as const)
      .with('DRAFT', () => 'draft' as const)
      .with('CLOSED', () => 'closed' as const)
      .with('MERGED', () => 'merged' as const)
      .with(null, () => null)
      .exhaustive(() => null),
    pullRequestId: entity.pullRequestId,
    turnState: entity.turnState,
    bot: entity.bot,
    threadId: entity.threadId,
    source: match(entity.source)
      .with('USER', () => 'user' as const)
      .with('AGENT', () => 'agent' as const)
      .with('ROUTINE', () => 'routine' as const)
      .exhaustive(() => 'user' as const),
    visibility: match(entity.visibility)
      .with('LISTED', () => 'listed' as const)
      .with('UNLISTED', () => 'unlisted' as const)
      .with('HIDDEN', () => 'hidden' as const)
      .exhaustive(() => 'listed' as const),
    status: entity.status,
    createdAt: entity.createdAt,
    updatedAt: entity.updatedAt,
    viewedAt: entity.viewedAt,
    properties: mapGraphqlProperties(entity.properties),
  };
}

/** GraphQL rows carry Mail facts alongside the legacy Soup row shape. */
export type SoupItemWithCalendarInvite = SoupApiItem & {
  hasCalendarInvite?: boolean;
};

export function mapGraphqlSoupItem(
  item: GraphqlSoupItem,
  options?: { emailView?: GraphqlEmailView | null }
): SoupItemWithCalendarInvite | null {
  // Rows are read by the database SQL engine, never listed as Soup items.
  if (item.__typename === 'GraphqlSoupDatabaseRow') return null;
  // Kept in the schema for older clients; the server never returns one.
  if (item.__typename === 'GraphqlSoupReminder') return null;

  const frecency = item.frecencyScore ?? 0;

  return match(item)
    .with(
      { __typename: 'GraphqlSoupInitiative' },
      (entity) =>
        ({
          tag: 'initiative',
          frecency_score: frecency,
          is_favorited: entity.isFavorited,
          data: {
            id: entity.id,
            appearance: readEntityAppearance(entity.appearance),
            name: entity.displayName ?? 'Untitled project',
            ownerId: entity.metadata.ownerId ?? '',
            createdAt: entity.metadata.createdAt ?? '',
            updatedAt: entity.metadata.updatedAt ?? '',
            viewedAt: entity.metadata.viewedAt,
            properties: mapGraphqlProperties(entity.properties),
            notifications: mapGraphqlNotifications(entity.notifications),
          },
        }) as SoupApiItem
    )
    .with(
      { __typename: 'GraphqlSoupDocument' },
      (entity) =>
        ({
          tag: 'document',
          frecency_score: frecency,
          is_favorited: entity.isFavorited,
          data: {
            id: entity.id,
            appearance: readEntityAppearance(entity.appearance),
            name: entity.documentName,
            ownerId: entity.ownerId,
            fileType: entity.fileType ?? undefined,
            projectId: entity.projectId ?? undefined,
            createdAt: entity.createdAt,
            updatedAt: entity.updatedAt,
            viewedAt: entity.viewedAt ?? undefined,
            deletedAt: entity.deletedAt ?? undefined,
            documentVersionId: 0,
            properties: mapGraphqlProperties(entity.properties),
            subType: mapDocumentSubType(entity.subType),
            notifications: mapGraphqlNotifications(entity.notifications),
          },
        }) as SoupApiItem
    )
    .with(
      { __typename: 'GraphqlSoupAgentSession' },
      (entity) =>
        ({
          tag: 'agentSession',
          frecency_score: frecency,
          is_favorited: entity.isFavorited,
          data: {
            ...mapGraphqlAgentSessionRow(entity),
            notifications: mapGraphqlNotifications(entity.notifications),
          },
        }) as SoupApiItem
    )
    .with(
      { __typename: 'GraphqlSoupChat' },
      (entity) =>
        ({
          tag: 'chat',
          frecency_score: frecency,
          is_favorited: entity.isFavorited,
          data: {
            id: entity.id,
            name: entity.chatName,
            model: entity.model,
            ownerId: entity.ownerId,
            projectId: entity.projectId ?? undefined,
            isPersistent: entity.isPersistent,
            createdAt: entity.createdAt,
            updatedAt: entity.updatedAt,
            viewedAt: entity.viewedAt ?? undefined,
            deletedAt: entity.deletedAt ?? undefined,
            properties: mapGraphqlProperties(entity.properties),
            notifications: mapGraphqlNotifications(entity.notifications),
          },
        }) as SoupApiItem
    )
    .with(
      { __typename: 'GraphqlSoupProject' },
      (entity) =>
        ({
          tag: 'project',
          frecency_score: frecency,
          is_favorited: entity.isFavorited,
          data: {
            id: entity.id,
            name: entity.projectName,
            ownerId: entity.ownerId,
            parentId: entity.parentId ?? undefined,
            createdAt: entity.createdAt,
            updatedAt: entity.updatedAt,
            viewedAt: entity.viewedAt ?? undefined,
            deletedAt: entity.deletedAt ?? undefined,
            properties: mapGraphqlProperties(entity.properties),
            notifications: mapGraphqlNotifications(entity.notifications),
          },
        }) as SoupApiItem
    )
    .with({ __typename: 'GraphqlSoupEmailThread' }, (entity) => {
      // Spam and Trash rows show the message and date their own page picked:
      // opening the thread or reading another view rewrites the shared fields.
      const page = 'pagePreview' in entity ? entity.pagePreview : undefined;
      const preview = page
        ? { ...page, emailName: page.subject }
        : {
            emailName: entity.emailName,
            snippet: entity.snippet,
            isDraft: entity.isDraft,
            senderEmail: entity.senderEmail,
            senderName: entity.senderName,
            senderPhotoUrl: entity.senderPhotoUrl,
            sortTs: emailThreadSortTs(entity, options?.emailView),
          };
      return {
        tag: 'emailThread',
        frecency_score: frecency,
        is_favorited: entity.isFavorited,
        // Native invitations can arrive as calendar parts without attachments.
        hasCalendarInvite:
          'mailDraftState' in entity &&
          (entity.mailDraftState?.baseline.hasCalendarAttachment === true ||
            entity.mailDraftState?.drafts.some(
              (draft) => draft.facts.hasCalendarAttachment
            ) === true),
        data: {
          id: entity.id,
          providerId: entity.providerId ?? undefined,
          ownerId: entity.ownerId,
          inboxVisible: entity.inboxVisible,
          hasReceivedMail: entity.hasReceivedMail,
          name: preview.emailName ?? undefined,
          snippet: preview.snippet ?? undefined,
          senderEmail: preview.senderEmail ?? undefined,
          senderName: preview.senderName ?? undefined,
          senderPhotoUrl: preview.senderPhotoUrl ?? undefined,
          isRead: entity.isRead,
          isDraft: preview.isDraft,
          isImportant: entity.isImportant,
          isSignal: entity.isSignal,
          projectId: entity.projectId ?? undefined,
          sortTs: preview.sortTs,
          createdAt: entity.createdAt,
          updatedAt: entity.updatedAt,
          viewedAt: entity.viewedAt ?? undefined,
          participants: entity.participants.map((participant) => ({
            id: participant.contactId,
            linkId: participant.linkId,
            name: participant.name ?? undefined,
            emailAddress: participant.email ?? undefined,
            sfsPhotoUrl: participant.sfsPhotoUrl ?? undefined,
          })),
          attachments: entity.attachments.map((attachment) => ({
            id: attachment.id,
            messageId: attachment.messageId,
            providerAttachmentId: attachment.providerAttachmentId ?? undefined,
            filename: attachment.filename ?? undefined,
            mimeType: attachment.mimeType ?? undefined,
            sizeBytes: attachment.sizeBytes ?? undefined,
            contentId: attachment.contentId ?? undefined,
            createdAt: attachment.createdAt,
          })),
          labels: entity.labels.map((label) => ({
            id: label.id,
            linkId: label.linkId,
            providerLabelId: label.providerLabelId,
            name: label.name,
            createdAt: label.createdAt,
            messageListVisibility: label.messageListVisibility,
            labelListVisibility: label.labelListVisibility,
            type: label.type,
          })),
          properties: mapGraphqlProperties(entity.properties),
          notifications: mapGraphqlNotifications(entity.notifications),
        },
      } as SoupItemWithCalendarInvite;
    })
    .with(
      { __typename: 'GraphqlSoupChannel' },
      (entity) =>
        ({
          tag: 'channel',
          frecency_score: frecency,
          is_favorited: entity.isFavorited,
          data: {
            channel: {
              id: entity.id,
              name: entity.channelName ?? undefined,
              channel_type: normalizeChannelType(entity.channelType),
              owner_id: entity.ownerId,
              org_id: entity.organizationId ?? undefined,
              team_id: entity.channelTeamId ?? undefined,
              created_at: entity.createdAt,
              updated_at: entity.updatedAt,
            },
            participants: entity.participants.map((participant) => ({
              channel_id: participant.channelId,
              user_id: participant.userId,
              role: participant.role,
              joined_at: participant.joinedAt,
              left_at: participant.leftAt ?? undefined,
            })),
            is_participant: entity.isParticipant,
            viewed_at: entity.viewedAt ?? undefined,
            interacted_at: entity.interactedAt ?? undefined,
            latest_message: mapChannelMessage(entity.latestMessage),
            latest_non_thread_message: mapChannelMessage(
              entity.latestNonThreadMessage
            ),
            notifications: mapGraphqlNotifications(entity.notifications),
            unreadNotifications:
              'unreadNotifications' in entity
                ? entity.unreadNotifications.map((notification) => ({
                    id: notification.id,
                    state: notificationStateFromGraphql(notification.state),
                    createdAt: notification.createdAt,
                  }))
                : undefined,
            unreadMentions:
              'unreadMentions' in entity
                ? entity.unreadMentions.map((notification) => ({
                    id: notification.id,
                    state: notificationStateFromGraphql(notification.state),
                  }))
                : undefined,
          },
        }) as SoupApiItem
    )
    .with(
      { __typename: 'GraphqlSoupChannelMessage' },
      (entity) =>
        ({
          tag: 'channelThread',
          frecency_score: frecency,
          is_favorited: entity.isFavorited,
          data: {
            id: entity.id,
            attachments: [],
            channel_id: entity.channelId,
            content: entity.content ?? '',
            created_at: entity.createdAt,
            reactions: [],
            sender: {
              id: entity.senderId,
              type: 'user',
            },
            sender_id: entity.senderId,
            thread: {
              latest_reply_at: entity.effectiveUpdatedAt ?? undefined,
              preview: [],
              reply_count: entity.replyCount ?? 0,
            },
            updated_at: entity.updatedAt,
            notifications: mapGraphqlNotifications(entity.notifications),
          },
        }) as SoupApiItem
    )
    .with(
      { __typename: 'GraphqlSoupCall' },
      (entity) =>
        ({
          tag: 'call',
          frecency_score: frecency,
          is_favorited: entity.isFavorited,
          data: {
            callId: entity.id,
            channelId: entity.callChannelId ?? null,
            channelName: entity.channelName ?? undefined,
            createdBy: entity.createdBy,
            customName: entity.customName ?? undefined,
            summary: entity.summary ?? undefined,
            startedAt: entity.startedAt,
            endedAt: entity.endedAt ?? undefined,
            durationMs: entity.durationMs ?? undefined,
            isActive: entity.isActive,
            status: entity.status,
            attended: entity.attended,
            participants: entity.participants.map((participant) => ({
              userId: participant.userId,
              joinedAt: participant.joinedAt,
              leftAt: participant.leftAt ?? undefined,
            })),
            guests: entity.guests.map((guest) => ({
              id: guest.id,
              displayName: guest.displayName,
              joinedAt: guest.joinedAt,
              leftAt: guest.leftAt ?? undefined,
            })),
            properties: mapGraphqlProperties(entity.properties),
            notifications: mapGraphqlNotifications(entity.notifications),
          },
        }) as SoupApiItem
    )
    .with(
      { __typename: 'GraphqlSoupCrmContact' },
      (entity) =>
        ({
          tag: 'crmContact',
          frecency_score: frecency,
          is_favorited: entity.isFavorited,
          data: {
            id: entity.id,
            teamId: entity.contactTeamId,
            companyId: entity.contactCompanyId,
            companyName: entity.contactCompanyName,
            email: entity.contactEmail,
            name: entity.crmContactName,
            hidden: entity.hidden,
            firstInteraction: entity.firstInteraction,
            lastInteraction: entity.lastInteraction,
            createdAt: entity.createdAt,
            updatedAt: entity.updatedAt,
            viewedAt: entity.viewedAt,
            properties: mapGraphqlProperties(entity.properties),
            notifications: mapGraphqlNotifications(entity.notifications),
          },
        }) as SoupApiItem
    )
    .with(
      { __typename: 'GraphqlSoupCrmCompany' },
      (entity) =>
        ({
          tag: 'crmCompany',
          frecency_score: frecency,
          is_favorited: entity.isFavorited,
          data: {
            id: entity.id,
            teamId: entity.crmTeamId,
            name: entity.crmCompanyName ?? undefined,
            description: entity.description ?? undefined,
            emailSync: entity.emailSync,
            hidden: entity.hidden,
            createdAt: entity.createdAt,
            updatedAt: entity.updatedAt,
            viewedAt: entity.viewedAt ?? undefined,
            domains: entity.domains.map((domain) => ({
              id: `${entity.id}:${domain}`,
              companyId: entity.id,
              domain,
              createdAt: entity.createdAt,
            })),
            properties: mapGraphqlProperties(entity.properties),
            notifications: mapGraphqlNotifications(entity.notifications),
          },
        }) as SoupApiItem
    )
    .with(
      { __typename: 'GraphqlSoupHarness' },
      (entity) =>
        ({
          tag: 'harness',
          frecency_score: frecency,
          is_favorited: entity.isFavorited,
          data: {
            id: entity.id,
            name: entity.harnessName,
            ownerId: entity.ownerId,
            createdAt: entity.createdAt,
            updatedAt: entity.updatedAt,
            notifications: mapGraphqlNotifications(entity.notifications),
          },
        }) as SoupApiItem
    )
    .with(
      { __typename: 'GraphqlSoupTeam' },
      (entity) =>
        ({
          tag: 'team',
          frecency_score: frecency,
          is_favorited: entity.isFavorited,
          data: {
            id: entity.id,
            name: entity.teamName,
            ownerId: entity.ownerId,
            notifications: mapGraphqlNotifications(entity.notifications),
          },
        }) as SoupApiItem
    )
    .with(
      { __typename: 'GraphqlSoupForeignEntity' },
      (entity) =>
        ({
          tag: 'foreignEntity',
          frecency_score: frecency,
          is_favorited: entity.isFavorited,
          data: {
            id: entity.id,
            foreignEntityId: entity.foreignEntityId,
            foreignEntitySource: entity.foreignEntitySource,
            storedForId: entity.storedForId,
            storedForAuthEntity: entity.storedForAuthEntity,
            metadata: entity.sourceMetadata,
            createdAt: entity.createdAt,
            updatedAt: entity.updatedAt,
            notifications: mapGraphqlNotifications(entity.notifications),
          },
        }) as SoupApiItem
    )
    .with(
      { __typename: 'GraphqlSoupCalendarEvent' },
      (entity) =>
        ({
          tag: 'calendarEvent',
          frecency_score: frecency,
          is_favorited: entity.isFavorited,
          // GraphQL omits the server-only icalUid/transparency/visibility
          // fields, so the payload cannot satisfy the full REST data type;
          // `satisfies` keeps every carried field checked against it.
          data: {
            id: entity.id,
            title: entity.calendarEventTitle,
            status: entity.calendarEventStatus,
            // The GraphQL schema types `time` as a JSON scalar of exactly
            // the REST wire shape.
            time: entity.time as SoupCalendarEventTime,
            conferenceUrl: entity.conferenceUrl ?? undefined,
            isReadOnly: entity.isReadOnly,
            ownerId: entity.ownerId,
            createdAt: entity.createdAt,
            updatedAt: entity.updatedAt,
            extra: { properties: mapGraphqlProperties(entity.properties) },
            notifications: mapGraphqlNotifications(entity.notifications),
          } satisfies Omit<
            SoupCalendarEventSoupPropertiesField,
            'icalUid' | 'transparency' | 'visibility'
          > & { notifications: ReturnType<typeof mapGraphqlNotifications> },
        }) as unknown as SoupApiItem
    )
    .exhaustive(() => null);
}

export type FetchGraphqlSoupOptions = {
  signal?: AbortSignal;
  /** Defaults to true for normal foreground Soup reads. */
  allowOfflineFallback?: boolean;
  /** Overrides cache selection for callers such as durable backfills. */
  requestPolicy?: RequestPolicy;
};

type GraphqlSoupPageData = {
  user: {
    soup: {
      items: GraphqlSoupItem[];
      nextCursor: string | null;
    };
  };
};

/**
 * Maps a GraphQL soup response to the REST `SoupPage` shape consumed by
 * the existing soup pipeline (both the imperative fetch below and the
 * reactive urql subscriptions).
 */
export function mapGraphqlSoupPage(data: GraphqlSoupPageData): SoupPage {
  return {
    items: data.user.soup.items
      .map((item) => mapGraphqlSoupItem(item))
      .filter((item): item is SoupApiItem => item !== null),
    next_cursor: data.user.soup.nextCursor ?? undefined,
  };
}

/** Maps grouped GraphQL bins to the normalized item pool used by Soup views. */
export function mapGraphqlGroupedSoupPage(
  data: GroupSoupQuery
): GraphqlGroupedSoupPage {
  const items: Record<string, SoupApiItem> = {};
  const groups = data.user.groupSoup.bins.map((bin) => {
    const itemIds = bin.items.flatMap((item) => {
      const mapped = mapGraphqlSoupItem(item);
      if (!mapped) {
        return [];
      }
      items[item.id] = mapped;
      return [item.id];
    });

    return {
      key: bin.key,
      totalCount: bin.totalCount,
      nextCursor: bin.nextCursor ?? null,
      itemIds,
    };
  });

  return { items, groups };
}

export type GraphqlSoupHydrationPage = {
  nextCursor: string | null;
  /** Explicit membership evidence returned by a complete-scope backfill query. */
  entityIds?: string[];
};

/**
 * Fetches and persists a Soup page while returning only fields not marked
 * `@cacheOnly`. The generated GraphQL response type is deliberately narrowed
 * to the directive-projected cursor shape at this boundary.
 */
export async function hydrateGraphqlSoup<
  Data extends GraphqlSoupPageData,
  Variables extends AnyVariables,
>(
  document: DocumentInput<Data, Variables>,
  variables: Variables,
  options: Pick<FetchGraphqlSoupOptions, 'signal'> = {}
): Promise<GraphqlSoupHydrationPage> {
  const client = getGraphqlSoupClient();
  if (!getGraphqlCacheHost()) {
    throw new Error('GraphQL cache hydration requires an active cache');
  }
  // An abort leaves the query's result source, which is what ends urql's
  // request: urql replaces a `fetchOptions.signal` with its own.
  const settled = await firstOrAborted(
    pipe(
      client.query<SoupBackfillResult, Variables>(
        document as DocumentInput<SoupBackfillResult, Variables>,
        variables,
        { requestPolicy: 'network-only', [HYDRATE_ONLY_CONTEXT_KEY]: true }
      ),
      // The answer, as urql's own toPromise takes it.
      filter((result) => !result.stale && !result.hasNext)
    ),
    options.signal
  );
  if (settled.kind === 'aborted') {
    options.signal?.throwIfAborted();
    throw new Error('GraphQL Soup hydration was cancelled');
  }
  if (settled.kind === 'ended')
    throw new Error('GraphQL Soup hydration ended without an answer');
  const result = settled.value;
  if (result.error) throw result.error;
  if (!result.data) {
    throw new Error('GraphQL Soup hydration returned no cursor projection');
  }
  const soup = result.data.user.soup as typeof result.data.user.soup & {
    scopeIds?: Array<{ id: string }>;
  };
  return {
    nextCursor: soup.nextCursor,
    ...(soup.scopeIds
      ? { entityIds: soup.scopeIds.map((item) => item.id) }
      : {}),
  };
}

/** Executes any Soup-shaped query and maps its result to the shared page type. */
export async function fetchGraphqlSoup<
  Data extends GraphqlSoupPageData,
  Variables extends AnyVariables,
>(
  document: DocumentInput<Data, Variables>,
  variables: Variables,
  options: FetchGraphqlSoupOptions = {}
): Promise<SoupPage> {
  const client = getGraphqlSoupClient();
  const useCache = graphqlCacheEnabled();
  const requestPolicy =
    options.requestPolicy ?? (useCache ? 'cache-and-network' : undefined);
  const result = await client
    .query<Data, Variables>(document, variables, {
      ...(requestPolicy ? { requestPolicy } : {}),
      ...(options.signal ? { fetchOptions: { signal: options.signal } } : {}),
    })
    .toPromise();

  if (result.error) {
    // Offline replay: a network failure falls back to the last cached page.
    if (
      options.allowOfflineFallback !== false &&
      useCache &&
      result.error.networkError
    ) {
      const cached = await client
        .query<Data, Variables>(document, variables, {
          requestPolicy: 'cache-only',
        })
        .toPromise();
      if (cached.data) return mapGraphqlSoupPage(cached.data);
    }
    throw result.error;
  }

  if (!result.data) {
    throw new Error('GraphQL Soup query returned no data');
  }

  return mapGraphqlSoupPage(result.data);
}

/** Fetch grouped Soup bins through the GraphQL endpoint. */
export async function fetchGraphqlGroupedSoup(
  input: GraphqlGroupedSoupInput,
  options: FetchGraphqlSoupOptions = {}
): Promise<GraphqlGroupedSoupPage> {
  const client = getGraphqlSoupClient();
  const useCache = graphqlCacheEnabled();
  const variables = { input };
  const result = await client
    .query<GroupSoupQuery, GroupSoupQueryVariables>(
      GroupSoupQueryDocument,
      variables,
      {
        ...(useCache ? { requestPolicy: 'cache-and-network' as const } : {}),
        ...(options.signal ? { fetchOptions: { signal: options.signal } } : {}),
      }
    )
    .toPromise();

  if (result.error) {
    if (
      options.allowOfflineFallback !== false &&
      useCache &&
      result.error.networkError
    ) {
      const cached = await client
        .query<GroupSoupQuery, GroupSoupQueryVariables>(
          GroupSoupQueryDocument,
          variables,
          { requestPolicy: 'cache-only' }
        )
        .toPromise();
      if (cached.data) return mapGraphqlGroupedSoupPage(cached.data);
    }
    throw result.error;
  }

  if (!result.data) {
    throw new Error('GraphQL grouped Soup query returned no data');
  }

  return mapGraphqlGroupedSoupPage(result.data);
}
