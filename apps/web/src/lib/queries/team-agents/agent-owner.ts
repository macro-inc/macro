import { isAgentAccount, tryMacroId } from '@core/user';
import type { Accessor } from 'solid-js';
import { useCurrentTeamAgents } from './current-team-agents';

type AgentOwner = {
  /** The owner's user id; undefined for anyone else, and while it loads. */
  ownerId: Accessor<string | undefined>;
  /** True while the team or its agents are read, so `ownerId` can't say yet. */
  loading: Accessor<boolean>;
};

/**
 * Who an agent teammate belongs to: the person who created it while they are
 * still on the team, else the team's owner, and whether that is still being
 * read. The owner is undefined for anyone who is not one of the team's agent
 * teammates.
 */
export function useAgentOwner(
  userId: Accessor<string | undefined>
): AgentOwner {
  // Only an agent account can be a teammate: bots and people read nothing.
  const { enabled, team, query, agents } = useCurrentTeamAgents(() => {
    const id = userId();
    return !!id && isAgentAccount(tryMacroId(id));
  });

  return {
    ownerId: () => {
      const id = userId();
      if (!id) return undefined;
      const agent = agents().find((each) => each.userId === id);
      if (!agent) return undefined;
      const members = team.data?.members ?? [];
      const creator = agent.createdBy;
      if (creator && members.some((member) => member.user_id === creator))
        return creator;
      return team.data?.team.owner_id ?? undefined;
    },
    loading: () => enabled() && (team.isPending || query.isPending),
  };
}

/** The owner alone (see {@link useAgentOwner}): undefined while it loads. */
export function useAgentOwnerId(
  userId: Accessor<string | undefined>
): Accessor<string | undefined> {
  return useAgentOwner(userId).ownerId;
}
