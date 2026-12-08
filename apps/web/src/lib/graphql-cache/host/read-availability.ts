import type { CacheRequest } from '../protocol';
import { visibleTimeout } from './visible-timeout';

/** Only RPCs that cannot durably change storage may time out or bypass a handoff. */
export function isReadOnlyCacheRequest(kind: CacheRequest['kind']): boolean {
  return (
    kind === 'current-revision' ||
    kind === 'current-storage-generation' ||
    kind === 'read' ||
    kind === 'read-records-by-keys' ||
    kind === 'search' ||
    kind === 'people-references' ||
    kind === 'people-sql' ||
    kind === 'contact-snapshot' ||
    kind === 'entity-filter' ||
    kind === 'calendar-range' ||
    kind === 'channel-timeline' ||
    kind === 'channel-timeline-stats' ||
    kind === 'people-context' ||
    kind === 'people-search' ||
    kind === 'inspect-mutations' ||
    kind === 'inspect-query' ||
    kind === 'inspect-query-variants' ||
    // Stopping and fencing change no storage; a parked engine has no run.
    kind === 'sync-stop' ||
    kind === 'sync-fence' ||
    kind === 'sync-lanes'
  );
}

/** Requests that neither return nor store cached content. */
function isControlCacheRequest(kind: CacheRequest['kind']): boolean {
  return (
    kind === 'init' ||
    kind === 'current-authority' ||
    kind === 'transition-authority' ||
    kind === 'claim-next-mutation' ||
    kind === 'defer-optimistic-write' ||
    kind === 'rollback-optimistic-write' ||
    kind === 'teardown' ||
    kind === 'clear'
  );
}

/**
 * Whose generation a request carries. Reads and removals hold no fetched
 * content, so a host stamps them with the generation it observes, and control
 * requests carry none. Every other request, including any kind added later,
 * stores content and must carry the generation that content was captured under.
 */
export function cacheRequestStamp(
  kind: CacheRequest['kind']
): 'observed' | 'captured' | 'none' {
  if (
    isReadOnlyCacheRequest(kind) ||
    kind === 'invalidate' ||
    kind === 'delete-records' ||
    kind === 'channel-timeline-evict'
  )
    return 'observed';
  if (isControlCacheRequest(kind)) return 'none';
  return 'captured';
}

/**
 * How long a write waits for an owner while a page is visible: in the page
 * while its host waits for its handshake, then at the coordinator.
 */
export const QUEUED_WRITE_TIMEOUT_MS = 30_000;

/** A write its caller can be told was never made: one that stores content
 * and is no mutation settlement. A removal is not: dropping it would leave
 * what it removes. */
export function isRefusableWrite(kind: CacheRequest['kind']): boolean {
  return (
    cacheRequestStamp(kind) === 'captured' &&
    kind !== 'commit-optimistic-write' &&
    kind !== 'rollback-optimistic-write' &&
    kind !== 'defer-optimistic-write'
  );
}

/** Interrupts startup waits: a read's or a refusable write's when it expires,
 * a read's when the owner change blocks, a write's when nothing can open the
 * database. Never cancels initialization. */
export class CacheReadAvailability {
  private unavailable: Error | undefined;
  private paused = false;
  private readonly waiting = new Set<(error: Error) => void>();
  private readonly waitingWrites = new Set<(error: Error) => void>();

  get error(): Error | undefined {
    return this.unavailable;
  }

  get timeoutsPaused(): boolean {
    return this.paused;
  }

  wait(): void {
    this.paused = true;
    this.unavailable = undefined;
  }

  block(error: Error): void {
    this.paused = true;
    this.unavailable = error;
    for (const reject of this.waiting) reject(error);
    this.waiting.clear();
  }

  /** Like `block`, for writes that wait for a handshake too. */
  blockAll(error: Error): void {
    this.block(error);
    for (const reject of this.waitingWrites) reject(error);
    this.waitingWrites.clear();
  }

  resume(): void {
    this.paused = false;
    this.unavailable = undefined;
  }

  /** `expiresAfter` bounds the wait; nothing is sent before it ends, so an
   * expired or aborted wait leaves nothing behind. A `held` write is not
   * given up by `blockAll`. */
  async waitUntilReady(
    initialize: () => Promise<void>,
    admission: 'read' | 'write' | 'held',
    expiresAfter?: {
      timeoutMs: number;
      error: () => Error;
      signal?: AbortSignal;
      superseded: () => Error;
    }
  ): Promise<void> {
    const readOnly = admission === 'read';
    if (readOnly && this.unavailable) throw this.unavailable;
    const bound = expiresAfter;
    if (bound?.signal?.aborted) throw bound.superseded();
    let rejectWait: ((error: Error) => void) | undefined;
    const blocked = new Promise<never>((_resolve, reject) => {
      rejectWait = reject;
      if (readOnly) this.waiting.add(reject);
      if (admission === 'write') this.waitingWrites.add(reject);
    });
    const stopTimeout =
      bound &&
      visibleTimeout(() => rejectWait?.(bound.error()), bound.timeoutMs);
    const onAbort = () => {
      if (bound) rejectWait?.(bound.superseded());
    };
    bound?.signal?.addEventListener('abort', onAbort, { once: true });
    try {
      // Both read and write startup waits take the same microtask path so
      // making reads interruptible cannot reorder admission ahead of writes.
      await Promise.race([initialize(), blocked]);
      if (readOnly && this.unavailable) throw this.unavailable;
    } finally {
      stopTimeout?.();
      bound?.signal?.removeEventListener('abort', onAbort);
      if (rejectWait) {
        this.waiting.delete(rejectWait);
        this.waitingWrites.delete(rejectWait);
      }
    }
  }
}
