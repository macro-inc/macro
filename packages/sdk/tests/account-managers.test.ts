import { afterEach, describe, expect, test } from 'bun:test';
import { Macro } from '../src/macro';

const originalFetch = globalThis.fetch;

afterEach(() => {
  globalThis.fetch = originalFetch;
});

const grantId = '019a4f2e-7c1b-7d3a-9e2f-3b1c8d5a6f70';
const person = 'macro|person@example.test';
const agent = 'macro|agent@example.test';

function grant(scopes: string[]) {
  return {
    id: grantId,
    managedUserId: person,
    managerUserId: agent,
    requestedBy: 'manager',
    status: 'pending',
    expiresAt: '2026-12-17T00:00:00Z',
    createdAt: '2026-12-10T00:00:00Z',
    claimedAt: null,
    lastUsedAt: null,
    scopes,
  };
}

function recordRequests(answer: unknown) {
  const requests: Request[] = [];
  globalThis.fetch = (async (input, init) => {
    const request = input instanceof Request ? input : new Request(input, init);
    requests.push(request.clone());
    return Response.json(answer);
  }) as typeof fetch;
  const macro = new Macro({
    token: 'user-token',
    hosts: { storage: 'https://storage.example.test' },
  });
  return { macro, requests };
}

describe('account manager scopes', () => {
  test('asking to manage sends the scopes and reads them back', async () => {
    const { macro, requests } = recordRequests(
      grant(['mail_read', 'calendar']),
    );

    const asked = await macro.accountManagers.askToManage(
      macro.users.byId(person),
      { scopes: ['mail_read', 'calendar'] },
    );

    expect(await requests[0].json()).toEqual({
      counterpartyId: person,
      callerRole: 'manager',
      scopes: ['mail_read', 'calendar'],
    });
    expect(await asked.scopes()).toEqual(['mail_read', 'calendar']);
  });

  test('asking without scopes leaves them to the server default', async () => {
    const { macro, requests } = recordRequests(grant(['documents']));

    await macro.accountManagers.askToBeManagedBy(macro.users.byId(agent));

    expect(await requests[0].json()).toEqual({
      counterpartyId: agent,
      callerRole: 'managed',
    });
  });

  test('approving sends the chosen scopes, or none to keep the request', async () => {
    const { macro, requests } = recordRequests(grant(['tasks']));
    const pending = macro.accountManagers.byId(grantId);

    await pending.approve({ scopes: ['tasks'] });
    await pending.approve();

    expect(new URL(requests[0].url).pathname).toBe(
      `/account-managers/${grantId}/response`,
    );
    expect(await requests[0].json()).toEqual({
      decision: 'approve',
      scopes: ['tasks'],
    });
    expect(await requests[1].json()).toEqual({ decision: 'approve' });
  });
});
