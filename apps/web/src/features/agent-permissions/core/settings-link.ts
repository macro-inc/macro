/**
 * The link from a chat card to an agent's permissions in Settings → Agents:
 * the settings pane's `agent-permissions` search namespace. The Agents page
 * reads it with `createSearchParams(AGENT_PERMISSIONS_SEARCH)` and, when
 * `permissions` is `open`, expands that agent's permissions; `returnTo` is
 * the app path the link came from, for "Back to conversation". In the URL it
 * is `/app/settings/agents?s0.agent-permissions.agent=<id>&s0.agent-permissions.permissions=open&s0.agent-permissions.returnTo=<path>`
 * (`s0` is the pane).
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
    /** The app path to go back to, e.g. the conversation; empty for none. */
    returnTo: z.string(),
  }),
  defaults: {
    agent: '',
    permissions: 'closed' as 'open' | 'closed',
    returnTo: '',
  },
};

const CODEC = createSearchParamsCodec(AGENT_PERMISSIONS_SEARCH);

/**
 * The search params that open `agentId`'s permissions, coming back to
 * `returnTo` (an app path such as the conversation's).
 */
export function agentPermissionsSearchParams(
  agentId: string,
  returnTo = ''
): SerializedSearchParams | undefined {
  return CODEC.serialize({ agent: agentId, permissions: 'open', returnTo });
}
