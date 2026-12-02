import { useFeatureFlag } from '@app/lib/analytics/posthog';
import { t } from '@app/lib/i18n';
import { toast } from '@core/component/Toast/Toast';
import { enableAgentTeammates } from '@core/constant/featureFlags';
import { throwOnErr } from '@core/util/result';
import { queryClient } from '@queries/client';
import { computerKeys } from '@queries/computers/keys';
import { useCurrentTeamQuery, useUserTeamsQuery } from '@queries/team/teams';
import { teamAgentKeys } from '@queries/team-agents/keys';
import { useTeamAgentsQuery } from '@queries/team-agents/team-agents';
import { computersClient } from '@service-auth/computers';
import type { TeamAgent } from '@service-auth/team-agents';
import { type Accessor, createSignal } from 'solid-js';
import {
  type TeamAgentRunState,
  teamAgentRunState,
} from '../core/team-agent-setup';

/**
 * The email domain every hosted agent teammate's account has
 * (`team_agents::domain::models::AGENT_EMAIL_DOMAIN`); an agent account that
 * signed itself up has its own.
 */
const HOSTED_AGENT_DOMAIN = 'agents.macro.invalid';

function isHostedAgentAccount(userId: string): boolean {
  return userId.split('@').at(-1)?.toLowerCase() === HOSTED_AGENT_DOMAIN;
}

/**
 * Whether the agent teammate `userId` names can answer, from the same
 * source as its row in Members: the team's agents (its computer's state).
 * `agent` is undefined for anyone who is not one of the team's agent
 * teammates.
 */
export function useTeamAgentStatus(userId: Accessor<string | undefined>) {
  const flag = useFeatureFlag(enableAgentTeammates);
  const enabled = () => !!userId() && !flag().loading && flag().enabled;
  const team = useCurrentTeamQuery(enabled);
  const agents = useTeamAgentsQuery(
    // No team (null) has no agents; the query stays off without an id.
    () => (team.isSuccess ? (team.data?.team.id ?? '') : ''),
    enabled
  );

  const agent = (): TeamAgent | undefined => {
    if (!enabled() || !agents.isSuccess) return undefined;
    return agents.data.agents.find((item) => item.userId === userId());
  };

  const state = (): TeamAgentRunState | undefined => {
    const current = agent();
    if (!current) return undefined;
    return teamAgentRunState(current);
  };

  const teams = useUserTeamsQuery();

  /**
   * A hosted agent teammate's account that is no longer one of the team's
   * agents: it was removed, and its account stays deactivated. Only said
   * when it can be known: the viewer is on one team (another team's agent
   * isn't in this list), and its agents have loaded, so a slow list never
   * reads as removed.
   */
  const removed = (): boolean => {
    const id = userId();
    if (!id || !isHostedAgentAccount(id) || !enabled()) return false;
    if (!agents.isSuccess || !teams.isSuccess || teams.data.length !== 1)
      return false;
    return agent() === undefined;
  };

  return { agent, state, removed };
}

/**
 * Sets a team agent's failed computer up again: the computer's own retry, on
 * the computer the invite bought, so it never buys a second one. Callable
 * outside components, for the failure notice's Retry.
 */
export async function retryTeamAgentComputer(computerId: string) {
  await throwOnErr(() => computersClient.retry(computerId));
  // The agent's status comes from its computer; both lists poll again
  // while it is being set up.
  await Promise.all([
    queryClient.invalidateQueries({ queryKey: computerKeys.list.queryKey }),
    queryClient.invalidateQueries({ queryKey: teamAgentKeys.list._def }),
  ]);
}

/** Retry for an agent's row and DM, with its pending state and failure toast. */
export function useRetryTeamAgentSetup() {
  const [pending, setPending] = createSignal(false);

  const run = async (agent: TeamAgent) => {
    if (!agent.computerId || pending()) return;
    setPending(true);
    try {
      await retryTeamAgentComputer(agent.computerId);
    } catch {
      toast.failure(t('teamAgents.retryFailed', { name: agent.name }));
    } finally {
      setPending(false);
    }
  };

  return { run, pending };
}
