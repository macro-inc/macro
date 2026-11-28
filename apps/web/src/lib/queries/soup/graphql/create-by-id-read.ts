import { fireAndForget } from '@core/util/fireAndForget';
import type { Span, TraceContext } from '@macro-inc/observability';
import { until } from '@solid-primitives/promise';
import type { OperationResult } from '@urql/core';
import type { ResultAsync } from 'neverthrow';
import {
  type Accessor,
  batch,
  createEffect,
  createMemo,
  createSignal,
  getOwner,
  on,
  onCleanup,
  runWithOwner,
  untrack,
} from 'solid-js';
import { unwrap } from 'solid-js/store';
import { anyAbortSignal } from '../../../core/util/abort-signal';
import { visibleTimeout } from '../../../graphql-cache/host/visible-timeout';
import type { GraphqlSoupItem } from '../../../service-clients/service-storage/graphql-soup';
import { type ReadSurface, recordCacheRead } from '../../cache-read';
import { createCacheReadPolicy } from '../../cache-read-policy';
import { createHiddenDeferral } from '../../visible-refresh';
import {
  type EntityHydration,
  type FirstPageInput,
  hydrationSource,
  nextEntityHydration,
  type ReadChain,
  sameChain,
} from './by-id-read';
import type { PredicateQueryStatus } from './create-predicate-query';
import {
  buildGraphqlEntitiesSoupInput,
  type SoupEntityRef,
  soupEntityRefKey,
} from './entity-input';
import type { CatchUpReadFailure } from './read-through-cache';
import { createDirectRecordChoice, soupItemKey } from './reconciliation';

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
};

/** How the cache catches up with a landed direct read. */
type CatchUpView = {
  status: Accessor<PredicateQueryStatus>;
  /**
   * The cache's answer: the keys it matches, and the rows it can show, which
   * leave out a key whose record it lacks or cannot select.
   */
  answer: Accessor<
    | { keys: readonly string[]; records: readonly { recordKey: string }[] }
    | undefined
  >;
  /** Keys of the records the direct read shows. */
  directKeys: Accessor<ReadonlySet<string>>;
  /**
   * Reads `input`'s pages through the cache, which keeps their records, in
   * `trace`; lands once they have, with the keys of the records the server
   * returned, or undefined if it had more pages than were read; fails with
   * why one did not land.
   */
  read: (
    input: FirstPageInput,
    pages: number,
    signal: AbortSignal,
    trace: TraceContext
  ) => ResultAsync<readonly string[] | undefined, CatchUpReadFailure>;
};

/**
 * How long a catch-up read may take, the cache's write included, in visible
 * time (a hidden page's cache is parked), before it counts as failed.
 */
export const CATCH_UP_DEADLINE_MS = 30_000;

const NO_KEYS: ReadonlySet<string> = new Set();
const NO_TICKS: ReadonlyMap<string, number> = new Map();

const sameKeys = (
  a: ReadonlySet<string> | undefined,
  b: ReadonlySet<string> | undefined
) =>
  a === b ||
  (a !== undefined &&
    b !== undefined &&
    a.size === b.size &&
    [...a].every((key) => b.has(key)));

/** A landed direct read's pages, until a refresh reads them again. */
type DirectPages = { landed: object | undefined; reread: number };

/**
 * The refreshes that read a landed direct read's pages again: how many, and
 * the tick at which the last one's request went out.
 */
type Rereads = { count: number; sentAt: number };

/** One explicit refresh of a direct chain, while it reads. */
type Reread = {
  /** The tick at which it was asked for, before its request went out. */
  sentAt: number;
  /**
   * The pages its server answered, in order: a refresh rereads the chain
   * from its first page, so an answer to a page the chain asked for before
   * (a Load More the refresh queued behind) is not the refresh's.
   */
  pages: Set<number>;
  /** Which first-page answer it read, shared by the refreshes that joined it. */
  answer?: number;
};

const samePages = (a: DirectPages, b: DirectPages) =>
  a.landed === b.landed && a.reread === b.reread;

/** What the cache's answers and catch-ups have shown of a landed direct read's records. */
type CacheEvidence = DirectPages & {
  round: number;
  /** Keys of the read's records with a row in an answer of this round. */
  shown: ReadonlySet<string>;
  /**
   * Keys whose direct copies must not show, in any round of these pages,
   * until the cache shows the record's row again: a record the cache showed
   * and then left out (deleted, or no longer the viewer's), or one a
   * catch-up asked for and the server left out.
   */
  hidden: ReadonlySet<string>;
  /** The refresh tick at which each of `hidden` was hidden. */
  hiddenAt: ReadonlyMap<string, number>;
  /** How many of `GoneKeys.keys` for these pages `hidden` has taken in. */
  goneTaken: number;
};

/** Records of a landed direct read that a catch-up found the server no longer returns, in the order found. */
type GoneKeys = DirectPages & { keys: readonly string[] };

/** Why a catch-up read failed, without the server's own words. */
type CatchUpFailure =
  | 'timed-out'
  | Exclude<CatchUpReadFailure['kind'], 'aborted'>;

/** How many reads an explicit refresh makes, at most, while cache resets keep replacing its chain. */
const REFRESH_ATTEMPTS = 3;

/** What an explicit refresh needs of the read's query. */
type RefreshQuery = {
  /** Reads the pages again; resolves with how many pages the read holds. */
  refetch: () => Promise<number>;
  /** The read's pages have settled, loaded or failed. */
  settled: () => boolean;
  error: () => Error | undefined;
  /** The query reads its pages: enabled, and a direct read not paused. */
  enabled: () => boolean;
};

/** Every page of `pages` is in `answered`. */
const answeredAll = (answered: ReadonlySet<number>, pages: number) =>
  pages > 0 &&
  Array.from({ length: pages }, (_, index) => index).every((index) =>
    answered.has(index)
  );

/**
 * The keys of `evidence` hidden at or after `since`: what the cache or a
 * catch-up learned while a refresh's request was out, which its answer,
 * computed before, does not supersede.
 */
const hiddenSince = (
  evidence: CacheEvidence,
  since: number
): Pick<CacheEvidence, 'hidden' | 'hiddenAt'> => {
  const kept = [...evidence.hiddenAt].filter(([, at]) => at >= since);
  return kept.length
    ? { hidden: new Set(kept.map(([key]) => key)), hiddenAt: new Map(kept) }
    : { hidden: NO_KEYS, hiddenAt: NO_TICKS };
};

/**
 * Reads the records a landed direct read showed that the cache lacks, through
 * the cache, in a span of the direct read's trace, and resolves with the keys
 * of those the server still returns, or undefined if it did not land or did
 * not read them all. An abort, from a newer round or the read's end, is not a
 * failure; the deadline is.
 */
async function readLacking({
  parent,
  surface,
  input,
  records,
  pages,
  signal,
  read,
}: {
  parent: Span;
  surface: ReadSurface;
  input: FirstPageInput;
  records: number;
  pages: number;
  signal: AbortSignal;
  read: CatchUpView['read'];
}): Promise<readonly string[] | undefined> {
  const span = parent.span('cache_read.catch_up');
  const deadline = new AbortController();
  let cancelDeadline = () => {};
  let outcome: 'landed' | 'failed' | 'dropped' = 'dropped';
  try {
    span.setAttr('cache_read.surface', surface);
    span.setAttr('cache_read.records', records);
    span.setAttr('cache_read.pages', pages);
    recordCacheRead(span, surface, { kind: 'catch-up', event: 'started' });
    cancelDeadline = visibleTimeout(
      () => deadline.abort(new Error('Soup catch-up read timed out')),
      CATCH_UP_DEADLINE_MS
    );
    const returned = await read(
      input,
      pages,
      anyAbortSignal([signal, deadline.signal]),
      span
    );
    // A newer round, or the read's end, retired it, after its last write too.
    if (signal.aborted) return;
    if (returned.isErr()) {
      outcome = 'failed';
      // Only the deadline aborts it now. The server's message can name the
      // records it refused, so only the kind is recorded.
      const failure: CatchUpFailure =
        deadline.signal.aborted || returned.error.kind === 'aborted'
          ? 'timed-out'
          : returned.error.kind;
      span.setAttr('cache_read.catch_up_failure', failure);
      span.error(new Error(`Soup catch-up read failed: ${failure}`));
      return;
    }
    outcome = 'landed';
    if (returned.value)
      span.setAttr('cache_read.returned', returned.value.length);
    return returned.value;
  } finally {
    cancelDeadline();
    // Releases the combined signal's listener on the round's signal.
    deadline.abort();
    span.setAttr('cache_read.catch_up_outcome', outcome);
    if (outcome !== 'dropped')
      recordCacheRead(span, surface, { kind: 'catch-up', event: outcome });
    span.end();
  }
}

/**
 * Which chain of server pages a Soup read follows. A list read always has its
 * first page. A by-ID read waits for the cache to say which records it lacks,
 * and reads the server directly if the cache misses its deadline
 * (`createCacheReadPolicy`); a direct read that answered keeps its chain until
 * the scope or the login changes, and the cache answering first ends one still
 * in flight.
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
  // Advanced by each refresh that read a landed direct read's pages again:
  // what the cache and the catch-up showed of the old pages before its
  // request went out is superseded.
  const [rereads, setRereads] = createSignal<Rereads>({ count: 0, sentAt: 0 });
  // Each explicit refresh of a direct chain still reading: one the reader
  // cancelled or paused part way read only some pages again.
  const rereading = new Set<Reread>();
  // Ticks once per refresh, as it is asked for, so evidence can tell what it
  // learned while a refresh's request was out.
  let refreshTick = 0;
  // Counts a direct chain's first-page answers; `counted` is the last one a
  // refresh counted, so the refreshes that joined one request count it once.
  let firstPageAnswers = 0;
  let counted = 0;
  // A refresh waiting when the read ends returns: nothing shows its answer.
  let ended = false;
  onCleanup(() => {
    ended = true;
  });
  // The round in which one of the cache's values last changed. A reset can
  // reach this read before the cache drops its previous answer, which says
  // nothing of the new generation; generation listeners all run in one
  // dispatch.
  const roundOf = (value: Accessor<unknown>) =>
    createMemo(() => {
      value();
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
      const direct = readPolicy.direct();
      if (direct?.status === 'landed') return { input, direct: true };
      const hydration = hydrated();
      if (hydration) return hydration.chain;
      return direct?.status === 'reading' ? { input, direct: true } : undefined;
    },
    undefined,
    { equals: sameChain }
  );
  const landedDirect = createMemo(() => {
    const direct = readPolicy.direct();
    return direct?.status === 'landed' ? direct : undefined;
  });
  // One choice per landed read, since it remembers the cache's copies.
  const directChoice = createMemo(() =>
    landedDirect() ? createDirectRecordChoice<GraphqlSoupItem>() : undefined
  );
  // A direct read's span while it is in flight; a request sent after it
  // ended (a refresh, a later page) must not join a finished trace.
  const directTrace: TraceContext = {
    run(work) {
      const direct = untrack(readPolicy.direct);
      return direct?.status === 'reading' ? direct.span.run(work) : work();
    },
  };
  /**
   * A fully cached lookup still participates in explicit refreshes: it reads
   * its records through the cache. Resolves true once that read answered, or
   * the reader stopped it or moved on; false if a reset replaced its chain.
   */
  const refreshCached = async (
    input: FirstPageInput,
    query: RefreshQuery
  ): Promise<boolean> => {
    setEntityHydration({
      scope: input,
      generation: generation(),
      entities: entities() ?? [],
      chain: { input, direct: false, generation: generation() },
      via: hydrated()?.via ?? 'no-cache',
    });
    // Starting the read can end the reader at once (a consumer that drops it
    // while it fetches); nothing would then end the wait.
    if (ended) return true;
    const through = readChain();
    for (;;) {
      try {
        await runWithOwner(owner, () =>
          until(
            () =>
              scope() !== input ||
              readChain() !== through ||
              query.settled() ||
              !query.enabled()
          )
        );
      } catch (error) {
        // The wait ends with the read's owner.
        if (ended) return true;
        throw error;
      }
      // A new scope is not the one this refresh was asked for.
      if (ended || scope() !== input) return true;
      if (readChain() !== through) return false;
      if (query.settled()) break;
      // A reader that stopped reading cancelled the request: no answer came.
      // One that has resumed reads again, and its answer is the one a
      // caller waiting for the server (a deletion guard) needs.
      if (!query.enabled()) return true;
    }
    const error = query.error();
    if (error) throw error;
    return true;
  };
  /**
   * An explicit list refresh rebuilds the cursor chain in order; the
   * notification queue observes isFetching and waits for this to finish.
   * Resolves true once it has, false if a reset replaced a by-ID chain while
   * it read, which then reads again in the new generation.
   */
  const refreshChain = async (
    input: FirstPageInput,
    chain: ReadChain | undefined,
    query: RefreshQuery
  ): Promise<boolean> => {
    refreshTick += 1;
    const reread: Reread = { sentAt: refreshTick, pages: new Set() };
    rereading.add(reread);
    let pages: number;
    try {
      pages = await query.refetch();
    } finally {
      rereading.delete(reread);
    }
    if (ended || scope() !== input) return true;
    if (byId() && readChain() !== chain) return false;
    // Only pages the server answered again supersede what the cache and the
    // catch-up showed of the old ones, and only all of them together.
    if (
      chain?.direct &&
      answeredAll(reread.pages, pages) &&
      reread.answer !== undefined &&
      reread.answer > counted
    ) {
      counted = reread.answer;
      setRereads(({ count }) => ({ count: count + 1, sentAt: reread.sentAt }));
    }
    return true;
  };

  return {
    surface,
    readChain,
    direct: readPolicy.direct,
    /** The direct read that answered, if one did. */
    landedDirect,
    /** How a landed direct read's records meet the cache's copies. */
    directChoice,
    /** The trace a direct read's requests join, which holds why it went direct. */
    directTrace,
    /** Forgets the cache's answer: a reset or a new host asks again. */
    reset: () =>
      batch(() => {
        setEntityHydration(undefined);
        setResets((count) => count + 1);
      }),
    /**
     * A direct read's first page settles it: an answer keeps its chain, and a
     * failure waits for the cache instead.
     */
    settleFirstPage(
      chain: ReadChain | undefined,
      result: OperationResult,
      pageIndex: number
    ) {
      if (!chain?.direct) return;
      if (result.data && !result.error) {
        if (pageIndex === 0) firstPageAnswers += 1;
        for (const reread of rereading) {
          if (pageIndex !== reread.pages.size) continue;
          reread.pages.add(pageIndex);
          if (pageIndex === 0) reread.answer = firstPageAnswers;
        }
      }
      if (pageIndex !== 0) return;
      const direct = untrack(readPolicy.direct);
      if (direct?.status !== 'reading' || direct.scope !== chain.input) return;
      if (result.error) readPolicy.directFailed(direct);
      else if (result.data) readPolicy.directLanded(direct);
    },
    /**
     * An explicit refresh: reads the chain's pages from the server again, or
     * a fully cached lookup's records through the cache. A reset or owner
     * handoff that replaces a by-ID read's chain cancels its request, and the
     * cancelled request settles on the old pages, so the refresh reads again
     * in the new generation: a caller waiting for the server's answer (a
     * deletion guard) must not be released before it.
     */
    async refresh(query: RefreshQuery): Promise<void> {
      const input = scope();
      if (input === undefined) return;
      for (let attempt = 1; attempt <= REFRESH_ATTEMPTS; attempt += 1) {
        if (ended) return;
        const chain = readChain();
        const finished =
          byId() && !chain
            ? await refreshCached(input, query)
            : await refreshChain(input, chain, query);
        if (finished) return;
      }
      throw new Error('Soup refresh kept being replaced by cache resets');
    },
    /** Moves the chain to the records the cache says it lacks. */
    followCache(cache: CacheView) {
      const statusRound = roundOf(cache.status);
      createEffect(() => {
        const wanted = entities();
        const input = scope();
        if (!wanted || !input || !cache.enabled()) return;
        // A direct read that answered keeps its chain; local records still
        // merge into what it shows.
        if (landedDirect()) return;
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
        if (readable && statusRound() !== resets()) return;
        const next = nextEntityHydration({
          scope: input,
          generation: generation(),
          entities: wanted,
          current,
          known: cache.known(),
          via: hydrationSource(readable, status),
        });
        if (!next) return;
        // Tracked: a direct read in flight outranks anything but the cache's
        // own answer, so its failure hands the decision back to this one.
        readPolicy.direct();
        batch(() => {
          if (!current && !readPolicy.cacheAnswered(input, next.via)) return;
          setEntityHydration(next);
        });
      });
    },
    /**
     * A landed direct read's pages never reached the cache. Once the cache
     * answers in a generation, it reads the records of them it lacks itself,
     * once, so it keeps them current and mutation revalidation reaches them;
     * the direct copies show until then. The direct read keeps its chain, so
     * nothing on screen moves. Returns the keys it lacks: none without a
     * landed read, and undefined until the cache answers in this round; and
     * how the read's records meet the cache's keys.
     */
    catchUp(view: CatchUpView): {
      lacking: Accessor<ReadonlySet<string> | undefined>;
      /**
       * The keys to show for the cache's: a direct read's pages never reached
       * the cache, so a record it lacks is still in the list, and the
       * caller's IDs decide which records a by-ID read has. A key the cache
       * keeps without a row shows the direct copy, unless it is hidden.
       */
      withDirectKeys: (
        keys: readonly string[],
        rows?: readonly { recordKey: string }[]
      ) => readonly string[];
      /** The direct read's records, without those that must not show. */
      withoutHidden: <Item extends { __typename: string; id: string }>(
        records: Item[] | undefined
      ) => Item[] | undefined;
    } {
      const pages = (): DirectPages => ({
        landed: landedDirect(),
        reread: rereads().count,
      });
      // A record a catch-up asked for and the server left out was deleted, or
      // is no longer the viewer's: it is neither lacking nor shown, in any
      // later round of these pages.
      const [gone, setGone] = createSignal<GoneKeys>();
      const recordGone = async (
        reading: Promise<readonly string[] | undefined>,
        read: DirectPages,
        asked: readonly string[],
        signal: AbortSignal
      ) => {
        const returned = await reading;
        // A newer round, or the read's end, retired this one after it landed.
        if (!returned || signal.aborted) return;
        const kept = new Set(returned);
        const missing = asked.filter((key) => !kept.has(key));
        if (!missing.length) return;
        setGone((previous) => ({
          ...read,
          keys: [
            ...(previous && samePages(previous, read) ? previous.keys : []),
            ...missing,
          ],
        }));
      };
      const answerRound = roundOf(view.answer);
      const answer = () =>
        view.status() === 'ready' && answerRound() === resets()
          ? view.answer()
          : undefined;
      // A key the cache matches without its record (a stub it can't select)
      // shows the direct copy, so only a row counts as held.
      const rows = createMemo((): ReadonlySet<string> | undefined => {
        const current = landedDirect() ? answer() : undefined;
        return current
          ? new Set(current.records.map((row) => unwrap(row).recordKey))
          : undefined;
      });
      // A record of the read the cache showed and then left out of its keys
      // was removed, not lacking: its direct copy must not return, in this
      // round or after a reset, whose new cache may not have heard of the
      // removal. The cache matches the read's own records one by one, so one
      // leaves its answer only when it no longer matches; a record outside
      // them can leave a bounded window. A record the server left out stays
      // hidden the same way, and either returns once the cache shows its row.
      const evidence = createMemo(
        (previous: CacheEvidence): CacheEvidence => {
          const read = pages();
          const round = resets();
          const sameRead = samePages(previous, read);
          const sameRound = sameRead && previous.round === round;
          const direct = view.directKeys();
          let shown = sameRound ? previous.shown : NO_KEYS;
          // A refresh supersedes what was known when its request went out;
          // a removal learned while it was out still holds.
          const carried = sameRead
            ? previous
            : read.landed !== undefined && read.landed === previous.landed
              ? hiddenSince(previous, untrack(rereads).sentAt)
              : { hidden: NO_KEYS, hiddenAt: NO_TICKS };
          let hidden = carried.hidden;
          let hiddenAt = carried.hiddenAt;
          let goneTaken = sameRead ? previous.goneTaken : 0;
          const omitted = gone();
          const found =
            omitted && samePages(omitted, read)
              ? omitted.keys.slice(goneTaken)
              : [];
          goneTaken += found.length;
          const held = rows();
          const current = held ? answer() : undefined;
          let dropped: readonly string[] = [];
          if (held && current) {
            const matched = new Set(current.keys);
            dropped = [...shown].filter((key) => !matched.has(key));
            const nextShown = new Set([
              ...[...shown].filter((key) => matched.has(key)),
              ...[...held].filter((key) => direct.has(key)),
            ]);
            if (!sameKeys(nextShown, shown)) shown = nextShown;
          }
          const nextHidden = new Set(
            [...hidden, ...dropped, ...found].filter((key) => !held?.has(key))
          );
          if (!sameKeys(nextHidden, hidden)) {
            hiddenAt = new Map(
              [...nextHidden].map((key) => [
                key,
                hiddenAt.get(key) ?? refreshTick,
              ])
            );
            hidden = nextHidden;
          }
          return sameRound &&
            shown === previous.shown &&
            hidden === previous.hidden &&
            goneTaken === previous.goneTaken
            ? previous
            : { ...read, round, shown, hidden, hiddenAt, goneTaken };
        },
        {
          landed: undefined,
          reread: -1,
          round: -1,
          shown: NO_KEYS,
          hidden: NO_KEYS,
          hiddenAt: NO_TICKS,
          goneTaken: 0,
        }
      );
      // The direct copies that must not show: removed by the cache, or left
      // out by the server.
      const hidden = createMemo(
        (): ReadonlySet<string> =>
          landedDirect() ? evidence().hidden : NO_KEYS,
        NO_KEYS,
        { equals: sameKeys }
      );
      const lacking = createMemo(
        (): ReadonlySet<string> | undefined => {
          if (!landedDirect()) return NO_KEYS;
          const held = rows();
          if (!held) return;
          const excluded = hidden();
          const keys = [...view.directKeys()].filter(
            (key) => !held.has(key) && !excluded.has(key)
          );
          return keys.length ? new Set(keys) : NO_KEYS;
        },
        NO_KEYS,
        { equals: sameKeys }
      );
      // The direct copies to show beside the cache's records: those it lacks,
      // or until it answers in this round, every one not hidden.
      const directOnly = (): readonly string[] => {
        const missing = lacking();
        if (missing) return [...missing];
        const excluded = hidden();
        return [...view.directKeys()].filter((key) => !excluded.has(key));
      };
      // One round per landed read's pages, scope and generation: the cache's
      // answer going stale and coming back within it reads nothing again.
      const target = createMemo(
        () => {
          const landed = landedDirect();
          const input = scope();
          // Each reset (a new generation or host) is a new round, and so is
          // each refresh that read the pages again.
          const round = resets();
          const reread = rereads().count;
          if (!landed || !input || !byId() || !canFetch()) return;
          return { landed, reread, input, round };
        },
        undefined,
        {
          equals: (a, b) =>
            a?.landed === b?.landed &&
            a?.reread === b?.reread &&
            a?.input === b?.input &&
            a?.round === b?.round,
        }
      );
      createEffect(
        on(target, (current) => {
          if (!current) return;
          const controller = new AbortController();
          onCleanup(() => controller.abort());
          const surfaceName = untrack(surface);
          const limit = Math.max(1, current.input.initial.limit ?? 1);
          // Later direct pages can show more records the cache lacks. A
          // record whose read failed is not asked for again this round: the
          // list stays unmaintained, so a write still rereads it.
          const requested = new Set<string>();
          const send = () => {
            const missing = untrack(lacking);
            if (!missing?.size) return;
            const refs = (untrack(entities) ?? []).filter((entity) => {
              const key = soupEntityRefKey(entity);
              return (
                key !== undefined && missing.has(key) && !requested.has(key)
              );
            });
            const lookup = buildGraphqlEntitiesSoupInput(refs);
            if (!lookup?.initial) return;
            const asked = refs.flatMap((entity) => {
              const key = soupEntityRefKey(entity);
              return key ? [key] : [];
            });
            for (const key of asked) requested.add(key);
            fireAndForget(
              recordGone(
                readLacking({
                  parent: current.landed.span,
                  surface: surfaceName,
                  input: {
                    initial: {
                      ...current.input.initial,
                      filters: lookup.initial.filters,
                    },
                  },
                  records: refs.length,
                  pages: Math.ceil(refs.length / limit),
                  signal: controller.signal,
                  read: view.read,
                }),
                { landed: current.landed, reread: current.reread },
                asked,
                controller.signal
              ),
              'soup-by-id-catch-up'
            );
          };
          // Every open tab shares one cache engine: a hidden tab reads once
          // it shows again, what it lacks then.
          const deferral = createHiddenDeferral(send);
          onCleanup(deferral.dispose);
          createEffect(on(lacking, () => deferral.request()));
        })
      );
      return {
        lacking,
        withDirectKeys(keys, rows = []) {
          if (!landedDirect()) return keys;
          const excluded = hidden();
          if (!excluded.size) return [...keys, ...directOnly()];
          const held = new Set(rows.map((row) => unwrap(row).recordKey));
          return [
            ...keys.filter((key) => held.has(key) || !excluded.has(key)),
            ...directOnly(),
          ];
        },
        withoutHidden(records) {
          const excluded = landedDirect() ? hidden() : NO_KEYS;
          return records && excluded.size
            ? records.filter((record) => !excluded.has(soupItemKey(record)))
            : records;
        },
      };
    },
  };
}
