import { useFlow } from '@app/observability/flow';
import { type Span, Telemetry } from '@macro-inc/observability';
import {
  type Accessor,
  createEffect,
  createMemo,
  createSignal,
  on,
  onCleanup,
  untrack,
} from 'solid-js';
import {
  type VisibleStopwatch,
  visibleStopwatch,
  visibleTimeout,
} from '../graphql-cache/host/visible-timeout';
import {
  queryAccountSession,
  queryAccountSessionPending,
} from './auth/account-scope';
import {
  CACHE_READ_DEADLINE_MS,
  DIRECT_READ_DEADLINE_MS,
  type ReadOutcome,
  type ReadSource,
  type ReadSurface,
  recordCacheRead,
} from './cache-read';

type DirectOutcome =
  | 'landed'
  | 'failed'
  | 'timed-out'
  | 'cache-won'
  | 'account-changed'
  /** Its scope or owner went, or a new read for the scope replaced it. */
  | 'dropped';

/** The server read a cache read starts once the cache misses its deadline. */
export type DirectRead<Scope> = {
  scope: Scope;
  /** The login session it started in; a new login ends it. */
  session: number;
  status: 'reading' | 'landed' | 'failed';
  /**
   * Open while the read is in flight, and its requests' parent: a handoff
   * usually comes long after the view's own flow ended, so the fallback's
   * events go here.
   */
  span: Span;
};

export type CacheReadPolicy<Scope> = {
  /** The direct read of the current scope and login, once one started. */
  direct: Accessor<DirectRead<Scope> | undefined>;
  /**
   * The cache answered the current scope. Only its own answer ends a direct
   * read in flight, or replaces one that landed: a cache that failed, or that
   * the read could not reach, decides nothing that read doesn't, so the read
   * keeps running, or keeps showing, and this returns false.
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
 * tab's cache can be parked on purpose. The direct read shows until the cache
 * answers, and a new login ends it. A direct read whose first page has not
 * answered after `DIRECT_READ_DEADLINE_MS` of visible time fails. Each outcome
 * goes to the tab's read summary and to the enclosing flow's span.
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
  // When the current scope began to wait, and its visible time since. A cache
  // reset while it waits keeps the time; a reset after it was ready starts
  // again.
  let waitingSince:
    | { scope: Scope; at: number; visible: VisibleStopwatch }
    | undefined;
  const waited = (scope: Scope) =>
    waitingSince?.scope === scope
      ? {
          waitedMs: waitingSince.visible.elapsedMs(),
          elapsedMs: performance.now() - waitingSince.at,
        }
      : { waitedMs: 0, elapsedMs: 0 };
  const record = (
    outcome: ReadOutcome,
    span: Pick<Span, 'setAttr' | 'event'> = flow.span
  ) => recordCacheRead(span, untrack(options.surface), outcome);
  // A direct read ends once it lands, fails, or is dropped; its span with it.
  // A failure ends it before its status says so (see `directFailed`), so a
  // read still `reading` can have ended.
  const ended = new WeakSet<DirectRead<Scope>>();
  const finish = (read: DirectRead<Scope>, outcome: DirectOutcome) => {
    if (ended.has(read)) return;
    ended.add(read);
    read.span.setAttr('cache_read.direct_outcome', outcome);
    read.span.end();
  };
  const inFlight = (
    read: DirectRead<Scope> | undefined
  ): read is DirectRead<Scope> =>
    read?.status === 'reading' && !ended.has(read);
  // The scope waiting for the cache, before any direct read for it.
  const waitingScope = createMemo(() => {
    const scope = options.scope();
    if (!scope || !options.waiting() || queryAccountSessionPending()) return;
    return direct() ? undefined : scope;
  });
  const startDirectRead = (scope: Scope) => {
    if (untrack(waitingScope) !== scope) return;
    const previous = untrack(directRead);
    if (previous?.status === 'reading') finish(previous, 'dropped');
    // In the view's trace while it loads, else a trace of its own.
    const span = flow.run(() => Telemetry.span('cache_read.direct'));
    span.setAttr('cache_read.surface', untrack(options.surface));
    span.setAttr('cache_read.waited_ms', Math.round(waited(scope).waitedMs));
    setDirectRead({
      scope,
      session: untrack(queryAccountSession),
      status: 'reading',
      span,
    });
    record({ kind: 'direct', event: 'started' }, span);
  };
  onCleanup(() => {
    waitingSince?.visible.stop();
    const read = untrack(directRead);
    if (read?.status === 'reading') finish(read, 'dropped');
  });
  // A read for a scope that is no longer current decides nothing.
  createEffect(
    on(
      options.scope,
      (scope) => {
        const read = untrack(directRead);
        if (!read || read.scope === scope) return;
        if (read.status === 'reading') finish(read, 'dropped');
        setDirectRead(undefined);
      },
      { defer: true }
    )
  );
  createEffect(
    on(waitingScope, (scope) => {
      if (!scope) return;
      waitingSince?.visible.stop();
      waitingSince = {
        scope,
        at: performance.now(),
        visible: visibleStopwatch(),
      };
      onCleanup(
        visibleTimeout(() => startDirectRead(scope), CACHE_READ_DEADLINE_MS)
      );
    })
  );
  // A request that never answers fails the read, which then waits for the
  // cache, and its first page is cancelled with its chain.
  createEffect(
    on(directRead, (read) => {
      if (read?.status !== 'reading') return;
      onCleanup(
        visibleTimeout(() => {
          if (untrack(directRead) !== read || ended.has(read)) return;
          record({ kind: 'direct', event: 'timed-out' }, read.span);
          finish(read, 'timed-out');
          setDirectRead({ ...read, status: 'failed' });
        }, DIRECT_READ_DEADLINE_MS)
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
        // A read that landed or failed already has its outcome.
        if (inFlight(read)) {
          record({ kind: 'direct', event: 'account-changed' }, read.span);
          finish(read, 'account-changed');
        }
        setDirectRead(undefined);
      },
      { defer: true }
    )
  );

  return {
    direct,
    cacheAnswered(scope, via) {
      const read = untrack(direct);
      // The cache's answer replaces the landed read's pages: one source shows
      // at a time. The read was ready from its own answer, so this counts as
      // the replacement only.
      if (read?.status === 'landed') {
        if (via !== 'cache') return false;
        record({ kind: 'direct', event: 'replaced' });
        setDirectRead(undefined);
        return true;
      }
      if (inFlight(read)) {
        if (via !== 'cache') return false;
        record({ kind: 'direct', event: 'cache-won' }, read.span);
        finish(read, 'cache-won');
        setDirectRead(undefined);
      }
      record({ kind: 'ready', source: via, ...waited(scope) });
      return true;
    },
    directFailed(read) {
      if (untrack(directRead) !== read || ended.has(read)) return;
      record({ kind: 'direct', event: 'failed' }, read.span);
      finish(read, 'failed');
      queueMicrotask(() => {
        if (untrack(directRead) === read)
          setDirectRead({ ...read, status: 'failed' });
      });
    },
    directLanded(read) {
      if (untrack(directRead) !== read || ended.has(read)) return;
      setDirectRead({ ...read, status: 'landed' });
      const outcome: ReadOutcome = {
        kind: 'ready',
        source: 'direct',
        ...waited(read.scope),
      };
      record(outcome);
      read.span.setAttr('cache_read.waited_ms', Math.round(outcome.waitedMs));
      read.span.setAttr('cache_read.elapsed_ms', Math.round(outcome.elapsedMs));
      finish(read, 'landed');
    },
  };
}
