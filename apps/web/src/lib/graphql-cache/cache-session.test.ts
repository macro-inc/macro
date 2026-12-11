import { Telemetry } from '@macro-inc/observability';
import { expect, it, vi } from 'vitest';
import type { CacheAuthority, CacheAuthorityHost } from './authority';
import { createCacheSession } from './cache-session';

function owner(account: string | null = 'viewer') {
  let state: CacheAuthority = {
    identity: 'profile',
    account,
    generation: crypto.randomUUID(),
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
  };
  return {
    host,
    /** Another window binds the owner to `next`, as the store does on a write. */
    bind(next: string) {
      state = { ...state, account: next, generation: crypto.randomUUID() };
      for (const listener of listeners) listener(state);
      return state.generation;
    },
    /** The store fills an empty account in place, keeping its generation. */
    fill(next: string) {
      state = { ...state, account: next };
      for (const listener of listeners) listener(state);
    },
    /** The store issues a new generation for the same account. */
    renew() {
      state = { ...state, generation: crypto.randomUUID() };
      for (const listener of listeners) listener(state);
      return state.generation;
    },
  };
}

function session(bindAccount?: (account: string) => void) {
  const retire = vi.fn(async (_generation: string) => {});
  const initialize = vi.fn();
  const adopt = vi.fn();
  const bind = vi.fn(
    async (_owner: CacheAuthorityHost, _generation: string, account: string) =>
      bindAccount?.(account)
  );
  const value = createCacheSession({
    retire,
    initialize,
    adopt,
    bindAccount: bindAccount && bind,
  });
  return { session: value, retire, initialize, adopt, bind };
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
  expect(retire).toHaveBeenCalledWith(expect.any(String));
});

it('retires everything when signing out', async () => {
  const { session: s, retire } = session();
  s.setHost(owner().host);
  s.setSession('viewer');
  await s.initialize();

  s.setSession(undefined);
  expect(retire).toHaveBeenCalledWith(expect.any(String));
});

it('retires everything under the owner generation when another window switches account', async () => {
  const { session: s, retire } = session();
  const shared = owner();
  s.setHost(shared.host);
  s.setSession('viewer');
  await s.initialize();

  const generation = shared.bind('someone-else');
  expect(retire).toHaveBeenCalledWith(generation);
});

it('fences an owner that belongs to another account when login comes first', async () => {
  const { session: s, retire, initialize } = session();
  s.setSession('viewer');
  const shared = owner('someone-else');
  s.setHost(shared.host);
  await s.initialize();

  expect(retire).toHaveBeenCalledOnce();
  expect(retire).toHaveBeenCalledWith(expect.any(String));
  expect(retire).not.toHaveBeenCalledWith(shared.host.snapshot()?.generation);
  expect(initialize).not.toHaveBeenCalled();
});

it('adopts a new owner generation for the same account without retiring anything', async () => {
  const { session: s, retire, initialize, adopt } = session();
  const shared = owner();
  s.setHost(shared.host);
  s.setSession('viewer');
  await s.initialize();
  expect(initialize).toHaveBeenCalledOnce();

  const generation = shared.renew();
  expect(adopt).toHaveBeenCalledExactlyOnceWith(generation);
  expect(retire).not.toHaveBeenCalled();
});

it('binds an owner without an account to the signed-in account, retiring nothing', async () => {
  const shared = owner(null);
  const {
    session: s,
    retire,
    initialize,
    adopt,
    bind,
  } = session((account) => {
    shared.bind(account);
  });
  s.setHost(shared.host);
  s.setSession('viewer');
  await vi.waitFor(() =>
    expect(shared.host.snapshot()?.account).toBe('viewer')
  );
  expect(bind).toHaveBeenCalledExactlyOnceWith(
    shared.host,
    expect.any(String),
    'viewer'
  );
  expect(initialize).toHaveBeenCalledOnce();
  expect(adopt).toHaveBeenCalledExactlyOnceWith(
    shared.host.snapshot()?.generation
  );
  expect(retire).not.toHaveBeenCalled();
});

it('binds a new host to the signed-in account', async () => {
  const first = owner();
  const { session: s, bind } = session((account) => {
    second.bind(account);
  });
  const second = owner(null);
  s.setHost(first.host);
  s.setSession('viewer');
  await s.initialize();
  expect(bind).not.toHaveBeenCalled();

  s.setHost(second.host);
  await vi.waitFor(() =>
    expect(second.host.snapshot()?.account).toBe('viewer')
  );
  expect(bind).toHaveBeenCalledOnce();
});

it('keeps its generation while its host is paused, and when it serves again', async () => {
  const { session: s, retire, adopt } = session();
  const shared = owner();
  s.setHost(shared.host);
  s.setSession('viewer');
  await s.initialize();
  const generation = shared.host.snapshot()?.generation;

  s.setHost(undefined, shared.host.snapshot());
  await s.initialize();
  expect(s.snapshot()?.generation).toBe(generation);

  s.setHost(shared.host);
  await s.initialize();
  expect(s.snapshot()?.generation).toBe(generation);
  expect(retire).not.toHaveBeenCalled();
  expect(adopt).not.toHaveBeenCalled();
});

it('follows a paused host that serves again after the same account signed in again', async () => {
  const { session: s, retire, adopt } = session();
  const shared = owner();
  s.setHost(shared.host);
  s.setSession('viewer');
  await s.initialize();
  const generation = shared.host.snapshot()?.generation;

  s.setHost(undefined, shared.host.snapshot());
  s.setSession(undefined);
  s.setSession('viewer');
  await vi.waitFor(() => expect(adopt).toHaveBeenCalledOnce());
  expect(retire).toHaveBeenCalledOnce();

  s.setHost(shared.host);
  await vi.waitFor(() => expect(s.snapshot()?.generation).toBe(generation));
  expect(adopt).toHaveBeenLastCalledWith(generation);
  expect(retire).not.toHaveBeenCalledWith(generation);
});

it('never takes back the generation it retired while paused for another account', async () => {
  const shared = owner();
  const {
    session: s,
    retire,
    adopt,
  } = session((account) => {
    shared.bind(account);
  });
  s.setHost(shared.host);
  s.setSession('viewer');
  await s.initialize();
  const generation = shared.host.snapshot()?.generation;

  s.setHost(undefined, shared.host.snapshot());
  s.setSession('someone-else');
  s.setHost(shared.host);
  await vi.waitFor(() =>
    expect(shared.host.snapshot()?.account).toBe('someone-else')
  );
  await vi.waitFor(() =>
    expect(s.snapshot()?.generation).toBe(shared.host.snapshot()?.generation)
  );
  expect(s.snapshot()?.generation).not.toBe(generation);
  expect(adopt).not.toHaveBeenCalledWith(generation);
  expect(retire).not.toHaveBeenCalledWith(generation);
});

it('preserves the memory-only startup generation through first login', async () => {
  const { session: s, retire, initialize } = session();
  await s.initialize();
  const before = s.snapshot()?.generation;
  s.setSession('viewer');
  await s.initialize();
  expect(s.snapshot()?.generation).toBe(before);
  expect(retire).not.toHaveBeenCalled();
  expect(initialize).toHaveBeenCalledExactlyOnceWith(before);

  s.setSession('replacement');
  await s.initialize();
  expect(s.snapshot()?.generation).not.toBe(before);
  expect(retire).toHaveBeenCalledOnce();
});

it('does not restore an old account generation after delayed local initialization', async () => {
  const { session: s, retire, initialize, adopt } = session();
  const shared = owner();
  const old = shared.host.snapshot()!;
  const read = Promise.withResolvers<CacheAuthority>();
  vi.spyOn(shared.host, 'current').mockReturnValueOnce(read.promise);
  s.setHost(shared.host);
  const initializing = s.initialize();
  s.setSession('replacement');
  read.resolve(old);
  await initializing;
  await vi.waitFor(() => expect(retire).toHaveBeenCalledOnce());
  expect(retire).not.toHaveBeenCalledWith(old.generation);
  expect(initialize).not.toHaveBeenCalled();
  expect(adopt).not.toHaveBeenCalled();
  expect(s.initialize()).not.toBe(initializing);
});

it.each([false, true])(
  'fences a late first owner before binding the login account (owner emits: %s)',
  async (emits) => {
    const previous: CacheAuthority = {
      identity: 'profile',
      account: 'previous-viewer',
      generation: crypto.randomUUID(),
      ready: true,
    };
    let current = previous;
    const read = Promise.withResolvers<void>();
    const started = Promise.withResolvers<void>();
    const listeners = new Set<(next: CacheAuthority) => void>();
    const late: CacheAuthorityHost = {
      snapshot: () => undefined,
      async current() {
        started.resolve();
        await read.promise;
        if (emits) for (const listener of listeners) listener(current);
        return current;
      },
      onChanged(listener) {
        listeners.add(listener);
        return () => {
          listeners.delete(listener);
        };
      },
    };
    const {
      session: s,
      retire,
      initialize,
      bind,
    } = session(() => {
      expect(retire).toHaveBeenCalledExactlyOnceWith(expect.any(String));
      expect(initialize).not.toHaveBeenCalled();
      current = {
        ...current,
        account: 'viewer',
        generation: crypto.randomUUID(),
      };
    });
    s.setHost(late);
    s.setSession('viewer');
    await started.promise;
    expect(retire).not.toHaveBeenCalled();
    read.resolve();
    await vi.waitFor(() => expect(s.snapshot()?.account).toBe('viewer'));
    expect(bind).toHaveBeenCalledOnce();
    expect(initialize).not.toHaveBeenCalled();
    expect(
      retire.mock.calls.every(
        ([generation]) => generation !== previous.generation
      )
    ).toBe(true);
  }
);

it('binds again on rebind after a failed bind, and only then', async () => {
  const shared = owner(null);
  let failures = 1;
  const { session: s, bind } = session((account) => {
    if (failures-- > 0) throw new Error('offline');
    shared.bind(account);
  });
  s.setHost(shared.host);
  s.setSession('viewer');
  await vi.waitFor(() => expect(bind).toHaveBeenCalledOnce());
  expect(shared.host.snapshot()?.account).toBeNull();

  s.rebind();
  await vi.waitFor(() =>
    expect(shared.host.snapshot()?.account).toBe('viewer')
  );
  expect(bind).toHaveBeenCalledTimes(2);
  await vi.waitFor(() => expect(s.snapshot()?.account).toBe('viewer'));
  const reads = vi.spyOn(shared.host, 'current');
  s.rebind();
  await Promise.resolve();
  expect(reads).not.toHaveBeenCalled();
  expect(bind).toHaveBeenCalledTimes(2);
});

it('drops a bind superseded by another login without reporting it', async () => {
  const shared = owner(null);
  const held = Promise.withResolvers<void>();
  const settled = vi.fn();
  const reported = vi.spyOn(Telemetry, 'error');
  const { session: s, bind } = session(async (account) => {
    if (account === 'viewer') {
      await held.promise;
      queueMicrotask(settled);
      throw new Error('stale');
    }
    shared.bind(account);
  });
  s.setHost(shared.host);
  s.setSession('viewer');
  await vi.waitFor(() => expect(bind).toHaveBeenCalledOnce());
  s.setSession('replacement');
  await vi.waitFor(() =>
    expect(shared.host.snapshot()?.account).toBe('replacement')
  );
  held.resolve();
  await vi.waitFor(() => expect(settled).toHaveBeenCalled());
  const reads = vi.spyOn(shared.host, 'current');
  s.rebind();
  await Promise.resolve();
  expect(reads).not.toHaveBeenCalled();
  expect(bind).toHaveBeenCalledTimes(2);
  expect(reported).not.toHaveBeenCalled();
  reported.mockRestore();
});

it('never adopts a generation retired while paused that a bind fills for another account', async () => {
  const shared = owner(null);
  let fails = true;
  const {
    session: s,
    adopt,
    initialize,
  } = session((account) => {
    if (fails) throw new Error('offline');
    shared.fill(account);
  });
  s.setHost(shared.host);
  s.setSession('viewer');
  await vi.waitFor(() => expect(s.snapshot()?.account).toBeNull());
  const generation = shared.host.snapshot()!.generation;
  adopt.mockClear();
  initialize.mockClear();

  s.setHost(undefined, shared.host.snapshot());
  s.setSession('someone-else');
  fails = false;
  s.setHost(shared.host);
  await vi.waitFor(() =>
    expect(shared.host.snapshot()?.account).toBe('someone-else')
  );
  await Promise.resolve();
  expect(adopt).not.toHaveBeenCalledWith(generation);
  expect(initialize).not.toHaveBeenCalledWith(generation);
});

it('starts one bind at a time when focus comes back during a login', async () => {
  const shared = owner(null);
  const held = Promise.withResolvers<void>();
  const { session: s, bind } = session(async (account) => {
    await held.promise;
    shared.bind(account);
  });
  s.setHost(shared.host);
  s.setSession('viewer');
  await vi.waitFor(() => expect(bind).toHaveBeenCalledOnce());
  s.rebind();
  await Promise.resolve();
  held.resolve();
  await vi.waitFor(() =>
    expect(shared.host.snapshot()?.account).toBe('viewer')
  );
  expect(bind).toHaveBeenCalledOnce();
});
