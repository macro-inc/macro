import {
  type NetworkRevalidation,
  registerNetworkRevalidation,
} from '@graphql-cache/exchange/network-revalidation-exchange';
import type { TraceContext } from '@macro-inc/observability';
import type { Client } from '@urql/core';
import { type Accessor, createMemo, onCleanup } from 'solid-js';
import { lastSendOrder } from './send-order';
import { TRACE_PARENT_CONTEXT_KEY } from './trace-parent-exchange';
import type { UrqlInfiniteQueryRefetchOptions } from './types';

type PagedQuery = {
  refetch(options: UrqlInfiniteQueryRefetchOptions): Promise<unknown>;
  /** `UrqlInfiniteQueryResult.readSince`. */
  readSince(order: number, signal?: AbortSignal): Promise<'read' | 'unread'>;
};

/** Reads a write starts, the first included, before it gives up on the list. */
const READ_ATTEMPTS = 3;

type PagedNetworkRevalidationOptions = {
  /** The client the list reads through. */
  client: Accessor<Client>;
  /**
   * Identifies the chain (its first-page input). A new value the list reads
   * gets a new owner; a list that comes back to its chain without reading
   * another keeps the owner, and with it the pages it loaded.
   */
  chain: Accessor<unknown>;
  /** Whether the list reads the network now (enabled and not paused). */
  reads: Accessor<boolean>;
  /** Runs as each read starts, for state that read replaces. */
  before?: () => void;
};

/**
 * The owner that reads a paged query's loaded pages again in cursor order
 * after a committed write without the cache (`networkRevalidationExchange`).
 * Put it in every page's context. An owner is gone once its chain is no longer
 * the list's current one, so a page key the list has left and another reader
 * still holds is re-sent for that reader. The owner is also registered with
 * the client, which reaches it when urql joined the list's operations onto
 * another list's.
 *
 * A write is read once every page shows the network's answer to a request
 * sent after it committed. A pagination reset can cancel the owner's read,
 * before it went out or after, and a cache that comes back can answer the
 * list with rows from before the write; the owner then reads again, up to
 * `READ_ATTEMPTS` reads, and no longer once the exchange stops waiting. A
 * list that stops reading (paused or disabled) resolves 'stopped': the
 * exchange then reports the write unread, though the list reads again as it
 * resumes.
 */
export function createPagedNetworkRevalidation(
  query: () => PagedQuery,
  options: PagedNetworkRevalidationOptions
): Accessor<NetworkRevalidation> {
  let disposed = false;
  onCleanup(() => {
    disposed = true;
  });
  // Only a changed value starts a new chain, not a recomputed equal one.
  const chain = createMemo(options.chain);
  // The chain the list last read. A disabled list's input can follow the
  // view elsewhere (another tab) and come back; its pages wait, disabled,
  // under the owner in their context, and a new owner would discard them.
  const readChain = createMemo<{ chain: unknown } | undefined>(
    (previous) =>
      !previous || options.reads() ? { chain: chain() } : previous,
    undefined,
    { equals: (a, b) => a?.chain === b?.chain }
  );
  const owner: Accessor<NetworkRevalidation> = createMemo(() => {
    const ownChain = readChain()?.chain;
    const self: NetworkRevalidation = {
      // While the list is away from its chain, the exchange re-sends the
      // chain's pages for any other reader; the list's pages add the owner
      // back as they read again.
      gone: () => disposed || owner() !== self || chain() !== ownChain,
      active: () => !self.gone() && options.reads(),
      revalidate: async (trace, signal) => {
        if (!self.active()) return 'stopped';
        options.before?.();
        const reread = whileReading(trace);
        try {
          // Only an answer to a later send follows the write: a refetch
          // already running may have read before it committed.
          const asked = lastSendOrder();
          for (let attempt = 1; ; attempt += 1) {
            if (signal?.aborted) return;
            // A stopped list keeps its pages and reads as it resumes, which
            // may be after the write settles.
            if (!self.active()) return 'stopped';
            // A failed read rejects, so the write is not reported as read
            // again.
            await query().refetch({
              requestPolicy: 'network-only',
              fresh: true,
              throwOnError: true,
              signal,
              context: { [TRACE_PARENT_CONTEXT_KEY]: reread.context },
            });
            if ((await query().readSince(asked, signal)) === 'read') return;
            if (attempt === READ_ATTEMPTS) {
              throw new Error('the list was reset before it read again');
            }
          }
        } finally {
          reread.end();
        }
      },
    };
    onCleanup(registerNetworkRevalidation(options.client(), self));
    return self;
  });
  return owner;
}

/**
 * The trace each page a reread sends joins, though it sends after awaits that
 * lose the browser's context. A page keeps this context after the reread, so
 * a later send of it, outside the write, joins nothing.
 */
export function whileReading(trace: TraceContext): {
  context: TraceContext;
  end(): void;
} {
  let reading = true;
  return {
    context: { run: (work) => (reading ? trace.run(work) : work()) },
    end: () => {
      reading = false;
    },
  };
}
