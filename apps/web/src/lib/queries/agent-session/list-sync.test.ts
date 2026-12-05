import { afterEach, beforeEach, expect, it, vi } from 'vitest';

const mocks = vi.hoisted(() => ({
  graphql: vi.fn<
    (options?: {
      throwOnError?: boolean;
      where?: (body: unknown) => boolean;
      unmaintainedOnly?: boolean;
      trace?: unknown;
    }) => Promise<void>
  >(async () => {}),
  row: vi.fn<
    (
      document: unknown,
      variables: { sessionId: string },
      context: { requestPolicy: string }
    ) => Promise<{
      error?: Error;
      data?: { user: { agentSession: { id: string; turnState: string } } };
    }>
  >(async () => ({})),
  /** The normalized cache host; `undefined` when the cache is disabled. */
  host: vi.fn((): unknown => ({})),
  spans: [] as {
    name: string;
    parent: string | null;
    attrs: Record<string, unknown>;
  }[],
}));

/** Records each span with the span it was started from; never an ambient one. */
vi.mock('@macro-inc/observability', () => {
  type Recorded = (typeof mocks.spans)[number];
  const start = (name: string, parent: Recorded | null) => {
    const record: Recorded = { name, parent: parent?.name ?? null, attrs: {} };
    mocks.spans.push(record);
    const span = {
      setAttr: (key: string, value: unknown) => {
        record.attrs[key] = value;
      },
      error: () => {},
      span: (child: string, operation: (span: unknown) => Promise<unknown>) =>
        run(child, record, operation),
    };
    return span;
  };
  const run = (
    name: string,
    parent: Recorded | null,
    operation: (span: unknown) => Promise<unknown>
  ) => operation(start(name, parent));
  return {
    Telemetry: {
      span: (name: string, operation: (span: unknown) => Promise<unknown>) =>
        run(name, null, operation),
      captureContext: () => 'create-context',
    },
  };
});

vi.mock('@queries/soup/graphql/active-queries', () => ({
  refreshActiveGraphqlSoupQueries: mocks.graphql,
}));
vi.mock('@service-storage/graphql-soup', () => ({
  getGraphqlCacheHost: () => mocks.host(),
  getGraphqlSoupClient: () => ({
    query: (
      document: unknown,
      variables: { sessionId: string },
      context: { requestPolicy: string }
    ) => ({ toPromise: () => mocks.row(document, variables, context) }),
  }),
}));
vi.mock('@queries/client', async () => {
  const { QueryClient } = await import('@tanstack/query-core');
  return { queryClient: new QueryClient() };
});

import {
  AgentSessionRowDocument,
  SoupUpdatesDocument,
} from '@service-storage/graphql/generated/graphql';
import { print } from 'graphql';
import {
  CACHE_OPEN_WAIT_MS,
  inputCanIncludeAgentSessions,
  refreshAgentSessionLists,
  refreshCreatedAgentSession,
} from './list-sync';
import {
  handleAgentSessionRenamed,
  handleAgentSessionUpdated,
  invalidateAgentSessionMetadata,
} from './session-metadata-sync';

/** The sessions each pass refreshed, in order. */
function passes(): unknown[] {
  return mocks.spans
    .filter(({ name }) => name === 'agent_session.lists_refresh')
    .map(({ attrs }) => attrs['agent_session.ids']);
}

beforeEach(() => {
  vi.clearAllMocks();
  mocks.host.mockReturnValue({});
  mocks.spans.length = 0;
});
afterEach(() => {
  vi.useRealTimers();
  vi.restoreAllMocks();
});

it('coalesces a metadata burst into one pass', async () => {
  await Promise.all([
    refreshAgentSessionLists('first'),
    refreshAgentSessionLists('first'),
    refreshAgentSessionLists('second'),
  ]);
  expect(passes()).toEqual(['first,second']);
});

it('never network-refreshes the GraphQL soup queries', async () => {
  await refreshAgentSessionLists('first');
  expect(mocks.graphql).not.toHaveBeenCalled();
});

it('reads the primary row for gateway events from a harness without Soup delivery', async () => {
  await handleAgentSessionUpdated({ agentSessionId: 'session' });
  expect(mocks.row).toHaveBeenCalledOnce();
  handleAgentSessionRenamed({ agentSessionId: 'session', name: 'New name' });
  await vi.waitFor(() => expect(mocks.row).toHaveBeenCalledTimes(2));
  expect(mocks.graphql).not.toHaveBeenCalled();
});

it('retires the normalized session when the gateway reports a hard delete', async () => {
  const deleteRecords = vi.fn(async () => {});
  mocks.host.mockReturnValue({ deleteRecords });

  const event = { agentSessionId: 'session', deleted: true };
  await handleAgentSessionUpdated(event);

  expect(deleteRecords).toHaveBeenCalledWith([
    'GraphqlSoupAgentSession:session',
  ]);
  expect(mocks.row).not.toHaveBeenCalled();
});

it('refreshes cache-off lists when the gateway reports a hard delete', async () => {
  mocks.host.mockReturnValue(undefined);

  await handleAgentSessionUpdated({ agentSessionId: 'session', deleted: true });

  expect(mocks.graphql).toHaveBeenCalledOnce();
  expect(mocks.row).not.toHaveBeenCalled();
});

it('selects updated session rows and deletions without replacing their ranked scores', () => {
  const subscription = print(SoupUpdatesDocument);
  expect(subscription).toContain('...SoupAgentSessionFields');
  expect(subscription).toContain('sessionName: name');
  expect(subscription).toContain('turnState');
  expect(subscription).toContain('archivedBy');
  expect(subscription).toContain('pullRequestId');
  expect(subscription).toContain('... on GraphqlCacheDeletion');
  expect(subscription).not.toContain('frecencyScore');
});

it('refetches the GraphQL soup lists when the normalized cache is disabled', async () => {
  // No cache record for the row read to update: Quick Access's GraphQL
  // sessions list would keep the old name until a reload.
  mocks.host.mockReturnValue(undefined);
  await refreshAgentSessionLists('first');
  expect(mocks.graphql.mock.calls).toEqual([
    [{ throwOnError: true, where: expect.any(Function) }],
  ]);
  // Lists whose session filter compiles to the nil id hold no sessions.
  const where = mocks.graphql.mock.calls[0][0]?.where;
  const list = (filters: object) => ({ initial: { filters } });
  const nil = { literal: { id: '00000000-0000-0000-0000-000000000000' } };
  const mine = { literal: { owner: 'me' } };
  expect(
    where?.(list({ agentSessionFilter: { and: { left: mine, right: nil } } }))
  ).toBe(false);
  expect(where?.(list({ agentSessionFilter: mine }))).toBe(true);
  // Sessions are opt-in: only a session filter or a favorites list holds them.
  expect(where?.(list({ documentFilter: nil }))).toBe(false);
  expect(where?.(list({ favoritesOnly: true, documentFilter: nil }))).toBe(
    true
  );
  expect(
    mocks.spans.find(({ name }) => name === 'agent_session.lists_refetch')
      ?.attrs
  ).toEqual({ 'agent_session.lists_refetch.graphql': true });
  expect(mocks.graphql.mock.invocationCallOrder[0]).toBeLessThan(
    mocks.row.mock.invocationCallOrder[0]
  );
});

it('adds a created session to maintained lists by its row read, and reads only the others again, in the create trace', async () => {
  await refreshCreatedAgentSession('created');
  expect(mocks.graphql.mock.calls).toEqual([
    [
      {
        unmaintainedOnly: true,
        where: inputCanIncludeAgentSessions,
        trace: 'create-context',
      },
    ],
  ]);
  expect(mocks.row.mock.calls.map(([, variables]) => variables)).toEqual([
    { sessionId: 'created' },
  ]);
});

it('refetches the session lists once for a created session without the cache', async () => {
  mocks.host.mockReturnValue(undefined);
  await refreshCreatedAgentSession('created');
  expect(mocks.graphql.mock.calls).toEqual([
    [{ throwOnError: true, where: inputCanIncludeAgentSessions }],
  ]);
});

it('retries the batch when the GraphQL refetch fails without the cache', async () => {
  mocks.host.mockReturnValue(undefined);
  mocks.graphql.mockRejectedValueOnce(new Error('network'));
  await refreshAgentSessionLists('first');
  expect(mocks.graphql).toHaveBeenCalledTimes(2);
  expect(passes()).toEqual(['first', 'first']);
});

it('reads each changed session row from the primary', async () => {
  await Promise.all([
    refreshAgentSessionLists('first'),
    refreshAgentSessionLists('first'),
    refreshAgentSessionLists('second'),
  ]);
  expect(mocks.row.mock.calls).toEqual([
    [
      AgentSessionRowDocument,
      { sessionId: 'first' },
      { requestPolicy: 'network-only' },
    ],
    [
      AgentSessionRowDocument,
      { sessionId: 'second' },
      { requestPolicy: 'network-only' },
    ],
  ]);
  expect(mocks.graphql).not.toHaveBeenCalled();
});

it('reads the rows again once a still-opening cache engine opens', async () => {
  // A row written while the engine opens lands in line with list writes
  // fetched before the change; only a read after it opens lands last.
  let open = () => {};
  const opened = new Promise<void>((resolve) => {
    open = resolve;
  });
  let ready = false;
  mocks.host.mockReturnValue({
    isReady: () => ready,
    whenReady: () => opened,
  });
  // The pass ends without waiting for the engine; nothing is read again
  // until it opens.
  await refreshAgentSessionLists('first');
  for (let tick = 0; tick < 10; tick++) await Promise.resolve();
  expect(mocks.row).toHaveBeenCalledTimes(1);
  ready = true;
  open();
  await vi.waitFor(() => expect(mocks.row).toHaveBeenCalledTimes(2));
  expect(mocks.row.mock.calls.map(([, variables]) => variables)).toEqual([
    { sessionId: 'first' },
    { sessionId: 'first' },
  ]);
  const reread = mocks.spans.find(
    ({ name }) => name === 'agent_session.row_reread'
  );
  expect(reread).toMatchObject({
    parent: 'agent_session.lists_refresh',
    attrs: { 'agent_session.count': 1, 'graphql_cache.ready': true },
  });
  // The reread's row read is its own child, inside the same pass trace.
  expect(
    mocks.spans.filter(({ name }) => name === 'agent_session.row_read')
  ).toEqual([
    expect.objectContaining({ parent: 'agent_session.lists_refresh' }),
    expect.objectContaining({ parent: 'agent_session.row_reread' }),
  ]);
});

it('does not hold later passes while the cache engine opens', async () => {
  vi.useFakeTimers();
  mocks.host.mockReturnValue({
    isReady: () => false,
    whenReady: () => new Promise<void>(() => {}),
  });
  await refreshAgentSessionLists('first');
  await refreshAgentSessionLists('second');
  expect(passes()).toEqual(['first', 'second']);
  // Let the waiting reread give up, so it does not outlive this test.
  await vi.advanceTimersByTimeAsync(CACHE_OPEN_WAIT_MS);
});

function openingHost() {
  let open = () => {};
  const opened = new Promise<void>((resolve) => {
    open = resolve;
  });
  let ready = false;
  mocks.host.mockReturnValue({ isReady: () => ready, whenReady: () => opened });
  return () => {
    ready = true;
    open();
  };
}

it('reads every session changed while the engine opens in one reread', async () => {
  const open = openingHost();
  await refreshAgentSessionLists('first');
  await refreshAgentSessionLists('second');
  open();
  await vi.waitFor(() => expect(mocks.row).toHaveBeenCalledTimes(4));
  for (let tick = 0; tick < 10; tick++) await Promise.resolve();
  expect(mocks.row).toHaveBeenCalledTimes(4);
  const rereads = mocks.spans.filter(
    ({ name }) => name === 'agent_session.row_reread'
  );
  expect(rereads).toEqual([
    expect.objectContaining({
      attrs: expect.objectContaining({ 'agent_session.count': 2 }),
    }),
  ]);
});

it('queues the sessions again when the reread fails', async () => {
  const open = openingHost();
  await refreshAgentSessionLists('first');
  mocks.row.mockRejectedValueOnce(new Error('primary unavailable'));
  open();
  // The failed reread queues a pass, which reads the row once more.
  await vi.waitFor(() => expect(mocks.row).toHaveBeenCalledTimes(3));
  expect(passes()).toEqual(['first', 'first']);
});

it('gives up the reread when the cache engine does not open in time', async () => {
  vi.useFakeTimers();
  mocks.host.mockReturnValue({
    isReady: () => false,
    whenReady: () => new Promise<void>(() => {}),
  });
  await refreshAgentSessionLists('first');
  await vi.advanceTimersByTimeAsync(CACHE_OPEN_WAIT_MS);
  expect(mocks.row).toHaveBeenCalledTimes(1);
  expect(
    mocks.spans.find(({ name }) => name === 'agent_session.row_reread')?.attrs
  ).toMatchObject({ 'graphql_cache.ready': false });
});

it('reads each row once when the cache engine is already open', async () => {
  const whenReady = vi.fn(async () => {});
  mocks.host.mockReturnValue({ isReady: () => true, whenReady });
  await refreshAgentSessionLists('first');
  expect(mocks.row).toHaveBeenCalledTimes(1);
  expect(whenReady).not.toHaveBeenCalled();
  expect(
    mocks.spans.find(({ name }) => name === 'agent_session.lists_refresh')
      ?.attrs['agent_session.lists_refresh.cache_opening']
  ).toBe(false);
});

it('retries a session whose row read failed', async () => {
  mocks.row.mockResolvedValueOnce({ error: new Error('network') });
  await refreshAgentSessionLists('first');
  expect(mocks.row.mock.calls.map(([, variables]) => variables)).toEqual([
    { sessionId: 'first' },
    { sessionId: 'first' },
  ]);
});

it('lets every row read settle before retrying the batch', async () => {
  let finishSecond!: () => void;
  mocks.row
    .mockResolvedValueOnce({ error: new Error('network') })
    .mockImplementationOnce(
      () =>
        new Promise((resolve) => {
          finishSecond = () => resolve({});
        })
    );
  const refresh = Promise.all([
    refreshAgentSessionLists('first'),
    refreshAgentSessionLists('second'),
  ]);
  await vi.waitFor(() => expect(mocks.row).toHaveBeenCalledTimes(2));
  await new Promise((resolve) => setTimeout(resolve, 0));

  expect(mocks.row).toHaveBeenCalledTimes(2);
  finishSecond();
  await refresh;
  expect(mocks.row).toHaveBeenCalledTimes(4);
});

it('keeps the refetch and every row read in the pass trace', async () => {
  mocks.row.mockResolvedValue({
    data: { user: { agentSession: { id: 'first', turnState: 'idle' } } },
  });
  await Promise.all([
    refreshAgentSessionLists('first'),
    refreshAgentSessionLists('second'),
  ]);

  expect(mocks.spans.map(({ name, parent }) => ({ name, parent }))).toEqual([
    { name: 'agent_session.lists_refresh', parent: null },
    {
      name: 'agent_session.lists_refetch',
      parent: 'agent_session.lists_refresh',
    },
    { name: 'agent_session.row_read', parent: 'agent_session.lists_refresh' },
    { name: 'agent_session.row_read', parent: 'agent_session.lists_refresh' },
  ]);
  expect(mocks.spans[2].attrs).toMatchObject({
    'agent_session.id': 'first',
    'agent_session.turn_state': 'idle',
  });
});

it('leaves soup lists alone when the gateway socket opens', async () => {
  await invalidateAgentSessionMetadata();
  expect(mocks.row).not.toHaveBeenCalled();
  expect(mocks.graphql).not.toHaveBeenCalled();
});

it('does not lose metadata committed while a refresh is in flight', async () => {
  let release!: () => void;
  mocks.row.mockImplementationOnce(
    () =>
      new Promise((resolve) => {
        release = () => resolve({});
      })
  );
  const first = refreshAgentSessionLists('first');
  // The row read starts after the list refetch phase.
  await vi.waitFor(() => expect(mocks.row).toHaveBeenCalledOnce());
  const second = refreshAgentSessionLists('second');
  release();
  await Promise.all([first, second]);
  expect(passes()).toEqual(['first', 'second']);
});

it('retries a failed batch together with updates queued while it was in flight', async () => {
  let fail!: (error: Error) => void;
  mocks.row.mockImplementationOnce(
    () =>
      new Promise((_resolve, reject) => {
        fail = reject;
      })
  );
  const first = refreshAgentSessionLists('first');
  // The row read starts after the list refetch phase.
  await vi.waitFor(() => expect(mocks.row).toHaveBeenCalledOnce());
  const second = refreshAgentSessionLists('second');
  fail(new Error('temporary outage'));
  await Promise.all([first, second]);

  expect(passes()).toEqual(['first', 'second,first']);
});

it('retains failed IDs after a bounded retry for the next refresh', async () => {
  const error = new Error('offline');
  const logged = vi.spyOn(console, 'error').mockImplementation(() => {});
  mocks.row.mockRejectedValueOnce(error).mockRejectedValueOnce(error);
  await expect(refreshAgentSessionLists('failed')).resolves.toBeUndefined();
  expect(passes()).toEqual(['failed', 'failed']);
  expect(logged).toHaveBeenCalledExactlyOnceWith(
    '[agent-session] failed to refresh session lists',
    error
  );

  await refreshAgentSessionLists('next');
  expect(passes()).toEqual(['failed', 'failed', 'failed,next']);
});
