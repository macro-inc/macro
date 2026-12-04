import { match } from 'ts-pattern';
import {
  type ConversationState,
  conversationState,
} from './conversation-state';
import type { AgentsMode } from './mode';
import {
  type AgentConversationEntity,
  conversationAgentId,
  conversationTimestamp,
} from './recent-conversations';

export type StatusFilter = 'waiting' | 'working' | 'unread' | 'idle';
export type PullRequestFilter = 'open' | 'draft' | 'merged' | 'closed' | 'none';
export type ConversationGrouping = 'none' | 'status';

/** Values are ORed inside a category and categories are ANDed. */
export type ConversationFilters = {
  type: AgentsMode[];
  /** Persona ids (`conversationAgentId`): the agents a conversation ran as. */
  agent: string[];
  status: StatusFilter[];
  pullRequest: PullRequestFilter[];
};

export type ConversationFilterCategory = keyof ConversationFilters;

export const EMPTY_CONVERSATION_FILTERS: ConversationFilters = {
  type: [],
  agent: [],
  status: [],
  pullRequest: [],
};

/** What the sidebar knows about a row, independent of its entity shape. */
export type ConversationFacts = {
  mode: AgentsMode;
  /** The persona the conversation ran as (`conversationAgentId`). */
  agentId: string;
  state: ConversationState;
  unread: boolean;
  pullRequest: Exclude<PullRequestFilter, 'none'> | null;
};

export function conversationFacts(
  conversation: AgentConversationEntity,
  mode: AgentsMode,
  unread: boolean
): ConversationFacts {
  const agentId = conversationAgentId(conversation);
  if (conversation.type !== 'agent_session')
    return { mode, agentId, state: 'dormant', unread, pullRequest: null };
  return {
    mode,
    agentId,
    state: conversationState(conversation.status, conversation.turnState),
    unread,
    pullRequest: conversation.pullRequestState ?? null,
  };
}

function hasStatus(facts: ConversationFacts, status: StatusFilter): boolean {
  return match(status)
    .with('waiting', () => facts.state === 'waiting')
    .with(
      'working',
      () => facts.state === 'working' || facts.state === 'starting'
    )
    .with('idle', () => facts.state === 'dormant')
    .with('unread', () => facts.unread)
    .exhaustive();
}

function hasPullRequest(
  facts: ConversationFacts,
  pullRequest: PullRequestFilter
): boolean {
  // Chats never open pull requests, so "none" means a code session without one.
  if (pullRequest === 'none')
    return facts.mode === 'code' && facts.pullRequest === null;
  return facts.pullRequest === pullRequest;
}

function matchesCategory<Value>(
  selected: readonly Value[],
  test: (value: Value) => boolean
): boolean {
  return selected.length === 0 || selected.some(test);
}

export function conversationMatchesFilters(
  facts: ConversationFacts,
  filters: ConversationFilters
): boolean {
  return (
    matchesCategory(filters.type, (mode) => facts.mode === mode) &&
    matchesCategory(filters.agent, (agentId) => facts.agentId === agentId) &&
    matchesCategory(filters.status, (status) => hasStatus(facts, status)) &&
    matchesCategory(filters.pullRequest, (pullRequest) =>
      hasPullRequest(facts, pullRequest)
    )
  );
}

export function activeFilterCount(filters: ConversationFilters): number {
  return (
    filters.type.length +
    filters.agent.length +
    filters.status.length +
    filters.pullRequest.length
  );
}

/** An agent the list can be filtered by. */
export type ConversationAgentOption = {
  /** Persona id, as `conversationAgentId` gives it. */
  id: string;
  botId?: string;
  /** Undefined for an agent neither the roster nor its sessions name. */
  name?: string;
  avatarUrl?: string;
};

/** The roster fields the agent filter reads. */
export type AgentFilterIdentity = {
  id: string;
  botId?: string;
  name: string;
  avatarUrl?: string;
};

/**
 * The agents to offer in the Agent filter: the ones the loaded conversations
 * ran as, most recently used first, then (unless `listRoster` is false) the
 * rest of the roster, then any selected agent neither lists (a filter saved
 * for an agent since removed), so it can still be cleared.
 */
export function conversationAgentOptions(
  conversations: readonly AgentConversationEntity[],
  roster: readonly AgentFilterIdentity[],
  selected: readonly string[],
  options: { listRoster?: boolean } = {}
): ConversationAgentOption[] {
  const rosterById = new Map(roster.map((agent) => [agent.id, agent]));
  const used = new Map<
    string,
    { option: ConversationAgentOption; lastUsedAt: number }
  >();
  for (const conversation of conversations) {
    const id = conversationAgentId(conversation);
    const at = conversationTimestamp(conversation);
    const current = used.get(id);
    if (current) {
      current.lastUsedAt = Math.max(current.lastUsedAt, at);
      continue;
    }
    const known = rosterById.get(id);
    const bot =
      conversation.type === 'agent_session' ? conversation.bot : undefined;
    used.set(id, {
      option: known
        ? optionFor(known)
        : {
            id,
            botId: id,
            name: bot?.name || undefined,
            avatarUrl: bot?.avatarUrl ?? undefined,
          },
      lastUsedAt: at,
    });
  }
  const result = [...used.values()]
    .sort((a, b) => b.lastUsedAt - a.lastUsedAt)
    .map((entry) => entry.option);
  for (const agent of options.listRoster === false ? [] : roster) {
    if (!used.has(agent.id)) result.push(optionFor(agent));
  }
  for (const id of selected) {
    const known = rosterById.get(id);
    if (!result.some((option) => option.id === id))
      result.push(known ? optionFor(known) : { id, botId: id });
  }
  return result;
}

/**
 * `next`, with each option that has not changed since `previous` kept as the
 * same object, so an open menu keeps its rows while more pages load.
 */
export function keepUnchangedAgentOptions(
  previous: readonly ConversationAgentOption[] | undefined,
  next: ConversationAgentOption[]
): ConversationAgentOption[] {
  if (!previous) return next;
  const byId = new Map(previous.map((option) => [option.id, option]));
  const kept = next.map((option) => {
    const old = byId.get(option.id);
    return old &&
      old.botId === option.botId &&
      old.name === option.name &&
      old.avatarUrl === option.avatarUrl
      ? old
      : option;
  });
  const same =
    kept.length === previous.length &&
    kept.every((option, index) => option === previous[index]);
  return same ? (previous as ConversationAgentOption[]) : kept;
}

function optionFor(agent: AgentFilterIdentity): ConversationAgentOption {
  return {
    id: agent.id,
    botId: agent.botId,
    name: agent.name,
    avatarUrl: agent.avatarUrl,
  };
}

export type ConversationGroup<Item> = {
  id: string;
  /** Undefined when the list is not grouped and needs no heading. */
  label: string | undefined;
  /**
   * Whether the heading shows how many rows the group holds. Counts cover the
   * loaded pages only: active sessions are recent, so their groups are whole on
   * the first page, but the catch-all grows with every page, so it has none.
   */
  counted: boolean;
  items: Item[];
};

type GroupDefinition = {
  id: string;
  label: string;
  counted: boolean;
  contains: (facts: ConversationFacts) => boolean;
};

const STATUS_GROUPS: GroupDefinition[] = [
  {
    id: 'waiting',
    label: 'Needs you',
    counted: true,
    contains: (facts) => facts.state === 'waiting',
  },
  {
    id: 'working',
    label: 'Working',
    counted: true,
    contains: (facts) =>
      facts.state === 'working' || facts.state === 'starting',
  },
  {
    id: 'recent',
    label: 'Recent',
    counted: false,
    contains: (facts) => facts.state === 'dormant',
  },
];

function ungrouped<Item>(items: readonly Item[]): ConversationGroup<Item>[] {
  return [{ id: 'all', label: undefined, counted: false, items: [...items] }];
}

/**
 * Splits an ordered list into headed sections, dropping empty ones. A list
 * that is all Recent needs no heading, so it stays ungrouped.
 */
export function groupConversations<Item>(
  items: readonly Item[],
  factsOf: (item: Item) => ConversationFacts,
  grouping: ConversationGrouping
): ConversationGroup<Item>[] {
  if (grouping === 'none') return ungrouped(items);
  const groups = STATUS_GROUPS.map((definition) => ({
    id: definition.id,
    label: definition.label,
    counted: definition.counted,
    items: items.filter((item) => definition.contains(factsOf(item))),
  })).filter((group) => group.items.length > 0);
  const onlyRecent = groups.length === 1 && !groups[0]?.counted;
  return onlyRecent ? ungrouped(items) : groups;
}
