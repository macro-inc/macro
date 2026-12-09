import type { TeamAgent, TeamAgents } from '@service-auth/team-agents';
import { QueryClient } from '@tanstack/solid-query';
import { beforeEach, describe, expect, it, vi } from 'vitest';

let testQueryClient: QueryClient;

vi.mock('../client', () => ({
  get queryClient() {
    return testQueryClient;
  },
}));

// The real payload parser, without a live gateway connection.
vi.mock('@service-connection/websocket', async () => ({
  ...(await import('@service-connection/websocket-payload')),
  createConnectionWebsocketEffect: vi.fn(),
}));

import {
  applyTeamAgentActivityMessage,
  isTeamAgentTasksChanged,
} from './activity';
import { teamAgentKeys } from './keys';

const eve: TeamAgent = {
  userId: 'macro|eve@agents.macro.invalid',
  teamId: 'team-1',
  name: 'Eve',
  jobDescription: 'Triage support email.',
  personality: 'Warm.',
  computerId: 'computer-1',
  status: 'running',
  createdAt: '2026-11-11T00:00:00Z',
  activity: {
    line: 'Reading the inbox',
    kind: 'working',
    at: '2026-12-01T10:00:00Z',
  },
};

const ada: TeamAgent = {
  ...eve,
  userId: 'macro|ada@agents.macro.invalid',
  name: 'Ada',
  activity: null,
};

function agents(): TeamAgents | undefined {
  return testQueryClient.getQueryData<TeamAgents>(
    teamAgentKeys.list('team-1').queryKey
  );
}

describe('applyTeamAgentActivityMessage', () => {
  beforeEach(() => {
    testQueryClient = new QueryClient();
    testQueryClient.setQueryData<TeamAgents>(
      teamAgentKeys.list('team-1').queryKey,
      { agents: [eve, ada] }
    );
  });

  it('writes a pushed line into the cached agent, and only that agent', () => {
    applyTeamAgentActivityMessage({
      type: 'team_agent_activity',
      data: JSON.stringify({
        team_agent_id: 'macro|eve@agents.macro.invalid',
        channel_id: 'dm-1',
        activity: {
          line: 'Solving the CAPTCHA…',
          kind: 'working',
          at: '2026-12-01T10:00:05Z',
        },
      }),
    });

    expect(agents()).toEqual({
      agents: [
        {
          ...eve,
          activity: {
            line: 'Solving the CAPTCHA…',
            kind: 'working',
            at: '2026-12-01T10:00:05Z',
          },
        },
        ada,
      ],
    });
  });

  it('keeps a newer line over one that arrives late, and drops a null one the server never sends', () => {
    applyTeamAgentActivityMessage({
      type: 'team_agent_activity',
      data: JSON.stringify({
        team_agent_id: 'macro|eve@agents.macro.invalid',
        channel_id: 'dm-1',
        activity: {
          line: 'Opening the inbox',
          kind: 'working',
          at: '2026-12-01T09:59:00Z',
        },
      }),
    });
    expect(agents()?.agents[0]?.activity?.line).toBe('Reading the inbox');

    applyTeamAgentActivityMessage({
      type: 'team_agent_activity',
      data: JSON.stringify({
        team_agent_id: 'macro|eve@agents.macro.invalid',
        channel_id: 'dm-1',
        activity: null,
      }),
    });
    expect(agents()?.agents[0]?.activity?.line).toBe('Reading the inbox');
  });

  it('replaces a cached line whose time does not parse, and drops a pushed one', () => {
    testQueryClient.setQueryData<TeamAgents>(
      teamAgentKeys.list('team-1').queryKey,
      {
        agents: [
          {
            ...eve,
            activity: {
              line: 'Reading the inbox',
              kind: 'working',
              at: 'soon',
            },
          },
        ],
      }
    );
    applyTeamAgentActivityMessage({
      type: 'team_agent_activity',
      data: JSON.stringify({
        team_agent_id: eve.userId,
        channel_id: 'dm-1',
        activity: { line: 'Opening a page', kind: 'working', at: 'later' },
      }),
    });
    expect(agents()?.agents[0]?.activity?.line).toBe('Reading the inbox');

    applyTeamAgentActivityMessage({
      type: 'team_agent_activity',
      data: JSON.stringify({
        team_agent_id: eve.userId,
        channel_id: 'dm-1',
        activity: {
          line: 'Solving the CAPTCHA…',
          kind: 'working',
          at: '2026-12-01T10:00:05Z',
        },
      }),
    });
    expect(agents()?.agents[0]?.activity?.line).toBe('Solving the CAPTCHA…');
  });

  it('ignores other messages, malformed ones, and agents not in the list', () => {
    const before = agents();
    applyTeamAgentActivityMessage({
      type: 'refresh_email',
      data: JSON.stringify({ team_agent_id: eve.userId, activity: null }),
    });
    applyTeamAgentActivityMessage({
      type: 'team_agent_activity',
      data: JSON.stringify({
        team_agent_id: eve.userId,
        channel_id: 'dm-1',
        activity: { line: 'Thinking', kind: 'pondering', at: 'now' },
      }),
    });
    applyTeamAgentActivityMessage({
      type: 'team_agent_activity',
      data: '{not json',
    });
    applyTeamAgentActivityMessage({
      type: 'team_agent_activity',
      data: JSON.stringify({
        team_agent_id: 'macro|someone-else@agents.macro.invalid',
        channel_id: 'dm-2',
        activity: {
          line: 'Working on the report',
          kind: 'working',
          at: '2026-12-01T10:01:00Z',
        },
      }),
    });
    expect(agents()).toBe(before);
  });
});

describe('isTeamAgentTasksChanged', () => {
  it("says the agent's tasks changed only for that agent's own push", () => {
    const push = {
      type: 'team_agent_tasks_changed',
      data: JSON.stringify({ team_agent_id: eve.userId, channel_id: 'dm-1' }),
    };

    expect(isTeamAgentTasksChanged(push, eve.userId)).toBe(true);
    expect(isTeamAgentTasksChanged(push, ada.userId)).toBe(false);
  });

  it('ignores other messages and malformed ones', () => {
    expect(
      isTeamAgentTasksChanged(
        {
          type: 'team_agent_activity',
          data: JSON.stringify({
            team_agent_id: eve.userId,
            channel_id: 'dm-1',
            activity: null,
          }),
        },
        eve.userId
      )
    ).toBe(false);
    expect(
      isTeamAgentTasksChanged(
        {
          type: 'team_agent_tasks_changed',
          data: JSON.stringify({ team_agent_id: eve.userId }),
        },
        eve.userId
      )
    ).toBe(false);
    expect(
      isTeamAgentTasksChanged(
        { type: 'team_agent_tasks_changed', data: '{not json' },
        eve.userId
      )
    ).toBe(false);
  });
});
