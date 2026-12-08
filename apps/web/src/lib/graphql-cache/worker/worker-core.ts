/**
 * Dedicated engine-worker core: owns the elected browser WASM engine, serves
 * coordinator-routed RPCs, and fans out invalidations.
 */

import { fireAndForget } from '@core/util/fireAndForget';
import { Telemetry } from '@macro-inc/observability';
import { match } from 'ts-pattern';
import type { CacheAuthority } from '../authority';
import {
  cacheRequestStamp,
  isReadOnlyCacheRequest,
} from '../host/read-availability';
import { executePeopleRequest } from '../people/worker';
import type {
  AffectedOperationsResult,
  CachePush,
  CacheRequest,
  CacheResponse,
  CacheRevision,
  CacheRevisionResult,
  CalendarCommitCacheResult,
  CalendarRangeCacheResult,
  ChannelTimelineCacheResult,
  ChannelTimelineCommitCacheResult,
  ChannelTimelineEvictCacheResult,
  ChannelTimelineStatsCacheResult,
  EnqueueOptimisticMutationResult,
  EntityFilterCacheResult,
  HydrationResult,
  ReadRecordsByKeysResult,
  ReadResult,
  SearchCachePage,
  WriteResult,
} from '../protocol';
import {
  isTypedSearch,
  isTypedSearchRowRead,
  LOCAL_COMMIT_FAILED,
  parseCacheRevision,
  parseStorageGeneration,
} from '../protocol';
import {
  type CacheTelemetryRecorderLike,
  classifyCacheError,
  describeCacheError,
  isolateCacheTelemetry,
  isStorageTransactionRequest,
  operationCategoryForRequest,
} from '../telemetry';
import {
  type CacheQueueState,
  cacheDatabaseIdentity,
} from './coordinator-protocol';
import { OperationIndex, operationsOf } from './operation-order';
import {
  CacheSyncDriver,
  type SyncAppliedWire,
  type SyncEngine,
  type SyncStep,
  syncFailureKindOf,
} from './sync-driver';
import {
  type CacheAttachmentFactsStep,
  type CacheEngine,
  type CacheEngineHydrationResult,
  type CacheOpenOutcome,
  type CacheOpenResult,
  type CacheOpenSchemaChange,
  type CacheQueueCrossing,
  type CacheWalCheckpoint,
  loadCacheWasm,
} from './wasm-module';

const isOwnerLockUnavailable = (error: unknown): boolean =>
  typeof error === 'object' &&
  error !== null &&
  'cacheOwnerLockUnavailable' in error &&
  error.cacheOwnerLockUnavailable === true;

/** WASM gave up on database files another context kept open. */
const isStorageBusy = (error: unknown): boolean =>
  typeof error === 'object' &&
  error !== null &&
  'cacheStorageBusy' in error &&
  error.cacheStorageBusy === true;

/** An older WASM artifact carries no queue across a reset. */
const queueAfterOpen = (
  outcome: CacheOpenOutcome,
  queue: CacheQueueCrossing | undefined
): CacheQueueState => {
  const crossing = queue?.outcome ?? 'none';
  const untouched = outcome === 'opened-existing' && crossing === 'none';
  return crossing === 'kept' || untouched ? 'preserved' : 'reset';
};

type PortLike = {
  postMessage(msg: unknown): void;
};

type RequestWaiter = {
  resolve: (value: unknown) => void;
  reject: (error: unknown) => void;
};

/** One step of the worker's own streamed sync run, queued like a hydrate. */
type SyncTask = {
  kind: 'sync-task';
  step: SyncStep;
  run: (engine: CacheEngine) => Promise<unknown>;
};

/** A routed request, or a step of a sync run. */
type QueuedWork = CacheRequest | SyncTask;

type QueuedEngineRequest = {
  request: QueuedWork;
  priority: number;
  readSignature?: string;
  /** The operations it is about (`operationsOf`), which teardowns and
   * network writes order. */
  ops: readonly string[];
  /** Its place in arrival order, for `OperationIndex`; a read a network
   * write moves behind it takes a new one. */
  seq: number;
  waiters: RequestWaiter[];
  /** When the first of its waiters arrived, on the core's monotonic clock. */
  enqueuedAt: number;
  /** Changes no storage (`isReadOnlyCacheRequest`); a sync step never is. */
  readOnly: boolean;
  /** One storage transaction (`isStorageTransactionRequest`); a sync step
   * reports its own writes. */
  storageTransaction: boolean;
};

// A page gives up on a request after 10 s; reporting from 1 s shows what held
// the engine on the way there.
const SLOW_REQUEST_MS = 1_000;

/**
 * A hydrate or network write between its slices, ranked as the first
 * request queued: its own priority, and the operations whose requests wait
 * for its commit.
 */
type RunningWrite = {
  priority: number;
  ops: readonly string[];
};

/** Whether `queued` is about an operation the `running` write is about. */
function waitsOnRunning(
  queued: QueuedEngineRequest,
  running: RunningWrite | undefined
): boolean {
  return (
    running !== undefined && queued.ops.some((op) => running.ops.includes(op))
  );
}

/** Where the time of a write run in slices went, for `slow_request`. */
type WriteSlices = {
  prepareMs: number;
  /** Projection passes and the stage, each before the commit. */
  slices: number;
  longestSliceMs: number;
  writeCommitMs: number;
  readsBetweenMs: number;
};

export interface CacheWorkerCoreOptions {
  /** Atomically recovery-wipes before any Turso open during initialization. */
  recoveryOpen?: boolean;
  /** Called once when WASM latches a reset-required storage failure. */
  onStorageResetRequired?: (error: Error) => void;
  /** Called when opening gave up on database files another context kept
   * open. The failed request's response carries only the message. */
  onStorageBusy?: () => void;
  /** Reports the bounded open outcome to the coordinator transport. */
  onInitializationOutcome?: (
    outcome: CacheOpenOutcome,
    queue: CacheQueueState
  ) => void;
  /**
   * Runs once WASM holds the database owner lock and before it touches OPFS;
   * opening proceeds when the returned promise resolves.
   */
  onOwnerLockAcquired?: () => Promise<void>;
  /**
   * With `onOwnerLockAcquired`, opening never queues for the owner lock. This
   * runs with the 1-based attempt that found it held elsewhere: resolve to
   * try again, or reject to give up without touching storage.
   */
  onOwnerLockBusy?: (attempt: number) => Promise<void>;
  telemetry?: CacheTelemetryRecorderLike;
  /** Injectable clocks and cadence for payload-free diagnostics tests. */
  monotonicNow?: () => number;
  wallClockNow?: () => number;
  queueDiagnosticsIntervalMs?: number;
  queueDiagnosticsTimeoutMs?: number;
  /** Calls `resume` once the messages already delivered have been handled. */
  afterArrivedMessages?: (resume: () => void) => void;
  /** Calls `run` once the engine has been quiet; returns a cancel. */
  afterQuiet?: (run: () => void) => () => void;
  /** Calls `run` after `ms`; returns a cancel. */
  afterDelay?: (run: () => void, ms: number) => () => void;
}

// A burst that keeps arriving must not hold back the requests already here.
const MAX_ARRIVAL_YIELDS = 256;
// How long the reads between two slices of a write may run before the write
// takes its next slice, so a stream of reads can't hold its commit back.
const READS_BETWEEN_SLICES_MS = 50;

/** Runs `resume` in a later task, after a message that was already waiting. */
function afterArrivedMessages(resume: () => void): void {
  const { port1, port2 } = new MessageChannel();
  port1.onmessage = () => {
    port1.close();
    resume();
  };
  port2.postMessage(undefined);
}

/**
 * How long the engine stays quiet before it copies the WAL: long enough for
 * the requests a page sends on an answer (the boot reads after an open, the
 * re-reads after a write's change notice) to arrive and run first.
 */
const IDLE_CHECKPOINT_QUIET_MS = 100;

function afterDelay(run: () => void, ms: number): () => void {
  const timer = setTimeout(run, ms);
  return () => clearTimeout(timer);
}

function afterQuiet(run: () => void): () => void {
  return afterDelay(run, IDLE_CHECKPOINT_QUIET_MS);
}

/**
 * Cache COMMITs append to the WAL without flushing it (queue writes flush
 * themselves). The worker flushes it once the engine has been quiet this
 * long, so a burst of writes pays one flush...
 */
const WAL_FLUSH_QUIET_MS = 250;
/** ...and at the latest this long after the first write it holds, between
 * two requests if the engine never goes quiet. Up to this much of the newest
 * cache writes can be lost to an OS crash or power loss, never to a closed
 * tab or a killed browser. */
const WAL_FLUSH_MAX_DELAY_MS = 2_000;
/** A deferred flush this slow is reported, like a slow statement; the
 * flushes' totals ride on `graphql_cache.storage_io`. */
const WAL_FLUSH_SLOW_MS = 200;

// Backfill hydration is cache warming, so foreground reads may overtake it.
// Hydration and authoritative writes still retain arrival order so stale
// hydration cannot overwrite a newer queued response.
const BACKGROUND_HYDRATION_PRIORITY = -1;
// A network answer lands a moment later than a read someone waits on: the
// read sees the cache as it was, and the write's cache change refreshes it.
// An operation's own reads never pass its write (`operation-order.ts`).
const NETWORK_WRITE_PRIORITY = 0;
const NORMAL_READ_PRIORITY = 1;
const USER_VISIBLE_READ_PRIORITY = 2;
// Someone is typing and waiting on it, and unlike a list read it has no
// network fallback, so it runs before the rereads of lists already on screen.
const TYPED_SEARCH_PRIORITY = 3;
// A change made on this device shows in every read after it.
const LOCAL_CHANGE_PRIORITY = 4;

/**
 * Reads may reorder while they overlap, but never across lifecycle barriers.
 * An operation's teardown orders only the requests about that operation
 * (`operation-order.ts`).
 */
function isOrderingBarrier(request: QueuedWork): boolean {
  return (
    request.kind === 'current-authority' ||
    request.kind === 'transition-authority' ||
    request.kind === 'init' ||
    request.kind === 'current-storage-generation' ||
    request.kind === 'clear'
  );
}

/**
 * A new engine, cleared storage or a permission transition that can retire
 * records: not even a typed search runs ahead. A transition that repeats an
 * authority already settled (`settled`) changes nothing, so a search passes
 * it as it passes other fences.
 */
function stopsTypedSearch(
  request: QueuedWork,
  settled: CacheAuthority | undefined
): boolean {
  if (request.kind === 'transition-authority')
    return !repeatsSettledAuthority(request, settled);
  return request.kind === 'init' || request.kind === 'clear';
}

/**
 * Whether a transition asks for the policy the engine already holds, settled,
 * at the generation it expects. The engine changes a generation's policy only
 * to fill an empty one and issues a new generation for any other change, and
 * a generation once ready stays ready. So when it runs, either the generation
 * is still the expected one and the transition returns unchanged, or it moved
 * and the transition is refused as stale: neither writes anything
 * (`transition_authority` in cache-core).
 */
function repeatsSettledAuthority(
  request: Extract<QueuedWork, { kind: 'transition-authority' }>,
  settled: CacheAuthority | undefined
): boolean {
  return (
    settled !== undefined &&
    settled.ready &&
    settled.identity === request.identity &&
    settled.generation === request.expected &&
    settled.policy === request.policy
  );
}

/** A change made on this device rather than a result from the network. */
function isLocalChange(request: QueuedWork): boolean {
  return (
    request.kind === 'enqueue-optimistic-mutation' ||
    request.kind === 'defer-optimistic-write' ||
    request.kind === 'commit-optimistic-write' ||
    request.kind === 'rollback-optimistic-write'
  );
}

function isAuthoritativeWrite(request: QueuedWork): boolean {
  // A calendar commit records coverage for data written just before it, so it
  // must never overtake that write or hydration. Sync writes are hydration:
  // they keep arrival order with other writes.
  return (
    request.kind === 'sync-task' ||
    request.kind === 'write' ||
    request.kind === 'hydrate' ||
    request.kind === 'people-update' ||
    request.kind === 'commit-optimistic-write' ||
    request.kind === 'delete-records' ||
    request.kind === 'calendar-commit' ||
    request.kind === 'channel-timeline-commit' ||
    request.kind === 'channel-timeline-evict'
  );
}

function revisionAdvancementCategory(
  request: CacheRequest
):
  | 'authoritative-write'
  | 'optimistic-enqueue'
  | 'optimistic-commit'
  | 'optimistic-rollback'
  | 'external-invalidation'
  | 'deletion'
  | 'clear'
  | undefined {
  return match(request.kind)
    .with(
      'write',
      'hydrate',
      'people-update',
      'calendar-commit',
      'channel-timeline-commit',
      () => 'authoritative-write' as const
    )
    .with('enqueue-optimistic-mutation', () => 'optimistic-enqueue' as const)
    .with('commit-optimistic-write', () => 'optimistic-commit' as const)
    .with('rollback-optimistic-write', () => 'optimistic-rollback' as const)
    .with('invalidate', () => 'external-invalidation' as const)
    .with('delete-records', 'channel-timeline-evict', () => 'deletion' as const)
    .with('clear', () => 'clear' as const)
    .otherwise(() => undefined);
}

function requestPriority(request: QueuedWork): number {
  // The debug view's lane read runs with the sync's own tasks, so polling it
  // never goes ahead of a read or write someone waits on.
  if (
    request.kind === 'sync-task' ||
    request.kind === 'sync-lanes' ||
    request.kind === 'hydrate' ||
    request.kind === 'people-update' ||
    request.kind === 'channel-timeline-evict'
  )
    return BACKGROUND_HYDRATION_PRIORITY;
  // A channel page is only read to paint an open channel or thread.
  if (request.kind === 'channel-timeline') return USER_VISIBLE_READ_PRIORITY;
  if (isTypedSearch(request)) return TYPED_SEARCH_PRIORITY;
  if (request.kind === 'read') {
    return request.priority === 'user-visible'
      ? USER_VISIBLE_READ_PRIORITY
      : NORMAL_READ_PRIORITY;
  }
  if (
    request.kind === 'write' ||
    request.kind === 'calendar-commit' ||
    request.kind === 'channel-timeline-commit'
  )
    return NETWORK_WRITE_PRIORITY;
  if (
    request.kind === 'enqueue-optimistic-mutation' ||
    request.kind === 'claim-next-mutation' ||
    request.kind === 'commit-optimistic-write' ||
    request.kind === 'rollback-optimistic-write' ||
    request.kind === 'invalidate' ||
    request.kind === 'delete-records'
  ) {
    return LOCAL_CHANGE_PRIORITY;
  }
  return NORMAL_READ_PRIORITY;
}

/** Exact active-operation reads can share one denormalization/storage pass. */
function readSignature(request: QueuedWork): string | undefined {
  if (request.kind !== 'read' || request.opId === undefined) return;
  return JSON.stringify([
    request.generation ?? null,
    request.opId,
    request.query,
    request.operationName ?? null,
    request.variables ?? null,
    request.entityResolvers ?? null,
    request.watch ?? null,
  ]);
}

export class CacheWorkerCore {
  private engine: CacheEngine | undefined;
  private initPromise: Promise<void> | undefined;
  private scope: string | undefined;
  /** Serializes engine calls while allowing safe read prioritization. */
  private readonly queue: QueuedEngineRequest[] = [];
  private readonly operations = new OperationIndex<QueuedEngineRequest>();
  /** The queued ordering barriers, in queue order. */
  private readonly queuedBarriers: QueuedEngineRequest[] = [];
  private nextSeq = 0;
  private running = false;
  /** Between two requests, while arrivals join the queue. */
  private yielding = false;
  /** The hydrate or network write between its slices, if one is. */
  private runningWrite: RunningWrite | undefined;
  /** How the write run in slices last spent its time, until it is reported. */
  private writeSlices: WriteSlices | undefined;
  /** A request that can write ran since the last WAL checkpoint. */
  private checkpointPending = false;
  /** The engine may hold Mail attachment facts still to write. */
  private attachmentFactsPending = false;
  private cancelIdleCheckpoint: (() => void) | undefined;
  /** When a request that can write first ran since the last WAL flush. */
  private unflushedSince: number | undefined;
  /** The WAL flush runs before the next request. */
  private walFlushDue = false;
  private cancelWalFlush: (() => void) | undefined;
  private readonly afterArrivedMessages: (resume: () => void) => void;
  private readonly afterQuiet: (run: () => void) => () => void;
  private readonly afterDelay: (run: () => void, ms: number) => () => void;
  private acceptingRequests = true;
  private activeRequestHandlers = 0;
  private readonly drainWaiters = new Set<() => void>();
  private resetRequiredReported = false;
  private executingAuthority: string | undefined;
  /** The last authority the engine reported (`repeatsSettledAuthority`). */
  private settledAuthority: CacheAuthority | undefined;
  private hotCapacity: number | undefined;
  private readonly ports = new Set<PortLike>();
  private readonly telemetry: CacheTelemetryRecorderLike;
  private readonly now: () => number;
  private readonly wallClockNow: () => number;
  private readonly queueDiagnosticsIntervalMs: number;
  private readonly queueDiagnosticsTimeoutMs: number;
  private lastQueueDiagnosticsAt = Number.NEGATIVE_INFINITY;
  private latestQueueDiagnostics:
    | { depth: number; oldestCreatedAtMs?: number }
    | undefined;
  private cancelQueueDiagnostics: (() => void) | undefined;
  /** At most one streamed sync run per engine (one engine per database). */
  private readonly sync = new CacheSyncDriver({
    runTask: (task, step) => this.enqueueSyncTask(task, step),
    publish: (applied) => this.publishSync(applied),
    reportEngineError: (error) => this.reportResetRequired(error),
  });

  constructor(private readonly options: CacheWorkerCoreOptions = {}) {
    this.telemetry = isolateCacheTelemetry(options.telemetry);
    this.now =
      options.monotonicNow ??
      (() => globalThis.performance?.now() ?? Date.now());
    this.wallClockNow = options.wallClockNow ?? (() => Date.now());
    this.queueDiagnosticsIntervalMs =
      options.queueDiagnosticsIntervalMs ?? 60_000;
    this.queueDiagnosticsTimeoutMs = options.queueDiagnosticsTimeoutMs ?? 250;
    this.afterArrivedMessages =
      options.afterArrivedMessages ?? afterArrivedMessages;
    this.afterQuiet = options.afterQuiet ?? afterQuiet;
    this.afterDelay = options.afterDelay ?? afterDelay;
  }

  addPort(port: PortLike): void {
    this.ports.add(port);
  }

  removePort(port: PortLike): void {
    this.ports.delete(port);
  }

  async handleRequest(port: PortLike, request: CacheRequest): Promise<void> {
    const respond = (response: CacheResponse) => port.postMessage(response);
    const startedAt = this.now();
    const category = operationCategoryForRequest(request);
    if (!this.acceptingRequests) {
      this.telemetry.record({
        name: 'graphql_cache.engine_request',
        operationCategory: category,
        outcome: 'error',
        errorCode: 'owner-lost',
        durationMs: this.now() - startedAt,
      });
      respond({
        id: request.id,
        ok: false,
        error: 'cache engine is draining',
      });
      return;
    }

    this.activeRequestHandlers += 1;
    try {
      const envelope = (await this.admit(request)) as {
        result: unknown;
        authorityGeneration?: string;
      };
      const result = envelope.result;
      const durationMs = this.now() - startedAt;
      const revisionCategory = revisionAdvancementCategory(request);
      const revisionAdvanced =
        typeof result !== 'object' ||
        result === null ||
        !('revisionAdvanced' in result) ||
        result.revisionAdvanced !== false;
      if (revisionCategory !== undefined && revisionAdvanced) {
        this.telemetry.record({
          name: 'graphql_cache.revision_advance',
          operationCategory: category,
          outcome: 'success',
          errorCode: 'none',
          revisionCategory,
        });
      }
      this.telemetry.record({
        name: 'graphql_cache.engine_request',
        operationCategory: category,
        outcome: 'success',
        errorCode: 'none',
        durationMs,
      });
      if (isStorageTransactionRequest(request)) {
        this.telemetry.record({
          name: 'graphql_cache.transaction',
          operationCategory: category,
          outcome: 'success',
          errorCode: 'none',
          durationMs,
        });
      }
      if (
        (request.kind === 'write' || request.kind === 'hydrate') &&
        typeof result === 'object' &&
        result !== null &&
        'reset' in result &&
        result.reset === true
      ) {
        this.telemetry.record({
          name: 'graphql_cache.logical_reset',
          operationCategory: 'storage',
          outcome: 'success',
          errorCode: 'none',
          resetReason: 'identity-change',
        });
      }
      if (request.kind === 'read') {
        this.telemetry.record({
          name: 'graphql_cache.read',
          operationCategory: 'read',
          outcome:
            typeof result === 'object' &&
            result !== null &&
            'kind' in result &&
            result.kind === 'hit'
              ? 'hit'
              : 'miss',
          durationMs,
        });
      }
      respond({ id: request.id, ok: true, ...envelope });
    } catch (error) {
      const durationMs = this.now() - startedAt;
      const errorCode = classifyCacheError(error);
      this.telemetry.record({
        name: 'graphql_cache.engine_request',
        operationCategory: category,
        outcome: 'error',
        errorCode,
        durationMs,
      });
      if (isStorageTransactionRequest(request)) {
        this.telemetry.record({
          name: 'graphql_cache.transaction',
          operationCategory: category,
          outcome: 'error',
          errorCode,
          durationMs,
        });
      }
      this.reportResetRequired(error);
      if (isStorageBusy(error)) this.options.onStorageBusy?.();
      respond({
        id: request.id,
        ok: false,
        error: error instanceof Error ? error.message : String(error),
      });
    } finally {
      this.activeRequestHandlers -= 1;
      this.resolveDrainWaitersIfIdle();
    }
  }

  /** Stops a streamed sync run without waiting; its reply is `aborted`. */
  abortSync(): void {
    this.sync.abort();
  }

  /**
   * Stops admission, drains every earlier request/response, then closes OPFS.
   * The runtime ends a sync run first (`abortSync`): its request would hold
   * the drain until its stream ended.
   */
  async drain(): Promise<void> {
    this.acceptingRequests = false;
    // A best-effort observation may never delay correctness teardown.
    this.cancelQueueDiagnostics?.();
    this.cancelIdleCheckpoint?.();
    this.cancelIdleCheckpoint = undefined;
    // Closing the engine flushes the WAL.
    this.cancelWalFlush?.();
    this.cancelWalFlush = undefined;
    if (
      this.activeRequestHandlers > 0 ||
      this.running ||
      this.queue.length > 0
    ) {
      await new Promise<void>((resolve) => this.drainWaiters.add(resolve));
    }
    if (this.initPromise) await this.initPromise.catch(() => undefined);
    const engine = this.engine;
    if (!engine) return;
    this.recordCachedQueueDiagnostics();
    this.engine = undefined;
    try {
      await engine.close();
    } catch (error) {
      this.reportResetRequired(error);
      throw error;
    }
  }

  /** Lets go of the lost writes the open reported, which pages now know of. */
  async queueLossTold(): Promise<void> {
    await this.engine?.queueLossTold?.();
  }

  /**
   * The rows a typed search named rank with it, as the search is not answered
   * for the person waiting until they list. They may run before a network
   * result queued ahead of them: that is the result arriving a moment later,
   * and its cache change refreshes the list. A change this page made itself
   * must show in rows read after it, so behind one of those a row read orders
   * like any other record read.
   */
  private arrivalPriority(request: QueuedWork): number {
    if (request.kind === 'sync-task' || !isTypedSearchRowRead(request))
      return requestPriority(request);

    return this.queue.some((queued) => isLocalChange(queued.request))
      ? NORMAL_READ_PRIORITY
      : TYPED_SEARCH_PRIORITY;
  }

  /**
   * A sync run drives its own queued tasks, so its start and stop bypass the
   * queue; every engine call they make goes through it.
   */
  private async admit(request: CacheRequest): Promise<unknown> {
    if (request.kind === 'sync-start')
      return { result: await this.sync.start(request.args, request.id) };
    if (request.kind === 'sync-stop')
      return { result: await this.sync.stop(request.run) };
    return await this.enqueue(request);
  }

  private async enqueueSyncTask<T>(
    task: (engine: SyncEngine) => Promise<T>,
    step: SyncStep
  ): Promise<T> {
    return (await this.enqueue({ kind: 'sync-task', step, run: task })) as T;
  }

  /** Publishes one sync frame like the request it stands in for. */
  /**
   * Publishes a background write (`hydrate`, a sync page) and parses its
   * revision in place. Only cache-only consumers opt into hydration: it does
   * not invalidate foreground Soup queries or switch their authority
   * mid-backfill. Identity changes remain ordinary cache resets for every
   * subscriber.
   */
  private publishHydration(write: WriteResult): void {
    write.revision = parseCacheRevision(write.revision);
    if (write.reset) this.fanOut(write, true);
    else if (write.revisionAdvanced) {
      this.push({
        kind: 'cache-hydrated',
        revision: write.revision,
        ...(write.searchChangedBuckets !== undefined
          ? { searchChangedBuckets: write.searchChangedBuckets }
          : {}),
        ...(write.unchangedViews !== undefined
          ? { unchangedViews: write.unchangedViews }
          : {}),
      });
    }
  }

  private publishSync(applied: SyncAppliedWire): void {
    match(applied)
      .with({ kind: 'idle' }, { kind: 'recorded' }, () => undefined)
      .with({ kind: 'hydrated' }, ({ write }) => this.publishHydration(write))
      .with({ kind: 'deleted' }, (deleted) => {
        // Like `delete-records`: a server-confirmed deletion.
        this.fanOut(
          {
            revision: parseCacheRevision(deleted.revision),
            revisionAdvanced: true,
            changed: deleted.changed,
            affectedOps: deleted.affectedOps,
            reset: false,
            revalidations: [],
          },
          true
        );
      })
      .with({ kind: 'calendar' }, ({ write }) => {
        write.revision = parseCacheRevision(write.revision);
        this.fanOut(write, true);
      })
      .exhaustive(() => undefined);
  }

  private enqueue(request: QueuedWork): Promise<unknown> {
    return new Promise((resolve, reject) => {
      const priority = this.arrivalPriority(request);
      const signature = readSignature(request);

      // Coalesce only within the current lifecycle segment, and never with a
      // read queued before this operation's teardown: a remount must perform
      // a fresh read to re-register deps. A signature names its operation, so
      // a duplicate is among that operation's requests queued since the later
      // of the two. (A signature holds the query text, so a map keyed by it
      // would hash all of that text on every arrival.)
      if (
        signature !== undefined &&
        request.kind === 'read' &&
        request.opId !== undefined
      ) {
        const barrier = this.queuedBarriers[this.queuedBarriers.length - 1];
        const teardown = this.operations.lastTeardownOf(request.opId);
        const fence = Math.max(barrier?.seq ?? -1, teardown?.seq ?? -1);
        const duplicate = this.operations.lastOf(
          request.opId,
          fence,
          (queued) => queued.readSignature === signature
        );
        if (duplicate) {
          duplicate.priority = Math.max(duplicate.priority, priority);
          duplicate.waiters.push({ resolve, reject });
          this.collectArrivalsThenDrain();
          return;
        }
      }

      const queued: QueuedEngineRequest = {
        request,
        priority,
        readSignature: signature,
        seq: this.nextSeq,
        waiters: [{ resolve, reject }],
        enqueuedAt: this.now(),
        // A sync run's steps are about no operation a teardown removes.
        ...(request.kind === 'sync-task'
          ? { ops: [], readOnly: false, storageTransaction: false }
          : {
              ops: operationsOf(request),
              readOnly: isReadOnlyCacheRequest(request.kind),
              storageTransaction: isStorageTransactionRequest(request),
            }),
      };
      this.nextSeq += 1;
      this.queue.push(queued);
      this.operations.add(queued);
      if (isOrderingBarrier(request)) this.queuedBarriers.push(queued);
      if (request.kind === 'write') this.queueReadsBehind(queued);
      this.collectArrivalsThenDrain();
    });
  }

  /**
   * Moves the reads of the operations `write` is about that wait in the
   * queue behind it, in their order, so none shows its operation the cache
   * from before the write (`operation-order.ts`). A read queued before a
   * barrier or a teardown of its operation keeps its place: it has to run
   * before those.
   */
  private queueReadsBehind(write: QueuedEngineRequest): void {
    if (write.ops.length === 0) return;
    const barrier = this.queuedBarriers[this.queuedBarriers.length - 1];
    const reads = new Set<QueuedEngineRequest>();
    for (const op of write.ops) {
      const fence = Math.max(
        barrier?.seq ?? -1,
        this.operations.lastTeardownOf(op)?.seq ?? -1
      );
      for (const read of this.operations.readsAfter(op, fence)) {
        if (read.seq < write.seq) reads.add(read);
      }
    }
    for (const read of [...reads].sort((a, b) => a.seq - b.seq)) {
      const index = this.queue.indexOf(read);
      if (index === -1) continue;
      this.queue.splice(index, 1);
      this.operations.remove(read);
      read.seq = this.nextSeq;
      this.nextSeq += 1;
      this.queue.push(read);
      this.operations.add(read);
    }
  }

  /** Takes the request at `index` out of the queue and the indexes over it. */
  private dequeue(index: number): QueuedEngineRequest | undefined {
    const [queued] = this.queue.splice(index, 1);
    if (!queued) return undefined;
    this.operations.remove(queued);
    const barrier = this.queuedBarriers.indexOf(queued);
    if (barrier !== -1) this.queuedBarriers.splice(barrier, 1);
    return queued;
  }

  /**
   * Runs the highest-priority request before the next lifecycle barrier.
   * Authoritative writes retain FIFO order with each other; overlapping reads
   * may observe the newer state, which is linearizable and avoids stale work.
   */
  private drainQueue(): void {
    if (this.running || this.yielding) return;
    if (this.walFlushDue || this.walFlushOverdue()) {
      this.startWalFlush();
      return;
    }
    if (this.queue.length === 0) return;

    const index = this.pickNext(undefined);
    if (this.flushesBefore(this.queue[index])) {
      this.startWalFlush();
      return;
    }

    const queued = this.dequeue(index);
    if (!queued) return;
    // The quiet wait starts again once this request ends.
    this.cancelWalFlush?.();
    this.cancelWalFlush = undefined;
    this.running = true;
    const startedAt = this.now();
    const queueDepth = this.queue.length;
    void this.runQueued(queued.request)
      .then(
        async (result) => {
          this.recordSlowRequest(queued, startedAt, queueDepth, { result });
          // Resolve the cache result before the bounded observation checkpoint.
          for (const waiter of queued.waiters) waiter.resolve(result);
          if (queued.storageTransaction) {
            await this.refreshQueueDiagnostics(false);
          }
        },
        (error) => {
          this.recordSlowRequest(queued, startedAt, queueDepth, { error });
          for (const waiter of queued.waiters) waiter.reject(error);
        }
      )
      .finally(() => {
        this.running = false;
        if (!queued.readOnly) {
          this.checkpointPending = true;
          this.unflushedSince ??= this.now();
        }
        this.scheduleWalFlush();
        this.collectArrivalsThenDrain();
        this.scheduleIdleCheckpoint();
        this.resolveDrainWaitersIfIdle();
      });
  }

  /**
   * Idle work, once the engine has been quiet for a moment: first the Mail
   * attachment facts a cache stored before it had them, a batch at a time
   * (until the last, the lists that read them are answered from the server),
   * then the WAL copy. Turso copies the WAL into the database file inside the
   * COMMIT that takes it to 1,000 frames, so one write pays for the others.
   * After a request that can write, it copies the WAL here from 500 frames
   * instead. Each request that runs re-arms the wait, so the requests a page
   * sends on an answer run first. One that arrives during the work waits for
   * it, as it waited for the write that used to carry the copy.
   */
  private scheduleIdleCheckpoint(): void {
    this.cancelIdleCheckpoint?.();
    this.cancelIdleCheckpoint = undefined;
    if (!this.acceptingRequests) return;
    const engine = this.engine;
    if (!engine || !this.idleWork(engine)) return;
    this.cancelIdleCheckpoint = this.afterQuiet(() => {
      this.cancelIdleCheckpoint = undefined;
      if (
        this.running ||
        this.yielding ||
        this.queue.length > 0 ||
        !this.acceptingRequests ||
        this.engine !== engine
      ) {
        // A request is under way and re-arms the wait when it finishes.
        return;
      }
      const work = this.idleWork(engine);
      if (!work) return;
      this.running = true;
      fireAndForget(work.run(), work.name);
    });
  }

  /** The idle work `engine` has, if any. */
  private idleWork(engine: CacheEngine):
    | {
        name: 'graphql_cache.attachment_facts' | 'graphql_cache.wal_checkpoint';
        run: () => Promise<void>;
      }
    | undefined {
    const writeAttachmentFacts = engine.writeAttachmentFacts?.bind(engine);
    if (this.attachmentFactsPending && writeAttachmentFacts) {
      return {
        name: 'graphql_cache.attachment_facts',
        run: () => this.runIdleAttachmentFacts(engine, writeAttachmentFacts),
      };
    }
    if (!this.checkpointPending) return undefined;
    const checkpointIfDue = engine.checkpointIfDue?.bind(engine);
    if (!checkpointIfDue) {
      // An engine without it keeps Turso's own checkpoint.
      this.checkpointPending = false;
      return undefined;
    }
    return {
      name: 'graphql_cache.wal_checkpoint',
      run: () => {
        this.checkpointPending = false;
        return this.runIdleCheckpoint(checkpointIfDue);
      },
    };
  }

  /**
   * Writes one batch of the Mail attachment facts, then, once the messages
   * already delivered have joined the queue, the next one if nothing waits;
   * a request that does runs first and re-arms the idle wait. Each batch that
   * ran is recorded, the last too, as the desktop host spans each; a cache
   * that already had its facts reports done without one. A failed batch stops
   * them for this engine: the next open resumes where they stood.
   */
  private async runIdleAttachmentFacts(
    engine: CacheEngine,
    writeAttachmentFacts: () => Promise<CacheAttachmentFactsStep>
  ): Promise<void> {
    const startedAt = this.now();
    let more = false;
    try {
      const step = await writeAttachmentFacts();
      // A batch commits, so the WAL may be due for a copy afterwards.
      this.checkpointPending = true;
      // Its COMMIT waits for the WAL flush, as a request's write does. A step
      // that ran no batch can still commit (the one that records the facts
      // complete once the last doubted shadow is gone); a flush with nothing
      // appended does nothing.
      this.unflushedSince ??= this.now();
      more = !step.done;
      if (step.done) this.attachmentFactsPending = false;
      if (step.ran) {
        this.telemetry.record({
          name: 'graphql_cache.attachment_facts',
          operationCategory: 'storage',
          outcome: 'success',
          errorCode: 'none',
          durationMs: this.now() - startedAt,
          count: step.documents,
        });
      }
    } catch (error) {
      this.attachmentFactsPending = false;
      this.telemetry.record({
        name: 'graphql_cache.attachment_facts',
        operationCategory: 'storage',
        outcome: 'error',
        ...describeCacheError(error),
        durationMs: this.now() - startedAt,
      });
      this.reportResetRequired(error);
      if (isStorageBusy(error)) this.options.onStorageBusy?.();
    } finally {
      this.running = false;
      // A flush that falls due runs before the next batch.
      this.scheduleWalFlush();
      if (more && this.queue.length === 0 && !this.walFlushDue) {
        this.continueIdleWork(engine);
      } else {
        this.collectArrivalsThenDrain();
        this.scheduleIdleCheckpoint();
      }
      this.resolveDrainWaitersIfIdle();
    }
  }

  /**
   * Lets the messages already delivered join the queue, then runs the next
   * idle step at once if none did; otherwise the requests run first.
   */
  private continueIdleWork(engine: CacheEngine): void {
    const resume = () => {
      this.yielding = false;
      // A WAL flush that fell due while yielding runs first.
      if (this.queue.length > 0 || this.walFlushDue) {
        this.collectArrivalsThenDrain();
        return;
      }
      if (!this.acceptingRequests || this.running || this.engine !== engine) {
        return;
      }
      const work = this.idleWork(engine);
      if (!work) return;
      this.running = true;
      fireAndForget(work.run(), work.name);
    };
    this.yielding = true;
    try {
      this.afterArrivedMessages(resume);
    } catch {
      this.yielding = false;
      this.scheduleIdleCheckpoint();
    }
  }

  /**
   * Arms the WAL flush after a request: once the engine has been quiet for
   * `WAL_FLUSH_QUIET_MS`, or before the next request once the first unflushed
   * write is `WAL_FLUSH_MAX_DELAY_MS` old.
   */
  private scheduleWalFlush(): void {
    this.cancelWalFlush?.();
    this.cancelWalFlush = undefined;
    const since = this.unflushedSince;
    if (since === undefined || this.walFlushDue || !this.acceptingRequests) {
      return;
    }
    const engine = this.engine;
    if (!engine?.flushWal) {
      // An engine without it flushes in every COMMIT.
      this.unflushedSince = undefined;
      return;
    }
    const left = since + WAL_FLUSH_MAX_DELAY_MS - this.now();
    if (left <= 0) {
      this.walFlushDue = true;
      return;
    }
    this.cancelWalFlush = this.afterDelay(
      () => {
        this.cancelWalFlush = undefined;
        if (this.engine !== engine || !this.acceptingRequests) return;
        this.walFlushDue = true;
        this.drainQueue();
      },
      Math.min(WAL_FLUSH_QUIET_MS, left)
    );
  }

  /** The first unflushed write is `WAL_FLUSH_MAX_DELAY_MS` old. */
  private walFlushOverdue(): boolean {
    const since = this.unflushedSince;
    return (
      since !== undefined &&
      this.engine?.flushWal !== undefined &&
      this.now() - since >= WAL_FLUSH_MAX_DELAY_MS
    );
  }

  /**
   * Hydration checkpoints kept outside the cache are keyed by the storage
   * generation, and saved once it is read back after a page. The writes
   * before that read reach disk first, so a saved cursor never runs ahead of
   * the pages a power loss keeps.
   */
  private flushesBefore(next: QueuedEngineRequest | undefined): boolean {
    return (
      this.unflushedSince !== undefined &&
      this.engine?.flushWal !== undefined &&
      next?.request.kind === 'current-storage-generation'
    );
  }

  /** Runs the due WAL flush in the request queue's place. */
  private startWalFlush(): void {
    this.cancelWalFlush?.();
    this.cancelWalFlush = undefined;
    this.walFlushDue = false;
    this.unflushedSince = undefined;
    const engine = this.engine;
    const flushWal = engine?.flushWal?.bind(engine);
    // It runs during a drain too: a storage-generation read still queued
    // then must not answer before the writes ahead of it reach disk.
    if (!flushWal) {
      this.drainQueue();
      return;
    }
    this.running = true;
    fireAndForget(this.runWalFlush(flushWal), 'graphql_cache.wal_flush');
  }

  private async runWalFlush(flushWal: () => Promise<boolean>): Promise<void> {
    const startedAt = this.now();
    try {
      const flushed = await flushWal();
      const durationMs = this.now() - startedAt;
      // A flush with nothing to write may still wait for the engine.
      if (flushed && durationMs >= WAL_FLUSH_SLOW_MS) {
        this.telemetry.record({
          name: 'graphql_cache.wal_flush',
          operationCategory: 'storage',
          outcome: 'success',
          durationMs,
        });
      }
    } catch (error) {
      // A failed flush latches a reset in the engine, reported here.
      this.telemetry.record({
        name: 'graphql_cache.wal_flush',
        operationCategory: 'storage',
        outcome: 'error',
        ...describeCacheError(error),
        durationMs: this.now() - startedAt,
      });
      this.reportResetRequired(error);
      if (isStorageBusy(error)) this.options.onStorageBusy?.();
    } finally {
      this.running = false;
      this.collectArrivalsThenDrain();
      // An idle copy that fell due during the flush waited for it.
      this.scheduleIdleCheckpoint();
      this.resolveDrainWaitersIfIdle();
    }
  }

  /** Runs one idle copy, records it, and drains what arrived meanwhile. */
  private async runIdleCheckpoint(
    checkpointIfDue: () => Promise<CacheWalCheckpoint>
  ): Promise<void> {
    const startedAt = this.now();
    try {
      const checkpoint = await checkpointIfDue();
      if (checkpoint.ran) {
        this.telemetry.record({
          name: 'graphql_cache.wal_checkpoint',
          operationCategory: 'storage',
          checkpointKind: 'idle',
          outcome: 'success',
          errorCode: 'none',
          durationMs: this.now() - startedAt,
          count: checkpoint.backfilledFrames,
          walFrames: checkpoint.walFrames,
        });
      }
    } catch (error) {
      // A failed copy leaves the WAL whole; the next idle retries it.
      this.checkpointPending = true;
      this.telemetry.record({
        name: 'graphql_cache.wal_checkpoint',
        operationCategory: 'storage',
        checkpointKind: 'idle',
        outcome: 'error',
        ...describeCacheError(error),
        durationMs: this.now() - startedAt,
      });
      this.reportResetRequired(error);
      if (isStorageBusy(error)) this.options.onStorageBusy?.();
    } finally {
      this.running = false;
      this.collectArrivalsThenDrain();
      this.resolveDrainWaitersIfIdle();
    }
  }

  /**
   * Reports a request answered a second or more after it arrived, split into
   * the time it waited behind others and the time it ran, so a page timeout
   * can be traced to the request that held the engine. A write whose view
   * proof failed is reported however fast, since its extra reads show nowhere
   * else.
   */
  private recordSlowRequest(
    queued: QueuedEngineRequest,
    startedAt: number,
    queueDepth: number,
    outcome: { result: unknown } | { error: unknown }
  ): void {
    const finishedAt = this.now();
    // A sync run reports its own write time.
    if (queued.request.kind === 'sync-task') return;
    // Only a hydrate or a write runs in slices, and reads between its slices
    // are reported while it runs.
    const slices =
      queued.request.kind === 'hydrate' || queued.request.kind === 'write'
        ? this.writeSlices
        : undefined;
    if (slices) this.writeSlices = undefined;
    const proof = 'result' in outcome ? writeProof(outcome.result) : undefined;
    // A failed proof is reported however fast the write was: it costs every
    // live view a read, which no other signal shows.
    if (
      finishedAt - queued.enqueuedAt < SLOW_REQUEST_MS &&
      proof?.failed !== true
    )
      return;
    const failure = 'error' in outcome ? outcome : undefined;
    const proofMs = proof?.ms;
    this.telemetry.record({
      name: 'graphql_cache.slow_request',
      operationCategory: operationCategoryForRequest(queued.request),
      requestKind: queued.request.kind,
      outcome: failure ? 'error' : 'success',
      errorCode: failure ? classifyCacheError(failure.error) : 'none',
      queueWaitMs: startedAt - queued.enqueuedAt,
      durationMs: finishedAt - startedAt,
      queueDepth,
      ...(proofMs === undefined ? {} : { proofMs }),
      ...(proof?.failed === true ? { proofFailed: true } : {}),
      ...slices,
    });
  }

  /**
   * The index of the request to run next, before the next lifecycle
   * barrier. With a write `running` between its slices, it ranks as the
   * first request queued: -1 when it would run first.
   */
  private pickNext(running: RunningWrite | undefined): number {
    let segmentEnd = this.queue.findIndex((queued) =>
      isOrderingBarrier(queued.request)
    );
    if (segmentEnd === -1) segmentEnd = this.queue.length;

    // The running write is the first authoritative write when there is one.
    let firstAuthoritativeWrite = -1;
    for (
      let i = 0;
      !running && i < segmentEnd && firstAuthoritativeWrite === -1;
      i += 1
    ) {
      const queued = this.queue[i];
      if (queued && isAuthoritativeWrite(queued.request)) {
        firstAuthoritativeWrite = i;
      }
    }
    const first = running ? -1 : 0;
    const pick = (
      end: number,
      priorityAt: (index: number) => number | undefined
    ) => {
      let index = first;
      let selected = priorityAt(first) ?? Number.NEGATIVE_INFINITY;
      for (let i = first + 1; i < end; i += 1) {
        const priority = priorityAt(i);
        if (priority === undefined || priority <= selected) continue;
        const candidate = this.queue[i];
        // Authoritative writes keep their order: only the first can run.
        if (
          candidate &&
          isAuthoritativeWrite(candidate.request) &&
          i !== firstAuthoritativeWrite
        ) {
          continue;
        }
        index = i;
        selected = priority;
      }
      return this.pickPastFences(index, selected, end);
    };

    const index = pick(segmentEnd, this.runnablePriority(segmentEnd, running));
    const ownPriority = (i: number) => {
      if (i === -1) return running?.priority;
      const queued = this.queue[i];
      return queued && !waitsOnRunning(queued, running)
        ? queued.priority
        : undefined;
    };
    return (
      this.typedSearchBeforeTeardown(segmentEnd, ownPriority, pick) ?? index
    );
  }

  /**
   * The priority each of the first `segmentEnd` queued requests runs at, for
   * those nothing holds back (`operation-order.ts`): its own, or that of a
   * request queued behind it that waits for it. A held-back request has none.
   * Index -1 is the `running` write's, when there is one.
   *
   * Authoritative writes run in queue order, so every one behind the first
   * lends its priority to the first (a local change behind a network answer
   * pulls that answer ahead of reads), and a request waiting on such a write
   * lends to the first one too. A running write is the first, and a request
   * about its operations waits for it. Before a running write commits only
   * reads run, so a teardown can't, and what waits for one can't either: a
   * teardown neither runs nor borrows then, and what waits for it lends to
   * nothing but the running write.
   */
  private runnablePriority(
    segmentEnd: number,
    running: RunningWrite | undefined
  ): (index: number) => number | undefined {
    const operations = this.operations;
    const ordered = operations.ordersAny;

    let firstWrite: QueuedEngineRequest | undefined;
    for (let i = 0; !running && i < segmentEnd && !firstWrite; i += 1) {
      const queued = this.queue[i];
      if (queued && isAuthoritativeWrite(queued.request)) firstWrite = queued;
    }
    const waitsOnWriteOrder = (queued: QueuedEngineRequest) =>
      (isAuthoritativeWrite(queued.request) && queued !== firstWrite) ||
      waitsOnRunning(queued, running);

    const priorities: (number | undefined)[] = [];
    const lent = new Map<QueuedEngineRequest, number>();
    const roots = new Map<QueuedEngineRequest, QueuedEngineRequest>();
    let runningPriority = running?.priority;
    for (let i = 0; i < segmentEnd; i += 1) {
      const queued = this.queue[i];
      if (!queued) continue;
      const blocked = ordered && operations.blockerOf(queued) !== undefined;
      const held =
        running !== undefined &&
        (queued.request.kind === 'teardown' || waitsOnRunning(queued, running));
      if (!blocked && !held) priorities[i] = queued.priority;
      if (!blocked && !waitsOnWriteOrder(queued)) continue;
      let target = blocked ? operations.rootOf(queued, roots) : queued;
      if (waitsOnWriteOrder(target)) {
        if (runningPriority !== undefined) {
          runningPriority = Math.max(runningPriority, queued.priority);
          continue;
        }
        if (firstWrite === undefined) continue;
        target = ordered ? operations.rootOf(firstWrite, roots) : firstWrite;
      } else if (running) {
        // A change that waits for a teardown waits for the commit too, and
        // still shows in every read the queue ranks behind it.
        if (
          !queued.readOnly &&
          queued.request.kind !== 'teardown' &&
          runningPriority !== undefined
        )
          runningPriority = Math.max(runningPriority, queued.priority);
        continue;
      }
      if (queued.priority > (lent.get(target) ?? target.priority))
        lent.set(target, queued.priority);
    }
    return (i) => {
      if (i === -1) return runningPriority;
      const own = priorities[i];
      const queued = this.queue[i];
      if (own === undefined || !queued) return own;
      return Math.max(own, lent.get(queued) ?? own);
    };
  }

  /**
   * The typed search a picker ran when a teardown still ended the segment,
   * if it picked one: that picker's choice over the requests queued before
   * the first teardown, at their own priorities, then past the fences. A
   * search keeps that lead over everything queued past a teardown, writes
   * included, which now compete with it, but not over a local change queued
   * ahead of it: that change shows in the search.
   */
  private typedSearchBeforeTeardown(
    segmentEnd: number,
    ownPriority: (index: number) => number | undefined,
    pick: (
      end: number,
      priorityAt: (index: number) => number | undefined
    ) => number
  ): number | undefined {
    if (!this.operations.hasTeardowns) return undefined;
    let firstTeardown = -1;
    for (let i = 0; i < segmentEnd && firstTeardown === -1; i += 1) {
      if (this.queue[i]?.request.kind === 'teardown') firstTeardown = i;
    }
    if (firstTeardown === -1) return undefined;
    const index = pick(firstTeardown, ownPriority);
    if (this.queue[index]?.priority !== TYPED_SEARCH_PRIORITY) return undefined;
    for (let i = 0; i < index; i += 1) {
      const queued = this.queue[i];
      if (queued && queued.priority > TYPED_SEARCH_PRIORITY) return undefined;
    }
    return index;
  }

  /**
   * A typed search registers nothing and writes nothing, so the generation
   * checks that fence other reads do not order it.
   * After an engine restart those fences sit between it and the head of the
   * replayed backlog. It can then run before a write queued ahead of it:
   * its rows are only older, and that write's cache change refreshes them.
   * A row read that ranks with the search crosses the same fences; it carries
   * no operation, and no local change was queued ahead of it when it arrived.
   * Neither crosses a change made on this device: that change shows in it.
   */
  private pickPastFences(
    selectedIndex: number,
    selectedPriority: number,
    segmentEnd: number
  ): number {
    let index = selectedIndex;
    let priority = selectedPriority;
    // Trust the settled authority only while requests still run under it.
    const settled =
      this.settledAuthority?.generation === this.executingAuthority
        ? this.settledAuthority
        : undefined;
    let searchEnd = this.queue.findIndex((queued) =>
      stopsTypedSearch(queued.request, settled)
    );
    if (searchEnd === -1) searchEnd = this.queue.length;
    for (let i = segmentEnd; i < searchEnd; i += 1) {
      const candidate = this.queue[i];
      if (candidate && candidate.priority > TYPED_SEARCH_PRIORITY) break;
      if (
        candidate &&
        candidate.priority === TYPED_SEARCH_PRIORITY &&
        candidate.priority > priority
      ) {
        index = i;
        priority = candidate.priority;
      }
    }
    return index;
  }

  /**
   * The queued request to run while a hydrate's or a network write's commit
   * waits, when it only reads: the one `drainQueue` would pick were that
   * write still queued first (`pickNext`). Every authoritative write queued
   * keeps its place behind it and lends it its priority, and so does a
   * request about an operation the write is about (`operation-order.ts`).
   * When the queue would run the write, or a request that writes, first,
   * every read waits for the commit: a local change queued meanwhile still
   * shows in every read after it.
   */
  private pickReadBeforeWriteCommit(): number | undefined {
    // A flush the WAL owes waits for nothing but this write's commit.
    if (!this.runningWrite || this.walFlushOverdue()) return undefined;
    const index = this.pickNext(this.runningWrite);
    return this.queue[index]?.readOnly ? index : undefined;
  }

  /**
   * Runs the reads that arrived while a step of a hydrate or a network
   * write ran, before its next step. A write runs in wasm without yielding,
   * so a read sent meanwhile used to wait for all of it; now it waits for
   * one step. Reads that keep coming wait for the next step once these ran
   * for `READS_BETWEEN_SLICES_MS`.
   */
  private async runReadsBeforeWriteCommit(): Promise<void> {
    // A failed request forgets the authority so the next one checks it
    // again, in case it committed a transition. A read commits nothing, so
    // the write's notifications keep the authority it ran under.
    const authority = this.executingAuthority;
    const startedAt = this.now();
    for (let yields = 0; yields < MAX_ARRIVAL_YIELDS; yields += 1) {
      try {
        await new Promise<void>((resume) => this.afterArrivedMessages(resume));
      } catch {
        // Without a way to yield, the reads wait for the write.
        return;
      }
      let ran = false;
      for (
        let index = this.pickReadBeforeWriteCommit();
        index !== undefined && this.now() - startedAt < READS_BETWEEN_SLICES_MS;
        index = this.pickReadBeforeWriteCommit()
      ) {
        const queued = this.dequeue(index);
        if (!queued) break;
        ran = true;
        const startedAt = this.now();
        const queueDepth = this.queue.length;
        try {
          const result = await this.runQueued(queued.request);
          this.recordSlowRequest(queued, startedAt, queueDepth, { result });
          for (const waiter of queued.waiters) waiter.resolve(result);
        } catch (error) {
          this.executingAuthority = authority;
          this.recordSlowRequest(queued, startedAt, queueDepth, { error });
          for (const waiter of queued.waiters) waiter.reject(error);
        }
      }
      // More may have arrived while these ran.
      if (!ran || this.now() - startedAt >= READS_BETWEEN_SLICES_MS) return;
    }
  }

  /** A hydrate, its write held back for the reads that arrive meanwhile. */
  private async hydrate(
    request: Extract<CacheRequest, { kind: 'hydrate' }>
  ): Promise<CacheEngineHydrationResult> {
    const engine = this.requireEngine();
    const prepare = engine.prepareHydrate?.bind(engine);
    const commit = engine.commitHydrate?.bind(engine);
    if (!prepare || !commit) {
      return await engine.hydrateQuery(
        request.query,
        request.operationName,
        request.variables,
        request.data,
        request.identity,
        request.hydrationScope,
        request.channelCommit
      );
    }
    const startedAt = this.now();
    const slices = this.startSlices();
    await prepare(
      request.query,
      request.operationName,
      request.variables,
      request.data,
      request.identity,
      request.hydrationScope,
      request.channelCommit
    );
    slices.prepareMs = this.now() - startedAt;
    await this.readBetweenSlices(engine, slices, request);
    return await this.commitSlices(slices, commit);
  }

  /**
   * A network query write, its write held back for the reads that arrive
   * meanwhile, except the reads of the operations it is about.
   */
  private async writeQuery(
    request: Extract<CacheRequest, { kind: 'write' }>
  ): Promise<WriteResult> {
    const engine = this.requireEngine();
    const context = {
      originOpId: request.originOpId,
      registration: request.registration,
      channelCommit: request.channelCommit,
    };
    const prepare = engine.prepareWrite?.bind(engine);
    const commit = engine.commitWrite?.bind(engine);
    if (!prepare || !commit) {
      return await engine.writeQuery(
        context,
        request.query,
        request.operationName,
        request.variables,
        request.data,
        request.identity
      );
    }
    const startedAt = this.now();
    const slices = this.startSlices();
    await prepare(
      context,
      request.query,
      request.operationName,
      request.variables,
      request.data,
      request.identity
    );
    slices.prepareMs = this.now() - startedAt;
    await this.readBetweenSlices(engine, slices, request);
    return await this.commitSlices(slices, commit);
  }

  /** Starts timing the slices of `request`, kept for its `slow_request`. */
  private startSlices(): WriteSlices {
    const slices = {
      prepareMs: 0,
      slices: 0,
      longestSliceMs: 0,
      writeCommitMs: 0,
      readsBetweenMs: 0,
    };
    this.writeSlices = slices;
    return slices;
  }

  private async commitSlices<T>(
    slices: WriteSlices,
    commit: () => Promise<T>
  ): Promise<T> {
    const startedAt = this.now();
    try {
      return await commit();
    } finally {
      slices.writeCommitMs = this.now() - startedAt;
    }
  }

  /**
   * The slices of a prepared write before its commit, with the reads that
   * arrive answered after each: one projection pass at a time, then the
   * staging, which reads what the write merges into and leaves the commit
   * short. Only reads run between them, so the engine stays as the write
   * found it (the commit writes whole if it does not); a failed slice fails
   * the write before any read runs.
   */
  private async readBetweenSlices(
    engine: CacheEngine,
    slices: WriteSlices,
    request: CacheRequest
  ): Promise<void> {
    this.runningWrite = {
      priority: requestPriority(request),
      ops: operationsOf(request),
    };
    try {
      await this.sliceAndRead(engine, slices);
    } finally {
      this.runningWrite = undefined;
    }
  }

  private async sliceAndRead(
    engine: CacheEngine,
    slices: WriteSlices
  ): Promise<void> {
    const reads = async (): Promise<void> => {
      const startedAt = this.now();
      await this.runReadsBeforeWriteCommit();
      slices.readsBetweenMs += this.now() - startedAt;
    };
    const slice = async <T>(run: () => Promise<T>): Promise<T> => {
      const startedAt = this.now();
      const result = await run();
      // A step that finds no pass left ran none.
      if (result === false) return result;
      slices.slices += 1;
      slices.longestSliceMs = Math.max(
        slices.longestSliceMs,
        this.now() - startedAt
      );
      return result;
    };
    await reads();
    const step = engine.stepWrite?.bind(engine);
    if (step) {
      while (await slice(step)) await reads();
    }
    const stage = engine.stageWrite?.bind(engine);
    if (stage) {
      await slice(stage);
      await reads();
    }
  }

  /**
   * Starts the next request only once the requests already sent have joined
   * the queue. The browser delivers one message per task and engine calls
   * run to completion, so a request started the moment it arrives always
   * finishes before the next is even seen: the queue never holds two, and
   * its priorities never apply. Each yield lets waiting messages in; it
   * repeats while they keep coming, up to a bound.
   */
  private collectArrivalsThenDrain(yieldsLeft = MAX_ARRIVAL_YIELDS): void {
    if (this.running || this.yielding) return;
    if (this.queue.length === 0) {
      // A WAL flush that fell due during the last request runs now.
      if (this.walFlushDue) this.startWalFlush();
      return;
    }

    // Nothing still on its way would be picked ahead of a typed search, and
    // it is the one request someone is waiting on.
    if (
      this.queue.every(
        (queued) =>
          queued.request.kind !== 'sync-task' && isTypedSearch(queued.request)
      )
    ) {
      this.drainQueue();
      return;
    }

    const seen = this.queue.length;
    const resume = () => {
      this.yielding = false;
      if (this.queue.length > seen && yieldsLeft > 1) {
        this.collectArrivalsThenDrain(yieldsLeft - 1);
        return;
      }

      this.drainQueue();
      this.resolveDrainWaitersIfIdle();
    };
    this.yielding = true;
    try {
      this.afterArrivedMessages(resume);
    } catch {
      // Without a way to yield, keep the queue moving in arrival order.
      this.yielding = false;
      this.drainQueue();
    }
  }

  private async runQueued(request: QueuedWork): Promise<unknown> {
    return request.kind === 'sync-task'
      ? await this.runSyncTask(request)
      : await this.dispatch(request);
  }

  /**
   * One step of a sync run. The engine fences the run itself: once the
   * authority generation it began under changes (a clear, a permission
   * transition, another account, including its own page's), its next write
   * fails as `aborted`. Here `begin` and `apply` only keep the published
   * authority current, reading it again after each write. The other steps
   * write no records, and `finish` and `abort` must still end the engine's
   * run when the authority cannot be read.
   */
  private async runSyncTask(task: SyncTask): Promise<unknown> {
    const engine = this.requireEngine();
    if (task.step !== 'begin' && task.step !== 'apply')
      return await task.run(engine);

    const authority = await engine.currentAuthority(this.scope!);
    if (this.executingAuthority !== authority.generation)
      this.push({ kind: 'authority-changed', authority });
    this.executingAuthority = authority.generation;
    if (task.step === 'begin') return await task.run(engine);

    let result: unknown;
    let after: CacheAuthority;
    try {
      result = await task.run(engine);
      after = await engine.currentAuthority(this.scope!);
    } catch (error) {
      await this.publishFailedSyncWrite(engine, error);
      this.executingAuthority = undefined;
      throw error;
    }
    if (after.generation !== this.executingAuthority)
      this.push({ kind: 'authority-changed', authority: after });
    this.executingAuthority = after.generation;
    return result;
  }

  /**
   * A sync write that fails in the engine may have committed part of its
   * work first (a page written before its lane state, the first chunks of a
   * membership deletion, a whole page whose authority could not be read
   * after), which its frame's publication never announces.
   * Every open view refreshes from the engine's revision instead. Failures
   * the engine marks (stream, aborted) wrote nothing.
   */
  private async publishFailedSyncWrite(
    engine: CacheEngine,
    error: unknown
  ): Promise<void> {
    if (syncFailureKindOf(error) !== undefined) return;
    let revision: CacheRevision;
    try {
      revision = parseCacheRevision(await engine.currentRevision());
    } catch {
      // An engine that cannot answer is latched for replacement, which
      // refreshes every view anyway.
      return;
    }
    this.push({ kind: 'cache-changed', revision });
  }

  private async dispatch(request: CacheRequest): Promise<unknown> {
    let before = this.executingAuthority;
    if (request.kind !== 'init') {
      if (
        before === undefined ||
        (!isReadOnlyCacheRequest(request.kind) &&
          request.kind !== 'current-authority')
      ) {
        const authority = await this.requireEngine().currentAuthority(
          this.scope!
        );
        before = authority.generation;
        if (this.executingAuthority !== before)
          this.push({ kind: 'authority-changed', authority });
        this.executingAuthority = before;
      }
      const storesContent = cacheRequestStamp(request.kind) === 'captured';
      // A channel eviction removes by age, not by what a response named, so it
      // runs under any session.
      const removes =
        request.kind === 'invalidate' || request.kind === 'delete-records';
      // A queued command settles under its own stamp even once that is stale.
      const settlesCommand =
        request.kind === 'enqueue-optimistic-mutation' ||
        request.kind === 'commit-optimistic-write';
      const mustBeCurrent = (storesContent && !settlesCommand) || removes;
      if (
        (mustBeCurrent && request.generation !== before) ||
        (storesContent && request.generation === undefined)
      )
        throw new Error(
          'cache response belongs to an older session generation'
        );
    }
    let result: unknown;
    try {
      result = await this.execute(request);
    } catch (error) {
      // A failed transition may have committed its closed marker. The next
      // request must resume it before any read, even on the warm read path,
      // and a transition queued meanwhile may run that recovery: it no longer
      // repeats a settled authority.
      this.executingAuthority = undefined;
      this.settledAuthority = undefined;
      throw error;
    }
    if (
      request.kind === 'write' ||
      request.kind === 'hydrate' ||
      request.kind === 'people-update'
    ) {
      const authority = await this.requireEngine().currentAuthority(
        this.scope!
      );
      this.executingAuthority = authority.generation;
      if (authority.generation !== before)
        this.push({ kind: 'authority-changed', authority });
    }
    return { result, authorityGeneration: this.executingAuthority };
  }

  private async execute(request: CacheRequest): Promise<unknown> {
    if ('variables' in request && request.variables !== undefined) {
      // Structured clone retains undefined object fields; serde-wasm-bindgen
      // reads them as null. Match the JSON sent to GraphQL and stored in durable
      // link recipes, or a query and its optimistic updates address different
      // cache fields. Explicit nulls (including array slots) remain distinct.
      request = {
        ...request,
        variables: JSON.parse(JSON.stringify(request.variables)),
      };
    }
    return await match(request)
      .with({ kind: 'init' }, async (request) => {
        await this.init(request.scope, request.hotCapacity);
        const authority = await this.requireEngine().currentAuthority(
          request.scope
        );
        this.executingAuthority = authority.generation;
        this.settledAuthority = authority;
        return null;
      })
      .with({ kind: 'current-authority' }, async (request) => {
        const authority = await this.requireEngine().currentAuthority(
          request.identity
        );
        if (this.executingAuthority !== authority.generation)
          this.push({ kind: 'authority-changed', authority });
        this.executingAuthority = authority.generation;
        this.settledAuthority = authority;
        return authority;
      })
      .with({ kind: 'transition-authority' }, async (request) => {
        const context = request.traceparent
          ? Telemetry.remoteContext(request.traceparent)
          : Telemetry.captureContext();
        const result = await context.run(() =>
          Telemetry.span('crm.access.owner.execute', async (span) => {
            span.setAttr(
              'crm.access.denied',
              request.policy.endsWith(':denied')
            );
            const result = await this.requireEngine().transitionAuthority(
              request.identity,
              request.expected,
              request.policy
            );
            span.setAttr('crm.access.changed', result.changed);
            span.setAttr('crm.access.affected_ops', result.affectedOps.length);
            return result;
          })
        );
        this.executingAuthority = result.authority.generation;
        this.settledAuthority = result.authority;
        if (result.changed) {
          // The run's pages were fetched under the retired generation.
          this.sync.abort();
          this.push({ kind: 'authority-changed', authority: result.authority });
          this.push({
            kind: 'ops-affected',
            opIds: result.affectedOps,
            keys: [],
          });
          this.push({
            kind: 'cache-changed',
            revision: parseCacheRevision(result.revision),
          });
        }
        return result;
      })
      .with({ kind: 'current-revision' }, async () => {
        return parseCacheRevision(await this.requireEngine().currentRevision());
      })
      .with({ kind: 'current-storage-generation' }, async () => {
        return parseStorageGeneration(
          await this.requireEngine().currentStorageGeneration()
        );
      })
      .with({ kind: 'read' }, async (request) => {
        const engine = this.requireEngine();
        if (request.watch) {
          if (!engine.watchQuery || !request.opId)
            return { kind: 'unsupported' };
          return await engine.watchQuery(
            request.opId,
            request.query,
            request.operationName,
            request.variables,
            request.entityResolvers,
            request.watch.since
          );
        }
        const result: ReadResult = await engine.readQuery(
          request.opId,
          request.query,
          request.operationName,
          request.variables,
          request.entityResolvers
        );
        return result;
      })
      .with({ kind: 'read-records-by-keys' }, async (request) => {
        const result: ReadRecordsByKeysResult =
          await this.requireEngine().readRecordsByKeys(
            request.document,
            request.fragmentName,
            request.keys
          );
        return {
          ...result,
          revision: parseCacheRevision(result.revision),
        };
      })
      .with(
        { kind: 'people-context' },
        { kind: 'people-update' },
        { kind: 'people-search' },
        { kind: 'people-references' },
        { kind: 'people-sql' },
        { kind: 'contact-snapshot' },
        { kind: 'contact-reconcile' },
        (request) =>
          executePeopleRequest(
            this.requireEngine(),
            request,
            (message) => this.push(message),
            (result) => this.fanOut(result, true)
          )
      )
      .with({ kind: 'search' }, async (request) => {
        const result: SearchCachePage = await this.requireEngine().search(
          request.request
        );
        return result;
      })
      .with({ kind: 'entity-filter' }, async (request) => {
        const result: EntityFilterCacheResult =
          await this.requireEngine().entityFilter(request.request);
        return result.kind === 'unsupported'
          ? result
          : { ...result, revision: parseCacheRevision(result.revision) };
      })
      .with({ kind: 'calendar-range' }, async (request) => {
        const result: CalendarRangeCacheResult =
          await this.requireEngine().calendarRange(request.request);
        return result.kind === 'unsupported'
          ? result
          : { ...result, revision: parseCacheRevision(result.revision) };
      })
      .with({ kind: 'calendar-commit' }, async (request) => {
        const result = await this.requireEngine().calendarCommit(
          request.commit
        );
        result.revision = parseCacheRevision(result.revision);
        this.fanOut(result, true);
        const committed: CalendarCommitCacheResult = {
          kind: 'committed',
          revision: result.revision,
          changed: result.changed,
        };
        return committed;
      })
      .with({ kind: 'channel-timeline' }, async (request) => {
        const result: ChannelTimelineCacheResult =
          await this.requireEngine().channelTimeline(request.request);
        return result.kind === 'unsupported'
          ? result
          : { ...result, revision: parseCacheRevision(result.revision) };
      })
      .with({ kind: 'channel-timeline-commit' }, async (request) => {
        const { channel, ...result } =
          await this.requireEngine().channelTimelineCommit(request.commit);
        result.revision = parseCacheRevision(result.revision);
        this.fanOut(result, true);
        const committed: ChannelTimelineCommitCacheResult = {
          kind: 'committed',
          revision: result.revision,
          changed: result.changed,
          channel,
        };
        return committed;
      })
      .with({ kind: 'channel-timeline-evict' }, async (request) => {
        const { channelIds, hasMore, ...result } =
          await this.requireEngine().channelTimelineEvict(request.eviction);
        result.revision = parseCacheRevision(result.revision);
        this.fanOut(result, true);
        const evicted: ChannelTimelineEvictCacheResult = {
          kind: 'evicted',
          revision: result.revision,
          changed: result.changed,
          channelIds,
          hasMore,
        };
        return evicted;
      })
      .with({ kind: 'channel-timeline-stats' }, async () => {
        const stats: ChannelTimelineStatsCacheResult = {
          kind: 'stats',
          ...(await this.requireEngine().channelTimelineStats()),
        };
        return stats;
      })
      .with({ kind: 'write' }, async (request) => {
        const result = await this.writeQuery(request);
        result.revision = parseCacheRevision(result.revision);
        this.fanOut(result, true);
        return result;
      })
      .with({ kind: 'hydrate' }, async (request) => {
        const result = await this.hydrate(request);
        // Only cache-only consumers opt into hydration. Do not invalidate
        // foreground Soup queries or switch their authority mid-backfill.
        // Identity changes remain ordinary cache resets for every subscriber.
        this.publishHydration(result);
        const channel =
          result.channel === undefined ? {} : { channel: result.channel };
        const hydration: HydrationResult & Pick<WriteResult, 'reset'> =
          result.data === null
            ? {
                kind: 'void',
                revision: result.revision,
                reset: result.reset,
                ...channel,
              }
            : {
                kind: 'data',
                data: result.data,
                revision: result.revision,
                reset: result.reset,
                ...channel,
              };
        return hydration;
      })
      .with({ kind: 'enqueue-optimistic-mutation' }, async (request) => {
        const engine = this.requireEngine();
        const result: EnqueueOptimisticMutationResult =
          await engine.enqueueOptimisticMutation(
            request.originOpId,
            request.uuid,
            request.query,
            request.operationName,
            request.variables,
            request.data,
            request.linkPatches,
            request.revalidations,
            request.identityBindings,
            request.createdAtMs,
            request.owner,
            request.nowMs,
            request.leaseExpiresAtMs,
            request.clientMetadata,
            request.uncertainCalendarEventKeys,
            request.generation,
            request.taskDependencyRecipe
          );
        result.revision = parseCacheRevision(result.revision);
        this.fanOut(result, true);
        if (result.upsertKind.kind === 'replaced-pending') {
          this.push({
            kind: 'mutation-settled',
            settlement: {
              transactionId: result.upsertKind.removedTransactionId,
              mutationUuid: request.uuid,
              status: 'superseded',
              replacementTransactionId: result.transactionId,
            },
          });
        }
        return result;
      })
      .with({ kind: 'inspect-query-variants' }, async (request) => {
        return await this.requireEngine().inspectQueryVariants(
          request.query,
          request.operationName,
          request.path
        );
      })
      .with({ kind: 'inspect-query' }, async (request) => {
        return await this.requireEngine().inspectQuery(
          request.query,
          request.operationName,
          request.path,
          JSON.parse(JSON.stringify(request.variableFilters ?? []))
        );
      })
      .with(
        { kind: 'inspect-mutations' },
        async () => await this.requireEngine().inspectMutations()
      )
      .with({ kind: 'claim-next-mutation' }, async (request) => {
        const engine = this.requireEngine();
        return await engine.claimNextMutation(
          request.owner,
          request.nowMs,
          request.leaseExpiresAtMs
        );
      })
      .with({ kind: 'defer-optimistic-write' }, async (request) => {
        const engine = this.requireEngine();
        const result = await engine.deferOptimisticWrite(
          request.transactionId,
          request.leaseOwner,
          request.leaseGeneration,
          request.nextAttemptAtMs,
          request.error,
          request.serverFailure ?? false
        );
        if (result.kind === 'discarded-superseded') {
          result.revision = parseCacheRevision(result.revision);
          this.fanOut(result, true);
          this.push({
            kind: 'mutation-settled',
            settlement: {
              transactionId: request.transactionId,
              mutationUuid: result.mutationUuid,
              status: 'superseded',
              replacementTransactionId: result.replacementTransactionId,
            },
          });
        }
        return result;
      })
      .with({ kind: 'commit-optimistic-write' }, async (request) => {
        const engine = this.requireEngine();
        // Committing can flush settled layers into durable storage.
        const result = await engine.commitOptimisticWrite(
          request.transactionId,
          request.leaseOwner,
          request.leaseGeneration,
          request.query,
          request.operationName,
          request.variables,
          request.data,
          request.generation
        );
        result.revision = parseCacheRevision(result.revision);
        this.fanOut(result, true);
        const replacementTransactionId =
          result.kind === 'committed'
            ? undefined
            : result.replacementTransactionId;
        this.push({
          kind: 'mutation-settled',
          settlement:
            replacementTransactionId !== undefined
              ? {
                  transactionId: request.transactionId,
                  mutationUuid: result.mutationUuid,
                  status: 'superseded',
                  replacementTransactionId,
                }
              : result.kind === 'failed'
                ? {
                    transactionId: request.transactionId,
                    mutationUuid: result.mutationUuid,
                    status: 'permanently-failed',
                    error: result.error,
                    // The server took the mutation: only this device could
                    // not store its answer.
                    errorCode: LOCAL_COMMIT_FAILED,
                  }
                : {
                    transactionId: request.transactionId,
                    mutationUuid: result.mutationUuid,
                    status: 'committed',
                  },
        });
        return result;
      })
      .with({ kind: 'rollback-optimistic-write' }, async (request) => {
        const engine = this.requireEngine();
        const result = await engine.rollbackOptimisticWrite(
          request.transactionId,
          request.leaseOwner,
          request.leaseGeneration
        );
        result.revision = parseCacheRevision(result.revision);
        this.fanOut(result, true);
        this.push({
          kind: 'mutation-settled',
          settlement:
            result.kind === 'discarded-superseded'
              ? {
                  transactionId: request.transactionId,
                  mutationUuid: result.mutationUuid,
                  status: 'superseded',
                  replacementTransactionId: result.replacementTransactionId,
                }
              : {
                  transactionId: request.transactionId,
                  mutationUuid: result.mutationUuid,
                  status: 'permanently-failed',
                  error: request.error,
                  ...(request.errorCode === undefined
                    ? {}
                    : { errorCode: request.errorCode }),
                },
        });
        return result;
      })
      .with({ kind: 'invalidate' }, async (request) => {
        const engine = this.requireEngine();
        const result: AffectedOperationsResult = await engine.invalidateKeys(
          request.keys
        );
        result.revision = parseCacheRevision(result.revision);
        this.fanOut(
          {
            revision: result.revision,
            revisionAdvanced: true,
            changed: request.keys,
            affectedOps: result.affectedOps,
            reset: false,
            revalidations: [],
          },
          true
        );
        return result;
      })
      .with({ kind: 'delete-records' }, async (request) => {
        const engine = this.requireEngine();
        const result: AffectedOperationsResult = await engine.deleteKeys(
          request.keys
        );
        result.revision = parseCacheRevision(result.revision);
        this.fanOut(
          {
            revision: result.revision,
            revisionAdvanced: true,
            changed: request.keys,
            affectedOps: result.affectedOps,
            reset: false,
            revalidations: [],
          },
          true
        );
        return result;
      })
      .with({ kind: 'teardown' }, async (request) => {
        await this.requireEngine().teardownOperation(request.opId);
        return null;
      })
      .with({ kind: 'clear' }, async () => {
        // The run's saved state and pages belong to the cache being wiped.
        this.sync.abort();
        const result: CacheRevisionResult = await this.requireEngine().clear();
        this.executingAuthority = undefined;
        const revision = parseCacheRevision(result.revision);
        this.push({ kind: 'cache-changed', revision, reset: true });
        return revision;
      })
      .with({ kind: 'sync-fence' }, async (request) => {
        await this.requireEngine().syncFence(request.keys);
        return undefined;
      })
      .with(
        { kind: 'sync-lanes' },
        async () => await this.requireEngine().syncLanes()
      )
      .with({ kind: 'sync-start' }, { kind: 'sync-stop' }, () =>
        Promise.reject(new Error('sync runs are not queued requests'))
      )
      .exhaustive(() =>
        Promise.reject(new Error('Unknown cache worker request'))
      );
  }

  /** Emits the latest successful snapshot without touching storage. */
  recordCachedQueueDiagnostics(): void {
    const snapshot = this.latestQueueDiagnostics;
    this.telemetry.record({
      name: 'graphql_cache.queue_diagnostics',
      operationCategory: 'queue',
      outcome: 'success',
      errorCode: 'none',
      queueDiagnosticsAvailability: snapshot ? 'available' : 'unavailable',
      ...(snapshot
        ? {
            queueDepth: snapshot.depth,
            oldestAgeMs:
              snapshot.oldestCreatedAtMs === undefined
                ? 0
                : Math.max(0, this.wallClockNow() - snapshot.oldestCreatedAtMs),
          }
        : {}),
    });
  }

  /** Refreshes diagnostics only at serialized initialization/mutation checkpoints. */
  private async refreshQueueDiagnostics(force: boolean): Promise<void> {
    const observedAt = this.now();
    if (
      !force &&
      observedAt - this.lastQueueDiagnosticsAt < this.queueDiagnosticsIntervalMs
    ) {
      return;
    }
    this.lastQueueDiagnosticsAt = observedAt;
    const engine = this.engine;
    if (!engine || typeof engine.queueDiagnostics !== 'function') {
      this.recordCachedQueueDiagnostics();
      return;
    }

    const queueDiagnostics = engine.queueDiagnostics.bind(engine);
    let cancel!: () => void;
    const cancelled = new Promise<{ kind: 'cancelled' }>((resolve) => {
      cancel = () => resolve({ kind: 'cancelled' });
    });
    this.cancelQueueDiagnostics = cancel;
    const attempt = Promise.resolve()
      .then(() => queueDiagnostics())
      .then(
        (value) => ({ kind: 'result' as const, value }),
        (error: unknown) => ({ kind: 'error' as const, error })
      );
    let timeout: ReturnType<typeof setTimeout> | undefined;
    const timedOut = new Promise<{ kind: 'timeout' }>((resolve) => {
      timeout = setTimeout(
        () => resolve({ kind: 'timeout' }),
        this.queueDiagnosticsTimeoutMs
      );
    });

    try {
      const outcome = await Promise.race([attempt, timedOut, cancelled]);
      if (outcome.kind === 'cancelled') return;
      if (outcome.kind === 'timeout') {
        this.telemetry.record({
          name: 'graphql_cache.queue_diagnostics',
          operationCategory: 'queue',
          outcome: 'error',
          errorCode: 'timeout',
          queueDiagnosticsAvailability: this.latestQueueDiagnostics
            ? 'available'
            : 'unavailable',
        });
        return;
      }
      if (outcome.kind === 'error') {
        this.telemetry.record({
          name: 'graphql_cache.queue_diagnostics',
          operationCategory: 'queue',
          outcome: 'error',
          ...describeCacheError(outcome.error),
          queueDiagnosticsAvailability: this.latestQueueDiagnostics
            ? 'available'
            : 'unavailable',
        });
        return;
      }
      if (outcome.value.availability === 'unavailable') {
        this.recordCachedQueueDiagnostics();
        return;
      }

      const maxSafe = BigInt(Number.MAX_SAFE_INTEGER);
      const depthInteger = BigInt(outcome.value.depth);
      const oldestInteger =
        outcome.value.oldestCreatedAtMs === null
          ? undefined
          : BigInt(outcome.value.oldestCreatedAtMs);
      this.latestQueueDiagnostics = {
        depth: Number(
          depthInteger < 0n
            ? 0n
            : depthInteger > maxSafe
              ? maxSafe
              : depthInteger
        ),
        ...(oldestInteger === undefined
          ? {}
          : {
              oldestCreatedAtMs: Number(
                oldestInteger > maxSafe
                  ? maxSafe
                  : oldestInteger < -maxSafe
                    ? -maxSafe
                    : oldestInteger
              ),
            }),
      };
      this.recordCachedQueueDiagnostics();
    } catch (error) {
      // Parsing a malformed diagnostic is an observation failure only.
      this.telemetry.record({
        name: 'graphql_cache.queue_diagnostics',
        operationCategory: 'queue',
        outcome: 'error',
        ...describeCacheError(error),
        queueDiagnosticsAvailability: this.latestQueueDiagnostics
          ? 'available'
          : 'unavailable',
      });
    } finally {
      if (timeout !== undefined) clearTimeout(timeout);
      if (this.cancelQueueDiagnostics === cancel) {
        this.cancelQueueDiagnostics = undefined;
      }
    }
  }

  /** Download/compile/instantiate without acquiring the database lock or opening OPFS. */
  async prepare(): Promise<void> {
    await loadCacheWasm();
  }

  private async init(scope: string, hotCapacity?: number): Promise<void> {
    if (this.initPromise) {
      // Subsequent page clients routed to this elected engine re-init idempotently.
      await this.initPromise;
      if (this.scope !== scope) {
        throw new Error(
          `cache worker already initialized for scope ${this.scope}, got ${scope}`
        );
      }
      if (this.hotCapacity !== hotCapacity) {
        throw new Error(
          `cache worker already initialized with hot capacity ${String(this.hotCapacity)}, got ${String(hotCapacity)}`
        );
      }
      return;
    }
    this.scope = scope;
    this.hotCapacity = hotCapacity;
    this.initPromise = (async () => {
      const wasm = await loadCacheWasm();
      let schemaStartedAt = this.now();
      const onOwnerLockAcquired = this.options.onOwnerLockAcquired;
      const onOwnerLockBusy = this.options.onOwnerLockBusy;
      let storageGrantRequested = false;
      const awaitStorageGrant = onOwnerLockAcquired
        ? async () => {
            storageGrantRequested = true;
            // Time the open itself, not the wait for another owner.
            schemaStartedAt = this.now();
            await onOwnerLockAcquired();
          }
        : undefined;
      try {
        let openOutcome: CacheOpenOutcome;
        let schemaChange: CacheOpenSchemaChange | undefined;
        let queue: CacheQueueCrossing | undefined;
        if (awaitStorageGrant && onOwnerLockBusy) {
          const open = this.options.recoveryOpen
            ? wasm.openCacheForRecoveryWithOutcome
            : wasm.openCacheWithOutcome;
          // Checked before any open: an older artifact would queue for the
          // lock and touch storage without the coordinator's grant.
          if (!open || !wasm.cacheDatabaseIdentity) {
            throw new Error(
              'cache WASM predates storage-versioned databases; rebuild it'
            );
          }
          if (
            wasm.cacheDatabaseIdentity(scope) !== cacheDatabaseIdentity(scope)
          ) {
            throw new Error(
              'cache WASM storage version does not match this build'
            );
          }
          const opened = await this.openWhenOwnerLockIsFree(
            () => open(scope, hotCapacity, awaitStorageGrant, true),
            onOwnerLockBusy
          );
          this.engine = opened.engine;
          openOutcome = opened.outcome;
          schemaChange = opened.schemaChange;
          queue = opened.queue;
        } else if (this.options.recoveryOpen) {
          if (wasm.openCacheForRecoveryWithOutcome) {
            const opened = await wasm.openCacheForRecoveryWithOutcome(
              scope,
              hotCapacity,
              awaitStorageGrant
            );
            this.engine = opened.engine;
            openOutcome = opened.outcome;
            schemaChange = opened.schemaChange;
            queue = opened.queue;
          } else {
            this.engine = await wasm.openCacheForRecovery(scope, hotCapacity);
            openOutcome = 'reset-storage-uncertain';
          }
        } else if (wasm.openCacheWithOutcome) {
          const opened = await wasm.openCacheWithOutcome(
            scope,
            hotCapacity,
            awaitStorageGrant
          );
          this.engine = opened.engine;
          openOutcome = opened.outcome;
          schemaChange = opened.schemaChange;
          queue = opened.queue;
        } else {
          this.engine = await wasm.openCache(scope, hotCapacity);
          openOutcome = 'opened-existing';
        }
        if (awaitStorageGrant && !storageGrantRequested) {
          // A stale artifact opened storage without asking the coordinator.
          throw new Error('cache WASM does not support the owner-lock grant');
        }
        await this.engine.onChannelsChanged((changes) =>
          this.push({ kind: 'channels-changed', changes })
        );
        this.options.onInitializationOutcome?.(
          openOutcome,
          queueAfterOpen(openOutcome, queue)
        );
        this.telemetry.record({
          name: 'graphql_cache.schema_init',
          operationCategory: 'initialization',
          outcome: 'success',
          errorCode: 'none',
          openOutcome,
          ...(schemaChange === undefined
            ? {}
            : {
                schemaChange: schemaChange.change,
                schemaResetReason: schemaChange.resetReason,
                schemaChangedTypes: schemaChange.changedTypes,
                schemaDroppedRecords: schemaChange.droppedRecords,
                schemaIncompleteDocuments: schemaChange.incompleteDocuments,
                schemaRetiredOverlays: schemaChange.retiredOverlays,
                schemaAdoptMs: schemaChange.adoptMs,
              }),
          ...(queue && queue.outcome !== 'none'
            ? {
                queueOutcome: queue.outcome,
                queueKept: queue.kept,
                queueDropped: queue.dropped,
              }
            : {}),
          durationMs: this.now() - schemaStartedAt,
        });
        this.recordQueueCrossing(openOutcome, queue);
        await this.refreshQueueDiagnostics(true);
        // An older cache writes its Mail attachment facts when idle; the
        // first batch of a cache that has them reports that it is done.
        this.attachmentFactsPending =
          this.engine?.writeAttachmentFacts !== undefined;
      } catch (error) {
        this.telemetry.record({
          name: 'graphql_cache.schema_init',
          operationCategory: 'initialization',
          outcome: 'error',
          ...describeCacheError(error),
          durationMs: this.now() - schemaStartedAt,
        });
        throw error;
      }
    })();
    await this.initPromise;
  }

  /** One record per step of a wipe that carries the queue. */
  private recordQueueCrossing(
    openOutcome: CacheOpenOutcome,
    queue: CacheQueueCrossing | undefined
  ): void {
    const steps = [
      ['graphql_cache.queue_read', queue?.readMs],
      ['graphql_cache.recovery_wipe', queue?.wipeMs],
      ['graphql_cache.queue_import', queue?.importMs],
    ] as const;
    for (const [name, durationMs] of steps) {
      if (durationMs === undefined) continue;
      const failed =
        name === 'graphql_cache.queue_read' && queue?.outcome === 'unreadable';
      this.telemetry.record({
        name,
        operationCategory: 'initialization',
        outcome: failed ? 'error' : 'success',
        errorCode: failed ? 'integrity' : 'none',
        openOutcome,
        ...(queue ? { queueOutcome: queue.outcome } : {}),
        durationMs,
      });
    }
  }

  private async openWhenOwnerLockIsFree(
    open: () => Promise<CacheOpenResult>,
    onOwnerLockBusy: (attempt: number) => Promise<void>
  ): Promise<CacheOpenResult> {
    for (let attempt = 1; ; attempt += 1) {
      try {
        return await open();
      } catch (error) {
        if (!isOwnerLockUnavailable(error)) throw error;
        await onOwnerLockBusy(attempt);
      }
    }
  }

  private reportResetRequired(error: unknown): void {
    if (
      this.resetRequiredReported ||
      (typeof error !== 'object' && typeof error !== 'function') ||
      error === null ||
      !('cacheStorageResetRequired' in error) ||
      error.cacheStorageResetRequired !== true
    ) {
      return;
    }
    this.resetRequiredReported = true;
    this.options.onStorageResetRequired?.(
      error instanceof Error ? error : new Error('cache storage reset required')
    );
  }

  private resolveDrainWaitersIfIdle(): void {
    if (
      this.activeRequestHandlers > 0 ||
      this.running ||
      this.queue.length > 0
    ) {
      return;
    }
    for (const resolve of this.drainWaiters) resolve();
    this.drainWaiters.clear();
  }

  /** Notifies every page routed to this elected engine. */
  private fanOut(result: WriteResult, cacheChanged: boolean): void {
    if (result.affectedOps.length > 0) {
      this.push({
        kind: 'ops-affected',
        opIds: result.affectedOps,
        keys: result.changed,
        ...(result.fieldChanges === undefined
          ? {}
          : { fieldChanges: result.fieldChanges }),
      });
    }
    if (cacheChanged && result.revisionAdvanced) {
      this.push({
        kind: 'cache-changed',
        revision: result.revision,
        ...(!result.reset && result.searchChangedBuckets !== undefined
          ? { searchChangedBuckets: result.searchChangedBuckets }
          : {}),
        ...(!result.reset && result.unchangedViews !== undefined
          ? { unchangedViews: result.unchangedViews }
          : {}),
        ...(result.reset ? { reset: true } : {}),
      });
    }
  }

  private push(msg: CachePush): void {
    for (const port of this.ports) {
      port.postMessage({
        ...msg,
        authorityGeneration: this.executingAuthority,
      });
    }
  }

  private requireEngine(): CacheEngine {
    if (!this.engine) {
      throw new Error('cache worker not initialized (send init first)');
    }
    return this.engine;
  }
}

/** The view proof a write result reports, inside its authority envelope. */
function writeProof(
  dispatched: unknown
): { ms: number | undefined; failed: boolean } | undefined {
  const result =
    typeof dispatched === 'object' &&
    dispatched !== null &&
    'result' in dispatched
      ? dispatched.result
      : dispatched;
  if (typeof result !== 'object' || result === null) return undefined;
  const ms =
    'proofMs' in result && typeof result.proofMs === 'number'
      ? result.proofMs
      : undefined;
  const failed = 'proofFailed' in result && result.proofFailed === true;
  return ms === undefined && !failed ? undefined : { ms, failed };
}
