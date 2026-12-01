import type { TraceContext } from '@macro-inc/observability';
import { until } from '@solid-primitives/promise';
import type { OperationResult } from '@urql/core';
import {
  type Accessor,
  batch,
  createComputed,
  createEffect,
  createMemo,
  createRoot,
  createSignal,
  getOwner,
  onCleanup,
  runWithOwner,
  untrack,
} from 'solid-js';
import { keepsLiveQueryView } from '../../../graphql-cache/exchange/live-query';
import { normalizedCacheResultMetadata } from '../../../graphql-cache/exchange/normalized-cache-exchange';
import { whileReading } from '../../../urql-solid/paged-network-revalidation';
import { lastSendOrder, sendOrderOf } from '../../../urql-solid/send-order';
import { firstRequestIn } from '../../../urql-solid/trace-parent-exchange';
import type { ReadSurface } from '../../cache-read';
import { createCacheReadPolicy } from '../../cache-read-policy';
import type { GraphqlSoupRefreshOutcome } from './active-queries';
import {
  type EntityHydration,
  type FirstPageInput,
  hydrationSource,
  nextEntityHydration,
  type ReadChain,
  sameChain,
} from './by-id-read';
import type { PredicateQueryStatus } from './create-predicate-query';
import type { SoupEntityRef } from './entity-input';

type ByIdReadOptions = {
  scope: Accessor<FirstPageInput | undefined>;
  /** The records a by-ID read looks up; undefined for a list read. */
  entities: Accessor<readonly SoupEntityRef[] | undefined>;
  /** The read may reach the server: enabled, not local-only, not paused. */
  canFetch: Accessor<boolean>;
  /**
   * The cache generation, which a reset or a new host advances. Each advance
   * comes with `reset()`, so reading it untracked is enough.
   */
  generation: () => number;
};

/** What the cache shows a by-ID read, for deciding which records it lacks. */
type CacheView = {
  enabled: Accessor<boolean>;
  /** Server pages are loading, continuing or failed: the chain must hold. */
  holding: Accessor<boolean>;
  readable: Accessor<boolean>;
  status: Accessor<PredicateQueryStatus>;
  /** Keys of the records on screen. */
  known: Accessor<ReadonlySet<string>>;
  /** Keys of the records the cache's own answer has a row for. */
  held: Accessor<ReadonlySet<string>>;
};

/**
 * How many reads an explicit refresh makes, at most, while resets, scope
 * changes and stops keep cancelling them.
 */
const REFRESH_ATTEMPTS = 3;

/** Waits for a refresh to end, however it ends: its failure is its caller's. */
const stepEnded = async (step: Promise<unknown> | undefined) => {
  try {
    await step;
  } catch {
    // The refresh that waits reads again whatever this one's outcome.
  }
};

/**
 * How one read of an explicit refresh ended: `replaced` if a reset replaced
 * its chain or its pages, the reader stopped and read again, or the reader
 * moved to another scope; the refresh then reads again.
 */
type RefreshStep = GraphqlSoupRefreshOutcome | 'replaced';

/** The latest refresh that has not ended, and how it ends. */
type PendingRefresh = {
  input: FirstPageInput;
  /** The last refresh asked for when it started: those share its read. */
  startedAt: number;
  step?: Promise<RefreshStep>;
};

/** A page's cursor: `null` for the first page. */
type PageCursor = string | null;

/**
 * One read of a chain's refresh, while it reads: for each page, by index
 * and then cursor, the order (`send-order.ts`) of the request whose answer
 * the page shows now, 0 for one no observer sent or one with errors. The
 * page is answered once that request went out after `since`, the latest
 * send when the refresh was asked for. An answer to a request already out
 * then, its own or another reader's of the same key, which urql hands this
 * read too, counts for nothing, and arriving after a newer one it takes
 * that page's answer away. A page a changed cursor replaces keeps its own
 * count: what it is handed as it retires is not the replacement's answer.
 * Each stop cancels every request in flight, so the count starts again
 * from nothing, from the latest send at the stop. A resumed reader sends
 * all of its pages at once, so they can answer in any order.
 */
type Reread = {
  since: number;
  answered: Map<number, Map<PageCursor, number>>;
};

/**
 * The cursor of each page the read holds after a refetch, and the latest
 * send as it began.
 */
type Refetched = { pages: readonly PageCursor[]; from: number };

/** What an explicit refresh needs of the read's query. */
type RefreshQuery = {
  /**
   * Reads the pages again, after any refetch already out; resolves with the
   * cursors of the pages the read holds and the latest send as its own
   * refetch began, or `cancelled` if a pagination reset cancelled it, which
   * settles it at once on the pages the reset kept.
   */
  refetch: () => Promise<Refetched | 'cancelled'>;
  /** The read's pages have settled, loaded or failed. */
  settled: () => boolean;
  /** A request of the read is out. */
  fetching: () => boolean;
  /** The order of the read's latest request (`send-order.ts`). */
  lastSent: () => number;
  error: () => Error | undefined;
  /** The query reads its pages: enabled, and a direct read not paused. */
  enabled: () => boolean;
  /** The cursor of each page the read holds. */
  pages: () => readonly PageCursor[];
};

/**
 * Watches whether `query` stops reading, even for a moment: a stop cancels
 * its requests in flight, so what they settle on is not an answer.
 */
const watchStops = (query: RefreshQuery, onStop: () => void) =>
  createRoot((dispose) => {
    let stopped = false;
    createComputed(() => {
      if (query.enabled()) return;
      stopped = true;
      onStop();
    });
    return { stopped: () => stopped, dispose };
  });

/**
 * Which chain of server pages a Soup read follows. A list read always has its
 * first page. A by-ID read shows one source's whole answer at a time. It
 * waits for the cache to say which records it lacks, and reads the server
 * directly if the cache misses its deadline (`createCacheReadPolicy`). The
 * direct pages show until the cache of the current generation answers; from
 * then on only the cache's answer shows, and the records it lacks are read
 * through the cache, as when the cache answers first.
 */
export function createByIdRead({
  scope,
  entities,
  canFetch,
  generation,
}: ByIdReadOptions) {
  const owner = getOwner();
  const byId = () => entities() !== undefined;
  const [entityHydration, setEntityHydration] = createSignal<EntityHydration>();
  // Advanced by each reset: `generation` is a plain read, not a signal.
  const [resets, setResets] = createSignal(0);
  // Each explicit refresh of a direct chain still reading.
  const rereading = new Set<Reread>();
  // Counts the refreshes asked for, and the latest refresh that has not
  // ended: one asked before it started waits for it, then reads again.
  let refreshAsks = 0;
  let pendingRefresh: PendingRefresh | undefined;
  // A refresh waiting when the read ends returns: nothing shows its answer.
  let ended = false;
  onCleanup(() => {
    ended = true;
  });
  // The round in which the cache's status last changed. A reset can reach
  // this read before the cache drops its previous answer, which says nothing
  // of the new generation; generation listeners all run in one dispatch.
  const statusRound = (status: Accessor<PredicateQueryStatus>) =>
    createMemo(() => {
      status();
      return untrack(resets);
    });
  const hydrated = () => {
    const hydration = entityHydration();
    return hydration &&
      hydration.scope === scope() &&
      hydration.generation === generation()
      ? hydration
      : undefined;
  };
  const surface = (): ReadSurface => (byId() ? 'soup-by-id' : 'soup-list');
  const readPolicy = createCacheReadPolicy({
    surface,
    scope,
    waiting: () => byId() && canFetch() && !hydrated(),
  });
  const readChain = createMemo(
    (): ReadChain | undefined => {
      const input = scope();
      if (!input) return;
      if (!byId()) return { input, direct: false };
      // Once the cache has answered, only its answer shows.
      const hydration = hydrated();
      if (hydration) return hydration.chain;
      const direct = readPolicy.direct();
      return direct?.status === 'reading' || direct?.status === 'landed'
        ? { input, direct: true }
        : undefined;
    },
    undefined,
    { equals: sameChain }
  );
  const landedDirect = createMemo(() => {
    const direct = readPolicy.direct();
    return direct?.status === 'landed' ? direct : undefined;
  });
  // A direct read's span while it is in flight; a request sent after it
  // ended (a refresh, a later page) must not join a finished trace.
  const directTrace: TraceContext = {
    run(work) {
      const direct = untrack(readPolicy.direct);
      return direct?.status === 'reading' ? direct.span.run(work) : work();
    },
  };
  /**
   * How a refresh of `input` ends once the read has left it: `answered` if
   * the read ended, which no caller waits for; `unanswered` if it reads
   * nothing now, as a reader that stopped (it is not enabled then, and one
   * that reads again before a strict pass ends fails it); `replaced` if it
   * reads another scope, which the refresh then reads; undefined while it
   * still reads `input`.
   */
  const leftScope = (input: FirstPageInput): RefreshStep | undefined => {
    if (ended) return 'answered';
    const current = scope();
    if (current === input) return;
    return current === undefined ? 'unanswered' : 'replaced';
  };
  /**
   * Waits for the reader's read of `input` along `through` to be `done`,
   * by default settled. `answered` once it is, or the reader ended;
   * `unanswered` if the reader stopped reading first, which cancelled the
   * request; `replaced` if a reset replaced the chain or the reader moved to
   * another scope. A reader that stops and reads again at once is still
   * waited for: its own read answers.
   */
  const awaitRead = async (
    input: FirstPageInput,
    through: ReadChain | undefined,
    query: RefreshQuery,
    done: () => boolean = query.settled
  ): Promise<RefreshStep> => {
    for (;;) {
      try {
        await runWithOwner(owner, () =>
          until(
            () =>
              scope() !== input ||
              readChain() !== through ||
              done() ||
              !query.enabled()
          )
        );
      } catch (error) {
        // The wait ends with the read's owner.
        if (ended) return 'answered';
        throw error;
      }
      const left = leftScope(input);
      if (left) return left;
      if (readChain() !== through) return 'replaced';
      if (done()) break;
      if (!query.enabled()) return 'unanswered';
    }
    const error = query.error();
    if (error) throw error;
    return 'answered';
  };
  /**
   * Whether the read's requests sent after `since` have all ended, or its
   * pages settled: a request can end with no answer, which leaves a chain
   * with no pages unsettled, and can end before the wait first looks.
   */
  const readSince = (query: RefreshQuery, since: number) => () =>
    query.settled() || (query.lastSent() > since && !query.fetching());
  /**
   * A fully cached lookup still participates in explicit refreshes: it reads
   * its records through the cache, in a chain whose first request is the
   * refresh's own, and the wait ends with that request. That request joins the
   * refresh's trace if it is sent before the refresh settles.
   */
  const refreshCached = async (
    input: FirstPageInput,
    query: RefreshQuery,
    trace: TraceContext | undefined
  ): Promise<RefreshStep> => {
    const reread: Reread = { since: lastSendOrder(), answered: new Map() };
    rereading.add(reread);
    const reading = trace && whileReading(trace);
    try {
      setEntityHydration({
        scope: input,
        generation: generation(),
        entities: entities() ?? [],
        chain: { input, direct: false, generation: generation() },
        via: hydrated()?.via ?? 'no-cache',
        trace: reading ? firstRequestIn(reading.context) : undefined,
      });
      // Starting the read can end the reader at once (a consumer that drops
      // it while it fetches); nothing would then end the wait.
      if (ended) return 'answered';
      const step = await awaitRead(
        input,
        readChain(),
        query,
        readSince(query, reread.since)
      );
      if (step !== 'answered' || ended) return step;
      return answeredAll(reread, query.pages(), reread.since)
        ? 'answered'
        : 'unanswered';
    } finally {
      reading?.end();
      rereading.delete(reread);
    }
  };
  /**
   * Each of the pages the read holds, at these `cursors`, shows a whole
   * answer to a request sent after `after`.
   */
  const answeredAll = (
    reread: Reread,
    cursors: readonly PageCursor[],
    after: number
  ) =>
    cursors.length > 0 &&
    cursors.every(
      (cursor, pageIndex) =>
        (reread.answered.get(pageIndex)?.get(cursor) ?? 0) > after
    );
  /**
   * The page at `pageIndex` and `cursor` shows the answer to the request
   * sent `order`th, an older one too, or 0: one with errors, which is no
   * whole answer.
   */
  const countAnswer = (
    pageIndex: number,
    cursor: PageCursor,
    order: number
  ) => {
    for (const reread of rereading) {
      const page = reread.answered.get(pageIndex) ?? new Map();
      page.set(cursor, order);
      reread.answered.set(pageIndex, page);
    }
  };
  /**
   * Reads the chain's pages again. A reset that replaces a by-ID chain or the
   * read's pages while it reads, or a move to another scope, replaces the
   * step, which then reads again. A stop cancels the refetch; a reader that
   * reads again at once answers with its own read.
   */
  const rereadChain = async (
    input: FirstPageInput,
    chain: ReadChain | undefined,
    query: RefreshQuery
  ): Promise<RefreshStep> => {
    // A read already out when this was asked for answers nothing here.
    const reread: Reread = { since: lastSendOrder(), answered: new Map() };
    rereading.add(reread);
    // A stop cancels every request in flight, so what it settled on is no
    // answer: only what answers requests sent after it counts.
    const stops = watchStops(query, () => {
      reread.since = lastSendOrder();
      reread.answered.clear();
    });
    try {
      const refetched = await query.refetch();
      const cancelled = stops.stopped();
      const left = leftScope(input);
      if (left) return left;
      if (byId() && readChain() !== chain) return 'replaced';
      // A pagination reset cancelled it, perhaps before it went out: the
      // pages it settled on are the ones the reset kept.
      if (refetched === 'cancelled') return 'replaced';
      if (cancelled) {
        // Stopping cancelled the refetch, so what it settled on is no
        // answer: the resumed reader's own read of its pages is, if the
        // server answers each of them in full.
        if (!query.enabled()) return 'unanswered';
        const step = await awaitRead(
          input,
          chain,
          query,
          readSince(query, reread.since)
        );
        if (step !== 'answered' || ended) return step;
        return answeredAll(reread, query.pages(), reread.since)
          ? 'answered'
          : 'unanswered';
      }
      // A refetch whose request ended without the whole answer to every
      // page settles on the pages it kept: that is no answer, and a strict
      // caller must not take it for one. Each page must show an answer to
      // the refetch's own run: one that ran first and went out after this
      // was asked (another write's reread, which this one waited for) read
      // a chain the refresh's own pages can since have moved away from.
      const after = Math.max(reread.since, refetched.from);
      return answeredAll(reread, refetched.pages, after)
        ? 'answered'
        : 'unanswered';
    } finally {
      stops.dispose();
      rereading.delete(reread);
    }
  };
  /**
   * A refresh asked for while an earlier one is out reads after it, as the
   * query's fresh refetch does: the earlier read may predate the write that
   * asked for this one.
   */
  const startedBefore = (askedAt: number) =>
    pendingRefresh !== undefined && pendingRefresh.startedAt < askedAt;
  const refreshesBefore = async (askedAt: number) => {
    while (startedBefore(askedAt)) await stepEnded(pendingRefresh?.step);
  };
  /**
   * Starts one read for a refresh, or joins the one that started after it was
   * asked for: the refreshes asked for while an earlier one was out share the
   * one read that starts after it, and end as it does.
   */
  const refreshStep = (
    input: FirstPageInput,
    query: RefreshQuery,
    trace: TraceContext | undefined
  ): Promise<RefreshStep> => {
    const started = pendingRefresh;
    // `refreshesBefore` waited out the ones started before this was asked.
    if (started?.step && started.input === input) return started.step;
    const pending: PendingRefresh = { input, startedAt: refreshAsks };
    pendingRefresh = pending;
    const chain = readChain();
    pending.step = (async () => {
      try {
        // An explicit list refresh rebuilds the cursor chain in order; the
        // notification queue observes isFetching and waits for this to end.
        return byId() && !chain
          ? await refreshCached(input, query, trace)
          : await rereadChain(input, chain, query);
      } finally {
        if (pendingRefresh === pending) pendingRefresh = undefined;
      }
    })();
    return pending.step;
  };

  return {
    surface,
    readChain,
    direct: readPolicy.direct,
    /** The direct read that answered and still shows, if one does. */
    landedDirect,
    /** The trace a direct read's requests join, which holds why it went direct. */
    directTrace,
    /** The trace of the refresh that started the cached lookup's chain, if one did. */
    refreshTrace: () => hydrated()?.trace,
    /** Forgets the cache's answer: a reset or a new host asks again. */
    reset: () =>
      batch(() => {
        setEntityHydration(undefined);
        setResets((count) => count + 1);
      }),
    /**
     * A page's result: a whole answer counts for a refresh reading it, and a
     * direct read's first page settles that read: an answer keeps its chain,
     * and a failure waits for the cache instead.
     */
    settlePage(
      chain: ReadChain | undefined,
      result: OperationResult,
      pageIndex: number,
      cursor: PageCursor
    ) {
      if (!chain) return;
      // Only a page's whole answer to its request: urql can emit a stale or
      // partial result first, a refresh cancelled after one read nothing
      // again, and the cache rereads a page a write changed. An answer with
      // errors that carries data is what the page shows now, and no answer,
      // unless the cache exchange kept the page's view through it.
      if (
        result.data &&
        !result.stale &&
        !result.hasNext &&
        !keepsLiveQueryView(result) &&
        normalizedCacheResultMetadata(result)?.source !==
          'affected-cache-reread'
      )
        countAnswer(
          pageIndex,
          cursor,
          result.error ? 0 : (sendOrderOf(result.operation) ?? 0)
        );
      if (!chain.direct || pageIndex !== 0) return;
      const direct = untrack(readPolicy.direct);
      if (direct?.status !== 'reading' || direct.scope !== chain.input) return;
      if (result.error) readPolicy.directFailed(direct);
      else if (result.data) readPolicy.directLanded(direct);
    },
    /**
     * An explicit refresh: reads the current source once, after any refresh
     * already out. The chain's pages from the server, or a fully cached
     * lookup's records through the cache. A reset or owner handoff that
     * replaces a by-ID read's chain, a pagination reset, a stop, or a move to
     * another scope cancels its request, and the cancelled request settles on
     * the old pages, so the refresh reads again, in the new generation or
     * scope: a caller waiting for the server's answer (a deletion guard) must
     * not be released before it.
     */
    async refresh(
      query: RefreshQuery,
      trace?: TraceContext
    ): Promise<GraphqlSoupRefreshOutcome> {
      refreshAsks += 1;
      const askedAt = refreshAsks;
      for (let attempt = 1; attempt <= REFRESH_ATTEMPTS; attempt += 1) {
        // Only a wait yields: a refresh with none sends its request at once.
        if (startedBefore(askedAt)) await refreshesBefore(askedAt);
        if (ended) return 'answered';
        const input = scope();
        if (input === undefined) return 'unanswered';
        const step = await refreshStep(input, query, trace);
        if (step !== 'replaced') return step;
      }
      throw new Error(
        'Soup refresh kept being replaced by resets, stops or scope changes'
      );
    },
    /**
     * Moves the chain to the records the cache says it lacks. The cache's own
     * answer replaces a landed direct read's pages; the records its answer
     * has no row for are then read through the cache.
     */
    followCache(cache: CacheView) {
      const round = statusRound(cache.status);
      createEffect(() => {
        const wanted = entities();
        const input = scope();
        if (!wanted || !input || !cache.enabled()) return;
        const current = hydrated();
        // Keep variables and continuation cursors fixed through success or retry.
        if (current && cache.holding()) return;
        // Wait for the cache's answer. Its deadline starts a direct read, and
        // the host bounds an owner read, after which the status is an error.
        const status = cache.status();
        const readable = cache.readable();
        if (readable && (status === 'idle' || status === 'loading')) return;
        // An answer from before a reset: the records on screen came from the
        // chain it replaced, so they say nothing of what the cache holds now.
        if (readable && round() !== resets()) return;
        const via = hydrationSource(readable, status);
        // A cache that failed, or that the read cannot reach, says nothing
        // a landed direct read's pages don't: they keep showing.
        const landed = landedDirect();
        if (landed && via !== 'cache') return;
        const next = nextEntityHydration({
          scope: input,
          generation: generation(),
          entities: wanted,
          current,
          // The direct pages on screen never reached the cache: what it
          // lacks is what its own answer has no row for.
          known: landed ? cache.held() : cache.known(),
          via,
        });
        if (!next) return;
        // Tracked: a direct read outranks anything but the cache's own
        // answer, so its failure hands the decision back to this one.
        readPolicy.direct();
        batch(() => {
          if (!current && !readPolicy.cacheAnswered(input, next.via)) return;
          setEntityHydration(next);
        });
      });
    },
  };
}
