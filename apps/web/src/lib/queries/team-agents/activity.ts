import { Telemetry } from '@macro-inc/observability';
import type { TeamAgentActivity, TeamAgents } from '@service-auth/team-agents';
import {
  createConnectionWebsocketEffect,
  parseWebsocketPayload,
} from '@service-connection/websocket';
import { z } from 'zod';
import { queryClient } from '../client';
import { isNotOlderActivity } from './activity-order';
import { teamAgentKeys } from './keys';

/**
 * The connection gateway's `team_agent_activity` message, sent to the people
 * tracking a 1:1 DM with an agent teammate when its status line changes.
 * Hand-written until the gateway's schema publishes it.
 */
const activityPushSchema = z.object({
  /** The agent's Macro user id, as `TeamAgent.userId`. */
  team_agent_id: z.string(),
  channel_id: z.string(),
  activity: z
    .object({
      line: z.string(),
      kind: z.enum(['working', 'idle']),
      // A line whose time doesn't parse can't be ordered: invalid.
      at: z.string().refine((at) => !Number.isNaN(Date.parse(at))),
      listeningUntil: z.string().nullable().optional(),
    })
    .nullable(),
});

/**
 * Writes an agent's status line into every cached team-agents list that
 * holds it, where its DM header reads it. A line older than the cached one
 * is dropped.
 */
export function storeTeamAgentActivity(
  agentUserId: string,
  activity: TeamAgentActivity | null
) {
  queryClient.setQueriesData<TeamAgents>(
    { queryKey: teamAgentKeys.list._def },
    (current) => {
      const agent = current?.agents.find((item) => item.userId === agentUserId);
      if (!current || !agent || !isNotOlderActivity(activity, agent.activity))
        return current;
      return {
        agents: current.agents.map((item) =>
          item.userId === agentUserId ? { ...item, activity } : item
        ),
      };
    }
  );
}

/** Applies one gateway message; anything else, or a malformed one, is ignored. */
export function applyTeamAgentActivityMessage(message: {
  type: string;
  data: unknown;
}) {
  if (message.type !== 'team_agent_activity') return;
  const parsed = activityPushSchema.safeParse(
    parseWebsocketPayload<unknown>(message.type, message.data)
  );
  if (!parsed.success) {
    Telemetry.warn('team_agent.activity_push_invalid', {
      'error.message': parsed.error.issues[0]?.message ?? 'invalid',
    });
    return;
  }
  storeTeamAgentActivity(parsed.data.team_agent_id, parsed.data.activity);
}

/** Keeps agents' status lines current from the gateway while mounted. */
export function useTeamAgentActivityUpdates() {
  createConnectionWebsocketEffect(applyTeamAgentActivityMessage);
}

/**
 * The connection gateway's `team_agent_tasks_changed` message, sent to the
 * people tracking a 1:1 DM with an agent teammate when a task assigned to
 * it is created or changes. It carries no task: the reader reads its own
 * list again. Hand-written until the gateway's schema publishes it.
 */
const tasksChangedPushSchema = z.object({
  /** The agent's Macro user id, as `TeamAgent.userId`. */
  team_agent_id: z.string(),
  channel_id: z.string(),
});

/**
 * Whether a gateway message says `agentUserId`'s tasks changed; anything
 * else, or a malformed one, is not.
 */
export function isTeamAgentTasksChanged(
  message: { type: string; data: unknown },
  agentUserId: string
): boolean {
  if (message.type !== 'team_agent_tasks_changed') return false;
  const parsed = tasksChangedPushSchema.safeParse(
    parseWebsocketPayload<unknown>(message.type, message.data)
  );
  if (!parsed.success) {
    Telemetry.warn('team_agent.tasks_changed_push_invalid', {
      'error.message': parsed.error.issues[0]?.message ?? 'invalid',
    });
    return false;
  }
  return parsed.data.team_agent_id === agentUserId;
}

/** Calls `onChanged` whenever the agent's tasks change, while mounted. */
export function useTeamAgentTasksChanged(
  agentUserId: () => string,
  onChanged: () => void
) {
  createConnectionWebsocketEffect((message) => {
    if (isTeamAgentTasksChanged(message, agentUserId())) onChanged();
  });
}
