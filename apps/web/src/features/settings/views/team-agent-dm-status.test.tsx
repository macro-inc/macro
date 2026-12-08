import type { TeamAgent } from '@service-auth/team-agents';
import { cleanup, render, screen } from '@solidjs/testing-library';
import { afterEach, expect, it, vi } from 'vitest';
import type { TeamAgentRunState } from '../core/team-agent-setup';
import {
  RemovedTeamAgentGate,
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
  getDisplayName: () => 'Ada',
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

it('a removed agent teammate (its account deactivated) says so in the header, and its note replaces the composer', () => {
  status.deactivated.add(ADA);

  render(() => (
    <>
      <TeamAgentStatusChip userId={ADA} />
      <TeamAgentStatusBanner userId={ADA} />
      <RemovedTeamAgentGate userId={ADA}>
        <textarea aria-label="Message Ada" />
      </RemovedTeamAgentGate>
    </>
  ));

  expect(
    document.querySelector('[data-agent-dm-chip="removed"]')?.textContent
  ).toBe('Removed');
  expect(screen.getByRole('status').textContent).toBe(
    'Ada was removed from the team. You can still read this conversation.'
  );
  expect(screen.queryByRole('textbox', { name: 'Message Ada' })).toBeNull();
  expect(screen.queryByRole('button', { name: 'Retry' })).toBeNull();
});

it('an agent teammate still on the team keeps its composer', () => {
  status.agent = { userId: ADA, name: 'Ada' } as TeamAgent;
  status.state = 'running';

  render(() => (
    <RemovedTeamAgentGate userId={ADA}>
      <textarea aria-label="Message Ada" />
    </RemovedTeamAgentGate>
  ));

  expect(screen.getByRole('textbox', { name: 'Message Ada' })).toBeTruthy();
  expect(screen.queryByRole('status')).toBeNull();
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
