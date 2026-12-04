/**
 * The link from a chat card to an agent's permissions in Settings → Agents:
 * the settings pane's `agent-permissions` search namespace. The Agents page
 * reads it with `createSearchParams(AGENT_PERMISSIONS_SEARCH)` and, when
 * `permissions` is `open`, expands that agent's permissions. In the URL it is
 * `/app/settings/agents?s0.agent-permissions.agent=<id>&s0.agent-permissions.permissions=open`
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
  }),
  defaults: { agent: '', permissions: 'closed' as 'open' | 'closed' },
};

const CODEC = createSearchParamsCodec(AGENT_PERMISSIONS_SEARCH);

/** The search params that open `agentId`'s permissions. */
export function agentPermissionsSearchParams(
  agentId: string
): SerializedSearchParams | undefined {
  return CODEC.serialize({ agent: agentId, permissions: 'open' });
}
