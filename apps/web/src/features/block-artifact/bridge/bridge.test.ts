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
    apps: () => new Set(['stripe']),
    hosts: {
      storage: 'https://gateway.test/dss',
      'agent-harness': 'https://gateway.test/harness',
    },
    credential: async () => 'credential-1',
    visitorToken: () => 'visitor-token',
    renewCredential: async () => 'credential-2',
    consent,
    admit: () => true,
    describe: (code) => `refused: ${code}`,
    confirmOpenUrl: async () => true,
    openUrl: vi.fn(),
    requestAccess: async () => true,
    connectApp: vi.fn(async () => true),
    confirmAppWrite: vi.fn(async () => true),
    writeAsPerson: vi.fn(async () => ({ isError: false, content: [] })),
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

const json = (status: number, body: unknown) =>
  new Response(JSON.stringify(body), {
    status,
    headers: { 'content-type': 'application/json' },
  });

const appCall = (app: string, tool: string, args: object = {}) => ({
  type: 'macro:request',
  id: 9,
  method: 'POST',
  url: `https://agent-harness.sdk.invalid/connected-apps/${app}/calls`,
  headers: [['content-type', 'application/json']],
  body: bodyBuffer({ tool, arguments: args }),
});

/** A request body as the frame relays it: an ArrayBuffer of this realm. */
function bodyBuffer(value: unknown): ArrayBuffer {
  const bytes = new TextEncoder().encode(JSON.stringify(value));
  const buffer = new ArrayBuffer(bytes.byteLength);
  new Uint8Array(buffer).set(bytes);
  return buffer;
}

function answerJson(answer: Answer | undefined) {
  if (!answer || !('body' in answer) || !answer.body) return undefined;
  return JSON.parse(new TextDecoder().decode(answer.body));
}

describe('createBridge, the viewer’s connected apps', () => {
  it('sends a read with the page’s credential, after consent to that app, without a click', async () => {
    const { bridge, sent, consent } = setup();
    const answer = await bridge.handle(
      appCall('stripe', 'list_customers'),
      false
    );

    expect(consent).toHaveBeenCalledWith('stripe');
    expect(sent).toHaveLength(1);
    expect(sent[0]?.url).toBe(
      'https://gateway.test/harness/connected-apps/stripe/calls'
    );
    expect(new Headers(sent[0]?.init.headers).get('authorization')).toBe(
      'Bearer credential-1'
    );
    expect(answer).toMatchObject({ status: 200 });
  });

  it('refuses an app the version does not name, before anything is sent', async () => {
    const { bridge, sent, consent } = setup();
    const answer = await bridge.handle(appCall('linear', 'list_issues'), true);

    expect(refusal(answer)).toMatchObject({ code: 'app_not_declared' });
    expect(consent).not.toHaveBeenCalled();
    expect(sent).toHaveLength(0);
  });

  it('asks the person to connect an app they have not, then sends the call once more', async () => {
    const { bridge, respond, sent, deps } = setup();
    respond.mockResolvedValueOnce(
      json(409, { code: 'app_not_connected', message: 'connect it' })
    );

    const answer = await bridge.handle(
      appCall('stripe', 'list_customers'),
      false
    );

    expect(deps.connectApp).toHaveBeenCalledWith('stripe');
    expect(sent).toHaveLength(2);
    expect(answer).toMatchObject({ status: 200 });
  });

  it('answers app_not_connected when the person does not connect it', async () => {
    const connectApp = vi.fn(async () => false);
    const { bridge, respond, sent } = setup({ connectApp });
    respond.mockResolvedValueOnce(
      json(409, { code: 'app_not_connected', message: 'connect it' })
    );

    const answer = await bridge.handle(
      appCall('stripe', 'list_customers'),
      false
    );

    expect(refusal(answer)).toMatchObject({ code: 'app_not_connected' });
    expect(sent).toHaveLength(1);
  });

  it('makes a write only as the person, after a click and their confirmation of exactly what the page sent', async () => {
    const { bridge, respond, deps } = setup();
    respond.mockResolvedValueOnce(
      json(403, { code: 'confirmation_required', message: 'confirm it' })
    );
    respond.mockResolvedValueOnce(
      json(200, [
        { name: 'create_subscription', description: 'Start a subscription' },
      ])
    );

    const answer = await bridge.handle(
      appCall('stripe', 'create_subscription', { customer: 'cus_1' }),
      true
    );

    expect(deps.confirmAppWrite).toHaveBeenCalledWith({
      app: 'stripe',
      tool: 'create_subscription',
      arguments: { customer: 'cus_1' },
      description: 'Start a subscription',
    });
    expect(deps.writeAsPerson).toHaveBeenCalledWith({
      app: 'stripe',
      tool: 'create_subscription',
      arguments: { customer: 'cus_1' },
      description: 'Start a subscription',
    });
    expect(answer).toMatchObject({ status: 200 });
    expect(answerJson(answer)).toEqual({ isError: false, content: [] });
  });

  it('never shows or makes a write the person did not start with a click', async () => {
    const { bridge, respond, deps } = setup();
    respond.mockResolvedValueOnce(
      json(403, { code: 'confirmation_required', message: 'confirm it' })
    );

    const answer = await bridge.handle(
      appCall('stripe', 'create_subscription'),
      false
    );

    expect(refusal(answer)).toMatchObject({ code: 'gesture_required' });
    expect(deps.confirmAppWrite).not.toHaveBeenCalled();
    expect(deps.writeAsPerson).not.toHaveBeenCalled();
  });

  it('answers cancelled and writes nothing when the person cancels', async () => {
    const confirmAppWrite = vi.fn(async () => false);
    const { bridge, respond, deps } = setup({ confirmAppWrite });
    respond.mockResolvedValueOnce(
      json(403, { code: 'confirmation_required', message: 'confirm it' })
    );

    const answer = await bridge.handle(
      appCall('stripe', 'create_subscription'),
      true
    );

    expect(refusal(answer)).toMatchObject({ code: 'cancelled' });
    expect(deps.writeAsPerson).not.toHaveBeenCalled();
  });

  it('lists only the apps the version names from everything the person connected', async () => {
    const { bridge, respond } = setup();
    respond.mockResolvedValueOnce(
      json(200, [
        { kind: 'app', key: 'stripe', name: 'Stripe' },
        { kind: 'app', key: 'gmail', name: 'Gmail' },
      ])
    );

    const answer = await bridge.handle(
      {
        type: 'macro:request',
        id: 9,
        method: 'GET',
        url: 'https://agent-harness.sdk.invalid/connected-apps',
        headers: [],
        body: null,
      },
      false
    );

    expect(answerJson(answer)).toEqual([
      { kind: 'app', key: 'stripe', name: 'Stripe' },
    ]);
  });

  it('asks to connect a named app only from a click', async () => {
    const { bridge, deps } = setup();
    const ask = (app: string, gesture: boolean) =>
      bridge.handle({ type: 'macro:connectApp', id: 3, app }, gesture);

    expect(await ask('stripe', false)).toMatchObject({
      refusal: { code: 'gesture_required' },
    });
    expect(await ask('linear', true)).toMatchObject({
      refusal: { code: 'app_not_declared' },
    });
    expect(await ask('stripe', true)).toMatchObject({ done: true });
    expect(deps.connectApp).toHaveBeenCalledOnce();
  });
});
