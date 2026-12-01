import { describe, expect, it } from 'vitest';
import {
  type AgentConversationFact,
  agentPresence,
  agentUnavailability,
  conversationsByAgent,
  foldAgents,
  matchAgents,
  personifiedAgents,
} from './personified-agents';
import { buildAgentRoster, type PersistedAgentLike } from './roster';

const IDLE: AgentConversationFact = {
  id: 'idle',
  botId: 'scout',
  state: 'dormant',
  unread: false,
  updatedAt: 100,
  title: 'Idle',
};
const UNREAD: AgentConversationFact = { ...IDLE, id: 'unread', unread: true };
const WORKING: AgentConversationFact = {
  ...IDLE,
  id: 'working',
  state: 'working',
};
const STARTING: AgentConversationFact = {
  ...IDLE,
  id: 'starting',
  state: 'starting',
};
const WAITING: AgentConversationFact = {
  ...IDLE,
  id: 'waiting',
  state: 'waiting',
};

function saved(
  id: string,
  name: string,
  overrides: Partial<PersistedAgentLike> = {}
): PersistedAgentLike {
  return {
    bot: {
      id,
      name,
      handle: id,
      owner: { type: 'user', user_id: 'macro|me@example.com' },
    },
    harness: 'in-memory',
    default_model: 'model',
    ...overrides,
  };
}

function rosterOf(
  agents: PersistedAgentLike[],
  runtimes: { id: string; name: string; connected: boolean }[] = []
) {
  return buildAgentRoster({
    agents,
    runtimes,
    cursorConnected: false,
    cursorNeedsConnection: true,
  });
}

describe('agentPresence', () => {
  it('is idle with no conversations', () => {
    expect(agentPresence([])).toBe('idle');
    expect(agentPresence([IDLE])).toBe('idle');
  });

  it('puts a conversation waiting on the viewer above everything else', () => {
    expect(agentPresence([UNREAD, WORKING, WAITING, IDLE])).toBe('waiting');
  });

  it('puts running work above unread results', () => {
    expect(agentPresence([UNREAD, WORKING])).toBe('working');
    expect(agentPresence([UNREAD, STARTING])).toBe('working');
  });

  it('reports unread when nothing is running or waiting', () => {
    expect(agentPresence([IDLE, UNREAD])).toBe('unread');
  });
});

describe('conversationsByAgent', () => {
  it('groups by bare bot id, newest first, and skips plain chats', () => {
    const byAgent = conversationsByAgent([
      { ...IDLE, id: 'old', botId: 'scout', updatedAt: 1 },
      { ...IDLE, id: 'chat', botId: undefined, updatedAt: 9 },
      { ...IDLE, id: 'new', botId: 'bot|scout', updatedAt: 5 },
      { ...IDLE, id: 'other', botId: 'writer', updatedAt: 3 },
    ]);

    expect(byAgent.get('scout')?.map((item) => item.id)).toEqual([
      'new',
      'old',
    ]);
    expect(byAgent.get('writer')?.map((item) => item.id)).toEqual(['other']);
    expect(byAgent.size).toBe(2);
  });
});

describe('personifiedAgents', () => {
  it('lists saved agents and leaves the first-party personas out', () => {
    const roster = rosterOf([
      saved('scout', 'Scout'),
      saved('team', 'Team agent', {
        bot: {
          id: 'team',
          name: 'Team agent',
          handle: 'team',
          owner: { type: 'team', team_id: 'team-1' },
        },
      }),
    ]);

    expect(personifiedAgents(roster).map((agent) => agent.id)).toEqual([
      'scout',
      'team',
    ]);
    expect(personifiedAgents(rosterOf([]))).toEqual([]);
  });
});

describe('matchAgents', () => {
  const agents = personifiedAgents(
    rosterOf([saved('scout', 'Scout'), saved('writer', 'Release Writer')])
  );

  it('keeps every agent for an empty search', () => {
    expect(matchAgents(agents, '  ')).toHaveLength(2);
  });

  it('matches names case-insensitively and can match nothing', () => {
    expect(matchAgents(agents, 'WRIT').map((agent) => agent.id)).toEqual([
      'writer',
    ]);
    expect(matchAgents(agents, 'zzz')).toEqual([]);
  });
});

describe('foldAgents', () => {
  it('shows a short list whole', () => {
    expect(foldAgents([1, 2, 3, 4, 5], false)).toEqual({
      shown: [1, 2, 3, 4, 5],
      hidden: 0,
    });
    expect(foldAgents([], false)).toEqual({ shown: [], hidden: 0 });
  });

  it('folds everything past the limit until expanded', () => {
    expect(foldAgents([1, 2, 3, 4, 5, 6, 7], false)).toEqual({
      shown: [1, 2, 3, 4, 5],
      hidden: 2,
    });
    expect(foldAgents([1, 2, 3, 4, 5, 6, 7], true)).toEqual({
      shown: [1, 2, 3, 4, 5, 6, 7],
      hidden: 0,
    });
  });
});

describe('agentUnavailability', () => {
  const onMachine = saved('coder', 'Coder', {
    harness: 'macrod',
    harness_id: 'machine-1',
  });

  it('reports nothing for an agent that runs in Macro', () => {
    const [agent] = personifiedAgents(rosterOf([saved('scout', 'Scout')]));
    expect(agentUnavailability(agent, false)).toBeUndefined();
  });

  it('reports a disconnected machine as offline once status is known', () => {
    const [agent] = personifiedAgents(
      rosterOf(
        [onMachine],
        [{ id: 'machine-1', name: 'Mac', connected: false }]
      )
    );
    expect(agentUnavailability(agent, true)).toBeUndefined();
    expect(agentUnavailability(agent, false)).toBe('offline');
  });

  it('reports a Macro computer that is away as powered off', () => {
    const [agent] = personifiedAgents(
      buildAgentRoster({
        agents: [onMachine],
        runtimes: [
          {
            id: 'machine-1',
            name: 'Computer',
            connected: false,
            computer_id: 'computer-1',
          },
        ],
        cursorConnected: false,
        cursorNeedsConnection: true,
      })
    );
    expect(agentUnavailability(agent, false)).toBe('poweredOff');
  });

  it('reports a machine the viewer cannot use', () => {
    const [agent] = personifiedAgents(
      buildAgentRoster({
        agents: [onMachine],
        runtimes: [
          { id: 'machine-1', name: 'Mac', connected: true, access: 'read' },
        ],
        cursorConnected: false,
        cursorNeedsConnection: true,
      })
    );
    expect(agentUnavailability(agent, false)).toBe('needsAccess');
  });

  it('reports a Cursor agent without a connected Cursor account', () => {
    const [agent] = personifiedAgents(
      rosterOf([saved('cursor-agent', 'Cursor agent', { harness: 'cursor' })])
    );
    expect(agentUnavailability(agent, false)).toBe('needsCursor');
  });
});
