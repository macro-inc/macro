import { MutationObserver, QueryClient } from '@tanstack/query-core';
import { describe, expect, it } from 'vitest';
import type { AgentPolicy, PermissionTarget, PolicyEntry } from '../core/model';
import { agentPermissionsKeys } from './keys';
import { editPolicyEntriesCallbacks } from './policy-cache';
import type { PolicyEntries } from './policy-client';

const POLICY = 'policy-1';
const KEY = agentPermissionsKeys.agentPolicy('agent-1').queryKey;

function entry(target: PermissionTarget, state: PolicyEntry['state']) {
  return { target, state, setBy: 'person' as const, updatedAt: 'then' };
}

function deferred<T>() {
  let resolve!: (value: T) => void;
  let reject!: (error: unknown) => void;
  const promise = new Promise<T>((res, rej) => {
    resolve = res;
    reject = rej;
  });
  return { promise, resolve, reject };
}

function states(client: QueryClient) {
  return client
    .getQueryData<AgentPolicy>(KEY)
    ?.entries.map((e) => [e.target, e.state]);
}

describe('editPolicyEntriesCallbacks', () => {
  it('keeps a later saved edit when an earlier edit fails after it', async () => {
    const client = new QueryClient();
    client.setQueryData<AgentPolicy>(KEY, {
      agentId: 'agent-1',
      policyId: POLICY,
      entries: [entry({ kind: 'read' }, 'allow')],
      sharedWith: [],
    });
    const first = deferred<PolicyEntries>();
    const second = deferred<PolicyEntries>();
    const observer = (answer: Promise<PolicyEntries>) =>
      new MutationObserver(client, {
        mutationFn: () => answer,
        ...editPolicyEntriesCallbacks(client),
      });

    // Toggle write to deny, then send to ask, before either answers.
    const a = observer(first.promise).mutate({
      agentId: 'agent-1',
      policyId: POLICY,
      update: {
        set: [{ target: { kind: 'write' }, state: 'deny' }],
        clear: [],
      },
    });
    const b = observer(second.promise).mutate({
      agentId: 'agent-1',
      policyId: POLICY,
      update: { set: [{ target: { kind: 'send' }, state: 'ask' }], clear: [] },
    });
    await new Promise((resolve) => setTimeout(resolve, 0));

    // The second saves (the server never got the first), then the first fails.
    second.resolve({
      policyId: POLICY,
      entries: [
        entry({ kind: 'read' }, 'allow'),
        entry({ kind: 'send' }, 'ask'),
      ],
    });
    await b;
    first.reject(new Error('offline'));
    await a.catch(() => undefined);

    expect(states(client)).toEqual([
      [{ kind: 'read' }, 'allow'],
      [{ kind: 'send' }, 'ask'],
    ]);
  });

  it('takes back a failed edit to the entry it replaced', async () => {
    const client = new QueryClient();
    client.setQueryData<AgentPolicy>(KEY, {
      agentId: 'agent-1',
      policyId: POLICY,
      entries: [entry({ kind: 'write' }, 'ask')],
      sharedWith: [],
    });
    const failed = new MutationObserver(client, {
      mutationFn: () => Promise.reject(new Error('offline')),
      ...editPolicyEntriesCallbacks(client),
    }).mutate({
      agentId: 'agent-1',
      policyId: POLICY,
      update: {
        set: [{ target: { kind: 'write' }, state: 'deny' }],
        clear: [],
      },
    });
    await failed.catch(() => undefined);

    expect(states(client)).toEqual([[{ kind: 'write' }, 'ask']]);
  });
});
