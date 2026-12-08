import { describe, expect, it } from 'vitest';
import {
  defaultModelChoice,
  defaultModelLabel,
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
        'chat-default',
        catalog.models
      )
    ).toBe(true);
    expect(
      isOnDefault(
        saved,
        { agentId: 'macro', model: 'opus' },
        'chat-default',
        catalog.models
      )
    ).toBe(false);
    expect(
      isOnDefault(
        saved,
        { agentId: CODER, model: 'chat-default' },
        'chat-default',
        catalog.models
      )
    ).toBe(false);
  });

  it('matches a channel default on the model the channel runs on now', () => {
    const saved = { agentId: 'macro', model: 'channel:astra' };
    const models = [
      { id: 'openai/gpt-6-astra', name: 'GPT-6 Astra' },
      { id: 'openai/gpt-6.1-astra', name: 'GPT-6.1 Astra' },
    ];
    expect(
      isOnDefault(
        saved,
        { agentId: 'macro', model: 'openai/gpt-6.1-astra' },
        undefined,
        models
      )
    ).toBe(true);
    expect(
      isOnDefault(
        saved,
        { agentId: 'macro', model: 'openai/gpt-6-astra' },
        undefined,
        models
      )
    ).toBe(false);
  });
});

describe('a channel default', () => {
  const astra = {
    available: true,
    models: [
      { id: 'chat-default' },
      { id: 'openai/gpt-6-astra', name: 'GPT-6 Astra' },
      { id: 'openai/gpt-6.1-astra', name: 'GPT-6.1 Astra' },
    ],
  };
  const base = {
    agents: roster(true),
    settling: false,
    paidModels: ['anthropic/claude-opus-5-5'],
    hasPaidAccess: true,
  };

  it('starts while the catalog has a member, and stays a channel until sent', () => {
    const resolved = resolveConversationDefault({
      ...base,
      catalog: astra,
      saved: { agentId: 'macro', model: 'channel:astra' },
    });
    expect(resolved?.model).toBe('channel:astra');
    expect(resolved?.problem).toBeUndefined();
  });

  it('falls back once a complete catalog has no member of it', () => {
    const resolved = resolveConversationDefault({
      ...base,
      catalog: { available: true, models: [{ id: 'chat-default' }] },
      saved: { agentId: 'macro', model: 'channel:astra' },
    });
    expect(resolved?.model).toBeUndefined();
    expect(resolved?.problem).toMatchObject({
      kind: 'model-unavailable',
      model: 'channel:astra',
      needsPlan: false,
    });
  });

  it('needs a plan when the channel is paid models only', () => {
    const resolved = resolveConversationDefault({
      ...base,
      hasPaidAccess: false,
      catalog: { available: true, models: [{ id: 'chat-default' }] },
      saved: { agentId: 'macro', model: 'channel:opus' },
    });
    expect(resolved?.problem).toMatchObject({ needsPlan: true });
  });

  it('is what a pick of any model in the channel saves', () => {
    expect(defaultModelChoice('openai/gpt-6-astra', astra.models)).toBe(
      'channel:astra'
    );
    expect(defaultModelChoice('openai/gpt-6.1-astra', astra.models)).toBe(
      'channel:astra'
    );
    expect(defaultModelChoice('channel:sol', [])).toBe('channel:sol');
    expect(defaultModelChoice('chat-default', astra.models)).toBe(
      'chat-default'
    );
  });

  it('is named after the model it runs on now', () => {
    expect(defaultModelLabel('channel:astra', astra.models)).toBe(
      'GPT-6.1 Astra'
    );
    expect(defaultModelLabel('channel:astra', [])).toBe('Astra');
  });
});

describe('savedConversationDefault', () => {
  it('reads a model id saved before channels as its channel', () => {
    expect(
      savedConversationDefault(CODER, 'anthropic/claude-opus-5-5')
    ).toEqual({ agentId: CODER, model: 'channel:opus' });
    expect(savedConversationDefault(CODER, 'openai/gpt-6-astra')).toEqual({
      agentId: CODER,
      model: 'channel:astra',
    });
    expect(savedConversationDefault(CODER, 'channel:sol')).toEqual({
      agentId: CODER,
      model: 'channel:sol',
    });
    expect(savedConversationDefault(CODER, 'chat-default')).toEqual({
      agentId: CODER,
      model: 'chat-default',
    });
    // A retired model maps to its replacement first, then to that channel.
    expect(savedConversationDefault(CODER, 'openai/gpt-5.6')).toEqual({
      agentId: CODER,
      model: 'channel:sol',
    });
    expect(savedConversationDefault(CODER, 'google/gemini-3.8-flash')).toEqual({
      agentId: CODER,
      model: 'channel:hydrogen',
    });
    expect(savedConversationDefault(CODER, null)).toEqual({
      agentId: CODER,
      model: undefined,
    });
  });
});
