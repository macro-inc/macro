import { useAgentMentionUsers } from '@channel/use-agent-mention-users';
import { isCodexBotId } from '@core/constant/codexAgent';
import { isCursorBotId } from '@core/constant/cursorAgent';
import { isMacroAgentId } from '@core/constant/macroAgent';
import { isMacroNewId } from '@core/constant/macroNew';
import { useUserId } from '@core/context/user';
import type { IUser } from '@core/user';
import { useAgentsQuery } from '@queries/agents/agents';
import { useBotsQuery } from '@queries/bots/bots';
import { queryReadyGate } from '@queries/gate';
import { userTeamsQueryOptions } from '@queries/team/teams';
import { useQuery } from '@tanstack/solid-query';
import { type Accessor, createMemo } from 'solid-js';
import {
  type AgentViewer,
  canAssignAgent,
  keepAssignable,
} from '../agent-assignee/agent-assignee';

/**
 * The caller's own and their team's agents, as assignees: undefined until
 * both reads answer. Macro's built-in agents are not among them.
 */
export function useOwnAgentAssignees(
  enabled: Accessor<boolean>
): Accessor<IUser[] | undefined> {
  const agents = useAgentsQuery(enabled);
  // The agent list also includes agents visible through shared channels.
  // The bot list is scoped to the caller's own and team bots, which are the
  // principals they may invoke from a task outside those channels.
  const bots = useBotsQuery(enabled);
  return () => {
    if (!enabled() || !queryReadyGate(agents) || !queryReadyGate(bots))
      return undefined;
    const availableIds = new Set(bots.data.map((bot) => bot.id));
    return agents.data
      .filter(
        ({ bot }) =>
          bot.has_agent && !bot.deleted_at && availableIds.has(bot.id)
      )
      .map(({ bot }) => ({
        id: `bot|${bot.id}`,
        name: bot.name,
        email: `@${bot.handle}`,
        photoUrl: bot.avatar_url ?? undefined,
      }));
  };
}

/** Agents use their canonical bot principal in the USER assignee property. */
export function useAgentAssignees(
  enabled: Accessor<boolean>
): Accessor<IUser[]> {
  const own = useOwnAgentAssignees(enabled);
  const savedAgents = () => own() ?? [];
  // Reuse the message composer's system-agent roster and rollout policy.
  // Classic Macro replies inline without a session, so it cannot be assigned.
  const available = useAgentMentionUsers(savedAgents, enabled);
  return () => available().filter((agent) => !isMacroAgentId(agent.id));
}

/** The built-in agents everyone may assign: Macro's session agent, Cursor, Codex. */
function isSystemAgentId(id: string): boolean {
  return isMacroNewId(id) || isCursorBotId(id) || isCodexBotId(id);
}

/**
 * The agents someone may assign to a task or project, by the server's rule
 * (`canAssignAgent`): their own and their teams' live agents, and the
 * built-in session agents their rollout offers. Never another person's
 * private agent, a deleted one, or classic Macro. Both the Assignees menu's
 * Agents section and its agents-only form list exactly these. `own` is the
 * viewer's and their teams' agents alone, undefined until read.
 */
export function useAssignableAgents(enabled: Accessor<boolean>): {
  agents: Accessor<IUser[]>;
  own: Accessor<IUser[] | undefined>;
} {
  const agents = useAgentsQuery(enabled);
  const teams = useQuery(() => ({
    ...userTeamsQueryOptions(),
    enabled: enabled(),
  }));
  const userId = useUserId();
  const viewer = (): AgentViewer | undefined => {
    if (!enabled() || !queryReadyGate(teams)) return undefined;
    return {
      userId: userId(),
      teamIds: new Set(teams.data.map((team) => team.id)),
    };
  };
  const own = createMemo((): IUser[] | undefined => {
    const current = viewer();
    if (!current || !queryReadyGate(agents)) return undefined;
    return agents.data
      .filter(({ bot }) => canAssignAgent(bot, current))
      .map(({ bot }) => ({
        id: `bot|${bot.id}`,
        name: bot.name,
        email: `@${bot.handle}`,
        photoUrl: bot.avatar_url ?? undefined,
      }));
  });
  // The message composer's roster adds the built-in agents its rollout flags
  // allow; whatever it lists must still pass the rule.
  const withBuiltIn = useAgentMentionUsers(() => own() ?? [], enabled);
  return {
    own,
    agents: () => {
      const current = viewer();
      if (!current) return [];
      const ownIds = new Set((own() ?? []).map((agent) => agent.id));
      return keepAssignable(withBuiltIn(), ownIds, isSystemAgentId, current);
    },
  };
}
