import { fireAndForget } from '@core/util/fireAndForget';
import {
  type CacheAuthority,
  type CacheAuthorityHost,
  StaleCacheAuthorityError,
} from './authority';

export type CacheRetirementScope = 'permission' | 'session';
/** What the first owner observation retires; `none` is a decision, not a gap. */
export type CacheInitialRetirement = CacheRetirementScope | 'none';

/** An access policy the owner also records (the CRM's), told of each step. */
export type CacheSessionPolicy = {
  /** An owner observation, before the session acts on it. */
  observed(next: CacheAuthority, previous: CacheAuthority | undefined): void;
  /** What a new generation retires when the account stayed the same. */
  retirement(
    previous: CacheAuthority | undefined,
    next: CacheAuthority
  ): CacheRetirementScope | undefined;
  /** The login was set again, before a network-only owner is replaced. */
  sessionChanged(sameAccount: boolean): void;
  /** Another owner serves the session. */
  hostChanged(): void;
};

export type CacheSessionOptions = {
  initialize?: (generation: string) => void;
  restore?: (authority: CacheAuthority) => CacheInitialRetirement | undefined;
  retire: (
    scope: CacheRetirementScope | undefined,
    generation: string
  ) => Promise<void>;
  bindAccount?: (
    owner: CacheAuthorityHost,
    generation: string,
    account: string
  ) => Promise<void>;
};

/** Network-only sessions still retire their visible and persisted query results. */
function memoryAuthority(
  account?: string,
  from?: CacheAuthority
): CacheAuthorityHost {
  let state: CacheAuthority = {
    identity: 'network-only',
    account: account ?? null,
    generation: from?.generation ?? crypto.randomUUID(),
    // Still compared: another policy has to end the generation.
    policy: from?.policy ?? null,
    visibilityRevision: from?.visibilityRevision ?? null,
    ready: false,
  };
  const listeners = new Set<(state: CacheAuthority) => void>();
  return {
    current: async () => state,
    snapshot: () => state,
    onChanged(callback) {
      listeners.add(callback);
      return () => {
        listeners.delete(callback);
      };
    },
    async transition(expected, policy, visibilityRevision = null) {
      if (expected !== state.generation) throw new StaleCacheAuthorityError();
      const prevTeam = state.policy?.split(':')[0];
      const nextTeam = policy.split(':')[0];
      const sameTeamAllowed =
        state.policy != null &&
        state.policy !== 'none' &&
        prevTeam === nextTeam &&
        state.policy.endsWith(':allowed') &&
        policy.endsWith(':allowed');
      if (
        sameTeamAllowed &&
        state.visibilityRevision != null &&
        visibilityRevision != null &&
        visibilityRevision < state.visibilityRevision
      )
        throw new StaleCacheAuthorityError();
      const effectiveRevision = policy.endsWith(':allowed')
        ? (visibilityRevision ??
          (sameTeamAllowed ? (state.visibilityRevision ?? null) : null))
        : null;
      const changed =
        (state.policy != null && state.policy !== policy) ||
        (policy.endsWith(':denied') && state.policy !== policy);
      const stateChanged =
        changed ||
        !state.ready ||
        (state.visibilityRevision ?? null) !== effectiveRevision;
      state = {
        ...state,
        generation: changed ? crypto.randomUUID() : state.generation,
        policy,
        visibilityRevision: effectiveRevision,
        ready: true,
      };
      if (stateChanged) for (const listener of listeners) listener(state);
      return { authority: state, revision: '0', affectedOps: [], changed };
    },
  };
}

/**
 * The signed-in account and the cache owner this page reads through. A change
 * of account retires everything cached; a new owner generation for the same
 * account retires what the attached policy says.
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
  let requiredRetirement: CacheRetirementScope | undefined;
  let retirementAttempt = Symbol();
  let retirementFailed = false;
  let fencedAccount: string | undefined;
  let observationVersion = 0;
  // What the paused host had, and the generations this page retired while it
  // was paused. Such a host serves again with the retired one; only a proof
  // committed against it makes a generation of it valid here again.
  let pausedFrom: CacheAuthority | undefined;
  const retiredWhilePaused = new Set<string>();
  let policy: CacheSessionPolicy | undefined;

  function observe(next: CacheAuthority, retryRetirement = false) {
    if (retiredWhilePaused.has(next.generation)) return;
    const previous = observed;
    observationVersion += 1;
    policy?.observed(next, previous);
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
        retire('session', crypto.randomUUID());
      }
      return;
    }
    observed = next;
    if (!initialized) {
      initialized = true;
      const scope =
        options.restore?.(next) ??
        (next.policy?.endsWith(':denied') ? 'permission' : 'none');
      if (scope === 'none') options.initialize?.(next.generation);
      else retire(scope, next.generation);
      return;
    }
    if (previous?.generation === next.generation) {
      if (retryRetirement && retirementFailed)
        retire(undefined, next.generation);
      return;
    }
    const accountChanged =
      previous?.account != null && previous.account !== next.account;
    retire(
      accountChanged ? 'session' : policy?.retirement(previous, next),
      next.generation
    );
  }

  function retire(scope: CacheRetirementScope | undefined, generation: string) {
    initialized = true;
    if (scope === 'session' || !requiredRetirement) requiredRetirement = scope;
    const attempt = Symbol();
    retirementAttempt = attempt;
    // Fence responses synchronously, before any local cleanup awaits.
    // Keep the strongest outstanding cleanup across login and owner replacement.
    const work = options
      .retire(requiredRetirement, generation)
      .then(() => {
        if (retirementAttempt === attempt) {
          requiredRetirement = undefined;
          retirementFailed = false;
        }
      })
      .catch((error: unknown) => {
        if (retirementAttempt === attempt) retirementFailed = true;
        throw error;
      });
    retiring = Promise.all([retiring.catch(() => {}), work]).then(() => {});
    fireAndForget(retiring, 'cache.session.retirement');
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
    /** Replaced with each login and each owner: work begun under another is stale. */
    token: () => token,
    observed: () => observed,
    initialized: () => initialized,
    /** Counts owner observations. */
    version: () => observationVersion,
    snapshot: () => observed ?? owner.snapshot(),
    /** Every retirement started so far, settled. */
    retiring: () => retiring,
    bindAccount: options.bindAccount,
    retiredWhilePaused: (generation: string) =>
      retiredWhilePaused.has(generation),
    /** A proof committed against this generation makes it valid here again. */
    confirm(generation: string) {
      retiredWhilePaused.delete(generation);
    },
    observe,
    retire,
    attach(next: CacheSessionPolicy) {
      policy = next;
    },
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
        retiredWhilePaused.add(pausedFrom.generation);
      pausedFrom = next ? undefined : paused;
      shared = next;
      owner = next ?? memoryAuthority(account, paused);
      token = Symbol();
      initialization = undefined;
      subscribe();
      policy?.hostChanged();
    },
    setSession(next: string | undefined, epoch = 0) {
      if (next === account && epoch === loginEpoch) return false;
      const sameAccount = next === account;
      const firstAccount = account === undefined;
      const previousAccount = account ?? observed?.account;
      if (previousAccount != null && previousAccount !== next) {
        fencedAccount = previousAccount;
        retire('session', crypto.randomUUID());
        observed = undefined;
      }
      account = next;
      loginEpoch = epoch;
      token = Symbol();
      initialization = undefined;
      policy?.sessionChanged(sameAccount);
      if (sameAccount) return true;
      if (!shared) {
        owner = memoryAuthority(
          account,
          firstAccount ? owner.snapshot() : undefined
        );
        subscribe();
      }
      return true;
    },
  };
}

export type CacheSession = ReturnType<typeof createCacheSession>;

let configured: CacheSessionOptions = { retire: async () => {} };
export const cacheSession = createCacheSession({
  initialize: (generation) => configured.initialize?.(generation),
  restore: (authority) => configured.restore?.(authority),
  retire: (scope, generation) => configured.retire(scope, generation),
  bindAccount: (owner, generation, account) =>
    configured.bindAccount?.(owner, generation, account) ?? Promise.resolve(),
});
export function configureCacheSession(options: CacheSessionOptions) {
  configured = options;
}
