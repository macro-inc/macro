import { describe, expect, test } from 'bun:test';
import { Macro } from '../src/macro';
import { requestAuthHeaders } from '../src/utils/client';

describe('requestAuthHeaders', () => {
  test('token: mak_abc sends the user API key header', async () => {
    expect(
      await requestAuthHeaders({ type: 'user', token: 'mak_abc' }),
    ).toEqual([['x-macro-user-api-key', 'mak_abc']]);
  });

  test('auth.apiKey sends a legacy unprefixed key', async () => {
    expect(
      await requestAuthHeaders({ type: 'user', apiKey: 'legacy0123' }),
    ).toEqual([['x-macro-user-api-key', 'legacy0123']]);
  });

  test('auth.apiKey rejects an mbot_ token', async () => {
    await expect(
      requestAuthHeaders({ type: 'user', apiKey: 'mbot_x' }),
    ).rejects.toThrow(
      "bot token passed as a user credential. Use auth: { type: 'bot', token } or MACRO_BOT_TOKEN.",
    );
  });

  test('token JWT sends Authorization Bearer', async () => {
    expect(
      await requestAuthHeaders({ type: 'user', token: 'eyJhbGciOi.jwt' }),
    ).toEqual([['Authorization', 'Bearer eyJhbGciOi.jwt']]);
  });

  test('token: mbot_x rejects', async () => {
    await expect(
      requestAuthHeaders({ type: 'user', token: 'mbot_x' }),
    ).rejects.toThrow(
      "bot token passed as a user credential. Use auth: { type: 'bot', token } or MACRO_BOT_TOKEN.",
    );
  });

  test('bot auth with a mak_ token rejects', async () => {
    await expect(
      requestAuthHeaders({ type: 'bot', token: 'mak_abc' }),
    ).rejects.toThrow(
      "user API key passed as a bot token. Use auth: { type: 'user', apiKey } or MACRO_API_KEY.",
    );
  });

  test('bot auth with a legacy API key rejects', async () => {
    await expect(
      requestAuthHeaders({ type: 'bot', token: 'legacy0123' }),
    ).rejects.toThrow(
      "user API key passed as a bot token. Use auth: { type: 'user', apiKey } or MACRO_API_KEY.",
    );
  });
});

describe('requestedAs', () => {
  test('throws at construction for a user apiKey', () => {
    expect(
      () =>
        new Macro({
          auth: { type: 'user', apiKey: 'mak_abc' },
          requestedAs: 'macro|w@x.com',
        }),
    ).toThrow(
      'requestedAs() requires bot auth — a user token always acts as its own user',
    );
  });
});

describe('account manager delegation', () => {
  const grant = '0193b2a4-7c1e-7d3a-9f00-000000000001';

  test('an apiKey with a grant sends the key and the grant', async () => {
    expect(
      await requestAuthHeaders({
        type: 'user',
        apiKey: 'mak_agent',
        accountManagerGrant: grant,
      }),
    ).toEqual([
      ['x-macro-user-api-key', 'mak_agent'],
      ['x-macro-account-manager-grant', grant],
    ]);
  });

  test('asManaged keeps the key and adds the grant to every request', async () => {
    const seen: Headers[] = [];
    const realFetch = globalThis.fetch;
    globalThis.fetch = (async (
      input: Request | string | URL,
      init?: RequestInit,
    ) => {
      seen.push(new Request(input, init).headers);
      return new Response('{}', {
        headers: { 'content-type': 'application/json' },
      });
    }) as typeof fetch;
    try {
      const agent = new Macro({
        env: 'dev',
        auth: { type: 'user', apiKey: 'mak_agent' },
      });
      const managed = agent.accountManagers.byId(grant).asManaged();
      await managed.myPrincipalId().catch(() => undefined);
      await managed._client.fetchAs('https://example.invalid/file');
    } finally {
      globalThis.fetch = realFetch;
    }
    expect(seen.length).toBeGreaterThanOrEqual(2);
    for (const headers of seen) {
      expect(headers.get('x-macro-user-api-key')).toBe('mak_agent');
      expect(headers.get('x-macro-account-manager-grant')).toBe(grant);
    }
  });

  test('asManaged accepts a mak_ token', () => {
    const agent = new Macro({ env: 'dev', token: 'mak_agent' });
    expect(() => agent.accountManagers.byId(grant).asManaged()).not.toThrow();
  });

  test('asManaged throws for a bot or a bearer token', () => {
    for (const macro of [
      new Macro({ env: 'dev', auth: { type: 'bot', token: 'mbot_x' } }),
      new Macro({ env: 'dev', token: 'eyJhbGciOi.jwt' }),
    ]) {
      expect(() => macro.accountManagers.byId(grant).asManaged()).toThrow(
        "asManaged() needs the manager's own user API key",
      );
    }
  });
});
