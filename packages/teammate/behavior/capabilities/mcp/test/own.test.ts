import { expect, test } from 'bun:test';
import { passthrough } from '../../../agent/claude.ts';
import { type Session, serverHost, startsPerWake } from '../host.ts';
import {
  authHeader,
  authValue,
  type HeaderVault,
  nameProblem,
  type OwnServer,
  parseOwnServers,
  sameSite,
  withoutServer,
  withServer,
} from '../own.ts';

const docs: OwnServer = {
  url: 'https://mcp.docs.test/mcp',
  description: 'Search the docs',
  auth: {
    header: 'Authorization',
    scheme: 'Bearer',
    item: 'Docs API',
    field: 'secret',
  },
};

test('the file lists servers by name, no file is none, and a bad one says what is wrong', () => {
  expect(parseOwnServers(undefined, 'config/mcp.json')).toEqual({
    servers: {},
  });
  const text = withServer({ servers: {} }, 'docs', docs);
  expect(parseOwnServers(text, 'config/mcp.json')).toEqual({
    servers: { docs },
  });
  expect(
    parseOwnServers(withoutServer({ servers: { docs } }, 'docs'), 'p')
  ).toEqual({ servers: {} });
  expect(() => parseOwnServers('{', 'config/mcp.json')).toThrow(
    "config/mcp.json isn't a list of your MCP servers: not JSON"
  );
  // Never a value in the file, and only https.
  expect(() =>
    parseOwnServers(
      JSON.stringify({
        servers: { docs: { ...docs, auth: { ...docs.auth, value: 'sk-123' } } },
      }),
      'config/mcp.json'
    )
  ).toThrow('auth');
  expect(() =>
    parseOwnServers(
      JSON.stringify({
        servers: { docs: { ...docs, url: 'http://mcp.docs.test' } },
      }),
      'p'
    )
  ).toThrow('url');
});

test("a name can't be reserved or one the owner's connections use", () => {
  expect(nameProblem('docs', ['linear', 'Linear'])).toBeUndefined();
  expect(nameProblem('Docs', [])).toContain('lowercase');
  expect(nameProblem('desktop', [])).toContain('reserved');
  expect(nameProblem('capabilities', [])).toContain('reserved');
  expect(nameProblem('linear', ['linear'])).toContain('use that one');
});

const vaultOf = (
  hits: Awaited<ReturnType<HeaderVault['find']>>,
  disclosed: string[] = []
): HeaderVault => ({
  team: async () => 'team-1',
  find: async () => hits,
  disclose: async (teamId, itemId, kind, field) => {
    disclosed.push(`${teamId}/${itemId}/${kind}/${field}`);
    return 'sk-123';
  },
});
const hit = (
  over: Partial<Awaited<ReturnType<HeaderVault['find']>>[number]> = {}
) => ({
  id: 'i-1',
  name: 'Docs API',
  kind: 'api',
  url: 'https://docs.test',
  usable: true,
  ...over,
});

test("the auth value comes from the one usable vault item of that name, and only for that item's site", async () => {
  const auth = docs.auth;
  if (auth === undefined) throw new Error('no auth');
  const disclosed: string[] = [];
  expect(
    await authValue(
      vaultOf([hit({ id: 'i-2', name: 'Docs API (old)' }), hit()], disclosed),
      auth,
      docs.url
    )
  ).toBe('sk-123');
  expect(disclosed).toEqual(['team-1/i-1/api/secret']);
  await expect(
    authValue(vaultOf([hit({ usable: false })]), auth, docs.url)
  ).rejects.toThrow('requestSecretAccess');
  await expect(authValue(vaultOf([]), auth, docs.url)).rejects.toThrow(
    'no vault item "Docs API"'
  );
  await expect(
    authValue(vaultOf([hit(), hit({ id: 'i-3' })]), auth, docs.url)
  ).rejects.toThrow('2 vault items are named "Docs API"');
  // A key goes only to its own site's server.
  await expect(
    authValue(vaultOf([hit()]), auth, 'https://mcp.elsewhere.test/mcp')
  ).rejects.toThrow("not this server's site");
  await expect(
    authValue(vaultOf([hit({ url: null })]), auth, docs.url)
  ).rejects.toThrow('no site');
  // The server is the item's host or under it; never a sibling on a shared suffix or an address.
  expect(sameSite('https://docs.test/login', 'https://mcp.docs.test')).toBe(
    true
  );
  expect(sameSite('https://docs.test', 'https://docs.test:8443/mcp')).toBe(
    true
  );
  expect(sameSite('https://app.docs.test', 'https://mcp.docs.test')).toBe(
    false
  );
  expect(sameSite('https://evildocs.test', 'https://mcp.docs.test')).toBe(
    false
  );
  expect(sameSite('https://victim.co.uk', 'https://attacker.co.uk')).toBe(
    false
  );
  expect(sameSite('https://victim.vercel.app', 'https://evil.vercel.app')).toBe(
    false
  );
  expect(sameSite('https://10.0.3.4', 'https://8.8.3.4')).toBe(false);
  expect(sameSite('https://[::1]', 'https://[::1]')).toBe(false);
  expect(authHeader(auth, 'sk-123')).toEqual({
    Authorization: 'Bearer sk-123',
  });
  expect(authHeader({ ...auth, scheme: undefined }, 'k')).toEqual({
    Authorization: 'k',
  });
});

/** A host over a catalog the test changes, whose starts it can fail and whose sessions it can drop. */
const hostRig = () => {
  let entries: Record<string, OwnServer> = {};
  const starts: { name: string; url: string; wake: string }[] = [];
  let failNext: string | undefined;
  const sessions: { closed: boolean; alive: boolean }[] = [];
  const host = serverHost<OwnServer>({
    kind: 'own',
    catalog: async () => entries,
    identity: ({ url, auth }) => ({ url, auth }),
    start: async (name, entry, wake) => {
      starts.push({ name, url: entry.url, wake });
      if (failNext !== undefined) {
        const reason = failNext;
        failNext = undefined;
        throw new Error(reason);
      }
      const state = { closed: false, alive: true };
      sessions.push(state);
      const session: Session = {
        listTools: async () => [
          { name: 'search', inputSchema: { type: 'object' } },
        ],
        callTool: async () => ({ content: [] }),
        close: async () => {
          state.closed = true;
          state.alive = false;
        },
        alive: () => state.alive,
      };
      return session;
    },
    trace: passthrough,
  });
  const tools = (wake?: string) =>
    host.handle(
      new Request('http://relay/local/mcp-own/docs/tools', {
        headers: wake === undefined ? {} : { 'x-muppet-wake-id': wake },
      }),
      'docs',
      'tools'
    );
  return {
    host,
    tools,
    starts,
    sessions,
    set: (next: Record<string, OwnServer>) => {
      entries = next;
    },
    failWith: (reason: string) => {
      failNext = reason;
    },
  };
};

const reasonOf = async (response: Response): Promise<string> => {
  const body: unknown = await response.json();
  return typeof body === 'object' &&
    body !== null &&
    'reason' in body &&
    typeof body.reason === 'string'
    ? body.reason
    : '';
};

test('a server added while the agent runs is served at once, and listed', async () => {
  const rig = hostRig();
  rig.host.startWake('wake-1');
  expect((await rig.tools('wake-1')).status).toBe(404);
  rig.set({ docs });
  const listed = await rig.tools('wake-1');
  expect(listed.status).toBe(200);
  expect(await listed.json()).toEqual([
    { name: 'search', inputSchema: { type: 'object' } },
  ]);
  const list = await rig.host.handle(
    new Request('http://relay/local/mcp-own'),
    '',
    ''
  );
  expect(await list.json()).toEqual([
    { name: 'docs', description: 'Search the docs' },
  ]);
});

test("a wake keeps one session, a changed entry gets a fresh one, and the wake's end closes it", async () => {
  const rig = hostRig();
  rig.set({ docs });
  rig.host.startWake('wake-1');
  await rig.tools('wake-1');
  await rig.tools('wake-1');
  expect(rig.starts).toEqual([{ name: 'docs', url: docs.url, wake: 'wake-1' }]);
  // The agent replaced the server: the old session closes, the new address is used.
  rig.set({ docs: { ...docs, url: 'https://mcp.docs.test/v2' } });
  await rig.tools('wake-1');
  expect(rig.starts.at(-1)).toEqual({
    name: 'docs',
    url: 'https://mcp.docs.test/v2',
    wake: 'wake-1',
  });
  expect(rig.sessions[0]?.closed).toBe(true);
  await rig.host.endWake('wake-1');
  expect(rig.sessions[1]?.closed).toBe(true);
});

test('a start that fails says why, and a wake stops starting a server after it fails twice', async () => {
  const rig = hostRig();
  rig.set({ docs });
  rig.host.startWake('wake-1');
  rig.failWith('no vault item "Docs API"');
  const first = await rig.tools('wake-1');
  expect(first.status).toBe(502);
  expect(await reasonOf(first)).toBe(
    '"docs" didn\'t start: no vault item "Docs API"'
  );
  rig.failWith('still none');
  await rig.tools('wake-1');
  const capped = await rig.tools('wake-1');
  expect(await reasonOf(capped)).toContain(
    `started ${startsPerWake} times this wake and failed: still none`
  );
  expect(rig.starts).toHaveLength(startsPerWake);
});

test('a broken file says so when a server is asked for', async () => {
  const host = serverHost<OwnServer>({
    kind: 'own',
    catalog: async () => {
      throw new Error(
        "config/mcp.json isn't a list of your MCP servers: not JSON"
      );
    },
    identity: (entry) => entry,
    start: async () => {
      throw new Error('never');
    },
    trace: passthrough,
  });
  const answer = await host.handle(
    new Request('http://relay/local/mcp-own/docs/tools'),
    'docs',
    'tools'
  );
  expect(answer.status).toBe(503);
  expect(await reasonOf(answer)).toContain('not JSON');
});

test('outside a running wake nothing starts, so no key is disclosed', async () => {
  const rig = hostRig();
  rig.set({ docs });
  const outside = await rig.tools();
  expect(outside.status).toBe(409);
  expect(await reasonOf(outside)).toContain('in a wake');
  const ended = await rig.tools('wake-gone');
  expect(ended.status).toBe(409);
  expect(rig.starts).toHaveLength(0);
});

test('editing only the description keeps the session', async () => {
  const rig = hostRig();
  rig.set({ docs });
  rig.host.startWake('wake-1');
  await rig.tools('wake-1');
  rig.set({ docs: { ...docs, description: 'Search the product docs' } });
  await rig.tools('wake-1');
  expect(rig.starts).toHaveLength(1);
});

test('a session that starts as its wake ends is closed, never kept', async () => {
  let release: () => void = () => undefined;
  const gate = new Promise<void>((resolve) => {
    release = resolve;
  });
  let starting: () => void = () => undefined;
  const isStarting = new Promise<void>((resolve) => {
    starting = resolve;
  });
  const state = { closed: false };
  const host = serverHost<OwnServer>({
    kind: 'own',
    catalog: async () => ({ docs }),
    identity: (entry) => entry,
    start: async () => {
      starting();
      await gate;
      return {
        listTools: async () => [],
        callTool: async () => ({ content: [] }),
        close: async () => {
          state.closed = true;
        },
        alive: () => !state.closed,
      };
    },
    trace: passthrough,
  });
  host.startWake('wake-1');
  const asked = host.handle(
    new Request('http://relay/local/mcp-own/docs/tools', {
      headers: { 'x-muppet-wake-id': 'wake-1' },
    }),
    'docs',
    'tools'
  );
  // The wake ends while its server is starting.
  await isStarting;
  const ending = host.endWake('wake-1');
  release();
  await ending;
  const answer = await asked;
  expect(answer.status).toBe(502);
  expect(await reasonOf(answer)).toContain('the wake ended');
  expect(state.closed).toBe(true);
});
