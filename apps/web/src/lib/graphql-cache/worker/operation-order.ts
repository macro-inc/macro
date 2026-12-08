import { match, P } from 'ts-pattern';
import type { CacheRequest } from '../protocol';

/**
 * How an operation's teardown and its writes order the queue.
 *
 * Tearing down operation X removes X's registration in the engine: the
 * records it depends on and its retained watch view. Nothing else reads or
 * changes that state, so a teardown only has to keep three things true, and
 * all three are about X:
 *
 * 1. A request about X queued before the teardown runs before it. A read of
 *    X run after it would register X again, for a view that is gone.
 * 2. A request about X queued after the teardown runs after it. A remount's
 *    read run before it would have its registration removed, and the view
 *    would stop hearing about changes.
 * 3. A read of X queued after the teardown never shares an answer with one
 *    queued before it, so a remount always registers afresh.
 *
 * Every other request may pass the teardown either way. Whether a write runs
 * before or after it changes whether that write names X among the operations
 * it affected: a page ignores news of a view it unmounted, and a remount that
 * hears of a write its own read already saw only reads again. A watch read
 * that passes a teardown can also evict another view at the watch limit,
 * which only makes that view's next update a full read.
 *
 * A network write about X (its answer, or a write X started) runs below
 * reads, but X's own reads never pass it:
 *
 * 4. A read of X queued after a write about X runs after it. X shows the
 *    network answer before the write lands, and the write does not name X
 *    among the operations it changed, so a read of X that ran first would
 *    show X the cache from before its own answer, and nothing would correct
 *    it. The worker queues a read of X that was waiting when the write
 *    arrived behind the write as well (`readsAfter`), unless a teardown of X
 *    or a lifecycle barrier stands between them.
 */

/**
 * The operations a request registers, reads for, or tears down. Every kind
 * is listed, so a new one has to say whether a teardown orders it.
 */
export function operationsOf(request: CacheRequest): readonly string[] {
  return (
    match(request)
      .with({ kind: 'teardown' }, ({ opId }) => [opId])
      .with({ kind: 'read' }, ({ opId }) => (opId === undefined ? [] : [opId]))
      .with({ kind: 'write' }, ({ registration, originOpId }) => [
        ...(registration ? [registration.opId] : []),
        ...(originOpId === undefined ? [] : [originOpId]),
      ])
      .with({ kind: 'enqueue-optimistic-mutation' }, ({ originOpId }) =>
        originOpId === undefined ? [] : [originOpId]
      )
      .with(
        {
          kind: P.union(
            'init',
            'current-revision',
            'current-storage-generation',
            'current-authority',
            'transition-authority',
            'inspect-mutations',
            'hydrate',
            'claim-next-mutation',
            'defer-optimistic-write',
            'commit-optimistic-write',
            'rollback-optimistic-write',
            'read-records-by-keys',
            'search',
            'entity-filter',
            'calendar-range',
            'calendar-commit',
            'channel-timeline',
            'channel-timeline-commit',
            'channel-timeline-evict',
            'channel-timeline-stats',
            'inspect-query',
            'inspect-query-variants',
            'invalidate',
            'delete-records',
            'clear',
            'people-context',
            'people-update',
            'people-search',
            'people-references',
            'people-sql',
            'contact-snapshot',
            'contact-reconcile',
            'sync-start',
            'sync-stop',
            'sync-fence',
            'sync-lanes'
          ),
        },
        () => []
      )
      // A kind from a newer page orders nothing here; running it rejects it.
      .exhaustive(() => [])
  );
}

type Indexed = {
  /** A routed request, or work of the worker's own (a sync run's step). */
  request: { readonly kind: string };
  /** `operationsOf(request)`. */
  ops: readonly string[];
  /** Its place in arrival order: a request queued later has a larger one. */
  seq: number;
};

/**
 * The queued requests about each operation, in queue order, kept as
 * requests join and leave the queue. A pick asks it what a request waits
 * for in a few map reads, instead of walking the queue ahead of it.
 */
export class OperationIndex<T extends Indexed> {
  private readonly touches = new Map<string, T[]>();
  private readonly teardowns = new Map<string, T[]>();
  /** The network writes about each operation. */
  private readonly writes = new Map<string, T[]>();
  private queuedTeardowns = 0;
  private queuedWrites = 0;

  /** Whether any queued request is a teardown. */
  get hasTeardowns(): boolean {
    return this.queuedTeardowns > 0;
  }

  /**
   * Whether any queued request is a teardown or a write about an operation:
   * without one, nothing waits for anything here.
   */
  get ordersAny(): boolean {
    return this.queuedTeardowns > 0 || this.queuedWrites > 0;
  }

  add(queued: T): void {
    const teardown = queued.request.kind === 'teardown';
    const write = isOperationWrite(queued);
    for (const op of queued.ops) {
      append(this.touches, op, queued);
      if (teardown) append(this.teardowns, op, queued);
      if (write) append(this.writes, op, queued);
    }
    if (teardown) this.queuedTeardowns += 1;
    if (write) this.queuedWrites += 1;
  }

  remove(queued: T): void {
    const teardown = queued.request.kind === 'teardown';
    const write = isOperationWrite(queued);
    for (const op of queued.ops) {
      drop(this.touches, op, queued);
      if (teardown) drop(this.teardowns, op, queued);
      if (write) drop(this.writes, op, queued);
    }
    if (teardown) this.queuedTeardowns -= 1;
    if (write) this.queuedWrites -= 1;
  }

  /**
   * The request queued ahead of `queued` that it waits for, if any. A
   * teardown waits for the first request about its operation; a read waits
   * for the first teardown of, or network write about, one of its
   * operations; any other request waits for the first teardown of one.
   */
  blockerOf(queued: T): T | undefined {
    if (queued.request.kind === 'teardown')
      return firstAhead(this.touches, queued);
    const teardown = firstAhead(this.teardowns, queued);
    if (queued.request.kind !== 'read') return teardown;
    return earlier(teardown, firstAhead(this.writes, queued));
  }

  /** The reads about `opId` queued after `after` (a `seq`), in queue order. */
  readsAfter(opId: string, after: number): T[] {
    const list = this.touches.get(opId) ?? [];
    return list.filter(
      (queued) => queued.seq > after && queued.request.kind === 'read'
    );
  }

  /**
   * The last request about `opId` queued after `after` (a `seq`) that
   * `matches`, if any. It reads back only as far as `after`.
   */
  lastOf(
    opId: string,
    after: number,
    matches: (queued: T) => boolean
  ): T | undefined {
    const list = this.touches.get(opId);
    if (!list) return undefined;
    for (let index = list.length - 1; index >= 0; index -= 1) {
      const queued = list[index];
      if (queued === undefined || queued.seq <= after) return undefined;
      if (matches(queued)) return queued;
    }
    return undefined;
  }

  /** The last queued teardown of `opId`, if any. */
  lastTeardownOf(opId: string): T | undefined {
    const list = this.teardowns.get(opId);
    return list?.[list.length - 1];
  }

  /**
   * What has to run before `queued` can: its blockers, followed to one that
   * waits for nothing. `roots` remembers them for the rest of a pick, so a
   * long chain is walked once, not once per request on it.
   */
  rootOf(queued: T, roots: Map<T, T> = new Map()): T {
    const chain: T[] = [];
    let root = queued;
    for (
      let blocker = this.blockerOf(root);
      blocker !== undefined;
      blocker = this.blockerOf(root)
    ) {
      const known = roots.get(blocker);
      chain.push(root);
      if (known !== undefined) {
        root = known;
        break;
      }
      root = blocker;
    }
    for (const link of chain) roots.set(link, root);
    return root;
  }
}

/** A network write that names an operation. */
function isOperationWrite(queued: Indexed): boolean {
  return queued.request.kind === 'write' && queued.ops.length > 0;
}

/** The first request in `lists` about one of `queued`'s operations queued
 * ahead of it. */
function firstAhead<T extends Indexed>(
  lists: Map<string, T[]>,
  queued: T
): T | undefined {
  let blocker: T | undefined;
  for (const op of queued.ops) {
    const first = lists.get(op)?.[0];
    if (first !== undefined && first.seq < queued.seq)
      blocker = earlier(blocker, first);
  }
  return blocker;
}

function earlier<T extends Indexed>(
  a: T | undefined,
  b: T | undefined
): T | undefined {
  if (a === undefined) return b;
  if (b === undefined) return a;
  return a.seq <= b.seq ? a : b;
}

function append<T>(lists: Map<string, T[]>, op: string, queued: T): void {
  const list = lists.get(op);
  if (list) list.push(queued);
  else lists.set(op, [queued]);
}

function drop<T>(lists: Map<string, T[]>, op: string, queued: T): void {
  const list = lists.get(op);
  if (!list) return;
  const at = list.indexOf(queued);
  if (at !== -1) list.splice(at, 1);
  if (list.length === 0) lists.delete(op);
}
