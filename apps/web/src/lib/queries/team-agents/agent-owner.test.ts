import { createRoot } from 'solid-js';
import { beforeEach, describe, expect, it, vi } from 'vitest';

const state = vi.hoisted(() => ({
  enabledCalls: [] as boolean[],
  /** The agents' first read is still out. */
  agentsPending: false,
  team: {
    isSuccess: true,
    isPending: false,
    data: {
      team: { id: 'team-1', owner_id: 'macro|owner@example.com' },
      members: [
        { user_id: 'macro|owner@example.com' },
        { user_id: 'macro|maker@example.com' },
      ],
    },
  },
  agents: {
    isSuccess: true,
    isPending: false,
    data: {
      agents: [
        {
          userId: 'macro|made@example.com',
          createdBy: 'macro|maker@example.com',
        },
        { userId: 'macro|orphan@example.com', createdBy: null },
        {
          userId: 'macro|left@example.com',
          createdBy: 'macro|gone@example.com',
        },
      ],
    },
  },
}));

vi.mock('@app/lib/analytics/posthog', () => ({
  useFeatureFlag: () => () => ({ loading: false, enabled: true }),
}));
vi.mock('@core/user', () => ({
  tryMacroId: (id: string) => id,
  isAgentAccount: (id: string) => id.startsWith('macro|'),
}));
vi.mock('../team/teams', () => ({
  useCurrentTeamQuery: (enabled: () => boolean) => {
    state.enabledCalls.push(enabled());
    return state.team;
  },
}));
vi.mock('./team-agents', () => ({
  useTeamAgentsQuery: () =>
    state.agentsPending ? { isPending: true, data: undefined } : state.agents,
}));

const { resolveAgentOwnerId, useAgentOwner, useAgentOwnerId } = await import(
  './agent-owner'
);

function ownerOf(userId: string | undefined) {
  return createRoot((dispose) => {
    const owner = useAgentOwnerId(() => userId)();
    dispose();
    return owner;
  });
}

describe('useAgentOwnerId', () => {
  beforeEach(() => {
    state.enabledCalls = [];
  });

  it('names the person who created the agent', () => {
    expect(ownerOf('macro|made@example.com')).toBe('macro|maker@example.com');
  });

  it('falls back to the team owner when the creator is unknown', () => {
    expect(ownerOf('macro|orphan@example.com')).toBe('macro|owner@example.com');
  });

  it('falls back to the team owner when the creator has left the team', () => {
    expect(ownerOf('macro|left@example.com')).toBe('macro|owner@example.com');
  });

  it('is undefined for an account that is not one of the team’s agents', () => {
    expect(ownerOf('macro|person@example.com')).toBeUndefined();
  });

  it('reads nothing for a bot', () => {
    expect(ownerOf('bot|123')).toBeUndefined();
    expect(state.enabledCalls).toEqual([false]);
  });
});

describe('useAgentOwner', () => {
  function readOf(userId: string) {
    return createRoot((dispose) => {
      const owner = useAgentOwner(() => userId);
      const read = { ownerId: owner.ownerId(), loading: owner.loading() };
      dispose();
      return read;
    });
  }

  it('says it is still loading while the team’s agents are read, rather than naming no owner', () => {
    state.agentsPending = true;
    const read = readOf('macro|made@example.com');
    state.agentsPending = false;
    expect(read).toEqual({ ownerId: undefined, loading: true });
  });

  it('has finished loading once the agents are read', () => {
    expect(readOf('macro|made@example.com')).toEqual({
      ownerId: 'macro|maker@example.com',
      loading: false,
    });
  });
});

describe('resolveAgentOwnerId', () => {
  const team = {
    ownerId: 'macro|owner@example.com',
    memberIds: new Set(['macro|owner@example.com', 'macro|maker@example.com']),
  };

  it('returns the creator while they are on the team and falls back to the team owner otherwise', () => {
    expect(
      resolveAgentOwnerId({ createdBy: 'macro|maker@example.com' }, team)
    ).toBe('macro|maker@example.com');
    expect(resolveAgentOwnerId({ createdBy: null }, team)).toBe(
      'macro|owner@example.com'
    );
    expect(
      resolveAgentOwnerId({ createdBy: 'macro|gone@example.com' }, team)
    ).toBe('macro|owner@example.com');
    expect(
      resolveAgentOwnerId({ createdBy: 'macro|maker@example.com' }, undefined)
    ).toBeUndefined();
  });
});
