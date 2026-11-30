import type { TeamAgent } from '@service-auth/team-agents';
import { createRoot } from 'solid-js';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';

const mocks = vi.hoisted(() => ({
  attributes: new Map<string, unknown>(),
  mutateAsync: vi.fn(),
  fetchTeamAgents: vi.fn(),
  inFlight: new Map<string, Promise<unknown>>(),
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
  inviteInFlight: (key: string) => mocks.inFlight.get(key),
  refreshInvitingTeam: vi.fn(async () => {}),
  useCreateTeamAgentMutation: () => ({
    // Like the real mutation, the request outlives the dialog that sent it.
    mutateAsync: (vars: { request: { purchaseKey: string } }) => {
      const answer = mocks.mutateAsync(vars);
      mocks.inFlight.set(vars.request.purchaseKey, answer);
      return answer;
    },
  }),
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
  mocks.inFlight.clear();
  sessionStorage.clear();
  vi.clearAllMocks();
});

afterEach(() => {
  vi.useRealTimers();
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

const REQUEST = {
  name: 'Sam Rivera',
  jobDescription: '',
  personality: '',
  purchaseKey: 'invite-1',
  size: 'standard' as const,
};

/** Opens the Add dialog's hook, as the panel does: picking up any create. */
function openDialog(onAdded = vi.fn()) {
  return createRoot((dispose) => {
    const hook = useAddTeamAgent({ teamId: () => 'team-1', onAdded });
    const resumed = hook.resume();
    return { hook, resumed, dispose, onAdded };
  });
}

it('picks up a create still in flight after the dialog closed and opened again, without sending it twice', async () => {
  let answer: (agent: TeamAgent) => void = () => {};
  mocks.mutateAsync.mockReturnValue(
    new Promise<TeamAgent>((resolve) => {
      answer = resolve;
    })
  );
  mocks.fetchTeamAgents.mockResolvedValue({
    agents: [{ ...AGENT, status: 'running' }],
  });

  const first = openDialog();
  const adding = first.hook.add(REQUEST, 'standard');
  expect(first.hook.state()).toEqual({
    kind: 'adding',
    stage: 'purchase',
    slow: false,
  });
  first.dispose();

  const second = openDialog();
  // The same create, under its name and size, still buying.
  expect(second.hook.restored).toEqual({
    name: 'Sam Rivera',
    size: 'standard',
  });
  expect(second.hook.purchaseKey()).toBe('invite-1');
  expect(second.hook.state()).toMatchObject({
    kind: 'adding',
    stage: 'purchase',
  });

  answer(AGENT);
  await Promise.all([adding, second.resumed]);
  expect(mocks.mutateAsync).toHaveBeenCalledTimes(1);
  expect(first.onAdded).not.toHaveBeenCalled();
  expect(second.onAdded).toHaveBeenCalledWith({ agent: AGENT, online: true });
  // Seen to the end, the create is forgotten.
  expect(openDialog().hook.restored).toBeUndefined();
});

it('after a reload finds the agent the create made by reading the list, and shows its stage', async () => {
  vi.useFakeTimers({ toFake: ['setTimeout', 'Date'] });
  let answer: (agent: TeamAgent) => void = () => {};
  mocks.mutateAsync.mockReturnValue(
    new Promise<TeamAgent>((resolve) => {
      answer = resolve;
    })
  );
  const first = openDialog();
  const adding = first.hook.add(REQUEST, 'standard');
  first.dispose();
  // The page reloads: the request is gone from this tab.
  mocks.inFlight.clear();

  const listed = {
    ...AGENT,
    createdAt: new Date().toISOString(),
    computerId: undefined,
  };
  mocks.fetchTeamAgents.mockResolvedValue({ agents: [listed] });
  const second = openDialog();
  await vi.advanceTimersByTimeAsync(0);
  expect(second.hook.state()).toMatchObject({
    kind: 'adding',
    stage: 'purchase',
  });

  mocks.fetchTeamAgents.mockResolvedValue({
    agents: [{ ...listed, computerId: AGENT.computerId, status: 'starting' }],
  });
  await vi.advanceTimersByTimeAsync(1_000);
  expect(second.hook.state()).toMatchObject({ kind: 'adding', stage: 'agent' });

  mocks.fetchTeamAgents.mockResolvedValue({
    agents: [{ ...listed, computerId: AGENT.computerId, status: 'running' }],
  });
  await vi.advanceTimersByTimeAsync(1_000);
  await second.resumed;
  expect(second.onAdded).toHaveBeenCalledWith(
    expect.objectContaining({ online: true })
  );
  expect(mocks.mutateAsync).toHaveBeenCalledTimes(1);
  answer(AGENT);
  await adding;
});

it("after a reload says a create that left no agent didn't finish, and Add sends it again under the same key", async () => {
  mocks.mutateAsync.mockReturnValue(new Promise<TeamAgent>(() => {}));
  const first = openDialog();
  // It never answers: the page reloads first.
  expect(first.hook.add(REQUEST, 'standard')).toBeInstanceOf(Promise);
  first.dispose();
  mocks.inFlight.clear();

  mocks.fetchTeamAgents.mockResolvedValue({ agents: [] });
  const second = openDialog();
  await second.resumed;
  expect(second.hook.state()).toEqual({ kind: 'unfinished' });
  // Nothing was sent again on its own.
  expect(mocks.mutateAsync).toHaveBeenCalledTimes(1);
  expect(second.hook.purchaseKey()).toBe('invite-1');
  second.dispose();
});

it('shows a refusal that came while the dialog was closed when it opens again', async () => {
  let refuse: (error: unknown) => void = () => {};
  mocks.mutateAsync.mockReturnValue(
    new Promise<TeamAgent>((_resolve, reject) => {
      refuse = reject;
    })
  );
  const first = openDialog();
  const adding = first.hook.add(REQUEST, 'standard');
  first.dispose();
  const { ThrownResultError } = await import('@core/util/result');
  refuse(new ThrownResultError([{ code: 'NO_ROOM', message: 'No room' }]));
  await adding;
  mocks.inFlight.clear();

  const second = openDialog();
  await second.resumed;
  expect(second.hook.state()).toEqual({ kind: 'no_room', size: 'standard' });
  expect(mocks.fetchTeamAgents).not.toHaveBeenCalled();
});

it('says it is slow past the usual time, and still starting once the wait runs out', async () => {
  vi.useFakeTimers({ toFake: ['setTimeout', 'Date'] });
  mocks.mutateAsync.mockResolvedValue(AGENT);
  mocks.fetchTeamAgents.mockResolvedValue({
    agents: [{ ...AGENT, status: 'starting' }],
  });
  const dialog = openDialog();
  const adding = dialog.hook.add(REQUEST, 'standard');

  await vi.advanceTimersByTimeAsync(59_000);
  expect(dialog.hook.state()).toEqual({
    kind: 'adding',
    stage: 'agent',
    slow: false,
  });
  await vi.advanceTimersByTimeAsync(2_000);
  expect(dialog.hook.state()).toMatchObject({ kind: 'adding', slow: true });

  await vi.advanceTimersByTimeAsync(5 * 60_000);
  await adding;
  expect(dialog.hook.state()).toMatchObject({ kind: 'timed_out' });
  expect(dialog.onAdded).not.toHaveBeenCalled();
  expect(mocks.attributes.get('add.outcome')).toBe('slow');

  dialog.hook.openStarting(AGENT);
  expect(dialog.onAdded).toHaveBeenCalledWith({ agent: AGENT, online: false });
  dialog.dispose();
});

it('keeps the create and its key when the server says the first request still owns it', async () => {
  const { ThrownResultError } = await import('@core/util/result');
  mocks.mutateAsync.mockRejectedValue(
    new ThrownResultError([{ code: 'INVITE_IN_PROGRESS', message: 'busy' }])
  );
  const dialog = openDialog();
  await dialog.hook.add(REQUEST, 'standard');
  expect(dialog.hook.state()).toEqual({
    kind: 'refused',
    reason: 'in_progress',
  });
  dialog.dispose();
  mocks.inFlight.clear();

  mocks.fetchTeamAgents.mockResolvedValue({ agents: [] });
  const again = openDialog();
  expect(again.hook.purchaseKey()).toBe('invite-1');
  again.dispose();
});

it("starts a new invite when the create it picks up is already online, and keeps each team's create apart", async () => {
  mocks.mutateAsync.mockReturnValue(new Promise<TeamAgent>(() => {}));
  const first = openDialog();
  expect(first.hook.add(REQUEST, 'standard')).toBeInstanceOf(Promise);
  first.dispose();
  mocks.inFlight.clear();

  // Another team's dialog sees none of it.
  const other = createRoot((dispose) => {
    const hook = useAddTeamAgent({ teamId: () => 'team-2', onAdded: vi.fn() });
    return { hook, dispose };
  });
  expect(other.hook.restored).toBeUndefined();
  other.dispose();

  mocks.fetchTeamAgents.mockResolvedValue({
    agents: [
      { ...AGENT, createdAt: new Date().toISOString(), status: 'running' },
    ],
  });
  const second = openDialog();
  await second.resumed;
  expect(second.hook.state()).toEqual({ kind: 'editing' });
  expect(second.onAdded).not.toHaveBeenCalled();
  expect(second.hook.purchaseKey()).not.toBe('invite-1');
  expect(openDialog().hook.restored).toBeUndefined();
});
