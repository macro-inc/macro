import { ThrownResultError } from '@core/util/result';
import type { TeamAgent } from '@service-auth/team-agents';
import { createRoot } from 'solid-js';
import { beforeEach, expect, it, vi } from 'vitest';

const mocks = vi.hoisted(() => ({
  attributes: new Map<string, unknown>(),
  mutateAsync: vi.fn(),
  buyAsync: vi.fn(),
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
  useBuyTeamAgentComputerMutation: () => ({ mutateAsync: mocks.buyAsync }),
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

it('reads an agent taken back as refunded, with a new purchase key', async () => {
  mocks.mutateAsync.mockResolvedValue(AGENT);
  // Two failed starts released the computer, refunded it and took the agent back.
  mocks.fetchTeamAgents.mockResolvedValue({ agents: [] });
  const onAdded = vi.fn();

  const { state, keyBefore, keyAfter } = await createRoot(async (dispose) => {
    const hook = useAddTeamAgent({ teamId: () => 'team-1', onAdded });
    const keyBefore = hook.purchaseKey();
    await hook.add(
      { name: 'Sam Rivera', purchaseKey: keyBefore, size: 'standard' },
      'standard'
    );
    const result = {
      state: hook.state(),
      keyBefore,
      keyAfter: hook.purchaseKey(),
    };
    dispose();
    return result;
  });

  expect(onAdded).not.toHaveBeenCalled();
  expect(state).toEqual({ kind: 'refunded' });
  expect(keyAfter).not.toBe(keyBefore);
  expect(mocks.attributes.get('add.outcome')).toBe('gone');
});

it('keeps an agent whose card was declined during the wait, and Try again buys that agent a computer', async () => {
  mocks.mutateAsync.mockResolvedValue(AGENT);
  // The invite answered before the charge; the card was refused, and the
  // agent stays without a computer.
  mocks.fetchTeamAgents.mockResolvedValueOnce({
    agents: [{ ...AGENT, status: 'payment_declined' }],
  });
  const bought: TeamAgent = {
    ...AGENT,
    computerId: '0193a1b2-0000-7000-8000-0000000000c2',
  };
  mocks.buyAsync.mockResolvedValue(bought);
  mocks.fetchTeamAgents.mockResolvedValueOnce({
    agents: [{ ...bought, status: 'running' }],
  });
  const onAdded = vi.fn();

  const result = await createRoot(async (dispose) => {
    const hook = useAddTeamAgent({ teamId: () => 'team-1', onAdded });
    const keyBefore = hook.purchaseKey();
    await hook.add(
      { name: 'Sam Rivera', purchaseKey: keyBefore, size: 'standard' },
      'standard'
    );
    const declined = hook.state();
    const keyAfter = hook.purchaseKey();
    await hook.add(
      { name: 'Sam Rivera', purchaseKey: keyAfter, size: 'large' },
      'large'
    );
    dispose();
    return { declined, keyBefore, keyAfter };
  });

  expect(result.declined).toEqual({ kind: 'declined', agent: AGENT });
  expect(result.keyAfter).not.toBe(result.keyBefore);
  // The same agent again, never a second invite.
  expect(mocks.mutateAsync).toHaveBeenCalledTimes(1);
  expect(mocks.buyAsync).toHaveBeenCalledWith(
    expect.objectContaining({
      teamId: 'team-1',
      userId: AGENT.userId,
      request: { purchaseKey: result.keyAfter, size: 'large' },
    })
  );
  expect(onAdded).toHaveBeenCalledWith({ agent: bought, online: true });
  expect(mocks.attributes.get('add.buy_again')).toBe(true);
  expect(mocks.attributes.get('add.outcome')).toBe('online');
});

it('keeps the declined agent when Try again finds no room, so the next Add buys for it again', async () => {
  mocks.mutateAsync.mockResolvedValue(AGENT);
  mocks.fetchTeamAgents.mockResolvedValue({
    agents: [{ ...AGENT, status: 'payment_declined' }],
  });
  mocks.buyAsync.mockRejectedValueOnce(
    new ThrownResultError([{ code: 'NO_ROOM', message: 'no_room' }])
  );
  mocks.buyAsync.mockResolvedValueOnce(AGENT);

  const states = await createRoot(async (dispose) => {
    const hook = useAddTeamAgent({ teamId: () => 'team-1', onAdded: vi.fn() });
    await hook.add(
      { name: 'Sam Rivera', purchaseKey: hook.purchaseKey(), size: 'standard' },
      'standard'
    );
    await hook.add(
      { name: 'Sam Rivera', purchaseKey: hook.purchaseKey(), size: 'large' },
      'large'
    );
    const noRoom = hook.state();
    await hook.add(
      { name: 'Sam Rivera', purchaseKey: hook.purchaseKey(), size: 'standard' },
      'standard'
    );
    dispose();
    return { noRoom };
  });

  expect(states.noRoom).toEqual({ kind: 'no_room', size: 'large' });
  expect(mocks.mutateAsync).toHaveBeenCalledTimes(1);
  expect(mocks.buyAsync).toHaveBeenCalledTimes(2);
});

it('says a Try again that finds the last purchase still settling, and keeps the declined agent for the next', async () => {
  mocks.mutateAsync.mockResolvedValue(AGENT);
  mocks.fetchTeamAgents.mockResolvedValue({
    agents: [{ ...AGENT, status: 'payment_declined' }],
  });
  mocks.buyAsync.mockRejectedValueOnce(
    new ThrownResultError([
      { code: 'PURCHASE_CONFIRMING', message: 'purchase_confirming' },
    ])
  );
  mocks.buyAsync.mockResolvedValueOnce(AGENT);

  const settling = await createRoot(async (dispose) => {
    const hook = useAddTeamAgent({ teamId: () => 'team-1', onAdded: vi.fn() });
    await hook.add(
      { name: 'Sam Rivera', purchaseKey: hook.purchaseKey(), size: 'standard' },
      'standard'
    );
    await hook.add(
      { name: 'Sam Rivera', purchaseKey: hook.purchaseKey(), size: 'standard' },
      'standard'
    );
    const state = hook.state();
    await hook.add(
      { name: 'Sam Rivera', purchaseKey: hook.purchaseKey(), size: 'standard' },
      'standard'
    );
    dispose();
    return state;
  });

  expect(settling).toEqual({ kind: 'refused', reason: 'confirming' });
  expect(mocks.mutateAsync).toHaveBeenCalledTimes(1);
  expect(mocks.buyAsync).toHaveBeenCalledTimes(2);
});
