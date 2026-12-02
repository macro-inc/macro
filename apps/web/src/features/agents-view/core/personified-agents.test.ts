import { describe, expect, it } from 'vitest';
import {
  type AgentConversationFact,
  agentActivityAt,
  agentDmLine,
  agentPresence,
  agentUnavailability,
  conversationsByAgent,
  foldAgents,
  matchAgents,
  orderAgentsByActivity,
  personifiedAgents,
  plainMessageLine,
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

describe('orderAgentsByActivity', () => {
  const made = (id: string, createdAt: string | undefined) =>
    saved(id, id, {
      bot: {
        id,
        name: id,
        handle: id,
        created_at: createdAt,
        owner: { type: 'user', user_id: 'macro|me@example.com' },
      },
    });
  const order = (
    agents: PersistedAgentLike[],
    conversations: AgentConversationFact[]
  ) =>
    orderAgentsByActivity(
      personifiedAgents(rosterOf(agents)),
      conversationsByAgent(conversations)
    ).map((agent) => agent.id);

  it('leads with the agent whose conversation moved most recently', () => {
    const agents = [
      made('old', '2026-01-01T00:00:00Z'),
      made('busy', '2026-01-02T00:00:00Z'),
      made('quiet', '2026-01-03T00:00:00Z'),
    ];
    const busy = Date.parse('2026-06-01T00:00:00Z');
    const old = Date.parse('2026-05-01T00:00:00Z');

    expect(
      order(agents, [
        { ...IDLE, id: 'a', botId: 'old', updatedAt: old },
        { ...IDLE, id: 'b', botId: 'busy', updatedAt: busy },
      ])
    ).toEqual(['busy', 'old', 'quiet']);
  });

  it('puts an agent made just now first, though it has no conversations', () => {
    const agents = [
      made('old', '2026-01-01T00:00:00Z'),
      made('new', '2026-07-01T00:00:00Z'),
    ];
    const recent = Date.parse('2026-06-01T00:00:00Z');

    expect(
      order(agents, [{ ...IDLE, id: 'a', botId: 'old', updatedAt: recent }])
    ).toEqual(['new', 'old']);
  });

  it('keeps roster order for agents with no known activity, after the rest', () => {
    const agents = [
      made('first', undefined),
      made('second', undefined),
      made('dated', '2026-01-01T00:00:00Z'),
    ];

    expect(order(agents, [])).toEqual(['dated', 'first', 'second']);
  });

  it('reads activity as the later of creation and the newest conversation', () => {
    expect(agentActivityAt({ createdAt: 50 }, [])).toBe(50);
    expect(
      agentActivityAt({ createdAt: 50 }, [{ ...IDLE, updatedAt: 90 }])
    ).toBe(90);
    expect(agentActivityAt({}, [])).toBeUndefined();
  });
});

describe('direct messages', () => {
  it('counts a reply being written in the DM as working, below waiting', () => {
    expect(agentPresence([IDLE], { working: true })).toBe('working');
    expect(agentPresence([UNREAD], { working: true })).toBe('working');
    expect(agentPresence([WAITING], { working: true })).toBe('waiting');
    expect(agentPresence([UNREAD], { working: false })).toBe('unread');
  });

  it('speaks the agent’s newest DM words on one line', () => {
    const said = {
      latest: {
        text: 'Done.\n\nTwo files  changed.',
        at: 500,
        fromAgent: true,
      },
    };

    expect(agentDmLine(said, [])).toBe('Done. Two files changed.');
    expect(agentDmLine(said, [{ ...IDLE, updatedAt: 400 }])).toBe(
      'Done. Two files changed.'
    );
  });

  it('leaves the line to a newer conversation or to the viewer’s own message', () => {
    const said = { latest: { text: 'Done.', at: 500, fromAgent: true } };
    const asked = {
      latest: { text: 'Please do it', at: 500, fromAgent: false },
    };

    expect(agentDmLine(said, [{ ...IDLE, updatedAt: 900 }])).toBeUndefined();
    expect(agentDmLine(asked, [])).toBeUndefined();
    expect(agentDmLine(undefined, [])).toBeUndefined();
  });

  it('treats a DM message as activity when ordering agents', () => {
    expect(
      agentActivityAt({ createdAt: 50 }, [], {
        latest: { text: 'hi', at: 700, fromAgent: false },
      })
    ).toBe(700);
  });
});

describe('plainMessageLine', () => {
  it('reads a Markdown reply as one plain line', () => {
    expect(
      plainMessageLine(
        'Three open items:\n\n1. **Pricing** page `copy`\n- see [the brief](https://example.com)\n> _quoted_'
      )
    ).toBe('Three open items: Pricing page copy see the brief quoted');
  });

  it('keeps underscores and asterisks inside words', () => {
    expect(plainMessageLine('rename snake_case_name to 2*3*4')).toBe(
      'rename snake_case_name to 2*3*4'
    );
  });
});
