import { describe, expect, it } from 'vitest';
import {
  type MacroIds,
  newAgentPolicyCall,
  policyAgentId,
  policySource,
  sameAgent,
} from './policy-source';

const MACRO: MacroIds = { persona: 'macro-persona', agent: 'macro-agent' };

describe('policyAgentId', () => {
  it("keys Macro's persona row by the Macro bot and leaves others alone", () => {
    expect(policyAgentId('macro-persona', MACRO)).toBe('macro-agent');
    expect(policyAgentId('bot-1', MACRO)).toBe('bot-1');
    expect(sameAgent('macro-persona', 'macro-agent', MACRO)).toBe(true);
    expect(sameAgent('bot-1', 'macro-agent', MACRO)).toBe(false);
  });
});

describe('policySource', () => {
  it('follows the agent the server says it follows', () => {
    expect(
      policySource({
        followsAgentId: 'macro-agent',
        sharedWith: ['macro-agent'],
      })
    ).toEqual({ mode: 'follow', agentId: 'macro-agent' });
  });

  it('is its own policy otherwise, naming who shares it', () => {
    expect(policySource({ sharedWith: ['bot-2'] })).toEqual({
      mode: 'own',
      sharedWith: ['bot-2'],
    });
    expect(policySource({ sharedWith: [] })).toEqual({
      mode: 'own',
      sharedWith: [],
    });
  });
});

describe('newAgentPolicyCall', () => {
  it('follows the chosen agent by its policy id', () => {
    expect(
      newAgentPolicyCall(
        'new-bot',
        { mode: 'follow', agentId: 'macro-persona' },
        MACRO
      )
    ).toEqual({
      type: 'follow',
      agentId: 'new-bot',
      followAgentId: 'macro-agent',
    });
  });

  it('fills its own policy with the draft', () => {
    const entries = [
      { target: { kind: 'delete' as const }, state: 'deny' as const },
    ];
    expect(
      newAgentPolicyCall('new-bot', { mode: 'own', entries }, MACRO)
    ).toEqual({ type: 'set-entries', agentId: 'new-bot', set: entries });
  });

  it('needs no call for an empty own draft', () => {
    expect(
      newAgentPolicyCall('new-bot', { mode: 'own', entries: [] }, MACRO)
    ).toBeUndefined();
  });
});
