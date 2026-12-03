import { describe, expect, it, vi } from 'vitest';
import { type Answer, type BridgeDeps, createBridge } from './bridge';

const ARTIFACT = '5b2c8f4e-1f3a-4d6b-9a0e-7c1d2e3f4a5b';
const OTHER = '8d6a1c2b-0000-4000-8000-000000000001';

type Sent = { url: string; init: RequestInit };

function setup(overrides: Partial<BridgeDeps> = {}) {
  const sent: Sent[] = [];
  const respond = vi.fn(
    async (_url: string) =>
      new Response('{"ok":true}', {
        status: 200,
        headers: { 'content-type': 'application/json', 'set-cookie': 'x=1' },
      })
  );
  const consent = vi.fn(async () => true);
  const deps: BridgeDeps = {
    documentId: ARTIFACT,
    level: () => 'use',
    ownDatabaseId: () => undefined,
    hosts: { storage: 'https://gateway.test/dss' },
    credential: async () => 'credential-1',
    visitorToken: () => 'visitor-token',
    renewCredential: async () => 'credential-2',
    consent,
    admit: () => true,
    describe: (code) => `refused: ${code}`,
    confirmOpenUrl: async () => true,
    openUrl: vi.fn(),
    requestAccess: async () => true,
    fetch: (async (input: RequestInfo | URL, init?: RequestInit) => {
      sent.push({ url: String(input), init: init ?? {} });
      return await respond(String(input));
    }) as typeof fetch,
    ...overrides,
  };
  return { bridge: createBridge(deps), sent, respond, consent, deps };
}

const request = (method: string, path: string, extra = {}) => ({
  type: 'macro:request',
  id: 7,
  method,
  url: `https://storage.sdk.invalid${path}`,
  headers: [
    ['content-type', 'application/json'],
    ['authorization', 'Bearer artifact-page'],
    ['cookie', 'session=stolen'],
  ],
  body: null,
  ...extra,
});

function refusal(answer: Answer | undefined) {
  if (!answer || !('body' in answer) || !answer.body) return undefined;
  return JSON.parse(new TextDecoder().decode(answer.body)).refusal;
}

describe('createBridge', () => {
  it('sends with the credential, without cookies or the page’s own headers', async () => {
    const { bridge, sent } = setup();
    const answer = await bridge.handle(request('GET', '/documents'), false);

    expect(sent).toHaveLength(1);
    expect(sent[0]?.url).toBe('https://gateway.test/dss/documents');
    expect(sent[0]?.init.credentials).toBe('omit');
    const headers = new Headers(sent[0]?.init.headers);
    expect(headers.get('authorization')).toBe('Bearer credential-1');
    expect(headers.get('cookie')).toBeNull();
    expect(headers.get('content-type')).toBe('application/json');
    expect(answer).toMatchObject({ type: 'macro:answer', id: 7, status: 200 });
    if (answer && 'headers' in answer) {
      expect(answer.headers).toEqual([['content-type', 'application/json']]);
    }
  });

  it('refuses a change the person did not start, before anything is sent', async () => {
    const { bridge, sent } = setup();
    const answer = await bridge.handle(
      request('PATCH', `/documents/${OTHER}`),
      false
    );
    expect(sent).toHaveLength(0);
    expect(answer).toMatchObject({ status: 403 });
    expect(refusal(answer)).toMatchObject({ code: 'gesture_required' });

    await bridge.handle(request('PATCH', `/documents/${OTHER}`), true);
    expect(sent).toHaveLength(1);
  });

  it('asks for consent before workspace data, and not for shared reads', async () => {
    const consent = vi.fn(async () => false);
    const { bridge, sent } = setup({ consent });

    const shared = await bridge.handle(
      request('GET', `/artifacts/${ARTIFACT}/shared/quotas`),
      false
    );
    expect(shared).toMatchObject({ status: 200 });
    expect(consent).not.toHaveBeenCalled();

    const refused = await bridge.handle(request('GET', '/documents'), false);
    expect(consent).toHaveBeenCalledOnce();
    expect(refusal(refused)).toMatchObject({ code: 'consent_required' });
    expect(sent).toHaveLength(1);
  });

  it('answers a rate-limited page with a typed 429', async () => {
    const { bridge, sent } = setup({ admit: () => false });
    const answer = await bridge.handle(request('GET', '/documents'), false);
    expect(answer).toMatchObject({ status: 429 });
    expect(refusal(answer)).toMatchObject({ code: 'rate_limited' });
    expect(sent).toHaveLength(0);
  });

  it('turns a 403 on an item into "can’t open" with the item to request', async () => {
    const { bridge, respond } = setup();
    respond.mockResolvedValueOnce(
      new Response('{"message":"forbidden"}', { status: 403 })
    );
    const answer = await bridge.handle(
      request('GET', `/documents/${OTHER}`),
      false
    );
    expect(answer).toMatchObject({ status: 403 });
    expect(refusal(answer)).toEqual({
      code: 'no_access',
      message: 'refused: no_access',
      entity: { type: 'document', id: OTHER },
    });
  });

  it('renews the credential once after a 401', async () => {
    const { bridge, respond, sent } = setup();
    respond.mockResolvedValueOnce(new Response(null, { status: 401 }));
    await bridge.handle(request('GET', '/documents'), false);
    expect(
      sent.map((s) => new Headers(s.init.headers).get('authorization'))
    ).toEqual(['Bearer credential-1', 'Bearer credential-2']);
  });

  it('sends a visitor’s shared read without a credential and refuses the rest', async () => {
    const { bridge, sent } = setup({ level: () => undefined });
    const message = { type: 'macro:shared', id: 3, name: 'quotas' };
    const answer = await bridge.handle(message, false);
    expect(answer).toMatchObject({ shared: { ok: true } });
    expect(new Headers(sent[0]?.init.headers).get('authorization')).toBeNull();
    expect(sent[0]?.url).toBe(
      `https://gateway.test/dss/artifacts/${ARTIFACT}/public/shared/quotas`
    );
    expect(sent[0]?.init.method).toBe('POST');
    expect(JSON.parse(String(sent[0]?.init.body))).toEqual({
      token: 'visitor-token',
    });

    // The page's own SDK call for a shared read goes the same way.
    const viaSdk = await bridge.handle(
      request('GET', `/artifacts/${ARTIFACT}/shared/quotas`),
      false
    );
    expect(viaSdk).toMatchObject({ status: 200 });
    expect(sent[1]?.url).toBe(
      `https://gateway.test/dss/artifacts/${ARTIFACT}/public/shared/quotas`
    );

    const refused = await bridge.handle(request('GET', '/documents'), false);
    expect(refusal(refused)).toMatchObject({ code: 'sign_in_required' });
  });

  it('refuses an own-database request the host holds back, before sending it', async () => {
    const database = '0190f5a0-0000-7000-8000-0000000000db';
    const { bridge, sent } = setup({
      level: () => 'view',
      ownDatabaseId: () => database,
      refuseOwnPath: (path) => path.endsWith('/permissions'),
    });
    const refused = await bridge.handle(
      request('GET', `/databases/${database}/permissions`),
      false
    );
    expect(refusal(refused)).toMatchObject({ code: 'not_allowed' });
    expect(sent).toHaveLength(0);

    await bridge.handle(request('GET', `/databases/${database}`), false);
    expect(sent[0]?.url).toBe(`https://gateway.test/dss/databases/${database}`);
  });

  it('sends a read the host holds to the own database without asking consent', async () => {
    const held = new TextEncoder().encode('{"held":true}').buffer;
    const ownWorkspaceRead = vi.fn((_method: string, path: string) =>
      path === '/databases/query/read' ? held : undefined
    );
    const { bridge, sent, consent } = setup({
      level: () => 'view',
      hosts: {
        storage: 'https://gateway.test/dss',
        email: 'https://gateway.test/email',
      },
      ownWorkspaceRead,
    });
    consent.mockResolvedValue(false);
    const bytes = new TextEncoder().encode('{"sql":"SELECT 1"}');
    const page = new ArrayBuffer(bytes.length);
    new Uint8Array(page).set(bytes);
    const answer = await bridge.handle(
      request('POST', '/databases/query/read', { body: page }),
      false
    );
    expect(answer).toMatchObject({ status: 200 });
    expect(consent).not.toHaveBeenCalled();
    expect(ownWorkspaceRead).toHaveBeenCalledWith(
      'POST',
      '/databases/query/read',
      page
    );
    expect(sent[0]?.init.body).toBe(held);

    const refused = await bridge.handle(request('GET', '/documents'), false);
    expect(refusal(refused)).toMatchObject({ code: 'consent_required' });

    // The same path on another service is no own read.
    const elsewhere = await bridge.handle(
      {
        ...request('POST', '/databases/query/read', { body: page }),
        url: 'https://email.sdk.invalid/databases/query/read',
      },
      false
    );
    expect(refusal(elsewhere)).toMatchObject({ code: 'consent_required' });
    expect(sent).toHaveLength(1);
  });

  it('sends a "Can use" own-database batch to the artifact as the page wrote it', async () => {
    const database = '0190f5a0-0000-7000-8000-0000000000db';
    const { bridge, sent } = setup({ ownDatabaseId: () => database });
    const bytes = new TextEncoder().encode(
      JSON.stringify({ ops: [], baseVersions: {} })
    );
    const batch = new ArrayBuffer(bytes.length);
    new Uint8Array(batch).set(bytes);
    const answer = await bridge.handle(
      request('POST', `/databases/${database}/ops`, { body: batch }),
      true
    );
    expect(answer).toMatchObject({ status: 200 });
    expect(sent[0]?.url).toBe(
      `https://gateway.test/dss/artifacts/${ARTIFACT}/database/ops`
    );
    expect(sent[0]?.init.method).toBe('POST');
    expect(new Headers(sent[0]?.init.headers).get('content-type')).toBe(
      'application/json'
    );
    expect(new TextDecoder().decode(sent[0]?.init.body as ArrayBuffer)).toBe(
      '{"ops":[],"baseVersions":{}}'
    );
  });

  it('types a shared read that waits for approval', async () => {
    const { bridge, respond } = setup();
    respond.mockResolvedValueOnce(
      new Response('{"code":"waiting_for_approval"}', { status: 409 })
    );
    const answer = await bridge.handle(
      { type: 'macro:shared', id: 4, name: 'quotas' },
      false
    );
    expect(answer).toMatchObject({
      refusal: { code: 'waiting_for_approval' },
    });
  });

  it('asks for a refresh without consent and waits for the run to end', async () => {
    const consent = vi.fn(async () => false);
    const sleep = vi.fn(async () => {});
    const { bridge, sent, respond } = setup({ consent, sleep });
    respond
      .mockResolvedValueOnce(
        Response.json({ outcome: 'started', lastRunAt: null })
      )
      .mockResolvedValueOnce(Response.json({ lastRunAt: null, running: true }))
      .mockResolvedValueOnce(
        Response.json({ lastRunAt: '2026-12-02T12:00:00Z', running: false })
      );
    const answer = await bridge.handle(
      { type: 'macro:refresh', id: 5, name: 'feed' },
      false
    );

    expect(consent).not.toHaveBeenCalled();
    expect(sent.map((s) => [s.init.method, s.url])).toEqual([
      ['POST', `https://gateway.test/dss/artifacts/${ARTIFACT}/refresh/feed`],
      ['GET', `https://gateway.test/dss/artifacts/${ARTIFACT}/refresh/feed`],
      ['GET', `https://gateway.test/dss/artifacts/${ARTIFACT}/refresh/feed`],
    ]);
    expect(new Headers(sent[0]?.init.headers).get('authorization')).toBe(
      'Bearer credential-1'
    );
    expect(sent[0]?.init.body).toBeUndefined();
    expect(answer).toEqual({
      type: 'macro:answer',
      id: 5,
      refresh: {
        outcome: 'started',
        lastRunAt: '2026-12-02T12:00:00Z',
        finished: true,
      },
    });
  });

  it('answers a fresh refresh at once', async () => {
    const sleep = vi.fn(async () => {});
    const { bridge, sent, respond } = setup({ sleep });
    respond.mockResolvedValueOnce(
      Response.json({ outcome: 'fresh', lastRunAt: '2026-12-02T11:58:00Z' })
    );
    const answer = await bridge.handle(
      { type: 'macro:refresh', id: 6, name: 'feed' },
      false
    );
    expect(sent).toHaveLength(1);
    expect(sleep).not.toHaveBeenCalled();
    expect(answer).toMatchObject({
      refresh: { outcome: 'fresh', finished: true },
    });
  });

  it('types a refused refresh and runs nothing for a visitor', async () => {
    const { bridge, respond } = setup();
    respond.mockResolvedValueOnce(
      Response.json({ code: 'paused', message: 'paused' }, { status: 409 })
    );
    expect(
      await bridge.handle({ type: 'macro:refresh', id: 1, name: 'feed' }, false)
    ).toMatchObject({ refusal: { code: 'paused' } });

    const visitor = setup({ level: () => undefined });
    expect(
      await visitor.bridge.handle(
        { type: 'macro:refresh', id: 2, name: 'feed' },
        false
      )
    ).toMatchObject({ refusal: { code: 'sign_in_required' } });
    expect(visitor.sent).toHaveLength(0);
  });

  it('opens only http links, after Macro shows where they go', async () => {
    const confirmOpenUrl = vi.fn(async () => true);
    const openUrl = vi.fn();
    const { bridge } = setup({ confirmOpenUrl, openUrl });
    await bridge.handle(
      { type: 'macro:openUrl', id: 1, url: 'javascript:alert(1)' },
      true
    );
    expect(confirmOpenUrl).not.toHaveBeenCalled();
    const answer = await bridge.handle(
      { type: 'macro:openUrl', id: 2, url: 'https://example.com/a' },
      true
    );
    expect(confirmOpenUrl).toHaveBeenCalledWith('https://example.com/a');
    expect(openUrl).toHaveBeenCalledWith('https://example.com/a');
    expect(answer).toMatchObject({ done: true });
  });

  it('asks for access only after a gesture', async () => {
    const requestAccess = vi.fn(async () => true);
    const { bridge } = setup({ requestAccess });
    const message = {
      type: 'macro:requestAccess',
      id: 5,
      entity: { type: 'document', id: OTHER },
    };
    expect(await bridge.handle(message, false)).toMatchObject({
      refusal: { code: 'gesture_required' },
    });
    expect(await bridge.handle(message, true)).toMatchObject({ done: true });
    expect(requestAccess).toHaveBeenCalledWith({ type: 'document', id: OTHER });
  });

  it('ignores messages that are not requests', async () => {
    const { bridge } = setup();
    expect(
      await bridge.handle({ type: 'macro:size', height: 4 }, false)
    ).toBeUndefined();
    expect(await bridge.handle('hello', false)).toBeUndefined();
  });
});
