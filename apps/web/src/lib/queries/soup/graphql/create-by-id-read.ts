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
import type { GraphqlSoupItem } from '../../../service-clients/service-storage/graphql-soup';
import { type ReadSurface, recordCacheRead } from '../../cache-read';
import { createCacheReadPolicy } from '../../cache-read-policy';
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
  /** The cache has answered the read in the current generation. */
  ready: Accessor<boolean>;
  /** Keys of the records the direct read shows that the cache lacks. */
  lacking: Accessor<ReadonlySet<string>>;
  /**
   * Reads `input`'s pages through the cache, which keeps their records, in
   * `trace`; resolves once they have landed and rejects if one fails.
   */
  read: (
    input: FirstPageInput,
    pages: number,
    signal: AbortSignal,
    trace: TraceContext
  ) => Promise<void>;
};

/**
 * Reads the records a landed direct read showed that the cache lacks, through
 * the cache, in a span of the direct read's trace. An abort, from a newer
 * round or the read's end, is not a failure.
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
}): Promise<void> {
  const span = parent.span('cache_read.catch_up');
  span.setAttr('cache_read.surface', surface);
  span.setAttr('cache_read.records', records);
  span.setAttr('cache_read.pages', pages);
  recordCacheRead(span, surface, { kind: 'catch-up', event: 'started' });
  let outcome: 'landed' | 'failed' | 'dropped' = 'dropped';
  try {
    await read(input, pages, signal, span);
    outcome = 'landed';
  } catch (error) {
    if (signal.aborted) return;
    outcome = 'failed';
    span.error(error);
  } finally {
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
     * nothing on screen moves.
     */
    catchUp(view: CatchUpView) {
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
          createEffect(
            on([view.ready, view.lacking], ([ready, lacking]) => {
              if (!ready) return;
              const refs = (untrack(entities) ?? []).filter((entity) => {
                const key = soupEntityRefKey(entity);
                return (
                  key !== undefined && lacking.has(key) && !requested.has(key)
                );
              });
              const lookup = buildGraphqlEntitiesSoupInput(refs);
              if (!lookup?.initial) return;
              for (const entity of refs) {
                const key = soupEntityRefKey(entity);
                if (key) requested.add(key);
              }
              fireAndForget(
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
                'soup-by-id-catch-up'
              );
            })
          );
        })
      );
    },
  };
}
