import { err, ok } from 'neverthrow';
import { describe, expect, it } from 'vitest';
import type { AgentPolicy } from '../core/model';
import type { EntriesUpdate } from '../core/policy-table';
import { applyNewAgentPolicy } from './new-agent-policy';

type Call =
  | { name: 'get'; agentId: string }
  | { name: 'putEntries'; policyId: string; update: EntriesUpdate }
  | {
      name: 'choose';
      agentId: string;
      choice: { followAgentId: string } | { own: true };
    };

function policy(agentId: string): AgentPolicy {
  return {
    agentId,
    policyId: `policy-${agentId}`,
    entries: [],
    sharedWith: [],
  };
}

/** A policy client that records each call; `failGet` refuses reads. */
function fakeClient(options: { failGet?: boolean } = {}) {
  const calls: Call[] = [];
  return {
    calls,
    client: {
      get: async (agentId: string) => {
        calls.push({ name: 'get', agentId });
        return options.failGet
          ? err([{ code: 'not_found', message: 'gone' }])
          : ok(policy(agentId));
      },
      putEntries: async (policyId: string, update: EntriesUpdate) => {
        calls.push({ name: 'putEntries', policyId, update });
        return ok({ policyId, entries: [] });
      },
      choose: async (
        agentId: string,
        choice: { followAgentId: string } | { own: true }
      ) => {
        calls.push({ name: 'choose', agentId, choice });
        return ok(policy(agentId));
      },
    },
  };
}

describe('applyNewAgentPolicy', () => {
  it('follows the chosen agent with one policy choice', async () => {
    const { calls, client } = fakeClient();
    const saved = await applyNewAgentPolicy(
      { type: 'follow', agentId: 'new-bot', followAgentId: 'macro' },
      client
    );
    expect(saved).toBe(true);
    expect(calls).toEqual([
      {
        name: 'choose',
        agentId: 'new-bot',
        choice: { followAgentId: 'macro' },
      },
    ]);
  });

  it("reads the new agent's own policy, then sets the draft on it", async () => {
    const { calls, client } = fakeClient();
    const set = [{ target: { kind: 'send' as const }, state: 'ask' as const }];
    const saved = await applyNewAgentPolicy(
      { type: 'set-entries', agentId: 'new-bot', set },
      client
    );
    expect(saved).toBe(true);
    expect(calls).toEqual([
      { name: 'get', agentId: 'new-bot' },
      {
        name: 'putEntries',
        policyId: 'policy-new-bot',
        update: { set, clear: [] },
      },
    ]);
  });

  it('reports failure and writes nothing when the policy cannot be read', async () => {
    const { calls, client } = fakeClient({ failGet: true });
    const saved = await applyNewAgentPolicy(
      { type: 'set-entries', agentId: 'new-bot', set: [] },
      client
    );
    expect(saved).toBe(false);
    expect(calls.map((call) => call.name)).toEqual(['get']);
  });
});
