import { fireAndForget } from '@core/util/fireAndForget';
import type { CacheHost } from '@graphql-cache/host/types';
import { type Span, Telemetry } from '@macro-inc/observability';
import {
  type ActiveGraphqlSoupQuery,
  refreshActiveGraphqlSoupQueries,
} from '@queries/soup/graphql/active-queries';
import {
  graphqlExprExcludes,
  soupInputFilters,
} from '@queries/soup/graphql/input-readers';
import { AgentSessionRowDocument } from '@service-storage/graphql/generated/graphql';
import {
  getGraphqlCacheHost,
  getGraphqlSoupClient,
} from '@service-storage/graphql-soup';
import type { Client } from '@urql/core';
import { NIL as NIL_UUID } from 'uuid';
import { forgetAgentSessionLog } from './log';

const changedSessions = new Set<string>();
let pending: Promise<void> | undefined;

/** Read one session's row from the primary and apply it to the lists. */
function readSessionRow(
  parent: Span,
  client: Client,
  sessionId: string
): Promise<void> {
  return parent.span('agent_session.row_read', async (span) => {
    span.setAttr('agent_session.id', sessionId);
    const result = await client
      .query(
        AgentSessionRowDocument,
        { sessionId },
        { requestPolicy: 'network-only' }
      )
      .toPromise();
    if (result.error) {
      span.error(result.error);
      throw result.error;
    }
    const session = result.data?.user.agentSession;
    span.setAttr('agent_session.turn_state', session?.turnState ?? 'absent');
  });
}

/**
 * Read each session's row from the primary and apply it to every list holding
 * it: GraphQL lists share the normalized record the read writes. Runs after
 * the list refetch, which reads a replica that can still return the row from
 * before the change.
 * Every read settles before a failure reaches the retry, so a late read cannot
 * land after the retry's newer one.
 */
async function readSessionRows(
  parent: Span,
  sessions: string[]
): Promise<void> {
  if (sessions.length === 0) return;
  const client = getGraphqlSoupClient();
  const reads = await Promise.allSettled(
    sessions.map((sessionId) => readSessionRow(parent, client, sessionId))
  );
  const failed = reads.find((read) => read.status === 'rejected');
  if (failed?.status === 'rejected') throw failed.reason;
}

/**
 * Whether a registered Soup list can contain agent sessions.
 * Sessions are opt-in: the server lists them only for a present session
 * filter (`opted_in` in `pg_soup_repo/agent_session.rs`), or for a favorites
 * list, whose favorite session ids it adds itself (`soup` `favorites.rs`).
 */
export function inputCanIncludeAgentSessions(input: unknown): boolean {
  const filters = soupInputFilters(input);
  if (!filters) return false;
  if (filters.favoritesOnly === true) return true;
  return (
    filters.agentSessionFilter != null &&
    !graphqlExprExcludes(
      filters.agentSessionFilter,
      (literal) => literal.id === NIL_UUID
    )
  );
}

/** Recover mounted lists after the Soup subscription has registered again. */
export function refreshMissedAgentSessionLists(): Promise<void> {
  return Telemetry.span('agent_session.lists.catch_up', async (span) => {
    const options = {
      throwOnError: true,
      where: inputCanIncludeAgentSessions,
      trace: span,
      refreshed: new WeakMap<ActiveGraphqlSoupQuery, string>(),
    };
    try {
      await refreshActiveGraphqlSoupQueries(options);
    } catch {
      span.setAttr('agent_session.lists.catch_up.retried', true);
      try {
        await refreshActiveGraphqlSoupQueries(options);
      } catch (error) {
        span.error(error);
        throw error;
      }
    }
  });
}

/** Apply a gateway hard delete even while Soup updates are unavailable. */
export async function retireAgentSessionFromLists(
  sessionId: string
): Promise<void> {
  if (getGraphqlCacheHost()) {
    await forgetAgentSessionLog(sessionId);
  } else {
    await refreshActiveGraphqlSoupQueries({
      where: inputCanIncludeAgentSessions,
    });
  }
}

/**
 * Refetch the lists holding these sessions. With the normalized cache they
 * need nothing (FE-58): the row read writes the session's record, which
 * updates the rows lists show, and lists the cache maintains (the Agents list)
 * also add, drop and reorder sessions from it. Without the cache there is no
 * such record, so they refetch; otherwise a list such as Quick Access's
 * sessions keeps the old name until the page reloads.
 */
async function refetchLists(span: Span): Promise<void> {
  const cached = Boolean(getGraphqlCacheHost());
  span.setAttr('agent_session.lists_refetch.graphql', !cached);
  if (cached) return;
  await refreshActiveGraphqlSoupQueries({
    throwOnError: true,
    where: inputCanIncludeAgentSessions,
  });
}

/** How long a reread waits for the cache engine to open before giving up. */
export const CACHE_OPEN_WAIT_MS = 60_000;

/** Whether the engine opened within {@link CACHE_OPEN_WAIT_MS}. */
async function cacheOpened(host: CacheHost): Promise<boolean> {
  let timer: ReturnType<typeof setTimeout> | undefined;
  const timedOut = new Promise<void>((resolve) => {
    timer = setTimeout(resolve, CACHE_OPEN_WAIT_MS);
  });
  try {
    await Promise.race([host.whenReady?.(), timedOut]);
  } finally {
    clearTimeout(timer);
  }
  return host.isReady?.() ?? true;
}

/** Sessions whose rows are read again once the opening cache engine opens. */
const awaitingCacheOpen = new Set<string>();
let reread: Promise<void> | undefined;

/**
 * Read the rows again once the cache engine has opened. A row read while it
 * opens is written only when it opens (or not at all, while a replaced engine
 * is awaited), in line with the writes of lists that loaded meanwhile from
 * responses fetched before the change; until the next write, such a list can
 * show the old row (a rename seconds after page load). The second read lands
 * after them.
 *
 * It runs beside the queue, so a slow open never holds later passes: one
 * reread collects every session changed while the engine opens, waits for it
 * once (giving up after {@link CACHE_OPEN_WAIT_MS}), then for the pass in
 * flight, and queues the sessions again if a read fails.
 */
function rereadSessionRowsWhenCacheOpens(
  parent: Span,
  host: CacheHost,
  sessions: string[]
): void {
  for (const session of sessions) awaitingCacheOpen.add(session);
  if (reread) return;
  reread = parent.span('agent_session.row_reread', async (span) => {
    try {
      const ready = await cacheOpened(host);
      span.setAttr('graphql_cache.ready', ready);
      if (ready) await pending;
      const rows = [...awaitingCacheOpen];
      awaitingCacheOpen.clear();
      span.setAttr('agent_session.count', rows.length);
      if (!ready) return;
      try {
        await readSessionRows(span, rows);
      } catch (error) {
        span.error(error);
        for (const session of rows)
          fireAndForget(
            refreshAgentSessionLists(session),
            'agent-session-lists'
          );
      }
    } finally {
      reread = undefined;
    }
  });
  fireAndForget(reread, 'agent-session-row-reread');
}

/**
 * One pass over a batch: the list refetch, then the primary row reads.
 * If the cache engine was still opening, the rows are read again once it
 * opens, after the pass.
 * The phases start from the pass's span, not the ambient context, which does
 * not survive an `await`.
 */
function refreshBatch(sessions: string[], attempt: number): Promise<void> {
  return Telemetry.span('agent_session.lists_refresh', async (span) => {
    span.setAttr('agent_session.ids', sessions.join(','));
    span.setAttr('agent_session.count', sessions.length);
    span.setAttr('agent_session.lists_refresh.attempt', attempt);
    const host = getGraphqlCacheHost();
    const opening = host?.isReady?.() === false;
    span.setAttr('agent_session.lists_refresh.cache_opening', opening);
    try {
      await span.span('agent_session.lists_refetch', (refetch) =>
        refetchLists(refetch)
      );
      await readSessionRows(span, sessions);
      if (opening && host)
        rereadSessionRowsWhenCacheOpens(span, host, sessions);
    } catch (error) {
      span.error(error);
      throw error;
    }
  });
}

async function refreshQueuedLists(resolve: () => void): Promise<void> {
  let retryAvailable = true;
  try {
    while (changedSessions.size) {
      const sessions = [...changedSessions];
      changedSessions.clear();
      try {
        await refreshBatch(sessions, retryAvailable ? 1 : 2);
      } catch (error) {
        for (const session of sessions) changedSessions.add(session);
        if (!retryAvailable) throw error;
        retryAvailable = false;
      }
    }
  } catch (error) {
    // Gateway event handlers are fire-and-forget. Report exhaustion without
    // rejecting their unobserved promises; the queued batch remains intact.
    console.error('[agent-session] failed to refresh session lists', error);
  } finally {
    pending = undefined;
    resolve();
  }
}

/**
 * Show a session this client just created in the lists open here: its row
 * read adds it to the lists the cache maintains, and lists the cache cannot
 * keep (a favorites list, an older desktop engine) read the server again.
 */
export function refreshCreatedAgentSession(sessionId: string): Promise<void> {
  if (getGraphqlCacheHost()) {
    fireAndForget(
      refreshActiveGraphqlSoupQueries({
        unmaintainedOnly: true,
        where: inputCanIncludeAgentSessions,
        trace: Telemetry.captureContext(),
      }),
      'agent-session-lists'
    );
  }
  return refreshAgentSessionLists(sessionId);
}

/**
 * Refresh the lists that show a session after its metadata changes: without
 * the normalized cache the GraphQL lists refetch; then the session's own row
 * is read from the primary.
 * A burst shares one pass; updates committed during a fetch get a later pass.
 * A failed pass retries once with queued updates. Further failures retain the
 * batch for the next event instead of dropping it or spinning.
 */
export function refreshAgentSessionLists(sessionId: string): Promise<void> {
  changedSessions.add(sessionId);

  if (!pending) {
    pending = new Promise<void>((resolve) => {
      queueMicrotask(() =>
        fireAndForget(refreshQueuedLists(resolve), 'agent-session-lists')
      );
    });
  }
  return pending;
}
