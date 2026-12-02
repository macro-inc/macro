import { useFeatureFlag } from '@app/lib/analytics/posthog';
import { enableAgentTeammates } from '@core/constant/featureFlags';
import { isAgentAccount, tryMacroId } from '@core/user';
import type { Accessor } from 'solid-js';
import { useCurrentTeamQuery } from '../team/teams';
import { useTeamAgentsQuery } from './team-agents';

/**
 * Who an agent teammate belongs to: the person who created it while they are
 * still on the team, else the team's owner. Undefined for anyone who is not one of the team's agent
 * teammates, and while the team or its agents load.
 */
export function useAgentOwnerId(
  userId: Accessor<string | undefined>
): Accessor<string | undefined> {
  const flag = useFeatureFlag(enableAgentTeammates);
  // Only an agent account can be a teammate: bots and people read nothing.
  const enabled = () => {
    const id = userId();
    return (
      !!id &&
      isAgentAccount(tryMacroId(id)) &&
      !flag().loading &&
      flag().enabled
    );
  };
  const team = useCurrentTeamQuery(enabled);
  const agents = useTeamAgentsQuery(
    () => (team.isSuccess ? (team.data?.team.id ?? '') : ''),
    enabled
  );

  return () => {
    const id = userId();
    if (!id || !enabled() || !team.isSuccess || !agents.isSuccess)
      return undefined;
    const agent = agents.data.agents.find((each) => each.userId === id);
    if (!agent) return undefined;
    const members = team.data?.members ?? [];
    const creator = agent.createdBy;
    if (creator && members.some((member) => member.user_id === creator))
      return creator;
    return team.data?.team.owner_id ?? undefined;
  };
}
