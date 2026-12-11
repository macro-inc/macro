import type {
  AuthorityTransition,
  CacheAuthority,
} from './authority.generated';
import { CacheAuthoritySchema } from './authority.generated';
import { rememberGeneration } from './generation-mirror';

export type {
  AuthorityTransition,
  CacheAuthority,
} from './authority.generated';

export interface CacheAuthorityHost {
  /** Refresh the shared owner state before dispatching a permission proof. */
  current(): Promise<CacheAuthority>;
  /** The last state observed in this realm; never stamps already acquired data. */
  snapshot(): CacheAuthority | undefined;
  /** Compare a proof to its pre-request generation under the owner lock. */
  transition(
    expected: string,
    policy: string,
    visibilityRevision?: number | null
  ): Promise<AuthorityTransition>;
  onChanged(callback: (authority: CacheAuthority) => void): () => void;
}

export class StaleCacheAuthorityError extends Error {
  constructor() {
    super('Cache permission changed; fetch the content again');
    this.name = 'StaleCacheAuthorityError';
  }
}

export function parseCacheAuthority(value: unknown): CacheAuthority {
  return CacheAuthoritySchema.parse(value);
}

/**
 * Whether the owner emptied its storage moving from `previous` to `next`, as
 * `transition_crm_authority` in `soup_filter_cache_adapter` does: a proof into
 * denial or off the team the cache was filled under, or the finish of a closed
 * marker an earlier build left. Queued writes survive it.
 */
export function authorityClearedStorage(
  previous: CacheAuthority | undefined,
  next: CacheAuthority
): boolean {
  if (!previous || previous.generation === next.generation || !next.ready)
    return false;
  if (previous.policy != null && !previous.ready) return true;
  if (next.policy?.endsWith(':denied')) return true;
  const team = (policy: string | null | undefined) => policy?.split(':')[0];
  if (
    previous.policy != null &&
    previous.policy !== 'none' &&
    team(previous.policy) !== team(next.policy)
  )
    return true;
  // Older native binaries still clear on a same-team visibility advance;
  // current owners keep the generation for it.
  return (
    previous.ready &&
    previous.account === next.account &&
    previous.policy != null &&
    previous.policy === next.policy &&
    next.policy.endsWith(':allowed')
  );
}

function completesSameSlotObservation(
  current: CacheAuthority | undefined,
  next: CacheAuthority,
  source: 'snapshot' | 'current' | 'transition'
): boolean {
  if (
    !current ||
    current.generation !== next.generation ||
    current.account !== next.account ||
    current.policy !== next.policy ||
    !next.ready
  )
    return false;
  const sameOrEnrichedRevision =
    current.visibilityRevision == null ||
    current.visibilityRevision === (next.visibilityRevision ?? null);
  if (!sameOrEnrichedRevision) return false;
  if (source === 'transition' && !current.ready) return true;
  return (
    (source === 'transition' || source === 'current') &&
    current.ready &&
    current.visibilityRevision == null &&
    next.visibilityRevision != null
  );
}

/** Host-local observations of owner-issued generations, with no policy authority. */
export function createAuthorityObserver(identity: string) {
  let current: CacheAuthority | undefined;
  let version = 0;
  const listeners = new Set<(authority: CacheAuthority) => void>();
  const clearedListeners = new Set<() => void>();
  const observer = {
    snapshot: () => current,
    version: () => version,
    observe(
      value: unknown,
      expectedVersion = version,
      source: 'snapshot' | 'current' | 'transition' = 'snapshot'
    ) {
      const next = parseCacheAuthority(value);
      if (next.identity !== identity) throw new StaleCacheAuthorityError();
      const changed =
        current?.generation !== next.generation ||
        current.ready !== next.ready ||
        current.account !== next.account ||
        current.policy !== next.policy ||
        (current.visibilityRevision ?? null) !==
          (next.visibilityRevision ?? null);
      // An owner completion can follow its begin event or an event that omitted
      // `visibilityRevision` for older `.strict()` OTA bundles. A delayed read
      // cannot undo an account witness, readiness, or revision already observed.
      const completesTransition = completesSameSlotObservation(
        current,
        next,
        source
      );
      if (expectedVersion !== version && changed && !completesTransition) {
        // A current() handshake may race a validated owner push. It can use
        // that newer observation only after validating this reply's protocol
        // and identity; stale proof completions must still reject.
        if (source === 'current' && current) return current;
        throw new StaleCacheAuthorityError();
      }
      const previous = current;
      current = next;
      rememberGeneration(next);
      if (changed) {
        version += 1;
        for (const listener of listeners) listener(next);
        if (authorityClearedStorage(previous, next))
          for (const listener of clearedListeners) listener();
      }
      return next;
    },
    observeCurrent(value: unknown, expectedVersion = version): CacheAuthority {
      return observer.observe(value, expectedVersion, 'current');
    },
    onChanged(callback: (authority: CacheAuthority) => void) {
      listeners.add(callback);
      return () => {
        listeners.delete(callback);
      };
    },
    /** The owner emptied its storage, keeping the queue. */
    onStorageCleared(callback: () => void) {
      clearedListeners.add(callback);
      return () => {
        clearedListeners.delete(callback);
      };
    },
    reset() {
      current = undefined;
      version += 1;
    },
  };
  return observer;
}

/** Rust generation errors cross IPC as strings. Keep their retry semantics. */
export function cacheAuthorityError(error: unknown): Error {
  const value = error instanceof Error ? error : new Error(String(error));
  return value.message.includes(
    'cache authority changed; obtain a new permission proof'
  ) ||
    value.message.includes(
      'cache response belongs to an older session generation'
    )
    ? new StaleCacheAuthorityError()
    : value;
}
