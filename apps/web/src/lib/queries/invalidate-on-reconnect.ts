import { fireAndForget } from '@core/util/fireAndForget';
import { createReconnectEffect } from '@macro-inc/collaboration/websocket';
import { ws } from '@service-connection/websocket';
import { callKeys } from './call/keys';
import { queryClient } from './client';

/**
 * The query-key roots that connection-gateway frames keep current, and so may
 * have missed frames while the socket was down. Roots the socket's Open
 * handlers or tracked-entity replay already read again on every reconnect are
 * left out: `bot-owner-profiles`, `pullRequestMention`, `systemStatus`, the
 * `agentSession` preview and `messages`. Every other root is fed by its own reads, pushes on
 * other sockets or polling, which a gateway reconnect does not change.
 */
export const GATEWAY_FED_QUERY_ROOTS: ReadonlySet<string> = new Set([
  'accessRequests',
  'agentSessionChanges',
  'agentSessionMentions',
  'agents',
  'bots',
  'calendar',
  'calendar-team',
  'call',
  'channel',
  'chat',
  'database-views',
  'databases',
  'email',
  'entity',
  'external-chats',
  'forms',
  'harnesses',
  'history',
  'import',
  'preview',
  'scheduledAction',
  'slack-import',
  'soup',
  'whatsapp-linked',
]);

const GATEWAY_FED = {
  predicate: ({ queryKey: [root] }: { queryKey: readonly unknown[] }) =>
    typeof root === 'string' && GATEWAY_FED_QUERY_ROOTS.has(root),
};

/**
 * Marks the gateway-fed queries stale; active ones read again in the
 * background. A read started during the outage could answer from before a
 * frame it missed, and invalidating would join it, so it is dropped first.
 */
export async function invalidateGatewayFedQueries(): Promise<void> {
  await queryClient.cancelQueries(GATEWAY_FED);
  queryClient.invalidateQueries(GATEWAY_FED);
}

export function useInvalidateQueriesOnReconnect(): void {
  createReconnectEffect(ws, () =>
    fireAndForget(invalidateGatewayFedQueries(), 'gateway-reconnect')
  );
}

/**
 * Web and desktop read only the active calls again on a gateway reconnect:
 * their start and end frames have no other recovery, and the call sidebar
 * would keep a call that ended while the socket was down. Native mobile reads
 * them with the rest (`useInvalidateQueriesOnReconnect`).
 */
export function useRefreshActiveCallsOnReconnect(): void {
  createReconnectEffect(ws, () =>
    fireAndForget(refreshActiveCalls(), 'active-calls-reconnect')
  );
}

/** A read started during the outage could still hold a call that ended in it. */
export async function refreshActiveCalls(): Promise<void> {
  const queryKey = callKeys.allActive.queryKey;
  await queryClient.cancelQueries({ queryKey });
  queryClient.invalidateQueries({ queryKey });
}
