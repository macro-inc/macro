import 'temporal-polyfill/global';
import { describe, expect, test } from 'bun:test';
import { Macro } from '@macro-inc/sdk';
import { fakeContext } from '../../../../testing/index.ts';
import {
  accountManagerGrantHeader,
  keyHeader,
  relayRefusalHeader,
  startRelay,
} from '../../../context/relay.ts';
import { MacroUserId } from '../../../context/user-id.ts';
import { accountManagerClient, accountManagerHandler } from '../bridge.ts';
import {
  expiredHeader,
  missingGrantHeader,
  revokedHeader,
  routeName,
} from '../config.ts';
import { removeLegacyTokens } from '../context.ts';
import {
  accountAccessStatus,
  approveAccountAccess,
  claimAccountAccess,
  declineAccountAccess,
  listManagedAccounts,
  managedMacro,
  requestAccountAccess,
  revokeAccountAccess,
} from '../index.ts';
import {
  type AccountManagerBackend,
  type AccountManagerLogEntry,
  accountManagerRuntime,
  type GrantSnapshot,
} from '../runtime.ts';
import { GrantTargetSchema, SdkApiErrorSchema } from '../wire.ts';

const owner = MacroUserId.parse('macro|owner@example.com');
const colleague = MacroUserId.parse('macro|colleague@example.com');
const agent = MacroUserId.parse('macro|agent@example.com');
const otherAgent = MacroUserId.parse('macro|other-agent@example.com');
/** The agent's own user API key: the only key the proxy ever sends. */
const agentKey =
  'mak_0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef';

const baseGrant = (over: Partial<GrantSnapshot> = {}): GrantSnapshot => ({
  id: 'grant-1',
  managedUserId: owner,
  managerUserId: agent,
  status: 'pending',
  requestedBy: 'manager',
  createdAt: '2026-12-01T10:00:00Z',
  expiresAt: '2026-12-08T10:00:00Z',
  claimedAt: null,
  lastUsedAt: null,
  scopes: [
    'mail_read',
    'documents',
    'tasks',
    'channels',
    'calendar',
    'databases',
  ],
  ...over,
});

const makeHarness = (
  over: {
    readonly initial?: readonly GrantSnapshot[];
    readonly hosts?: Readonly<Record<string, string>>;
    readonly send?: (request: Request) => Promise<Response>;
    readonly acceptError?: (grantId: string) => Error | undefined;
  } = {}
) => {
  const context = fakeContext({ start: '2026-12-01T10:00:00Z' });
  const grants = new Map<string, GrantSnapshot>(
    (over.initial ?? []).map((grant) => [grant.id, grant])
  );
  const logs: AccountManagerLogEntry[] = [];
  const calls: string[] = [];
  let nextId = grants.size + 1;

  const latestBetween = (person: string): GrantSnapshot | undefined =>
    [...grants.values()]
      .filter((grant) => grant.managedUserId === person)
      .at(-1);

  const activate = (grantId: string) => {
    const current = grants.get(grantId);
    if (current === undefined) throw new Error('not found');
    grants.set(grantId, {
      ...current,
      status: 'active',
      claimedAt: '2026-12-01T10:05:00Z',
    });
  };

  const backend: AccountManagerBackend = {
    me: async () => agent,
    askToManage: async (person, scopes) => {
      calls.push(`askToManage:${person}`);
      const existing = latestBetween(person);
      if (existing?.status === 'pending' && scopes !== undefined) {
        const updated = { ...existing, scopes };
        grants.set(existing.id, updated);
        return updated;
      }
      if (
        existing !== undefined &&
        (existing.status === 'pending' ||
          existing.status === 'approved' ||
          existing.status === 'active')
      )
        return existing;
      const created = baseGrant({
        id: `grant-${nextId++}`,
        managedUserId: person,
        status: 'pending',
        requestedBy: 'manager',
        ...(scopes === undefined ? {} : { scopes }),
      });
      grants.set(created.id, created);
      return created;
    },
    between: async (person) => {
      calls.push(`between:${person}`);
      return latestBetween(person);
    },
    byId: async (grantId) => {
      calls.push(`byId:${grantId}`);
      return grants.get(grantId);
    },
    approve: async (grantId) => {
      calls.push(`approve:${grantId}`);
      activate(grantId);
    },
    decline: async (grantId) => {
      calls.push(`decline:${grantId}`);
      const current = grants.get(grantId);
      if (current === undefined) throw new Error('not found');
      grants.set(grantId, { ...current, status: 'declined' });
    },
    accept: async (grantId) => {
      calls.push(`accept:${grantId}`);
      const fail = over.acceptError?.(grantId);
      if (fail !== undefined) throw fail;
      if (grants.get(grantId)?.status !== 'approved')
        throw new Error('conflict: cannot accept');
      activate(grantId);
    },
    revoke: async (grantId) => {
      calls.push(`revoke:${grantId}`);
      const current = grants.get(grantId);
      if (current === undefined || current.status === 'revoked')
        return 'already_ended';
      grants.set(grantId, { ...current, status: 'revoked' });
      return 'revoked';
    },
  };

  const runtime = accountManagerRuntime({
    backend,
    apiKey: async () => agentKey,
    hosts: async () => ({
      storage: 'https://storage.test/dss',
      email: 'https://email.test/email',
      ...(over.hosts ?? {}),
    }),
    send:
      over.send ?? (async () => Response.json({ ok: true }, { status: 200 })),
    trace: context.trace,
    log: (entry) => logs.push(entry),
  });

  const ports = {
    request: (person: string, scopes?: Parameters<typeof runtime.request>[1]) =>
      runtime.request(person, scopes),
    status: (target: Parameters<typeof runtime.status>[0]) =>
      runtime.status(target),
    list: () => runtime.list(),
    approve: (target: Parameters<typeof runtime.approve>[0]) =>
      runtime.approve(target),
    claim: (target: Parameters<typeof runtime.claim>[0]) =>
      runtime.claim(target),
    decline: (target: Parameters<typeof runtime.decline>[0]) =>
      runtime.decline(target),
    revoke: (target: Parameters<typeof runtime.revoke>[0]) =>
      runtime.revoke(target),
    ready: (person: string) => runtime.ready(person),
    macroFor: async () => {
      throw new Error('use relay test for managedMacro');
    },
  };

  return {
    context,
    grants,
    runtime,
    needs: { accountManager: ports },
    logs,
    calls,
  };
};

describe('accountManager capability: request & inspect', () => {
  test('requests access for a person, inspects by person and grantId, and rejects malformed ids', async () => {
    const { needs, logs } = makeHarness();

    expect(await accountAccessStatus(needs, { person: owner })).toBeNull();
    expect(await accountAccessStatus(needs, { grantId: 'missing' })).toBeNull();

    const requested = await requestAccountAccess(needs, { person: owner });
    expect(requested).toEqual({
      grantId: 'grant-1',
      person: owner,
      manager: agent,
      status: 'pending',
      requestedBy: 'manager',
      createdAt: '2026-12-01T10:00:00Z',
      expiresAt: '2026-12-08T10:00:00Z',
      claimedAt: null,
      lastUsedAt: null,
      scopes: [
        'mail_read',
        'documents',
        'tasks',
        'channels',
        'calendar',
        'databases',
      ],
      ready: false,
      accessExpired: false,
    });
    expect(await accountAccessStatus(needs, { person: owner })).toEqual(
      requested
    );
    expect(
      await accountAccessStatus(needs, { grantId: requested.grantId })
    ).toEqual(requested);
    expect(logs.some((entry) => entry.op === 'request')).toBe(true);

    await expect(
      requestAccountAccess(needs, { person: 'not-a-user' })
    ).rejects.toThrow('Macro user id');
    await expect(
      accountAccessStatus(needs, { grantId: '   ' })
    ).rejects.toThrow('grantId: empty');
  });

  test('asks for only the scopes named, changes them while pending, and refuses unknown ones', async () => {
    const { needs } = makeHarness();

    const asked = await requestAccountAccess(needs, {
      person: owner,
      scopes: ['mail_read', 'calendar'],
    });
    expect(asked.scopes).toEqual(['mail_read', 'calendar']);

    const widened = await requestAccountAccess(needs, {
      person: owner,
      scopes: ['mail_read', 'mail_send', 'calendar'],
    });
    expect(widened.grantId).toBe(asked.grantId);
    expect(
      (await accountAccessStatus(needs, { person: owner }))?.scopes
    ).toEqual(['mail_read', 'mail_send', 'calendar']);

    await expect(
      requestAccountAccess(needs, { person: owner, scopes: [] })
    ).rejects.toThrow('scopes: expected a non-empty list');
    await expect(
      requestAccountAccess(needs, {
        person: owner,
        // A program is untyped JavaScript and can pass any name.
        scopes: JSON.parse('["crm"]'),
      })
    ).rejects.toThrow('scopes: expected a non-empty list');
  });

  test('is ready once Macro says the grant is active and this agent manages it, and forgets it once revoked', async () => {
    const { needs, grants } = makeHarness({
      initial: [baseGrant({ status: 'pending' })],
    });
    expect((await accountAccessStatus(needs, { person: owner }))?.ready).toBe(
      false
    );

    // The person approves on their side: the grant is active at once.
    grants.set('grant-1', baseGrant({ status: 'active' }));
    const active = await accountAccessStatus(needs, { person: owner });
    expect(active?.ready).toBe(true);
    expect(await listManagedAccounts(needs)).toEqual([
      { person: owner, grantId: 'grant-1', claimedAt: null },
    ]);

    grants.set('grant-1', baseGrant({ status: 'revoked' }));
    const checked = await accountAccessStatus(needs, { person: owner });
    expect(checked?.status).toBe('revoked');
    expect(checked?.ready).toBe(false);
    expect(await listManagedAccounts(needs)).toEqual([]);
  });

  test('an active grant this agent does not manage is not ready', async () => {
    const { needs } = makeHarness({
      initial: [baseGrant({ status: 'active', managerUserId: otherAgent })],
    });
    expect((await accountAccessStatus(needs, { person: owner }))?.ready).toBe(
      false
    );
    await expect(claimAccountAccess(needs, { person: owner })).rejects.toThrow(
      "doesn't let you act"
    );
    expect(await listManagedAccounts(needs)).toEqual([]);
  });
});

describe('accountManager capability: expired access', () => {
  const lapsed = baseGrant({
    status: 'expired',
    expiresAt: '2026-12-31T10:05:00Z',
    claimedAt: '2026-12-01T10:05:00Z',
  });

  test('status says lapsed access expired and is not ready', async () => {
    const { needs } = makeHarness({ initial: [lapsed] });

    const checked = await accountAccessStatus(needs, { person: owner });

    expect(checked?.status).toBe('expired');
    expect(checked?.accessExpired).toBe(true);
    expect(checked?.ready).toBe(false);
  });

  test('a 401 on lapsed access says to renew, and renewal makes it ready again', async () => {
    const harness = makeHarness({
      initial: [baseGrant({ status: 'active', claimedAt: '2026-12-01T10:05:00Z' })],
      send: async () =>
        Response.json({ message: 'invalid api key' }, { status: 401 }),
    });
    expect((await accountAccessStatus(harness.needs, { person: owner }))?.ready).toBe(true);
    harness.grants.set('grant-1', lapsed);

    const response = await harness.runtime.proxy({
      person: owner,
      service: 'storage',
      rest: ['documents'],
      search: '',
      request: new Request('http://127.0.0.1/documents'),
    });

    expect(response.status).toBe(401);
    expect(response.headers.get(expiredHeader)).toBe('1');
    expect(response.headers.get(revokedHeader)).toBeNull();
    expect(await response.text()).toContain('renew');

    // Once renewed, the same grant is ready again.
    harness.grants.set('grant-1', { ...lapsed, status: 'active' });
    const renewed = await accountAccessStatus(harness.needs, { person: owner });
    expect(renewed?.ready).toBe(true);
    expect(renewed?.accessExpired).toBe(false);
  });

  test('a request that expired unanswered is not lapsed access', async () => {
    const { needs } = makeHarness({
      initial: [baseGrant({ status: 'expired' })],
    });

    const checked = await accountAccessStatus(needs, { person: owner });

    expect(checked?.accessExpired).toBe(false);
  });
});

describe('accountManager capability: they ask first', () => {
  test('approve activates the grant at once, holds no token on disk, and is idempotent', async () => {
    const { needs, context, calls, logs } = makeHarness({
      initial: [
        baseGrant({
          id: 'grant-owner-ask',
          requestedBy: 'managed',
          status: 'pending',
        }),
      ],
    });

    const approved = await approveAccountAccess(needs, {
      grantId: 'grant-owner-ask',
    });
    expect(approved.status).toBe('active');
    expect(approved.ready).toBe(true);
    expect(calls).toContain('approve:grant-owner-ask');
    expect(calls.some((call) => call.startsWith('accept:'))).toBe(false);
    expect(JSON.stringify(logs)).not.toContain(agentKey);

    expect(await listManagedAccounts(needs)).toEqual([
      {
        person: owner,
        grantId: 'grant-owner-ask',
        claimedAt: '2026-12-01T10:05:00Z',
      },
    ]);
    // Nothing about the grant, let alone a key, was written to disk.
    expect(context.files.files.size).toBe(0);

    const again = await approveAccountAccess(needs, { person: owner });
    expect(again.ready).toBe(true);
    expect(calls.filter((call) => call.startsWith('approve:'))).toEqual([
      'approve:grant-owner-ask',
    ]);
  });

  test("refuses approving the agent's own request and ended grants", async () => {
    const { needs, grants } = makeHarness({
      initial: [baseGrant({ status: 'pending', requestedBy: 'manager' })],
    });
    await expect(
      approveAccountAccess(needs, { grantId: 'grant-1' })
    ).rejects.toThrow('cannot approve your own request');

    grants.set(
      'grant-1',
      baseGrant({ status: 'expired', requestedBy: 'managed' })
    );
    await expect(
      approveAccountAccess(needs, { grantId: 'grant-1' })
    ).rejects.toThrow('expired');
  });

  test('declines pending person-initiated requests and refuses declining agent-initiated ones', async () => {
    const { needs } = makeHarness({
      initial: [
        baseGrant({
          id: 'g-managed',
          requestedBy: 'managed',
          status: 'pending',
        }),
        baseGrant({
          id: 'g-manager',
          managedUserId: colleague,
          requestedBy: 'manager',
          status: 'pending',
        }),
      ],
    });

    const declined = await declineAccountAccess(needs, {
      grantId: 'g-managed',
    });
    expect(declined.status).toBe('declined');
    expect(declined.ready).toBe(false);

    await expect(
      declineAccountAccess(needs, { grantId: 'g-manager' })
    ).rejects.toThrow('revokeAccountAccess');
  });
});

describe('accountManager capability: you ask first', () => {
  test('claim accepts a legacy approved grant once, then confirms it without accepting again', async () => {
    const { needs, calls } = makeHarness({
      initial: [baseGrant({ status: 'approved', requestedBy: 'manager' })],
    });

    const claimed = await claimAccountAccess(needs, { person: owner });
    expect(claimed.status).toBe('active');
    expect(claimed.ready).toBe(true);

    const repeat = await claimAccountAccess(needs, { grantId: 'grant-1' });
    expect(repeat.ready).toBe(true);
    expect(calls.filter((call) => call.startsWith('accept:'))).toEqual([
      'accept:grant-1',
    ]);
  });

  test('claim on an active grant is ready without calling Macro to change it', async () => {
    const { needs, calls } = makeHarness({
      initial: [baseGrant({ status: 'active' })],
    });
    const claimed = await claimAccountAccess(needs, { person: owner });
    expect(claimed.ready).toBe(true);
    expect(
      calls.filter(
        (call) => call.startsWith('accept:') || call.startsWith('approve:')
      )
    ).toEqual([]);
  });

  test('gives clear guidance when claiming a pending or ended grant', async () => {
    const { needs, grants } = makeHarness({
      initial: [
        baseGrant({ id: 'g-wait', requestedBy: 'manager', status: 'pending' }),
        baseGrant({
          id: 'g-ask',
          managedUserId: colleague,
          requestedBy: 'managed',
          status: 'pending',
        }),
      ],
    });

    await expect(
      claimAccountAccess(needs, { grantId: 'g-wait' })
    ).rejects.toThrow('waiting for');
    await expect(
      claimAccountAccess(needs, { grantId: 'g-ask' })
    ).rejects.toThrow('approveAccountAccess');

    grants.set('g-wait', baseGrant({ id: 'g-wait', status: 'revoked' }));
    await expect(
      claimAccountAccess(needs, { grantId: 'g-wait' })
    ).rejects.toThrow('revoked');
  });

  test('masks unlabelled mak_ keys even if a backend error includes one', async () => {
    const { needs, logs } = makeHarness({
      initial: [baseGrant({ status: 'approved' })],
      acceptError: () => new Error(`failed with ${agentKey}`),
    });

    const thrown = await claimAccountAccess(needs, {
      grantId: 'grant-1',
    }).catch((error: unknown) =>
      error instanceof Error ? error.message : String(error)
    );
    expect(thrown).not.toContain(agentKey);
    expect(thrown).toContain('…[redacted MACRO_API_KEY]');
    expect(JSON.stringify(logs)).not.toContain(agentKey);
  });
});

describe('accountManager capability: revoke', () => {
  test('revoke ends the grant, forgets it, and is safe to repeat', async () => {
    const { needs, grants } = makeHarness({
      initial: [baseGrant({ status: 'active' })],
    });
    await claimAccountAccess(needs, { person: owner });
    expect(await listManagedAccounts(needs)).toHaveLength(1);

    const first = await revokeAccountAccess(needs, { person: owner });
    expect(first).toEqual({
      person: owner,
      grantId: 'grant-1',
      status: 'revoked',
    });
    expect(grants.get('grant-1')?.status).toBe('revoked');
    expect(await listManagedAccounts(needs)).toEqual([]);

    const second = await revokeAccountAccess(needs, { grantId: 'grant-1' });
    expect(second).toEqual({
      person: owner,
      grantId: 'grant-1',
      status: 'revoked',
    });
  });

  test('revoke by person revokes both a shadowing pending grant and the active grant in use', async () => {
    const { needs, grants, calls } = makeHarness({
      initial: [baseGrant({ id: 'grant-active', status: 'active' })],
    });
    await claimAccountAccess(needs, { grantId: 'grant-active' });
    // Newer pending grant shadows the older active grant in `between(owner)`.
    grants.set(
      'grant-pending',
      baseGrant({
        id: 'grant-pending',
        status: 'pending',
        requestedBy: 'manager',
      })
    );
    calls.length = 0;

    const revoked = await revokeAccountAccess(needs, { person: owner });
    expect(revoked).toEqual({
      person: owner,
      grantId: 'grant-active',
      status: 'revoked',
    });
    expect(grants.get('grant-pending')?.status).toBe('revoked');
    expect(grants.get('grant-active')?.status).toBe('revoked');
    expect(await listManagedAccounts(needs)).toEqual([]);
    expect(calls).toContain('revoke:grant-pending');
    expect(calls).toContain('revoke:grant-active');
  });

  test('rejects a GrantTarget with both person and grantId', () => {
    expect(
      GrantTargetSchema.safeParse({ person: owner, grantId: 'grant-1' }).success
    ).toBe(false);
  });
});

describe('accountManager startup cleanup', () => {
  test('removes the tokens runtimes before delegation kept, and nothing else', async () => {
    const context = fakeContext({ start: '2026-12-01T10:00:00Z' });
    const area = context.state.run('account-manager');
    const tokens = context.join(area, 'tokens');
    context.files.seed(
      context.join(tokens, 'abc.json'),
      JSON.stringify({ token: agentKey })
    );
    context.files.seed(context.join(area, 'other.json'), '{}');

    await removeLegacyTokens(context);

    expect(await context.disk.list(tokens)).toEqual([]);
    expect(await context.disk.read(context.join(tokens, 'abc.json'))).toBe(
      undefined
    );
    expect(await context.disk.read(context.join(area, 'other.json'))).toBe(
      '{}'
    );
    // Safe when there is nothing to remove.
    await removeLegacyTokens(context);
  });
});

describe('accountManager relay & managedMacro end-to-end', () => {
  test('passes requested scopes through the relay and turns a scope refusal into a plain error that keeps the access', async () => {
    const fakeMacroServer = Bun.serve({
      hostname: '127.0.0.1',
      port: 0,
      fetch: () =>
        Response.json(
          { message: 'This account manager may not do this.' },
          {
            status: 403,
            headers: { 'x-macro-account-manager-scope': 'mail_read,unknown' },
          }
        ),
    });
    const upstreamBase = `http://127.0.0.1:${fakeMacroServer.port}`;
    const harness = makeHarness({
      initial: [baseGrant({ status: 'approved' })],
      hosts: { auth: `${upstreamBase}/auth` },
      send: (request) => fetch(request),
    });
    const served = new Map([
      [routeName, accountManagerHandler(harness.runtime)],
    ]);
    const relay = startRelay({
      targets: { auth: `${upstreamBase}/auth` },
      speech: `${upstreamBase}/speech`,
      apiKey: 'mak_agent_own_key_0123456789abcdef0123456789',
      local: (name) => served.get(name),
      gate: async () => undefined,
    });

    try {
      const scriptNeeds = {
        accountManager: accountManagerClient({
          relay: async () => ({ url: relay.url, token: relay.token }),
          webAppUrl: async () => 'https://macro.example',
          keyHeader,
          send: (request) => fetch(request),
          trace: harness.context.trace,
          makeMacro: (opts) => new Macro(opts),
        }),
      };

      const asked = await requestAccountAccess(scriptNeeds, {
        person: colleague,
        scopes: ['calendar'],
      });
      expect(asked.scopes).toEqual(['calendar']);

      await claimAccountAccess(scriptNeeds, { person: owner });
      const asOwner = await managedMacro(scriptNeeds, { person: owner });

      await expect(asOwner.users.me()).rejects.toThrow(
        `This needs the \`mail_read\` scope, which ${owner} hasn't granted you. Ask them to add it in Settings → Account Managers, or request it with requestAccountAccess`
      );
      expect(await listManagedAccounts(scriptNeeds)).toHaveLength(1);
      expect(harness.logs.at(-1)).toMatchObject({
        op: 'proxy',
        outcome: 'scope_refused',
      });
    } finally {
      relay.stop();
      fakeMacroServer.stop(true);
    }
  });

  test("proxies with the agent's own key and the grant, drops a script's grant header, and forgets the grant on a confirmed 401", async () => {
    const upstreamRequests: {
      readonly url: string;
      readonly apiKey: string | null;
      readonly grant: string | null;
      readonly auth: string | null;
      readonly cookie: string | null;
      readonly delivery: string | null;
      readonly botToken: string | null;
    }[] = [];
    let upstreamRevoked = false;
    let echoKey = false;

    const fakeMacroServer = Bun.serve({
      hostname: '127.0.0.1',
      port: 0,
      fetch: (request) => {
        const url = new URL(request.url);
        upstreamRequests.push({
          url: url.pathname + url.search,
          apiKey: request.headers.get(keyHeader),
          grant: request.headers.get(accountManagerGrantHeader),
          auth: request.headers.get('authorization'),
          cookie: request.headers.get('cookie'),
          delivery: request.headers.get('x-macro-credential-delivery'),
          botToken: request.headers.get('x-macro-bot-token'),
        });
        if (upstreamRevoked)
          return Response.json({ message: 'invalid grant' }, { status: 401 });
        if (url.pathname.startsWith('/auth/'))
          return Response.json({
            user_id: owner,
            names: [
              {
                id: owner,
                first_name: echoKey ? `Owner ${agentKey}` : 'Owner',
                last_name: 'Person',
              },
            ],
          });
        return Response.json({ ok: true });
      },
    });

    const upstreamBase = `http://127.0.0.1:${fakeMacroServer.port}`;
    const harness = makeHarness({
      initial: [baseGrant({ status: 'approved' })],
      hosts: {
        auth: `${upstreamBase}/auth`,
        storage: `${upstreamBase}/dss`,
      },
      send: (request) => fetch(request),
    });

    const served = new Map([
      [routeName, accountManagerHandler(harness.runtime)],
    ]);
    const relay = startRelay({
      targets: {
        auth: `${upstreamBase}/auth`,
        storage: `${upstreamBase}/dss`,
      },
      speech: `${upstreamBase}/speech`,
      apiKey: agentKey,
      local: (name) => served.get(name),
      gate: async () => undefined,
    });
    const asOwnerUrl = `${relay.url}/local/${routeName}/as/${encodeURIComponent(owner)}`;

    try {
      const client = accountManagerClient({
        relay: async () => ({ url: relay.url, token: relay.token }),
        webAppUrl: async () => 'https://macro.example',
        keyHeader,
        send: (request) => fetch(request),
        trace: harness.context.trace,
        makeMacro: (opts) => new Macro(opts),
      });
      const scriptNeeds = { accountManager: client };

      // Before the grant is active, managedMacro fails cleanly.
      await expect(
        managedMacro(scriptNeeds, { person: owner })
      ).rejects.toThrow('no active account-manager access');

      // A legacy approved grant is accepted over `/local/account-manager/claim`.
      const claimed = await claimAccountAccess(scriptNeeds, { person: owner });
      expect(claimed.status).toBe('active');
      expect(claimed.ready).toBe(true);

      // The script-side Macro client holds only the relay capability.
      const asOwner = await managedMacro(scriptNeeds, { person: owner });
      expect(JSON.stringify(asOwner._client.authConfig)).not.toContain(
        agentKey
      );
      expect(asOwner._client.authConfig).toEqual({
        type: 'user',
        apiKey: relay.token,
      });

      const me = await asOwner.users.me();
      expect(me.id).toBe(owner);
      expect(await me.name()).toBe('Owner Person');
      expect(upstreamRequests.at(-1)).toMatchObject({
        apiKey: agentKey,
        grant: 'grant-1',
        auth: null,
        cookie: null,
        delivery: null,
        botToken: null,
      });

      // Forged auth, bot, cookie, delivery, and grant headers are stripped.
      const forged = await fetch(`${asOwnerUrl}/auth/users/me`, {
        headers: {
          [keyHeader]: relay.token,
          [accountManagerGrantHeader]: 'grant-of-someone-else',
          authorization: 'Bearer forged',
          cookie: 'session=forged',
          'x-macro-credential-delivery': '1',
          'x-macro-bot-token': 'mbot_forged',
        },
      });
      expect(forged.status).toBe(200);
      expect(upstreamRequests.at(-1)).toMatchObject({
        apiKey: agentKey,
        grant: 'grant-1',
        auth: null,
        cookie: null,
        delivery: null,
        botToken: null,
      });

      // On the main relay a script's grant header is dropped: it acts as the agent.
      const plain = await fetch(`${relay.url}/auth/users/me`, {
        headers: {
          [keyHeader]: relay.token,
          [accountManagerGrantHeader]: 'grant-1',
        },
      });
      expect(plain.status).toBe(200);
      expect(upstreamRequests.at(-1)).toMatchObject({
        apiKey: agentKey,
        grant: null,
      });

      // If upstream echoes the agent's key, the proxy scrubs it before returning.
      echoKey = true;
      const echoed = await fetch(`${asOwnerUrl}/auth/users/me`, {
        headers: { [keyHeader]: relay.token },
      });
      const echoedText = await echoed.text();
      expect(echoedText).not.toContain(agentKey);
      expect(echoedText).toContain('…[redacted MACRO_API_KEY]');
      echoKey = false;

      // Path traversal through the proxy is refused (0 upstream hits).
      const beforeTraversal = upstreamRequests.length;
      const proxyHandler = accountManagerHandler(harness.runtime);
      const traversalDirect = await proxyHandler(
        new Request(
          `http://127.0.0.1/local/${routeName}/as/${encodeURIComponent(owner)}/auth/%2e%2e/secret`
        )
      );
      expect(traversalDirect.status).toBe(404);
      const traversalEncodedSlash = await fetch(
        `${asOwnerUrl}/auth/foo%2fbar`,
        {
          headers: { [keyHeader]: relay.token },
        }
      );
      expect(traversalEncodedSlash.status).toBe(404);
      expect(upstreamRequests.length).toBe(beforeTraversal);

      // A legacy token claim via the main relay or the managed proxy is refused with 403.
      const directClaim = await fetch(
        `${relay.url}/storage/account-managers/grant-1/token`,
        { method: 'POST', headers: { [keyHeader]: relay.token } }
      );
      expect(directClaim.status).toBe(403);
      expect(directClaim.headers.get(relayRefusalHeader)).toBe('1');

      const managedClaim = await fetch(
        `${asOwnerUrl}/storage/account-managers/grant-1/token`,
        { method: 'POST', headers: { [keyHeader]: relay.token } }
      );
      expect(managedClaim.status).toBe(403);
      expect(managedClaim.headers.get(relayRefusalHeader)).toBe('1');
      expect(upstreamRequests.length).toBe(beforeTraversal);

      // An operation-level 401 while the grant is still active keeps the grant.
      upstreamRevoked = true;
      const opLevel401 = await fetch(`${asOwnerUrl}/auth/users/me`, {
        headers: { [keyHeader]: relay.token },
      });
      expect(opLevel401.status).toBe(401);
      expect(opLevel401.headers.get(revokedHeader)).toBeNull();
      expect(await listManagedAccounts(scriptNeeds)).toHaveLength(1);

      // Once Macro ends the grant, the 401 clears the cache and says so.
      harness.grants.set(
        'grant-1',
        baseGrant({ id: 'grant-1', status: 'revoked' })
      );
      const revokedResponse = await fetch(`${asOwnerUrl}/auth/users/me`, {
        headers: { [keyHeader]: relay.token },
      });
      expect(revokedResponse.status).toBe(401);
      expect(revokedResponse.headers.get(revokedHeader)).toBe('1');
      expect(await revokedResponse.text()).toContain('revoked');
      expect(await listManagedAccounts(scriptNeeds)).toEqual([]);

      // With no active grant left, the proxy answers 401 without calling upstream.
      const beforeMissing = upstreamRequests.length;
      const missingResponse = await fetch(`${asOwnerUrl}/auth/users/me`, {
        headers: { [keyHeader]: relay.token },
      });
      expect(missingResponse.status).toBe(401);
      expect(missingResponse.headers.get(missingGrantHeader)).toBe('1');
      expect(upstreamRequests.length).toBe(beforeMissing);

      let sdkError: unknown;
      try {
        await asOwner.users.me();
      } catch (error) {
        sdkError = error;
      }
      expect(sdkError).toBeInstanceOf(Error);
      expect(SdkApiErrorSchema.parse(sdkError).status).toBe(401);
      expect(String(sdkError)).toContain('requestAccountAccess');
      expect(String(sdkError)).not.toContain(agentKey);

      // A new grant the person approves is picked up from Macro, uncached.
      harness.grants.set(
        'grant-2',
        baseGrant({ id: 'grant-2', status: 'active' })
      );
      upstreamRevoked = false;
      const refreshed = await managedMacro(scriptNeeds, { person: owner });
      expect((await refreshed.users.me()).id).toBe(owner);
      expect(upstreamRequests.at(-1)).toMatchObject({
        apiKey: agentKey,
        grant: 'grant-2',
      });
    } finally {
      relay.stop();
      fakeMacroServer.stop(true);
    }
  });

  test('handles gzipped binary/JSON without ZlibError, scrubs headers and non-JSON bodies, and preserves 204 null bodies', async () => {
    const binaryPayload = new Uint8Array([0, 1, 2, 3, 255, 128, 64, 32]);
    const gzippedBinary = Bun.gzipSync(binaryPayload);
    const gzippedJson = Bun.gzipSync(
      new TextEncoder().encode(JSON.stringify({ leaked: agentKey }))
    );

    const fakeMacroServer = Bun.serve({
      hostname: '127.0.0.1',
      port: 0,
      fetch: (request) => {
        const { pathname } = new URL(request.url);
        if (pathname === '/dss/gzip-binary')
          return new Response(gzippedBinary, {
            status: 200,
            headers: {
              'content-type': 'application/octet-stream',
              'content-encoding': 'gzip',
              'x-leaked': `key=${agentKey}`,
            },
          });
        if (pathname === '/dss/gzip-json')
          return new Response(gzippedJson, {
            status: 200,
            headers: {
              'content-type': 'application/json',
              'content-encoding': 'gzip',
              location: `https://example.test/?t=${agentKey}`,
            },
          });
        if (pathname === '/dss/no-content-type')
          return new Response(`plain ${agentKey}`, {
            status: 200,
            headers: { 'www-authenticate': `Bearer ${agentKey}` },
          });
        if (pathname === '/dss/xml')
          return new Response(`<doc>${agentKey}</doc>`, {
            status: 200,
            headers: { 'content-type': 'application/xml' },
          });
        if (pathname === '/dss/svg')
          return new Response(`<svg>${agentKey}</svg>`, {
            status: 200,
            headers: { 'content-type': 'image/svg+xml' },
          });
        if (pathname === '/dss/form')
          return new Response(`token=${agentKey}`, {
            status: 200,
            headers: { 'content-type': 'application/x-www-form-urlencoded' },
          });
        if (pathname === '/dss/empty')
          return new Response(null, {
            status: 204,
            headers: { 'x-token-echo': agentKey },
          });
        return Response.json({ ok: true });
      },
    });

    const upstreamBase = `http://127.0.0.1:${fakeMacroServer.port}`;
    const harness = makeHarness({
      initial: [baseGrant({ status: 'active' })],
      hosts: { storage: `${upstreamBase}/dss` },
      send: (request) => fetch(request),
    });

    const served = new Map([
      [routeName, accountManagerHandler(harness.runtime)],
    ]);
    const relay = startRelay({
      targets: { storage: `${upstreamBase}/dss` },
      speech: `${upstreamBase}/speech`,
      apiKey: agentKey,
      local: (name) => served.get(name),
      gate: async () => undefined,
    });

    try {
      const proxyBase = `${relay.url}/local/${routeName}/as/${encodeURIComponent(owner)}/storage`;
      const headers = { [keyHeader]: relay.token };

      // Gzipped binary: no ZlibError, exact bytes preserved, leaked header scrubbed.
      const binRes = await fetch(`${proxyBase}/gzip-binary`, { headers });
      expect(binRes.status).toBe(200);
      expect(new Uint8Array(await binRes.arrayBuffer())).toEqual(binaryPayload);
      expect(binRes.headers.get('x-leaked')).not.toContain(agentKey);
      expect(binRes.headers.get('x-leaked')).toContain(
        '[redacted MACRO_API_KEY]'
      );

      // Gzipped JSON: no ZlibError, body and Location header scrubbed.
      const jsonRes = await fetch(`${proxyBase}/gzip-json`, { headers });
      expect(jsonRes.status).toBe(200);
      expect(await jsonRes.text()).not.toContain(agentKey);
      expect(jsonRes.headers.get('location')).not.toContain(agentKey);

      // Missing content-type, XML, SVG, and form-urlencoded bodies and headers are all scrubbed.
      for (const path of ['/no-content-type', '/xml', '/svg', '/form']) {
        const res = await fetch(`${proxyBase}${path}`, { headers });
        expect(res.status).toBe(200);
        const text = await res.text();
        expect(text).not.toContain(agentKey);
        expect(text).toContain('…[redacted MACRO_API_KEY]');
        expect(res.headers.get('www-authenticate') ?? '').not.toContain(
          agentKey
        );
      }

      // 204 No Content: succeeds cleanly with null body and scrubbed header.
      const emptyRes = await fetch(`${proxyBase}/empty`, { headers });
      expect(emptyRes.status).toBe(204);
      expect(await emptyRes.text()).toBe('');
      expect(emptyRes.headers.get('x-token-echo')).not.toContain(agentKey);
    } finally {
      relay.stop();
      fakeMacroServer.stop(true);
    }
  });
});

describe('relay direct-claim defense', () => {
  test('blocks URL-encoded, uppercase, and alternate-service direct claim paths', async () => {
    const relay = startRelay({
      targets: {
        storage: 'https://storage.test/dss',
        properties: 'https://storage.test/dss',
        search: 'https://storage.test/dss',
      },
      speech: 'https://speech.test',
      apiKey: 'mak_agent_key',
      gate: async () => undefined,
    });
    try {
      for (const path of [
        '/storage/account-managers/1234/token',
        '/properties/account-managers/1234/token',
        '/search/account-managers/1234/token',
        '/storage/Account-Managers/1234/Token',
        '/storage/account-managers/1234/%74oken',
        '/storage//account-managers//1234//token',
      ]) {
        const res = await fetch(`${relay.url}${path}`, {
          method: 'POST',
          headers: { [keyHeader]: relay.token },
        });
        expect(res.status).toBe(403);
      }
    } finally {
      relay.stop();
    }
  });
});
