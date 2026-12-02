import { markdownToPlainText } from '@macro-inc/lexical-core/utils/parsers';
import type { ConversationState } from './conversation-state';
import type { RosterAgent } from './roster';
import type { SessionStatus } from './session-status';

/** How many agents the sidebar lists before folding the rest into "N more". */
export const AGENT_ROW_LIMIT = 5;

/** Expanded, the list shows this many rows before it scrolls inside itself. */
export const AGENT_SCROLL_LIMIT = 10;

/** What the sidebar needs to know about one of an agent's conversations. */
export type AgentConversationFact = {
  id: string;
  /** The bot the conversation runs as; plain chats have none. */
  botId: string | undefined;
  state: ConversationState;
  unread: boolean;
  /** When the conversation last moved, as epoch millis. */
  updatedAt: number;
  /** The conversation's own name; empty while it is untitled. */
  title: string;
};

/** What the sidebar knows about the viewer's direct message with an agent. */
export type AgentDmFact = {
  botId: string;
  channelId: string;
  /** The agent is answering there right now. */
  working: boolean;
  /** The newest message in it, from either side. */
  latest?: { text: string; at: number; fromAgent: boolean };
};

/** Each agent's direct message, keyed by bare bot id. */
export function dmsByAgent(
  dms: readonly AgentDmFact[]
): Map<string, AgentDmFact> {
  return new Map(dms.map((dm) => [bareBotId(dm.botId), dm]));
}

/** The face an agent's badge wears, summed over all of its conversations. */
export type AgentPresence = Extract<
  SessionStatus,
  'waiting' | 'working' | 'unread' | 'idle'
>;

/** Why an agent cannot run right now, from the states the roster reports. */
export type AgentUnavailability =
  | 'offline'
  | 'poweredOff'
  | 'needsAccess'
  | 'needsCursor';

/** Sessions store the bare bot id; mentions and principals carry `bot|`. */
export function bareBotId(botId: string): string {
  return botId.startsWith('bot|') ? botId.slice('bot|'.length) : botId;
}

/**
 * The agents a person made or was given: their own and their team's saved
 * agents. The first-party personas are left out; they are runtimes the
 * composer offers, not teammates with a history of their own.
 */
export function personifiedAgents(
  roster: readonly RosterAgent[]
): RosterAgent[] {
  return roster.filter((agent) => agent.share !== 'system' && !!agent.botId);
}

/** Agents whose name contains the search, as conversation search matches names. */
export function matchAgents(
  agents: readonly RosterAgent[],
  search: string
): RosterAgent[] {
  const query = search.trim().toLocaleLowerCase();
  if (!query) return [...agents];
  return agents.filter((agent) =>
    agent.name.toLocaleLowerCase().includes(query)
  );
}

/** Each agent's conversations, newest first, keyed by bare bot id. */
export function conversationsByAgent(
  conversations: readonly AgentConversationFact[]
): Map<string, AgentConversationFact[]> {
  const byAgent = new Map<string, AgentConversationFact[]>();

  for (const conversation of conversations) {
    if (!conversation.botId) continue;
    const botId = bareBotId(conversation.botId);
    const own = byAgent.get(botId);
    if (own) own.push(conversation);
    else byAgent.set(botId, [conversation]);
  }

  for (const own of byAgent.values()) {
    own.sort((a, b) => b.updatedAt - a.updatedAt);
  }
  return byAgent;
}

/**
 * One badge for all of an agent's conversations. What needs the viewer wins
 * over what is running, which wins over what is merely unread.
 */
export function agentPresence(
  conversations: readonly AgentConversationFact[],
  dm?: Pick<AgentDmFact, 'working'>
): AgentPresence {
  if (conversations.some((conversation) => conversation.state === 'waiting'))
    return 'waiting';

  const running = conversations.some(
    (conversation) =>
      conversation.state === 'working' || conversation.state === 'starting'
  );
  // A reply being written in the direct message is work too.
  if (running || dm?.working) return 'working';

  if (conversations.some((conversation) => conversation.unread))
    return 'unread';
  return 'idle';
}

/**
 * The agent's own newest words in its direct message, on one line, when they
 * are newer than its newest conversation; otherwise the conversation speaks.
 */
export function agentDmLine(
  dm: Pick<AgentDmFact, 'latest'> | undefined,
  conversations: readonly AgentConversationFact[]
): string | undefined {
  const latest = dm?.latest;
  if (!latest?.fromAgent) return undefined;
  if (latest.at < (conversations[0]?.updatedAt ?? 0)) return undefined;

  const line = plainMessageLine(latest.text);
  return line || undefined;
}

/**
 * A message's Markdown as one line of plain text for a row: mentions and
 * other Macro nodes read as their names, and inline formatting, list and
 * heading markers, and link targets are dropped.
 */
export function plainMessageLine(markdown: string): string {
  return markdownToPlainText(markdown)
    .split('\n')
    .map((line) =>
      line
        .trim()
        .replace(/^(?:#{1,6}\s+|>\s?|[-*+]\s+|\d+[.)]\s+)/, '')
        .replace(/!?\[([^\]]*)\]\([^)]*\)/g, '$1')
        .replace(/(\*\*|__|~~)(\S(?:.*?\S)?)\1/g, '$2')
        .replace(/(^|[^\w*])\*(\S(?:.*?\S)?)\*(?![\w*])/g, '$1$2')
        .replace(/(^|\W)_(\S(?:.*?\S)?)_(?!\w)/g, '$1$2')
        .replace(/`([^`]*)`/g, '$1')
    )
    .join(' ')
    .replace(/\s+/g, ' ')
    .trim();
}

/**
 * Why the agent cannot run, or nothing when it can. While runtime and Cursor
 * status are still loading every paired machine reads as disconnected, so
 * nothing is reported until they are known.
 */
export function agentUnavailability(
  agent: RosterAgent,
  availabilityLoading: boolean
): AgentUnavailability | undefined {
  if (availabilityLoading) return undefined;
  if (agent.needsRuntimeAccess) return 'needsAccess';
  if (agent.poweredOff) return 'poweredOff';
  if (agent.offline) return 'offline';
  if (agent.harness === 'cursor' && !agent.runtime.connected)
    return 'needsCursor';
  return undefined;
}

/**
 * When an agent last did something: its newest conversation, or when it was
 * made if that is later or it has none. Undefined when neither is known.
 */
export function agentActivityAt(
  agent: Pick<RosterAgent, 'createdAt'>,
  conversations: readonly AgentConversationFact[],
  dm?: Pick<AgentDmFact, 'latest'>
): number | undefined {
  const times = [
    agent.createdAt,
    conversations[0]?.updatedAt,
    dm?.latest?.at,
  ].filter((time): time is number => typeof time === 'number' && time > 0);
  return times.length > 0 ? Math.max(...times) : undefined;
}

/**
 * Agents by most recent activity, so one just made or just used leads and is
 * never behind "N more". Agents with no known activity keep their roster
 * order after the rest.
 */
export function orderAgentsByActivity(
  agents: readonly RosterAgent[],
  byAgent: ReadonlyMap<string, readonly AgentConversationFact[]>,
  dms: ReadonlyMap<string, AgentDmFact> = new Map()
): RosterAgent[] {
  const ranked = agents.map((agent, index) => ({
    agent,
    index,
    at: agentActivityAt(agent, byAgent.get(agent.id) ?? [], dms.get(agent.id)),
  }));

  ranked.sort((a, b) => {
    if (a.at !== undefined && b.at !== undefined && a.at !== b.at)
      return b.at - a.at;
    if (a.at !== undefined && b.at === undefined) return -1;
    if (a.at === undefined && b.at !== undefined) return 1;
    return a.index - b.index;
  });
  return ranked.map((item) => item.agent);
}

/** The rows on show and how many more wait behind the "N more" row. */
export function foldAgents<Agent>(
  agents: readonly Agent[],
  expanded: boolean,
  limit = AGENT_ROW_LIMIT
): { shown: Agent[]; hidden: number } {
  if (expanded || agents.length <= limit)
    return { shown: [...agents], hidden: 0 };
  return { shown: agents.slice(0, limit), hidden: agents.length - limit };
}
