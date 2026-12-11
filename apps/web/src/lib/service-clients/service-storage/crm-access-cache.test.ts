import { prepareResponseObservers } from '@core/util/response-observers';
import {
  type CacheAuthority,
  type CacheAuthorityHost,
  StaleCacheAuthorityError,
} from '@graphql-cache/authority';
import { createNoopCacheHost } from '@graphql-cache/host/noop-host';
import { cacheSessionGeneration } from '@graphql-cache/session-generation';
import { teamKeys } from '@queries/team/keys';
import { onlineManager } from '@tanstack/solid-query';
import { err, ok } from 'neverthrow';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';

const mocks = vi.hoisted(() => ({
  auth: vi.fn(),
  proof: vi.fn(),
  retire: vi.fn(),
  retireUnshown: vi.fn(),
  readAgain: vi.fn(),
  refetch: vi.fn(),
  cancel: vi.fn(),
  shownTeam: vi.fn(),
}));
vi.mock('@queries/auth/user-info', () => ({
  fetchUserInfo: mocks.auth,
}));
vi.mock('./client', () => ({ dssFetch: mocks.proof }));
vi.mock('@queries/client', () => ({
  queryPersistence: {
    retire: mocks.retire,
    retireUnshown: mocks.retireUnshown,
    readAgain: mocks.readAgain,
  },
  queryClient: {
    refetchQueries: mocks.refetch,
    cancelQueries: mocks.cancel,
    getQueryData: mocks.shownTeam,
  },
}));
vi.mock('@core/constant/servers', () => ({
  SERVER_HOSTS: {
    'document-storage-service': 'http://localhost/dss',
    'email-service': 'http://localhost/email',
    'agent-harness': 'http://localhost/agent',
  },
}));

import { crmAccessAuthority } from './crm-access-authority';
import {
  initializeCrmCacheOwner,
  installCrmCacheHost,
  setCrmAccessSession,
} from './crm-access-cache';
import type { CrmMemberAccessResponse } from './generated/schemas/crmMemberAccessResponse';

const TEAM = '00000000-0000-4000-8000-000000000001';
function owner(
  policy: string | null = null,
  visibilityRevision: number | null = null
) {
  let state: CacheAuthority = {
    identity: 'profile',
    account: 'viewer',
    generation: crypto.randomUUID(),
    policy,
    visibilityRevision,
    ready: policy !== null,
  };
  const listeners = new Set<(value: CacheAuthority) => void>();
  const authority: CacheAuthorityHost = {
    current: async () => state,
    snapshot: () => state,
    onChanged(listener) {
      listeners.add(listener);
      return () => {
        listeners.delete(listener);
      };
    },
    async transition(expected, policy, nextRev = null) {
      if (expected !== state.generation) throw new StaleCacheAuthorityError();
      const sameTeamAllowed =
        state.policy === policy && policy.endsWith(':allowed');
      if (
        sameTeamAllowed &&
        state.visibilityRevision != null &&
        nextRev != null &&
        nextRev < state.visibilityRevision
      )
        throw new StaleCacheAuthorityError();
      const effectiveRev = policy.endsWith(':allowed')
        ? (nextRev ??
          (sameTeamAllowed ? (state.visibilityRevision ?? null) : null))
        : null;
      const visibilityLost =
        sameTeamAllowed &&
        effectiveRev != null &&
        (state.visibilityRevision != null
          ? effectiveRev > state.visibilityRevision
          : state.ready && effectiveRev > 0);
      const generationChanged =
        (state.policy !== policy &&
          (state.policy !== null || policy.endsWith(':denied'))) ||
        visibilityLost;
      const stateChanged =
        generationChanged ||
        !state.ready ||
        state.policy !== policy ||
        (state.visibilityRevision ?? null) !== effectiveRev;
      state = {
        ...state,
        policy,
        visibilityRevision: effectiveRev,
        ready: true,
        generation: generationChanged ? crypto.randomUUID() : state.generation,
      };
      if (stateChanged) for (const listener of listeners) listener(state);
      return {
        authority: state,
        revision: '0',
        affectedOps: [],
        changed: generationChanged,
      };
    },
  };
  const host = { ...createNoopCacheHost(), disabled: false, authority };
  installCrmCacheHost(host);
  return host;
}
const allowed = (visibility_revision: number | null = 0) =>
  ok<CrmMemberAccessResponse, never>({
    team_id: TEAM,
    allowed: true,
    visibility_revision,
  });
beforeEach(() => {
  mocks.auth.mockReset();
  mocks.proof.mockReset();
  mocks.retire.mockReset();
  mocks.refetch.mockReset();
  mocks.cancel.mockReset();
  mocks.retire.mockResolvedValue(undefined);
  mocks.refetch.mockResolvedValue(undefined);
  mocks.cancel.mockResolvedValue(undefined);
  mocks.retireUnshown.mockReset().mockReturnValue({
    shown: [],
    retired: 0,
    pruned: Promise.resolve(),
  });
  mocks.readAgain
    .mockReset()
    .mockResolvedValue({ kept: 0, refused: 0, retired: 0 });
  mocks.shownTeam.mockReset().mockReturnValue(undefined);
});
afterEach(async () => {
  crmAccessAuthority.setSession(undefined);
  installCrmCacheHost(undefined);
  onlineManager.setOnline(true);
  await cacheSessionGeneration.transition(async () => {});
});
/** Whether a response makes the glue start a proof: it does so synchronously. */
function startsProof(respond: () => void): boolean {
  const dispatched = vi.spyOn(crmAccessAuthority, 'refresh');
  try {
    respond();
    return dispatched.mock.calls.length > 0;
  } finally {
    dispatched.mockRestore();
  }
}
async function boot(policy: string | null = null) {
  const host = owner(policy);
  mocks.proof.mockResolvedValue(allowed());
  setCrmAccessSession('viewer');
  await crmAccessAuthority.refresh();
  return host;
}

it('does not refetch or reset active reads for a safe first owner without a mirror', async () => {
  const host = owner();
  const generation = host.authority.snapshot()!.generation;
  await initializeCrmCacheOwner();
  expect(mocks.refetch).not.toHaveBeenCalled();
  expect(mocks.cancel).not.toHaveBeenCalled();
  // Main has a bound account but no authority policy or mirror. Its persisted
  // email/CRM entries and mounted readers survive recovery and the first proof.
  expect(mocks.retire).not.toHaveBeenCalled();
  mocks.cancel.mockClear();
  mocks.refetch.mockClear();
  mocks.proof.mockResolvedValue(allowed());
  setCrmAccessSession('viewer');
  const read = prepareResponseObservers('http://localhost/email/threads', {
    method: 'GET',
  });
  const response = read(Response.json({ subject: 'Personal mail' }));
  await crmAccessAuthority.refresh();
  expect(host.authority.snapshot()!.generation).toBe(generation);
  expect(mocks.cancel).not.toHaveBeenCalled();
  expect(mocks.refetch).not.toHaveBeenCalled();
  expect(mocks.retire).not.toHaveBeenCalled();
  await expect(response.json()).resolves.toEqual({ subject: 'Personal mail' });
});

it('uses one proof for a scripted inbox, thread, draft and realtime session', async () => {
  await boot();
  const requests: [string, string][] = [
    ['email/threads', 'GET'],
    ['email/threads/thread-a', 'GET'],
    ['email/threads/thread-b', 'GET'],
    ['email/drafts/draft-a', 'PATCH'],
    ['email/drafts/draft-a', 'PATCH'],
    ['email/drafts/draft-a', 'PATCH'],
    ['email/threads/thread-a/read', 'PATCH'],
    ['email/threads/thread-a/star', 'PATCH'],
    ['email/labels', 'GET'],
    ['email/folders', 'GET'],
    ['agent/activity', 'GET'],
    ['dss/soup', 'POST'],
  ];
  for (const [route, method] of requests) {
    setCrmAccessSession('viewer');
    const guard = prepareResponseObservers(`http://localhost/${route}`, {
      method,
    });
    expect(guard).not.toBeInstanceOf(Promise);
    if (guard instanceof Promise) throw new Error('response dispatch waited');
    const response = guard(
      Response.json(
        { ok: true },
        { headers: { 'x-macro-crm-access': `${TEAM}:allowed` } }
      )
    );
    expect(response).not.toBeInstanceOf(Promise);
    expect(await (await response).json()).toEqual({ ok: true });
  }
  expect(mocks.proof).toHaveBeenCalledTimes(1);
  expect(mocks.retire).not.toHaveBeenCalled();
});

it('keeps active read generations across repeated cache transport failures', async () => {
  const host = await boot(`${TEAM}:allowed`);
  const generation = cacheSessionGeneration.capture();
  mocks.retire.mockClear();
  mocks.cancel.mockClear();

  for (let restart = 0; restart < 3; restart++) {
    installCrmCacheHost(undefined);
    await crmAccessAuthority.refresh();
    expect(crmAccessAuthority.state()).toBe('allowed');
    expect(cacheSessionGeneration.isCurrent(generation)).toBe(true);

    installCrmCacheHost(host);
    await crmAccessAuthority.refresh();
    expect(cacheSessionGeneration.isCurrent(generation)).toBe(true);
  }

  // Retiring identity would unmount every authenticated route, even though
  // neither the account nor the permission proof changed with the transport.
  expect(mocks.retire).not.toHaveBeenCalled();
  expect(mocks.cancel).not.toHaveBeenCalled();
});

it('refetches only after the latest overlapping retirement finishes', async () => {
  const host = await boot();
  mocks.refetch.mockClear();
  const first = Promise.withResolvers<void>();
  const second = Promise.withResolvers<void>();
  const firstStarted = Promise.withResolvers<void>();
  const secondStarted = Promise.withResolvers<void>();
  mocks.cancel.mockImplementationOnce(() => {
    firstStarted.resolve();
    return first.promise;
  });
  mocks.cancel.mockImplementationOnce(() => {
    secondStarted.resolve();
    return second.promise;
  });
  await host.authority.transition(
    host.authority.snapshot()!.generation,
    `${TEAM}:denied`
  );
  await firstStarted.promise;
  await host.authority.transition(
    host.authority.snapshot()!.generation,
    `${TEAM}:allowed`
  );
  first.resolve();
  await secondStarted.promise;
  try {
    expect(mocks.refetch).not.toHaveBeenCalled();
  } finally {
    second.resolve();
    await crmAccessAuthority.refresh();
  }
  expect(mocks.refetch).toHaveBeenCalledOnce();
});

it('refetches live reads after disk retirement fails while retaining the proven denial', async () => {
  await boot();
  mocks.refetch.mockClear();
  mocks.retire.mockRejectedValue(new Error('IndexedDB unavailable'));
  mocks.proof.mockResolvedValue(ok({ team_id: TEAM, allowed: false }));

  await expect(crmAccessAuthority.refresh()).rejects.toThrow(
    'IndexedDB unavailable'
  );

  expect(crmAccessAuthority.state()).toBe('denied');
  expect(cacheSessionGeneration.state().paused).toBe(false);
  expect(mocks.refetch).toHaveBeenCalledOnce();
});

it('keeps the owner privacy controls through a denial, as an account change does not', async () => {
  await boot();
  mocks.retire.mockClear();
  mocks.proof.mockResolvedValue(ok({ team_id: TEAM, allowed: false }));
  await crmAccessAuthority.refresh();

  const privacy = ['crm', 'emailPolicy', 'owner'];
  const record = ['crm', 'company', 'company'];
  const unknown = ['a-family-added-later', 'item'];
  expect(mocks.retire).toHaveBeenCalledOnce();
  const denial = mocks.retire.mock.calls[0][0];
  expect([privacy, record, unknown].map((key) => denial(key))).toEqual([
    false,
    true,
    true,
  ]);

  // Another account retires every snapshot as soon as it signs in.
  mocks.retire.mockClear();
  mocks.auth.mockResolvedValue({
    authenticated: true,
    userId: 'another-viewer',
  });
  setCrmAccessSession('another-viewer');
  await cacheSessionGeneration.settled();
  expect(mocks.retire.mock.calls[0][0](privacy)).toBe(true);
});

it('reads shown views again when disk pruning fails in a visibility retirement', async () => {
  owner(`${TEAM}:allowed`, 0);
  mocks.proof.mockResolvedValue(allowed(0));
  setCrmAccessSession('viewer');
  await crmAccessAuthority.refresh();
  const shown = [{ queryHash: 'shown' }];
  const pruned = Promise.reject(new Error('IndexedDB unavailable'));
  pruned.catch(() => {});
  mocks.retireUnshown.mockReturnValue({ shown, retired: 0, pruned });
  mocks.refetch.mockClear();

  mocks.proof.mockResolvedValue(allowed(1));
  await expect(crmAccessAuthority.refresh()).rejects.toThrow(
    'IndexedDB unavailable'
  );
  await vi.waitFor(() =>
    expect(mocks.readAgain).toHaveBeenCalledWith(shown, 15_000)
  );
  expect(mocks.refetch).not.toHaveBeenCalled();
});

it('keeps the shown team through a denial in it, but not through a change of team', async () => {
  await boot();
  const OTHER = '00000000-0000-4000-8000-000000000002';
  const team = (id: string) => ({ team: { id } });
  const keys = [
    teamKeys.currentTeam.queryKey,
    teamKeys.detail(TEAM).queryKey,
    teamKeys.detail(OTHER).queryKey,
  ];
  const retired = () => keys.map((key) => mocks.retire.mock.lastCall?.[0](key));

  mocks.shownTeam.mockReturnValue(team(TEAM));
  mocks.proof.mockResolvedValue(ok({ team_id: TEAM, allowed: false }));
  await crmAccessAuthority.refresh();
  expect(retired()).toEqual([false, false, true]);

  // Accepting an invite reads the new team before its proof arrives.
  mocks.shownTeam.mockReturnValue(team(OTHER));
  mocks.proof.mockResolvedValue(
    ok({ team_id: OTHER, allowed: true, visibility_revision: 0 })
  );
  await crmAccessAuthority.refresh();
  expect(retired()).toEqual([true, true, true]);

  mocks.proof.mockResolvedValue(ok({ team_id: OTHER, allowed: false }));
  await crmAccessAuthority.refresh();
  expect(retired()).toEqual([false, true, false]);
  expect(mocks.retire).toHaveBeenCalledTimes(3);
});

it.each(['pending', 'failed'] as const)(
  'does not delay signature, mark-read, star or folder writes while the first proof is %s',
  async (mode) => {
    owner();
    const pending = Promise.withResolvers<ReturnType<typeof allowed>>();
    const started = Promise.withResolvers<void>();
    mocks.proof.mockImplementation(() => {
      started.resolve();
      return pending.promise;
    });
    setCrmAccessSession('viewer');
    await started.promise;
    const failed =
      mode === 'failed'
        ? expect(crmAccessAuthority.refresh()).rejects.toThrow()
        : undefined;
    if (mode === 'failed') {
      pending.reject(new Error('proof unavailable'));
      await failed;
    }
    for (const route of [
      'signature',
      'mark-read',
      'star',
      'labels',
      'folders',
    ]) {
      const guard = prepareResponseObservers(
        `http://localhost/email/${route}`,
        { method: 'PATCH' }
      );
      expect(guard).not.toBeInstanceOf(Promise);
      if (guard instanceof Promise)
        throw new Error('mail write waited for proof');
      const response = guard(Response.json({ saved: true }));
      expect(response).not.toBeInstanceOf(Promise);
      expect(await (await response).json()).toEqual({ saved: true });
    }
    if (mode === 'pending') {
      pending.resolve(allowed());
      await crmAccessAuthority.refresh();
    }
    expect(mocks.proof).toHaveBeenCalledOnce();
  }
);

it('retires on a mismatched hint in the background and does not retry per response', async () => {
  await boot();
  mocks.proof.mockClear();
  const pending = Promise.withResolvers<ReturnType<typeof allowed>>();
  mocks.proof.mockReturnValue(pending.promise);
  for (let index = 0; index < 20; index++) {
    const guard = await prepareResponseObservers(
      'http://localhost/email/signature',
      { method: 'PATCH' }
    );
    const response = guard(
      Response.json(
        { saved: true },
        { headers: { 'x-macro-crm-access': `${TEAM}:denied` } }
      )
    );
    expect(response).not.toBeInstanceOf(Promise);
    expect(await (await response).json()).toEqual({ saved: true });
  }
  expect(mocks.proof).toHaveBeenCalledOnce();
  pending.resolve(ok({ team_id: TEAM, allowed: false }));
  await crmAccessAuthority.refresh();
  expect(crmAccessAuthority.state()).toBe('denied');
  expect(mocks.retire).toHaveBeenCalledOnce();
  const matches = mocks.retire.mock.calls[0][0];
  for (const key of [
    'history',
    'reminders',
    'entity',
    'databases',
    'graphql-soup',
    'contacts',
  ])
    expect(matches([key])).toBe(true);
});

it('rereads a mismatched hint that arrived while an older allowed proof was in flight', async () => {
  await boot();
  const first = Promise.withResolvers<ReturnType<typeof allowed>>();
  const started = Promise.withResolvers<void>();
  const fresh = Promise.withResolvers<void>();
  mocks.proof
    .mockImplementationOnce(() => {
      started.resolve();
      return first.promise;
    })
    .mockImplementationOnce(async () => {
      fresh.resolve();
      return ok({ team_id: TEAM, allowed: false });
    });
  const refreshing = crmAccessAuthority.refresh();
  await started.promise;
  prepareResponseObservers('http://localhost/dss/crm/companies')(
    new Response(null, { headers: { 'x-macro-crm-access': `${TEAM}:denied` } })
  );
  first.resolve(allowed());
  await refreshing;
  await fresh.promise;
  await vi.waitFor(() => expect(crmAccessAuthority.state()).toBe('denied'));
  expect(mocks.proof).toHaveBeenCalledTimes(3);
});

it('retries a repeated mismatched hint after a failed proof and a bounded cooldown', async () => {
  await boot();
  const failed = Promise.withResolvers<void>();
  mocks.proof.mockImplementationOnce(async () => {
    failed.resolve();
    return err([{ code: 'SERVER_ERROR' }]);
  });
  const hint = () =>
    prepareResponseObservers('http://localhost/dss/crm/companies')(
      new Response(null, {
        headers: { 'x-macro-crm-access': `${TEAM}:denied` },
      })
    );
  hint();
  await failed.promise;
  // Await only the proof already dispatched by the hint, never initiate one.
  await expect(crmAccessAuthority.refresh()).rejects.toThrow();
  vi.spyOn(Date, 'now').mockReturnValue(Date.now() + 10_000);
  const retried = Promise.withResolvers<void>();
  mocks.proof.mockImplementationOnce(async () => {
    retried.resolve();
    return ok({ team_id: TEAM, allowed: false });
  });
  try {
    hint();
    await retried.promise;
    await vi.waitFor(() => expect(crmAccessAuthority.state()).toBe('denied'));
  } finally {
    vi.mocked(Date.now).mockRestore();
  }
});

it('backs off hint-triggered proofs while they keep failing and resets once the hint agrees', async () => {
  await boot();
  let now = Date.now();
  vi.spyOn(Date, 'now').mockImplementation(() => now);
  const hint = (policy: string) =>
    prepareResponseObservers('http://localhost/dss/crm/companies')(
      new Response(null, { headers: { 'x-macro-crm-access': policy } })
    );
  const failing = async () => {
    const failed = Promise.withResolvers<void>();
    mocks.proof.mockImplementationOnce(async () => {
      failed.resolve();
      return err([{ code: 'SERVER_ERROR' }]);
    });
    hint(`${TEAM}:denied`);
    await failed.promise;
    // Await only the proof the hint dispatched, never initiate one.
    await expect(crmAccessAuthority.refresh()).rejects.toThrow();
  };
  try {
    mocks.proof.mockClear();
    await failing();
    now += 1_100;
    await failing();
    expect(mocks.proof).toHaveBeenCalledTimes(2);
    // The second failure doubled the wait, so the next second stays quiet.
    now += 1_100;
    expect(startsProof(() => hint(`${TEAM}:denied`))).toBe(false);
    now += 1_000;
    await failing();
    expect(mocks.proof).toHaveBeenCalledTimes(3);
    // A hint that agrees with the policy ends the episode.
    hint(`${TEAM}:allowed`);
    now += 1_100;
    await failing();
    expect(mocks.proof).toHaveBeenCalledTimes(4);
  } finally {
    vi.mocked(Date.now).mockRestore();
  }
});

it('counts the wait from the end of a slow check, not from its start', async () => {
  await boot();
  let now = Date.now();
  vi.spyOn(Date, 'now').mockImplementation(() => now);
  const hint = () =>
    prepareResponseObservers('http://localhost/dss/crm/companies')(
      new Response(null, {
        headers: { 'x-macro-crm-access': `${TEAM}:denied` },
      })
    );
  try {
    const failed = Promise.withResolvers<void>();
    mocks.proof.mockImplementationOnce(async () => {
      // The endpoint takes fifteen seconds to fail.
      now += 15_000;
      failed.resolve();
      return err([{ code: 'SERVER_ERROR' }]);
    });
    hint();
    await failed.promise;
    // Await only the proof the hint dispatched, never initiate one.
    await expect(crmAccessAuthority.refresh()).rejects.toThrow();
    now += 500;
    expect(startsProof(hint)).toBe(false);
  } finally {
    vi.mocked(Date.now).mockRestore();
  }
});

it('keeps backing off while no policy was ever recorded and other responses carry no hint', async () => {
  owner();
  mocks.proof.mockResolvedValue(err([{ code: 'SERVER_ERROR' }]));
  setCrmAccessSession('viewer');
  await expect(crmAccessAuthority.refresh()).rejects.toThrow();
  let now = Date.now();
  vi.spyOn(Date, 'now').mockImplementation(() => now);
  const respond = (url: string, headers?: Record<string, string>) =>
    prepareResponseObservers(url)(new Response(null, { headers }));
  const hinted = () =>
    respond('http://localhost/dss/documents', {
      'x-macro-crm-access': `${TEAM}:allowed`,
    });
  try {
    mocks.proof.mockClear();
    const failed = Promise.withResolvers<void>();
    mocks.proof.mockImplementationOnce(async () => {
      failed.resolve();
      return err([{ code: 'SERVER_ERROR' }]);
    });
    hinted();
    await failed.promise;
    // Await only the proof the hint dispatched, never initiate one.
    await expect(crmAccessAuthority.refresh()).rejects.toThrow();
    expect(mocks.proof).toHaveBeenCalledOnce();
    // Mail and unhinted storage responses say nothing about CRM access.
    respond('http://localhost/email/threads');
    respond('http://localhost/dss/documents');
    now += 100;
    expect(startsProof(hinted)).toBe(false);
  } finally {
    vi.mocked(Date.now).mockRestore();
  }
});

it('re-pumps only storage response bodies and leaves other origins on their native stream', async () => {
  await boot();
  const email = new Response('{}');
  const emailBody = email.body;
  const guardedEmail = prepareResponseObservers(
    'http://localhost/email/threads',
    { method: 'GET' }
  )(email);
  expect(guardedEmail.body).toBe(emailBody);
  const storage = new Response('{}');
  const storageBody = storage.body;
  const guardedStorage = prepareResponseObservers(
    'http://localhost/dss/crm/companies',
    { method: 'GET' }
  )(storage);
  expect(guardedStorage.body).not.toBe(storageBody);
  // Both still reject a body decoded after the session changed.
  await cacheSessionGeneration.transition(async () => {});
  await expect(guardedEmail.json()).rejects.toBeInstanceOf(
    StaleCacheAuthorityError
  );
  await expect(guardedStorage.json()).rejects.toBeInstanceOf(
    StaleCacheAuthorityError
  );
});

it('rejects an older REST read after retirement while preserving a write outcome', async () => {
  await boot();
  const read = await prepareResponseObservers(
    'http://localhost/email/threads',
    { method: 'GET' }
  );
  const write = await prepareResponseObservers(
    'http://localhost/email/signature',
    { method: 'PATCH' }
  );
  const response = await read(Response.json({ body: 'previous snapshot' }));
  const saved = await write(Response.json({ saved: true }));
  mocks.proof.mockResolvedValue(ok({ team_id: TEAM, allowed: false }));
  await crmAccessAuthority.refresh();
  await expect(response.json()).rejects.toBeInstanceOf(
    StaleCacheAuthorityError
  );
  await expect(saved.json()).resolves.toEqual({ saved: true });
});

it('fences a response immediately on logout without waiting for disk retirement', async () => {
  await boot();
  const read = prepareResponseObservers('http://localhost/email/threads', {});
  const response = read(Response.json({ body: 'previous account' }));
  const retirement = Promise.withResolvers<void>();
  mocks.retire.mockReturnValue(retirement.promise);
  setCrmAccessSession(undefined);
  await expect(response.json()).rejects.toBeInstanceOf(
    StaleCacheAuthorityError
  );
  expect(crmAccessAuthority.state()).toBe('pending');
  retirement.resolve();
  await cacheSessionGeneration.transition(async () => {});
});

it('retries an initial failed proof on reconnect without holding mailbox responses', async () => {
  owner();
  mocks.proof.mockResolvedValue(err([{ code: 'SERVER_ERROR' }]));
  setCrmAccessSession('viewer');
  await expect(crmAccessAuthority.refresh()).rejects.toThrow();
  expect(crmAccessAuthority.state()).toBe('error');
  const recovered = Promise.withResolvers<void>();
  mocks.proof.mockImplementationOnce(async () => {
    recovered.resolve();
    return allowed();
  });
  onlineManager.setOnline(false);
  onlineManager.setOnline(true);
  await recovered.promise;
  await vi.waitFor(() => expect(crmAccessAuthority.state()).toBe('allowed'));
  expect(mocks.proof).toHaveBeenCalledTimes(2);
});

it('refreshes after a CRM 403 while keeping the last policy on a failed proof', async () => {
  await boot();
  const started = Promise.withResolvers<void>();
  const response = Promise.withResolvers<ReturnType<typeof allowed>>();
  mocks.proof.mockImplementationOnce(() => {
    started.resolve();
    return response.promise;
  });
  const guard = await prepareResponseObservers(
    'http://localhost/dss/crm/companies'
  );
  guard(new Response(null, { status: 403 }));
  await started.promise;
  response.reject(new Error('proof unavailable'));
  await response.promise.catch(() => {});
  expect(crmAccessAuthority.state()).toBe('allowed');
});

it('coalesces visibility-revision signal bursts past an older in-flight proof and ignores lagging hints', async () => {
  owner(`${TEAM}:allowed`, 0);
  mocks.proof.mockResolvedValue(allowed(0));
  setCrmAccessSession('viewer');
  await crmAccessAuthority.refresh();
  mocks.proof.mockClear();
  mocks.retire.mockClear();
  mocks.retireUnshown.mockClear();
  mocks.refetch.mockClear();

  const firstProofStarted = Promise.withResolvers<void>();
  const firstProofReply = Promise.withResolvers<ReturnType<typeof allowed>>();
  const secondProofDone = Promise.withResolvers<void>();
  mocks.proof
    .mockImplementationOnce(() => {
      firstProofStarted.resolve();
      return firstProofReply.promise;
    })
    .mockImplementationOnce(async () => {
      secondProofDone.resolve();
      return allowed(2);
    });

  // Start a regular refresh before the visibility-loss signal arrives.
  const preSignalRefresh = crmAccessAuthority.refresh();
  await firstProofStarted.promise;

  // Burst of responses carrying rev 2 and a lagging pod carrying rev 1 coalesce.
  const respondWithRev = (rev: string) =>
    prepareResponseObservers('http://localhost/dss/documents')(
      new Response(null, {
        headers: {
          'x-macro-crm-access': `${TEAM}:allowed`,
          'x-macro-crm-visibility-revision': rev,
        },
      })
    );
  respondWithRev('2');
  respondWithRev('1');
  respondWithRev('2');

  // Pre-signal proof completes with stale revision 0 (< 2), forcing one follow-up proof.
  firstProofReply.resolve(allowed(0));
  await preSignalRefresh;
  await secondProofDone.promise;
  await vi.waitFor(() =>
    expect(crmAccessAuthority.snapshot()?.visibilityRevision).toBe(2)
  );
  expect(mocks.proof).toHaveBeenCalledTimes(2);
  expect(mocks.retireUnshown).toHaveBeenCalledOnce();
  expect(mocks.retire).not.toHaveBeenCalled();
  await vi.waitFor(() => expect(mocks.readAgain).toHaveBeenCalledOnce());
  expect(mocks.refetch).not.toHaveBeenCalled();

  // A lagging 3s signal header carrying rev 1 does not start a redundant proof.
  expect(startsProof(() => respondWithRev('1'))).toBe(false);
});

it('does not loop /crm/member-access on an older native host that strips visibilityRevision and still refreshes denied or team-change hints at once', async () => {
  const OTHER_TEAM = '00000000-0000-4000-8000-000000000099';
  let state: CacheAuthority = {
    identity: 'legacy-native',
    account: 'viewer',
    generation: crypto.randomUUID(),
    policy: `${TEAM}:allowed`,
    ready: true,
  };
  const listeners = new Set<(value: CacheAuthority) => void>();
  // Older native binaries return 5-field authority objects without visibilityRevision.
  const strippingAuthority: CacheAuthorityHost = {
    current: async () => state,
    snapshot: () => state,
    onChanged(listener) {
      listeners.add(listener);
      return () => {
        listeners.delete(listener);
      };
    },
    async transition(expected, nextPolicy) {
      if (expected !== state.generation) throw new StaleCacheAuthorityError();
      const changed = state.policy !== nextPolicy;
      state = {
        identity: state.identity,
        account: state.account,
        generation: changed ? crypto.randomUUID() : state.generation,
        policy: nextPolicy,
        ready: true,
      };
      if (changed) for (const listener of listeners) listener(state);
      return {
        authority: state,
        revision: '0',
        affectedOps: [],
        changed,
      };
    },
  };
  installCrmCacheHost({
    ...createNoopCacheHost(),
    disabled: false,
    authority: strippingAuthority,
  });

  mocks.proof.mockResolvedValue(allowed(4));
  setCrmAccessSession('viewer');
  await crmAccessAuthority.refresh();
  expect(mocks.proof).toHaveBeenCalledTimes(1);
  expect(crmAccessAuthority.snapshot()?.visibilityRevision).toBeUndefined();
  mocks.proof.mockClear();

  const respond = (policy: string, rev?: string) =>
    prepareResponseObservers('http://localhost/dss/documents')(
      new Response(null, {
        headers: {
          'x-macro-crm-access': policy,
          ...(rev !== undefined
            ? { 'x-macro-crm-visibility-revision': rev }
            : {}),
        },
      })
    );

  // Repeated revision-bearing responses must not poll /crm/member-access.
  for (const rev of ['0', '4', '5', '6']) {
    expect(startsProof(() => respond(`${TEAM}:allowed`, rev))).toBe(false);
  }
  expect(mocks.proof).not.toHaveBeenCalled();

  // A real denied hint refreshes immediately without waiting on any backoff.
  mocks.proof.mockResolvedValueOnce(ok({ team_id: TEAM, allowed: false }));
  expect(startsProof(() => respond(`${TEAM}:denied`))).toBe(true);
  await vi.waitFor(() => expect(crmAccessAuthority.state()).toBe('denied'));
  expect(mocks.proof).toHaveBeenCalledTimes(1);

  // A team-change hint also refreshes immediately.
  mocks.proof.mockClear();
  mocks.proof.mockResolvedValueOnce(
    ok({ team_id: OTHER_TEAM, allowed: true, visibility_revision: 1 })
  );
  expect(startsProof(() => respond(`${OTHER_TEAM}:allowed`, '1'))).toBe(true);
  await vi.waitFor(() =>
    expect(crmAccessAuthority.snapshot()?.policy).toBe(`${OTHER_TEAM}:allowed`)
  );
  expect(mocks.proof).toHaveBeenCalledTimes(1);
});

it('refreshes denied or team-change hints immediately even while a same-policy visibility revision check is backing off', async () => {
  const OTHER_TEAM = '00000000-0000-4000-8000-000000000099';
  owner(`${TEAM}:allowed`, 0);
  mocks.proof.mockResolvedValue(allowed(0));
  setCrmAccessSession('viewer');
  await crmAccessAuthority.refresh();

  let now = Date.now();
  vi.spyOn(Date, 'now').mockImplementation(() => now);
  const respond = (policy: string, rev?: string) =>
    prepareResponseObservers('http://localhost/dss/documents')(
      new Response(null, {
        headers: {
          'x-macro-crm-access': policy,
          ...(rev !== undefined
            ? { 'x-macro-crm-visibility-revision': rev }
            : {}),
        },
      })
    );

  try {
    mocks.proof.mockClear();
    // Same-policy revision 3 hint fails to converge (proof still returns rev 0), entering backoff.
    respond(`${TEAM}:allowed`, '3');
    await vi.waitFor(() => expect(mocks.proof).toHaveBeenCalledTimes(2));

    now += 100;
    // Same-policy revision 3 hint stays backed off during cooldown.
    expect(startsProof(() => respond(`${TEAM}:allowed`, '3'))).toBe(false);

    // A denied hint during that cooldown refreshes immediately instead of waiting.
    mocks.proof.mockClear();
    mocks.proof.mockResolvedValueOnce(ok({ team_id: TEAM, allowed: false }));
    expect(startsProof(() => respond(`${TEAM}:denied`))).toBe(true);
    await vi.waitFor(() => expect(crmAccessAuthority.state()).toBe('denied'));
    expect(mocks.proof).toHaveBeenCalledTimes(1);

    // Restore allowed on OTHER_TEAM, put a revision check in backoff again, and verify team-change is also immediate.
    mocks.proof.mockResolvedValue(
      ok({ team_id: OTHER_TEAM, allowed: true, visibility_revision: 0 })
    );
    await crmAccessAuthority.refresh();
    mocks.proof.mockClear();
    respond(`${OTHER_TEAM}:allowed`, '2');
    await vi.waitFor(() => expect(mocks.proof).toHaveBeenCalledTimes(2));
    now += 100;
    expect(startsProof(() => respond(`${OTHER_TEAM}:allowed`, '2'))).toBe(
      false
    );

    mocks.proof.mockClear();
    mocks.proof.mockResolvedValueOnce(allowed(0));
    expect(startsProof(() => respond(`${TEAM}:allowed`, '0'))).toBe(true);
    await vi.waitFor(() =>
      expect(crmAccessAuthority.snapshot()?.policy).toBe(`${TEAM}:allowed`)
    );
  } finally {
    vi.mocked(Date.now).mockRestore();
  }
});
