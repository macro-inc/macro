import { createRoot } from 'solid-js';
import { beforeEach, describe, expect, it, vi } from 'vitest';

const state = vi.hoisted(() => ({
  enabledCalls: [] as boolean[],
  team: {
    isSuccess: true,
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
  useTeamAgentsQuery: () => state.agents,
}));

const { useAgentOwnerId } = await import('./agent-owner');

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
