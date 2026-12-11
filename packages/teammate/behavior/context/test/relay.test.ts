import { describe, expect, test } from 'bun:test';
import {
  accountManagerGrantHeader,
  constantTimeEqual,
  relayHandler,
  relayRefusalHeader,
  type SocketTarget,
  socketTarget,
  startRelay,
} from '../relay.ts';

const capability = 'capability-token';
const apiKey = 'mak_real_key';

/** A Macro that records what reached it. */
const upstream = () => {
  const seen: Request[] = [];
  return {
    seen,
    fetch: async (request: Request): Promise<Response> => {
      seen.push(request);
      return Response.json({ ok: true, url: request.url }, { status: 201 });
    },
  };
};

const handler = (fetch: (request: Request) => Promise<Response>) =>
  relayHandler({
    gate: async () => undefined,
    targets: {
      storage: 'https://macro.example/dss',
      auth: 'https://auth.example',
    },
    capability,
    apiKey,
    fetch,
    equal: constantTimeEqual,
  });

describe('relayHandler: the gate', () => {
  test('every forwarded request passes the gate, which may answer instead', async () => {
    const macro = upstream();
    const seen: string[][] = [];
    const relay = relayHandler({
      targets: { 'agent-harness': 'https://harness.example' },
      capability,
      apiKey,
      fetch: macro.fetch,
      equal: constantTimeEqual,
      gate: async (request, path) => {
        seen.push([...path]);
        return request.method === 'POST'
          ? new Response('no', { status: 403 })
          : undefined;
      },
    });
    const headers = { 'x-macro-user-api-key': capability };
    expect(
      (
        await relay(
          new Request('http://127.0.0.1:1/agent-harness//teammates/me', {
            headers,
          })
        )
      ).status
    ).toBe(201);
    // The routes this process serves itself pass it too.
    expect(
      (
        await relay(
          new Request('http://127.0.0.1:1/local/served/x/calls', {
            method: 'POST',
            headers,
            body: '{}',
          })
        )
      ).status
    ).toBe(403);
    expect(
      (
        await relay(
          new Request('http://127.0.0.1:1/agent-harness/x/calls', {
            method: 'POST',
            headers,
            body: '{}',
          })
        )
      ).status
    ).toBe(403);
    expect(seen).toEqual([
      ['agent-harness', 'teammates', 'me'],
      ['local', 'served', 'x', 'calls'],
      ['agent-harness', 'x', 'calls'],
    ]);
    expect(macro.seen).toHaveLength(1);
  });

  test("the relay's own refusals say they are its own", async () => {
    const response = await handler(upstream().fetch)(
      new Request('http://127.0.0.1:1/storage/x')
    );
    expect(response.status).toBe(401);
    expect(response.headers.get(relayRefusalHeader)).toBe('1');
  });

  test("drops a script's account-manager grant header, so it acts only as the agent", async () => {
    const macro = upstream();
    const response = await handler(macro.fetch)(
      new Request('http://127.0.0.1:1/storage/documents', {
        headers: {
          'x-macro-user-api-key': capability,
          [accountManagerGrantHeader]: 'grant-of-someone-else',
        },
      })
    );
    expect(response.status).toBe(201);
    expect(macro.seen).toHaveLength(1);
    expect(macro.seen[0]?.headers.get(accountManagerGrantHeader)).toBeNull();
    expect(macro.seen[0]?.headers.get('x-macro-user-api-key')).toBe(apiKey);
  });

  test('refuses direct account-manager token claims from scripts', async () => {
    const macro = upstream();
    const relay = handler(macro.fetch);
    const response = await relay(
      new Request('http://127.0.0.1:1/storage/account-managers/grant-1/token', {
        method: 'POST',
        headers: { 'x-macro-user-api-key': capability },
      })
    );
    expect(response.status).toBe(403);
    expect(response.headers.get(relayRefusalHeader)).toBe('1');
    expect(macro.seen).toHaveLength(0);
  });
});

describe('relayHandler: Anthropic', () => {
  const anthropicHandler = (fetch: (request: Request) => Promise<Response>) =>
    relayHandler({
      gate: async () => undefined,
      targets: { storage: 'https://macro.example/dss' },
      capability,
      apiKey,
      fetch,
      equal: constantTimeEqual,
      anthropic: {
        url: 'https://egress.example/brain/anthropic',
        token: apiKey,
      },
    });

  test('Claude presents the capability as its bearer token, and the gateway gets the real one', async () => {
    const macro = upstream();
    const response = await anthropicHandler(macro.fetch)(
      new Request('http://127.0.0.1:1/anthropic/v1/messages?beta=true', {
        method: 'POST',
        headers: {
          authorization: `Bearer ${capability}`,
          'x-api-key': 'ignored',
          'anthropic-version': '2023-06-01',
        },
        body: '{}',
      })
    );
    expect(response.status).toBe(201);
    const [sent] = macro.seen;
    expect(sent?.url).toBe(
      'https://egress.example/brain/anthropic/v1/messages?beta=true'
    );
    expect(sent?.headers.get('authorization')).toBe(`Bearer ${apiKey}`);
    expect(sent?.headers.get('x-api-key')).toBeNull();
    expect(sent?.headers.get('anthropic-version')).toBe('2023-06-01');
  });

  test('a wrong bearer, or no Anthropic gateway, is refused', async () => {
    const macro = upstream();
    const wrong = await anthropicHandler(macro.fetch)(
      new Request('http://127.0.0.1:1/anthropic/v1/messages', {
        method: 'POST',
        headers: { authorization: 'Bearer nope' },
      })
    );
    expect(wrong.status).toBe(401);
    const none = await handler(macro.fetch)(
      new Request('http://127.0.0.1:1/anthropic/v1/messages', {
        method: 'POST',
        headers: { authorization: `Bearer ${capability}` },
      })
    );
    expect(none.status).toBe(404);
    expect(macro.seen).toEqual([]);
  });
});

describe('relayHandler: brain routes', () => {
  const brainHandler = (fetch: (request: Request) => Promise<Response>) =>
    relayHandler({
      gate: async () => undefined,
      targets: { storage: 'https://macro.example/dss' },
      capability,
      apiKey,
      fetch,
      equal: constantTimeEqual,
      brain: 'https://egress.example/brain/',
    });

  test("OpenCode's and the solver's calls go on with the agent's key, nothing of the caller's auth", async () => {
    const macro = upstream();
    const relay = brainHandler(macro.fetch);
    const chat = await relay(
      new Request('http://127.0.0.1:1/brain/fireworks/v1/chat/completions', {
        method: 'POST',
        headers: {
          authorization: `Bearer ${capability}`,
          'x-api-key': 'ignored',
          'x-macro-user-api-key': 'ignored',
          'content-type': 'application/json',
        },
        body: '{"model":"accounts/fireworks/models/kimi-k3"}',
      })
    );
    const run = await relay(
      new Request('http://127.0.0.1:1/brain/captcha/runs', {
        method: 'POST',
        headers: { authorization: `Bearer ${capability}` },
        body: '{}',
      })
    );
    const solve = await relay(
      new Request('http://127.0.0.1:1/brain/captcha/solve', {
        method: 'POST',
        headers: {
          authorization: `Bearer ${capability}`,
          'x-macro-solver-run': 'run-1',
        },
        body: '{}',
      })
    );
    expect([chat.status, run.status, solve.status]).toEqual([201, 201, 201]);
    const [sentChat, sentRun, sentSolve] = macro.seen;
    expect(sentRun?.url).toBe('https://egress.example/brain/captcha/runs');
    const end = await relay(
      new Request(
        'http://127.0.0.1:1/brain/captcha/runs/01a1fa00-0000-7000-8000-00000000c0de/end',
        {
          method: 'POST',
          headers: { authorization: `Bearer ${capability}` },
          body: '{}',
        }
      )
    );
    expect(end.status).toBe(201);
    expect(macro.seen.at(-1)?.url).toBe(
      'https://egress.example/brain/captcha/runs/01a1fa00-0000-7000-8000-00000000c0de/end'
    );
    expect(sentSolve?.headers.get('x-macro-solver-run')).toBe('run-1');
    expect(sentChat?.url).toBe(
      'https://egress.example/brain/fireworks/v1/chat/completions'
    );
    expect(sentChat?.headers.get('authorization')).toBe(`Bearer ${apiKey}`);
    expect(sentChat?.headers.get('x-api-key')).toBeNull();
    expect(sentChat?.headers.get('x-macro-user-api-key')).toBeNull();
    expect(await sentChat?.text()).toBe(
      '{"model":"accounts/fireworks/models/kimi-k3"}'
    );
    expect(sentSolve?.url).toBe('https://egress.example/brain/captcha/solve');
  });

  test("the brain's OpenAI and Gemini calls go on with the agent's key and its main-loop mark", async () => {
    const macro = upstream();
    const relay = brainHandler(macro.fetch);
    const openai = await relay(
      new Request('http://127.0.0.1:1/brain/openai/v1/responses', {
        method: 'POST',
        headers: {
          authorization: `Bearer ${capability}`,
          'x-macro-agent-loop': 'main',
          'x-macro-invocation': '01a1fa00-0000-7000-8000-00000000c0de',
          traceparent:
            '00-0af7651916cd43dd8448eb211c80319c-b7ad6b7169203331-01',
          'content-type': 'application/json',
        },
        body: '{"model":"gpt-6.2-sol"}',
      })
    );
    const gemini = await relay(
      new Request(
        'http://127.0.0.1:1/brain/google/v1beta/models/gemini-4-neon:streamGenerateContent?alt=sse',
        {
          method: 'POST',
          headers: {
            'x-goog-api-key': capability,
            'x-macro-agent-loop': 'main',
          },
          body: '{"contents":[]}',
        }
      )
    );
    expect([openai.status, gemini.status]).toEqual([201, 201]);
    const [sentOpenai, sentGemini] = macro.seen;
    expect(sentOpenai?.url).toBe(
      'https://egress.example/brain/openai/v1/responses'
    );
    expect(sentOpenai?.headers.get('authorization')).toBe(`Bearer ${apiKey}`);
    expect(sentOpenai?.headers.get('x-macro-agent-loop')).toBe('main');
    expect(sentOpenai?.headers.get('x-macro-invocation')).toBe(
      '01a1fa00-0000-7000-8000-00000000c0de'
    );
    expect(sentOpenai?.headers.get('traceparent')).toBe(
      '00-0af7651916cd43dd8448eb211c80319c-b7ad6b7169203331-01'
    );
    expect(await sentOpenai?.text()).toBe('{"model":"gpt-6.2-sol"}');
    expect(sentGemini?.url).toBe(
      'https://egress.example/brain/google/v1beta/models/gemini-4-neon:streamGenerateContent?alt=sse'
    );
    expect(sentGemini?.headers.get('authorization')).toBe(`Bearer ${apiKey}`);
    expect(sentGemini?.headers.get('x-goog-api-key')).toBeNull();
  });

  test('a brain call keeps no query but Gemini’s alt=sse, and never a key in the URL', async () => {
    const macro = upstream();
    const relay = brainHandler(macro.fetch);
    const statuses = await Promise.all(
      [
        'http://127.0.0.1:1/brain/google/v1beta/models/gemini-4-neon:streamGenerateContent?alt=sse&key=leaked',
        'http://127.0.0.1:1/brain/google/v1beta/models/gemini-4-neon:generateContent?key=leaked',
        'http://127.0.0.1:1/brain/openai/v1/responses?alt=sse',
        'http://127.0.0.1:1/brain/google/v1beta/models/gemini-4-neon:countTokens',
        'http://127.0.0.1:1/brain/google/v1beta/cachedContents',
      ].map(async (url) => {
        const response = await relay(
          new Request(url, {
            method: 'POST',
            headers: { authorization: `Bearer ${capability}` },
            body: '{}',
          })
        );
        return response.status;
      })
    );
    expect(statuses).toEqual([400, 400, 400, 404, 404]);
    expect(macro.seen).toEqual([]);
  });

  test('only the brain routes, only POST, only with the capability', async () => {
    const macro = upstream();
    const relay = brainHandler(macro.fetch);
    const other = await relay(
      new Request('http://127.0.0.1:1/brain/anthropic/v1/messages', {
        method: 'POST',
        headers: { authorization: `Bearer ${capability}` },
      })
    );
    const otherEnd = await relay(
      new Request('http://127.0.0.1:1/brain/captcha/runs/not-a-run/end', {
        method: 'POST',
        headers: { authorization: `Bearer ${capability}` },
      })
    );
    expect(otherEnd.status).toBe(404);
    const climbing = await relay(
      new Request('http://127.0.0.1:1/brain/captcha/solve/%2e%2e', {
        method: 'POST',
        headers: { authorization: `Bearer ${capability}` },
      })
    );
    const get = await relay(
      new Request('http://127.0.0.1:1/brain/captcha/solve', {
        headers: { authorization: `Bearer ${capability}` },
      })
    );
    const wrong = await relay(
      new Request('http://127.0.0.1:1/brain/captcha/solve', {
        method: 'POST',
        headers: { authorization: 'Bearer nope' },
      })
    );
    const none = await handler(macro.fetch)(
      new Request('http://127.0.0.1:1/brain/captcha/solve', {
        method: 'POST',
        headers: { authorization: `Bearer ${capability}` },
      })
    );
    expect([
      other.status,
      climbing.status,
      get.status,
      wrong.status,
      none.status,
    ]).toEqual([404, 404, 405, 401, 404]);
    expect(macro.seen).toEqual([]);
  });
});

describe('relayHandler', () => {
  test('forwards a call to the real host with the real key, and nothing of the caller’s auth', async () => {
    const macro = upstream();
    const response = await handler(macro.fetch)(
      new Request('http://127.0.0.1:9/storage/documents/1?x=2', {
        method: 'POST',
        headers: {
          'x-macro-user-api-key': capability,
          authorization: 'Bearer forged',
          cookie: 'session=forged',
          'x-macro-bot-token': 'mbot_forged',
          'content-type': 'application/json',
        },
        body: JSON.stringify({ title: 'a' }),
      })
    );
    expect(response.status).toBe(201);
    const [forwarded] = macro.seen;
    expect(forwarded?.url).toBe('https://macro.example/dss/documents/1?x=2');
    expect(forwarded?.method).toBe('POST');
    expect(forwarded?.headers.get('x-macro-user-api-key')).toBe(apiKey);
    expect(forwarded?.headers.get('authorization')).toBeNull();
    expect(forwarded?.headers.get('cookie')).toBeNull();
    expect(forwarded?.headers.get('x-macro-bot-token')).toBeNull();
    expect(forwarded?.headers.get('content-type')).toBe('application/json');
    expect(await forwarded?.text()).toBe('{"title":"a"}');
  });

  test("drops a script's credential delivery header, so the vault never hands it a value", async () => {
    const macro = upstream();
    await handler(macro.fetch)(
      new Request(
        'http://127.0.0.1:9/storage/passwords/agent/teams/t/items/i/credential',
        {
          method: 'POST',
          headers: {
            'x-macro-user-api-key': capability,
            'X-Macro-Credential-Delivery': '1',
            'x-macro-passwords': '1',
          },
          body: '{}',
        }
      )
    );
    const [forwarded] = macro.seen;
    expect(forwarded?.headers.get('x-macro-credential-delivery')).toBeNull();
    expect(forwarded?.headers.get('x-macro-passwords')).toBe('1');
    expect(forwarded?.headers.get('x-macro-user-api-key')).toBe(apiKey);
  });

  test('refuses a wrong or missing capability, and forwards nothing', async () => {
    const macro = upstream();
    for (const headers of [
      new Headers({ 'x-macro-user-api-key': 'guess' }),
      new Headers(),
    ]) {
      const response = await handler(macro.fetch)(
        new Request('http://127.0.0.1:9/auth/user/me', { headers })
      );
      expect(response.status).toBe(401);
    }
    expect(macro.seen).toEqual([]);
  });

  test('refuses a websocket upgrade', async () => {
    const macro = upstream();
    const response = await handler(macro.fetch)(
      new Request('http://127.0.0.1:9/storage/socket', {
        headers: {
          'x-macro-user-api-key': capability,
          connection: 'Upgrade',
          upgrade: 'websocket',
        },
      })
    );
    expect(response.status).toBe(403);
    expect(macro.seen).toEqual([]);
  });

  test('refuses a service it has no address for, or a path out of its service', async () => {
    const macro = upstream();
    for (const path of [
      '/email/threads',
      '/',
      '/storage/%2e%2e/admin',
      '/storage/..%2fadmin',
    ]) {
      const response = await handler(macro.fetch)(
        new Request(`http://127.0.0.1:9${path}`, {
          headers: { 'x-macro-user-api-key': capability },
        })
      );
      expect(response.status).toBe(404);
    }
    expect(macro.seen).toEqual([]);
  });

  test('answers 502, saying only which service, when Macro is unreachable', async () => {
    const response = await handler(async () => {
      throw new Error(`connect failed with ${apiKey}`);
    })(
      new Request('http://127.0.0.1:9/auth/user/me', {
        headers: { 'x-macro-user-api-key': capability },
      })
    );
    expect(response.status).toBe(502);
    expect(await response.text()).not.toContain(apiKey);
  });
});

describe('relayHandler: local routes', () => {
  const served: Request[] = [];
  const local = (name: string) =>
    name === 'browser'
      ? async (request: Request) => {
          served.push(request);
          return Response.json({ ok: true });
        }
      : undefined;
  const macro = upstream();
  const relay = relayHandler({
    gate: async () => undefined,
    targets: { storage: 'https://macro.example/dss' },
    capability,
    apiKey,
    fetch: macro.fetch,
    equal: constantTimeEqual,
    local,
  });
  const ask = (path: string, key?: string) =>
    relay(
      new Request(`http://127.0.0.1:4100/${path}`, {
        method: 'POST',
        headers: key === undefined ? {} : { 'x-macro-user-api-key': key },
        body: '{}',
      })
    );

  test("a script's step reaches the route this process serves, and nothing goes upstream", async () => {
    const response = await ask('local/browser/step', capability);
    expect(response.status).toBe(200);
    expect(served.map((request) => new URL(request.url).pathname)).toEqual([
      '/local/browser/step',
    ]);
    expect(macro.seen).toEqual([]);
  });

  test('a local route takes the capability like any other, and an unknown one is not found', async () => {
    const before = served.length;
    expect((await ask('local/browser/step')).status).toBe(401);
    expect((await ask('local/browser/step', 'guess')).status).toBe(401);
    expect((await ask('local/nothing/step', capability)).status).toBe(404);
    expect(served.length).toBe(before);
    expect(macro.seen).toEqual([]);
  });
});

describe('startRelay', () => {
  test('listens on loopback with a fresh capability each time', async () => {
    const macro = Bun.serve({
      hostname: '127.0.0.1',
      port: 0,
      fetch: (request) =>
        Response.json({ key: request.headers.get('x-macro-user-api-key') }),
    });
    const first = startRelay({
      gate: async () => undefined,
      targets: { auth: macro.url.href },
      speech: 'https://egress.example/brain/inference',
      apiKey,
    });
    const second = startRelay({
      gate: async () => undefined,
      targets: {},
      speech: 'https://egress.example/brain/inference',
      apiKey,
    });
    try {
      expect(new URL(first.url).hostname).toBe('127.0.0.1');
      expect(first.token).not.toBe(second.token);
      expect(first.token.length).toBeGreaterThanOrEqual(32);
      const response = await fetch(`${first.url}/auth/user/me`, {
        headers: { 'x-macro-user-api-key': first.token },
      });
      expect(await response.json()).toEqual({ key: apiKey });
    } finally {
      first.stop();
      second.stop();
      macro.stop(true);
    }
  });

  test('passes a compressed answer through as it came, so the caller can decode it', async () => {
    const body = JSON.stringify({
      token: 'livekit-token',
      url: 'wss://rtc.example',
    });
    const macro = Bun.serve({
      hostname: '127.0.0.1',
      port: 0,
      fetch: () =>
        new Response(Bun.gzipSync(body), {
          headers: {
            'content-type': 'application/json',
            'content-encoding': 'gzip',
          },
        }),
    });
    const relay = startRelay({
      gate: async () => undefined,
      targets: { storage: macro.url.href },
      speech: 'https://egress.example/brain/inference',
      apiKey,
    });
    try {
      const response = await fetch(`${relay.url}/storage/call/record/c/join`, {
        method: 'POST',
        headers: { 'x-macro-user-api-key': relay.token },
      });
      expect(response.status).toBe(200);
      expect(await response.json()).toEqual(JSON.parse(body));
    } finally {
      relay.stop();
      macro.stop(true);
    }
  });
});

const upgrade = (path: string, headers: Record<string, string> = {}) =>
  new Request(`http://127.0.0.1:9${path}`, {
    headers: { connection: 'Upgrade', upgrade: 'websocket', ...headers },
  });

const target = socketTarget({
  speech: 'https://gateway.example/agent-harness-egress/brain/inference/',
  capability,
  apiKey,
  equal: constantTimeEqual,
});

const relayed = (result: SocketTarget | Response): SocketTarget => {
  if (result instanceof Response) throw new Error(`refused ${result.status}`);
  return result;
};

describe('socketTarget', () => {
  test('opens speech sockets with the agent key as a bearer token, its own model and the trace context only', () => {
    for (const [path, model] of [
      ['stt', 'deepgram%2Fnova-3'],
      ['tts', 'deepgram%2Faura-2'],
    ] as const) {
      const found = relayed(
        target(
          upgrade(`/speech/${path}?model=evil&x=1`, {
            'x-macro-user-api-key': capability,
            authorization: 'Bearer forged',
            cookie: 'session=forged',
            'x-macro-bot-token': 'mbot_forged',
            traceparent:
              '00-0af7651916cd43dd8448eb211c80319c-b7ad6b7169203331-01',
          })
        )
      );
      expect(found.url).toBe(
        `wss://gateway.example/agent-harness-egress/brain/inference/${path}?model=${model}`
      );
      expect(found.headers).toEqual({
        authorization: `Bearer ${apiKey}`,
        traceparent: '00-0af7651916cd43dd8448eb211c80319c-b7ad6b7169203331-01',
      });
    }
  });

  test('refuses a wrong or missing capability before anything else', () => {
    const given: Record<string, string>[] = [
      { 'x-macro-user-api-key': 'guess' },
      {},
    ];
    for (const headers of given) {
      const refused = target(upgrade('/storage/socket', headers));
      expect(refused instanceof Response && refused.status).toBe(401);
    }
  });

  test('refuses every other path and service, and any method but GET', () => {
    const headers = { 'x-macro-user-api-key': capability };
    for (const path of [
      '/speech',
      '/speech/stt/',
      '/speech/%73tt',
      '/agent-harness/brain/inference/stt',
      '/agent-harness/agent-session/socket',
      '/storage/speech/stt',
      '/connection/socket',
      '/',
    ]) {
      const refused = target(upgrade(path, headers));
      expect(refused instanceof Response && refused.status).toBe(403);
    }
    const posted = target(
      new Request('http://127.0.0.1:9/speech/stt', {
        method: 'POST',
        headers: { ...headers, connection: 'Upgrade', upgrade: 'websocket' },
      })
    );
    expect(posted instanceof Response && posted.status).toBe(405);
  });
});

describe('startRelay sockets', () => {
  test('carries a speech socket both ways with the key added upstream, never sent to the child', async () => {
    const seen: { authorization: string | null; url: string }[] = [];
    const harness = Bun.serve({
      hostname: '127.0.0.1',
      port: 0,
      fetch: (request, server) => {
        seen.push({
          authorization: request.headers.get('authorization'),
          url: request.url,
        });
        return server.upgrade(request, { data: undefined })
          ? undefined
          : new Response('no', { status: 400 });
      },
      websocket: {
        message: (socket, message) => {
          socket.send(`echo:${String(message)}`);
        },
      },
    });
    const relay = startRelay({
      gate: async () => undefined,
      targets: {},
      speech: `${harness.url.href}brain/inference`,
      apiKey,
    });
    try {
      const socket = new WebSocket(
        `${relay.url.replace('http', 'ws')}/speech/stt`,
        { headers: { 'x-macro-user-api-key': relay.token } }
      );
      const answers: string[] = [];
      socket.addEventListener('message', ({ data }) =>
        answers.push(String(data))
      );
      // Sent before upstream is open: held, then delivered in order.
      socket.addEventListener('open', () => {
        socket.send('one');
        socket.send('two');
      });
      const closed = new Promise<number>((resolve) =>
        socket.addEventListener('close', ({ code }) => resolve(code))
      );
      const deadline = Date.now() + 5000;
      while (answers.length < 2 && Date.now() < deadline) await Bun.sleep(10);
      expect(answers).toEqual(['echo:one', 'echo:two']);
      expect(answers.join()).not.toContain(apiKey);
      expect(seen).toEqual([
        {
          authorization: `Bearer ${apiKey}`,
          url: `${harness.url.href}brain/inference/stt?model=deepgram%2Fnova-3`,
        },
      ]);
      // Upstream going away closes the child's side.
      harness.stop(true);
      expect(await closed).toBeGreaterThan(0);
    } finally {
      relay.stop();
      harness.stop(true);
    }
  });

  test('a speech socket upstream refuses closes the child as a failure, not a normal close', async () => {
    const harness = Bun.serve({
      hostname: '127.0.0.1',
      port: 0,
      fetch: () => new Response('forbidden', { status: 403 }),
    });
    const relay = startRelay({
      gate: async () => undefined,
      targets: {},
      speech: `${harness.url.href}brain/inference`,
      apiKey,
    });
    try {
      const socket = new WebSocket(
        `${relay.url.replace('http', 'ws')}/speech/tts`,
        { headers: { 'x-macro-user-api-key': relay.token } }
      );
      const closed = await new Promise<{ code: number; reason: string }>(
        (resolve) =>
          socket.addEventListener('close', ({ code, reason }) =>
            resolve({ code, reason })
          )
      );
      expect(closed).toEqual({ code: 1011, reason: 'speech upstream failed' });
    } finally {
      relay.stop();
      harness.stop(true);
    }
  });

  test("passes upstream's own close code and reason on to the child", async () => {
    const harness = Bun.serve({
      hostname: '127.0.0.1',
      port: 0,
      fetch: (request, server) =>
        server.upgrade(request, { data: undefined })
          ? undefined
          : new Response('no', { status: 400 }),
      websocket: {
        open: (socket) => socket.close(4008, 'session too long'),
        message: () => {},
      },
    });
    const relay = startRelay({
      gate: async () => undefined,
      targets: {},
      speech: `${harness.url.href}brain/inference`,
      apiKey,
    });
    try {
      const socket = new WebSocket(
        `${relay.url.replace('http', 'ws')}/speech/stt`,
        { headers: { 'x-macro-user-api-key': relay.token } }
      );
      const closed = await new Promise<{ code: number; reason: string }>(
        (resolve) =>
          socket.addEventListener('close', ({ code, reason }) =>
            resolve({ code, reason })
          )
      );
      expect(closed).toEqual({ code: 4008, reason: 'session too long' });
    } finally {
      relay.stop();
      harness.stop(true);
    }
  });

  test('refuses a socket to any other path, with nothing opened upstream', async () => {
    const seen: string[] = [];
    const harness = Bun.serve({
      hostname: '127.0.0.1',
      port: 0,
      fetch: (request) => {
        seen.push(request.url);
        return new Response('no', { status: 400 });
      },
    });
    const relay = startRelay({
      gate: async () => undefined,
      targets: {},
      speech: `${harness.url.href}brain/inference`,
      apiKey,
    });
    try {
      const response = await fetch(`${relay.url}/agent-harness/socket`, {
        headers: {
          'x-macro-user-api-key': relay.token,
          connection: 'Upgrade',
          upgrade: 'websocket',
          'sec-websocket-key': 'dGhlIHNhbXBsZSBub25jZQ==',
          'sec-websocket-version': '13',
        },
      });
      expect(response.status).toBe(403);
      expect(seen).toEqual([]);
    } finally {
      relay.stop();
      harness.stop(true);
    }
  });
});
