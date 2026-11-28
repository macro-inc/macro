import { useFlow } from '@app/observability/flow';
import {
  type Accessor,
  createEffect,
  createMemo,
  createSignal,
  on,
  onCleanup,
  untrack,
} from 'solid-js';
import { visibleTimeout } from '../graphql-cache/host/visible-timeout';
import {
  queryAccountSession,
  queryAccountSessionPending,
} from './auth/account-scope';
import {
  CACHE_READ_DEADLINE_MS,
  cacheReadSummary,
  type ReadOutcome,
  type ReadSource,
  type ReadSurface,
} from './cache-read';

/** The server read a cache read starts once the cache misses its deadline. */
export type DirectRead<Scope> = {
  scope: Scope;
  /** The login session it started in; a new login ends it. */
  session: number;
  status: 'reading' | 'landed' | 'failed';
};

export type CacheReadPolicy<Scope> = {
  /** The direct read of the current scope and login, once one started. */
  direct: Accessor<DirectRead<Scope> | undefined>;
  /**
   * The cache answered the current scope. Only its own answer ends a direct
   * read in flight: a cache that failed, or that the read could not reach,
   * decides nothing that read doesn't, so the read keeps running and this
   * returns false.
   */
  cacheAnswered(scope: Scope, via: ReadSource): boolean;
  /**
   * A direct read's first page answered. A failure waits for the cache, which
   * answers within the host's read bound. The change lands after the caller
   * returns: it can replace the observer that is delivering the answer.
   */
  directFailed(direct: DirectRead<Scope>): void;
  directLanded(direct: DirectRead<Scope>): void;
};

/**
 * When a read waits for the cache and when it reads the server instead: the
 * policy every cache read follows (`docs/graphql-normalized-cache-plan.md`).
 *
 * While `waiting` holds, the read has no input of its own and waits for the
 * cache. After one second of visible time without an answer it starts a direct
 * read beside the cache path; hidden time doesn't count, since a background
 * tab's cache can be parked on purpose. Whichever answers first decides, and a
 * new login ends a direct read. Each outcome goes to the tab's read summary and
 * to the enclosing flow's span.
 */
export function createCacheReadPolicy<Scope>(options: {
  surface: Accessor<ReadSurface>;
  scope: Accessor<Scope | undefined>;
  /** The read waits for the cache: it has not answered and the read may fetch. */
  waiting: Accessor<boolean>;
}): CacheReadPolicy<Scope> {
  const flow = useFlow();
  const [directRead, setDirectRead] = createSignal<DirectRead<Scope>>();
  const direct = () => {
    const read = directRead();
    return read &&
      read.scope === options.scope() &&
      read.session === queryAccountSession()
      ? read
      : undefined;
  };
  // When the current scope began to wait. A cache reset while it waits keeps
  // the time; a reset after it was ready starts again.
  let waitingSince: { scope: Scope; at: number } | undefined;
  const waitedMs = (scope: Scope) =>
    waitingSince?.scope === scope ? performance.now() - waitingSince.at : 0;
  const record = (outcome: ReadOutcome) => {
    const surface = untrack(options.surface);
    cacheReadSummary.record(surface, outcome);
    if (outcome.kind === 'ready') {
      flow.span.setAttr('cache_read.surface', surface);
      flow.span.setAttr('cache_read.source', outcome.source);
      flow.span.setAttr('cache_read.waited_ms', Math.round(outcome.waitedMs));
    } else if (outcome.kind === 'direct') {
      flow.span.event(`cache_read.direct.${outcome.event}`, {
        'cache_read.surface': surface,
      });
    }
  };
  // The scope waiting for the cache, before any direct read for it.
  const waitingScope = createMemo(() => {
    const scope = options.scope();
    if (!scope || !options.waiting() || queryAccountSessionPending()) return;
    return direct() ? undefined : scope;
  });
  const startDirectRead = (scope: Scope) => {
    if (untrack(waitingScope) !== scope) return;
    setDirectRead({
      scope,
      session: untrack(queryAccountSession),
      status: 'reading',
    });
    record({ kind: 'direct', event: 'started' });
  };
  createEffect(
    on(waitingScope, (scope) => {
      if (!scope) return;
      waitingSince = { scope, at: performance.now() };
      onCleanup(
        visibleTimeout(() => startDirectRead(scope), CACHE_READ_DEADLINE_MS)
      );
    })
  );
  // A new login ends a direct read: its pages belong to the old one.
  createEffect(
    on(
      queryAccountSession,
      (session) => {
        const read = untrack(directRead);
        if (!read || read.session === session) return;
        if (read.status !== 'failed')
          record({ kind: 'direct', event: 'account-changed' });
        setDirectRead(undefined);
      },
      { defer: true }
    )
  );

  return {
    direct,
    cacheAnswered(scope, via) {
      const read = untrack(direct);
      if (read?.status === 'reading') {
        if (via !== 'cache') return false;
        record({ kind: 'direct', event: 'cache-won' });
        setDirectRead(undefined);
      }
      record({ kind: 'ready', source: via, waitedMs: waitedMs(scope) });
      return true;
    },
    directFailed(read) {
      if (untrack(directRead) !== read) return;
      record({ kind: 'direct', event: 'failed' });
      queueMicrotask(() => {
        if (untrack(directRead) === read)
          setDirectRead({ ...read, status: 'failed' });
      });
    },
    directLanded(read) {
      if (untrack(directRead) !== read) return;
      setDirectRead({ ...read, status: 'landed' });
      record({
        kind: 'ready',
        source: 'direct',
        waitedMs: waitedMs(read.scope),
      });
    },
  };
}
