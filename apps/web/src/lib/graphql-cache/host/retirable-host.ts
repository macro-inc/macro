import type { PeopleCache } from '../people/host';
import { PEOPLE_UNSUPPORTED } from '../people/protocol';
import type { SyncHost } from '../sync-protocol';
import { createNoopCacheHost } from './noop-host';
import type { CacheHost } from './types';

type RetainedCacheHost = { host: CacheHost; release: () => void };
const retainers = new WeakMap<CacheHost, () => RetainedCacheHost | undefined>();

/** Pin physical storage through logout even if auth retires its public wrapper. */
export function retainCacheHost(
  host: CacheHost
): RetainedCacheHost | undefined {
  if (host.disabled && !host.paused) return;
  const retain = retainers.get(host);
  return retain ? retain() : { host, release() {} };
}

/**
 * Wraps a host that its owner may abandon mid-session. `dispose()` silences
 * subscriptions and routes every later call to the storage-free no-op
 * host. References captured before retirement (the replaced urql client's
 * exchange, query closures) then see a disabled cache: reads miss to the
 * network, writes are dropped, and mutations bypass the durable queue,
 * instead of every call rejecting with "cache worker host was disposed".
 * Physical disposal waits for leases held by admitted writes and their cleanup.
 *
 * A queue head claimed before retirement settles through the host that claimed
 * it: the request for it may be on its way to the server, and its answer must
 * reach the engine, or another page sends it again. The pin lasts until the
 * head settles or its lease runs out.
 */
export function createRetirableCacheHost(inner: CacheHost): CacheHost {
  let current = inner;
  let retained = 0;
  // A retired engine never opens for this wrapper: readers waiting for it stop.
  let markRetired!: () => void;
  const retired = new Promise<void>((resolve) => {
    markRetired = resolve;
  });
  // Resolve the current host at dispatch, including for methods captured before
  // retirement. A retired publisher must never acknowledge a dropped write.
  const people: PeopleCache | undefined = inner.people
    ? {
        async snapshot(request) {
          if (!current.people) return { kind: 'unsupported' };
          return current.people.snapshot(request);
        },
        async reconcile(request, generation) {
          if (!current.people)
            throw new Error('Contact reconciliation is unsupported');
          return current.people.reconcile(request, generation);
        },
        async readSql(request) {
          if (!current.people) return { kind: 'unsupported' };
          return current.people.readSql(request);
        },
        async resolveReferences(request) {
          if (!current.people) return { kind: 'unsupported' };
          return current.people.resolveReferences(request);
        },
        async context(scope) {
          if (!current.people) return { kind: 'unsupported' };
          return current.people.context(scope);
        },
        async update(update, generation) {
          if (!current.people) throw new Error(PEOPLE_UNSUPPORTED);
          return current.people.update(update, generation);
        },
        async search(request) {
          if (!current.people) return { kind: 'unsupported' };
          return current.people.search(request);
        },
      }
    : undefined;
  // The same for the streamed sync: after retirement a start reports
  // `unsupported`, a stop or fence has no run to reach, and no lane state is
  // left to read.
  const sync: SyncHost | undefined = inner.sync
    ? {
        platform: inner.sync.platform,
        start(args) {
          if (!current.sync)
            return Promise.resolve({
              ok: false,
              failure: { kind: 'unsupported' },
            });
          return current.sync.start(args);
        },
        stop: () => current.sync?.stop() ?? Promise.resolve(),
        fence: (keys) => current.sync?.fence(keys) ?? Promise.resolve(),
        lanes: () => current.sync?.lanes() ?? Promise.resolve([]),
      }
    : undefined;
  const claimedHeads = new Map<string, () => void>();
  const pinClaimedHead = (
    transactionId: string,
    { nowMs, leaseExpiresAtMs }: { nowMs: number; leaseExpiresAtMs: number }
  ) => {
    if (claimedHeads.has(transactionId)) return;
    const pin = retain();
    if (!pin) return;
    let expiry: ReturnType<typeof setTimeout> | undefined;
    const release = () => {
      clearTimeout(expiry);
      if (claimedHeads.get(transactionId) === release)
        claimedHeads.delete(transactionId);
      pin.release();
    };
    // Past its lease another page may claim the head; nothing is left to keep.
    expiry = setTimeout(release, Math.max(0, leaseExpiresAtMs - nowMs));
    claimedHeads.set(transactionId, release);
  };
  /** Settles a head through the host that claimed it, then lets that host go. */
  const settle = async <T>(
    transactionId: string,
    call: (host: CacheHost) => Promise<T>
  ): Promise<T> => {
    const release = claimedHeads.get(transactionId);
    if (!release) return call(current);
    try {
      return await call(inner);
    } finally {
      release();
    }
  };
  const wrapper: CacheHost = {
    clientId: inner.clientId,
    people,
    get authority() {
      return current.authority;
    },
    get liveQueries() {
      return current.liveQueries;
    },
    get liveQueryRows() {
      return current.liveQueryRows;
    },
    get disabled() {
      return current.disabled;
    },
    // A retired host routes to the no-op host, which is always ready.
    // Not the no-op host's "always ready": a retired cache is one that never
    // opened, so a reader waiting to write after it opens gives up.
    isReady: () => current === inner && (inner.isReady?.() ?? true),
    whenReady: () =>
      current === inner
        ? Promise.race([inner.whenReady?.() ?? Promise.resolve(), retired])
        : Promise.resolve(),
    get paused() {
      return current.paused;
    },
    currentRevision: () => current.currentRevision(),
    currentStorageGeneration: () => current.currentStorageGeneration(),
    readQuery: (args) => current.readQuery(args),
    watchQuery: (args) =>
      current.watchQuery?.(args) ?? Promise.resolve({ kind: 'unsupported' }),
    readRecordsByKeys: (args) => current.readRecordsByKeys(args),
    search: (args, options) => current.search(args, options),
    entityFilter: (args, options) => current.entityFilter(args, options),
    calendarRange: (args) => current.calendarRange(args),
    calendarCommit: (args, generation) =>
      current.calendarCommit(args, generation),
    channelTimeline: (args) => current.channelTimeline(args),
    channelTimelineCommit: (args, generation) =>
      current.channelTimelineCommit(args, generation),
    channelTimelineEvict: (args) => current.channelTimelineEvict(args),
    channelTimelineStats: () => current.channelTimelineStats(),
    writeQuery: (args) => current.writeQuery(args),
    hydrateQuery: (args) => current.hydrateQuery(args),
    async enqueueOptimisticMutation(args, claim) {
      const host = current;
      const result = await host.enqueueOptimisticMutation(args, claim);
      if (host === inner && result.initialClaim.kind === 'claimed')
        pinClaimedHead(result.initialClaim.mutation.transactionId, claim);
      return result;
    },
    inspectQueryVariants: (args) => current.inspectQueryVariants(args),
    inspectQuery: (args) => current.inspectQuery(args),
    inspectMutations: () =>
      current.inspectMutations?.() ??
      Promise.reject(new Error('Queue inspection is unavailable')),
    async claimNextMutation(owner, nowMs, leaseExpiresAtMs) {
      const host = current;
      const head = await host.claimNextMutation(owner, nowMs, leaseExpiresAtMs);
      if (head && host === inner)
        pinClaimedHead(head.transactionId, { nowMs, leaseExpiresAtMs });
      return head;
    },
    deferOptimisticWrite: (
      transactionId,
      claim,
      nextAttemptAtMs,
      error,
      serverFailure
    ) =>
      settle(transactionId, (host) =>
        host.deferOptimisticWrite(
          transactionId,
          claim,
          nextAttemptAtMs,
          error,
          serverFailure
        )
      ),
    commitOptimisticWrite: (transactionId, claim, args) =>
      settle(transactionId, (host) =>
        host.commitOptimisticWrite(transactionId, claim, args)
      ),
    rollbackOptimisticWrite: (transactionId, claim, error, errorCode) =>
      settle(transactionId, (host) =>
        host.rollbackOptimisticWrite(transactionId, claim, error, errorCode)
      ),
    invalidate: (keys) => current.invalidate(keys),
    deleteRecords: (keys, generation) =>
      current.deleteRecords(keys, generation),
    teardown: (opKey) => current.teardown(opKey),
    clear: () => current.clear(),
    ...(sync ? { sync } : {}),
    onOpsAffected: (cb) =>
      current.onOpsAffected((...args) => {
        if (current === inner) cb(...args);
      }),
    onCacheChanged: (cb, options) =>
      current.onCacheChanged((...args) => {
        if (current === inner) cb(...args);
      }, options),
    onCacheGenerationChanged: (cb) =>
      current.onCacheGenerationChanged((...args) => {
        if (current === inner) cb(...args);
      }),
    onOwnerReady: (cb) =>
      current.onOwnerReady?.(() => {
        if (current === inner) cb();
      }) ?? (() => undefined),
    onMutationSettled: (cb) =>
      current.onMutationSettled((...args) => {
        if (current === inner) cb(...args);
      }),
    onChannelChanged: (cb) =>
      current.onChannelChanged((...args) => {
        if (current === inner) cb(...args);
      }),
    dispose() {
      if (current !== inner) return;
      current = createNoopCacheHost();
      markRetired();
      if (retained === 0) inner.dispose();
    },
  };
  const retain = () => {
    if (current !== inner && retained === 0) return;
    retained += 1;
    let released = false;
    return {
      host: inner,
      release() {
        if (released) return;
        released = true;
        retained -= 1;
        if (retained === 0 && current !== inner) inner.dispose();
      },
    };
  };
  retainers.set(wrapper, retain);
  // An existing lease may need an independent pin for a later serialized wipe.
  // It can clone ownership after public retirement, but not after disposal.
  retainers.set(inner, retain);
  return wrapper;
}
