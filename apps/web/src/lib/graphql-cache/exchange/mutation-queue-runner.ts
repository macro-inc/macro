/**
 * Strict runner for the durable optimistic mutation queue.
 *
 * The cache worker owns the queue; this runner claims its head, decides how
 * to send it, and settles the outcome. Two pieces of state drive it:
 *
 * - The pump (`drainQueue`) runs on a timer, `online`, or cache restore and
 *   claims the next runnable head while no attempt is active. A durable
 *   enqueue may also claim its own head immediately (`admit`).
 * - The head machine tracks the claimed attempt:
 *
 *       idle | confirmed-unsettled
 *         │ claim
 *         ├─ same head as confirmed ──▶ settling (re-apply; never resend)
 *         ▼
 *       preparing ── superseded discard ──▶ idle
 *         │       └─ veto or recovery failure ──▶ settling
 *         │          (a recovery failure is first deferred and asked again)
 *         ▼
 *       in-flight ── replay rejected unsettled ──▶ settling
 *         ▼
 *       settling ──▶ idle, or confirmed-unsettled when the server
 *                    confirmed the head but its local commit failed
 *
 * Every attempt carries a token: the storage generation it was claimed in plus
 * its lease owner and generation. The lease fences durable writes in the
 * worker; the storage generation fences this runner. A storage reset bumps
 * the generation and returns the head to idle, which retires every token.
 * Head changes go through `transition`, which checks the token, and each
 * awaited step rechecks `isCurrent` before it acts. Releasing live callers as
 * queued and scheduling the pump are idempotent wakeups and are not fenced.
 *
 * A page that reloads or closes mid-attempt leaves its lease on the head. When
 * the pump finds the head held, it waits for the holder's page to go
 * (`MutationQueueOwner.departed`), gives a request the page may have left in
 * flight `LEASE_RELEASE_GRACE_MS` to land, looks at the head again, and
 * releases the claim the holder has on it then with the holder's own owner and
 * generation, so the head runs again without waiting out `QUEUE_LEASE_MS`. The
 * engine refuses the release once the claim has moved on. Inspections read the
 * whole queue. The pump looks once per background poll, when a foreground
 * caller needs to know whether a lease is being recovered, and to release or
 * verify a departed owner's claim.
 */

import { anyAbortSignal } from '@core/util/abort-signal';
import { fireAndForget } from '@core/util/fireAndForget';
import { Telemetry, type TraceContext } from '@macro-inc/observability';
import {
  type Client,
  CombinedError,
  createRequest,
  makeOperation,
  type Operation,
  type OperationResult,
} from '@urql/core';
import { type DocumentNode, Kind, parse } from 'graphql';
import { match } from 'ts-pattern';
import {
  mutationTraceParentOf,
  TRACE_PARENT_CONTEXT_KEY,
} from '../../urql-solid/trace-parent-exchange';
import { UNKNOWN_CACHE_GENERATION } from '../generation-mirror';
import { CacheSettlementUnwrittenError } from '../host/errors';
import type { CacheHost } from '../host/types';
import {
  type ClaimedMutation,
  type CommitOptimisticWriteResult,
  type EnqueueOptimisticMutationResult,
  LOCAL_COMMIT_FAILED,
  type MutationClaim,
  type MutationInspection,
  type MutationLease,
  type QueryRevalidationWire,
} from '../protocol';
import { cacheSessionGeneration } from '../session-generation';
import { onlyEffectErrors } from './effect-errors';
import type { MutationQueueOwner } from './mutation-queue-owner';
import {
  failureDetails,
  type LeaseReleaseOutcome,
  type MutationAttemptDetails,
  type MutationAttemptOutcome,
  type MutationAttemptTelemetry,
  NOOP_MUTATION_ATTEMPT_TELEMETRY,
  NOOP_MUTATION_QUEUE_TELEMETRY,
  recoverySkipReason,
} from './mutation-queue-telemetry';
import type { NormalizedCacheExchangeOptions } from './normalized-cache-exchange';
import {
  LocalCommitFailedError,
  notifyOptimisticMutationEnqueued,
  optimisticContextOf,
  withOptimisticMutationDisposition,
} from './optimistic';

/**
 * Private operation-context field carrying the optimistic transaction id
 * from forward time to result time. Lives on the operation (not keyed by
 * urql operation key): identical concurrent mutations share a key but each
 * carries its own transaction.
 */
const QUEUE_ATTEMPT_CONTEXT_KEY = 'normalizedCacheQueueAttempt';
export const QUEUE_REQUEST_TIMEOUT_MS = 60_000;
export const QUEUE_LEASE_MS = 5 * 60_000;
const EMPTY_QUEUE_POLL_MS = 30_000;
// A departed page's request may still reach the server, as a request whose
// connection dropped may: the runner sends that one again after
// `retryDelayMs(1)`, and a departed page's claim waits as long.
const LEASE_RELEASE_GRACE_MS = retryDelayMs(1);
// A deferred admission usually waits on user info, which lands within a
// second or two of the cache client at startup.
const DEFERRED_ADMISSION_RETRY_MS = 1_000;
// Admission reads local storage, which can stall or reopen (a busy tab, a
// resumed app). Ask again before treating that as the head's failure; the
// bound keeps a broken head from holding the queue.
const MAX_ADMISSION_FAILURES = 3;
const MAX_MUTATION_SERVER_FAILURES = 10;
const MUTATION_LIFECYCLE_TIMEOUT_MS = 2_000;

async function boundedMutationLifecycle<T>(work: () => Promise<T>): Promise<T> {
  let timer: ReturnType<typeof setTimeout> | undefined;
  try {
    return await Promise.race([
      work(),
      new Promise<never>((_, reject) => {
        timer = setTimeout(
          () => reject(new Error('Mutation recovery timed out')),
          MUTATION_LIFECYCLE_TIMEOUT_MS
        );
      }),
    ]);
  } finally {
    if (timer !== undefined) clearTimeout(timer);
  }
}

/** Storage generation captured when work starts; a reset retires it. */
export type StorageEpoch = { storageGeneration: number };

/** A storage epoch and the lease owner a claim made in it uses. */
export type ClaimEpoch = StorageEpoch & { leaseOwner: string };

/** Fences one claimed attempt in this runner and in the durable queue. */
type AttemptToken = ClaimEpoch & {
  transactionId: string;
  leaseGeneration: string;
};

export type QueueAttemptContext = AttemptToken & {
  mutation?: ClaimedMutation;
  attemptCount: number;
  serverFailureCount: number;
  /** A kept response that committed without its rows: its lists are read
   * again when it is applied. */
  rowsMissing?: boolean;
  /** Transport-only metadata; urql drops the response on error-free payloads. */
  response?: Response;
  telemetry?: MutationAttemptTelemetry;
  /** Set once a settlement of its answer was never acknowledged. */
  again?: SettledAgain;
};

/** An answer's settlements under one claim, and what is decided of it once. */
type SettledAgain = {
  unacknowledged: number;
  /** Whether the retry policy sends the mutation again. */
  retry: boolean;
};

/** An answered attempt that may still hold the head, to settle again then. */
type UnsettledAttempt = {
  attempt: QueueAttemptContext;
  result: OperationResult;
  retryAt: number;
};

function claimOf(token: AttemptToken): MutationClaim {
  return { owner: token.leaseOwner, generation: token.leaseGeneration };
}

export function queueAttemptOf(op: Operation): QueueAttemptContext | undefined {
  const value: unknown = op.context[QUEUE_ATTEMPT_CONTEXT_KEY];
  if (
    value !== null &&
    typeof value === 'object' &&
    'transactionId' in value &&
    'leaseOwner' in value &&
    'leaseGeneration' in value
  ) {
    return value as QueueAttemptContext;
  }
  return undefined;
}

function withQueueAttempt(
  op: Operation,
  attempt: QueueAttemptContext,
  trace?: TraceContext
): Operation {
  return makeOperation(op.kind, op, {
    ...op.context,
    [QUEUE_ATTEMPT_CONTEXT_KEY]: attempt,
    ...(trace && { [TRACE_PARENT_CONTEXT_KEY]: trace }),
  });
}

export function replayDocument(query: string, name?: string): DocumentNode {
  const document = parse(query);
  if (!name) return document;
  const definitions = document.definitions.filter(
    (definition) =>
      definition.kind !== Kind.OPERATION_DEFINITION ||
      definition.name?.value === name
  );
  if (
    !definitions.some(
      (definition) => definition.kind === Kind.OPERATION_DEFINITION
    )
  ) {
    throw new Error(`queued GraphQL operation ${name} is missing`);
  }
  return { ...document, definitions };
}

function retryDelayMs(attemptCount: number): number {
  return Math.min(1_000 * 2 ** Math.max(0, attemptCount - 1), 60_000);
}

function wait(ms: number): Promise<void> {
  return new Promise((resolve) => {
    setTimeout(resolve, ms);
  });
}

/** The head's unexpired claim, as an inspection reports it. */
type HeadClaim = {
  transactionId: string;
  itemId: string;
  lease: MutationLease;
};

type HeadLeaseStatus = 'blocked' | 'recovering' | 'unleased';

function activeClaimOf(entry?: MutationInspection): HeadClaim | undefined {
  if (!entry?.lease || entry.lease.expiresAtMs <= Date.now()) return undefined;
  return {
    transactionId: entry.transactionId,
    itemId: entry.uuid,
    lease: entry.lease,
  };
}

function sameClaim(a: HeadClaim, b: HeadClaim): boolean {
  return (
    a.transactionId === b.transactionId &&
    a.lease.owner === b.lease.owner &&
    a.lease.generation === b.lease.generation
  );
}

/** Bounds network time inside the lease and retains HTTP status for settlement. */
export function withQueueRequestTimeout(op: Operation): Operation {
  const operationFetch = op.context.fetch ?? globalThis.fetch;
  const attempt = queueAttemptOf(op);
  return makeOperation(op.kind, op, {
    ...op.context,
    cacheSessionGeneration: cacheSessionGeneration.capture(),
    fetch: async (input, init) => {
      const timeoutSignal = AbortSignal.timeout(QUEUE_REQUEST_TIMEOUT_MS);
      const send = () =>
        operationFetch(input, {
          ...init,
          signal: init?.signal
            ? anyAbortSignal([init.signal, timeoutSignal])
            : timeoutSignal,
        });
      const response = await (attempt?.telemetry?.run(send) ?? send());
      if (attempt) attempt.response = response;
      return response;
    },
  });
}

function queuedMutationResult(
  op: Operation,
  transactionId: string
): OperationResult {
  return withOptimisticMutationDisposition(
    {
      operation: op,
      data: optimisticContextOf(op)?.optimisticResponse,
      error: undefined,
      extensions: undefined,
      stale: false,
      hasNext: false,
    },
    { kind: 'queued', transactionId }
  );
}

/** Only an authoritative GraphQL rejection carries a domain failure code. */
function mutationErrorCode(
  error: CombinedError | undefined
): string | undefined {
  if (error?.networkError) return;
  const code = error?.graphQLErrors[0]?.extensions.code;
  return typeof code === 'string' ? code : undefined;
}

/** Server response kept until its local commit succeeds. */
type ConfirmedMutation = {
  transactionId: string;
  result: OperationResult;
  /** Its effect errors were cleared before it was kept. */
  rowsMissing: boolean;
};

/** Phase of the claimed queue head; at most one attempt is active. */
type HeadState =
  | { kind: 'idle' }
  /** The server confirmed this head but its local commit failed. */
  | { kind: 'confirmed-unsettled'; confirmed: ConfirmedMutation }
  /** Startup recovery and `beforeMutationAttempt` admission. */
  | { kind: 'preparing' }
  /** Forwarded by its live caller or replayed from durable data. */
  | { kind: 'in-flight' }
  /** Writing the attempt's durable outcome. */
  | { kind: 'settling'; confirmed?: ConfirmedMutation };

const IDLE: HeadState = { kind: 'idle' };
const PREPARING: HeadState = { kind: 'preparing' };
const IN_FLIGHT: HeadState = { kind: 'in-flight' };
const SETTLING: HeadState = { kind: 'settling' };

/** An active attempt holds the head; the pump must not claim another. */
function isActive(head: HeadState): boolean {
  return match(head.kind)
    .with('preparing', 'in-flight', 'settling', () => true)
    .with('idle', 'confirmed-unsettled', () => false)
    .exhaustive();
}

function confirmedOf(head: HeadState): ConfirmedMutation | undefined {
  return head.kind === 'confirmed-unsettled' || head.kind === 'settling'
    ? head.confirmed
    : undefined;
}

/** A network result for the in-flight head starts its settlement. */
function receiveResult(head: HeadState): HeadState {
  return head.kind === 'in-flight' ? SETTLING : head;
}

function confirm(confirmed: ConfirmedMutation) {
  return (head: HeadState): HeadState =>
    isActive(head)
      ? { kind: 'settling', confirmed }
      : { kind: 'confirmed-unsettled', confirmed };
}

function forgetConfirmed(head: HeadState): HeadState {
  if (head.kind === 'confirmed-unsettled') return IDLE;
  return head.kind === 'settling' ? SETTLING : head;
}

/** Releases the head; an unapplied server confirmation stays pinned. */
function release(head: HeadState): HeadState {
  const confirmed = confirmedOf(head);
  return confirmed ? { kind: 'confirmed-unsettled', confirmed } : IDLE;
}

type LiveQueuedOperation = {
  operation: Operation;
  resolveRoute: (result: OperationResult | undefined) => void;
};

export type PendingMutationEnqueue = {
  id: string;
  routed: Promise<OperationResult | undefined>;
  state: () => 'pending' | 'claimed' | 'retired';
  release: () => void;
};

export type MutationQueueRunnerDeps = {
  host: CacheHost;
  client: Client;
  options: Pick<
    NormalizedCacheExchangeOptions,
    | 'prepareMutationQueue'
    | 'beforeMutationAttempt'
    | 'onMutationAttemptResult'
    | 'shouldRetryMutation'
    | 'onCacheError'
    | 'mutationQueueTelemetry'
  >;
  /** Lease owner for this exchange's claims, and other owners' liveness. */
  owner: MutationQueueOwner;
  /** Sends an operation down the exchange's network stream. */
  forward: (op: Operation) => void;
  /** Delivers a result through the exchange's normal write path. */
  writeThrough: (
    result: OperationResult
  ) => Promise<OperationResult | undefined>;
  /** Query text and variables the cache normalizes `op`'s data against. */
  cacheDocument: (op: Operation) => {
    generation?: string;
    query: string;
    operationName?: string;
    variables?: Record<string, unknown>;
  };
  /** Returns whether reported deletion may have changed observer membership. */
  deleteReportedRecords: (
    result: OperationResult
  ) => Promise<{ attempted: boolean }>;
  /**
   * Replays explicit deletions mixed into a committed response, in order.
   * Undefined when there is nothing to replay, so settlement does not yield.
   */
  replayExplicitEffects: (
    op: Operation,
    data: unknown,
    isCurrent: () => boolean
  ) => Promise<unknown> | undefined;
  /** Refreshes queries a settled mutation could not update in place. */
  revalidate: (
    revalidations: QueryRevalidationWire[],
    mutation?: Operation,
    affectedOps?: readonly string[],
    refetchAll?: boolean
  ) => Promise<void>;
};

/** The exchange's view of the queue runner. */
export type MutationQueueRunner = {
  /**
   * Captures the storage epoch an enqueue starts in, and the lease owner its
   * initial claim must use.
   */
  epoch: () => ClaimEpoch;
  /** False once a storage reset has retired `epoch`. */
  isCurrent: (epoch: StorageEpoch) => boolean;
  /** Lets the local pump recognize the caller before enqueue acknowledges. */
  trackEnqueue: (operation: Operation) => PendingMutationEnqueue;
  /** Holds a durably enqueued caller until the strict queue routes it. */
  admit: (
    op: Operation,
    enqueue: EnqueueOptimisticMutationResult,
    epoch: ClaimEpoch,
    pending?: PendingMutationEnqueue
  ) => Promise<OperationResult | undefined>;
  /** Settles a queue attempt's network result. */
  settle: (
    result: OperationResult,
    attempt: QueueAttemptContext
  ) => Promise<OperationResult>;
  /** Schedules the first drain. */
  start: () => void;
  /** Probes the queue now, keeping the request until a claim can run. */
  wake: () => void;
  /** Retires every attempt token and returns the head to idle. */
  resetStorage: () => void;
  /** The caller of an operation gave it up, which cancels its request. */
  abandon: (operationKey: number) => void;
  /**
   * Stops sending, and lets the queue's owner go once no request it sent is
   * unanswered: another page sends what a departed owner had claimed.
   */
  dispose: () => void;
};

export function createMutationQueueRunner(
  deps: MutationQueueRunnerDeps
): MutationQueueRunner {
  const { host, client, options, owner, forward, writeThrough } = deps;
  const telemetry =
    options.mutationQueueTelemetry ?? NOOP_MUTATION_QUEUE_TELEMETRY;
  const liveQueuedOps = new Map<string, LiveQueuedOperation>();
  let storageGeneration = 0;
  let activeAttempt: AttemptToken | undefined;
  // Requests on their way, with the key of the operation a caller still holds.
  // Unlike the active attempt, they survive a reset.
  const unanswered = new Map<AttemptToken, number | undefined>();
  let disposed = false;
  // Queue IDs advance in order; retries advance their lease.
  // Keep the watermark after settlement so a late claim cannot revive an old head.
  let latestClaim:
    | Pick<ClaimedMutation, 'transactionId' | 'leaseGeneration'>
    | undefined;
  // The durable queue is strictly ordered. A confirmed head keeps its server
  // response until local settlement succeeds, without repeating a server
  // effect after a cache failure. Process loss still requires server-side
  // idempotency to make replay safe across runners.
  let head: HeadState = IDLE;
  // Pump state: wakeups and the retry hint are independent of the head.
  let queuePreparation: Promise<void> | undefined;
  // Failed admissions per head; cleared once the head is admitted or failed.
  const admissionFailures = new Map<string, number>();
  let drainRunning = false;
  let drainRequested = false;
  let enqueueVersion = 0;
  const pendingEnqueues = new Map<
    string,
    {
      live: LiveQueuedOperation;
      claim: () => void;
      retire: (error?: Error) => void;
    }
  >();
  let deferredUntil: number | undefined;
  let drainTimer: ReturnType<typeof setTimeout> | undefined;
  // Lease owners whose page this runner is waiting to see go.
  const watchedOwners = new Set<string>();
  // Hold foreground callers while a departed owner's head is being recovered.
  const recoveringOwners = new Set<string>();
  // When a drain last inspected the queue for a held head.
  let headInspectedAt: number | undefined;
  let unsettled: UnsettledAttempt | undefined;

  function isNewClaim(claim: ClaimedMutation): boolean {
    if (!latestClaim) return true;
    const id = BigInt(claim.transactionId);
    const previousId = BigInt(latestClaim.transactionId);
    return (
      id > previousId ||
      (id === previousId &&
        BigInt(claim.leaseGeneration) > BigInt(latestClaim.leaseGeneration))
    );
  }

  function isCurrent(token: StorageEpoch | AttemptToken): boolean {
    if (token.storageGeneration !== storageGeneration) return false;
    if (!('leaseGeneration' in token)) return true;
    return (
      activeAttempt?.transactionId === token.transactionId &&
      activeAttempt?.leaseOwner === token.leaseOwner &&
      activeAttempt?.leaseGeneration === token.leaseGeneration
    );
  }

  /** Moves the head only while `token` has survived every storage reset. */
  function transition(
    token: StorageEpoch,
    next: HeadState | ((head: HeadState) => HeadState)
  ): boolean {
    if (!isCurrent(token)) return false;
    head = typeof next === 'function' ? next(head) : next;
    return true;
  }

  function letOwnerGo(): void {
    if (disposed && unanswered.size === 0) owner.dispose();
  }

  function answered(attempt: AttemptToken): void {
    if (unanswered.delete(attempt)) letOwnerGo();
  }

  function scheduleDrain(delayMs = 0): void {
    if (drainTimer !== undefined) clearTimeout(drainTimer);
    drainTimer = undefined;
    if (disposed) return;
    drainTimer = setTimeout(
      () => {
        drainTimer = undefined;
        fireAndForget(drainQueue(), 'graphql-cache-mutation-queue');
      },
      drainRequested ? 0 : delayMs
    );
  }

  function wakeDrain(): void {
    // Keep the wakeup until the runner can claim again. An interrupted
    // claim/settlement may still be unwinding and scheduling its backoff.
    drainRequested = true;
    scheduleDrain();
  }

  function trackEnqueue(operation: Operation): PendingMutationEnqueue {
    const id = crypto.randomUUID();
    let resolveRoute!: LiveQueuedOperation['resolveRoute'];
    const routed = new Promise<OperationResult | undefined>((resolve) => {
      resolveRoute = resolve;
    });
    let state: ReturnType<PendingMutationEnqueue['state']> = 'pending';
    pendingEnqueues.set(id, {
      live: { operation, resolveRoute },
      claim: () => {
        state = 'claimed';
      },
      retire: (error) => {
        state = 'retired';
        resolveRoute(
          error && {
            operation,
            error: new CombinedError({ networkError: error }),
            stale: false,
            hasNext: false,
          }
        );
      },
    });
    return {
      id,
      routed,
      state: () => state,
      release: () => pendingEnqueues.delete(id),
    };
  }

  function attachPendingEnqueue(claimed: ClaimedMutation): void {
    const id = claimed.clientMetadata?.liveEnqueueId;
    if (typeof id !== 'string') return;
    const pending = pendingEnqueues.get(id);
    if (!pending) return;
    pendingEnqueues.delete(id);
    pending.claim();
    liveQueuedOps.set(claimed.transactionId, pending.live);
    notifyOptimisticMutationEnqueued(
      pending.live.operation,
      claimed.transactionId
    );
  }

  function retirePendingEnqueues(error: Error): void {
    for (const pending of pendingEnqueues.values()) pending.retire(error);
    pendingEnqueues.clear();
  }

  function resolveLiveOperationAsQueued(transactionId: string): void {
    const live = liveQueuedOps.get(transactionId);
    if (!live) return;
    liveQueuedOps.delete(transactionId);
    live.resolveRoute(queuedMutationResult(live.operation, transactionId));
  }

  function resolveLiveOperationsAsQueued(queueProgressing = false): void {
    for (const [transactionId, live] of liveQueuedOps) {
      if (queueProgressing && optimisticContextOf(live.operation)?.waitForQueue)
        continue;
      resolveLiveOperationAsQueued(transactionId);
    }
  }

  /**
   * Routes one leased queue head to local settlement or the network. Await
   * points match the pre-extraction runner: forwarding a live caller must
   * stay synchronous with its claim, or callers behind it would be released.
   */
  async function routeClaimedMutation(
    claimed: ClaimedMutation,
    epoch: ClaimEpoch
  ): Promise<void> {
    const attempt: QueueAttemptContext = {
      mutation: claimed,
      transactionId: claimed.transactionId,
      leaseOwner: epoch.leaseOwner,
      leaseGeneration: claimed.leaseGeneration,
      attemptCount: claimed.attemptCount,
      serverFailureCount: claimed.serverFailureCount ?? 0,
      storageGeneration: epoch.storageGeneration,
    };
    if (!isCurrent(epoch) || !isNewClaim(claimed)) return;
    latestClaim = claimed;
    activeAttempt = attempt;
    // The strict queue cannot claim this transaction until older rows leave.
    for (const id of liveQueuedOps.keys())
      if (BigInt(id) < BigInt(claimed.transactionId))
        resolveLiveOperationAsQueued(id);
    attachPendingEnqueue(claimed);
    const attemptTelemetry = telemetry.attempt(claimed);
    attempt.telemetry = attemptTelemetry;
    // Settlement ends a sent attempt; anything that returns before sending
    // without its own outcome was retired by a storage reset.
    let sent = false;
    try {
      await routeClaimedAttempt(claimed, attempt, attemptTelemetry, () => {
        sent = true;
      });
    } finally {
      if (!sent) attemptTelemetry.finish('detached');
    }
  }

  async function routeClaimedAttempt(
    claimed: ClaimedMutation,
    attempt: QueueAttemptContext,
    attemptTelemetry: MutationAttemptTelemetry,
    markSent: () => void
  ): Promise<void> {
    const admissionTraceparent = claimed.clientMetadata?.admissionTraceparent;
    const admissionTrace =
      typeof admissionTraceparent === 'string'
        ? Telemetry.remoteContext(admissionTraceparent)
        : undefined;
    const confirmed = confirmedOf(head);
    if (confirmed?.transactionId === claimed.transactionId) {
      // claim → settling: re-apply the server's response before admission
      // hooks run, so they can never veto or resend a confirmed head.
      if (!transition(attempt, { kind: 'settling', confirmed })) return;
      deferredUntil = undefined;
      attempt.rowsMissing = confirmed.rowsMissing;
      const settle = () =>
        writeThrough({
          ...confirmed.result,
          operation: withQueueAttempt(
            confirmed.result.operation,
            attempt,
            attemptTelemetry.traceContext()
          ),
        });
      await (admissionTrace
        ? attemptTelemetry.run(settle, admissionTrace)
        : settle());
      resolveLiveOperationsAsQueued(deferredUntil === undefined);
      return;
    }
    // claim → preparing. Claiming another head proves the previous one was
    // removed, including settlement by another runner or a storage reset.
    if (!transition(attempt, PREPARING)) return;
    try {
      if (options.prepareMutationQueue) await prepareQueueRecovery();
      const admission = options.beforeMutationAttempt
        ? await boundedMutationLifecycle(() =>
            options.beforeMutationAttempt!(claimed)
          )
        : true;
      if (admission === 'defer') {
        await deferAdmission(claimed, attempt);
        attemptTelemetry.finish('deferred');
        return;
      }
      if (!admission) {
        admissionFailures.delete(claimed.transactionId);
        // preparing → settling → idle: discard obsolete local intent.
        if (!transition(attempt, SETTLING)) return;
        await host.rollbackOptimisticWrite(
          claimed.transactionId,
          claimOf(attempt),
          'Obsolete local intent',
          'LOCAL_SUPERSEDED'
        );
        if (!transition(attempt, IDLE)) return;
        attemptTelemetry.finish('discarded', { errorCode: 'LOCAL_SUPERSEDED' });
        resolveLiveOperationAsQueued(claimed.transactionId);
        resolveLiveOperationsAsQueued(true);
        scheduleDrain();
        return;
      }
    } catch {
      const failures = (admissionFailures.get(claimed.transactionId) ?? 0) + 1;
      if (failures < MAX_ADMISSION_FAILURES) {
        admissionFailures.set(claimed.transactionId, failures);
        await deferAdmission(claimed, attempt);
        attemptTelemetry.finish('retry-scheduled', {
          failure: 'local',
          errorCode: 'LOCAL_RECOVERY_FAILED',
          retryDelayMs: DEFERRED_ADMISSION_RETRY_MS,
        });
        return;
      }
      admissionFailures.delete(claimed.transactionId);
      await failPreparation(claimed, attempt, attemptTelemetry);
      return;
    }
    admissionFailures.delete(claimed.transactionId);
    if (disposed || !owner.holds(attempt.leaseOwner)) {
      // While this head waited for admission the client ended, or the page
      // was hidden and let its owner go, so another page may have released
      // and sent this claim. Hand the claim back; the next drain claims it under the page's owner.
      await deferAdmission(claimed, attempt);
      attemptTelemetry.finish('deferred');
      return;
    }
    // A superseded create can already exist on the server. Replay it to
    // recover its identity before sending the newer edit or discard.
    // Older hosts omit this flag: conservatively replay rather than loop
    // forever asking the engine to discard a write it must retain.
    const discard =
      claimed.superseded && claimed.requiresConfirmation === false;
    // preparing → idle (discard) or in-flight (send).
    if (!transition(attempt, discard ? IDLE : IN_FLIGHT)) return;
    deferredUntil = undefined;
    if (discard) {
      const discarded = await host.deferOptimisticWrite(
        claimed.transactionId,
        claimOf(attempt),
        Date.now(),
        'superseded before network replay'
      );
      if (discarded.kind !== 'discarded-superseded') {
        throw new Error('superseded mutation was unexpectedly deferred');
      }
      attemptTelemetry.finish('superseded');
      resolveLiveOperationAsQueued(claimed.transactionId);
      resolveLiveOperationsAsQueued(true);
      scheduleDrain();
      return;
    }
    const live = liveQueuedOps.get(claimed.transactionId);
    unanswered.set(attempt, live?.operation.key);
    if (live) {
      liveQueuedOps.delete(claimed.transactionId);
      live.resolveRoute(undefined);
      markSent();
      attemptTelemetry.sent('live', mutationTraceParentOf(live.operation));
      forward(
        withQueueRequestTimeout(withQueueAttempt(live.operation, attempt))
      );
    } else {
      let replayOperation: Operation | undefined;
      attemptTelemetry.sent('replay', admissionTrace);
      // No caller is left to name a trace, so the reads the reply starts
      // join this attempt's.
      const parent = attemptTelemetry.traceContext();
      try {
        const replay = client.mutation(
          replayDocument(claimed.query, claimed.operationName),
          claimed.variables,
          {
            requestPolicy: 'network-only',
            [QUEUE_ATTEMPT_CONTEXT_KEY]: attempt,
            ...(parent && { [TRACE_PARENT_CONTEXT_KEY]: parent }),
          }
        );
        await replay.toPromise().then((result) => {
          replayOperation = result.operation;
          // Normal exchange results settle the attempt in writeThrough
          // before resolving. Reject only an otherwise-unhandled error.
          if (result.error && isActive(head)) {
            return Promise.reject(result.error);
          }
        });
      } catch (error) {
        try {
          // in-flight → settling → idle: the replay never reached settlement.
          if (!transition(attempt, SETTLING)) return;
          const rolledBack = await host.rollbackOptimisticWrite(
            claimed.transactionId,
            claimOf(attempt),
            error instanceof Error ? error.message : String(error),
            error instanceof CombinedError
              ? mutationErrorCode(error)
              : undefined
          );
          if (!isCurrent(attempt)) return;
          attemptTelemetry.finish(
            rolledBack.kind === 'rolled-back' ? 'rolled-back' : 'superseded',
            error instanceof CombinedError
              ? failureDetails(error, error.response ?? attempt.response)
              : { failure: 'local' }
          );
          if (rolledBack.kind === 'rolled-back') {
            fireAndForget(
              deps.revalidate(rolledBack.revalidations ?? [], replayOperation),
              'graphql-cache-mutation-queue'
            );
          }
        } finally {
          if (transition(attempt, IDLE)) scheduleDrain();
        }
      } finally {
        answered(attempt);
      }
    }
    // Any other live operation is ordered behind the claimed head.
    resolveLiveOperationsAsQueued(true);
  }

  /** preparing → settling → idle, keeping a head its admission cannot judge yet. */
  async function deferAdmission(
    claimed: ClaimedMutation,
    attempt: QueueAttemptContext
  ): Promise<void> {
    try {
      if (!transition(attempt, SETTLING)) return;
      await host.deferOptimisticWrite(
        claimed.transactionId,
        claimOf(attempt),
        Date.now() + DEFERRED_ADMISSION_RETRY_MS,
        'Admission deferred'
      );
    } catch {
      // The lease expires and the head is claimed again; nothing is lost.
    } finally {
      if (transition(attempt, IDLE)) {
        resolveLiveOperationsAsQueued();
        scheduleDrain(DEFERRED_ADMISSION_RETRY_MS);
      }
    }
  }

  /**
   * preparing → settling → idle for a head whose recovery state kept failing.
   * Its live caller was released as queued by the first deferral.
   */
  async function failPreparation(
    claimed: ClaimedMutation,
    attempt: QueueAttemptContext,
    attemptTelemetry: MutationAttemptTelemetry
  ): Promise<void> {
    queuePreparation = undefined;
    try {
      if (!transition(attempt, SETTLING)) return;
      const operation = makeOperation(
        'mutation',
        createRequest(
          replayDocument(claimed.query, claimed.operationName),
          claimed.variables
        ),
        { url: '', requestPolicy: 'network-only' }
      );
      const failure = new CombinedError({
        graphQLErrors: [
          {
            message: 'Unable to prepare the saved mutation for replay',
            extensions: { code: 'LOCAL_RECOVERY_FAILED' },
          },
        ],
      });
      const result: OperationResult = {
        operation,
        data: undefined,
        error: failure,
        stale: false,
        hasNext: false,
      };
      await recordAttemptResult(attempt, result, false);
      // A storage reset during the recovery hook or rollback retires this
      // attempt; a replacement head may reuse its transaction id and lease.
      if (!isCurrent(attempt)) return;
      await host.rollbackOptimisticWrite(
        claimed.transactionId,
        claimOf(attempt),
        failure.message,
        'LOCAL_RECOVERY_FAILED'
      );
      if (!isCurrent(attempt)) return;
      attemptTelemetry.finish('recovery-failed', {
        failure: 'local',
        errorCode: 'LOCAL_RECOVERY_FAILED',
      });
      deferredUntil = undefined;
    } finally {
      if (transition(attempt, IDLE)) {
        resolveLiveOperationsAsQueued();
        scheduleDrain();
      }
    }
  }

  async function drainQueue(): Promise<void> {
    // A retired host stays disabled for good, and a paused one wakes the queue:
    // stop polling instead of failing every 30 seconds.
    if (host.disabled) {
      telemetry.skipped('host-disabled');
      resolveLiveOperationsAsQueued();
      return;
    }
    if (isActive(head)) {
      // The current head will wake the pump after settlement. Callers that
      // need a server result can stay attached while the runner advances.
      resolveLiveOperationsAsQueued(true);
      return;
    }
    if (drainRunning) return;
    drainRunning = true;
    drainRequested = false;
    try {
      // Restore can invalidate the generation while the host initializes.
      // Finish that handshake before tagging a claim or starting its lease.
      await host.currentRevision();
      if (options.prepareMutationQueue) await prepareQueueRecovery();
      if (await settleAgain()) return;
      const now = Date.now();
      // A wakeup probes immediately, but must retain a future retry
      // deadline if the durable head is not eligible yet. Consume expired
      // hints so a head leased by another runner cannot cause a busy loop.
      if (deferredUntil !== undefined && deferredUntil <= now) {
        deferredUntil = undefined;
      }
      const epoch: ClaimEpoch = {
        storageGeneration,
        leaseOwner: owner.claimOwner(),
      };
      const claimBeforeProbe = latestClaim;
      const enqueueBeforeProbe = enqueueVersion;
      const probeChanged = () =>
        deferredUntil === undefined &&
        (latestClaim !== claimBeforeProbe ||
          enqueueVersion !== enqueueBeforeProbe ||
          drainRequested);
      const canInspectHead = () =>
        !disposed &&
        isCurrent(epoch) &&
        deferredUntil === undefined &&
        !isActive(head) &&
        !probeChanged();
      const claimHead = (at: number) =>
        host.claimNextMutation(epoch.leaseOwner, at, at + QUEUE_LEASE_MS);
      let claimed: ClaimedMutation | undefined;
      let leaseStatus: HeadLeaseStatus = 'blocked';
      try {
        claimed = await claimHead(now);
        if (!claimed && canInspectHead()) {
          const foregroundWaiting = Array.from(liveQueuedOps.values()).some(
            ({ operation }) => optimisticContextOf(operation)?.waitForQueue
          );
          if (foregroundWaiting) {
            leaseStatus = await watchHeadLease(epoch, true);
            // Another page may have released the lease after our first probe.
            if (leaseStatus === 'unleased' && canInspectHead())
              claimed = await claimHead(Date.now());
          } else {
            fireAndForget(
              watchHeadLease(epoch, false),
              'graphql-cache-mutation-queue'
            );
          }
        }
      } catch (error) {
        if (!isCurrent(epoch)) return;
        if (!probeChanged()) throw error;
        scheduleDrain();
        return;
      }
      if (!claimed) {
        // Enqueue can take the head while the pump is waiting for its probe.
        // An empty probe then says nothing about the live caller's progress.
        if (!isCurrent(epoch)) return;
        if (isActive(head)) {
          resolveLiveOperationsAsQueued(true);
          return;
        }
        if (probeChanged()) {
          scheduleDrain();
          return;
        }
        resolveLiveOperationsAsQueued(leaseStatus === 'recovering');
        // A retry keeps its deadline, but a longer one must not prevent
        // regular polling after a wakeup.
        scheduleDrain(
          deferredUntil === undefined
            ? EMPTY_QUEUE_POLL_MS
            : Math.min(
                EMPTY_QUEUE_POLL_MS,
                Math.max(0, deferredUntil - Date.now())
              )
        );
        return;
      }

      await routeClaimedMutation(claimed, epoch);
    } catch {
      telemetry.skipped('claim-failed');
      // Enqueue already succeeded, so callers must observe these as
      // queued even if the runner cannot currently inspect the head.
      resolveLiveOperationsAsQueued();
      scheduleDrain(EMPTY_QUEUE_POLL_MS);
    } finally {
      drainRunning = false;
      if (drainRequested) scheduleDrain();
    }
  }

  /**
   * A page that reloads takes the engine with it, and what another page was
   * settling goes unacknowledged. Settles that answer again while its claim
   * still holds the head, so the queue doesn't wait out the lease and nothing
   * is sent twice. Says whether it did.
   */
  async function settleAgain(): Promise<boolean> {
    const again = unsettled;
    if (!again || Date.now() < again.retryAt) return false;
    const held = await inspectHeadClaim();
    if (unsettled !== again || isActive(head)) return false;
    unsettled = undefined;
    const { attempt } = again;
    const { mutation } = attempt;
    if (
      !mutation ||
      held?.transactionId !== attempt.transactionId ||
      held.itemId !== mutation.uuid ||
      held.lease.owner !== attempt.leaseOwner ||
      held.lease.generation !== attempt.leaseGeneration
    )
      return false;
    if (
      !transition(attempt, (unacknowledged) => ({
        kind: 'settling',
        confirmed: confirmedOf(unacknowledged),
      }))
    )
      return false;
    // What the repeat revalidates joins its own attempt, not the one whose
    // acknowledgement was lost.
    const repeat = telemetry.attempt(mutation, attempt.telemetry);
    await repeat.run(() =>
      writeThrough({
        ...again.result,
        operation: withQueueAttempt(
          again.result.operation,
          { ...attempt, telemetry: repeat },
          repeat.traceContext()
        ),
      })
    );
    resolveLiveOperationsAsQueued();
    return true;
  }

  /**
   * A page that reloads or closes mid-attempt leaves its claim on the head
   * until the lease runs out, and every later mutation waits behind it. Inspect
   * the head before replying to a foreground caller or once per background poll.
   */
  async function watchHeadLease(
    epoch: StorageEpoch,
    foregroundWaiting: boolean
  ): Promise<HeadLeaseStatus> {
    const now = Date.now();
    if (
      !foregroundWaiting &&
      headInspectedAt !== undefined &&
      now - headInspectedAt < EMPTY_QUEUE_POLL_MS
    )
      return 'blocked';
    headInspectedAt = now;
    try {
      return await boundedMutationLifecycle(async () => {
        const queued = await host.inspectMutations?.();
        const first = queued?.[0];
        if (!first || disposed || !isCurrent(epoch)) return 'blocked';
        const claim = activeClaimOf(first);
        if (!claim) return 'unleased';
        const holder = claim.lease.owner;
        if (recoveringOwners.has(holder)) return 'recovering';
        const departed =
          foregroundWaiting && (await owner.hasDeparted?.(holder));
        if (disposed || !isCurrent(epoch)) return 'blocked';
        fireAndForget(watchOwner(holder), 'graphql-cache-mutation-queue');
        return departed || recoveringOwners.has(holder)
          ? 'recovering'
          : 'blocked';
      });
    } catch {
      // The next drain that finds the head held looks again.
      return 'blocked';
    }
  }

  /**
   * Waits for the page behind `holder` to go, then releases the claim it holds
   * on the head by then. An owner whose liveness is unknown keeps its lease.
   */
  async function watchOwner(holder: string): Promise<void> {
    if (watchedOwners.has(holder)) return;
    const departure = owner.departed(holder);
    if (!departure) return;
    watchedOwners.add(holder);
    const epoch = { storageGeneration };
    let next: string | undefined;
    try {
      await departure;
      if (disposed || !isCurrent(epoch)) return;
      recoveringOwners.add(holder);
      await wait(LEASE_RELEASE_GRACE_MS);
      if (disposed || !isCurrent(epoch)) return;
      next = await releaseHeadOf(holder, epoch);
    } catch {
      // Liveness is unknown after all, or the queue could not be read: the
      // lease runs out as before, and the next poll looks again.
      if (isCurrent(epoch) && !isActive(head)) resolveLiveOperationsAsQueued();
      return;
    } finally {
      watchedOwners.delete(holder);
      recoveringOwners.delete(holder);
    }
    if (next) {
      if (liveQueuedOps.size > 0) wakeDrain();
      await watchOwner(next);
    }
  }

  /**
   * Releases the head's claim if `departed` holds it. Returns the owner of a
   * claim that holds the head instead, to watch next.
   */
  async function releaseHeadOf(
    departed: string,
    epoch: StorageEpoch
  ): Promise<string | undefined> {
    const claimedHead = await inspectHeadClaim();
    if (disposed || !isCurrent(epoch)) return undefined;
    if (!claimedHead) {
      wakeDrain();
      return undefined;
    }
    if (claimedHead.lease.owner !== departed) return claimedHead.lease.owner;
    let after: HeadClaim | undefined;
    const outcome = await telemetry.releaseLease(
      {
        transactionId: claimedHead.transactionId,
        itemId: claimedHead.itemId,
        expiresAtMs: claimedHead.lease.expiresAtMs,
      },
      async () => {
        const released = await releaseLease(claimedHead);
        after = released.after;
        return released.outcome;
      }
    );
    if (!isCurrent(epoch)) return undefined;
    if (outcome === 'failed') {
      if (!isActive(head)) resolveLiveOperationsAsQueued();
      return undefined;
    }
    if (outcome === 'released' || !after) {
      wakeDrain();
      return undefined;
    }
    return after.lease.owner === departed ? undefined : after.lease.owner;
  }

  /** The head's claim, unless it has none or it has run out. */
  async function inspectHeadClaim(): Promise<HeadClaim | undefined> {
    const queued = await host.inspectMutations?.();
    return activeClaimOf(queued?.[0]);
  }

  /**
   * Releases `head` with its own owner and generation. A refusal says the
   * claim was settled, claimed again or released by another page, unless
   * the head still carries the same claim: then the release failed.
   */
  async function releaseLease(
    head: HeadClaim
  ): Promise<{ outcome: LeaseReleaseOutcome; after?: HeadClaim }> {
    try {
      await host.deferOptimisticWrite(
        head.transactionId,
        { owner: head.lease.owner, generation: head.lease.generation },
        Date.now(),
        'Lease owner left'
      );
      return { outcome: 'released' };
    } catch {
      let after: HeadClaim | undefined;
      try {
        after = await inspectHeadClaim();
      } catch {
        return { outcome: 'failed' };
      }
      if (after && sameClaim(after, head)) return { outcome: 'failed' };
      return { outcome: 'moved', after };
    }
  }

  async function prepareQueueRecovery(): Promise<void> {
    try {
      queuePreparation ??= (async () => {
        const prepared = await boundedMutationLifecycle(() =>
          options.prepareMutationQueue!()
        );
        if (prepared === false) queuePreparation = undefined;
      })();
      await queuePreparation;
    } catch (error) {
      queuePreparation = undefined;
      telemetry.skipped(recoverySkipReason(error));
    }
  }

  async function recordAttemptResult(
    attempt: QueueAttemptContext,
    result: OperationResult,
    retry: boolean
  ): Promise<void> {
    if (!attempt.mutation || !options.onMutationAttemptResult) return;
    if (attempt.again) return;
    try {
      await boundedMutationLifecycle(() =>
        options.onMutationAttemptResult!(attempt.mutation!, result, retry)
      );
    } catch (error) {
      try {
        options.onCacheError?.(error, result.operation);
      } catch {
        /* Diagnostics cannot retain a failed queue head. */
      }
    }
  }

  async function admit(
    op: Operation,
    enqueue: EnqueueOptimisticMutationResult,
    epoch: ClaimEpoch,
    pending?: PendingMutationEnqueue
  ): Promise<OperationResult | undefined> {
    if (!pending)
      notifyOptimisticMutationEnqueued(
        op,
        enqueue.transactionId,
        enqueue.emailTrashRestore
      );
    if (!isCurrent(epoch))
      return queuedMutationResult(op, enqueue.transactionId);
    if (enqueue.upsertKind.kind === 'replaced-pending') {
      const removedId = enqueue.upsertKind.removedTransactionId;
      if (
        activeAttempt?.transactionId === removedId ||
        confirmedOf(head)?.transactionId === removedId
      ) {
        activeAttempt = undefined;
        head = IDLE;
        deferredUntil = undefined;
      }
      resolveLiveOperationAsQueued(removedId);
    }
    if (pending?.state() === 'claimed') return await pending.routed;
    const abandoned = pending?.state() === 'retired';
    pending?.release();
    if (pending && !abandoned)
      notifyOptimisticMutationEnqueued(
        op,
        enqueue.transactionId,
        enqueue.emailTrashRestore
      );
    // Enqueue IDs are monotonic and immutable. A delayed acknowledgement must
    // not replace the live observer for a head already claimed by the pump.
    const initialClaim = enqueue.initialClaim;
    const claim =
      initialClaim.kind === 'claimed' && isNewClaim(initialClaim.mutation)
        ? initialClaim.mutation
        : undefined;
    if (disposed || abandoned) {
      if (claim) {
        try {
          await host.deferOptimisticWrite(
            claim.transactionId,
            { owner: epoch.leaseOwner, generation: claim.leaseGeneration },
            Date.now(),
            disposed
              ? 'Queue runner disposed'
              : 'Mutation caller left before admission'
          );
        } catch (error) {
          options.onCacheError?.(error, op);
        }
      }
      scheduleDrain();
      return queuedMutationResult(op, enqueue.transactionId);
    }
    if (
      !claim &&
      latestClaim !== undefined &&
      BigInt(enqueue.transactionId) <= BigInt(latestClaim.transactionId)
    ) {
      return queuedMutationResult(op, enqueue.transactionId);
    }
    enqueueVersion += 1;
    const routed = new Promise<OperationResult | undefined>((resolve) => {
      liveQueuedOps.set(enqueue.transactionId, {
        operation: op,
        resolveRoute: resolve,
      });
    });
    try {
      if (claim) {
        await routeClaimedMutation(claim, epoch);
      } else if (initialClaim.kind === 'failed') {
        options.onCacheError?.(new Error(initialClaim.error), op);
        resolveLiveOperationsAsQueued();
        scheduleDrain(EMPTY_QUEUE_POLL_MS);
      } else {
        resolveLiveOperationsAsQueued(true);
        scheduleDrain();
      }
    } catch (error) {
      // Enqueue already succeeded. Preserve durable-runner ownership even
      // if routing or claim rollback fails unexpectedly.
      options.onCacheError?.(error, op);
      resolveLiveOperationsAsQueued();
      scheduleDrain(EMPTY_QUEUE_POLL_MS);
    }
    return await routed;
  }

  async function settle(
    networkResult: OperationResult,
    attempt: QueueAttemptContext
  ): Promise<OperationResult> {
    try {
      return await settleAttempt(networkResult, attempt);
    } finally {
      answered(attempt);
    }
  }

  async function settleAttempt(
    networkResult: OperationResult,
    attempt: QueueAttemptContext
  ): Promise<OperationResult> {
    let result = networkResult;
    const op = result.operation;
    const detachedResult = () =>
      withOptimisticMutationDisposition(result, {
        kind:
          result.data != null && !result.error
            ? 'committed'
            : 'permanently-failed',
        transactionId: attempt.transactionId,
      });
    const attemptTelemetry =
      attempt.telemetry ?? NOOP_MUTATION_ATTEMPT_TELEMETRY;
    if (!transition(attempt, receiveResult)) {
      attemptTelemetry.finish('detached');
      return detachedResult();
    }
    const claim = claimOf(attempt);
    let retryAt: number | undefined;
    let settled = false;
    // A policy counts what it is asked about, and the report of a result may
    // too: an answer settled again is neither asked about nor reported again.
    let policyRetries = attempt.again?.retry ?? false;
    let replacementTransactionId: string | undefined;
    let disposition:
      | 'committed'
      | 'queued'
      | 'superseded'
      | 'permanently-failed' = 'queued';
    let outcome: MutationAttemptOutcome = 'detached';
    let details: MutationAttemptDetails = {};
    // The server's answer, when only its commit to the device is in doubt.
    let confirmedData: unknown;
    let cacheEffectsApplied: boolean | undefined;
    const response = result.error?.response ?? attempt.response;
    try {
      const httpServerFailure = (response?.status ?? 0) >= 500;
      // A valid GraphQL payload can arrive over HTTP 5xx without an
      // urql error. Never commit it or bypass the retry policy.
      if (httpServerFailure && !result.error) {
        result = {
          ...result,
          data: undefined,
          error: new CombinedError({
            networkError: new Error(`HTTP ${response.status}`),
            response,
          }),
        };
      }
      // The write committed and only its returned rows failed: settle it, and
      // read the lists again below, rather than retry or roll back a write
      // the server kept. A server failure keeps its retry. A kept response
      // had its errors cleared already.
      const rowsMissing =
        attempt.rowsMissing === true ||
        (!httpServerFailure &&
          result.data != null &&
          onlyEffectErrors(result.error));
      if (rowsMissing) result = { ...result, error: undefined };
      if (result.error || result.data == null) {
        details = failureDetails(result.error, response);
        if (!attempt.again && result.error && options.shouldRetryMutation) {
          try {
            policyRetries = await options.shouldRetryMutation(
              result.error,
              attempt.mutation
            );
          } catch (error) {
            options.onCacheError?.(error, op);
          }
        }
        if (!isCurrent(attempt)) return detachedResult();
        let retry = policyRetries;
        // urql represents HTTP 5xx as networkError too. Count actual
        // server responses, never connection failures or timeouts.
        const serverFailure =
          httpServerFailure || (result.error?.graphQLErrors.length ?? 0) > 0;
        const exhausted =
          retry &&
          serverFailure &&
          attempt.serverFailureCount + 1 >= MAX_MUTATION_SERVER_FAILURES;
        if (exhausted) {
          retry = false;
          result = {
            ...result,
            error: new CombinedError({
              graphQLErrors: [
                {
                  message: `Mutation stopped after ${MAX_MUTATION_SERVER_FAILURES} server failures: ${result.error?.message}`,
                  extensions: { code: 'MUTATION_RETRY_EXHAUSTED' },
                },
              ],
              response: result.error?.response,
            }),
          };
        }
        await recordAttemptResult(attempt, result, retry);
        if (!isCurrent(attempt)) return detachedResult();
        if (retry) {
          details.retryDelayMs = retryDelayMs(attempt.attemptCount);
          retryAt = Date.now() + details.retryDelayMs;
          const deferred = await host.deferOptimisticWrite(
            attempt.transactionId,
            claim,
            retryAt,
            result.error?.message ?? 'mutation returned no data',
            serverFailure
          );
          if (!isCurrent(attempt)) return detachedResult();
          settled = true;
          if (deferred.kind === 'discarded-superseded') {
            retryAt = undefined;
            replacementTransactionId = deferred.replacementTransactionId;
            disposition = 'superseded';
            outcome = 'superseded';
          } else {
            disposition = 'queued';
            outcome = 'retry-scheduled';
          }
        } else {
          const rolledBack = await host.rollbackOptimisticWrite(
            attempt.transactionId,
            claim,
            result.error?.message ?? 'mutation returned no data',
            mutationErrorCode(result.error)
          );
          if (!isCurrent(attempt)) return detachedResult();
          settled = true;
          if (rolledBack.kind === 'discarded-superseded') {
            replacementTransactionId = rolledBack.replacementTransactionId;
            disposition = 'superseded';
            outcome = 'superseded';
          } else {
            disposition = 'permanently-failed';
            outcome = exhausted ? 'retry-exhausted' : 'rolled-back';
            fireAndForget(
              deps.revalidate(rolledBack.revalidations ?? [], op),
              'graphql-cache-mutation-queue'
            );
          }
        }
      } else {
        const confirmed: ConfirmedMutation = {
          transactionId: attempt.transactionId,
          result,
          rowsMissing,
        };
        if (!transition(attempt, confirm(confirmed))) return detachedResult();
        await recordAttemptResult(attempt, result, false);
        if (!isCurrent(attempt)) return detachedResult();
        const snapshotGeneration =
          typeof op.context.cacheSessionGeneration === 'string'
            ? op.context.cacheSessionGeneration
            : UNKNOWN_CACHE_GENERATION;
        const commitStartedAt = Date.now();
        let committed: CommitOptimisticWriteResult;
        try {
          committed = await host.commitOptimisticWrite(
            attempt.transactionId,
            claim,
            {
              ...deps.cacheDocument(op),
              data: result.data,
              generation: snapshotGeneration,
            }
          );
        } catch (error) {
          // A commit that failed after a long wait still says how long.
          details = { ...details, commitMs: Date.now() - commitStartedAt };
          throw error;
        }
        const commitTiming = {
          commitMs: Date.now() - commitStartedAt,
          commitEngine: committed.engine,
        };
        details = { ...details, ...commitTiming };
        if (!transition(attempt, forgetConfirmed)) return detachedResult();
        settled = true;
        const cacheErrors = [...(committed.identityErrors ?? [])];
        if (committed.unwritableResponse !== undefined)
          cacheErrors.push(committed.unwritableResponse);
        // The response's effects apply only when its content was written, under
        // the cache session it was read in.
        const applies =
          committed.unwritableResponse === undefined &&
          cacheSessionGeneration.isCurrent(snapshotGeneration);
        for (const error of cacheErrors) {
          try {
            options.onCacheError?.(new Error(error), op);
          } catch {
            // A diagnostic callback cannot undo confirmed settlement.
          }
        }
        if (committed.kind === 'failed') {
          const error = new LocalCommitFailedError(
            committed.error,
            result.data
          );
          try {
            options.onCacheError?.(error, op);
          } catch {
            // A diagnostic callback cannot undo confirmed settlement.
          }
          result = {
            ...result,
            data: undefined,
            error: new CombinedError({ networkError: error }),
          };
          replacementTransactionId = committed.replacementTransactionId;
          disposition = replacementTransactionId
            ? 'superseded'
            : 'permanently-failed';
          outcome = replacementTransactionId ? 'superseded' : 'rolled-back';
          details = {
            ...commitTiming,
            failure: 'local',
            errorCode: LOCAL_COMMIT_FAILED,
          };
          if (!replacementTransactionId) {
            fireAndForget(
              deps.revalidate(committed.revalidations ?? [], op),
              'graphql-cache-mutation-queue'
            );
          }
        } else if (committed.kind === 'committed-superseded') {
          replacementTransactionId = committed.replacementTransactionId;
          disposition = 'superseded';
          outcome = 'superseded';
          if (applies) await deps.deleteReportedRecords(result);
          else
            await deps.revalidate(
              committed.revalidations ?? [],
              op,
              committed.affectedOps ?? [],
              true
            );
        } else {
          disposition = 'committed';
          cacheEffectsApplied = applies;
          outcome = 'committed';
          if (!applies) {
            await deps.revalidate(
              committed.revalidations ?? [],
              op,
              committed.affectedOps ?? [],
              true
            );
          } else {
            const deleted = await deps.deleteReportedRecords(result);
            if (!isCurrent(attempt)) return detachedResult();
            const replay = deps.replayExplicitEffects(op, result.data, () =>
              isCurrent(attempt)
            );
            if (replay) await replay;
            // The saved reads cover only the lists the cache cannot keep.
            // A write that committed without its rows leaves the others
            // stale, and after a replay no caller is left to read them.
            if (rowsMissing) details = { ...details, rowsMissing: true };
            if (isCurrent(attempt))
              await deps.revalidate(
                committed.revalidations ?? [],
                op,
                deleted.attempted || replay ? undefined : committed.affectedOps,
                rowsMissing
              );
          }
        }
      }
    } catch (error) {
      try {
        options.onCacheError?.(error, op);
      } catch {
        // Reporting cannot discard the retained response or stop retries.
      }
      if (!settled && isCurrent(attempt)) {
        // A lost acknowledgement may hide a completed transaction.
        // Preserve optimism and let the durable claim decide.
        const unacknowledged = (attempt.again?.unacknowledged ?? 0) + 1;
        const delayMs = retryDelayMs(attempt.attemptCount + unacknowledged - 1);
        retryAt = Date.now() + delayMs;
        unsettled = {
          attempt: {
            ...attempt,
            again: { unacknowledged, retry: policyRetries },
          },
          result: networkResult,
          retryAt,
        };
        disposition = 'queued';
        outcome = 'ack-lost';
        if (
          !result.error &&
          cacheSessionGeneration.isCurrent(
            typeof op.context.cacheSessionGeneration === 'string'
              ? op.context.cacheSessionGeneration
              : UNKNOWN_CACHE_GENERATION
          )
        )
          confirmedData = result.data;
        details = {
          ...details,
          retryDelayMs: delayMs,
          // A retired host refused it: no engine of this page can write it.
          ...(error instanceof CacheSettlementUnwrittenError
            ? { errorCode: 'LOCAL_SETTLEMENT_UNWRITTEN' }
            : {}),
        };
      }
    } finally {
      if (transition(attempt, release)) {
        liveQueuedOps.delete(attempt.transactionId);
        deferredUntil = retryAt;
        if (retryAt !== undefined) resolveLiveOperationsAsQueued();
        scheduleDrain(
          retryAt === undefined ? 0 : Math.max(0, retryAt - Date.now())
        );
      }
      attemptTelemetry.finish(outcome, details);
    }
    return withOptimisticMutationDisposition(
      result,
      disposition === 'superseded'
        ? {
            kind: 'superseded',
            transactionId: attempt.transactionId,
            replacementTransactionId:
              replacementTransactionId ?? attempt.transactionId,
          }
        : {
            kind: disposition,
            transactionId: attempt.transactionId,
            ...(confirmedData != null && { confirmed: confirmedData }),
            ...(disposition === 'committed' ? { cacheEffectsApplied } : {}),
          }
    );
  }

  function resetStorage(): void {
    storageGeneration += 1;
    retirePendingEnqueues(new Error('cache storage changed during enqueue'));
    recoveringOwners.clear();
    admissionFailures.clear();
    activeAttempt = undefined;
    latestClaim = undefined;
    head = IDLE;
    deferredUntil = undefined;
    unsettled = undefined;
    telemetry.storageReset();
    resolveLiveOperationsAsQueued();
  }

  return {
    epoch: () => ({ storageGeneration, leaseOwner: owner.claimOwner() }),
    isCurrent,
    trackEnqueue,
    admit,
    settle,
    start: () => {
      telemetry.loaded(async () => host.inspectMutations?.());
      scheduleDrain();
    },
    wake: wakeDrain,
    resetStorage,
    abandon: (operationKey) => {
      for (const [id, pending] of pendingEnqueues) {
        if (pending.live.operation.key !== operationKey) continue;
        pendingEnqueues.delete(id);
        pending.retire();
      }
      for (const [transactionId, live] of liveQueuedOps) {
        if (live.operation.key !== operationKey) continue;
        liveQueuedOps.delete(transactionId);
        live.resolveRoute(undefined);
      }
      for (const [attempt, key] of unanswered)
        if (key === operationKey) answered(attempt);
    },
    dispose: () => {
      disposed = true;
      retirePendingEnqueues(new Error('Queue runner disposed'));
      clearTimeout(drainTimer);
      resolveLiveOperationsAsQueued();
      letOwnerGo();
    },
  };
}
