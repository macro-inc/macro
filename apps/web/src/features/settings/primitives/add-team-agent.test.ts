import type { TeamAgent } from '@service-auth/team-agents';
import { createRoot } from 'solid-js';
import { beforeEach, expect, it, vi } from 'vitest';

const mocks = vi.hoisted(() => ({
  attributes: new Map<string, unknown>(),
  mutateAsync: vi.fn(),
  fetchTeamAgents: vi.fn(),
}));

vi.mock('@macro-inc/observability', () => {
  const span = {
    setAttr: (key: string, value: unknown) => mocks.attributes.set(key, value),
    span: (_name: string, work: (child: unknown) => unknown) => work(span),
    error: vi.fn(),
  };
  return {
    Telemetry: {
      span: (_name: string, work: (root: unknown) => unknown) => work(span),
    },
  };
});
vi.mock('@queries/team-agents/team-agents', () => ({
  fetchTeamAgents: mocks.fetchTeamAgents,
  useCreateTeamAgentMutation: () => ({ mutateAsync: mocks.mutateAsync }),
}));
vi.mock('./team-agent-status', () => ({ retryTeamAgentComputer: vi.fn() }));

import { useAddTeamAgent } from './add-team-agent';

const AGENT: TeamAgent = {
  userId: 'macro|sam-rivera-abc123@agents.macro.invalid',
  teamId: 'team-1',
  name: 'Sam Rivera',
  jobDescription: '',
  personality: '',
  createdBy: 'macro|admin@example.com',
  computerId: '0193a1b2-0000-7000-8000-0000000000c1',
  status: 'provisioning',
  createdAt: '2026-11-30T16:22:03Z',
};

beforeEach(() => {
  mocks.attributes.clear();
  vi.clearAllMocks();
});

it('records a dialog closed while the invite is pending as disposed, never shown', async () => {
  let answer: (agent: TeamAgent) => void = () => {};
  mocks.mutateAsync.mockReturnValue(
    new Promise<TeamAgent>((resolve) => {
      answer = resolve;
    })
  );
  const onAdded = vi.fn();

  const added = createRoot((dispose) => {
    const hook = useAddTeamAgent({ teamId: () => 'team-1', onAdded });
    const adding = hook.add(
      { name: 'Sam Rivera', purchaseKey: 'invite-1', size: 'standard' },
      'standard'
    );
    // The dialog closes while the POST is still pending.
    dispose();
    return adding;
  });
  answer(AGENT);
  await added;

  expect(onAdded).not.toHaveBeenCalled();
  expect(mocks.fetchTeamAgents).not.toHaveBeenCalled();
  expect(mocks.attributes.get('add.outcome')).toBe('disposed');
  expect(mocks.attributes.get('add.disposed_during')).toBe('request');
  expect(mocks.attributes.get('add.observed')).toBe(false);
  expect(mocks.attributes.get('wait.ended')).toBe('stopped');
  expect(mocks.attributes.get('computer.id')).toBe(AGENT.computerId);
  // The agent's user id is an email; the span carries its SHA-256 instead.
  expect(mocks.attributes.get('agent.user_id')).toMatch(/^[0-9a-f]{64}$/);
  for (const value of mocks.attributes.values())
    expect(String(value)).not.toContain('@');
});

it('records an agent that came online while the dialog waited as observed', async () => {
  mocks.mutateAsync.mockResolvedValue(AGENT);
  mocks.fetchTeamAgents.mockResolvedValue({
    agents: [{ ...AGENT, status: 'running' }],
  });
  const onAdded = vi.fn();

  await createRoot((dispose) => {
    const hook = useAddTeamAgent({ teamId: () => 'team-1', onAdded });
    return hook
      .add(
        { name: 'Sam Rivera', purchaseKey: 'invite-1', size: 'standard' },
        'standard'
      )
      .finally(dispose);
  });

  expect(onAdded).toHaveBeenCalledWith({ agent: AGENT, online: true });
  expect(mocks.attributes.get('add.outcome')).toBe('online');
  expect(mocks.attributes.get('add.observed')).toBe(true);
  expect(mocks.attributes.get('add.disposed_during')).toBeUndefined();
  expect(mocks.attributes.get('wait.ended')).toBe('settled');
  expect(mocks.attributes.get('wait.agent_status')).toBe('running');
});

it('finishes Add even when the agent id cannot be hashed', async () => {
  mocks.mutateAsync.mockResolvedValue(AGENT);
  mocks.fetchTeamAgents.mockResolvedValue({
    agents: [{ ...AGENT, status: 'running' }],
  });
  const digest = vi
    .spyOn(crypto.subtle, 'digest')
    .mockRejectedValue(new Error('no digest'));
  const onAdded = vi.fn();

  await createRoot((dispose) =>
    useAddTeamAgent({ teamId: () => 'team-1', onAdded })
      .add(
        { name: 'Sam Rivera', purchaseKey: 'invite-1', size: 'standard' },
        'standard'
      )
      .finally(dispose)
  );
  digest.mockRestore();

  expect(onAdded).toHaveBeenCalledWith({ agent: AGENT, online: true });
  expect(mocks.attributes.get('add.outcome')).toBe('online');
  expect(mocks.attributes.has('agent.user_id')).toBe(false);
});

it('closes into the DM when an agent on your own machine fails to start, with nothing to refund', async () => {
  const own = { ...AGENT, computerId: null };
  mocks.mutateAsync.mockResolvedValue(own);
  mocks.fetchTeamAgents.mockResolvedValue({
    agents: [{ ...own, status: 'failed' }],
  });
  const onAdded = vi.fn();

  let state: (() => { kind: string }) | undefined;
  await createRoot((dispose) => {
    const hook = useAddTeamAgent({ teamId: () => 'team-1', onAdded });
    state = hook.state;
    return hook
      .add(
        {
          name: 'Sam Rivera',
          purchaseKey: 'invite-1',
          computer: { kind: 'own', harnessId: 'desktop' },
        },
        undefined
      )
      .finally(dispose);
  });

  expect(onAdded).toHaveBeenCalledWith({ agent: own, online: false });
  expect(state?.().kind).not.toBe('refunded');
  expect(mocks.attributes.get('computer.own')).toBe(true);
});
