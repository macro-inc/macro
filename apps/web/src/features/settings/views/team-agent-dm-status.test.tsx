import type { TeamAgent } from '@service-auth/team-agents';
import { cleanup, render, screen } from '@solidjs/testing-library';
import { afterEach, expect, it, vi } from 'vitest';
import type { TeamAgentRunState } from '../core/team-agent-setup';
import {
  TeamAgentStatusBanner,
  TeamAgentStatusChip,
} from './team-agent-dm-status';

const status = vi.hoisted(() => ({
  agent: undefined as TeamAgent | undefined,
  state: undefined as TeamAgentRunState | undefined,
  removed: false,
}));

vi.mock('../primitives/team-agent-status', () => ({
  useTeamAgentStatus: () => ({
    agent: () => status.agent,
    state: () => status.state,
    removed: () => status.removed,
  }),
  useRetryTeamAgentSetup: () => ({ run: vi.fn(), pending: () => false }),
}));
vi.mock('@queries/team/teams', () => ({ useIsTeamAdmin: () => () => true }));

const ADA = 'macro|ada@agents.macro.invalid';

afterEach(() => {
  cleanup();
  status.agent = undefined;
  status.state = undefined;
  status.removed = false;
});

it('a removed agent teammate says so above the composer and in the header', () => {
  status.removed = true;

  render(() => (
    <>
      <TeamAgentStatusChip userId={ADA} />
      <TeamAgentStatusBanner userId={ADA} />
    </>
  ));

  expect(screen.getByRole('status').textContent).toBe(
    "This agent was removed from the team. It won't answer messages here."
  );
  expect(
    document.querySelector('[data-agent-dm-chip="removed"]')?.textContent
  ).toBe('Removed');
  expect(screen.queryByRole('button', { name: 'Retry' })).toBeNull();
});

it('a running agent teammate shows nothing', () => {
  status.agent = { userId: ADA, name: 'Ada' } as TeamAgent;
  status.state = 'running';

  render(() => (
    <>
      <TeamAgentStatusChip userId={ADA} />
      <TeamAgentStatusBanner userId={ADA} />
    </>
  ));

  expect(screen.queryByRole('status')).toBeNull();
  expect(document.querySelector('[data-agent-dm-chip]')).toBeNull();
});
