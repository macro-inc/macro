import { useCanInviteAgents } from '@app/features/settings/primitives/can-invite-agents';
import { useUserId } from '@core/context/user';
import { queryReadyGate } from '@queries/gate';
import { useIsTeamAdmin } from '@queries/team/teams';
import {
  resolveAgentOwnerId,
  type TeamOwnership,
} from '@queries/team-agents/agent-owner';
import { useCurrentTeamAgents } from '@queries/team-agents/current-team-agents';
import { createMemo } from 'solid-js';
import { ownedTeammates, teammateListState } from '../core/teammate-agents';

/**
 * The viewer's Macro mates: the team's agent teammates the viewer owns, with
 * the team and agent queries they come from, and whether the viewer may
 * invite another (team admins and owners, with agent teammates and Macro
 * computers on).
 */
export function useOwnedTeammates() {
  const current = useCurrentTeamAgents();
  const { enabled, team } = current;
  const viewerId = useUserId();
  const isAdmin = useIsTeamAdmin();
  const canInvite = useCanInviteAgents(() => isAdmin());

  const teamOwnership = createMemo<TeamOwnership | undefined>(() => {
    if (!enabled() || !queryReadyGate(team)) return undefined;
    const data = team.data;
    if (!data) return undefined;
    return {
      ownerId: data.team.owner_id,
      memberIds: new Set(data.members.map((member) => member.user_id)),
    };
  });

  const owned = createMemo(() => {
    const ownership = teamOwnership();
    return ownedTeammates(current.agents(), viewerId(), (agent) =>
      resolveAgentOwnerId(agent, ownership)
    );
  });

  // Whether the team and its agents have loaded, so an empty list is real.
  const listState = () =>
    teammateListState(
      {
        status: team.status,
        hasTeam: queryReadyGate(team) && !!team.data?.team.id,
      },
      current.query.status
    );

  return {
    listState,
    enabled,
    team,
    query: current.query,
    owned,
    isAdmin,
    canInvite: () => enabled() && canInvite(),
  };
}
