import { createReconnectEffect } from '@macro-inc/collaboration/websocket';
import { ws } from '@service-connection/websocket';
import { queryClient } from './client';

/**
 * The query-key roots that connection-gateway frames keep current, and so may
 * have missed frames while the socket was down. Roots the socket's Open
 * handlers or tracked-entity replay already read again on every reconnect are
 * left out: `bot-owner-profiles`, `pullRequestMention`, the `agentSession`
 * preview and `messages`. Every other root is fed by its own reads, pushes on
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
  'systemStatus',
  'whatsapp-linked',
]);

/** Marks the gateway-fed queries stale; active ones read again in the background. */
export function invalidateGatewayFedQueries(): void {
  queryClient.invalidateQueries({
    predicate: ({ queryKey: [root] }) =>
      typeof root === 'string' && GATEWAY_FED_QUERY_ROOTS.has(root),
  });
}

export function useInvalidateQueriesOnReconnect(): void {
  createReconnectEffect(ws, invalidateGatewayFedQueries);
}
