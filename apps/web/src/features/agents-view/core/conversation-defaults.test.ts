import { describe, expect, it } from 'vitest';
import {
  isOnDefault,
  resolveConversationDefault,
  savedConversationDefault,
} from './conversation-defaults';
import { buildAgentRoster } from './roster';

const MACHINE = '0b9c7d1e-6f43-4c1a-9d5e-2b8a3f4e5c6d';
const CODER = '7d2f1c3a-1e4b-4a8f-9c6d-5b3e2a1f0c9d';

function roster(connected: boolean) {
  return buildAgentRoster({
    agents: [
      {
        bot: { id: CODER, name: 'Claude Code', handle: 'claude-code' },
        harness: 'macrod',
        harness_id: MACHINE,
        is_coding: true,
        default_model: 'default',
      },
    ],
    runtimes: [{ id: MACHINE, name: 'Studio', connected, access: 'owner' }],
    cursorConnected: true,
    cursorNeedsConnection: false,
    macroDefaultModel: 'chat-default',
  });
}

const catalog = {
  available: true,
  models: [{ id: 'chat-default' }, { id: 'opus' }],
};

describe('resolveConversationDefault', () => {
  const base = {
    agents: roster(true),
    settling: false,
    catalog,
    paidModels: ['opus', 'paid-only'],
    hasPaidAccess: true,
  };

  it('has nothing to resolve until a default is saved', () => {
    expect(
      resolveConversationDefault({ ...base, saved: undefined })
    ).toBeUndefined();
  });

  it('starts the saved agent on the saved model', () => {
    const resolved = resolveConversationDefault({
      ...base,
      saved: { agentId: 'macro', model: 'opus' },
    });
    expect(resolved?.agent?.id).toBe('macro');
    expect(resolved?.model).toBe('opus');
    expect(resolved?.problem).toBeUndefined();
  });

  it('keeps the agent on its own model when the saved one left the catalog', () => {
    const resolved = resolveConversationDefault({
      ...base,
      saved: { agentId: 'macro', model: 'gone' },
    });
    expect(resolved?.agent?.id).toBe('macro');
    expect(resolved?.model).toBeUndefined();
    expect(resolved?.problem).toMatchObject({
      kind: 'model-unavailable',
      needsPlan: false,
    });
  });

  it('says a paid model needs a plan for a user without one', () => {
    const resolved = resolveConversationDefault({
      ...base,
      hasPaidAccess: false,
      saved: { agentId: 'macro', model: 'paid-only' },
    });
    expect(resolved?.problem).toMatchObject({
      kind: 'model-unavailable',
      needsPlan: true,
    });
  });

  it('keeps the saved model while the catalog is still loading', () => {
    const resolved = resolveConversationDefault({
      ...base,
      catalog: { available: false, models: [] },
      saved: { agentId: 'macro', model: 'gone' },
    });
    expect(resolved?.model).toBe('gone');
    expect(resolved?.problem).toBeUndefined();
  });

  it('drops a default whose machine is offline, but not while the roster settles', () => {
    const saved = { agentId: CODER };
    const offline = resolveConversationDefault({
      ...base,
      agents: roster(false),
      saved,
    });
    expect(offline?.agent).toBeUndefined();
    expect(offline?.problem?.kind).toBe('agent-unavailable');

    const settling = resolveConversationDefault({
      ...base,
      agents: roster(false),
      settling: true,
      saved,
    });
    expect(settling?.agent?.id).toBe(CODER);
    expect(settling?.problem).toBeUndefined();
  });

  it('reports a deleted agent only once the roster has loaded', () => {
    const saved = { agentId: 'deleted-agent' };
    expect(
      resolveConversationDefault({ ...base, settling: true, saved })?.problem
    ).toBeUndefined();
    expect(resolveConversationDefault({ ...base, saved })?.problem?.kind).toBe(
      'agent-missing'
    );
  });
});

describe('isOnDefault', () => {
  it('matches the agent’s own model when the default follows it', () => {
    const saved = { agentId: 'macro' };
    expect(
      isOnDefault(
        saved,
        { agentId: 'macro', model: 'chat-default' },
        'chat-default'
      )
    ).toBe(true);
    expect(
      isOnDefault(saved, { agentId: 'macro', model: 'opus' }, 'chat-default')
    ).toBe(false);
    expect(
      isOnDefault(
        saved,
        { agentId: CODER, model: 'chat-default' },
        'chat-default'
      )
    ).toBe(false);
  });
});

describe('savedConversationDefault', () => {
  it('reads a default saved on a retired model as its replacement', () => {
    expect(
      savedConversationDefault(CODER, 'anthropic/claude-haiku-4-5')
    ).toEqual({ agentId: CODER, model: 'anthropic/claude-haiku-5-5' });
    expect(
      savedConversationDefault(CODER, 'anthropic/claude-opus-5-5')
    ).toEqual({ agentId: CODER, model: 'anthropic/claude-opus-5-5' });
    expect(savedConversationDefault(CODER, null)).toEqual({
      agentId: CODER,
      model: undefined,
    });
  });
});
