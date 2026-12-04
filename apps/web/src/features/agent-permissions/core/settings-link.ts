/**
 * The link from a chat card to an agent's permissions in Settings → Agents:
 * the settings pane's `agent-permissions` search namespace. The Agents page
 * reads it with `createSearchParams(AGENT_PERMISSIONS_SEARCH)` and, when
 * `permissions` is `open`, expands that agent's permissions. In the URL it is
 * `/app/settings/agents?s0.agent-permissions.agent=<id>&s0.agent-permissions.permissions=open`
 * (`s0` is the pane). `returnTo`, when set, is the app path of the
 * conversation that linked there: the page shows "← Back to conversation".
 */

import {
  createSearchParamsCodec,
  type SerializedSearchParams,
} from '@app/lib/split-router';
import { z } from 'zod';

export const AGENT_PERMISSIONS_SEARCH = {
  namespace: 'agent-permissions',
  schema: z.object({
    /** The agent (bot) id whose permissions to show. */
    agent: z.string(),
    permissions: z.enum(['open', 'closed']),
    /** The conversation's app path, e.g. `/app/chat/<id>`; '' for none. */
    returnTo: z.string(),
  }),
  defaults: {
    agent: '',
    permissions: 'closed' as 'open' | 'closed',
    returnTo: '',
  },
};

const CODEC = createSearchParamsCodec(AGENT_PERMISSIONS_SEARCH);

/** The search params that open `agentId`'s permissions. */
export function agentPermissionsSearchParams(
  agentId: string,
  options?: { returnTo?: string }
): SerializedSearchParams | undefined {
  return CODEC.serialize({
    agent: agentId,
    permissions: 'open',
    returnTo: options?.returnTo ?? '',
  });
}

/**
 * A `returnTo` worth showing a Back link for: an app path, never another
 * origin (the param comes from a URL anyone can write).
 */
export function safeReturnTo(returnTo: string): string | undefined {
  return returnTo.startsWith('/app/') && !returnTo.startsWith('//')
    ? returnTo
    : undefined;
}
