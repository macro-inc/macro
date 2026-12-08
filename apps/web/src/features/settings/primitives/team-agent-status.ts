import { dmPartnerId } from '@app/features/channels-view/core/teammate-dms';
import { t } from '@app/lib/i18n';
import { useChannelParticipants } from '@channel/use-channel-participants';
import { toast } from '@core/component/Toast/Toast';
import { useChannel } from '@core/context/channels';
import { useUserId } from '@core/context/user';
import { isAgentAccount, tryMacroId } from '@core/user';
import { throwOnErr } from '@core/util/result';
import { queryClient } from '@queries/client';
import { computerKeys } from '@queries/computers/keys';
import { useTeamAgent } from '@queries/team-agents/current-team-agents';
import { teamAgentKeys } from '@queries/team-agents/keys';
import { computersClient } from '@service-auth/computers';
import type { TeamAgent, TeamAgentActivity } from '@service-auth/team-agents';
import { type Accessor, createSignal } from 'solid-js';
import {
  type TeamAgentRunState,
  teamAgentRunState,
} from '../core/team-agent-setup';

/** The agent account on the other side of the viewer's 1:1 DM, if it is one. */
export function useDmAgentAccount(channelId: () => string) {
  const userId = useUserId();
  const channel = useChannel(channelId);
  const participants = useChannelParticipants(channelId);
  return () => {
    const channelType = channel()?.channelType;
    if (!channelType) return undefined;
    const other = dmPartnerId(
      { channelType, participantIds: participants.ids() },
      userId()
    );
    // Only an agent account can be a team agent.
    if (!other) return undefined;
    return isAgentAccount(tryMacroId(other)) ? other : undefined;
  };
}

/**
 * Whether the agent teammate `userId` names can answer, and what it is
 * doing, from the same source as its row in Members: the team's agents (its
 * computer's state, and its last status line).
 * `agent` is undefined for anyone who is not one of the team's agent
 * teammates.
 */
export function useTeamAgentStatus(userId: Accessor<string | undefined>) {
  const agent = useTeamAgent(userId);

  const state = (): TeamAgentRunState | undefined => {
    const current = agent();
    if (!current) return undefined;
    return teamAgentRunState(current);
  };

  /** Its last status line; meaningful only while it runs. */
  const activity = (): TeamAgentActivity | undefined =>
    agent()?.activity ?? undefined;

  return { agent, state, activity };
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
