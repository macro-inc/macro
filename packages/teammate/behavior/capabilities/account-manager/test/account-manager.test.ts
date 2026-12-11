import 'temporal-polyfill/global';
import { describe, expect, test } from 'bun:test';
import { createHash } from 'node:crypto';
import { Macro } from '@macro-inc/sdk';
import { fakeContext } from '../../../../testing/index.ts';
import { scrub } from '../../../agent/pi/scrub.ts';
import {
  keyHeader,
  relayRefusalHeader,
  startRelay,
} from '../../../context/relay.ts';
import { MacroUserId } from '../../../context/user-id.ts';
import { accountManagerClient, accountManagerHandler } from '../bridge.ts';
import {
  expiredHeader,
  missingTokenHeader,
  revokedHeader,
  routeName,
} from '../config.ts';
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
import { tokenStore } from '../store.ts';
import { GrantTargetSchema, SdkApiErrorSchema } from '../wire.ts';

const owner = MacroUserId.parse('macro|owner@example.com');
const colleague = MacroUserId.parse('macro|colleague@example.com');
const agent = MacroUserId.parse('macro|agent@example.com');
const secretToken =
  'mak_0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef';
const secondSecretToken =
  'mak_fedcba9876543210fedcba9876543210fedcba9876543210fedcba9876543210';

const sha256 = (value: string): string =>
  createHash('sha256').update(value).digest('hex');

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
    readonly tokens?: Readonly<Record<string, string>>;
    readonly hosts?: Readonly<Record<string, string>>;
    readonly send?: (request: Request) => Promise<Response>;
    readonly claimError?: (grantId: string) => Error | undefined;
    readonly failByIdAfterClaim?: boolean;
  } = {}
) => {
  const context = fakeContext({ start: '2026-12-01T10:00:00Z' });
  const grants = new Map<string, GrantSnapshot>(
    (over.initial ?? []).map((grant) => [grant.id, grant])
  );
  const logs: AccountManagerLogEntry[] = [];
  const calls: string[] = [];
  let nextId = grants.size + 1;
  let claimedOnce = false;
  const tokens: Record<string, string> = {
    'grant-1': secretToken,
    ...(over.tokens ?? {}),
  };

  const store = tokenStore({
    disk: context.disk,
    directory: context.join(context.state.run('account-manager'), 'tokens'),
    join: context.join,
    hash: sha256,
  });

  const latestBetween = (person: string): GrantSnapshot | undefined =>
    [...grants.values()]
      .filter((grant) => grant.managedUserId === person)
      .at(-1);

  const backend: AccountManagerBackend = {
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
      if (over.failByIdAfterClaim === true && claimedOnce)
        throw new Error('transient 503 after claim');
      return grants.get(grantId);
    },
    approve: async (grantId) => {
      calls.push(`approve:${grantId}`);
      const current = grants.get(grantId);
      if (current === undefined) throw new Error('not found');
      grants.set(grantId, { ...current, status: 'approved' });
    },
    decline: async (grantId) => {
      calls.push(`decline:${grantId}`);
      const current = grants.get(grantId);
      if (current === undefined) throw new Error('not found');
      grants.set(grantId, { ...current, status: 'declined' });
    },
    claimToken: async (grantId) => {
      calls.push(`claimToken:${grantId}`);
      const fail = over.claimError?.(grantId);
      if (fail !== undefined) throw fail;
      const current = grants.get(grantId);
      if (current === undefined || current.status !== 'approved')
        throw new Error('conflict: cannot claim');
      claimedOnce = true;
      grants.set(grantId, {
        ...current,
        status: 'active',
        claimedAt: '2026-12-01T10:05:00Z',
      });
      return tokens[grantId] ?? secretToken;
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
    store,
    hosts: async () => ({
      storage: 'https://storage.test/dss',
      email: 'https://email.test/email',
      ...(over.hosts ?? {}),
    }),
    send:
      over.send ?? (async () => Response.json({ ok: true }, { status: 200 })),
    clock: context.clock,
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
    hasToken: (person: string) => runtime.hasToken(person),
    macroFor: async () => {
      throw new Error('use relay test for managedMacro');
    },
  };

  return {
    context,
    grants,
    store,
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

  test('status drops a stale local token when Macro reports the grant was revoked', async () => {
    const { needs, store, grants } = makeHarness({
      initial: [baseGrant({ status: 'approved', requestedBy: 'manager' })],
    });
    await claimAccountAccess(needs, { person: owner });
    expect(await store.get(owner)).toBeDefined();

    grants.set('grant-1', baseGrant({ status: 'revoked' }));
    const checked = await accountAccessStatus(needs, { person: owner });
    expect(checked?.status).toBe('revoked');
    expect(checked?.ready).toBe(false);
    expect(await store.get(owner)).toBeUndefined();
    expect(await listManagedAccounts(needs)).toEqual([]);
  });
});

describe('accountManager capability: expired access', () => {
  const lapsed = baseGrant({
    status: 'expired',
    expiresAt: '2026-12-31T10:05:00Z',
    claimedAt: '2026-12-01T10:05:00Z',
  });

  const claimedHarness = async () => {
    const harness = makeHarness({
      initial: [baseGrant({ status: 'approved', requestedBy: 'manager' })],
    });
    await claimAccountAccess(harness.needs, { person: owner });
    harness.grants.set('grant-1', lapsed);
    return harness;
  };

  test('status keeps the token of lapsed access and says it expired', async () => {
    const { needs, store } = await claimedHarness();

    const checked = await accountAccessStatus(needs, { person: owner });

    expect(checked?.status).toBe('expired');
    expect(checked?.accessExpired).toBe(true);
    expect(checked?.ready).toBe(false);
    expect(await store.get(owner)).toBeDefined();
  });

  test('claiming lapsed access asks for a renewal', async () => {
    const { needs } = await claimedHarness();

    await expect(claimAccountAccess(needs, { person: owner })).rejects.toThrow(
      /expired.*renew/
    );
  });

  test('a 401 on lapsed access keeps the token and says to renew', async () => {
    const harness = makeHarness({
      initial: [baseGrant({ status: 'approved', requestedBy: 'manager' })],
      send: async () =>
        Response.json({ message: 'invalid api key' }, { status: 401 }),
    });
    await claimAccountAccess(harness.needs, { person: owner });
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
    expect(await harness.store.get(owner)).toBeDefined();

    // Once renewed, the same stored token is ready again.
    harness.grants.set('grant-1', { ...lapsed, status: 'active' });
    const renewed = await accountAccessStatus(harness.needs, { person: owner });
    expect(renewed?.ready).toBe(true);
    expect(renewed?.accessExpired).toBe(false);
  });

  test('an unclaimed request that expired is not lapsed access', async () => {
    const { needs } = makeHarness({
      initial: [baseGrant({ status: 'expired' })],
    });

    const checked = await accountAccessStatus(needs, { person: owner });

    expect(checked?.accessExpired).toBe(false);
  });
});

describe('accountManager capability: Flow (a) owner-initiated request', () => {
  test('approves and claims once, stores token privately, never leaks token, and is idempotent on repeat', async () => {
    const { needs, store, logs, calls } = makeHarness({
      initial: [
        baseGrant({
          id: 'grant-owner-ask',
          requestedBy: 'managed',
          status: 'pending',
        }),
      ],
      tokens: { 'grant-owner-ask': secretToken },
    });

    const approved = await approveAccountAccess(needs, {
      grantId: 'grant-owner-ask',
    });
    expect(approved.status).toBe('active');
    expect(approved.ready).toBe(true);
    expect(JSON.stringify(approved)).not.toContain(secretToken);
    expect(JSON.stringify(logs)).not.toContain(secretToken);

    const listed = await listManagedAccounts(needs);
    expect(listed).toEqual([
      {
        person: owner,
        grantId: 'grant-owner-ask',
        claimedAt: '2026-12-01T10:00:00Z',
      },
    ]);
    expect(JSON.stringify(listed)).not.toContain(secretToken);
    expect((await store.get(owner))?.token).toBe(secretToken);

    // Repeating approve on an already-active locally stored grant is idempotent and does not re-claim.
    const again = await approveAccountAccess(needs, { person: owner });
    expect(again.ready).toBe(true);
    expect(calls.filter((call) => call.startsWith('claimToken:'))).toEqual([
      'claimToken:grant-owner-ask',
    ]);
  });

  test('refuses approving agent-initiated pending requests, expired grants, and active grants missing a local token', async () => {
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

    grants.set(
      'grant-1',
      baseGrant({ status: 'active', requestedBy: 'managed' })
    );
    await expect(
      approveAccountAccess(needs, { grantId: 'grant-1' })
    ).rejects.toThrow('not stored here');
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

describe('accountManager capability: Flow (b) owner-approved agent request', () => {
  test('claims once after owner approval, is idempotent, and never leaks the token', async () => {
    const { needs, store, logs, calls } = makeHarness({
      initial: [baseGrant({ status: 'approved', requestedBy: 'manager' })],
    });

    const claimed = await claimAccountAccess(needs, { person: owner });
    expect(claimed.status).toBe('active');
    expect(claimed.ready).toBe(true);
    expect(JSON.stringify(claimed)).not.toContain(secretToken);
    expect(JSON.stringify(logs)).not.toContain(secretToken);
    expect((await store.get(owner))?.token).toBe(secretToken);

    const repeat = await claimAccountAccess(needs, { grantId: 'grant-1' });
    expect(repeat.ready).toBe(true);
    expect(calls.filter((call) => call.startsWith('claimToken:'))).toEqual([
      'claimToken:grant-1',
    ]);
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
});

describe('accountManager capability: revoke & store security', () => {
  test('revoke ends the grant, drops the stored token, and is safe to repeat', async () => {
    const { needs, store } = makeHarness({
      initial: [baseGrant({ status: 'approved' })],
    });
    await claimAccountAccess(needs, { person: owner });
    expect(await store.get(owner)).toBeDefined();

    const first = await revokeAccountAccess(needs, { person: owner });
    expect(first).toEqual({
      person: owner,
      grantId: 'grant-1',
      status: 'revoked',
      tokenRemoved: true,
    });
    expect(await store.get(owner)).toBeUndefined();

    const second = await revokeAccountAccess(needs, { grantId: 'grant-1' });
    expect(second).toEqual({
      person: owner,
      grantId: 'grant-1',
      status: 'revoked',
      tokenRemoved: false,
    });
  });

  test('token store ignores corrupt files, preserves newer grant on conditional remove, and feeds transcript scrubber', async () => {
    const { context, store } = makeHarness();
    const dir = context.join(context.state.run('account-manager'), 'tokens');

    context.disk.seed(`${dir}/corrupt.json`, '{not json');
    context.disk.seed(`${dir}/wrong.json`, JSON.stringify({ version: 2 }));
    expect(await store.list()).toEqual([]);

    await store.put({
      grantId: 'grant-new',
      person: owner,
      token: secretToken,
      claimedAt: '2026-12-01T10:05:00Z',
    });
    // Conditional removal for an older grant id does not clobber the newer token.
    expect(await store.remove(owner, 'grant-old')).toBe(false);
    expect((await store.get(owner))?.grantId).toBe('grant-new');

    // Held secrets scrub the exact token from committed transcripts.
    const secrets = await store.secrets();
    expect(secrets).toEqual([
      { name: 'ACCOUNT_MANAGER_TOKEN', value: secretToken },
    ]);
    const scrubbed = scrub(
      { type: 'text', text: `leaked ${secretToken} here` },
      { secrets, hash: () => 'h' }
    );
    expect(JSON.stringify(scrubbed.entry)).not.toContain(secretToken);
    expect(scrubbed.redactions).toBe(1);
  });

  test('masks unlabelled real mak_<64-hex> tokens even if a backend error includes one', async () => {
    const { needs, logs } = makeHarness({
      initial: [baseGrant({ status: 'approved' })],
      claimError: () => new Error(`failed with ${secretToken}`),
    });

    const thrown = await claimAccountAccess(needs, {
      grantId: 'grant-1',
    }).catch((error: unknown) =>
      error instanceof Error ? error.message : String(error)
    );
    expect(thrown).not.toContain(secretToken);
    expect(thrown).toContain('…[redacted ACCOUNT_MANAGER_TOKEN]');
    expect(JSON.stringify(logs)).not.toContain(secretToken);
  });

  test('persists the one-time token immediately even if a post-claim refresh GET fails', async () => {
    const { needs, store } = makeHarness({
      initial: [baseGrant({ status: 'approved', requestedBy: 'manager' })],
      failByIdAfterClaim: true,
    });

    const claimed = await claimAccountAccess(needs, { grantId: 'grant-1' });
    expect(claimed.status).toBe('active');
    expect(claimed.ready).toBe(true);
    expect((await store.get(owner))?.token).toBe(secretToken);
  });

  test('revoke does not rely on a post-revoke GET before dropping the local token', async () => {
    const { needs, store, calls } = makeHarness({
      initial: [baseGrant({ status: 'approved' })],
    });
    await claimAccountAccess(needs, { person: owner });
    calls.length = 0;

    const revoked = await revokeAccountAccess(needs, { person: owner });
    expect(revoked.tokenRemoved).toBe(true);
    expect(await store.get(owner)).toBeUndefined();
    expect(calls).toEqual([`between:${owner}`, 'revoke:grant-1']);
  });

  test('revoke by person revokes both a shadowing pending grant and the locally active grant', async () => {
    const { needs, grants, store, calls } = makeHarness({
      initial: [baseGrant({ id: 'grant-active', status: 'approved' })],
      tokens: { 'grant-active': secretToken },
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
      tokenRemoved: true,
    });
    expect(grants.get('grant-pending')?.status).toBe('revoked');
    expect(grants.get('grant-active')?.status).toBe('revoked');
    expect(await store.get(owner)).toBeUndefined();
    expect(calls).toContain('revoke:grant-pending');
    expect(calls).toContain('revoke:grant-active');
  });

  test('retains a claimed one-time token in memory when store.put fails and persists on retry without re-claiming', async () => {
    const context = fakeContext({ start: '2026-12-01T10:00:00Z' });
    let failWrites = true;
    const flakyDisk = {
      ...context.disk,
      write: async (path: string, text: string) => {
        if (failWrites) throw new Error('ENOSPC: disk full');
        return context.disk.write(path, text);
      },
    };
    const store = tokenStore({
      disk: flakyDisk,
      directory: context.join(context.state.run('account-manager'), 'tokens'),
      join: context.join,
      hash: sha256,
    });
    let current = baseGrant({ id: 'grant-1', status: 'approved' });
    let claimCount = 0;
    const runtime = accountManagerRuntime({
      backend: {
        askToManage: async () => current,
        between: async () => current,
        byId: async (id) => (id === current.id ? current : undefined),
        approve: async () => undefined,
        decline: async () => undefined,
        claimToken: async () => {
          claimCount += 1;
          current = {
            ...current,
            status: 'active',
            claimedAt: '2026-12-01T10:05:00Z',
          };
          return secretToken;
        },
        revoke: async () => 'revoked',
      },
      store,
      hosts: async () => ({}),
      send: async () => Response.json({ ok: true }),
      clock: context.clock,
      trace: context.trace,
      log: () => undefined,
    });
    const needs = {
      accountManager: {
        request: (p: string) => runtime.request(p),
        status: (t: Parameters<typeof runtime.status>[0]) => runtime.status(t),
        list: () => runtime.list(),
        approve: (t: Parameters<typeof runtime.approve>[0]) =>
          runtime.approve(t),
        claim: (t: Parameters<typeof runtime.claim>[0]) => runtime.claim(t),
        decline: (t: Parameters<typeof runtime.decline>[0]) =>
          runtime.decline(t),
        revoke: (t: Parameters<typeof runtime.revoke>[0]) => runtime.revoke(t),
        hasToken: (p: string) => runtime.hasToken(p),
        macroFor: async () => {
          throw new Error('unused');
        },
      },
    };

    // First claim consumes the one-time token on Macro, then fails on disk write.
    await expect(claimAccountAccess(needs, { person: owner })).rejects.toThrow(
      'ENOSPC'
    );
    expect(claimCount).toBe(1);
    expect(await store.get(owner)).toBeUndefined();

    // Once disk recovers, retrying claimAccountAccess persists the buffered token without re-claiming.
    failWrites = false;
    const recovered = await claimAccountAccess(needs, { person: owner });
    expect(recovered.status).toBe('active');
    expect(recovered.ready).toBe(true);
    expect(claimCount).toBe(1);
    expect((await store.get(owner))?.token).toBe(secretToken);
  });

  test('serializes store removal vs replacement and rejects GrantTarget with both person and grantId', async () => {
    const { store, needs, grants } = makeHarness({
      initial: [
        baseGrant({ id: 'grant-old', status: 'approved' }),
        baseGrant({ id: 'grant-new', status: 'approved' }),
      ],
      tokens: {
        'grant-old': secretToken,
        'grant-new': secondSecretToken,
      },
    });
    // Claim grant-new first; a delayed claim for grant-old must not overwrite it.
    await claimAccountAccess(needs, { grantId: 'grant-new' });
    expect((await store.get(owner))?.grantId).toBe('grant-new');
    await expect(
      claimAccountAccess(needs, { grantId: 'grant-old' })
    ).rejects.toThrow('superseded');
    expect((await store.get(owner))?.grantId).toBe('grant-new');
    expect((await store.get(owner))?.token).toBe(secondSecretToken);

    // Concurrent remove(old) + put(new) never deletes the new token.
    await Promise.all([
      store.remove(owner, 'grant-old'),
      store.put({
        grantId: 'grant-new',
        person: owner,
        token: secondSecretToken,
        claimedAt: '2026-12-01T10:10:00Z',
      }),
    ]);
    expect((await store.get(owner))?.grantId).toBe('grant-new');

    // GrantTargetSchema rejects ambiguous objects specifying both person and grantId.
    expect(
      GrantTargetSchema.safeParse({ person: owner, grantId: 'grant-new' })
        .success
    ).toBe(false);
    expect(grants.get('grant-new')?.status).toBe('active');
  });
});

describe('accountManager relay & managedMacro end-to-end', () => {
  test('passes requested scopes through the relay and turns a scope refusal into a plain error that keeps the token', async () => {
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

  test('proxies Macro SDK calls with the managed token, never exposes the token to scripts, scrubs echoed tokens, and drops on 401', async () => {
    const upstreamRequests: {
      readonly url: string;
      readonly apiKey: string | null;
      readonly auth: string | null;
      readonly cookie: string | null;
      readonly delivery: string | null;
      readonly botToken: string | null;
    }[] = [];
    let upstreamRevoked = false;
    let echoToken = false;

    const fakeMacroServer = Bun.serve({
      hostname: '127.0.0.1',
      port: 0,
      fetch: (request) => {
        const url = new URL(request.url);
        upstreamRequests.push({
          url: url.pathname + url.search,
          apiKey: request.headers.get(keyHeader),
          auth: request.headers.get('authorization'),
          cookie: request.headers.get('cookie'),
          delivery: request.headers.get('x-macro-credential-delivery'),
          botToken: request.headers.get('x-macro-bot-token'),
        });
        if (upstreamRevoked)
          return Response.json({ message: 'invalid api key' }, { status: 401 });
        if (url.pathname.startsWith('/auth/'))
          return Response.json({
            user_id: owner,
            names: [
              {
                id: owner,
                first_name: echoToken ? `Owner ${secretToken}` : 'Owner',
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
      tokens: {
        'grant-1': secretToken,
        'grant-2': secondSecretToken,
      },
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
      apiKey: 'mak_agent_own_key_0123456789abcdef0123456789',
      local: (name) => served.get(name),
      gate: async () => undefined,
    });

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

      // Before claiming, managedMacro fails cleanly with no stored token.
      await expect(
        managedMacro(scriptNeeds, { person: owner })
      ).rejects.toThrow('no stored account-manager access');

      // Script claims over `/local/account-manager/claim`: never receives the token.
      const claimed = await claimAccountAccess(scriptNeeds, { person: owner });
      expect(claimed.status).toBe('active');
      expect(claimed.ready).toBe(true);
      expect(JSON.stringify(claimed)).not.toContain(secretToken);

      // Script constructs a Macro SDK client acting as the managed account.
      const asOwner = await managedMacro(scriptNeeds, { person: owner });
      // The script-side Macro client holds ONLY the ephemeral relay token, never the managed token.
      expect(JSON.stringify(asOwner._client.authConfig)).not.toContain(
        secretToken
      );
      expect(asOwner._client.authConfig).toEqual({
        type: 'user',
        apiKey: relay.token,
      });

      const me = await asOwner.users.me();
      expect(me.id).toBe(owner);
      expect(await me.name()).toBe('Owner Person');
      expect(upstreamRequests.at(-1)).toMatchObject({
        apiKey: secretToken,
        auth: null,
        cookie: null,
        delivery: null,
        botToken: null,
      });

      // Even if a script sends forged auth/bot/cookie/delivery headers to the proxy, they are stripped.
      const forged = await fetch(
        `${relay.url}/local/${routeName}/as/${encodeURIComponent(owner)}/auth/users/me`,
        {
          headers: {
            [keyHeader]: relay.token,
            authorization: 'Bearer forged',
            cookie: 'session=forged',
            'x-macro-credential-delivery': '1',
            'x-macro-bot-token': 'mbot_forged',
          },
        }
      );
      expect(forged.status).toBe(200);
      expect(upstreamRequests.at(-1)).toMatchObject({
        apiKey: secretToken,
        auth: null,
        cookie: null,
        delivery: null,
        botToken: null,
      });

      // Even if upstream echoes the managed token in JSON, the proxy scrubs it before returning.
      echoToken = true;
      const echoed = await fetch(
        `${relay.url}/local/${routeName}/as/${encodeURIComponent(owner)}/auth/users/me`,
        { headers: { [keyHeader]: relay.token } }
      );
      const echoedText = await echoed.text();
      expect(echoedText).not.toContain(secretToken);
      expect(echoedText).toContain('…[redacted ACCOUNT_MANAGER_TOKEN]');
      echoToken = false;

      // Path traversal through the proxy reaches hasPathTraversal and is refused (0 upstream hits).
      const beforeTraversal = upstreamRequests.length;
      const proxyHandler = accountManagerHandler(harness.runtime);
      const traversalDirect = await proxyHandler(
        new Request(
          `http://127.0.0.1/local/${routeName}/as/${encodeURIComponent(owner)}/auth/%2e%2e/secret`
        )
      );
      expect(traversalDirect.status).toBe(404);
      const traversalEncodedSlash = await fetch(
        `${relay.url}/local/${routeName}/as/${encodeURIComponent(owner)}/auth/foo%2fbar`,
        { headers: { [keyHeader]: relay.token } }
      );
      expect(traversalEncodedSlash.status).toBe(404);
      expect(upstreamRequests.length).toBe(beforeTraversal);

      // Direct claimToken via both the main relay AND the managed proxy is refused with 403.
      const directClaim = await fetch(
        `${relay.url}/storage/account-managers/grant-1/token`,
        { method: 'POST', headers: { [keyHeader]: relay.token } }
      );
      expect(directClaim.status).toBe(403);
      expect(directClaim.headers.get(relayRefusalHeader)).toBe('1');

      const managedClaim = await fetch(
        `${relay.url}/local/${routeName}/as/${encodeURIComponent(owner)}/storage/account-managers/grant-1/token`,
        { method: 'POST', headers: { [keyHeader]: relay.token } }
      );
      expect(managedClaim.status).toBe(403);
      expect(managedClaim.headers.get(relayRefusalHeader)).toBe('1');
      expect(upstreamRequests.length).toBe(beforeTraversal);

      // Operation-level 401 while the grant is STILL active keeps the stored token intact.
      upstreamRevoked = true;
      const opLevel401 = await fetch(
        `${relay.url}/local/${routeName}/as/${encodeURIComponent(owner)}/auth/users/me`,
        { headers: { [keyHeader]: relay.token } }
      );
      expect(opLevel401.status).toBe(401);
      expect(opLevel401.headers.get(revokedHeader)).toBeNull();
      expect(await listManagedAccounts(scriptNeeds)).toHaveLength(1);

      // Once Macro actually revokes the grant, the 401 drops the stored token and sets revokedHeader.
      harness.grants.set(
        'grant-1',
        baseGrant({ id: 'grant-1', status: 'revoked' })
      );
      const revokedResponse = await fetch(
        `${relay.url}/local/${routeName}/as/${encodeURIComponent(owner)}/auth/users/me`,
        { headers: { [keyHeader]: relay.token } }
      );
      expect(revokedResponse.status).toBe(401);
      expect(revokedResponse.headers.get(revokedHeader)).toBe('1');
      expect(await revokedResponse.text()).toContain('revoked');
      expect(await listManagedAccounts(scriptNeeds)).toEqual([]);

      // Calling through the existing SDK handle after token drop gets a clear missing-token 401.
      const missingResponse = await fetch(
        `${relay.url}/local/${routeName}/as/${encodeURIComponent(owner)}/auth/users/me`,
        { headers: { [keyHeader]: relay.token } }
      );
      expect(missingResponse.status).toBe(401);
      expect(missingResponse.headers.get(missingTokenHeader)).toBe('1');

      let sdkError: unknown;
      try {
        await asOwner.users.me();
      } catch (error) {
        sdkError = error;
      }
      expect(sdkError).toBeInstanceOf(Error);
      expect(SdkApiErrorSchema.parse(sdkError).status).toBe(401);
      expect(String(sdkError)).toContain('requestAccountAccess');
      expect(String(sdkError)).not.toContain(secretToken);

      // Recover by claiming a fresh approved grant through the real claimAccountAccess capability.
      harness.grants.set(
        'grant-2',
        baseGrant({ id: 'grant-2', status: 'approved' })
      );
      const claimedFresh = await claimAccountAccess(scriptNeeds, {
        person: owner,
      });
      expect(claimedFresh.grantId).toBe('grant-2');
      expect(claimedFresh.ready).toBe(true);
      upstreamRevoked = false;
      const refreshed = await managedMacro(scriptNeeds, { person: owner });
      expect((await refreshed.users.me()).id).toBe(owner);
      expect(upstreamRequests.at(-1)?.apiKey).toBe(secondSecretToken);
    } finally {
      relay.stop();
      fakeMacroServer.stop(true);
    }
  });

  test('handles gzipped binary/JSON without ZlibError, scrubs headers and non-JSON bodies, and preserves 204 null bodies', async () => {
    const binaryPayload = new Uint8Array([0, 1, 2, 3, 255, 128, 64, 32]);
    const gzippedBinary = Bun.gzipSync(binaryPayload);
    const gzippedJson = Bun.gzipSync(
      new TextEncoder().encode(JSON.stringify({ leaked: secretToken }))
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
              'x-leaked': `key=${secretToken}`,
            },
          });
        if (pathname === '/dss/gzip-json')
          return new Response(gzippedJson, {
            status: 200,
            headers: {
              'content-type': 'application/json',
              'content-encoding': 'gzip',
              location: `https://example.test/?t=${secretToken}`,
            },
          });
        if (pathname === '/dss/no-content-type')
          return new Response(`plain ${secretToken}`, {
            status: 200,
            headers: { 'www-authenticate': `Bearer ${secretToken}` },
          });
        if (pathname === '/dss/xml')
          return new Response(`<doc>${secretToken}</doc>`, {
            status: 200,
            headers: { 'content-type': 'application/xml' },
          });
        if (pathname === '/dss/svg')
          return new Response(`<svg>${secretToken}</svg>`, {
            status: 200,
            headers: { 'content-type': 'image/svg+xml' },
          });
        if (pathname === '/dss/form')
          return new Response(`token=${secretToken}`, {
            status: 200,
            headers: { 'content-type': 'application/x-www-form-urlencoded' },
          });
        if (pathname === '/dss/empty')
          return new Response(null, {
            status: 204,
            headers: { 'x-token-echo': secretToken },
          });
        return Response.json({ ok: true });
      },
    });

    const upstreamBase = `http://127.0.0.1:${fakeMacroServer.port}`;
    const harness = makeHarness({
      hosts: { storage: `${upstreamBase}/dss` },
      send: (request) => fetch(request),
    });
    await harness.store.put({
      grantId: 'grant-1',
      person: owner,
      token: secretToken,
      claimedAt: '2026-12-01T10:00:00Z',
    });

    const served = new Map([
      [routeName, accountManagerHandler(harness.runtime)],
    ]);
    const relay = startRelay({
      targets: { storage: `${upstreamBase}/dss` },
      speech: `${upstreamBase}/speech`,
      apiKey: 'mak_agent_own_key_0123456789abcdef0123456789',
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
      expect(binRes.headers.get('x-leaked')).not.toContain(secretToken);
      expect(binRes.headers.get('x-leaked')).toContain(
        '[redacted ACCOUNT_MANAGER_TOKEN]'
      );

      // Gzipped JSON: no ZlibError, body and Location header scrubbed.
      const jsonRes = await fetch(`${proxyBase}/gzip-json`, { headers });
      expect(jsonRes.status).toBe(200);
      expect(await jsonRes.text()).not.toContain(secretToken);
      expect(jsonRes.headers.get('location')).not.toContain(secretToken);

      // Missing content-type, XML, SVG, and form-urlencoded bodies and headers are all scrubbed.
      for (const path of ['/no-content-type', '/xml', '/svg', '/form']) {
        const res = await fetch(`${proxyBase}${path}`, { headers });
        expect(res.status).toBe(200);
        const text = await res.text();
        expect(text).not.toContain(secretToken);
        expect(text).toContain('…[redacted ACCOUNT_MANAGER_TOKEN]');
        expect(res.headers.get('www-authenticate') ?? '').not.toContain(
          secretToken
        );
      }

      // 204 No Content: succeeds cleanly with null body and scrubbed header.
      const emptyRes = await fetch(`${proxyBase}/empty`, { headers });
      expect(emptyRes.status).toBe(204);
      expect(await emptyRes.text()).toBe('');
      expect(emptyRes.headers.get('x-token-echo')).not.toContain(secretToken);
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
