import { fireAndForget } from '@core/util/fireAndForget';
import { sleep } from '@core/util/sleep';
import { Telemetry } from '@macro-inc/observability';
import {
  type CacheAuthority,
  type CacheAuthorityHost,
  StaleCacheAuthorityError,
} from './authority';

/** Whether the first owner observation retires everything cached; `none` is a decision, not a gap. */
export type CacheInitialRetirement = 'session' | 'none';

export type CacheSessionOptions = {
  initialize?: (generation: string) => void;
  /** A new owner generation for the same account: nothing is retired. */
  adopt?: (generation: string) => void;
  restore?: (authority: CacheAuthority) => CacheInitialRetirement | undefined;
  /** An account change: everything cached is retired. */
  retire: (generation: string) => Promise<void>;
  bindAccount?: (
    owner: CacheAuthorityHost,
    generation: string,
    account: string
  ) => Promise<void>;
};

/** Without a shared owner, the session still has an account and a generation. */
function memoryAuthority(
  account?: string,
  from?: CacheAuthority
): CacheAuthorityHost {
  const state: CacheAuthority = {
    identity: 'network-only',
    account: account ?? null,
    generation: from?.generation ?? crypto.randomUUID(),
    ready: false,
  };
  return {
    current: async () => state,
    snapshot: () => state,
    onChanged: () => () => {},
  };
}

/**
 * The signed-in account and the cache owner this page reads through. A change
 * of account retires everything cached; any other new owner generation is
 * adopted as it is.
 */
export function createCacheSession(options: CacheSessionOptions) {
  let account: string | undefined;
  let loginEpoch = 0;
  let token = Symbol();
  let shared: CacheAuthorityHost | undefined;
  let owner = memoryAuthority();
  let observed: CacheAuthority | undefined;
  let initialized = false;
  let stopObserving: (() => void) | undefined;
  let initialization: Promise<void> | undefined;
  let retiring = Promise.resolve();
  let fencedAccount: string | undefined;
  // What the paused host had, and the generations this page retired while it
  // was paused, with the account signed in when it paused. Such a host serves
  // again with the retired one until it is bound to the account signed in
  // now; only that same account, signed in again, takes it back.
  let pausedFrom: CacheAuthority | undefined;
  let pausedAccount: string | undefined;
  const retiredWhilePaused = new Map<string, string | undefined>();
  let bindFailed = false;
  let binding: Promise<void> | undefined;

  function observe(next: CacheAuthority) {
    if (
      retiredWhilePaused.has(next.generation) &&
      (account === undefined ||
        next.account !== account ||
        retiredWhilePaused.get(next.generation) !== account)
    )
      return;
    const previous = observed;
    if (
      next.account != null &&
      next.account !== account &&
      account !== undefined &&
      previous === undefined
    ) {
      // Login may precede the first owner observation. Fence the account
      // discovered now without ever installing its old generation.
      if (fencedAccount !== next.account) {
        fencedAccount = next.account;
        retire(crypto.randomUUID());
      }
      return;
    }
    observed = next;
    if (!initialized) {
      initialized = true;
      if ((options.restore?.(next) ?? 'none') === 'none')
        options.initialize?.(next.generation);
      else retire(next.generation);
      return;
    }
    if (previous?.generation === next.generation) return;
    if (previous?.account != null && previous.account !== next.account)
      retire(next.generation);
    else options.adopt?.(next.generation);
  }

  function retire(generation: string) {
    initialized = true;
    // Fence responses synchronously, before any local cleanup awaits.
    const work = options.retire(generation);
    retiring = Promise.all([retiring.catch(() => {}), work]).then(() => {});
    fireAndForget(retiring, 'cache.session.retirement');
  }

  /** Bind the owner to the signed-in account, as each login does. */
  function bind(): Promise<void> {
    const expected = account;
    if (!expected) return Promise.resolve();
    const target = owner;
    const captured = token;
    const current = () =>
      captured === token && target === owner && expected === account;
    const run = Telemetry.span('cache.session.bind', async (span) => {
      const outcome = (value: 'bound' | 'rebound' | 'superseded' | 'failed') =>
        span.setAttr('cache.session.bind.outcome', value);
      for (let attempt = 0; ; attempt++) {
        span.setAttr('cache.session.bind.attempts', attempt + 1);
        try {
          let state = await target.current();
          if (!current()) return outcome('superseded');
          span.run(() => observe(state));
          span.setAttr('cache.session.generation', state.generation);
          const bindAccount = options.bindAccount;
          if (state.account === expected || !bindAccount) {
            bindFailed = false;
            return outcome('bound');
          }
          const before = state.generation;
          await span.span('cache.session.bind_account', () =>
            bindAccount(target, before, expected)
          );
          state = await span.run(() => target.current());
          if (!current()) return outcome('superseded');
          span.run(() => observe(state));
          bindFailed = false;
          span.setAttr('cache.session.generation', state.generation);
          return outcome('rebound');
        } catch (error) {
          if (!current()) return outcome('superseded');
          const retryable =
            error instanceof StaleCacheAuthorityError ||
            error instanceof TypeError;
          if (attempt === 1 || !retryable) {
            bindFailed = true;
            outcome('failed');
            span.error(error);
            throw error;
          }
          if (error instanceof TypeError) await sleep(250);
        }
      }
    });
    binding = run;
    const settle = () => {
      if (binding === run) binding = undefined;
    };
    run.then(settle, settle);
    return run;
  }

  function subscribe() {
    stopObserving?.();
    const captured = owner;
    stopObserving = owner.onChanged((next) => {
      if (owner === captured) observe(next);
    });
  }
  subscribe();

  return {
    account: () => account,
    owner: () => owner,
    snapshot: () => observed ?? owner.snapshot(),
    /** Every retirement started so far, settled. */
    retiring: () => retiring,
    initialize() {
      initialization ??= (async () => {
        const target = owner;
        const captured = token;
        const initial = await target.current();
        if (target === owner && captured === token) observe(initial);
      })();
      return initialization;
    },
    /** Without a host, `paused` is what a paused host still has, so that
     * neither losing nor regaining it counts as a new session. */
    setHost(next: CacheAuthorityHost | undefined, paused?: CacheAuthority) {
      if (next === shared) return;
      const left = owner.snapshot();
      if (
        next &&
        pausedFrom &&
        left &&
        left.generation !== pausedFrom.generation
      )
        retiredWhilePaused.set(pausedFrom.generation, pausedAccount);
      pausedFrom = next ? undefined : paused;
      pausedAccount = next ? undefined : account;
      shared = next;
      owner = next ?? memoryAuthority(account, paused);
      token = Symbol();
      initialization = undefined;
      subscribe();
      fireAndForget(bind(), 'cache.session.bind');
    },
    /**
     * Bind again after a failed bind or while the owner holds another
     * account, as a focus or a reconnect may now allow.
     */
    rebind() {
      if (binding || !account) return;
      if (bindFailed || observed?.account !== account)
        fireAndForget(bind(), 'cache.session.bind');
    },
    setSession(next: string | undefined, epoch = 0) {
      if (next === account && epoch === loginEpoch) return;
      const sameAccount = next === account;
      const firstAccount = account === undefined;
      const previousAccount = account ?? observed?.account;
      if (previousAccount != null && previousAccount !== next) {
        fencedAccount = previousAccount;
        retire(crypto.randomUUID());
        observed = undefined;
      }
      account = next;
      loginEpoch = epoch;
      token = Symbol();
      initialization = undefined;
      if (!sameAccount && !shared) {
        owner = memoryAuthority(
          account,
          firstAccount ? owner.snapshot() : undefined
        );
        subscribe();
      }
      fireAndForget(bind(), 'cache.session.bind');
    },
  };
}

export type CacheSession = ReturnType<typeof createCacheSession>;

let configured: CacheSessionOptions = { retire: async () => {} };
export const cacheSession = createCacheSession({
  initialize: (generation) => configured.initialize?.(generation),
  adopt: (generation) => configured.adopt?.(generation),
  restore: (authority) => configured.restore?.(authority),
  retire: (generation) => configured.retire(generation),
  bindAccount: (owner, generation, account) =>
    configured.bindAccount?.(owner, generation, account) ?? Promise.resolve(),
});
export function configureCacheSession(options: CacheSessionOptions) {
  configured = options;
}
