import { expect, test } from 'bun:test';
import { passthrough } from '../../../agent/claude.ts';
import type { StdioEntry } from '../../../context/startup.ts';
import { wakeHeader } from '../harness.ts';
import {
  catalogReport,
  type Enabled,
  enabledNames,
  type StdioSession,
  stdioHost,
} from '../stdio.ts';

const sqlite: StdioEntry = {
  command: '/bin/mcp-sqlite',
  args: ['--db', '/data.db'],
  description: 'Query a local database.',
};
const query = {
  name: 'query',
  description: 'Runs SQL.',
  inputSchema: { type: 'object' },
};

/**
 * A host over fake servers: each start makes a session that answers from
 * `behave`, and can be crashed from the test.
 */
const rig = ({
  enabled = { kind: 'ok', names: new Set(['sqlite']) },
  behave = async () => ({
    content: [{ type: 'text', text: '3 rows' }],
  }),
}: {
  readonly enabled?: Enabled;
  readonly behave?: (
    tool: string,
    input: Readonly<Record<string, unknown>>,
    signal: AbortSignal
  ) => Promise<unknown>;
} = {}) => {
  const sessions: { alive: boolean; closed: boolean; crash: () => void }[] = [];
  let on = enabled;
  const host = stdioHost({
    catalog: { sqlite },
    enabled: async () => on,
    trace: passthrough,
    start: async (): Promise<StdioSession> => {
      const state = {
        alive: true,
        closed: false,
        crash: () => {
          state.alive = false;
        },
      };
      sessions.push(state);
      return {
        alive: () => state.alive,
        listTools: async () => [query],
        callTool: async (tool, input, signal) => {
          if (!state.alive) throw new Error('gone');
          return behave(tool, input, signal);
        },
        close: async () => {
          state.alive = false;
          state.closed = true;
        },
      };
    },
  });
  const turn = (next: Enabled) => {
    on = next;
  };
  host.startWake('w1');
  host.startWake('w2');
  return { host, sessions, turn };
};

const request = (
  path: string,
  {
    wake,
    body,
    signal,
  }: { wake?: string; body?: unknown; signal?: AbortSignal } = {}
) =>
  new Request(`http://127.0.0.1:4000/local/mcp-stdio/${path}`, {
    method: body === undefined ? 'GET' : 'POST',
    headers: wake === undefined ? {} : { [wakeHeader]: wake },
    body: body === undefined ? undefined : JSON.stringify(body),
    signal,
  });

const callBody = { tool: 'query', arguments: { sql: 'select 1' } };

test('a server starts on first use in a wake, is reused, and stops at its end', async () => {
  const { host, sessions } = rig();
  const tools = await host.handle(
    request('sqlite/tools', { wake: 'w1' }),
    'sqlite',
    'tools'
  );
  expect(tools.status).toBe(200);
  expect(await tools.json()).toEqual([query]);
  const called = await host.handle(
    request('sqlite/calls', { wake: 'w1', body: callBody }),
    'sqlite',
    'calls'
  );
  expect(await called.json()).toEqual({
    isError: false,
    content: [{ type: 'text', text: '3 rows' }],
    structuredContent: null,
  });
  expect(sessions).toHaveLength(1);
  // Another wake gets its own.
  await host.handle(request('sqlite/tools', { wake: 'w2' }), 'sqlite', 'tools');
  expect(sessions).toHaveLength(2);
  await host.endWake('w1');
  expect(sessions.map(({ closed }) => closed)).toEqual([true, false]);
});

test('outside a running wake, a server runs for the one request', async () => {
  const { host, sessions } = rig();
  await host.handle(request('sqlite/tools'), 'sqlite', 'tools');
  // A made-up wake id is no wake.
  await host.handle(
    request('sqlite/tools', { wake: 'invented' }),
    'sqlite',
    'tools'
  );
  // Nor is one that ended.
  await host.endWake('w1');
  await host.handle(request('sqlite/tools', { wake: 'w1' }), 'sqlite', 'tools');
  expect(sessions).toEqual([
    expect.objectContaining({ closed: true }),
    expect.objectContaining({ closed: true }),
    expect.objectContaining({ closed: true }),
  ]);
});

test('a fresh wake id buys no restarts: a crashed server stays refused in its wake', async () => {
  const { host, sessions } = rig();
  const once = (wake: string) =>
    host.handle(
      request('sqlite/calls', { wake, body: callBody }),
      'sqlite',
      'calls'
    );
  await once('w1');
  sessions[0]?.crash();
  await once('w1');
  sessions[1]?.crash();
  expect((await once('w1')).status).toBe(502);
  // Another id gets nothing kept: each request starts and stops its own.
  await once('invented');
  expect(sessions.at(-1)?.closed).toBe(true);
});

test('the list is the catalog names the owner turned on', async () => {
  const { host, turn } = rig();
  const list = () => host.handle(request(''), '', '');
  expect(await (await list()).json()).toEqual([
    { name: 'sqlite', description: 'Query a local database.' },
  ]);
  turn({ kind: 'ok', names: new Set(['sqlite', 'not-in-the-image']) });
  expect(await (await list()).json()).toEqual([
    { name: 'sqlite', description: 'Query a local database.' },
  ]);
  turn({ kind: 'ok', names: new Set() });
  expect(await (await list()).json()).toEqual([]);
});

test('a crashed server is started again once in a wake, then refused', async () => {
  const { host, sessions } = rig();
  const once = () =>
    host.handle(
      request('sqlite/calls', { wake: 'w1', body: callBody }),
      'sqlite',
      'calls'
    );
  expect((await once()).status).toBe(200);
  sessions[0]?.crash();
  expect((await once()).status).toBe(200);
  expect(sessions).toHaveLength(2);
  sessions[1]?.crash();
  const refused = await once();
  expect(refused.status).toBe(502);
  expect(await refused.json()).toEqual({ code: 'start_failed' });
  expect(sessions).toHaveLength(2);
});

test('only names in the catalog and turned on by the owner, read on every request', async () => {
  const { host, turn, sessions } = rig();
  const unknown = await host.handle(
    request('other/tools', { wake: 'w1' }),
    'other',
    'tools'
  );
  expect(unknown.status).toBe(404);
  // A name inherited from Object is no catalog entry.
  expect(
    (await host.handle(request('constructor/tools'), 'constructor', 'tools'))
      .status
  ).toBe(404);
  turn({ kind: 'ok', names: new Set() });
  const off = await host.handle(
    request('sqlite/tools', { wake: 'w1' }),
    'sqlite',
    'tools'
  );
  expect(off.status).toBe(403);
  expect(await off.json()).toEqual({ code: 'not_enabled' });
  turn({ kind: 'failed' });
  expect(
    (
      await host.handle(
        request('sqlite/tools', { wake: 'w1' }),
        'sqlite',
        'tools'
      )
    ).status
  ).toBe(503);
  expect(sessions).toHaveLength(0);
});

test('a malformed call is refused before any server starts', async () => {
  const { host, sessions } = rig();
  const bad = await host.handle(
    request('sqlite/calls', { wake: 'w1', body: { arguments: {} } }),
    'sqlite',
    'calls'
  );
  expect(bad.status).toBe(400);
  expect(sessions).toHaveLength(0);
});

test('a request the caller gave up on is a timeout, and the server stays up', async () => {
  const controller = new AbortController();
  const { host, sessions } = rig({
    behave: (_tool, _input, signal) =>
      new Promise((_, reject) =>
        signal.addEventListener('abort', () => reject(new Error('aborted')))
      ),
  });
  const pending = host.handle(
    request('sqlite/calls', {
      wake: 'w1',
      body: callBody,
      signal: controller.signal,
    }),
    'sqlite',
    'calls'
  );
  while (sessions.length === 0) await Bun.sleep(0);
  controller.abort();
  const answered = await pending;
  expect(answered.status).toBe(504);
  expect(sessions[0]?.alive).toBe(true);
});

test('the boot report holds names and descriptions only, and the enabled list is parsed', () => {
  expect(catalogReport({ sqlite })).toEqual({
    catalog: [{ name: 'sqlite', description: 'Query a local database.' }],
  });
  expect(
    enabledNames([
      { name: 'sqlite', description: 'x', enabled: true },
      { name: 'files', description: 'y', enabled: false },
    ])
  ).toEqual({ kind: 'ok', names: new Set(['sqlite']) });
  expect(enabledNames({ nope: true })).toEqual({ kind: 'failed' });
});
