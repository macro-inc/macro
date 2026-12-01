import { expect, test } from 'bun:test';
import { passthrough } from '../../../agent/claude.ts';
import { guards } from '../../../agent/guards/index.ts';
import { relayRefusalHeader } from '../../../context/relay.ts';
import { fixedClock, join, memoryDisk } from '../../../context/test/fakes.ts';
import { outsideWake } from '../config.ts';
import { gate } from '../gate.ts';
import { heldCallLedger } from '../ledger.ts';

const ledgerFile = 'state/run/mcp/calls/2026-12-01.jsonl';

/** The reason in a refusal of the relay's. */
const reasonOf = async (response: Response | undefined): Promise<string> => {
  const json: unknown = await response?.json();
  return typeof json === 'object' &&
    json !== null &&
    'reason' in json &&
    typeof json.reason === 'string'
    ? json.reason
    : '';
};

/** The relay's gate over a ledger in memory, with `live` the running wakes. */
const rig = ({
  live = ['wake-1'],
  perDay = 3,
  names = { 'custom/c-7f3a': 'Team Mail', 'app/linear': 'Linear' },
}: {
  readonly live?: readonly string[];
  readonly perDay?: number;
  readonly names?: Readonly<Record<string, string>>;
} = {}) => {
  const disk = memoryDisk();
  const check = gate({
    guards,
    cwd: '/work/agent',
    ledger: heldCallLedger({ disk, join, directory: 'state/run/mcp/calls' }),
    caps: { perWake: 2, perDay },
    timeZone: 'Europe/Berlin',
    clock: fixedClock('2026-12-01T15:00:00Z'),
    wakeKey: (wake) =>
      wake !== undefined && live.includes(wake) ? wake : outsideWake,
    serverName: async (kind, key) => names[`${kind}/${key}`],
    trace: passthrough,
  });
  return { check, disk };
};

const callRequest = (path: string, body: unknown, wake?: string): Request =>
  new Request(`http://127.0.0.1:4000/${path}`, {
    method: 'POST',
    headers: wake === undefined ? {} : { 'x-muppet-wake-id': wake },
    body: JSON.stringify(body),
  });

const segments = (request: Request) =>
  new URL(request.url).pathname.split('/').filter((part) => part !== '');

const calls = 'agent-harness/teammates/me/connected-apps/app/linear/calls';

test('a call a script sends straight to the relay is guarded and counted there', async () => {
  const { check, disk } = rig();
  const go = (wake?: string) => {
    const request = callRequest(
      calls,
      { tool: 'list_issues', arguments: {} },
      wake
    );
    return check(request, segments(request));
  };
  expect(await go('wake-1')).toBeUndefined();
  expect(await go('wake-1')).toBeUndefined();
  const third = await go('wake-1');
  expect(third?.status).toBe(403);
  expect(third?.headers.get(relayRefusalHeader)).toBe('1');
  expect(await reasonOf(third)).toContain('mcpCallsPerWake');
  // The ledger holds when and which wake, never what was called.
  expect(disk.files.get(ledgerFile)).not.toContain('list_issues');
  // The day is capped across wakes.
  expect(await go()).toBeUndefined();
  expect(await reasonOf(await go())).toContain('mcpCallsPerDay');
});

test('a made-up wake id earns no calls of its own: it counts as no wake', async () => {
  const { check } = rig({ perDay: 100 });
  const go = (wake: string) => {
    const request = callRequest(calls, { tool: 'x' }, wake);
    return check(request, segments(request));
  };
  expect(await go('invented-1')).toBeUndefined();
  expect(await go('invented-2')).toBeUndefined();
  expect(await reasonOf(await go('invented-3'))).toContain('mcpCallsPerWake');
});

test("what a script writes to the ledger files doesn't change the agent's count", async () => {
  const { check, disk } = rig();
  const go = () => {
    const request = callRequest(calls, { tool: 'x' }, 'wake-1');
    return check(request, segments(request));
  };
  expect(await go()).toBeUndefined();
  disk.files.set(ledgerFile, '');
  expect(await go()).toBeUndefined();
  expect((await go())?.status).toBe(403);
});

test("the guards see the harness's name for the server", async () => {
  const { check } = rig();
  const request = callRequest(
    'agent-harness/teammates/me/connected-apps/custom/c-7f3a/calls',
    { tool: 'send', arguments: {} },
    'wake-1'
  );
  const refused = await check(request, segments(request));
  expect(refused?.status).toBe(403);
  expect(await reasonOf(refused)).toStartWith('no-email: ');
});

test('only listings and well-formed calls go by, however the path is spelled', async () => {
  const { check } = rig();
  const at = async (method: string, path: string, body?: unknown) => {
    const request = new Request(`http://127.0.0.1:4000/${path}`, {
      method,
      body: body === undefined ? undefined : JSON.stringify(body),
    });
    return (await check(request, segments(request)))?.status;
  };
  expect(
    await at('GET', 'agent-harness/teammates/me/connected-apps')
  ).toBeUndefined();
  expect(
    await at(
      'GET',
      'agent-harness/teammates/me/connected-apps/app/linear/tools'
    )
  ).toBeUndefined();
  expect(await at('GET', 'agent-harness/other/route')).toBeUndefined();
  expect(
    await at('DELETE', 'agent-harness/teammates/me/connected-apps/app/linear')
  ).toBe(403);
  expect(await at('POST', `${calls}/extra`, { tool: 'x' })).toBe(403);
  expect(
    await at(
      'POST',
      'agent-harness/teammates/me/connected-apps/app/linear/Calls',
      { tool: 'x' }
    )
  ).toBe(403);
  expect(
    await at(
      'POST',
      'agent-harness/teammates/someone/connected-apps/app/linear/calls',
      { tool: 'x' }
    )
  ).toBe(403);
  // Escaped and doubled separators are the path they spell.
  expect(
    await at(
      'POST',
      'agent-harness//teammates/me/connected-apps/app/linear/%63alls',
      { tool: 'x' }
    )
  ).toBeUndefined();
  expect(await at('POST', calls, { arguments: {} })).toBe(400);
  expect(
    await at(
      'POST',
      'agent-harness/teammates/me/connected-apps/other/linear/calls',
      { tool: 'x' }
    )
  ).toBe(400);
  expect(
    await at(
      'POST',
      'agent-harness/teammates/me/connected-apps/app/a%2Fb/calls',
      { tool: 'x' }
    )
  ).toBe(400);
});

test("a ledger the agent can't read refuses the call as unknown", async () => {
  const check = gate({
    guards,
    cwd: '/w',
    ledger: {
      take: async () => {
        throw new Error('disk gone');
      },
      count: async () => {
        throw new Error('disk gone');
      },
    },
    caps: { perWake: 2, perDay: 3 },
    timeZone: 'UTC',
    clock: fixedClock('2026-12-01T15:00:00Z'),
    wakeKey: () => outsideWake,
    serverName: async () => 'Linear',
    trace: passthrough,
  });
  const request = callRequest(calls, { tool: 'x' });
  expect((await check(request, segments(request)))?.status).toBe(503);
});

test("a server the gate can't name doesn't go: unknown is 503, not the teammate's is 404", async () => {
  const lookup = (serverName: () => Promise<string | undefined>) =>
    gate({
      guards,
      cwd: '/w',
      ledger: heldCallLedger({
        disk: memoryDisk(),
        join,
        directory: 'state/run/mcp/calls',
      }),
      caps: { perWake: 2, perDay: 3 },
      timeZone: 'UTC',
      clock: fixedClock('2026-12-01T15:00:00Z'),
      wakeKey: () => outsideWake,
      serverName,
      trace: passthrough,
    });
  const request = () => callRequest(calls, { tool: 'x' });
  const failing = lookup(async () => {
    throw new Error('harness down');
  });
  const first = request();
  expect((await failing(first, segments(first)))?.status).toBe(503);
  const unlisted = lookup(async () => undefined);
  const second = request();
  expect((await unlisted(second, segments(second)))?.status).toBe(404);
});

test('calls at once never take more places than the cap', async () => {
  const { check, disk } = rig({ perDay: 100 });
  const results = await Promise.all(
    Array.from({ length: 10 }, () => {
      const request = callRequest(calls, { tool: 'x' }, 'wake-1');
      return check(request, segments(request));
    })
  );
  expect(results.filter((result) => result === undefined)).toHaveLength(2);
  expect(results.filter((result) => result?.status === 403)).toHaveLength(8);
  expect((disk.files.get(ledgerFile) ?? '').trim().split('\n')).toHaveLength(2);
});

test("the gate's span joins the script's call, and a name it can't get is recorded", async () => {
  const seen: { name: string; parent: string | undefined }[] = [];
  const attributes = new Map<string, string | number | boolean>();
  let failed: string | undefined;
  const check = gate({
    guards,
    cwd: '/w',
    ledger: heldCallLedger({
      disk: memoryDisk(),
      join,
      directory: 'state/run/mcp/calls',
    }),
    caps: { perWake: 2, perDay: 3 },
    timeZone: 'UTC',
    clock: fixedClock('2026-12-01T15:00:00Z'),
    wakeKey: () => outsideWake,
    serverName: async () => {
      throw new TypeError('fetch failed');
    },
    trace: (name, run, parent) => {
      seen.push({ name, parent });
      return run({
        set: (key, value) => {
          attributes.set(key, value);
        },
        traceparent: () => undefined,
        fail: (category) => {
          failed = category;
        },
      });
    },
  });
  const traceparent = '00-0af7651916cd43dd8448eb211c80319c-b7ad6b7169203331-01';
  const request = new Request(`http://127.0.0.1:4000/${calls}`, {
    method: 'POST',
    headers: { traceparent },
    body: JSON.stringify({ tool: 'x' }),
  });
  expect((await check(request, segments(request)))?.status).toBe(503);
  expect(seen).toEqual([{ name: 'agent.mcp.gate', parent: traceparent }]);
  expect(attributes.get('mcp.server_name.error')).toBe('TypeError');
  expect(failed).toBe('server_name_unknown');
});

test("a call the ledger couldn't record gives its place back", async () => {
  const disk = memoryDisk();
  let failing = true;
  const ledger = heldCallLedger({
    disk: {
      read: disk.read,
      append: async (path, text) => {
        if (failing) throw new Error('disk full');
        await disk.append(path, text);
      },
    },
    join,
    directory: 'state/run/mcp/calls',
  });
  const check = gate({
    guards,
    cwd: '/work/agent',
    ledger,
    caps: { perWake: 1, perDay: 3 },
    timeZone: 'Europe/Berlin',
    clock: fixedClock('2026-12-01T15:00:00Z'),
    wakeKey: (wake) => wake ?? outsideWake,
    serverName: async () => 'Linear',
    trace: passthrough,
  });
  const send = () => {
    const request = callRequest(calls, { tool: 'x' }, 'wake-1');
    return check(request, segments(request));
  };

  expect((await send())?.status).toBe(503);
  failing = false;
  expect(await send()).toBeUndefined();
  expect((await send())?.status).toBe(403);
});

test("a call to one of the agent's own servers is gated as kind own, by its name", async () => {
  const { check, disk } = rig();
  const request = callRequest(
    'local/mcp-own/docs/calls',
    { tool: 'search', arguments: {} },
    'wake-1'
  );
  expect(await check(request, segments(request))).toBeUndefined();
  expect(await disk.read(ledgerFile)).toContain('wake-1');
  const wrong = callRequest(
    'local/mcp-own/docs/other',
    { tool: 'search' },
    'wake-1'
  );
  expect((await check(wrong, segments(wrong)))?.status).toBe(404);
  const listing = new Request('http://127.0.0.1:4000/local/mcp-own/docs/tools');
  expect(await check(listing, segments(listing))).toBeUndefined();
});
