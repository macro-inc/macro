import type { AgentsMode } from './mode';
import type { AgentConversationTarget } from './recent-conversations';

const PREFIX = 'agents-session~';
/** The section of an agent's direct message shown beside the Agents sidebar. */
const DM_SECTION = 'agent-dms';

export type AgentsRoute = {
  mode: AgentsMode;
  conversation: AgentConversationTarget;
};

/** Distinct component identities preserve each conversation in split history. */
export function agentsRouteId(route: AgentsRoute): string {
  const section =
    route.conversation.type === 'chat'
      ? 'agent-chats'
      : route.mode === 'code'
        ? 'coders'
        : 'agents';
  return `${PREFIX}${section}~${route.conversation.id}`;
}

export function parseAgentsRoute(id: string): AgentsRoute | undefined {
  if (!id.startsWith(PREFIX)) return;
  const [section, conversationId, extra] = id.slice(PREFIX.length).split('~');
  if (!conversationId || extra !== undefined) return;
  if (section !== 'agents' && section !== 'coders' && section !== 'agent-chats')
    return;
  return {
    mode: section === 'coders' ? 'code' : 'chat',
    conversation: {
      type: section === 'agent-chats' ? 'chat' : 'agent_session',
      id: conversationId,
    },
  };
}

/** The Agents workspace showing an agent's direct message channel. */
export function agentDmRouteId(channelId: string): string {
  return `${PREFIX}${DM_SECTION}~${channelId}`;
}

export function parseAgentDmRoute(
  id: string
): { channelId: string } | undefined {
  if (!id.startsWith(PREFIX)) return;
  const [section, channelId, extra] = id.slice(PREFIX.length).split('~');
  if (section !== DM_SECTION || !channelId || extra !== undefined) return;
  return { channelId };
}

/** Whether the id is the Agents workspace with a conversation or a DM open. */
export function isAgentsWorkspaceRoute(id: string): boolean {
  return (
    parseAgentsRoute(id) !== undefined || parseAgentDmRoute(id) !== undefined
  );
}

export function agentsRouteSegments(id: string): string[] | undefined {
  if (!isAgentsWorkspaceRoute(id)) return;
  return id.slice(PREFIX.length).split('~');
}

export function agentsRouteFromSegments(
  section: string,
  id: string
): string | undefined {
  const componentId = `${PREFIX}${section}~${id}`;
  return isAgentsWorkspaceRoute(componentId) ? componentId : undefined;
}
