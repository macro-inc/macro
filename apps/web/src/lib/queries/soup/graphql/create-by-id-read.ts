import { fireAndForget } from '@core/util/fireAndForget';
import type { Span, TraceContext } from '@macro-inc/observability';
import type { OperationResult } from '@urql/core';
import {
  type Accessor,
  batch,
  createEffect,
  createMemo,
  createSignal,
  on,
  onCleanup,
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
import { createDirectRecordChoice } from './reconciliation';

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
  /** The cache's answer: the records it shows. */
  answer: Accessor<{ records: readonly { recordKey: string }[] } | undefined>;
  /** Keys of the records the direct read shows. */
  directKeys: Accessor<ReadonlySet<string>>;
  /**
   * Reads `input`'s pages through the cache, which keeps their records, in
   * `trace`; resolves once they have landed, with the keys of the records the
   * server returned, or undefined if it had more pages than were read; rejects
   * if one fails.
   */
  read: (
    input: FirstPageInput,
    pages: number,
    signal: AbortSignal,
    trace: TraceContext
  ) => Promise<readonly string[] | undefined>;
};

/**
 * How long a catch-up read may take, the cache's write included, in visible
 * time (a hidden page's cache is parked), before it counts as failed.
 */
export const CATCH_UP_DEADLINE_MS = 30_000;

const NO_KEYS: ReadonlySet<string> = new Set();

const sameKeys = (
  a: ReadonlySet<string> | undefined,
  b: ReadonlySet<string> | undefined
) =>
  a === b ||
  (a !== undefined &&
    b !== undefined &&
    a.size === b.size &&
    [...a].every((key) => b.has(key)));

/** The keys a direct read's cache answers have shown in one round. */
type ShownKeys = {
  landed: object | undefined;
  round: number;
  keys: ReadonlySet<string>;
};

/** Records of a landed direct read that a catch-up found the server no longer returns. */
type GoneKeys = { landed: object; keys: readonly string[] };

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
  span.setAttr('cache_read.surface', surface);
  span.setAttr('cache_read.records', records);
  span.setAttr('cache_read.pages', pages);
  recordCacheRead(span, surface, { kind: 'catch-up', event: 'started' });
  const deadline = new AbortController();
  const cancelDeadline = visibleTimeout(
    () => deadline.abort(new Error('Soup catch-up read timed out')),
    CATCH_UP_DEADLINE_MS
  );
  let outcome: 'landed' | 'failed' | 'dropped' = 'dropped';
  try {
    const returned = await read(
      input,
      pages,
      anyAbortSignal([signal, deadline.signal]),
      span
    );
    outcome = 'landed';
    if (returned) span.setAttr('cache_read.returned', returned.length);
    return returned;
  } catch (error) {
    if (signal.aborted) return;
    outcome = 'failed';
    span.error(error);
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
  const byId = () => entities() !== undefined;
  const [entityHydration, setEntityHydration] = createSignal<EntityHydration>();
  // Advanced by each reset: `generation` is a plain read, not a signal.
  const [resets, setResets] = createSignal(0);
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
      if (pageIndex !== 0 || !chain?.direct) return;
      const direct = untrack(readPolicy.direct);
      if (direct?.status !== 'reading' || direct.scope !== chain.input) return;
      if (result.error) readPolicy.directFailed(direct);
      else if (result.data) readPolicy.directLanded(direct);
    },
    /** Reads a fully cached lookup's records through the cache again. */
    refreshThroughCache(input: FirstPageInput) {
      setEntityHydration({
        scope: input,
        generation: generation(),
        entities: entities() ?? [],
        chain: { input, direct: false, generation: generation() },
        via: hydrated()?.via ?? 'no-cache',
      });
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
     * landed read, and undefined until the cache answers in this round.
     */
    catchUp(view: CatchUpView): {
      lacking: Accessor<ReadonlySet<string> | undefined>;
      directOnly: Accessor<readonly string[]>;
    } {
      // A record a catch-up asked for and the server left out was deleted, or
      // is no longer the viewer's: it is neither lacking nor shown, in any
      // later round of the read.
      const [gone, setGone] = createSignal<GoneKeys>();
      const goneKeys = createMemo((): ReadonlySet<string> => {
        const current = gone();
        return current && current.landed === landedDirect()
          ? new Set(current.keys)
          : NO_KEYS;
      });
      const recordGone = async (
        reading: Promise<readonly string[] | undefined>,
        landed: object,
        asked: readonly string[]
      ) => {
        const returned = await reading;
        if (!returned) return;
        const kept = new Set(returned);
        const missing = asked.filter((key) => !kept.has(key));
        if (!missing.length) return;
        setGone((previous) => ({
          landed,
          keys: [
            ...(previous?.landed === landed ? previous.keys : []),
            ...missing,
          ],
        }));
      };
      const answerRound = roundOf(view.answer);
      const answer = () =>
        view.status() === 'ready' && answerRound() === resets()
          ? view.answer()
          : undefined;
      // A record the cache showed and then left out was removed (deleted, or
      // no longer a match), not lacking, so its direct copy must not return.
      const shown = createMemo(
        (previous: ShownKeys): ShownKeys => {
          const landed = landedDirect();
          const round = resets();
          const current = landed ? answer() : undefined;
          const same = previous.landed === landed && previous.round === round;
          const keys = same ? previous.keys : NO_KEYS;
          // A key the cache returns without its record (a stub it can't
          // select) shows the direct copy, so it doesn't count.
          const added = (current?.records ?? [])
            .map((row) => unwrap(row).recordKey)
            .filter((key) => !keys.has(key));
          if (!added.length) return same ? previous : { landed, round, keys };
          return { landed, round, keys: new Set([...keys, ...added]) };
        },
        { landed: undefined, round: -1, keys: NO_KEYS }
      );
      const lacking = createMemo(
        (): ReadonlySet<string> | undefined => {
          if (!landedDirect()) return NO_KEYS;
          if (!answer()) return;
          const held = shown().keys;
          const removed = goneKeys();
          const keys = [...view.directKeys()].filter(
            (key) => !held.has(key) && !removed.has(key)
          );
          return keys.length ? new Set(keys) : NO_KEYS;
        },
        NO_KEYS,
        { equals: sameKeys }
      );
      // The direct copies to show beside the cache's records: those it lacks,
      // or until it answers in this round, every one the server still has.
      const directOnly = (): readonly string[] => {
        const missing = lacking();
        if (missing) return [...missing];
        const removed = goneKeys();
        return [...view.directKeys()].filter((key) => !removed.has(key));
      };
      // One round per landed read, scope and generation: the cache's answer
      // going stale and coming back within it reads nothing again.
      const target = createMemo(
        () => {
          const landed = landedDirect();
          const input = scope();
          // Each reset (a new generation or host) is a new round.
          const round = resets();
          if (!landed || !input || !byId() || !canFetch()) return;
          return { landed, input, round };
        },
        undefined,
        {
          equals: (a, b) =>
            a?.landed === b?.landed &&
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
                current.landed,
                asked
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
      return { lacking, directOnly };
    },
  };
}
