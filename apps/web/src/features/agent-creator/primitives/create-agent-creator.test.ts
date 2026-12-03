import { ThrownResultError } from '@core/util/result';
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

import type { AgentFace } from '../core/character';
import {
  type AgentCreator,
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
    computerOnSale: () => true,
    storeFace: async (face: AgentFace) =>
      face.kind === 'picture'
        ? face.url
        : `https://macro.com/static/portrait-${face.look.colour}-${face.look.background}.png`,
    computerKnown: () => true,
    create: vi.fn(async (_request: CreateTeamAgent) => ADA),
    openAgent: vi.fn(async (_agent: TeamAgent) => true),
    ...overrides,
  };
  let dispose = () => {};
  const creator = createRoot((disposeRoot) => {
    dispose = disposeRoot;
    return createAgentCreator(capabilities);
  });
  return { creator, capabilities, dispose };
}

/** Presses Next until Confirm, past the character steps left as they are
 * (the Face step moves on once its face is stored). */
async function nextToConfirm(creator: AgentCreator) {
  while (creator.state.step !== 'confirm') {
    const before = creator.state.step;
    if (!creator.next()) throw new Error(`stuck on ${before}`);
    await vi.waitFor(() => expect(creator.state.step).not.toBe(before));
  }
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
    expect(creator.state.step).toBe('face');
  });

  it('adds the agent with its one computer, then opens its DM', async () => {
    const create = vi.fn(async (_request: CreateTeamAgent) => ADA);
    const { creator, capabilities } = setUp({ create });
    creator.setName('  Ada ');
    await nextToConfirm(creator);

    await creator.add();

    expect(create).toHaveBeenCalledTimes(1);
    // The server refuses fields it doesn't know, such as a size.
    expect(create.mock.calls[0]?.[0]).toEqual({
      name: 'Ada',
      jobDescription: '',
      personality: '',
      avatarUrl: expect.stringMatching(/\/static\/portrait-/),
      purchaseKey: expect.any(String),
    });
    expect(capabilities.openAgent).toHaveBeenCalledWith(ADA);
    expect(attributes.get('add.outcome')).toBe('added');
  });

  it('sends the face, role and personality the character steps set', async () => {
    const create = vi.fn(async (_request: CreateTeamAgent) => ADA);
    const { creator } = setUp({ create });
    creator.setName('Ada');
    creator.next();
    expect(creator.state.step).toBe('face');
    creator.setFace({
      kind: 'portrait',
      look: { colour: 'teal', background: 'dunes' },
    });
    creator.next();
    // The face is stored as its picture before the next step.
    await vi.waitFor(() => expect(creator.state.step).toBe('role'));
    creator.setRole('Answer support email');
    creator.next();
    expect(creator.state.step).toBe('personality');
    creator.setPersonality('Short and warm.');
    creator.next();
    expect(creator.state.step).toBe('confirm');

    // Back keeps what was filled.
    creator.back();
    expect(creator.state.personality).toBe('Short and warm.');
    creator.next();

    await creator.add();

    expect(create.mock.calls[0]?.[0]).toEqual({
      name: 'Ada',
      jobDescription: 'Answer support email',
      personality: 'Short and warm.',
      avatarUrl: 'https://macro.com/static/portrait-teal-dunes.png',
      purchaseKey: expect.any(String),
    });
    expect(attributes.get('agent.face')).toBe('portrait');
    expect(attributes.get('agent.has_role')).toBe(true);
  });

  it('stays on Face when its picture cannot be stored, with Retry or going on without', async () => {
    const create = vi.fn(async (_request: CreateTeamAgent) => ADA);
    const storeFace = vi
      .fn<(face: AgentFace) => Promise<string>>()
      .mockRejectedValueOnce(new Error('upload failed'))
      .mockRejectedValueOnce(new Error('upload failed'));
    const { creator } = setUp({ create, storeFace });
    creator.setName('Ada');
    creator.next();
    creator.next();
    await vi.waitFor(() =>
      expect(creator.state.faceStore).toEqual({ kind: 'failed' })
    );
    expect(creator.state.step).toBe('face');

    // Retry tries again; it fails again, and the admin goes on without.
    creator.next();
    await vi.waitFor(() => expect(storeFace).toHaveBeenCalledTimes(2));
    await vi.waitFor(() =>
      expect(creator.state.faceStore).toEqual({ kind: 'failed' })
    );
    creator.continueWithoutPicture();
    expect(creator.state.step).toBe('role');
    await nextToConfirm(creator);

    await creator.add();
    expect(create.mock.calls[0]?.[0]).toMatchObject({ avatarUrl: null });
    expect(attributes.get('agent.has_avatar')).toBe(false);
  });

  it('keeps the name on a declined card and buys with a new key next time', async () => {
    const create = vi
      .fn<(request: CreateTeamAgent) => Promise<TeamAgent>>()
      .mockRejectedValueOnce(refusal('PAYMENT_DECLINED'))
      .mockResolvedValueOnce(ADA);
    const { creator, capabilities } = setUp({ create });
    creator.setName('Ada');
    await nextToConfirm(creator);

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
    await nextToConfirm(creator);

    await creator.add();
    expect(creator.state.add).toEqual({ kind: 'no_room' });

    await creator.add();
    const [first, second] = create.mock.calls.map(([request]) => request);
    expect(second?.purchaseKey).toBe(first?.purchaseKey);
  });

  it('sends nothing when no computer is on sale', async () => {
    const create = vi.fn(async (_request: CreateTeamAgent) => ADA);
    const { creator } = setUp({ create, computerOnSale: () => false });
    creator.setName('Ada');
    await nextToConfirm(creator);

    await creator.add();

    expect(create).not.toHaveBeenCalled();
    expect(creator.state.add).toEqual({ kind: 'no_computer' });
  });

  it('offers to open the DM again when it did not open, without adding twice', async () => {
    const openAgent = vi
      .fn<(agent: TeamAgent) => Promise<boolean>>()
      .mockResolvedValueOnce(false)
      .mockResolvedValueOnce(true);
    const create = vi.fn(async (_request: CreateTeamAgent) => ADA);
    const { creator } = setUp({ create, openAgent });
    creator.setName('Ada');
    await nextToConfirm(creator);

    await creator.add();
    expect(creator.state.add).toEqual({ kind: 'added', agent: ADA });

    // Back can't rename an agent already added.
    expect(creator.canGoBack()).toBe(false);
    creator.back();
    expect(creator.state.step).toBe('confirm');

    await creator.add();
    expect(create).toHaveBeenCalledTimes(1);
    expect(openAgent).toHaveBeenCalledTimes(2);
  });
});
