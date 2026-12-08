import { afterEach, describe, expect, test } from 'bun:test';
import type { Favorite } from '../generated/storage/types.gen';
import { Macro } from '../src/macro';

const originalFetch = globalThis.fetch;
const sessionId = '0198a4cc-e138-7670-a308-a6b766602700';
const favorite: Favorite = {
  entityId: sessionId,
  entityType: 'agent_session',
  createdAt: '2026-12-07T22:05:00Z',
  sortOrder: 0,
};

type SentRequest = {
  method: string;
  path: string;
  search: string;
  body: unknown;
};

function storageMacro() {
  const sent: SentRequest[] = [];
  globalThis.fetch = (async (input, init) => {
    const request = input instanceof Request ? input : new Request(input, init);
    const url = new URL(request.url);
    const text = await request.text();
    sent.push({
      method: request.method,
      path: url.pathname,
      search: url.search,
      body: text ? JSON.parse(text) : undefined,
    });
    if (request.method === 'GET')
      return Response.json({ favorites: [favorite] });
    if (request.method === 'POST') return Response.json(favorite);
    return Response.json({});
  }) as typeof fetch;
  const macro = new Macro({
    token: 'user-token',
    hosts: { storage: 'https://storage.example.test' },
  });
  return { macro, sent };
}

afterEach(() => {
  globalThis.fetch = originalFetch;
});

describe('agent session favorites', () => {
  test('a session favorites and unfavorites itself as an agent_session', async () => {
    const { macro, sent } = storageMacro();
    const session = macro.agentSessions.byId(sessionId);

    await expect(session.favorite()).resolves.toBe(session);
    await expect(session.unfavorite()).resolves.toBe(session);

    expect(sent).toEqual([
      {
        method: 'POST',
        path: '/favorites',
        search: '',
        body: { entityId: sessionId, entityType: 'agent_session' },
      },
      {
        method: 'DELETE',
        path: `/favorites/agent_session/${sessionId}`,
        search: '',
        body: undefined,
      },
    ]);
  });

  test('macro.favorites adds, lists and removes a session', async () => {
    const { macro, sent } = storageMacro();
    const session = macro.agentSessions.byId(sessionId);

    await expect(macro.favorites.add(session)).resolves.toEqual(favorite);
    await expect(
      macro.favorites.list({ entityTypes: ['agent_session'] }),
    ).resolves.toEqual([favorite]);
    await macro.favorites.remove(session);

    expect(
      sent.map(({ method, path, search }) => ({ method, path, search })),
    ).toEqual([
      { method: 'POST', path: '/favorites', search: '' },
      {
        method: 'GET',
        path: '/favorites',
        search: '?entityType=agent_session',
      },
      {
        method: 'DELETE',
        path: `/favorites/agent_session/${sessionId}`,
        search: '',
      },
    ]);
    expect(sent[0].body).toEqual({
      entityId: sessionId,
      entityType: 'agent_session',
    });
  });
});
