import { fireAndForget } from '@core/util/fireAndForget';
import {
  type Span,
  Telemetry,
  type TraceContext,
} from '@macro-inc/observability';
import {
  type Client,
  type Exchange,
  getOperationName,
  makeOperation,
  type Operation,
  type OperationResult,
} from '@urql/core';
import { ResultAsync } from 'neverthrow';
import {
  empty,
  fromPromise,
  fromValue,
  makeSubject,
  map,
  merge,
  mergeMap,
  pipe,
} from 'wonka';
import {
  firstRequestIn,
  mutationTraceParentOf,
  TRACE_PARENT_CONTEXT_KEY,
} from '../../urql-solid/trace-parent-exchange';
import { committedWithMissingRows } from './effect-errors';
import { optimisticMutationDispositionOf } from './optimistic';

/** A paged list's own read of its loaded pages, in cursor order. */
export type NetworkRevalidation = {
  /** Reads the list again, starting after the write committed. Its requests
   * join `trace`, the span of the exchange's reread, while the exchange waits
   * for it; `signal` aborts once it stops waiting, and no read may start for
   * the write after that. It resolves `'stopped'` when the list stopped
   * reading before it read the write (the write is then unread), and rejects
   * when a read failed. */
  revalidate: (trace: TraceContext, signal?: AbortSignal) => Promise<unknown>;
  /** The list reads the network now. One that doesn't (paused) is skipped,
   * and keeps its pages. */
  active: () => boolean;
  /** The list has left these pages (unmounted, or moved to another chain);
   * the exchange then re-sends them for any other reader. */
  gone: () => boolean;
};

const CLIENT_OWNERS = new WeakMap<Client, Set<NetworkRevalidation>>();
// Each committed result the exchange read again for: whether every read succeeded.
const REVALIDATED = new WeakMap<OperationResult, boolean>();
// Committed results answered before the exchange read the queries again:
// whether every read behind the answer succeeded.
const READ_AFTER_ANSWER = new WeakMap<OperationResult, Promise<boolean>>();

/**
 * Whether the exchange read the mounted queries again before this mutation
 * result settled; a caller that would read them itself then skips that read.
 */
export function networkRevalidated(result: OperationResult): boolean {
  return REVALIDATED.get(result) === true;
}

/**
 * Whether the exchange read the mounted queries again for this committed
 * result and a read failed or timed out, or a list stopped reading before it
 * read the write. The lists it was to read may be stale even when a durable
 * queue committed the write.
 */
export function networkRevalidationIncomplete(
  result: OperationResult
): boolean {
  return REVALIDATED.get(result) === false;
}

/**
 * The exchange's read of the mounted queries behind this committed result,
 * when it answered first: true once every read succeeded. A caller that would
 * read them itself waits for it and reads only when it is false.
 */
export function networkRevalidationAfterAnswer(
  result: OperationResult
): Promise<boolean> | undefined {
  return READ_AFTER_ANSWER.get(result);
}

/**
 * Registers a list's owner with the client it reads through, so the list is
 * read again after a write even when urql joined its first request onto
 * another list's: that list's operation, and its context, never reach the
 * exchange. Returns the unregister function.
 */
export function registerNetworkRevalidation(
  client: Client,
  owner: NetworkRevalidation
): () => void {
  const owners = CLIENT_OWNERS.get(client) ?? new Set();
  owners.add(owner);
  CLIENT_OWNERS.set(client, owners);
  return () => {
    owners.delete(owner);
  };
}

declare module '@urql/core' {
  interface OperationContext {
    /** Reads this query again together with the queries it pages with. A
     * paged list sets it on every page: re-sending each page with its old
     * cursor would duplicate or drop the rows at a boundary the write moved.
     * The exchange calls each active owner once per write. */
    networkRevalidation?: NetworkRevalidation;
    /** A batch caller will refresh its affected readers once after the batch. */
    deferNetworkRevalidation?: boolean;
    /**
     * Leaves the query out of mutation revalidation: a read whose answers the
     * cache reconciles itself (a by-ID read gone direct), which a mutation
     * would otherwise send again and wait for.
     */
    skipNetworkRevalidation?: boolean;
    /** The write answers before the mounted queries read again; the exchange
     * reads them behind the answer instead of holding it. */
    networkRevalidationAfterAnswer?: boolean;
  }
}

const REQUEST_CONTEXT_KEY = '__macroNetworkRevalidationRequest';
const REVALIDATION_WAIT_MS = 15_000;

/** What an owner's re-read for one write came to. */
type OwnerOutcome = 'read' | 'stopped' | 'failed' | 'timed_out';

/** Waits for an owner's own re-read, at most as long as for one query, though
 * the owner reads its pages one after another. A failed read is the reader's
 * to show; it never fails the write. */
async function revalidateOwner(
  owner: NetworkRevalidation,
  trace: TraceContext
): Promise<OwnerOutcome> {
  let timer: ReturnType<typeof setTimeout> | undefined;
  const expired = new Promise<'timed_out'>((resolve) => {
    timer = setTimeout(() => resolve('timed_out'), REVALIDATION_WAIT_MS);
  });
  const waiting = new AbortController();
  const read = async () =>
    (await owner.revalidate(trace, waiting.signal)) === 'stopped'
      ? ('stopped' as const)
      : ('read' as const);
  const outcome = await ResultAsync.fromPromise(
    Promise.race([read(), expired]),
    () => 'failed' as const
  );
  clearTimeout(timer);
  // An owner still reading past the wait starts no further read for it.
  waiting.abort();
  return outcome.isOk() ? outcome.value : outcome.error;
}

function recordOutcomes(span: Span, outcomes: readonly OwnerOutcome[]): void {
  span.setAttr('revalidation.lists', outcomes.length);
  span.setAttr(
    'revalidation.lists_stopped',
    outcomes.filter((outcome) => outcome === 'stopped').length
  );
  span.setAttr(
    'revalidation.lists_failed',
    outcomes.filter((outcome) => outcome === 'failed').length
  );
  span.setAttr(
    'revalidation.lists_timed_out',
    outcomes.filter((outcome) => outcome === 'timed_out').length
  );
}

/**
 * Keeps mounted queries current when the normalized cache is unavailable.
 * Successful mutations wait for fresh query results before settling, so UI
 * optimism hands off to server data instead of exposing the pre-save snapshot.
 * The healthy cache path does no revalidation: its record updates remain local.
 */
export function networkRevalidationExchange(
  enabled: () => boolean = () => true
): Exchange {
  return ({ client, forward }) => {
    let requestId = 0;
    const queries = new Map<
      number,
      { operation: Operation; requestId: number }
    >();
    // The latest tracked send of each key, kept through a skipped send of it:
    // a write waiting for that send settles on its answer, which the skipped
    // send's reader no longer shows.
    const latestTracked = new Map<number, number>();
    const waiters = new Map<number, Set<(read: boolean) => void>>();
    // The lists reading each query key. A key with one never gets its old
    // operation re-sent: its lists read it again in cursor order.
    const owners = new Map<number, Set<NetworkRevalidation>>();
    // Keys whose request has not answered yet.
    const inFlight = new Set<number>();
    const refreshes = makeSubject<Operation>();

    function track(operation: Operation): Operation {
      if (operation.kind === 'teardown') {
        queries.delete(operation.key);
        latestTracked.delete(operation.key);
        owners.delete(operation.key);
        // No reader is left to show a stale result.
        finish(operation.key, true);
      }
      if (operation.kind !== 'query') return operation;
      if (operation.context.skipNetworkRevalidation) {
        // An earlier send of the key is no longer the one its reader shows.
        queries.delete(operation.key);
        owners.delete(operation.key);
        return operation;
      }
      inFlight.add(operation.key);
      const owner = operation.context.networkRevalidation;
      if (owner) {
        const keyOwners = owners.get(operation.key) ?? new Set();
        // Another reader can keep the key from ever tearing down, and each
        // owner holds its whole list: drop the lists that are gone.
        for (const previous of keyOwners) {
          if (previous.gone()) keyOwners.delete(previous);
        }
        keyOwners.add(owner);
        owners.set(operation.key, keyOwners);
      }
      const authorization = operation.context.queryAuthorization;
      const id = ++requestId;
      const tagged = makeOperation('query', operation, {
        ...operation.context,
        [REQUEST_CONTEXT_KEY]: id,
        ...(authorization
          ? {
              queryAuthorization: {
                ...authorization,
                version: authorization.currentVersion(),
              },
            }
          : {}),
      });
      queries.set(operation.key, { operation: tagged, requestId: id });
      latestTracked.set(operation.key, id);
      return tagged;
    }

    function finish(key: number, read: boolean): void {
      inFlight.delete(key);
      const pending = waiters.get(key);
      waiters.delete(key);
      for (const resolve of pending ?? []) resolve(read);
    }

    /** Whether every query and list was read again. */
    async function refreshQueries(span: Span): Promise<boolean> {
      const revalidations = new Set<NetworkRevalidation>();
      // Includes lists whose operations urql joined onto another list's.
      for (const owner of CLIENT_OWNERS.get(client) ?? []) {
        if (owner.active()) revalidations.add(owner);
      }
      const pending = [...queries.values()].flatMap(({ operation }) => {
        // Explicit cache-only readers must never cause a network request.
        if (operation.context.requestPolicy === 'cache-only') return [];
        const keyOwners = owners.get(operation.key);
        for (const owner of keyOwners ?? []) {
          // A list that is gone leaves its pages to any other reader.
          if (owner.gone()) keyOwners?.delete(owner);
        }
        if (keyOwners?.size) {
          for (const owner of keyOwners) {
            if (owner.active()) revalidations.add(owner);
          }
          // urql joins a list's read of a key onto its request in flight,
          // which may have started before the write: send that one again.
          if (!inFlight.has(operation.key)) return [];
        }
        const settled = new Promise<boolean>((resolve) => {
          let queryWaiters = waiters.get(operation.key);
          if (!queryWaiters) {
            queryWaiters = new Set();
            waiters.set(operation.key, queryWaiters);
          }
          const pending = queryWaiters;
          const complete = (read: boolean) => {
            clearTimeout(timer);
            pending.delete(complete);
            if (pending.size === 0 && waiters.get(operation.key) === pending) {
              waiters.delete(operation.key);
            }
            resolve(read);
          };
          // A stalled unrelated query must not hold a confirmed mutation (or
          // the next edit in its serialization scope) indefinitely. Its fetch
          // can still reconcile subscribers after this wait expires.
          const timer = setTimeout(() => complete(false), REVALIDATION_WAIT_MS);
          pending.add(complete);
        });
        const refresh = track(
          makeOperation('query', operation, {
            ...operation.context,
            requestPolicy: 'network-only',
            // Joins this span's trace for this send only: the operation is
            // kept and may be sent again later, outside this write.
            [TRACE_PARENT_CONTEXT_KEY]: firstRequestIn(span),
          })
        );
        // Client.reexecuteOperation deduplicates a query whose first request is
        // still pending. Cancel only the downstream request, preserving mounted
        // subscribers, and dispatch a new request after the successful write.
        refreshes.next(makeOperation('teardown', operation));
        refreshes.next(refresh);
        return [settled];
      });
      span.setAttr('revalidation.queries_resent', pending.length);
      // A paged list that outlasts the wait sends its pages outside the span.
      let waiting = true;
      const trace: TraceContext = {
        run: (work) => (waiting ? span.run(work) : work()),
      };
      const [reads, outcomes] = await Promise.all([
        Promise.all(pending),
        Promise.all(
          [...revalidations].map((owner) => revalidateOwner(owner, trace))
        ),
      ]);
      waiting = false;
      recordOutcomes(span, outcomes);
      return (
        reads.every(Boolean) && outcomes.every((outcome) => outcome === 'read')
      );
    }

    return (operations$) =>
      pipe(
        merge([pipe(operations$, map(track)), refreshes.source]),
        forward,
        mergeMap((result) => {
          const { operation } = result;
          if (operation.kind === 'query') {
            // A skipped query's answer always reaches its reader, and is no
            // answer to a tracked send of its key that a write waits for.
            if (operation.context.skipNetworkRevalidation)
              return fromValue(result);
            const answered = !result.stale && !result.hasNext;
            const id = operation.context[REQUEST_CONTEXT_KEY];
            // A write waits for the key's latest tracked send, in fallback or
            // not: the cache can come back while it waits, and a skipped
            // send can have taken the key's reader since.
            if (answered && latestTracked.get(operation.key) === id)
              finish(operation.key, !result.error);
            // In fallback, only the key's latest send reaches its reader.
            if (enabled() && queries.get(operation.key)?.requestId !== id)
              return empty;
          }
          if (
            operation.kind !== 'mutation' ||
            !enabled() ||
            result.hasNext ||
            operation.context.deferNetworkRevalidation
          )
            return fromValue(result);
          // The reads run after the response, outside the write's span: they
          // join the trace its caller named.
          const parent = mutationTraceParentOf(operation);
          const revalidate = () =>
            parent ? parent.run(revalidateIn) : revalidateIn();
          const revalidateIn = () =>
            Telemetry.span(
              'graphql.mutation.network_revalidation',
              async (span) => {
                span.setAttr(
                  'graphql.operation.name',
                  getOperationName(operation.query) ?? 'unknown'
                );
                const complete = await refreshQueries(span);
                span.setAttr('revalidation.complete', complete);
                return complete;
              }
            );
          const disposition = optimisticMutationDispositionOf(result);
          // A write that committed but could not return all its rows is read
          // for like any committed write; its caller still sees the error.
          const rowsMissing = committedWithMissingRows(result);
          if (result.data == null || (result.error && !rowsMissing)) {
            // A write whose response was lost may still have committed, so
            // the queries are read again, without holding back its error.
            if (result.error?.networkError)
              fireAndForget(
                revalidate(),
                'graphql.mutation.network_revalidation'
              );
            return fromValue(result);
          }
          if (disposition && disposition.kind !== 'committed')
            return fromValue(result);
          if (operation.context.networkRevalidationAfterAnswer) {
            READ_AFTER_ANSWER.set(
              result,
              revalidate().catch(() => false)
            );
            return fromValue(result);
          }
          async function refreshBeforeSettling() {
            // A caller may skip its own read only if every one succeeded.
            REVALIDATED.set(result, await revalidate());
            return result;
          }
          return fromPromise(refreshBeforeSettling());
        })
      );
  };
}
