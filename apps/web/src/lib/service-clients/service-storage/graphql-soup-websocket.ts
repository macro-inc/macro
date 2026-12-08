import { subscribeNativeNetworkStatus } from '@core/mobile/native-network-status';
import { fireAndForget } from '@core/util/fireAndForget';
import { normalizedCacheResultMetadata } from '@graphql-cache/exchange/normalized-cache-exchange';
import type { CacheHost } from '@graphql-cache/host/types';
import { type Span, Telemetry } from '@macro-inc/observability';
import type { Client, OperationResult } from '@urql/core';
import type { Result } from 'neverthrow';
import { createSignal } from 'solid-js';
import { onEnd, pipe, subscribe } from 'wonka';
import {
  invalidateAiBillingSummary,
  setAiBillingSummary,
} from '../../queries/auth/ai-billing';
import {
  channelNotificationRefresh,
  disposeChannelNotificationRefresh,
} from '../../queries/channel/notification-refresh';
import { onChannelFlagsChanged } from '../../queries/messages/local/channel-flag';
import type { ChannelStream } from '../../queries/messages/local/channel-stream';
import { startChannelStream } from '../../queries/messages/local/channel-sync';
import { revalidateCallListsForSoupUpdates } from '../../queries/soup/graphql/call-list-revalidation';
import { revalidateInitiativeListsForSoupUpdates } from '../../queries/soup/graphql/initiative-list-revalidation';
import {
  revalidateMailAttachmentListsForSoupUpdates,
  revalidateMailListsAfterMissedUpdates,
} from '../../queries/soup/graphql/mail-list-revalidation';
import { dropDeletedSearchResults } from '../../queries/soup/graphql/search-result-deletions';
import { createHiddenDeferral } from '../../queries/visible-refresh';
import {
  ActivityUpdatesDocument,
  type ActivityUpdatesSubscription,
  AiUsageUpdatesDocument,
  type AiUsageUpdatesSubscription,
  NotificationUpdatesDocument,
  type NotificationUpdatesSubscription,
  SoupUpdatesDocument,
  type SoupUpdatesSubscription,
} from './graphql/generated/graphql';
import { createActivityUpdatesHandler } from './graphql-activity-updates';
import {
  type AiUsageSummaryCache,
  createAiUsageUpdatesHandler,
} from './graphql-ai-usage-updates';
import { createChannelListUpdatesHandler } from './graphql-channel-list-updates';

const SOUP_GRAPHQL_WEBSOCKET_PATH = '/items/soup/graphql/ws';

/**
 * Transient failures retry without limit. graphql-ws never resets its retry
 * count after giving up, so an exhausted client would wait `2^retries` seconds
 * before every later attempt; the wait is capped instead (see
 * `waitToRetryGraphqlSoupWebSocket`).
 */
export const SOUP_GRAPHQL_WEBSOCKET_RETRY_ATTEMPTS = Number.POSITIVE_INFINITY;

const MAX_RETRY_DELAY_MS = 60_000;
/** How long after the socket connects, or a set attaches on an open one, the
 * server may still not be listening for it: graphql-ws reports the
 * connection on the server's acknowledgement, before it sends the
 * subscriptions, and the server starts each one's listener after reading it.
 * Updates count as reaching the cache only from this long after. */
export const SUBSCRIBE_REGISTRATION_MS = 5_000;

/** The cookie refresh failed for a transient reason, such as an outage. */
export class GraphqlSoupWebSocketAuthUnavailableError extends Error {
  constructor() {
    super('Unable to refresh GraphQL websocket cookie');
  }
}

/** What a mail list catch-up follows: the break in Soup updates that ended,
 * or a pass for that break that did not read every list. */
type MailCatchUpReason = 'reconnect' | 'reattach' | 'retry';

/** How long one mail list catch-up holds off the next. */
export const MAIL_CATCH_UP_DEADLINE_MS = 30_000;
/** At most this long on top of `SUBSCRIBE_REGISTRATION_MS`, chosen at random:
 * a server restart ends every client's break at once. */
export const MAIL_CATCH_UP_SPREAD_MS = 5_000;
/** How long after a pass that did not read every list it is tried again. */
export const MAIL_CATCH_UP_RETRY_MS = 30_000;
/** At most this long on top of `SUBSCRIBE_REGISTRATION_MS`, chosen at random,
 * before the mounted queries read what a socket break kept from the cache: a
 * server restart ends every client's break at once. */
export const MISSED_UPDATES_SPREAD_MS = 5_000;

/**
 * Reads the first page of every mounted list that shows mail once more, after
 * Soup updates were off, and records how many lists it read. At the deadline
 * it stops waiting, and a read still waiting for an earlier one sends nothing.
 * Resolves to whether every list was read.
 */
function catchUpMailLists(reason: MailCatchUpReason): Promise<boolean> {
  return Telemetry.span('email.lists.catch_up', async (span) => {
    span.setAttr('email.catch_up.reason', reason);
    const stop = new AbortController();
    let timer: ReturnType<typeof setTimeout> | undefined;
    const deadline = new Promise<undefined>((resolve) => {
      timer = setTimeout(() => {
        stop.abort();
        resolve(undefined);
      }, MAIL_CATCH_UP_DEADLINE_MS);
    });
    const outcome = await Promise.race([
      revalidateMailListsAfterMissedUpdates(span, stop.signal),
      deadline,
    ]);
    clearTimeout(timer);
    if (!outcome) {
      span.setAttr('email.catch_up.timed_out', true);
      span.error('Mail list catch-up timed out');
      return false;
    }
    span.setAttr('email.catch_up.lists', outcome.read);
    span.setAttr('email.catch_up.failed', outcome.failed);
    if (outcome.failed > 0) span.error('Mail list catch-up read failed');
    return outcome.failed === 0;
  });
}

const RETRYABLE_WEBSOCKET_CLOSE_CODES = new Set([
  1001, // endpoint is temporarily going away
  1005, // no close status received
  1006, // abnormal network closure
  1012, // service restart
  1013, // try again later
  1014, // bad gateway
  4408, // connection initialisation timeout
  4499, // terminated by the client, as a socket that stopped answering
  4504, // connection acknowledgement timeout
]);

/** Retry transient transport failures, but not auth or protocol failures. */
export function shouldRetryGraphqlSoupWebSocket(error: unknown): boolean {
  if (error !== null && typeof error === 'object' && 'code' in error) {
    const code = (error as { code?: unknown }).code;
    return (
      typeof code === 'number' && RETRYABLE_WEBSOCKET_CLOSE_CODES.has(code)
    );
  }

  if (error instanceof GraphqlSoupWebSocketAuthUnavailableError) return true;

  // Browser websocket network failures arrive as Events. Other errors thrown
  // while resolving auth or processing the protocol are not retryable.
  return typeof Event !== 'undefined' && error instanceof Event;
}

/**
 * Calls `listener` when the app returns to the foreground or regains
 * connectivity, when a waiting reconnect should stop waiting.
 */
function onReconnectOpportunity(listener: () => void): () => void {
  const onVisible = () => {
    if (document.visibilityState === 'visible') listener();
  };
  let subscribed = false;
  const unsubscribeNative = subscribeNativeNetworkStatus((status) => {
    // The first call reports the current status, not a change.
    if (subscribed && status === 'online') listener();
  });
  subscribed = true;
  document.addEventListener('visibilitychange', onVisible);
  addEventListener('online', listener);
  return () => {
    unsubscribeNative();
    document.removeEventListener('visibilitychange', onVisible);
    removeEventListener('online', listener);
  };
}

// Reconnect waits under way, ended early by wakeGraphqlSoupWebSocketRetries.
const retryWaits = new Set<() => void>();

/**
 * Ends every reconnect wait now. A login as another account calls it: the
 * backoff earned by the previous account's socket must not hold the new
 * account's for up to a minute.
 */
export function wakeGraphqlSoupWebSocketRetries(): void {
  for (const finish of [...retryWaits]) finish();
}

/**
 * Waits before reconnect attempt `retries`: graphql-ws's randomized
 * exponential backoff, capped at a minute, and cut short when the app returns
 * to the foreground or regains connectivity, or when a login as another account wakes it.
 */
export function waitToRetryGraphqlSoupWebSocket(
  retries: number
): Promise<void> {
  const delay =
    Math.min(1000 * 2 ** retries, MAX_RETRY_DELAY_MS) +
    300 +
    Math.random() * 2_700;
  return new Promise((resolve) => {
    const finish = () => {
      clearTimeout(timer);
      stopListening();
      retryWaits.delete(finish);
      resolve();
    };
    const timer = setTimeout(finish, delay);
    const stopListening = onReconnectOpportunity(finish);
    retryWaits.add(finish);
  });
}

/** How long a socket checked by {@link createGraphqlSoupWebSocketLiveness} has to answer. */
export const GRAPHQL_SOUP_WEBSOCKET_PONG_TIMEOUT_MS = 5_000;

type LivenessSocket = { readonly readyState: number; send(data: string): void };

/** graphql-ws reports the socket it built with `webSocketImpl` as `unknown`. */
function isLivenessSocket(value: unknown): value is LivenessSocket {
  return (
    value !== null &&
    typeof value === 'object' &&
    'readyState' in value &&
    typeof value.readyState === 'number' &&
    'send' in value &&
    typeof value.send === 'function'
  );
}

/**
 * Pings the connected socket when the app returns to the foreground or
 * regains connectivity, and terminates it when the server does not answer.
 *
 * A phone that sleeps with the app open can wake to a socket the network
 * dropped without a close frame. It still reads as open, so graphql-ws never
 * reconnects it: subscriptions hear nothing, and nothing that refetches on a
 * reconnect runs. Terminating it lets graphql-ws reconnect, and the reconnect
 * tells every follower to refetch what it missed.
 */
export function createGraphqlSoupWebSocketLiveness(terminate: () => void): {
  connected(socket: unknown): void;
  pong(received: boolean): void;
  closed(): void;
} {
  let socket: LivenessSocket | undefined;
  let stopListening: (() => void) | undefined;
  let waiting:
    | { timeout: ReturnType<typeof setTimeout>; span: Span }
    | undefined;

  const settle = (outcome: 'answered' | 'closed' | 'terminated') => {
    if (!waiting) return;
    clearTimeout(waiting.timeout);
    waiting.span.setAttr('websocket.outcome', outcome);
    waiting.span.end();
    waiting = undefined;
  };
  const check = () => {
    if (!socket || socket.readyState !== WebSocket.OPEN || waiting) return;
    const span = Telemetry.span('graphql_soup.websocket.liveness_check');
    socket.send(JSON.stringify({ type: 'ping' }));
    waiting = {
      span,
      timeout: setTimeout(() => {
        settle('terminated');
        terminate();
      }, GRAPHQL_SOUP_WEBSOCKET_PONG_TIMEOUT_MS),
    };
  };

  return {
    connected(next) {
      socket = isLivenessSocket(next) ? next : undefined;
      stopListening ??= onReconnectOpportunity(check);
    },
    pong(received) {
      if (received) settle('answered');
    },
    closed() {
      socket = undefined;
      settle('closed');
      stopListening?.();
      stopListening = undefined;
    },
  };
}

/** Converts a DSS HTTP origin into its Soup GraphQL websocket endpoint. */
export function buildGraphqlSoupWebSocketUrl(
  dssHost: string,
  apiToken?: string
): string {
  const url = new URL(
    `${dssHost.replace(/\/$/, '')}${SOUP_GRAPHQL_WEBSOCKET_PATH}`
  );
  if (url.protocol === 'http:') url.protocol = 'ws:';
  else if (url.protocol === 'https:') url.protocol = 'wss:';
  else if (url.protocol !== 'ws:' && url.protocol !== 'wss:') {
    throw new Error(`unsupported GraphQL websocket protocol ${url.protocol}`);
  }
  if (apiToken) url.searchParams.set('macro-api-token', apiToken);
  return url.toString();
}

type GraphqlSoupWebSocketAuth = {
  dssHost: string;
  bearerTokenAuth: boolean;
  getApiToken: () => Promise<string>;
  refreshCookieAuth: () => Promise<Result<void, { code: string }[]>>;
};

/** Creates the reconnect-safe URL resolver used by graphql-ws. */
export function createGraphqlSoupWebSocketUrlResolver({
  dssHost,
  bearerTokenAuth,
  getApiToken,
  refreshCookieAuth,
}: GraphqlSoupWebSocketAuth): () => Promise<string> {
  return async () => {
    if (bearerTokenAuth) {
      const apiToken = await getApiToken();
      if (!apiToken) throw new Error('No Macro API token');
      return buildGraphqlSoupWebSocketUrl(dssHost, apiToken);
    }

    // The websocket upgrade authenticates with the refreshed cookie. Only a
    // rejected session is final; a refresh lost to an outage retries.
    const refreshed = await refreshCookieAuth();
    if (refreshed.isErr()) {
      if (refreshed.error.some((error) => error.code === 'UNAUTHORIZED')) {
        throw new Error('GraphQL websocket session was rejected');
      }
      throw new GraphqlSoupWebSocketAuthUnavailableError();
    }
    return buildGraphqlSoupWebSocketUrl(dssHost);
  };
}

export type GraphqlNotificationPatch =
  NotificationUpdatesSubscription['notificationUpdates'];

type NotificationPatchListener = (patch: GraphqlNotificationPatch) => void;

const notificationPatchListeners = new Set<NotificationPatchListener>();

/** Subscribes to live notification receipt, without waiting for persistence. */
export function subscribeToGraphqlNotificationPatches(
  listener: NotificationPatchListener
): () => void {
  notificationPatchListeners.add(listener);
  return () => notificationPatchListeners.delete(listener);
}

export function publishNotificationPatch(
  patch: GraphqlNotificationPatch,
  span: Pick<Span, 'error'>
): void {
  for (const listener of notificationPatchListeners) {
    try {
      listener(patch);
    } catch (error) {
      span.error(error);
      Telemetry.error(error, { surface: 'graphql-notifications' });
    }
  }
}

const LIVE_UPDATE_SUBSCRIPTIONS: readonly {
  document: Parameters<Client['subscription']>[0];
  errorMessage: string;
}[] = [
  {
    document: ActivityUpdatesDocument,
    errorMessage: 'GraphQL activity updates subscription error',
  },
  {
    document: SoupUpdatesDocument,
    errorMessage: 'GraphQL Soup updates subscription error',
  },
  {
    document: NotificationUpdatesDocument,
    errorMessage: 'GraphQL notification updates subscription error',
  },
  {
    document: AiUsageUpdatesDocument,
    errorMessage: 'GraphQL AI usage updates subscription error',
  },
] as const;

/** The AI usage meter's summary, in this page's query cache. */
const AI_USAGE_SUMMARY: AiUsageSummaryCache = {
  apply: setAiBillingSummary,
  resync: invalidateAiBillingSummary,
};

/** Owns the realtime subscriptions served by the Soup GraphQL websocket. */
export function createGraphqlSoupSubscriptionsLifecycle(
  options: {
    suspendOnPagehide?: boolean;
    /** Reads every mounted query again, after updates pushed while the
     * socket was down never reached the cache. */
    onUpdatesMissed?: () => void;
    /** Where pushed AI usage goes; the page's summary query by default. */
    aiUsage?: AiUsageSummaryCache;
  } = {}
): {
  replace(
    client?: Pick<Client, 'subscription' | 'query'>,
    host?: CacheHost
  ): void;
  connected(): void;
  /** The websocket connected: subscriptions now reach the server. */
  socketConnected(): void;
  /** The websocket closed: nothing published until it reconnects arrives. */
  socketClosed(): void;
  /** Since when, in epoch milliseconds, Soup updates have reached the cache
   * host without a break: the socket stayed open and the subscriptions that
   * write the cache stayed attached. Undefined while they do not. */
  updatesLiveSince(): number | undefined;
  receivesSoupUpdates(): boolean;
  soupSubscription(): object | undefined;
  dispose(): void;
} {
  let currentClient: Pick<Client, 'subscription' | 'query'> | undefined;
  let currentHost: CacheHost | undefined;
  let soupSubscription: object | undefined;
  let suspended = false;
  let unsubscribes: Array<() => void> = [];
  let activity: ReturnType<typeof createActivityUpdatesHandler> | undefined;
  let aiUsage: ReturnType<typeof createAiUsageUpdatesHandler> | undefined;
  let channels: ReturnType<typeof createChannelListUpdatesHandler> | undefined;
  let channelStream: ChannelStream | undefined;
  let stopWatchingChannelFlags: (() => void) | undefined;
  let generation = 0;
  let signaledFailure = false;
  let socketConnections = 0;
  // Mail pushed while Soup updates were off never reached the cache. Once the
  // server listens again (`SUBSCRIBE_REGISTRATION_MS` after the break ends,
  // which also covers most read replica lag), each mounted list that shows
  // mail reads its first page again; a hidden tab waits until it shows. Breaks
  // that end close together get one pass, and one ending during a pass one
  // more after it.
  let mailCatchUpReason: MailCatchUpReason = 'reconnect';
  let mailCatchUpTimer: ReturnType<typeof setTimeout> | undefined;
  let catchingUpMail = false;
  let mailCatchUpQueued = false;
  // A pass for this break that did not read every list was tried again.
  let mailCatchUpRetried = false;
  // Counts the breaks whose end started a catch-up.
  let mailBreak = 0;
  let disposed = false;
  const scheduleMailCatchUp = (reason: MailCatchUpReason, delayMs: number) => {
    mailCatchUpReason = reason;
    clearTimeout(mailCatchUpTimer);
    mailCatchUpTimer = setTimeout(() => {
      mailCatchUpTimer = undefined;
      mailCatchUp.request();
    }, delayMs);
  };
  const runMailCatchUp = async () => {
    try {
      const passBreak = mailBreak;
      const complete = await catchUpMailLists(mailCatchUpReason);
      // A list a failed or cut-short read left behind gets one more pass
      // for this break, unless a later break ended meanwhile or a pass waits
      // behind this one, which bring their own.
      if (
        !complete &&
        !mailCatchUpRetried &&
        !disposed &&
        mailBreak === passBreak &&
        !mailCatchUpQueued
      ) {
        mailCatchUpRetried = true;
        scheduleMailCatchUp('retry', MAIL_CATCH_UP_RETRY_MS);
      }
    } finally {
      catchingUpMail = false;
    }
    // The pass that waited behind this one starts as any pass does: once the
    // latest break's server listens and the tab shows.
    if (mailCatchUpQueued && !disposed) {
      mailCatchUpQueued = false;
      mailCatchUp.request();
    }
  };
  // A pass waiting for the tab to show, or behind another, runs only while
  // updates flow: once the socket closes, its reconnect brings the next.
  const mailCatchUp = createHiddenDeferral(() => {
    // A pass a hidden tab held for an earlier break waits for the timer of
    // the break that ended since.
    if (disposed || !socketOpen || mailCatchUpTimer !== undefined) return;
    if (catchingUpMail) {
      mailCatchUpQueued = true;
      return;
    }
    catchingUpMail = true;
    fireAndForget(runMailCatchUp(), 'graphql-soup-subscriptions');
  });
  // Everything else pushed during the break is in neither the cache nor what
  // the mounted queries show. Once the server listens again they read it, a
  // hidden tab when it shows; breaks that end close together get one read.
  let stopWatchingForReattach: (() => void) | undefined;
  let missedUpdatesTimer: ReturnType<typeof setTimeout> | undefined;
  // A set waiting to reattach schedules the read itself once it has.
  const missedUpdates = createHiddenDeferral(() => {
    if (
      disposed ||
      !socketOpen ||
      missedUpdatesTimer !== undefined ||
      stopWatchingForReattach !== undefined
    )
      return;
    options.onUpdatesMissed?.();
  });
  const readMissedUpdatesOnceLive = () => {
    if (!options.onUpdatesMissed) return;
    clearTimeout(missedUpdatesTimer);
    missedUpdatesTimer = setTimeout(
      () => {
        missedUpdatesTimer = undefined;
        missedUpdates.request();
      },
      SUBSCRIBE_REGISTRATION_MS + Math.random() * MISSED_UPDATES_SPREAD_MS
    );
  };
  const catchUpMailOnceLive = (reason: MailCatchUpReason) => {
    mailBreak += 1;
    mailCatchUpRetried = false;
    scheduleMailCatchUp(
      reason,
      SUBSCRIBE_REGISTRATION_MS + Math.random() * MAIL_CATCH_UP_SPREAD_MS
    );
  };
  let soupUpdatesActive = false;
  let socketOpen = false;
  // The set writes the cache (it holds SoupUpdates), and none of its
  // subscriptions has ended, failed, or failed to write the cache since.
  let attached = false;
  const [liveSince, setLiveSince] = createSignal<number | undefined>();
  // Updates reach the cache from now on, once the set that writes it is
  // attached on an open socket.
  const markLive = () => {
    if (
      socketOpen &&
      attached &&
      currentHost !== undefined &&
      !currentHost.disabled
    )
      setLiveSince(Date.now() + SUBSCRIBE_REGISTRATION_MS);
  };

  // graphql-ws retries transient failures itself and gives up only on ones a
  // timer cannot fix (a rejected session, a protocol error). Reattach the set
  // when the app returns to the foreground or regains connectivity instead.
  const reattachOnNextOpportunity = () => {
    stopWatchingForReattach ??= onReconnectOpportunity(() => {
      lifecycle.replace(currentClient, currentHost);
      // On a socket that stayed open no reconnect follows to catch mail up.
      if (!socketOpen) return;
      catchUpMailOnceLive('reattach');
      // What the ended subscriptions missed is a break too; a read still
      // waiting, on its timer or for a hidden tab, waits for the new set.
      readMissedUpdatesOnceLive();
    });
  };

  const unsubscribeAll = () => {
    attached = false;
    setLiveSince(undefined);
    generation += 1;
    soupUpdatesActive = false;
    soupSubscription = undefined;
    stopWatchingForReattach?.();
    stopWatchingForReattach = undefined;
    for (const unsubscribe of unsubscribes) unsubscribe();
    unsubscribes = [];
    activity?.dispose();
    activity = undefined;
    aiUsage?.dispose();
    aiUsage = undefined;
    channels?.dispose();
    channels = undefined;
    stopWatchingChannelFlags?.();
    stopWatchingChannelFlags = undefined;
    channelStream?.dispose();
    channelStream = undefined;
  };

  const onPagehide = () => {
    suspended = true;
    if (currentClient) channelNotificationRefresh(currentClient).suspend(true);
    // The graphql-ws client is lazy: removing all subscriptions closes the
    // socket without permanently disposing it, so it can reconnect on restore.
    unsubscribeAll();
  };
  const onPageshow = (event: PageTransitionEvent) => {
    if (!event.persisted || !suspended) return;
    suspended = false;
    if (currentClient) channelNotificationRefresh(currentClient).suspend(false);
    lifecycle.replace(currentClient, currentHost);
  };
  if (options.suspendOnPagehide) {
    addEventListener('pagehide', onPagehide);
    addEventListener('pageshow', onPageshow);
  }

  // The flag can load after the socket starts, so a host channels may come to
  // read from waits for it; once followed, a flag refresh never stops it.
  const startFollowing = (
    client: Pick<Client, 'subscription' | 'query'>,
    host: CacheHost
  ) => {
    channelStream = startChannelStream(client, host);
    if (channelStream && socketOpen) channelStream.connected();
    return channelStream !== undefined;
  };
  const followChannelChanges = (
    client: Pick<Client, 'subscription' | 'query'>,
    host: CacheHost
  ) => {
    if (startFollowing(client, host)) return;
    stopWatchingChannelFlags = onChannelFlagsChanged(() => {
      if (channelStream || currentClient !== client || currentHost !== host)
        return;
      if (!startFollowing(client, host)) return;
      stopWatchingChannelFlags?.();
      stopWatchingChannelFlags = undefined;
    });
  };

  const lifecycle = {
    replace(client?: Pick<Client, 'subscription' | 'query'>, host?: CacheHost) {
      if (currentClient && currentClient !== client)
        disposeChannelNotificationRefresh(currentClient);
      const resubscribed = currentClient === client && activity !== undefined;
      currentClient = client;
      currentHost = host;
      unsubscribeAll();
      if (!client || suspended) return;
      activity = createActivityUpdatesHandler(client);
      aiUsage = createAiUsageUpdatesHandler(
        options.aiUsage ?? AI_USAGE_SUMMARY
      );
      // Ending the last set dropped a refresh that was not due yet, and missed
      // what is pushed before this one starts.
      if (resubscribed) {
        activity.reconnect();
        aiUsage.reconnect();
      }
      channels = createChannelListUpdatesHandler(client, host);
      const activityHandler = activity;
      const aiUsageHandler = aiUsage;
      const channelHandler = channels;
      if (host && !host.disabled) followChannelChanges(client, host);

      soupUpdatesActive = !!host && !host.disabled;
      const subscriptions = soupUpdatesActive
        ? LIVE_UPDATE_SUBSCRIPTIONS
        : LIVE_UPDATE_SUBSCRIPTIONS.filter(
            ({ document }) => document !== SoupUpdatesDocument
          );
      if (soupUpdatesActive) soupSubscription = {};
      const setGeneration = generation;
      // A subscription that failed or ended misses what follows, and no
      // reconnect of the socket brings it back: only a new set does, on the
      // next foreground or online signal.
      const lost = () => {
        if (setGeneration !== generation) return;
        attached = false;
        setLiveSince(undefined);
        reattachOnNextOpportunity();
      };
      // An update the cache failed to take is missed, but the subscription
      // still delivers what follows: updates reach the cache again from now.
      // A late result of a replaced set can land here too (urql shares the
      // operation), which only restarts the count.
      const missed = () => {
        if (setGeneration !== generation || !attached) return;
        setLiveSince(undefined);
        markLive();
      };
      attached = host !== undefined && !host.disabled;
      unsubscribes = subscriptions.map(({ document, errorMessage }) => {
        // A Soup updates stream that ends without an error fell behind while
        // the socket stays up: the channel lists reconcile now. After an error
        // they reconcile when the next set attaches.
        const end = (clean: boolean) => {
          if (
            setGeneration === generation &&
            document === SoupUpdatesDocument &&
            soupUpdatesActive
          ) {
            soupUpdatesActive = false;
            soupSubscription = undefined;
            if (clean) channelHandler.reconnect();
          }
          lost();
        };
        const subscription = pipe(
          client.subscription(document, {}),
          // The server can end one with no result at all (a subscriber
          // that fell behind), which urql passes on only as the end.
          onEnd(() => end(true)),
          subscribe((result) => {
            if (document === ActivityUpdatesDocument) {
              activityHandler.onResult(
                result as OperationResult<ActivityUpdatesSubscription>
              );
            }
            if (document === AiUsageUpdatesDocument) {
              aiUsageHandler.onResult(
                result as OperationResult<AiUsageUpdatesSubscription>
              );
            }
            if (document === SoupUpdatesDocument && result.data != null) {
              const patches = (result.data as SoupUpdatesSubscription)
                .soupUpdates;
              const metadata = normalizedCacheResultMetadata(result);
              const cacheEffectsApplied =
                metadata?.source === 'live-network' &&
                metadata.cacheEffectsApplied === true;
              fireAndForget(
                revalidateCallListsForSoupUpdates(patches, cacheEffectsApplied),
                'graphql-soup-subscriptions'
              );
              fireAndForget(
                revalidateInitiativeListsForSoupUpdates(patches),
                'graphql-soup-subscriptions'
              );
              fireAndForget(
                revalidateMailAttachmentListsForSoupUpdates(
                  patches,
                  cacheEffectsApplied
                ),
                'graphql-soup-subscriptions'
              );
              dropDeletedSearchResults(patches);
              channelHandler.onSoupUpdates(patches, cacheEffectsApplied);
            }
            if (
              document === NotificationUpdatesDocument &&
              result.data != null
            ) {
              const patch = (result.data as NotificationUpdatesSubscription)
                .notificationUpdates;
              // Cache-dependent channel reconciliation stays behind persistence;
              // notificationReceiptExchange already dispatched the live event.
              const metadata = normalizedCacheResultMetadata(result);
              fireAndForget(
                channelHandler.onPatch(
                  patch,
                  metadata?.source === 'live-network' &&
                    metadata.cacheEffectsApplied === true
                ),
                'graphql-soup-subscriptions'
              );
            }
            if (result.error) {
              console.warn(errorMessage, result.error);
              if (!signaledFailure) {
                signaledFailure = true;
                Telemetry.error(result.error, {
                  'error.source': 'graphql-soup-websocket',
                });
              }
            }
            // An error may have ended the subscription, or dropped what it
            // delivered: urql gives no end after a GraphQL error. urql ends a
            // subscription with a final `hasNext: false` result.
            if (result.error || result.hasNext === false) end(!result.error);
            const metadata = normalizedCacheResultMetadata(result);
            if (
              metadata?.source === 'live-network' &&
              metadata.cacheEffectsApplied === false
            )
              missed();
          })
        );
        return () => subscription.unsubscribe();
      });
      markLive();
      if (resubscribed && soupUpdatesActive) channelHandler.reconnect();
    },
    connected: () => {
      signaledFailure = false;
      activity?.reconnect();
      aiUsage?.reconnect();
      channels?.reconnect();
      markLive();
    },
    socketConnected() {
      socketOpen = true;
      lifecycle.connected();
      channelStream?.connected();
      // A cache resume calls `connected` alone and reads every query again.
      socketConnections += 1;
      if (socketConnections > 1) {
        catchUpMailOnceLive('reconnect');
        readMissedUpdatesOnceLive();
      }
    },
    socketClosed() {
      socketOpen = false;
      setLiveSince(undefined);
      channelStream?.disconnected();
      // Updates are off again: the reconnect that ends this break catches up.
      clearTimeout(mailCatchUpTimer);
      mailCatchUpTimer = undefined;
      mailCatchUpQueued = false;
      clearTimeout(missedUpdatesTimer);
      missedUpdatesTimer = undefined;
    },
    updatesLiveSince() {
      const since = liveSince();
      return currentHost && !currentHost.disabled ? since : undefined;
    },
    receivesSoupUpdates: () => soupUpdatesActive,
    soupSubscription: () =>
      currentHost && !currentHost.disabled ? soupSubscription : undefined,
    dispose() {
      if (options.suspendOnPagehide) {
        removeEventListener('pagehide', onPagehide);
        removeEventListener('pageshow', onPageshow);
      }
      if (currentClient) disposeChannelNotificationRefresh(currentClient);
      currentClient = undefined;
      currentHost = undefined;
      unsubscribeAll();
      disposed = true;
      clearTimeout(mailCatchUpTimer);
      mailCatchUp.dispose();
      clearTimeout(missedUpdatesTimer);
      missedUpdates.dispose();
    },
  };
  return lifecycle;
}
