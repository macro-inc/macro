import { perfMark } from '@app/observability/perf-marks';
import { StaleCacheAuthorityError } from '../authority';
import { UNKNOWN_CACHE_GENERATION } from '../generation-mirror';
import { cacheSessionGeneration } from '../session-generation';
import { externalWriteVersion, predatesExternalWrite } from './external-writes';
/**
 * urql exchange backed by the normalized wasm cache (via a `CacheHost`).
 *
 * Differences from `@urql/exchange-graphcache`:
 * - cache reads are **async** (the cache is disk-backed, possibly in another
 *   worker/process). Cache-first misses enter the network queue after reading;
 *   cache-and-network queries start the network without waiting for storage;
 * - invalidation is push-based: the host emits "these operation keys must
 *   re-execute" (local sibling writes, other tabs/webviews, external
 *   invalidations) and the exchange re-executes them as `cache-first`.
 *
 * Request policies:
 * - `cache-first` (default): hit → emit; miss → network.
 * - `cache-and-network`: read and fetch concurrently; a cache hit may emit with
 *   `stale: true` only before newer results supersede that read. (`toPromise()`
 *   ignores stale results, so imperative callers keep network-fresh semantics.)
 * - `network-only`: skip read; response still written to cache.
 * - Foreground network query results publish before persistence. Their private
 *   metadata carries a revision acknowledgement for local reconciliation; writes
 *   remain ordered, and acknowledgements never replay the response payload.
 * - `cache-only`: hit → emit; miss → emit `data: undefined`, no network.
 *
 * Mutations:
 * - With an optimistic response (see `executeOptimisticMutation`): the
 *   mutation and layer are durably queued before the ordered runner
 *   (`mutation-queue-runner.ts`) forwards it. Retryable failures retain optimism for background replay, but the tenth
 *   server failure permanently rolls back; transport failures are not counted.
 *   Other permanent failures roll back immediately. A caller blocked behind the queue
 *   head receives a synthetic `queued` disposition instead of waiting.
 * - Without one: forwarded normally; successful responses are normalized
 *   through the standard write path so dependent cached queries update.
 *   The caller receives the result once those writes finish.
 * - A mutation whose context names a trace (`TRACE_PARENT_CONTEXT_KEY`) is
 *   enqueued, attempted and sent in that trace. Without optimism, its cache
 *   writes are that trace's `graphql.mutation.cache_effects` phase.
 *
 * Cache failures normally degrade to the network. An admitted optimistic
 * enqueue with an unknown durable outcome emits an error instead, because
 * forwarding could duplicate a side effect already in the persistent queue.
 */

import { fireAndForget } from '@core/util/fireAndForget';
import {
  type Span,
  Telemetry,
  type TraceContext,
} from '@macro-inc/observability';
import {
  type Client,
  CombinedError,
  createRequest,
  type Exchange,
  makeOperation,
  type Operation,
  type OperationResult,
  stringifyDocument,
} from '@urql/core';
import {
  type DocumentNode,
  Kind,
  type OperationDefinitionNode,
  visit,
} from 'graphql';
import { batch } from 'solid-js';
import {
  empty,
  filter,
  fromPromise,
  fromValue,
  makeSubject,
  map,
  merge,
  mergeMap,
  onEnd,
  pipe,
  type Source,
  share,
  tap,
} from 'wonka';
import { supportsStoreReconciliation } from '../../urql-solid/reactive-selection';
import {
  firstRequestIn,
  mutationTraceParentOf,
  TRACE_PARENT_CONTEXT_KEY,
} from '../../urql-solid/trace-parent-exchange';
import { CacheWriteSupersededError } from '../host/errors';
import { isCacheNavigationCancellation } from '../host/navigation-error';
import type { CacheHost } from '../host/types';
import {
  ADMITTED_ENQUEUE_UNCERTAIN_ERROR_CODE,
  type CacheReadPriority,
  type CacheRevision,
  type ChannelCommitArgs,
  type ChannelCommitOutcome,
  type ClaimedMutation,
  type EnqueueOptimisticMutationResult,
  isAdmittedEnqueueUncertainError,
  isCacheOutageError,
  isEngineAbsentError,
  isOwnerLockUnavailableError,
  isWriteNotAdmittedError,
  type QueryRevalidationWire,
  type ReadResult,
} from '../protocol';
import { classifyCacheError } from '../telemetry';
import {
  type NormalizedCacheResultMetadata,
  normalizedCacheResultMetadata,
  withResultMetadata,
} from './cache-result-metadata';
import { createDeferredQueryRereads } from './deferred-query-rereads';
import {
  createDocumentQueryReader,
  QueryReadInvalidatedError,
} from './document-query-reader';
import { serverCommitted } from './effect-errors';
import {
  compileEntityResolvers,
  type EntityResolverConfig,
} from './entity-resolvers';
import {
  isQueryObject,
  LiveQuery,
  withKeptLiveQueryData,
  withLiveQueryData,
} from './live-query';
import { createMutationQueueOwner } from './mutation-queue-owner';
import {
  type ClaimEpoch,
  createMutationQueueRunner,
  type PendingMutationEnqueue,
  QUEUE_LEASE_MS,
  QUEUE_REQUEST_TIMEOUT_MS,
  queueAttemptOf,
  replayDocument,
  withQueueRequestTimeout,
} from './mutation-queue-runner';
import {
  type MutationQueueTelemetry,
  NOOP_MUTATION_QUEUE_TELEMETRY,
} from './mutation-queue-telemetry';
import type {
  OptimisticMutationContext,
  QueryRevalidation,
} from './optimistic';
import {
  isOnlyQueued,
  MutationNotQueuedError,
  normalizedEntityKey,
  notifyOptimisticMutationEnqueued,
  optimisticContextOf,
  withOptimisticMutationDisposition,
} from './optimistic';
import { queryShape } from './query-shape';
import { runSubscriptionCacheEffects } from './subscription-cache-trace';

/** Server writes acknowledged since this query left for the network. */
const QUERY_MUTATION_VERSION_CONTEXT_KEY =
  'normalizedCacheQueryMutationVersion';
/** When this query last left for the network, in epoch milliseconds. */
const QUERY_FORWARDED_AT_CONTEXT_KEY = 'normalizedCacheQueryForwardedAt';
/** Marks dependency-pushed reads as latency-sensitive worker work. */
const AFFECTED_READ_CONTEXT_KEY = 'normalizedCacheAffectedRead';
/** Collects the registered operations a link repair's write changed. */
const LINK_REPAIR_AFFECTED_OPS_CONTEXT_KEY =
  'normalizedCacheLinkRepairAffectedOps';

// Below every hashed operation key, so a link repair shares none of them.
let lastLinkRepairKey = -(2 ** 40);

/**
 * A link repair gets its own operation key, because the mutation queue waits for
 * it. urql drops a query whose key has a dispatch outstanding, and an affected
 * reread this exchange fences never reports back, so on a shared key the repair
 * was never sent and held the whole queue until its timeout. Other revalidations
 * aren't waited on, and share the mounted reader's key and scope.
 */
function revalidationQuery(
  client: Client,
  document: DocumentNode,
  variables: Record<string, unknown>,
  linkRepairAffectedOps: Set<string> | undefined,
  parent: TraceContext | undefined
) {
  // The read joins the write's trace (or a replay's attempt) when it has one.
  const traced = parent
    ? { [TRACE_PARENT_CONTEXT_KEY]: firstRequestIn(parent) }
    : {};
  if (!linkRepairAffectedOps) {
    return client.query(document, variables, {
      requestPolicy: 'network-only',
      ...traced,
    });
  }
  lastLinkRepairKey -= 1;
  return client.executeRequestOperation(
    client.createRequestOperation(
      'query',
      { ...createRequest(document, variables), key: lastLinkRepairKey },
      {
        requestPolicy: 'network-only',
        [LINK_REPAIR_AFFECTED_OPS_CONTEXT_KEY]: linkRepairAffectedOps,
        ...traced,
      }
    )
  );
}
/** Prevents a replacement-registration cache read from forwarding the API again. */
const REPLACEMENT_REGISTRATION_ONLY_CONTEXT_KEY =
  'normalizedCacheReplacementRegistrationOnly';
/** Marks a query as network-to-cache hydration with a projected result. */

declare module '@urql/core' {
  interface OperationContext {
    /** Publish the network result without storing it in the cache. */
    persistResult?: false;
    /** Types that can change this query's membership, even in an empty response. */
    externalCacheWriteTypes?: readonly string[];
    /**
     * The query feeds app state rather than a list on screen, so its cache
     * rereads rank as ordinary reads, behind those of mounted views.
     */
    backgroundReader?: true;
    /**
     * What a network result proves about a channel, stored in the transaction
     * that stores the result. Not read from mutations: the queue replays those
     * without a context.
     */
    channelCommit?: (data: unknown) => ChannelCommitArgs | undefined;
  }
}

/** A mounted query is reread ahead of ordinary reads, unless no view shows it. */
function rereadPriority(operation: Operation): CacheReadPriority | undefined {
  return operation.context.backgroundReader ? undefined : 'user-visible';
}

export {
  type NormalizedCacheResultMetadata,
  normalizedCacheResultMetadata,
} from './cache-result-metadata';

export const HYDRATE_ONLY_CONTEXT_KEY = 'normalizedCacheHydrateOnly';
/** Retains the client-annotated document while the transport uses a stripped copy. */
const HYDRATION_DOCUMENT_CONTEXT_KEY = 'normalizedCacheHydrationDocument';

/** What storing a query's network result answered. */
type StoredQueryResult = {
  revision: CacheRevision;
  channel: ChannelCommitOutcome | undefined;
};

const queryTextCache = new WeakMap<object, string>();

function queryText(op: Operation): string {
  const doc = op.query;
  let text = queryTextCache.get(doc);
  if (text === undefined) {
    text = stringifyDocument(doc);
    queryTextCache.set(doc, text);
  }
  return text;
}

function hydrationDocument(op: Operation): DocumentNode | undefined {
  const document: unknown = op.context[HYDRATION_DOCUMENT_CONTEXT_KEY];
  return document && typeof document === 'object'
    ? (document as DocumentNode)
    : undefined;
}

function cacheQueryText(op: Operation): string {
  const document = hydrationDocument(op);
  if (!document) return queryText(op);
  let text = queryTextCache.get(document);
  if (text === undefined) {
    text = stringifyDocument(document);
    queryTextCache.set(document, text);
  }
  return text;
}

function isHydrateOnly(op: Operation): boolean {
  return op.context[HYDRATE_ONLY_CONTEXT_KEY] === true;
}

const transportDocumentCache = new WeakMap<object, DocumentNode>();

function hydrationTransportOperation(op: Operation): Operation {
  let document = transportDocumentCache.get(op.query);
  if (!document) {
    document = visit(op.query, {
      Directive(node) {
        return node.name.value === 'cacheOnly' ? null : undefined;
      },
    });
    transportDocumentCache.set(op.query, document);
  }
  return makeOperation(
    op.kind,
    { ...op, query: document },
    {
      ...op.context,
      requestPolicy: 'network-only',
      [HYDRATION_DOCUMENT_CONTEXT_KEY]: hydrationDocument(op) ?? op.query,
    }
  );
}

function operationName(op: Operation): string | undefined {
  for (const def of op.query.definitions) {
    if (def.kind === Kind.OPERATION_DEFINITION) {
      return (def as OperationDefinitionNode).name?.value;
    }
  }
  return undefined;
}

function cacheResult(
  op: Operation,
  data: unknown,
  stale: boolean,
  source: Extract<
    NormalizedCacheResultMetadata,
    { source: 'normalized-cache-hit' | 'affected-cache-reread' }
  >['source'] = 'normalized-cache-hit'
): OperationResult {
  return withResultMetadata(
    {
      operation: op,
      data,
      error: undefined,
      extensions: undefined,
      stale,
      hasNext: false,
    },
    { source }
  );
}

type CacheEffect =
  | { kind: 'write'; data: unknown }
  | { kind: 'delete'; key: string };

/** Returns the normalized key carried by the cache-deletion GraphQL type. */
function graphqlCacheDeletionKey(value: unknown): string | undefined {
  if (value === null || typeof value !== 'object') return;
  const record = value as Record<string, unknown>;
  if (
    record.__typename !== 'GraphqlCacheDeletion' ||
    typeof record.graphqlTypeName !== 'string' ||
    typeof record.entityId !== 'string'
  ) {
    return;
  }
  return normalizedEntityKey({
    __typename: record.graphqlTypeName,
    id: record.entityId,
  });
}

/** Returns whether a response subtree contains an explicit cache deletion. */
function containsCacheDeletion(data: unknown): boolean {
  if (graphqlCacheDeletionKey(data) !== undefined) return true;
  if (data === null || typeof data !== 'object') return false;
  return Array.isArray(data)
    ? data.some(containsCacheDeletion)
    : Object.values(data).some(containsCacheDeletion);
}

/**
 * Converts any GraphQL operation payload into ordered cache effects. Ordinary
 * data remains one normalized write. When an explicit cache deletion is nested
 * in an object or list, writes are narrowed to the corresponding response path
 * so surrounding writes and deletions retain their wire order. Response keys
 * and ancestor scalar context (including `__typename`) are copied verbatim,
 * which preserves aliases and inline-fragment resolution without schema or
 * operation knowledge.
 */
function operationCacheEffects(data: unknown): CacheEffect[] {
  const deletionKey = graphqlCacheDeletionKey(data);
  if (deletionKey !== undefined) {
    return [{ kind: 'delete', key: deletionKey }];
  }
  if (!containsCacheDeletion(data)) return [{ kind: 'write', data }];

  if (Array.isArray(data)) {
    return data.flatMap((value) =>
      operationCacheEffects(value).map((effect) =>
        effect.kind === 'write'
          ? {
              kind: 'write' as const,
              // Safe only for transient operation-root effect lists such as
              // `soupUpdates`/`effects`, never normalized entity link lists.
              data: [effect.data],
            }
          : effect
      )
    );
  }

  if (data === null || typeof data !== 'object') {
    return [{ kind: 'write', data }];
  }

  const entries = Object.entries(data);
  const context = entries.filter(([, value]) => !containsCacheDeletion(value));
  const effectFields = entries.filter(([, value]) =>
    containsCacheDeletion(value)
  );

  return effectFields.flatMap(([effectField, value]) =>
    operationCacheEffects(value).map((effect) => {
      if (effect.kind === 'delete') return effect;

      const wrapped: Record<string, unknown> = {};
      for (const [field, fieldValue] of entries) {
        if (field === effectField) wrapped[field] = effect.data;
        else if (context.some(([contextField]) => contextField === field)) {
          wrapped[field] = fieldValue;
        }
      }
      return { kind: 'write' as const, data: wrapped };
    })
  );
}

/**
 * Storage was replaced while an enqueue was out: the entry may be in either
 * queue, as when an admitted enqueue loses its reply.
 */
function storageChangedDuringEnqueue(cause?: unknown): Error {
  return Object.assign(
    new Error('cache storage changed during enqueue', { cause }),
    { errorCode: ADMITTED_ENQUEUE_UNCERTAIN_ERROR_CODE }
  );
}

/** A mutation's answer when it did not reach the queue, or might not have. */
function unsentEnqueueResult(op: Operation, error: Error): OperationResult {
  return {
    operation: op,
    data: undefined,
    error: new CombinedError({ networkError: error }),
    extensions: undefined,
    stale: false,
    hasNext: false,
  };
}

export interface NormalizedCacheExchangeOptions {
  /** Ends owner and generation subscriptions when a client is replaced. */
  signal?: AbortSignal;
  /** Advances after writes made outside GraphQL, fencing older network responses. */
  externalMutationVersion?: () => number;
  /**
   * Best-effort startup recovery before per-mutation admission. Resolve
   * `false` when it cannot run yet; the next drain asks again.
   */
  prepareMutationQueue?: () => Promise<boolean | void>;
  /**
   * False discards obsolete client intent without sending it to the server.
   * `'defer'` keeps the mutation queued and asks again shortly, for intent
   * that cannot be judged yet (a draft before its account is known).
   */
  beforeMutationAttempt?: (
    mutation: ClaimedMutation
  ) => Promise<boolean | 'defer'>;
  /** Persist domain recovery state for a replayed result, including when its UI is closed. */
  onMutationAttemptResult?: (
    mutation: ClaimedMutation,
    result: OperationResult,
    retry: boolean
  ) => Promise<void>;
  /** Domain-specific deletions inferred from a successful server response. */
  deletedRecordKeys?: (result: OperationResult) => string[];
  /** Return true to transfer a committed query refresh to an active reader's
   * queue, or to a later write that reads it again. Persisted descriptors
   * without an owner retain the normal network fallback. */
  delegateRevalidation?: (
    client: Client,
    query: QueryRevalidation,
    trace?: TraceContext,
    mutation?: Operation
  ) => boolean;
  /** Recover membership dependencies for imperative or durably replayed queries. */
  externalWriteTypes?: (operation: Operation) => readonly string[] | undefined;
  /** Schema-typed singular entity relations derived from field arguments. */
  entityResolvers?: EntityResolverConfig;
  /** Called when cache work fails; the operation may degrade or emit uncertainty. */
  onCacheError?: (error: unknown, op: Operation) => void;
  /**
   * Subscribes a function that asks the network again for every mounted query,
   * to call after updates pushed to this client were missed: they are in
   * neither the cache nor what the queries show.
   */
  onUpdatesMissed?: (refetch: () => void) => () => void;
  /**
   * Extracts the session identity (e.g. viewer id, `data.user.id`) from a
   * response. The extracted value is passed to the cache as an opaque tag;
   * a write tagged with a different identity than the one bound to the
   * cache wipes and rebinds it atomically (silent restart), and every
   * active operation re-executes. Schema knowledge lives here — the cache
   * layer itself is identity-agnostic.
   */
  extractIdentity?: (data: unknown) => string | undefined;
  /**
   * Decides whether a failed optimistic mutation remains queued. The caller
   * receives a `queued` disposition; `true` retains the optimistic layer for
   * a later background attempt. Defaults to `false`. `mutation` is the claimed
   * attempt, with the server failures counted before it.
   */
  shouldRetryMutation?: (
    error: CombinedError,
    mutation?: ClaimedMutation
  ) => boolean | Promise<boolean>;
  /** Spans, bounded logs, and counters for the durable mutation queue. */
  mutationQueueTelemetry?: MutationQueueTelemetry;
  /**
   * Web Locks for the queue's lease owners. The page holds a lock while it
   * lives, so a page loaded after a reload or close can tell its predecessor
   * has gone and release the claim it left on the queue head. Without them,
   * that claim holds the queue until its lease runs out.
   */
  mutationQueueLocks?: LockManager;
  /**
   * True for a subscription whose payloads no reader takes from the cache,
   * such as a signal that only tells queries to refetch. Its results are
   * delivered without a cache write: every write advances the revision, and
   * open lists and broadly registered live queries then read again.
   */
  isUncachedSubscription?: (operation: Operation) => boolean;
}

export function normalizedCacheExchange(
  host: CacheHost,
  options: NormalizedCacheExchangeOptions = {}
): Exchange {
  const entityResolvers = compileEntityResolvers(options.entityResolvers);
  return ({ forward, client }) => {
    /** Operations registered with the host, for push-driven re-execution. */
    const activeOps = new Map<number, Operation>();
    // Asked for while urql still waits for their answer, which drops the ask.
    const owedRefetches = new Map<number, Operation>();
    const documentReader = createDocumentQueryReader(host);
    // Teardown and generation changes cancel document reads in flight. The
    // read is already stale then, so the cancellation is not a cache failure.
    const reportReadError = (error: unknown, op: Operation): void => {
      if (!(error instanceof QueryReadInvalidatedError))
        options.onCacheError?.(error, op);
    };
    let cacheGeneration = 0;
    let mutationVersion = 0;
    const currentMutationVersion = () =>
      mutationVersion + (options.externalMutationVersion?.() ?? 0);
    const stopSettlements = host.onMutationSettled((settlement) => {
      // Another tab's durable queue runner can commit into this same cache.
      if (settlement.status !== 'permanently-failed') mutationVersion += 1;
    });
    const liveQueries = new Map<
      number,
      { view: LiveQuery; result: OperationResult }
    >();
    const { source: affectedResults$, next: emitAffectedResult } =
      makeSubject<OperationResult>();
    type RetainedReplacementFallback = {
      version: number;
      writeArgs: Parameters<CacheHost['writeQuery']>[0];
      outage: boolean;
      readyPending: boolean;
      recovering: boolean;
      invalidated: boolean;
      recoveryPromise?: Promise<void>;
    };
    type QueryState = {
      /** Includes background persistence for dependency/replacement ordering. */
      networkBoundQueries: number;
      networkRequestsInFlight: number;
      /** Why the network answers for the cache, until an engine serves it again. */
      replacementFallback?: 'replacement' | 'outage';
      deferredAffected: boolean;
      completedReplacementFallback: boolean;
      networkRegistrationSatisfied: boolean;
      retainedReplacementFallback?: RetainedReplacementFallback;
      networkResultVersion: number;
      cacheReadVersion: number;
      networkError?: CombinedError;
    };
    // Keep write ordering across teardown/remount, including imperative queries
    // that unsubscribe as soon as the early network result reaches toPromise().
    const queryResultTurns = new Map<number, Promise<void>>();
    const queryStates = new Map<number, QueryState>();
    const fallbackAfter = (
      error: unknown,
      state: QueryState
    ): QueryState['replacementFallback'] =>
      state.replacementFallback === 'outage' || isCacheOutageError(error)
        ? 'outage'
        : 'replacement';
    const queryState = (key: number): QueryState => {
      let state = queryStates.get(key);
      if (!state) {
        state = {
          networkBoundQueries: 0,
          networkRequestsInFlight: 0,
          deferredAffected: false,
          completedReplacementFallback: false,
          networkRegistrationSatisfied: false,
          networkResultVersion: 0,
          cacheReadVersion: 0,
        };
        queryStates.set(key, state);
      }
      return state;
    };

    // Async reads must not resurrect a torn-down operation, overwrite a newer
    // network result, or undo a subsequent optimistic/affected cache reread.
    const beginCacheRead = (key: number) => {
      const state = queryState(key);
      const version = ++state.cacheReadVersion;
      const generation = cacheGeneration;
      const isLatest = () =>
        activeOps.has(key) &&
        queryStates.get(key) === state &&
        state.cacheReadVersion === version;
      return {
        isCurrent: () => generation === cacheGeneration && isLatest(),
        isLatest,
      };
    };

    const acquireQueryResultTurn = async (key: number): Promise<() => void> => {
      const previous = queryResultTurns.get(key) ?? Promise.resolve();
      let release!: () => void;
      const current = new Promise<void>((resolve) => {
        release = resolve;
      });
      queryResultTurns.set(key, current);
      await previous;
      return () => {
        release();
        if (queryResultTurns.get(key) === current) queryResultTurns.delete(key);
      };
    };

    const invalidateOlderRetainedFallback = async (
      state: QueryState,
      version: number
    ): Promise<void> => {
      while (true) {
        const retained = state.retainedReplacementFallback;
        if (!retained || retained.version >= version) return;
        retained.invalidated = true;
        retained.readyPending = false;
        if (retained.recoveryPromise) {
          // Keep the exact in-flight candidate addressable until its cache
          // attempt settles; the newer result must write strictly after it.
          await retained.recoveryPromise;
        }
        if (state.retainedReplacementFallback === retained) {
          state.retainedReplacementFallback = undefined;
        }
      }
    };

    const reexecuteAffected = (key: number, registrationOnly = false): void => {
      const op = activeOps.get(key);
      if (!op) return;
      client.reexecuteOperation(
        makeOperation(op.kind, op, {
          ...op.context,
          requestPolicy:
            op.context.requestPolicy === 'cache-only'
              ? 'cache-only'
              : 'cache-first',
          [AFFECTED_READ_CONTEXT_KEY]: true,
          // activeOps observes every reissued operation. Explicitly clear the
          // one-shot marker so a later ordinary invalidation can reach the API.
          [REPLACEMENT_REGISTRATION_ONLY_CONTEXT_KEY]: registrationOnly,
        })
      );
    };

    const refetchAfterOutage = (key: number): void => {
      const op = activeOps.get(key);
      if (!op) return;
      client.reexecuteOperation(
        makeOperation(op.kind, op, {
          ...op.context,
          requestPolicy:
            op.context.requestPolicy === 'cache-only'
              ? 'cache-only'
              : 'network-only',
        })
      );
    };

    const recoverRetainedReplacementFallback = (key: number): void => {
      const state = queryStates.get(key);
      const retained = state?.retainedReplacementFallback;
      if (!state || !retained || retained.invalidated || !activeOps.has(key))
        return;
      retained.readyPending = true;
      if (retained.recovering || state.networkBoundQueries > 0) return;
      if (retained.outage) {
        // An outage has no bound, and another page may have served again and
        // written a newer answer since this one: ask again.
        retained.invalidated = true;
        state.retainedReplacementFallback = undefined;
        refetchAfterOutage(key);
        return;
      }
      retained.recovering = true;
      const recovery = (async () => {
        while (
          queryStates.get(key) === state &&
          state.retainedReplacementFallback === retained &&
          !retained.invalidated &&
          retained.readyPending
        ) {
          retained.readyPending = false;
          try {
            await host.writeQuery({
              ...retained.writeArgs,
              registerDependencies: true,
            });
            if (
              queryStates.get(key) !== state ||
              state.retainedReplacementFallback !== retained ||
              retained.invalidated ||
              !activeOps.has(key)
            ) {
              return;
            }
            if (
              queryStates.get(key) !== state ||
              state.retainedReplacementFallback !== retained ||
              retained.invalidated
            ) {
              return;
            }
            state.retainedReplacementFallback = undefined;
            state.replacementFallback = undefined;
            state.deferredAffected = false;
            state.completedReplacementFallback = false;
            state.networkRegistrationSatisfied = false;
            return;
          } catch (error) {
            if (
              queryStates.get(key) !== state ||
              state.retainedReplacementFallback !== retained ||
              retained.invalidated
            ) {
              return;
            }
            if (error instanceof CacheWriteSupersededError) {
              // A mutation changed its records since: ask again.
              retained.invalidated = true;
              state.retainedReplacementFallback = undefined;
              refetchAfterOutage(key);
              return;
            }
            const active = activeOps.get(key);
            if (active) options.onCacheError?.(error, active);
            // Preserve the successful payload for a later replacement-ready
            // notification. A notification received during this attempt sets
            // readyPending and safely drives exactly one subsequent attempt.
          }
        }
      })().catch(() => undefined);
      retained.recoveryPromise = recovery;
      fireAndForget(
        recovery.then(() => {
          if (retained.recoveryPromise === recovery) {
            retained.recoveryPromise = undefined;
          }
          if (
            queryStates.get(key) !== state ||
            state.retainedReplacementFallback !== retained
          )
            return;
          retained.recovering = false;
          if (retained.invalidated) {
            state.retainedReplacementFallback = undefined;
          } else if (retained.readyPending) {
            recoverRetainedReplacementFallback(key);
          }
        }),
        'graphql-cache-exchange'
      );
    };

    const pendingAffectedReads = new Map<Promise<void>, number>();
    const trackAffectedRead = (key: number, read: Promise<void>): void => {
      pendingAffectedReads.set(read, key);
      const settled = () => pendingAffectedReads.delete(read);
      void read.then(settled, settled);
    };

    const emitAffectedWhileNetworkBound = async (
      key: number
    ): Promise<void> => {
      const operation = activeOps.get(key);
      if (!operation) return;
      const state = queryState(key);
      // Supersede the initial cache snapshot, but let a newer published result
      // supersede this read too. Pending local edits are reconciled against the
      // new server snapshot after persistence, never through an older snapshot.
      const readVersion = beginCacheRead(key);
      await documentReader
        .read({
          opKey: operation.key,
          query: queryText(operation),
          operationName: operationName(operation),
          variables: operation.variables as Record<string, unknown> | undefined,
          priority: rereadPriority(operation),
          entityResolvers,
        })
        .then((read) => {
          const active = activeOps.get(key);
          if (!readVersion.isCurrent() || read.kind !== 'hit' || !active)
            return;
          // Preserve the authoritative request while immediately surfacing the
          // newer local view. Its eventual result still gets the deferred
          // cache reread below when it could not register fresh dependencies.
          emitAffectedResult(
            cacheResult(
              active,
              read.data,
              state.networkRequestsInFlight > 0,
              'affected-cache-reread'
            )
          );
        })
        .catch((error) => reportReadError(error, operation));
    };

    // Deliver cache changes directly. Reexecuting through urql first replays
    // the previous network result as stale, which can reset collection sources
    // and replay their persistence acknowledgements during an optimistic edit.
    const emitWatchedQuery = async (
      key: number,
      retrying = false
    ): Promise<void> => {
      const operation = activeOps.get(key);
      if (!operation) return;
      const readVersion = beginCacheRead(key);
      let read: ReadResult | undefined;
      try {
        read = await documentReader.read({
          opKey: key,
          query: queryText(operation),
          operationName: operationName(operation),
          variables: operation.variables as Record<string, unknown> | undefined,
          priority: rereadPriority(operation),
          entityResolvers,
        });
      } catch (error) {
        reportReadError(error, operation);
      }
      if (!readVersion.isCurrent()) {
        if (!readVersion.isLatest()) return;
        if (!retrying) {
          await Telemetry.anonymousSpan(
            'graphql_cache.read_retry',
            async (span) => {
              span.setAttr('cache.retry.reason', 'generation-change');
              span.setAttr('cache.retry.count', 1);
              span.setAttr('cache.retry.read_type', 'affected');
              await emitWatchedQuery(key, true);
            }
          );
          return;
        }
      } else if (read?.kind === 'hit') {
        emitAffectedResult(
          cacheResult(operation, read.data, false, 'affected-cache-reread')
        );
        return;
      }
      reexecuteAffected(key);
    };

    const affectedRereads = createDeferredQueryRereads(
      (key, registrationOnly) => {
        if (!activeOps.has(key)) return;
        const state = queryStates.get(key);
        // A request or worker replacement may have started while this read was
        // deferred. Re-check current state instead of replaying a stale action.
        if (state?.retainedReplacementFallback) {
          recoverRetainedReplacementFallback(key);
        } else if (state && state.networkBoundQueries > 0) {
          state.deferredAffected = true;
          if (!state.replacementFallback)
            trackAffectedRead(key, emitAffectedWhileNetworkBound(key));
        } else if (
          host.watchQuery &&
          !registrationOnly &&
          liveQueries.has(key) &&
          !liveQueries.get(key)?.result.error &&
          !liveQueries.get(key)?.result.hasNext
        ) {
          trackAffectedRead(key, emitWatchedQuery(key));
        } else {
          reexecuteAffected(key, registrationOnly);
        }
      }
    );

    const unsubscribePush = host.onOpsAffected((opKeys) =>
      batch(() => {
        for (const key of opKeys) {
          if (!activeOps.has(key)) continue;
          const state = queryState(key);
          if (state.networkBoundQueries > 0) {
            state.deferredAffected = true;
            if (
              !state.replacementFallback &&
              !state.retainedReplacementFallback
            ) {
              affectedRereads.request(key);
            }
            continue;
          }
          const registrationOnly = state.completedReplacementFallback;
          state.completedReplacementFallback = false;
          state.replacementFallback = undefined;
          if (state.retainedReplacementFallback) {
            recoverRetainedReplacementFallback(key);
            continue;
          }
          affectedRereads.request(key, registrationOnly);
        }
      })
    );

    return (ops$) => {
      const shared = pipe(ops$, share);

      // Async cache reads re-inject network-bound operations here.
      const { source: forwardQueue$, next: forwardNext } =
        makeSubject<Operation>();
      const enqueueForward = (op: Operation) =>
        forwardNext(
          makeOperation(op.kind, op, {
            ...op.context,
            cacheSessionGeneration: cacheSessionGeneration.capture(),
            [QUERY_FORWARDED_AT_CONTEXT_KEY]: Date.now(),
          })
        );
      const hydrationRequests = new Set<number>();

      const atMutationVersion = (op: Operation): Operation =>
        makeOperation('query', op, {
          ...op.context,
          [QUERY_MUTATION_VERSION_CONTEXT_KEY]: currentMutationVersion(),
          externalCacheWriteVersion: externalWriteVersion(host),
          externalCacheWriteTypes:
            op.context.externalCacheWriteTypes ??
            options.externalWriteTypes?.(op),
        });

      const enqueueHydrationForward = (op: Operation): void => {
        const request = atMutationVersion(hydrationTransportOperation(op));
        hydrationRequests.add(op.key);
        enqueueForward(request);
      };

      const enqueueQueryForward = (op: Operation): void => {
        const state = queryState(op.key);
        state.networkBoundQueries += 1;
        state.networkRequestsInFlight += 1;
        state.networkError = undefined;
        enqueueForward(atMutationVersion(op));
      };

      const predatesMutation = (op: Operation): boolean => {
        const version: unknown = op.context[QUERY_MUTATION_VERSION_CONTEXT_KEY];
        return (
          typeof version === 'number' && version < currentMutationVersion()
        );
      };

      // A response from before an acknowledged write cannot safely replace
      // either live data or normalized records. Fetch a new snapshot without
      // replaying urql's previous result or dropping the mounted subscription.
      const refreshObsoleteQuery = (op: Operation): void => {
        const active = activeOps.get(op.key);
        if (active && active.context.requestPolicy !== 'cache-only') {
          // This read pays any reread owed after a write, in its trace.
          const owed = owedRefetches.get(op.key);
          owedRefetches.delete(op.key);
          enqueueQueryForward(owed ?? active);
        }
      };

      const finishNetworkQuery = (
        key: number,
        state: QueryState,
        replacementRegistrationSatisfied: boolean
      ): void => {
        if (queryStates.get(key) !== state) return;
        const remaining = state.networkBoundQueries - 1;
        if (remaining > 0) {
          state.networkBoundQueries = remaining;
          return;
        }
        state.networkBoundQueries = 0;
        const deferred = state.deferredAffected;
        state.deferredAffected = false;
        const replacementFallback = state.replacementFallback;
        state.replacementFallback = undefined;
        if (deferred) {
          state.completedReplacementFallback = false;
          if (!replacementRegistrationSatisfied) {
            if (state.retainedReplacementFallback) {
              recoverRetainedReplacementFallback(key);
            } else if (activeOps.has(key)) {
              affectedRereads.request(key, true);
            }
          }
        } else if (replacementFallback) {
          // A fast fallback completed before replacement initialization. The
          // later affected notification must register cache dependencies but
          // must not issue the API request a second time.
          state.completedReplacementFallback = true;
        }
      };

      const queueOwner = createMutationQueueOwner(
        host.clientId,
        options.mutationQueueLocks
      );
      const queueTelemetry =
        options.mutationQueueTelemetry ?? NOOP_MUTATION_QUEUE_TELEMETRY;
      const mutationQueue = createMutationQueueRunner({
        host,
        client,
        options,
        owner: queueOwner,
        forward: enqueueForward,
        writeThrough,
        cacheDocument: (op) => ({
          generation:
            typeof op.context.cacheSessionGeneration === 'string'
              ? op.context.cacheSessionGeneration
              : UNKNOWN_CACHE_GENERATION,
          query: queryText(op),
          operationName: operationName(op),
          variables: op.variables as Record<string, unknown> | undefined,
        }),
        deleteReportedRecords,
        replayExplicitEffects: (op, data, isCurrent) => {
          const effects = operationCacheEffects(data);
          // Commit already normalized the complete result. Replay only mixed
          // explicit effects so their final write/delete order is identical
          // to a non-optimistic operation.
          return effects.some((effect) => effect.kind === 'delete')
            ? applyOperationCacheEffects(op, effects, isCurrent)
            : undefined;
        },
        revalidate: revalidateAfterSettlement,
      });
      const subscriptionEffectChains = new Map<number, Promise<boolean>>();
      // Teardown invalidates queued effects, including when the same operation
      // is immediately resubscribed after a back/forward-cache restore.
      const subscriptionGenerations = new Map<number, object>();

      async function revalidateAfterSettlement(
        revalidations: QueryRevalidationWire[],
        mutation?: Operation,
        affectedOps?: readonly string[],
        refetchAll = false
      ): Promise<void> {
        // The reads join the write's trace when its caller named one, or the
        // replayed attempt's after a reload.
        const parent = mutation && mutationTraceParentOf(mutation);
        const reportError = (error: unknown, operation = mutation) => {
          // Diagnostics cannot turn a durably settled attempt back into a retry.
          if (!operation) return;
          try {
            options.onCacheError?.(error, operation);
          } catch {
            // The settlement is already final.
          }
        };
        const reads = revalidations.flatMap((revalidation) => {
          try {
            const variables: unknown = JSON.parse(revalidation.variablesJson);
            if (
              variables === null ||
              typeof variables !== 'object' ||
              Array.isArray(variables)
            ) {
              throw new Error('cache revalidation variables are not an object');
            }
            const query = {
              document: replayDocument(
                revalidation.query,
                revalidation.operationName
              ),
              variables: variables as Record<string, unknown>,
            };
            // Delegated recovery keeps the attempt's trace through its retry.
            const delegated =
              options.delegateRevalidation?.(
                client,
                query,
                refetchAll ? parent : undefined,
                mutation
              ) === true;
            return [{ revalidation, ...query, delegated }];
          } catch (error) {
            reportError(error);
            return [];
          }
        });
        // A saved list has one sender: its coordinator, or its own read below,
        // which still answers when its mounted reader closes first. The full
        // reread leaves the list to that sender.
        if (refetchAll)
          refetchActiveQueries(
            parent,
            new Set(
              reads
                .filter(({ revalidation }) => !revalidation.onlyOnLinkFailure)
                .map(
                  ({ document, variables }) =>
                    createRequest(document, variables).key
                )
            )
          );
        const repairs: Promise<void>[] = [];
        // A failed link leaves its parent's readers out of the operations the
        // commit changed. The repair's own write is what names them.
        const repairedOps = new Set<string>();
        async function refresh({
          revalidation,
          document,
          variables,
        }: (typeof reads)[number]) {
          try {
            if (refetchAll && !revalidation.onlyOnLinkFailure) {
              // While the reader's own request is in flight, urql keeps it
              // instead of this read; the reader sends again once it answers
              // (stale), and that send joins the write's trace.
              const mounted = activeOps.get(
                createRequest(document, variables).key
              );
              if (mounted && mounted.context.requestPolicy !== 'cache-only') {
                const owed = withTraceParent(mounted, parent);
                owedRefetches.set(owed.key, owed);
              }
            }
            const result = await revalidationQuery(
              client,
              document,
              variables,
              revalidation.onlyOnLinkFailure ? repairedOps : undefined,
              parent
            ).toPromise();
            if (result.error)
              reportError(result.error, mutation ?? result.operation);
            const metadata = normalizedCacheResultMetadata(result);
            if (metadata?.source === 'live-network') await metadata.persistence;
          } catch (error) {
            reportError(error);
          }
        }
        for (const read of reads) {
          if (read.delegated) continue;
          const pending = refresh(read);
          // Ordinary membership refreshes continue in the background.
          if (read.revalidation.onlyOnLinkFailure) repairs.push(pending);
        }
        // A committed write names the observers it changed, and each awaited
        // link repair adds the ones its write changed. An unrelated held
        // publication must not withhold this mutation's outcome or the next
        // queue head.
        const affected = affectedOps ? new Set(affectedOps) : undefined;
        const pendingPublications = () =>
          [...pendingAffectedReads]
            .filter(([, key]) => {
              const operation = `${host.clientId}:${key}`;
              return (
                !affected ||
                affected.has(operation) ||
                repairedOps.has(operation)
              );
            })
            .map(([read]) => read);
        if (repairs.length === 0 && pendingPublications().length === 0) return;
        const deliver = async () => {
          await Promise.all(repairs);
          // Persistence schedules subscriber reads but does not publish their
          // values. Even a healthy commit must hand off optimism to those reads.
          for (
            let pending = pendingPublications();
            pending.length > 0;
            pending = pendingPublications()
          ) {
            await Promise.allSettled(pending);
          }
        };
        let timeout: ReturnType<typeof setTimeout> | undefined;
        try {
          // Include shared requests, persistence, and subscriber publication.
          // A slow read must not block the mutation queue indefinitely.
          await Promise.race([
            deliver(),
            new Promise<never>((_, reject) => {
              timeout = setTimeout(
                () =>
                  reject(new Error('Timed out delivering mutation updates')),
                QUEUE_REQUEST_TIMEOUT_MS
              );
            }),
          ]);
        } catch (error) {
          reportError(error);
        } finally {
          clearTimeout(timeout);
        }
      }

      async function readThenRoute(
        op: Operation,
        previousAttempt?: { networkForwarded: boolean }
      ): Promise<OperationResult | undefined> {
        if (isHydrateOnly(op)) {
          enqueueHydrationForward(op);
          return undefined;
        }
        const readState = queryState(op.key);
        const readVersion = beginCacheRead(op.key);
        const policy = op.context.requestPolicy;
        if (policy === 'network-only') {
          enqueueQueryForward(op);
          return undefined;
        }
        const registrationOnly =
          op.context[REPLACEMENT_REGISTRATION_ONLY_CONTEXT_KEY] === true;
        let networkForwarded = previousAttempt?.networkForwarded ?? false;
        let read: ReadResult | undefined;
        try {
          const pendingRead = documentReader.read({
            opKey: op.key,
            query: queryText(op),
            operationName: operationName(op),
            variables: op.variables as Record<string, unknown> | undefined,
            entityResolvers,
            priority:
              op.context[AFFECTED_READ_CONTEXT_KEY] === true
                ? rereadPriority(op)
                : undefined,
          });
          // Admit the cache read first, but never wait for the worker's queue
          // before starting a request that needs the network regardless.
          if (
            policy === 'cache-and-network' &&
            !registrationOnly &&
            !networkForwarded
          ) {
            networkForwarded = true;
            enqueueQueryForward(op);
          }
          read = await pendingRead;
        } catch (error) {
          reportReadError(error, op);
          if (
            isEngineAbsentError(error) &&
            queryStates.get(op.key) === readState &&
            (readVersion.isCurrent() || readState.networkBoundQueries > 0)
          ) {
            readState.replacementFallback = fallbackAfter(error, readState);
          }
        }
        if (!readVersion.isCurrent()) {
          // Teardown, remount, or a newer result still fences this attempt.
          if (!readVersion.isLatest()) return undefined;
          if (!previousAttempt) {
            // Only the generation changed. The host may have routed this read
            // to the replacement without emitting another affected-key push.
            // Retry here: urql deduplicates reexecutions of a pending query.
            return await Telemetry.anonymousSpan(
              'graphql_cache.read_retry',
              async (span) => {
                span.setAttr('cache.retry.reason', 'generation-change');
                span.setAttr('cache.retry.count', 1);
                span.setAttr('cache.retry.read_type', 'operation');
                span.setAttr('cache.request_policy', policy);
                const result = await readThenRoute(op, { networkForwarded });
                span.setAttr('cache.retry.cache_result', result !== undefined);
                span.setAttr(
                  'cache.retry.has_data',
                  result?.data !== undefined
                );
                return result;
              }
            );
          }
          // Bound churn to one fresh read, then use the normal policy fallback.
          // Never publish a snapshot from the invalidated generation.
        } else if (read?.kind === 'hit') {
          const state = queryState(op.key);
          const stale = networkForwarded && state.networkRequestsInFlight > 0;
          return {
            ...cacheResult(op, read.data, stale),
            // A fast offline failure must not discard a slower usable cache
            // hit, nor may that hit erase the failed revalidation's error.
            error: networkForwarded ? state.networkError : undefined,
          };
        }
        // `cache-only` must never touch the network, including after churn.
        if (policy === 'cache-only') return cacheResult(op, undefined, false);
        if (!networkForwarded && !registrationOnly) enqueueQueryForward(op);
        return undefined;
      }

      /** The queue did not take `op`: straight out, unless it may not go. */
      function passQueue(
        op: Operation,
        cause?: unknown
      ): OperationResult | undefined {
        if (isOnlyQueued(op))
          return unsentEnqueueResult(op, new MutationNotQueuedError({ cause }));
        enqueueForward(op);
        return undefined;
      }

      /** Durably queues optimism before allowing the ordered runner to send. */
      async function prepareMutation(
        op: Operation
      ): Promise<OperationResult | undefined> {
        const epoch = mutationQueue.epoch();
        if (host.disabled) {
          if (!isOnlyQueued(op)) notifyOptimisticMutationEnqueued(op);
          return passQueue(op);
        }
        // Reconstructed startup retries already have a durable transaction.
        if (queueAttemptOf(op)) {
          enqueueForward(withQueueRequestTimeout(op));
          return undefined;
        }
        const optimistic = optimisticContextOf(op);
        if (!optimistic) {
          enqueueForward(op);
          return undefined;
        }
        const pending = optimistic.waitForQueue
          ? mutationQueue.trackEnqueue(op)
          : undefined;
        const persisted = persistOptimisticMutation(
          op,
          optimistic,
          epoch,
          pending
        );
        if (!pending) return await persisted;
        try {
          return await Promise.race([persisted, pending.routed]);
        } finally {
          pending.release();
        }
      }

      async function persistOptimisticMutation(
        op: Operation,
        optimistic: OptimisticMutationContext,
        epoch: ClaimEpoch,
        pending?: PendingMutationEnqueue
      ): Promise<OperationResult | undefined> {
        const args = {
          generation:
            optimistic.authorizationEpoch ?? cacheSessionGeneration.capture(),
          uuid: optimistic.uuid,
          query: queryText(op),
          operationName: operationName(op),
          variables: op.variables as Record<string, unknown> | undefined,
          data: optimistic.optimisticResponse,
          taskDependencyRecipe: optimistic.taskDependencyRecipe,
          linkPatches: optimistic.linkPatches,
          revalidations: optimistic.revalidations,
          identityBindings: optimistic.identityBindings,
          clientMetadata: pending
            ? { ...optimistic.clientMetadata, liveEnqueueId: pending.id }
            : optimistic.clientMetadata,
          uncertainCalendarEventKeys: optimistic.uncertainCalendarEventKeys,
        };
        const now = Date.now();
        const claim = {
          owner: epoch.leaseOwner,
          nowMs: now,
          leaseExpiresAtMs: now + QUEUE_LEASE_MS,
        };
        const enqueueTelemetry = queueTelemetry.enqueue({
          uuid: args.uuid,
          operationName: args.operationName,
          parent: mutationTraceParentOf(op),
        });
        let enqueue: EnqueueOptimisticMutationResult;
        let linkPatchesDegraded = false;
        try {
          enqueue = await host.enqueueOptimisticMutation(args, claim);
        } catch (error) {
          // A claim can prove durability before a lost response. A retired
          // caller must never trigger a fallback send or enqueue.
          if (pending && pending.state() !== 'pending') {
            enqueueTelemetry.failed('uncertain');
            return await pending.routed;
          }
          // Whatever else changed meanwhile, this write is nowhere. Sending it
          // now would put it ahead of writes its caller has made since.
          if (isWriteNotAdmittedError(error)) {
            enqueueTelemetry.failed('not-admitted');
            options.onCacheError?.(error, op);
            return unsentEnqueueResult(op, error);
          }
          if (!mutationQueue.isCurrent(epoch)) {
            enqueueTelemetry.failed('storage-changed');
            return unsentEnqueueResult(op, storageChangedDuringEnqueue(error));
          }
          if (isAdmittedEnqueueUncertainError(error)) {
            enqueueTelemetry.failed('uncertain');
            options.onCacheError?.(error, op);
            // Fencing the old engine does not remove a committed queue entry.
            // Never forward or retry an enqueue whose reply was lost.
            return unsentEnqueueResult(op, error);
          }
          // Another context holds the database, so the enqueue never reached
          // an engine. Send it as a disabled cache would.
          if (isOwnerLockUnavailableError(error)) {
            enqueueTelemetry.failed('owner-lock');
            return passQueue(op, error);
          }
          // A cached bin/page may disappear between inspect and enqueue. Do
          // not expose a partial relation move: retain entity optimism and
          // the post-success revalidation descriptors instead.
          if (args.linkPatches.length === 0) {
            enqueueTelemetry.failed('rejected');
            options.onCacheError?.(error, op);
            return passQueue(op, error);
          }
          linkPatchesDegraded = true;
          // Deliberately loud: this fallback is durable but invisible until
          // reconnect — the mutation's optimistic list membership silently
          // becomes eventual. A systematic rejection (schema drift, a patch
          // path the cache cannot resolve) looks identical to a transient
          // race without this trace, and production wires no onCacheError.
          const degraded = new Error(
            'optimistic link patches rejected at enqueue; degrading to ' +
              `post-commit revalidations for ${args.operationName ?? 'mutation'}`,
            { cause: error }
          );
          console.warn(`[graphql-cache] ${degraded.message}`, error);
          // A page leaving refused the patches, not the cache: nothing degraded.
          if (!isCacheNavigationCancellation(error))
            options.onCacheError?.(degraded, op);
          try {
            enqueue = await host.enqueueOptimisticMutation(
              {
                ...args,
                linkPatches: [],
                revalidations: [
                  ...args.revalidations,
                  // Fragment recipes are not executable queries. Their callers
                  // provide targeted recovery queries in args.revalidations.
                  ...args.linkPatches
                    .filter((patch) => !patch.recordRoot)
                    .map((patch) => ({
                      query: patch.query,
                      operationName: patch.operationName,
                      variablesJson: patch.variablesJson,
                    })),
                ],
              },
              claim
            );
          } catch (fallbackError) {
            if (pending && pending.state() !== 'pending') {
              enqueueTelemetry.failed('uncertain');
              return await pending.routed;
            }
            if (isWriteNotAdmittedError(fallbackError)) {
              enqueueTelemetry.failed('not-admitted');
              options.onCacheError?.(fallbackError, op);
              return unsentEnqueueResult(op, fallbackError);
            }
            if (!mutationQueue.isCurrent(epoch)) {
              enqueueTelemetry.failed('storage-changed');
              return unsentEnqueueResult(
                op,
                storageChangedDuringEnqueue(fallbackError)
              );
            }
            options.onCacheError?.(fallbackError, op);
            if (isAdmittedEnqueueUncertainError(fallbackError)) {
              enqueueTelemetry.failed('uncertain');
              return unsentEnqueueResult(op, fallbackError);
            }
            enqueueTelemetry.failed('rejected');
            return passQueue(op, fallbackError);
          }
        }
        if (!mutationQueue.isCurrent(epoch)) {
          enqueueTelemetry.failed('storage-changed');
          return unsentEnqueueResult(op, storageChangedDuringEnqueue());
        }
        enqueueTelemetry.persisted({
          transactionId: enqueue.transactionId,
          replaced: enqueue.upsertKind.kind === 'replaced-pending',
          claimed: enqueue.initialClaim.kind === 'claimed',
          linkPatchesDegraded,
          engine: enqueue.engine,
        });
        return await mutationQueue.admit(op, enqueue, epoch, pending);
      }

      /** A result's channel commit; a failing caller only loses the commit. */
      function channelCommitOf(
        result: OperationResult
      ): ChannelCommitArgs | undefined {
        const op = result.operation;
        if (op.kind === 'mutation' || result.data == null || result.error)
          return undefined;
        try {
          return op.context.channelCommit?.(result.data);
        } catch (error) {
          options.onCacheError?.(error, op);
          return undefined;
        }
      }

      /**
       * Applies operation cache effects serially and isolates every failure.
       * With a span, each effect is a child span named for `phase`, and the
       * host's own spans for it start inside that child.
       */
      async function applyOperationCacheEffects(
        op: Operation,
        effects: CacheEffect[],
        isCurrent: () => boolean = () => true,
        span?: Span,
        phase: 'subscription' | 'mutation' = 'subscription',
        channel?: {
          commit: ChannelCommitArgs;
          stored: (outcome: ChannelCommitOutcome | undefined) => void;
        }
      ): Promise<boolean> {
        let applied = true;
        // The commit goes with the frame's last write, and only once everything
        // before it is stored: it says the device holds the whole frame.
        const lastWrite = effects.findLast((effect) => effect.kind === 'write');
        const generation =
          typeof op.context.cacheSessionGeneration === 'string'
            ? op.context.cacheSessionGeneration
            : UNKNOWN_CACHE_GENERATION;
        const current = () =>
          isCurrent() && cacheSessionGeneration.isCurrent(generation);
        span?.setAttr('cache.effect_count', effects.length);
        for (const effect of effects) {
          if (!current()) return false;
          const effectSpan = span?.span(
            effect.kind === 'write'
              ? `graphql.${phase}.cache_write`
              : `graphql.${phase}.cache_delete`
          );
          const send = async () => {
            if (effect.kind === 'delete') {
              await host.deleteRecords([effect.key], generation);
              return;
            }
            const write = await host.writeQuery({
              generation,
              query: queryText(op),
              operationName: operationName(op),
              variables: op.variables as Record<string, unknown> | undefined,
              data: effect.data,
              channelCommit:
                effect === lastWrite && applied ? channel?.commit : undefined,
            });
            if (effect === lastWrite) channel?.stored(write.channel);
          };
          const failure =
            phase === 'mutation'
              ? 'Mutation cache effect failed'
              : 'Subscription cache effect failed';
          try {
            await (effectSpan ? effectSpan.run(send) : send());
          } catch (error) {
            applied = false;
            span?.error(failure);
            span?.setAttr('cache.failure', classifyCacheError(error));
            effectSpan?.setAttr('cache.failure', classifyCacheError(error));
            // One failed cache effect must neither skip later effects nor
            // prevent delivery of the original operation result.
            effectSpan?.error(failure);
            options.onCacheError?.(error, op);
          } finally {
            effectSpan?.end();
          }
        }
        return applied && current();
      }

      // Persistence is still ordered/durable, but foreground query consumers do
      // not await it. The acknowledgement carries only a revision: replaying the
      // old payload here would overwrite later network or optimistic results.
      async function persistQueryResult(
        result: OperationResult,
        state: QueryState,
        resultVersion: number,
        channelCommit: ChannelCommitArgs | undefined
      ): Promise<StoredQueryResult | undefined> {
        const op = result.operation;
        const releaseTurn = await acquireQueryResultTurn(op.key);
        const reportError = (error: unknown): void => {
          try {
            options.onCacheError?.(error, op);
          } catch {
            // A diagnostic callback must not reject an unobserved background
            // acknowledgement or prevent releasing this query's write turn.
          }
        };
        try {
          await invalidateOlderRetainedFallback(state, resultVersion);
          // A previous write turn may have delayed this response until after
          // mutation settlement, even though publication happened earlier.
          if (
            predatesMutation(op) ||
            predatesExternalWrite(
              host,
              op.context.externalCacheWriteVersion,
              result.data,
              op.context.externalCacheWriteTypes
            )
          ) {
            refreshObsoleteQuery(op);
            return undefined;
          }
          // Resolver failures must not persist partial nulls as authoritative absence.
          if (result.data == null || result.error) return undefined;
          const isActive = () =>
            queryStates.get(op.key) === state && activeOps.has(op.key);
          const writeArgs = {
            opKey: op.key,
            generation:
              typeof op.context.cacheSessionGeneration === 'string'
                ? op.context.cacheSessionGeneration
                : UNKNOWN_CACHE_GENERATION,
            query: queryText(op),
            operationName: operationName(op),
            variables: op.variables as Record<string, unknown> | undefined,
            entityResolvers,
            data: result.data,
            identity: options.extractIdentity?.(result.data),
            registerDependencies: isActive(),
            channelCommit,
            // Nobody awaits it; a native host refuses it once a newer commit
            // changed its records. A channel commit is written in the
            // foreground: its per-record sequences, not arrival order, decide
            // what it may replace, and its coverage must land with its rows.
            background: channelCommit === undefined,
          };
          const retained: RetainedReplacementFallback | undefined =
            result.error === undefined && result.hasNext !== true && isActive()
              ? {
                  version: resultVersion,
                  writeArgs,
                  outage: state.replacementFallback === 'outage',
                  readyPending: false,
                  recovering: false,
                  invalidated: false,
                }
              : undefined;
          if (retained && state.replacementFallback) {
            state.retainedReplacementFallback = retained;
          }
          try {
            const write = await host.writeQuery(writeArgs);
            const linkRepairAffectedOps: unknown =
              op.context[LINK_REPAIR_AFFECTED_OPS_CONTEXT_KEY];
            if (linkRepairAffectedOps instanceof Set) {
              for (const operation of write.affectedOps)
                linkRepairAffectedOps.add(operation);
            }
            const deletion = await deleteReportedRecords(result);
            state.networkRegistrationSatisfied = writeArgs.registerDependencies;
            if (host.watchQuery && isActive()) {
              const generation = cacheGeneration;
              void documentReader
                .read(writeArgs)
                .then((read) => {
                  const live = liveQueries.get(op.key);
                  if (
                    generation === cacheGeneration &&
                    read.kind === 'hit' &&
                    isQueryObject(read.data) &&
                    isActive() &&
                    state.networkResultVersion === resultVersion &&
                    live &&
                    live.view.snapshot === result.data
                  ) {
                    live.view.replace(read.data);
                  }
                })
                .catch((error) => {
                  if (!(error instanceof QueryReadInvalidatedError))
                    reportError(error);
                });
            }
            if (state.retainedReplacementFallback === retained) {
              state.retainedReplacementFallback = undefined;
            }
            return {
              revision: deletion?.revision ?? write.revision,
              channel: write.channel,
            };
          } catch (error) {
            if (error instanceof CacheWriteSupersededError) {
              // A mutation committed after this response was sent changed its
              // records: the same as predating it, found natively.
              if (state.retainedReplacementFallback === retained)
                state.retainedReplacementFallback = undefined;
              refreshObsoleteQuery(op);
              return undefined;
            }
            reportError(error);
            if (
              error instanceof StaleCacheAuthorityError &&
              op.context.cacheGenerationRecovery !== true &&
              isActive() &&
              state.networkResultVersion === resultVersion
            ) {
              // A stale startup hint may render from memory, but never lands
              // in shared storage. Recover that query once with a fresh read;
              // an owner notification may already have replaced its observer.
              await host.authority?.current().catch(reportError);
              const active = activeOps.get(op.key);
              if (
                active &&
                isActive() &&
                state.networkRequestsInFlight === 0 &&
                state.networkResultVersion === resultVersion
              ) {
                perfMark('cache.generation-recovery', {
                  reason: 'write-rejected',
                });
                // urql can replace or deduplicate this recovery behind cache
                // rereads. Dispatch here so this page registers dependencies
                // and can receive later mutations while its old rows stay up.
                enqueueQueryForward(
                  makeOperation('query', active, {
                    ...active.context,
                    requestPolicy: 'network-only',
                    cacheGenerationRecovery: true,
                  })
                );
              }
            }
            // An old-owner failure can arrive after this write started. Retain
            // only the latest successful response for replacement registration.
            if (
              retained &&
              isActive() &&
              state.networkResultVersion === resultVersion &&
              (state.replacementFallback || isEngineAbsentError(error))
            ) {
              state.replacementFallback = fallbackAfter(error, state);
              retained.outage = state.replacementFallback === 'outage';
              state.retainedReplacementFallback = retained;
            }
            return undefined;
          }
        } catch (error) {
          reportError(error);
          return undefined;
        } finally {
          try {
            if (result.hasNext !== true) {
              const registered = state.networkRegistrationSatisfied;
              state.networkRegistrationSatisfied = false;
              finishNetworkQuery(op.key, state, registered);
            }
          } catch (error) {
            reportError(error);
          } finally {
            releaseTurn();
          }
        }
      }

      /** With a span, the host's own spans for the deletion start inside it. */
      async function deleteReportedRecords(
        result: OperationResult,
        span?: Span
      ) {
        const op = result.operation;
        if (result.error || result.hasNext || result.data == null)
          return { attempted: false, revision: undefined };
        try {
          const keys = options.deletedRecordKeys?.(result) ?? [];
          span?.setAttr('cache.deleted_record_count', keys.length);
          if (keys.length === 0)
            return { attempted: false, revision: undefined };
          const send = () =>
            host.deleteRecords(
              keys,
              typeof op.context.cacheSessionGeneration === 'string'
                ? op.context.cacheSessionGeneration
                : UNKNOWN_CACHE_GENERATION
            );
          const deletion = await (span ? span.run(send) : send());
          return { ...deletion, attempted: true };
        } catch (error) {
          span?.error('Mutation cache deletion failed');
          span?.setAttr('cache.failure', classifyCacheError(error));
          options.onCacheError?.(error, op);
        }
        return { attempted: true, revision: undefined };
      }

      /**
       * A successful unqueued mutation's cache effects and reported
       * deletions, as one `graphql.mutation.cache_effects` phase of the trace
       * its caller named, so a trace shows how long the caller waited on the
       * cache after the server answered.
       */
      /** Whether a direct mutation's rows and deletions all reached the cache. */
      async function applyUntracedMutationCacheEffects(
        result: OperationResult
      ): Promise<boolean> {
        const applied = await applyOperationCacheEffects(
          result.operation,
          operationCacheEffects(result.data)
        );
        const deletion = await deleteReportedRecords(result);
        return (
          applied && (!deletion.attempted || deletion.revision !== undefined)
        );
      }

      async function applyTracedMutationCacheEffects(
        result: OperationResult,
        parent: TraceContext
      ): Promise<boolean> {
        const op = result.operation;
        const effects = operationCacheEffects(result.data);
        return parent.run(() =>
          Telemetry.span('graphql.mutation.cache_effects', async (span) => {
            span.setAttr(
              'graphql.operation.name',
              operationName(op) ?? 'unknown'
            );
            const applied = await applyOperationCacheEffects(
              op,
              effects,
              undefined,
              span,
              'mutation'
            );
            const deletion = await deleteReportedRecords(result, span);
            // A failed deletion reports no revision.
            const deleted =
              !deletion.attempted || deletion.revision !== undefined;
            span.setAttr('cache.effects_applied', applied && deleted);
            return applied && deleted;
          })
        );
      }

      /** `readElsewhere` names network reads another sender owns. */
      function refetchActiveQueries(
        parent?: TraceContext,
        readElsewhere?: ReadonlySet<number>
      ) {
        for (const active of activeOps.values()) {
          const network = active.context.requestPolicy !== 'cache-only';
          if (network && readElsewhere?.has(active.key)) continue;
          const operation = withTraceParent(active, parent);
          // A query already in flight sends again once it answers.
          if (network) owedRefetches.set(operation.key, operation);
          refetchActiveQuery(operation);
        }
      }

      /** An owed send carries the trace too; only one send joins it. */
      function withTraceParent(operation: Operation, parent?: TraceContext) {
        return parent
          ? makeOperation(operation.kind, operation, {
              ...operation.context,
              [TRACE_PARENT_CONTEXT_KEY]: firstRequestIn(parent),
            })
          : operation;
      }

      function refetchActiveQuery(operation: Operation) {
        client.reexecuteOperation(
          makeOperation('query', operation, {
            ...operation.context,
            requestPolicy:
              operation.context.requestPolicy === 'cache-only'
                ? 'cache-only'
                : 'network-only',
            cacheSessionGeneration: cacheSessionGeneration.capture(),
          })
        );
      }

      /** Asks again once `result` has reached its subscribers. */
      function refetchOwed({ operation, hasNext, stale }: OperationResult) {
        // A stale result says that its network answer is still on its way.
        if (hasNext || stale || !owedRefetches.has(operation.key)) return;
        queueMicrotask(() => {
          const owed = owedRefetches.get(operation.key);
          if (owed) refetchActiveQuery(owed);
        });
      }

      async function writeThrough(
        result: OperationResult
      ): Promise<OperationResult | undefined> {
        const frameGeneration = result.extensions?.cacheSessionGeneration;
        if (typeof frameGeneration === 'string')
          result = {
            ...result,
            operation: makeOperation(result.operation.kind, result.operation, {
              ...result.operation.context,
              cacheSessionGeneration: frameGeneration,
            }),
          };
        const op = result.operation;
        if (
          op.kind === 'mutation' &&
          serverCommitted(result) &&
          !result.hasNext
        ) {
          mutationVersion += 1;
        }
        const generation = op.context.cacheSessionGeneration;
        const stale =
          typeof generation === 'string' &&
          !cacheSessionGeneration.isCurrent(generation);
        if (stale && !queueAttemptOf(op)) {
          if (op.kind === 'mutation') {
            refetchActiveQueries();
            if (optimisticContextOf(op))
              return withOptimisticMutationDisposition(result, {
                kind: serverCommitted(result)
                  ? 'committed'
                  : 'permanently-failed',
              });
            return result;
          }
          if (op.kind === 'subscription') return undefined;
          result = {
            ...result,
            data: undefined,
            error: new CombinedError({
              networkError: new StaleCacheAuthorityError(),
            }),
          };
        }

        const channelCommit = channelCommitOf(result);
        const output =
          op.kind === 'query'
            ? withResultMetadata(result, { source: 'live-network' })
            : result;
        if (
          op.kind === 'subscription' &&
          result.data != null &&
          options.isUncachedSubscription?.(op) !== true
        ) {
          // Serialize effects across every emission for this operation, as
          // well as within buffered payloads, so a slower earlier write cannot
          // overtake a later delete. Subscribers still receive each original
          // result after its effects settle.
          const previousEffects =
            subscriptionEffectChains.get(op.key) ?? Promise.resolve(true);
          const generation = subscriptionGenerations.get(op.key);
          let outcome: ChannelCommitOutcome | undefined;
          const effects = runSubscriptionCacheEffects(
            result,
            previousEffects,
            (span) =>
              applyOperationCacheEffects(
                op,
                operationCacheEffects(result.data),
                () =>
                  generation !== undefined &&
                  subscriptionGenerations.get(op.key) === generation,
                span,
                'subscription',
                channelCommit && {
                  commit: channelCommit,
                  stored: (stored) => {
                    outcome = stored;
                  },
                }
              )
          );
          subscriptionEffectChains.set(op.key, effects);
          try {
            const cacheEffectsApplied = await effects;
            return withResultMetadata(result, {
              source: 'live-network',
              cacheEffectsApplied,
              ...(channelCommit
                ? { channelCommit: Promise.resolve(outcome) }
                : {}),
            });
          } finally {
            if (subscriptionEffectChains.get(op.key) === effects) {
              subscriptionEffectChains.delete(op.key);
            }
          }
        } else if (op.kind === 'query' && isHydrateOnly(op)) {
          if (
            predatesMutation(op) ||
            predatesExternalWrite(
              host,
              op.context.externalCacheWriteVersion,
              result.data,
              op.context.externalCacheWriteTypes
            )
          ) {
            if (!result.hasNext && hydrationRequests.has(op.key)) {
              enqueueHydrationForward(op);
            }
            return undefined;
          }
          if (!result.hasNext) hydrationRequests.delete(op.key);
          if (result.error) return { ...result, data: undefined };
          if (result.data == null) return result;
          try {
            const hydration = await host.hydrateQuery({
              generation:
                typeof op.context.cacheSessionGeneration === 'string'
                  ? op.context.cacheSessionGeneration
                  : UNKNOWN_CACHE_GENERATION,
              query: cacheQueryText(op),
              operationName: operationName(op),
              variables: op.variables as Record<string, unknown> | undefined,
              data: result.data,
              identity: options.extractIdentity?.(result.data),
              entityResolvers,
              channelCommit,
            });
            const deletion = await deleteReportedRecords(result);
            return withResultMetadata(
              {
                ...result,
                data: hydration.kind === 'data' ? hydration.data : undefined,
              },
              {
                source: 'live-network',
                revision: deletion?.revision ?? hydration.revision,
                ...(channelCommit
                  ? { channelCommit: Promise.resolve(hydration.channel) }
                  : {}),
              }
            );
          } catch (error) {
            options.onCacheError?.(error, op);
            const failed = {
              ...result,
              data: undefined,
              error: new CombinedError({
                networkError:
                  error instanceof Error ? error : new Error(String(error)),
              }),
            };
            return channelCommit
              ? withResultMetadata(failed, {
                  source: 'live-network',
                  channelCommit: Promise.resolve(undefined),
                })
              : failed;
          }
        } else if (op.kind === 'query') {
          const state = queryState(op.key);
          if (
            predatesMutation(op) ||
            predatesExternalWrite(
              host,
              op.context.externalCacheWriteVersion,
              result.data,
              op.context.externalCacheWriteTypes
            )
          ) {
            if (result.hasNext !== true) {
              state.networkRequestsInFlight = Math.max(
                0,
                state.networkRequestsInFlight - 1
              );
              refreshObsoleteQuery(op);
              finishNetworkQuery(op.key, state, false);
            }
            return undefined;
          }
          const version = ++state.networkResultVersion;
          if (result.hasNext !== true) {
            state.networkRequestsInFlight = Math.max(
              0,
              state.networkRequestsInFlight - 1
            );
          }
          state.networkError = result.error;
          // Publication, not persistence, supersedes an older cache snapshot.
          // A failed network request still permits a slower offline cache hit.
          if (result.data != null && !result.error) state.cacheReadVersion += 1;
          const stored =
            op.context.persistResult === false
              ? Promise.resolve(undefined)
              : persistQueryResult(result, state, version, channelCommit);
          const requestedAt: unknown =
            op.context[QUERY_FORWARDED_AT_CONTEXT_KEY];
          return withResultMetadata(result, {
            source: 'live-network',
            persistence: stored.then((answer) => answer?.revision),
            ...(channelCommit
              ? { channelCommit: stored.then((answer) => answer?.channel) }
              : {}),
            ...(typeof requestedAt === 'number' ? { requestedAt } : {}),
          });
        } else if (op.kind === 'mutation') {
          const attempt = queueAttemptOf(op);
          if (attempt) return await mutationQueue.settle(result, attempt);

          const optimistic = optimisticContextOf(op);
          const parent = mutationTraceParentOf(op);
          let settled = result;
          // A write that committed without some of its rows still applies
          // the rows and deletions it returned.
          if (serverCommitted(result)) {
            // Callers that skip their own reads rely on the rows reaching
            // the cache; a failed write or deletion says so.
            const cacheEffectsApplied = parent
              ? await applyTracedMutationCacheEffects(result, parent)
              : await applyUntracedMutationCacheEffects(result);
            settled = withResultMetadata(result, {
              source: 'live-network',
              cacheEffectsApplied,
            });
          }
          if (optimistic) {
            return withOptimisticMutationDisposition(settled, {
              kind: serverCommitted(result)
                ? 'committed'
                : 'permanently-failed',
            });
          }
          return settled;
        }
        return output;
      }

      const cacheResults$ = pipe(
        shared,
        filter((op) => op.kind === 'query'),
        mergeMap((op) => {
          if (op.context.requestPolicy === 'network-only')
            owedRefetches.delete(op.key);
          // A contextless same-key revalidation shares the mounted reader's
          // scope and its reread rank.
          const mounted = activeOps.get(op.key)?.context;
          const types =
            op.context.externalCacheWriteTypes ??
            mounted?.externalCacheWriteTypes;
          const backgroundReader =
            op.context.backgroundReader ?? mounted?.backgroundReader;
          const operation =
            types === undefined && backgroundReader === undefined
              ? op
              : makeOperation('query', op, {
                  ...op.context,
                  ...(types === undefined
                    ? {}
                    : { externalCacheWriteTypes: types }),
                  ...(backgroundReader ? { backgroundReader } : {}),
                });
          if (!isHydrateOnly(operation))
            activeOps.set(operation.key, operation);
          return pipe(
            fromPromise(readThenRoute(operation)),
            mergeMap((result) =>
              result ? fromValue(result) : (empty as Source<OperationResult>)
            )
          );
        })
      );

      // Optimistic mutations are held after durable enqueue until the strict
      // queue runner claims them. Operations behind the head emit a queued
      // disposition unless their caller needs the head's network disposition.
      const mutationPrep$ = pipe(
        shared,
        filter((op) => op.kind === 'mutation'),
        mergeMap((op) =>
          pipe(
            fromPromise(prepareMutation(op)),
            mergeMap((result) =>
              result ? fromValue(result) : (empty as Source<OperationResult>)
            )
          )
        )
      );

      const passthrough$ = pipe(
        shared,
        filter((op) => op.kind !== 'query' && op.kind !== 'mutation'),
        tap((op) => {
          if (op.kind === 'subscription') {
            subscriptionGenerations.set(op.key, {});
          }
          if (op.kind === 'teardown') {
            mutationQueue.abandon(op.key);
            hydrationRequests.delete(op.key);
            subscriptionGenerations.delete(op.key);
            activeOps.delete(op.key);
            owedRefetches.delete(op.key);
            liveQueries.delete(op.key);
            documentReader.forget(op.key);
            queryStates.delete(op.key);
            affectedRereads.forget(op.key);
            host.teardown(op.key).catch(() => undefined);
          }
        })
      );

      const forwarded$ = pipe(
        merge([forwardQueue$, passthrough$]),
        forward,
        mergeMap((result) => fromPromise(writeThrough(result))),
        filter((result): result is OperationResult => result !== undefined)
      );

      if (!host.disabled) {
        mutationQueue.start();
      }
      const cleanups = [
        unsubscribePush,
        stopSettlements,
        mutationQueue.dispose,
      ];
      const stopRefetching = options.onUpdatesMissed?.(refetchActiveQueries);
      if (stopRefetching) cleanups.push(stopRefetching);
      if (!host.disabled) {
        cleanups.push(
          cacheSessionGeneration.onChanged(() => {
            if (!cacheSessionGeneration.state().paused) return;
            cacheGeneration += 1;
            for (const [key] of activeOps) {
              liveQueries.delete(key);
              documentReader.forget(key);
              const state = queryStates.get(key);
              if (state) {
                state.cacheReadVersion += 1;
                state.retainedReplacementFallback = undefined;
              }
            }
          })
        );
        // Includes BFCache restoration, even with no active query keys. The
        // host gates claims on initialization; durable leases still decide
        // which head is runnable after reconnecting.
        cleanups.push(
          host.onCacheGenerationChanged((change) => {
            cacheGeneration += 1;
            if (change.queue === 'reset') mutationQueue.resetStorage();
            liveQueries.clear();
            documentReader.clear();
            mutationQueue.wake();
          })
        );
        // A host that was paused let the queue's poll lapse.
        if (host.onOwnerReady)
          cleanups.push(host.onOwnerReady(mutationQueue.wake));
        if (typeof addEventListener === 'function') {
          addEventListener('online', mutationQueue.wake);
          cleanups.push(() =>
            removeEventListener('online', mutationQueue.wake)
          );
        }
      }
      const dispose = () => {
        for (const cleanup of cleanups.splice(0)) cleanup();
        options.signal?.removeEventListener('abort', dispose);
      };
      options.signal?.addEventListener('abort', dispose, { once: true });
      return pipe(
        merge([affectedResults$, cacheResults$, mutationPrep$, forwarded$]),
        tap(refetchOwed),
        map((result) => {
          if (
            result.operation.kind !== 'query' ||
            isHydrateOnly(result.operation) ||
            !activeOps.has(result.operation.key)
          )
            return result;
          const current = liveQueries.get(result.operation.key);
          // As with persistence, a failed network response (partial nulls or
          // no data at all) is not authoritative: mounted readers keep the view
          // they hold and later results keep updating it. Cache reads still
          // apply when they carry that failure's error.
          if (
            current &&
            result.error !== undefined &&
            normalizedCacheResultMetadata(result)?.source === 'live-network'
          ) {
            const liveResult = withKeptLiveQueryData(
              { ...result },
              current.view.data
            );
            liveQueries.set(result.operation.key, {
              view: current.view,
              result: liveResult,
            });
            return liveResult;
          }
          if (
            !isQueryObject(result.data) ||
            !supportsStoreReconciliation(result.data)
          ) {
            liveQueries.delete(result.operation.key);
            return result;
          }
          const view =
            current?.view ??
            new LiveQuery(result.data, queryShape(result.operation.query));
          if (current) view.replace(result.data);
          const liveResult = withLiveQueryData({ ...result }, view.data);
          liveQueries.set(result.operation.key, { view, result: liveResult });
          return liveResult;
        }),
        onEnd(dispose)
      );
    };
  };
}
