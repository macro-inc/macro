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
  deactivated: new Set<string>(),
}));

vi.mock('../primitives/team-agent-status', () => ({
  useTeamAgentStatus: () => ({
    agent: () => status.agent,
    state: () => status.state,
    activity: () => undefined,
  }),
  useRetryTeamAgentSetup: () => ({ run: vi.fn(), pending: () => false }),
}));
vi.mock('@queries/team/teams', () => ({ useIsTeamAdmin: () => () => true }));
vi.mock('@core/user', async (original) => ({
  ...(await original<typeof import('@core/user')>()),
  isDeactivatedAccount: (id: string | undefined) =>
    !!id && status.deactivated.has(id),
}));

const ADA = 'macro|ada@agents.macro.invalid';

afterEach(() => {
  cleanup();
  status.agent = undefined;
  status.state = undefined;
  status.deactivated.clear();
});

const both = () =>
  render(() => (
    <>
      <TeamAgentStatusChip userId={ADA} />
      <TeamAgentStatusBanner userId={ADA} />
    </>
  ));

it('a removed agent teammate (its account deactivated) says so in the header and above the composer', () => {
  status.deactivated.add(ADA);

  both();

  expect(screen.getByRole('status').textContent).toBe(
    "This agent was removed from the team. It won't answer messages here."
  );
  expect(
    document.querySelector('[data-agent-dm-chip="removed"]')?.textContent
  ).toBe('Removed');
  expect(screen.queryByRole('button', { name: 'Retry' })).toBeNull();
});

it("an agent missing from the team's agents but not deactivated shows nothing", () => {
  both();

  expect(screen.queryByRole('status')).toBeNull();
  expect(document.querySelector('[data-agent-dm-chip]')).toBeNull();
});

it('a running agent teammate shows nothing', () => {
  status.agent = { userId: ADA, name: 'Ada' } as TeamAgent;
  status.state = 'running';

  both();

  expect(screen.queryByRole('status')).toBeNull();
  expect(document.querySelector('[data-agent-dm-chip]')).toBeNull();
});
