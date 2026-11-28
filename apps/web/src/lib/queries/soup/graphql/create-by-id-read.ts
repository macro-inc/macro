import type { TraceContext } from '@macro-inc/observability';
import type { OperationResult } from '@urql/core';
import {
  type Accessor,
  batch,
  createEffect,
  createMemo,
  createSignal,
  untrack,
} from 'solid-js';
import type { GraphqlSoupItem } from '../../../service-clients/service-storage/graphql-soup';
import type { ReadSurface } from '../../cache-read';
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
import type { SoupEntityRef } from './entity-input';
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
    reset: () => setEntityHydration(undefined),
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
  };
}
