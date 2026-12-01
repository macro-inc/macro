import { ThrownResultError } from '@core/util/result';
import type { ComputerSize } from '@service-auth/computers';
import type { CreateTeamAgent, TeamAgent } from '@service-auth/team-agents';
import { createRoot } from 'solid-js';
import { beforeEach, describe, expect, it, vi } from 'vitest';

const attributes = new Map<string, unknown>();
vi.mock('@macro-inc/observability', () => {
  const span = {
    setAttr: (key: string, value: unknown) => attributes.set(key, value),
    error: () => attributes.set('error', true),
  };
  return {
    Telemetry: {
      span: (_name: string, work: (root: unknown) => unknown) => work(span),
    },
  };
});

import {
  type AgentCreatorCapabilities,
  createAgentCreator,
} from './create-agent-creator';

const ADA: TeamAgent = {
  userId: 'macro|ada-abc123@agents.macro.invalid',
  teamId: 'team-1',
  name: 'Ada',
  jobDescription: '',
  personality: '',
  computerId: '0193a1b2-0000-7000-8000-0000000000c1',
  status: 'provisioning',
  createdAt: '2026-12-01T16:22:03Z',
};

const refusal = (code: string) =>
  new ThrownResultError([{ code, message: code }]);

function setUp(overrides: Partial<AgentCreatorCapabilities> = {}) {
  const capabilities = {
    teamId: 'team-1',
    computer: (): ComputerSize | undefined => 'standard',
    computerKnown: () => true,
    create: vi.fn(async (_request: CreateTeamAgent) => ADA),
    openAgent: vi.fn(async (_agent: TeamAgent) => true),
    openBilling: vi.fn(),
    saveDraft: vi.fn(),
    forgetDraft: vi.fn(),
    ...overrides,
  };
  let dispose = () => {};
  const creator = createRoot((disposeRoot) => {
    dispose = disposeRoot;
    return createAgentCreator(capabilities);
  });
  return { creator, capabilities, dispose };
}

beforeEach(() => attributes.clear());

describe('createAgentCreator', () => {
  it('asks for a name before leaving the Name step', () => {
    const { creator } = setUp();

    expect(creator.next()).toBe(false);
    expect(creator.state.step).toBe('name');
    expect(creator.state.nameAsked).toBe(true);

    creator.setName('Ada');
    expect(creator.state.nameAsked).toBe(false);
    expect(creator.next()).toBe(true);
    expect(creator.state.step).toBe('confirm');
  });

  it('adds the agent with its one computer, then opens its DM and forgets the draft', async () => {
    const create = vi.fn(async (_request: CreateTeamAgent) => ADA);
    const { creator, capabilities } = setUp({ create });
    creator.setName('  Ada ');
    creator.next();

    await creator.add();

    expect(create).toHaveBeenCalledTimes(1);
    expect(create.mock.calls[0]?.[0]).toMatchObject({
      name: 'Ada',
      size: 'standard',
      jobDescription: '',
      personality: '',
    });
    expect(capabilities.openAgent).toHaveBeenCalledWith(ADA);
    expect(capabilities.forgetDraft).toHaveBeenCalled();
    expect(attributes.get('add.outcome')).toBe('added');
  });

  it('keeps the name on a declined card and buys with a new key next time', async () => {
    const create = vi
      .fn<(request: CreateTeamAgent) => Promise<TeamAgent>>()
      .mockRejectedValueOnce(refusal('PAYMENT_DECLINED'))
      .mockResolvedValueOnce(ADA);
    const { creator, capabilities } = setUp({ create });
    creator.setName('Ada');
    creator.next();

    await creator.add();
    expect(creator.state.add).toEqual({ kind: 'declined' });
    expect(creator.state.name).toBe('Ada');
    expect(capabilities.openAgent).not.toHaveBeenCalled();

    await creator.add();
    const [first, second] = create.mock.calls.map(([request]) => request);
    expect(second?.purchaseKey).not.toBe(first?.purchaseKey);
    expect(capabilities.openAgent).toHaveBeenCalledWith(ADA);
  });

  it('says there is no room, and keeps the purchase key', async () => {
    const create = vi
      .fn<(request: CreateTeamAgent) => Promise<TeamAgent>>()
      .mockRejectedValueOnce(refusal('NO_ROOM'))
      .mockResolvedValueOnce(ADA);
    const { creator } = setUp({ create });
    creator.setName('Ada');
    creator.next();

    await creator.add();
    expect(creator.state.add).toEqual({ kind: 'no_room' });

    await creator.add();
    const [first, second] = create.mock.calls.map(([request]) => request);
    expect(second?.purchaseKey).toBe(first?.purchaseKey);
  });

  it('sends nothing when no computer is on sale', async () => {
    const create = vi.fn(async (_request: CreateTeamAgent) => ADA);
    const { creator } = setUp({ create, computer: () => undefined });
    creator.setName('Ada');
    creator.next();

    await creator.add();

    expect(create).not.toHaveBeenCalled();
    expect(creator.state.add).toEqual({ kind: 'no_computer' });
  });

  it('puts the name and step aside for Update card', () => {
    const { creator, capabilities } = setUp();
    creator.setName('Ada');
    creator.next();

    creator.updateCard();

    expect(capabilities.saveDraft).toHaveBeenCalledWith({
      name: 'Ada',
      step: 'confirm',
    });
    expect(capabilities.openBilling).toHaveBeenCalled();
  });

  it('starts from a draft put aside for Update card', () => {
    const { creator } = setUp({ initial: { name: 'Ada', step: 'confirm' } });
    expect(creator.state.name).toBe('Ada');
    expect(creator.state.step).toBe('confirm');
  });

  it('offers to open the DM again when it did not open, without adding twice', async () => {
    const openAgent = vi
      .fn<(agent: TeamAgent) => Promise<boolean>>()
      .mockResolvedValueOnce(false)
      .mockResolvedValueOnce(true);
    const create = vi.fn(async (_request: CreateTeamAgent) => ADA);
    const { creator } = setUp({ create, openAgent });
    creator.setName('Ada');
    creator.next();

    await creator.add();
    expect(creator.state.add).toEqual({ kind: 'added', agent: ADA });

    await creator.add();
    expect(create).toHaveBeenCalledTimes(1);
    expect(openAgent).toHaveBeenCalledTimes(2);
  });

  it('forgets the draft when left, unless it left for Billing', () => {
    const left = setUp();
    left.dispose();
    expect(left.capabilities.forgetDraft).toHaveBeenCalled();

    const billing = setUp();
    billing.creator.updateCard();
    billing.dispose();
    expect(billing.capabilities.forgetDraft).not.toHaveBeenCalled();
  });
});
