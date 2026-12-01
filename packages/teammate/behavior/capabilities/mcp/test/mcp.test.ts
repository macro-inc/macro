import { expect, test } from 'bun:test';
import { invoke } from '../../../../test/invoke.ts';
import type { TraceSpan } from '../../../agent/claude.ts';
import { guards } from '../../../agent/guards/index.ts';
import { fixedClock, join, memoryDisk } from '../../../context/test/fakes.ts';
import { defaultMcpCaps, limits, type McpCaps } from '../config.ts';
import { harness, keyHeader } from '../harness.ts';
import {
  call,
  type McpContext,
  mcpModule,
  search,
  servers,
  tools,
} from '../index.ts';
import { fileCallLedger } from '../ledger.ts';

const relayOrigin = 'http://127.0.0.1:4000';
const origin = `${relayOrigin}/agent-harness`;
const relayToken = 'relay-capability';
const traceparent = '00-0af7651916cd43dd8448eb211c80319c-b7ad6b7169203331-01';
const gmail = { kind: 'app', key: 'gmail', name: 'Gmail' } as const;
const linear = { kind: 'app', key: 'linear', name: 'Linear' } as const;

type Answer = {
  readonly status: number;
  readonly body?: unknown;
  readonly headers?: Readonly<Record<string, string>>;
};

type Span = {
  readonly name: string;
  readonly attributes: Map<string, string | number | boolean>;
  failed?: string;
};

/**
 * A fake harness behind a fake fetch: `answers` says what each request gets
 * (by method and path), every request is recorded, and the deadline is a
 * controller the test aborts.
 */
const rig = ({
  answers = () => ({ status: 200, body: [] }),
  caps = defaultMcpCaps,
  wake = 'wake-1',
  answerBytes = limits.answerBytes,
  resultBytes = limits.resultBytes,
}: {
  readonly answers?: (request: Request) => Answer | 'hang' | 'throw';
  readonly caps?: McpCaps;
  readonly wake?: string;
  readonly answerBytes?: number;
  readonly resultBytes?: number;
} = {}) => {
  const requests: { request: Request; body: string }[] = [];
  const spans: Span[] = [];
  const deadlines: { ms: number; controller: AbortController }[] = [];
  const disk = memoryDisk();
  const clock = fixedClock('2026-12-01T15:00:00Z');
  const context: McpContext = {
    mcp: {
      harness: harness({
        endpoint: async (target) => ({
          origin: target === 'relay' ? relayOrigin : origin,
          key: relayToken,
        }),
        answerBytes,
        deadline: (ms) => {
          const controller = new AbortController();
          deadlines.push({ ms, controller });
          return controller.signal;
        },
        fetch: async (request) => {
          requests.push({ request, body: await request.clone().text() });
          const answer = answers(request);
          if (answer === 'throw') throw new Error('connection refused');
          if (answer === 'hang')
            return new Promise((_, reject) =>
              request.signal.addEventListener('abort', () =>
                reject(new DOMException('aborted', 'AbortError'))
              )
            );
          return new Response(
            answer.body === undefined ? '' : JSON.stringify(answer.body),
            { status: answer.status, headers: answer.headers }
          );
        },
      }),
      ledger: fileCallLedger({ disk, join, directory: 'state/run/mcp/calls' }),
      guards,
      wake,
      clock,
      timeZone: 'Europe/Berlin',
      caps,
      limits: { ...limits, resultBytes },
      trace: async (name, run) => {
        const span: Span = { name, attributes: new Map() };
        spans.push(span);
        const traced: TraceSpan = {
          set: (key, value) => {
            span.attributes.set(key, value);
          },
          traceparent: () => traceparent,
          fail: (category) => {
            span.failed = category;
          },
        };
        return run(traced);
      },
      cwd: '/work/agent',
    },
  };
  return { context, requests, spans, deadlines, disk, clock };
};

const ok = (body: unknown): Answer => ({ status: 200, body });

test('servers lists what the owner connected, through the relay as the teammate', async () => {
  const { context, requests, spans } = rig({
    answers: () => ok([gmail, linear]),
  });
  expect(await servers(context)).toEqual({
    kind: 'ok',
    servers: [gmail, linear],
  });
  const request = requests.find(
    ({ request }) => request.url === `${origin}/teammates/me/connected-apps`
  )?.request;
  if (request === undefined) throw new Error('no listing of the apps');
  expect(request.method).toBe('GET');
  expect(request.headers.get(keyHeader)).toBe(relayToken);
  expect(request.headers.get('traceparent')).toBe(traceparent);
  expect(spans[0]?.name).toBe('agent.mcp.servers');
  expect(spans[0]?.attributes.get('mcp.outcome')).toBe('ok');
});

test('tools and search name the server by kind and key, and give tools a plain shape', async () => {
  const issue = {
    name: 'create_issue',
    description: null,
    inputSchema: { type: 'object' },
  };
  const { context, requests } = rig({
    answers: (request) =>
      new URL(request.url).pathname.endsWith('/tools') &&
      new URL(request.url).searchParams.has('query')
        ? ok({ matches: [{ app: linear, tool: issue }], unsearched: [gmail] })
        : ok([issue]),
  });
  expect(await tools(context, { server: linear })).toEqual({
    kind: 'ok',
    tools: [
      {
        name: 'create_issue',
        description: undefined,
        inputSchema: { type: 'object' },
      },
    ],
  });
  expect(requests[0]?.request.url).toBe(
    `${origin}/teammates/me/connected-apps/app/linear/tools`
  );
  expect(await search(context, { query: 'create issue' })).toEqual({
    kind: 'ok',
    matches: [
      {
        server: linear,
        tool: {
          name: 'create_issue',
          description: undefined,
          inputSchema: { type: 'object' },
        },
      },
    ],
    unsearched: [gmail],
  });
  expect(requests[1]?.request.url).toBe(
    `${origin}/teammates/me/connected-apps/tools?query=create+issue`
  );
});

test('every refusal is a value, by status', async () => {
  const cases: readonly [
    Answer | 'throw',
    Readonly<Record<string, unknown>>,
  ][] = [
    [{ status: 404 }, { kind: 'not_found' }],
    [
      { status: 429, headers: { 'retry-after': '7' } },
      { kind: 'rate_limited', retryAfterMs: 7000 },
    ],
    [{ status: 429 }, { kind: 'rate_limited', retryAfterMs: 1000 }],
    [{ status: 403 }, { kind: 'refused' }],
    [{ status: 400 }, { kind: 'refused' }],
    [{ status: 502 }, { kind: 'upstream_failed' }],
    ['throw', { kind: 'upstream_failed' }],
    // An answer that isn't the expected shape.
    [ok({ surprise: true }), { kind: 'upstream_failed' }],
  ];
  for (const [answer, expected] of cases) {
    const { context, spans } = rig({ answers: () => answer });
    const result = await call(context, {
      server: linear,
      tool: 'list_issues',
      arguments: {},
    });
    expect(result).toMatchObject(expected);
    expect(spans[0]?.failed).toBe(result.kind);
  }
});

test("a tool's own error stays an answer, with what it said", async () => {
  const connect = {
    isError: true,
    content: [{ type: 'text', text: 'Connect Linear in Connections first.' }],
  };
  const { context, requests } = rig({ answers: () => ok(connect) });
  expect(
    await call(context, {
      server: linear,
      tool: 'create_issue',
      arguments: { title: 'Fix the login page' },
    })
  ).toEqual({
    kind: 'ok',
    isError: true,
    content: connect.content,
    structuredContent: undefined,
    truncated: false,
  });
  expect(requests[0]?.request.method).toBe('POST');
  expect(requests[0]?.request.url).toBe(
    `${origin}/teammates/me/connected-apps/app/linear/calls`
  );
  expect(JSON.parse(requests[0]?.body ?? '')).toEqual({
    tool: 'create_issue',
    arguments: { title: 'Fix the login page' },
  });
});

test('a call passes the guards first: one they refuse is never sent or counted', async () => {
  const { context, requests, disk } = rig({
    answers: () => ok({ isError: false, content: [] }),
  });
  const result = await call(context, {
    server: gmail,
    tool: 'send_email',
    arguments: { to: 'someone@example.org' },
  });
  expect(result).toMatchObject({ kind: 'refused' });
  expect(result.kind === 'refused' && result.reason).toStartWith('no-email: ');
  expect(requests).toHaveLength(0);
  expect(disk.files.size).toBe(0);
});

test("a script answers early from the agent's ledger, and never writes it", async () => {
  const done = () => ok({ isError: false, content: [] });
  const ledgerFile = 'state/run/mcp/calls/2026-12-01.jsonl';
  const line = (wake: string) =>
    `${JSON.stringify({ at: '2026-12-01T14:00:00Z', wake })}\n`;
  const capped = rig({ answers: done, caps: { perWake: 2, perDay: 3 } });
  capped.disk.files.set(ledgerFile, line('wake-1') + line('wake-1'));
  const refused = await call(capped.context, {
    server: linear,
    tool: 'list_issues',
  });
  expect(refused.kind === 'refused' && refused.reason).toContain(
    'mcpCallsPerWake'
  );
  // Another wake has room in its own count, until the day's is spent.
  const other = {
    ...capped.context,
    mcp: { ...capped.context.mcp, wake: 'wake-2' },
  };
  expect(
    (await call(other, { server: linear, tool: 'list_issues' })).kind
  ).toBe('ok');
  expect(capped.disk.files.get(ledgerFile)).toBe(
    line('wake-1') + line('wake-1')
  );
  capped.disk.files.set(
    ledgerFile,
    line('wake-1') + line('wake-1') + line('wake-3')
  );
  const day = await call(other, { server: linear, tool: 'list_issues' });
  expect(day.kind === 'refused' && day.reason).toContain('mcpCallsPerDay');
  expect(capped.requests).toHaveLength(1);
});

test('a ledger that cannot be read is upstream_failed, not a throw', async () => {
  const { context, requests } = rig();
  const broken = {
    ...context,
    mcp: {
      ...context.mcp,
      ledger: {
        take: async () => undefined,
        count: async () => {
          throw new Error('disk gone');
        },
      },
    },
  };
  expect(await call(broken, { server: linear, tool: 'list_issues' })).toEqual({
    kind: 'upstream_failed',
    reason: "the call ledger couldn't be read",
  });
  expect(requests).toHaveLength(0);
});

test('a server is checked at run time: its kind, and a key that is one path segment', async () => {
  const { context, requests } = rig();
  for (const server of [
    { kind: 'other', key: 'x' },
    { kind: 'app', key: '..' },
    { kind: 'app', key: 'a/b' },
    { kind: 'app', key: '' },
  ]) {
    // A script can get around the types with JSON it parsed.
    const smuggled: { kind: 'app'; key: string } = JSON.parse(
      JSON.stringify(server)
    );
    expect(() => call(context, { server: smuggled, tool: 'x' })).toThrow();
  }
  expect(requests).toHaveLength(0);
});

test("the guards see a server's name, so a mail server added by URL is mail", async () => {
  const { context, requests } = rig();
  const result = await call(context, {
    server: { kind: 'custom', key: 'c-7f3a', name: 'Team Mail' },
    tool: 'send',
    arguments: {},
  });
  expect(result.kind === 'refused' && result.reason).toStartWith('no-email: ');
  expect(requests).toHaveLength(0);
});

test("the relay's own refusal is told apart from the harness's", async () => {
  const { context } = rig({
    answers: () => ({
      status: 403,
      body: { reason: 'no-email: not from here' },
      headers: { 'x-muppet-relay-refusal': '1' },
    }),
  });
  expect(await call(context, { server: linear, tool: 'x' })).toEqual({
    kind: 'refused',
    reason: 'no-email: not from here',
  });
  const harness = rig({ answers: () => ({ status: 403 }) });
  expect(await call(harness.context, { server: linear, tool: 'x' })).toEqual({
    kind: 'refused',
    reason: "Macro refused: this account can't use connected apps",
  });
});

test('an answer past the read limit is given up, not read', async () => {
  const { context } = rig({
    answerBytes: 100,
    answers: () =>
      ok({
        isError: false,
        content: [{ type: 'text', text: 'x'.repeat(500) }],
      }),
  });
  expect(await call(context, { server: linear, tool: 'x' })).toMatchObject({
    kind: 'upstream_failed',
  });
});
test('a result over the limit is cut, and says so', async () => {
  const big = 'x'.repeat(5000);
  const { context, spans } = rig({
    resultBytes: 1000,
    answers: () =>
      ok({
        isError: false,
        content: [
          { type: 'text', text: 'first' },
          { type: 'text', text: big },
          { type: 'text', text: 'never reached' },
        ],
        structuredContent: { rows: [big] },
      }),
  });
  const result = await call(context, { server: linear, tool: 'export' });
  if (result.kind !== 'ok') throw new Error(`expected ok, got ${result.kind}`);
  expect(result.truncated).toBe(true);
  expect(result.structuredContent).toBeUndefined();
  expect(result.content).toHaveLength(2);
  // The limit is on the whole payload handed back, its frame included.
  const whole = new TextEncoder().encode(JSON.stringify(result)).length;
  expect(whole).toBeLessThanOrEqual(1000);
  expect(whole).toBeGreaterThan(900);
  expect(spans[0]?.attributes.get('mcp.truncated')).toBe(true);
  expect(spans[0]?.attributes.get('mcp.result.bytes')).toBe(whole);
});

test('many small items stay under the limit with their separators counted', async () => {
  const items = Array.from({ length: 400 }, () => ({
    type: 'text',
    text: 'ab',
  }));
  const { context, spans } = rig({
    resultBytes: 2000,
    answers: () =>
      ok({ isError: true, content: items, structuredContent: { n: 1 } }),
  });
  const result = await call(context, { server: linear, tool: 'list' });
  if (result.kind !== 'ok') throw new Error(`expected ok, got ${result.kind}`);
  const whole = new TextEncoder().encode(JSON.stringify(result)).length;
  expect(result.truncated).toBe(true);
  expect(whole).toBeLessThanOrEqual(2000);
  expect(spans[0]?.attributes.get('mcp.result.bytes')).toBe(whole);
  // One more item would not have fitted.
  const more = { ...result, content: [...result.content, items[0]] };
  expect(new TextEncoder().encode(JSON.stringify(more)).length).toBeGreaterThan(
    2000
  );
});

test('a call that outlives its deadline is given up, as upstream_failed', async () => {
  const { context, deadlines } = rig({ answers: () => 'hang' });
  const pending = call(context, { server: linear, tool: 'slow' });
  // The request is in flight once the ledger has counted it.
  while (deadlines.length === 0) await Bun.sleep(0);
  expect(deadlines[0]?.ms).toBe(60_000);
  deadlines[0]?.controller.abort();
  expect(await pending).toEqual({
    kind: 'upstream_failed',
    reason: 'no answer in time',
  });
});

test('spans carry ids, sizes and outcomes, never arguments or results', async () => {
  const { context, spans } = rig({
    answers: () =>
      ok({
        isError: false,
        content: [{ type: 'text', text: 'secret result' }],
      }),
  });
  await call(context, {
    server: linear,
    tool: 'create_issue',
    arguments: { title: 'private title' },
  });
  const [span] = spans;
  expect(span?.name).toBe('agent.mcp.call');
  expect(Object.fromEntries(span?.attributes ?? [])).toMatchObject({
    'mcp.server.kind': 'app',
    'mcp.server.key': 'linear',
    'mcp.tool.name': 'create_issue',
    'mcp.outcome': 'ok',
    'mcp.truncated': false,
  });
  const recorded = JSON.stringify([...(span?.attributes ?? [])]);
  expect(recorded).not.toContain('private title');
  expect(recorded).not.toContain('secret result');
});

test('the command line refuses input the functions do not take', async () => {
  const { context } = rig();
  expect(
    (await invoke(mcpModule, 'call', context, { server: linear })).kind
  ).toBe('invalid');
  expect(
    (
      await invoke(mcpModule, 'tools', context, {
        server: { kind: 'other', key: 'x' },
      })
    ).kind
  ).toBe('invalid');
});

test('stdio servers the relay can reach are listed, and called through it in this wake', async () => {
  const { context, requests } = rig({
    answers: (request) => {
      const { pathname } = new URL(request.url);
      if (pathname.endsWith('/teammates/me/connected-apps'))
        return ok([linear]);
      if (pathname === '/local/mcp-stdio')
        return ok([{ name: 'sqlite', description: 'Query a database.' }]);
      if (pathname === '/local/mcp-stdio/files/calls')
        return { status: 403, body: { code: 'not_enabled' } };
      return ok({ isError: false, content: [] });
    },
  });
  expect(await servers(context)).toEqual({
    kind: 'ok',
    servers: [linear, { kind: 'stdio', key: 'sqlite', name: 'sqlite' }],
  });
  const sqlite = { kind: 'stdio', key: 'sqlite' } as const;
  expect(
    (
      await call(context, {
        server: sqlite,
        tool: 'query',
        arguments: { sql: 'select 1' },
      })
    ).kind
  ).toBe('ok');
  const sent = requests.at(-1)?.request;
  expect(sent?.url).toBe(`${relayOrigin}/local/mcp-stdio/sqlite/calls`);
  expect(sent?.headers.get('x-muppet-wake-id')).toBe('wake-1');
  expect(sent?.headers.get(keyHeader)).toBe(relayToken);
  // One the owner turned off since.
  expect(
    await call(context, {
      server: { kind: 'stdio', key: 'files' },
      tool: 'read',
    })
  ).toEqual({ kind: 'not_connected' });
});

test('a relay that cannot list stdio servers leaves them out, not the apps', async () => {
  const { context } = rig({
    answers: (request) =>
      new URL(request.url).pathname === '/local/mcp-stdio'
        ? { status: 503, body: { code: 'enabled_unknown' } }
        : ok([linear]),
  });
  expect(await servers(context)).toEqual({ kind: 'ok', servers: [linear] });
});
