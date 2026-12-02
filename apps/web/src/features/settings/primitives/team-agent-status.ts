import { useFeatureFlag } from '@app/lib/analytics/posthog';
import { t } from '@app/lib/i18n';
import { toast } from '@core/component/Toast/Toast';
import { enableAgentTeammates } from '@core/constant/featureFlags';
import { throwOnErr } from '@core/util/result';
import { queryClient } from '@queries/client';
import { computerKeys } from '@queries/computers/keys';
import { useCurrentTeamQuery } from '@queries/team/teams';
import { teamAgentKeys } from '@queries/team-agents/keys';
import {
  useBuyTeamAgentComputerMutation,
  useTeamAgentsQuery,
} from '@queries/team-agents/team-agents';
import { computersClient } from '@service-auth/computers';
import type { TeamAgent } from '@service-auth/team-agents';
import { type Accessor, createSignal } from 'solid-js';
import { match } from 'ts-pattern';
import { addRefusal } from '../core/team-agent-add';
import {
  type TeamAgentRunState,
  teamAgentRunState,
} from '../core/team-agent-setup';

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

  return { agent, state };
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

/**
 * Why buying a declined agent a computer again didn't start: no room for
 * its size, its last purchase still settling, a computer it already has, or
 * anything else. A card declined again shows in the agent's status, not
 * here.
 */
export type BuyAgainProblem =
  | 'no_room'
  | 'confirming'
  | 'has_computer'
  | 'failed';

/**
 * Try again for an agent whose card was declined: buys that agent a
 * computer again, at its declined computer's size, with a fresh purchase
 * key per press. The agent reads as being set up once the server answers.
 * A refusal is kept for the DM to say inline; there is no toast.
 */
export function useBuyTeamAgentComputerAgain() {
  const buy = useBuyTeamAgentComputerMutation();
  const [pending, setPending] = createSignal(false);
  const [problem, setProblem] = createSignal<BuyAgainProblem>();

  const run = async (agent: TeamAgent) => {
    if (pending()) return;
    setPending(true);
    setProblem(undefined);
    try {
      await buy.mutateAsync({
        teamId: agent.teamId,
        userId: agent.userId,
        request: { purchaseKey: crypto.randomUUID() },
      });
    } catch (error) {
      setProblem(
        match(addRefusal(error))
          .returnType<BuyAgainProblem | undefined>()
          .with({ kind: 'declined' }, () => undefined)
          .with({ kind: 'no_room' }, () => 'no_room')
          .with({ kind: 'refused', reason: 'confirming' }, () => 'confirming')
          .with(
            { kind: 'refused', reason: 'has_computer' },
            () => 'has_computer'
          )
          .with({ kind: 'refused' }, () => 'failed')
          .exhaustive()
      );
    } finally {
      setPending(false);
    }
  };

  return { run, pending, problem };
}
