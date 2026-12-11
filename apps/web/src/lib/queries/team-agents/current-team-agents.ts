import { useFeatureFlag } from '@app/lib/analytics/posthog';
import { enableAgentTeammates } from '@core/constant/featureFlags';
import type { TeamAgent } from '@service-auth/team-agents';
import type { Accessor } from 'solid-js';
import { queryReadyGate } from '../gate';
import { useCurrentTeamQuery } from '../team/teams';
import { useTeamAgentsQuery } from './team-agents';

/**
 * Whether agent teammates are read: `enable-agent-teammates` has answered
 * on, and `when` holds.
 */
export function useAgentTeammatesEnabled(
  when: Accessor<boolean> = () => true
): Accessor<boolean> {
  const flag = useFeatureFlag(enableAgentTeammates);
  return () => when() && !flag().loading && flag().enabled;
}

/**
 * A team's agent teammates while `enabled`, kept through a failed refresh;
 * none before the first read.
 */
export function useEnabledTeamAgents(
  teamId: Accessor<string>,
  enabled: Accessor<boolean>
) {
  const query = useTeamAgentsQuery(teamId, enabled);
  const agents = (): TeamAgent[] =>
    enabled() && queryReadyGate(query) ? query.data.agents : [];
  return { query, agents };
}

/**
 * The current team's agent teammates, read once agent teammates are enabled
 * and `when` holds. `team` is the current team's read, kept through a failed
 * refresh like the agents.
 */
export function useCurrentTeamAgents(when?: Accessor<boolean>) {
  const enabled = useAgentTeammatesEnabled(when);
  const team = useCurrentTeamQuery(enabled);
  // No team (null) has no agents; the query stays off without an id.
  const { query, agents } = useEnabledTeamAgents(
    () => (queryReadyGate(team) ? (team.data?.team.id ?? '') : ''),
    enabled
  );
  return { enabled, team, query, agents };
}

/**
 * The current team's agent teammate `userId` names; undefined for anyone
 * else, and while the team or its agents load.
 */
export function useTeamAgent(
  userId: Accessor<string | undefined>
): Accessor<TeamAgent | undefined> {
  const { agents } = useCurrentTeamAgents(() => !!userId());
  return () => {
    const id = userId();
    if (!id) return undefined;
    return agents().find((agent) => agent.userId === id);
  };
}
