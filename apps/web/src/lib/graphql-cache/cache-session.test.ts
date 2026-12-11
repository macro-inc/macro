import { expect, it, vi } from 'vitest';
import type { CacheAuthority, CacheAuthorityHost } from './authority';
import { createCacheSession } from './cache-session';

function owner(account: string | null = 'viewer') {
  let state: CacheAuthority = {
    identity: 'profile',
    account,
    generation: crypto.randomUUID(),
    policy: null,
    ready: false,
  };
  const listeners = new Set<(state: CacheAuthority) => void>();
  const host: CacheAuthorityHost = {
    current: async () => state,
    snapshot: () => state,
    onChanged(callback) {
      listeners.add(callback);
      return () => {
        listeners.delete(callback);
      };
    },
    transition: vi.fn<CacheAuthorityHost['transition']>(),
  };
  return {
    host,
    /** Another window binds the owner to `next`, as the store does on a write. */
    bind(next: string) {
      state = { ...state, account: next, generation: crypto.randomUUID() };
      for (const listener of listeners) listener(state);
      return state.generation;
    },
    /** The store issues a new generation for the same account. */
    renew() {
      state = { ...state, generation: crypto.randomUUID() };
      for (const listener of listeners) listener(state);
      return state.generation;
    },
  };
}

function session() {
  const retire = vi.fn(async () => {});
  const initialize = vi.fn();
  const value = createCacheSession({ retire, initialize });
  return { session: value, retire, initialize };
}

it('retires everything when another account signs in, before setSession returns', async () => {
  const { session: s, retire } = session();
  const shared = owner();
  s.setHost(shared.host);
  s.setSession('viewer');
  await s.initialize();
  expect(retire).not.toHaveBeenCalled();

  s.setSession('someone-else');
  expect(retire).toHaveBeenCalledOnce();
  expect(retire).toHaveBeenCalledWith('session', expect.any(String));
});

it('retires everything when signing out', async () => {
  const { session: s, retire } = session();
  s.setHost(owner().host);
  s.setSession('viewer');
  await s.initialize();

  s.setSession(undefined);
  expect(retire).toHaveBeenCalledWith('session', expect.any(String));
});

it('retires everything under the owner generation when another window switches account', async () => {
  const { session: s, retire } = session();
  const shared = owner();
  s.setHost(shared.host);
  s.setSession('viewer');
  await s.initialize();

  const generation = shared.bind('someone-else');
  expect(retire).toHaveBeenCalledWith('session', generation);
});

it('fences an owner that belongs to another account when login comes first', async () => {
  const { session: s, retire, initialize } = session();
  s.setSession('viewer');
  const shared = owner('someone-else');
  s.setHost(shared.host);
  await s.initialize();

  expect(retire).toHaveBeenCalledOnce();
  expect(retire).toHaveBeenCalledWith('session', expect.any(String));
  expect(retire).not.toHaveBeenCalledWith(
    'session',
    shared.host.snapshot()?.generation
  );
  expect(initialize).not.toHaveBeenCalled();
});

it('keeps the cache when the owner renews its generation for the same account and no policy is attached', async () => {
  const { session: s, retire, initialize } = session();
  const shared = owner();
  s.setHost(shared.host);
  s.setSession('viewer');
  await s.initialize();
  expect(initialize).toHaveBeenCalledOnce();

  const generation = shared.renew();
  expect(retire).toHaveBeenCalledWith(undefined, generation);
  expect(retire).not.toHaveBeenCalledWith('session', expect.anything());
});

it('keeps a failed account cleanup outstanding until one succeeds', async () => {
  const retire = vi
    .fn<(scope: unknown, generation: string) => Promise<void>>()
    .mockRejectedValueOnce(new Error('disk'))
    .mockResolvedValue(undefined);
  const s = createCacheSession({ retire });
  const shared = owner();
  s.setHost(shared.host);
  s.setSession('viewer');
  await s.initialize();

  s.setSession('someone-else');
  await s.retiring().catch(() => {});
  // The owner then binds to the new account.
  const generation = shared.bind('someone-else');
  expect(retire).toHaveBeenLastCalledWith('session', generation);

  await s.retiring();
  const renewed = shared.renew();
  expect(retire).toHaveBeenLastCalledWith(undefined, renewed);
});
